//! 编辑区空白处的右键上下文菜单。
//!
//! 菜单本身由 app 层绘制（需要图标缓存与命令分发），编辑器只负责在
//! 空白处右键时把弹出位置写进 `EditorState.context_menu`。

use super::*;
use crate::ast::Block;
use crate::editor;
use egui::{Align2, Color32, FontId, Id, Pos2, Rect, Sense, Stroke, Vec2};

#[derive(Clone, Copy)]
enum MenuIcon {
    Cut,
    Copy,
    Paste,
    PasteAs,
    Paragraph,
    Format,
    Insert,
    Upload,
    /// AI 辅助（四角星）。
    Sparkle,
}

/// 通用编辑区右键菜单对应的块类型：决定是否显示 AI 辅助项与顶部摘要。
#[derive(Clone, Copy, PartialEq, Eq)]
enum EditorMenuKind {
    General,
    Code,
    CodeGroup,
    Math,
    Chem,
    Callout,
}

/// 判断数学公式块是否为化学公式（`\ce{...}`）：与渲染层使用同一份源码提取口径。
pub(super) fn formula_block_is_chem(tex: &str, source: &str) -> bool {
    let latex = crate::ast::display_math_tex(source)
        .or_else(|| (!tex.trim().is_empty()).then(|| tex.trim().to_string()))
        .unwrap_or_default();
    crate::render::is_chem_latex(&latex)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImageMenuGlyph {
    Browser,
    Upload,
    Folder,
    Scale,
    Align,
    Caption,
    Code,
    Trash,
    Cut,
    Copy,
    CopyImage,
    SaveAs,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImageSubmenu {
    Scale,
    Syntax,
    Align,
}

enum ImageMenuAction {
    OpenExternal,
    Upload,
    ToggleInline,
    CheckLink,
    CopyTo,
    ScaleWidth(Option<u32>),
    SetAlign(crate::ast::Align),
    EditCaption,
    RemoveCaption,
    Convert(ImageSyntax),
    Delete,
    Cut,
    CopySyntax,
    CopyImage,
    SaveAs,
}

/// 右键菜单解析出的图片信息：普通段落图片或 `<figure>` 容器里的图片。
struct ResolvedImage {
    block: usize,
    no: usize,
    alt: String,
    url: String,
    width: Option<u32>,
    align: crate::ast::Align,
    has_caption: bool,
    is_figure: bool,
}

enum ContextAction {
    Cut,
    Copy,
    Paste,
    CopyMarkdown,
    CopyPlain,
    PastePlain,
    ParagraphAbove,
    ParagraphBelow,
}

#[derive(Clone, Copy)]
enum TableMenuChoice {
    Op(editor::TableOp),
    EditCaption,
    DeleteTable,
}

#[derive(Clone, Copy)]
enum TblGlyph {
    Plus,
    Minus,
    Clear,
    Align,
    Caption,
    Trash,
}

impl MarkdApp {
    /// 统一的表格操作入口：同时兼容活动表格草稿与静止态文档块。
    /// 右键菜单、悬浮加号和工具条都走这里，避免两套状态不同步。
    pub(super) fn apply_table_operation(
        &mut self,
        ctx: &egui::Context,
        idx: usize,
        op: editor::TableOp,
        origin: Option<(usize, usize)>,
    ) {
        let changed = editor::apply_table_op_live(&mut self.editor, &mut self.doc, idx, op, origin);
        if !changed {
            return;
        }
        let focus_op = matches!(
            op,
            editor::TableOp::InsertRow(_)
                | editor::TableOp::InsertCol(_)
                | editor::TableOp::DeleteRow(_)
                | editor::TableOp::DeleteCol(_)
                | editor::TableOp::ClearCell(..)
        );
        if focus_op && let Some((fr, fc)) = self.editor.table_focus {
            ctx.memory_mut(|m| {
                m.data
                    .insert_temp(egui::Id::unique(("table_cell_ref", idx)), (fr, fc))
            });
            if let Some(Block::Table { rows, .. }) = self.doc.blocks.get(idx) {
                let folded = self.editor.folded.contains(&idx);
                let visible = markd_ui_table::table_visible_data_rows_for(
                    folded,
                    &markd_ui_table::table_display(ctx),
                    rows.len(),
                );
                if folded && fr > visible {
                    // 结构操作把焦点送到折叠隐藏的行：自动展开，避免光标落在看不见的格子里。
                    self.editor.folded.remove(&idx);
                    if let Some(p) = &self.doc.path {
                        editor::save_folds(p, &self.doc, &self.editor.folded);
                    }
                }
            }
        }
        self.on_changed();
        ctx.request_repaint();
    }

    /// 表格单元格右键菜单：插入/删除行列、清空单元格、设置对齐方式、设置标题、删除表格。
    /// 视觉与图片右键菜单同一套品牌卡片语言：白卡 / 深蓝黑卡、16px 大圆角、
    /// 柔和蓝紫投影、淡紫渐变信息头和带圆角图标底的动效菜单行。
    pub(super) fn table_context_menu(&mut self, ctx: &egui::Context) {
        if self.home {
            self.table_ctx_menu = None;
            return;
        }
        let Some((block, row, col, pos)) = self.table_ctx_menu else {
            return;
        };
        // 其它专用菜单新开时让位；通用编辑区菜单会先清掉本菜单。
        if self.editor.context_menu.is_some()
            || self.image_ctx_menu.is_some()
            || self.bookmark_ctx_menu.is_some()
            || self.toc_ctx_menu.is_some()
        {
            self.table_ctx_menu = None;
            return;
        }
        let Some(Block::Table {
            head,
            rows,
            align,
            caption,
            ..
        }) = self.doc.blocks.get(block)
        else {
            self.table_ctx_menu = None;
            return;
        };
        let total_rows = 1 + rows.len();
        let cols = head
            .len()
            .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
            .max(1);
        if row >= total_rows || col >= cols {
            self.table_ctx_menu = None;
            return;
        }
        use crate::ast::Align;
        let current_align = align.get(col).copied().unwrap_or(Align::Left);
        let all_same_align = (0..cols)
            .map(|c| align.get(c).copied().unwrap_or(Align::Left))
            .all(|a| a == current_align);
        let cell_empty = if row == 0 {
            head.get(col)
        } else {
            rows.get(row - 1).and_then(|r| r.get(col))
        }
        .map(|c| crate::ast::inline_plain(c).trim().is_empty())
        .unwrap_or(true);

        let dark = self.theme.kind.is_dark();
        // 与工具栏 / 图片右键菜单共用品牌调色板：浅色白卡、深色蓝黑卡，
        // 不再铺偏灰的 `theme.panel`。
        let tp = super::paint::ToolbarPalette::from_dark(dark);
        let accent = tp.primary;
        let accent2 = tp.primary2;
        let soft = Color32::from_rgba_unmultiplied(
            accent.r(),
            accent.g(),
            accent.b(),
            if dark { 40 } else { 20 },
        );
        let danger = if dark {
            Color32::from_rgb(248, 113, 113)
        } else {
            Color32::from_rgb(220, 38, 38)
        };
        let shadow = egui::epaint::Shadow {
            offset: [0, 14],
            blur: 38,
            spread: 0,
            color: if dark {
                Color32::from_rgba_unmultiplied(0, 0, 0, 155)
            } else {
                Color32::from_rgba_unmultiplied(28, 36, 78, 62)
            },
        };
        let title = if row == 0 {
            format!("表头 · 第 {} 列", col + 1)
        } else {
            format!("第 {} 行 · 第 {} 列", row + 1, col + 1)
        };
        let subtitle = format!("共 {total_rows} 行 {cols} 列 · 右键快捷操作");
        let mut chosen: Option<TableMenuChoice> = None;

        let area = egui::Area::new(Id::unique("table_ctx_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .constrain(true)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(tp.card)
                    .stroke(Stroke::new(1.0, tp.card_border))
                    .corner_radius(16.0)
                    .inner_margin(8.0)
                    .shadow(shadow)
                    .show(ui, |ui| {
                        ui.set_width(252.0);
                        ui.spacing_mut().item_spacing = egui::vec2(2.0, 1.0);

                        // 顶部摘要卡：淡主题紫底 + 圆角表格图标 + 粗体位置 + 状态点副标题。
                        let (head_rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 62.0),
                            Sense::hover(),
                        );
                        let head_fill = if dark {
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 24)
                        } else {
                            super::paint::lerp_color(tp.card, accent, 0.055)
                        };
                        let head_border = Color32::from_rgba_unmultiplied(
                            accent.r(),
                            accent.g(),
                            accent.b(),
                            if dark { 46 } else { 26 },
                        );
                        let p = ui.painter();
                        p.rect_filled(head_rect, egui::CornerRadius::same(12), head_fill);
                        p.rect_stroke(
                            head_rect,
                            egui::CornerRadius::same(12),
                            Stroke::new(1.0, head_border),
                            egui::StrokeKind::Inside,
                        );
                        let icon = Rect::from_min_size(
                            Pos2::new(head_rect.left() + 10.0, head_rect.center().y - 19.0),
                            Vec2::splat(38.0),
                        );
                        p.rect_filled(icon, egui::CornerRadius::same(11), soft);
                        p.rect_stroke(
                            icon,
                            egui::CornerRadius::same(11),
                            Stroke::new(
                                1.0,
                                Color32::from_rgba_unmultiplied(
                                    accent.r(),
                                    accent.g(),
                                    accent.b(),
                                    if dark { 58 } else { 38 },
                                ),
                            ),
                            egui::StrokeKind::Inside,
                        );
                        paint_table_grid_icon(p, icon.shrink(10.0), accent2);
                        let tx = icon.right() + 11.0;
                        let title_galley = p.layout_no_wrap(
                            title,
                            FontId::new(13.2, egui::FontFamily::Name("markd-bold".into())),
                            tp.ink,
                        );
                        p.galley(
                            Pos2::new(tx, head_rect.center().y - 17.0),
                            title_galley,
                            tp.ink,
                        );
                        let sub_galley = p.layout_no_wrap(
                            subtitle,
                            FontId::new(10.5, egui::FontFamily::Proportional),
                            tp.muted,
                        );
                        let sub_top = head_rect.center().y + 4.0;
                        let status_dot = Pos2::new(tx + 3.0, sub_top + sub_galley.size().y * 0.5);
                        p.circle_filled(status_dot, 2.4, accent);
                        p.galley(Pos2::new(tx + 10.0, sub_top), sub_galley, tp.muted);

                        image_menu_separator(ui, &tp);

                        let paint_row = |ui: &mut egui::Ui,
                                         glyph: TblGlyph,
                                         label: &str,
                                         enabled: bool,
                                         danger_row: bool,
                                         arrow: bool|
                         -> egui::Response {
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 32.0),
                                Sense::click(),
                            );
                            let hovered = enabled && resp.hovered();
                            let row_id = ui.scope_id().with(("table_menu_row", label));
                            let hover_t =
                                ui.ctx().animate_bool_with_time(row_id, hovered, 0.10) as f32;
                            let tone = if danger_row { danger } else { accent };
                            let hover_alpha = if danger_row {
                                if dark { 58.0 } else { 26.0 }
                            } else if dark {
                                64.0
                            } else {
                                26.0
                            };
                            if hover_t > 0.01 {
                                ui.painter().rect_filled(
                                    rect,
                                    egui::CornerRadius::same(9),
                                    Color32::from_rgba_unmultiplied(
                                        tone.r(),
                                        tone.g(),
                                        tone.b(),
                                        (hover_alpha * hover_t).round() as u8,
                                    ),
                                );
                            }
                            let icon_c = Pos2::new(rect.left() + 20.0, rect.center().y);
                            if hover_t > 0.01 {
                                ui.painter().rect_filled(
                                    Rect::from_center_size(icon_c, Vec2::splat(22.0)),
                                    egui::CornerRadius::same(7),
                                    Color32::from_rgba_unmultiplied(
                                        tone.r(),
                                        tone.g(),
                                        tone.b(),
                                        ((if dark { 42.0 } else { 20.0 }) * hover_t).round() as u8,
                                    ),
                                );
                            }
                            let text_color = if !enabled {
                                tp.muted.gamma_multiply(0.65)
                            } else if danger_row {
                                danger
                            } else {
                                super::paint::lerp_color(tp.ink, accent, hover_t)
                            };
                            let icon_color = if !enabled {
                                tp.muted.gamma_multiply(0.55)
                            } else if danger_row {
                                danger
                            } else {
                                super::paint::lerp_color(tp.ink_soft, accent, hover_t)
                            };
                            paint_table_menu_glyph(
                                ui.painter(),
                                Rect::from_center_size(icon_c, Vec2::splat(15.0)),
                                glyph,
                                icon_color,
                            );
                            ui.painter().text(
                                Pos2::new(rect.left() + 39.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(13.0),
                                text_color,
                            );
                            if arrow {
                                let slide = 1.2 * hover_t;
                                let c = Pos2::new(rect.right() - 14.0 + slide, rect.center().y);
                                let sc = super::paint::lerp_color(tp.muted, accent, hover_t);
                                ui.painter().line_segment(
                                    [c + Vec2::new(-1.6, -3.2), c + Vec2::new(1.6, 0.0)],
                                    Stroke::new(1.4, sc),
                                );
                                ui.painter().line_segment(
                                    [c + Vec2::new(1.6, 0.0), c + Vec2::new(-1.6, 3.2)],
                                    Stroke::new(1.4, sc),
                                );
                            }
                            if hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            resp
                        };

                        if row >= 1
                            && paint_row(ui, TblGlyph::Plus, "在上方插入行", row >= 1, false, false)
                                .clicked()
                        {
                            chosen = Some(TableMenuChoice::Op(editor::TableOp::InsertRow(row - 1)));
                        }
                        if paint_row(ui, TblGlyph::Plus, "在下方插入行", true, false, false)
                            .clicked()
                        {
                            chosen = Some(TableMenuChoice::Op(editor::TableOp::InsertRow(row)));
                        }
                        if col >= 1
                            && paint_row(ui, TblGlyph::Plus, "在左侧插入列", col >= 1, false, false)
                                .clicked()
                        {
                            chosen = Some(TableMenuChoice::Op(editor::TableOp::InsertCol(col - 1)));
                        }
                        if paint_row(ui, TblGlyph::Plus, "在右侧插入列", true, false, false)
                            .clicked()
                        {
                            chosen = Some(TableMenuChoice::Op(editor::TableOp::InsertCol(col)));
                        }

                        image_menu_separator(ui, &tp);

                        if row >= 1
                            && paint_row(ui, TblGlyph::Minus, "删除当前行", row >= 1, true, false)
                                .clicked()
                        {
                            chosen = Some(TableMenuChoice::Op(editor::TableOp::DeleteRow(row)));
                        }
                        if cols > 1
                            && paint_row(ui, TblGlyph::Minus, "删除当前列", cols > 1, true, false)
                                .clicked()
                        {
                            chosen = Some(TableMenuChoice::Op(editor::TableOp::DeleteCol(col)));
                        }
                        if !cell_empty
                            && paint_row(
                                ui,
                                TblGlyph::Clear,
                                "清空单元格内容",
                                !cell_empty,
                                false,
                                false,
                            )
                            .clicked()
                        {
                            chosen =
                                Some(TableMenuChoice::Op(editor::TableOp::ClearCell(row, col)));
                        }

                        image_menu_separator(ui, &tp);

                        let align_resp =
                            paint_row(ui, TblGlyph::Align, "设置对齐方式", true, false, true);
                        let sub_frame = egui::Frame::new()
                            .fill(tp.card)
                            .stroke(Stroke::new(1.0, tp.card_border))
                            .corner_radius(14.0)
                            .inner_margin(8.0)
                            .shadow(shadow);
                        egui::Popup::menu(&align_resp).frame(sub_frame).show(|ui| {
                            ui.set_width(180.0);
                            ui.spacing_mut().item_spacing = egui::vec2(2.0, 1.0);
                            let caption = |ui: &mut egui::Ui, text: &str| {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 24.0),
                                    Sense::hover(),
                                );
                                ui.painter().text(
                                    Pos2::new(rect.left() + 10.0, rect.center().y + 2.0),
                                    Align2::LEFT_CENTER,
                                    text,
                                    FontId::new(10.5, egui::FontFamily::Name("markd-bold".into())),
                                    tp.muted,
                                );
                            };
                            let paint_sub_row =
                                |ui: &mut egui::Ui, label: &str, checked: bool| -> egui::Response {
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(ui.available_width(), 31.0),
                                        Sense::click(),
                                    );
                                    let hovered = resp.hovered();
                                    let row_id = ui.scope_id().with(("table_sub_row", label));
                                    let hover_t =
                                        ui.ctx().animate_bool_with_time(row_id, hovered, 0.10)
                                            as f32;
                                    if hover_t > 0.01 {
                                        ui.painter().rect_filled(
                                            rect,
                                            egui::CornerRadius::same(8),
                                            Color32::from_rgba_unmultiplied(
                                                accent.r(),
                                                accent.g(),
                                                accent.b(),
                                                ((if dark { 64.0 } else { 26.0 }) * hover_t).round()
                                                    as u8,
                                            ),
                                        );
                                    }
                                    let tc = super::paint::lerp_color(tp.ink, accent, hover_t);
                                    ui.painter().text(
                                        Pos2::new(rect.left() + 10.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        label,
                                        FontId::proportional(12.8),
                                        tc,
                                    );
                                    if checked {
                                        let c = Pos2::new(rect.right() - 12.0, rect.center().y);
                                        ui.painter().line_segment(
                                            [c + Vec2::new(-4.0, 0.0), c + Vec2::new(-1.0, 3.0)],
                                            Stroke::new(1.7, accent),
                                        );
                                        ui.painter().line_segment(
                                            [c + Vec2::new(-1.0, 3.0), c + Vec2::new(4.5, -3.5)],
                                            Stroke::new(1.7, accent),
                                        );
                                    }
                                    if hovered {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    resp
                                };
                            caption(ui, "当前列");
                            for (label, al) in [
                                ("左对齐", Align::Left),
                                ("居中", Align::Center),
                                ("右对齐", Align::Right),
                            ] {
                                if paint_sub_row(ui, label, current_align == al).clicked() {
                                    chosen = Some(TableMenuChoice::Op(
                                        editor::TableOp::SetAlignCol(col, al),
                                    ));
                                    ui.close();
                                }
                            }
                            image_menu_separator(ui, &tp);
                            caption(ui, "整张表格");
                            for (label, al) in [
                                ("整表左对齐", Align::Left),
                                ("整表居中", Align::Center),
                                ("整表右对齐", Align::Right),
                            ] {
                                let checked = all_same_align && current_align == al;
                                if paint_sub_row(ui, label, checked).clicked() {
                                    chosen =
                                        Some(TableMenuChoice::Op(editor::TableOp::SetAlign(al)));
                                    ui.close();
                                }
                            }
                        });

                        image_menu_separator(ui, &tp);

                        let caption_label = if caption.trim().is_empty() {
                            "设置标题"
                        } else {
                            "编辑标题"
                        };
                        if paint_row(ui, TblGlyph::Caption, caption_label, true, false, false)
                            .clicked()
                        {
                            chosen = Some(TableMenuChoice::EditCaption);
                        }

                        image_menu_separator(ui, &tp);

                        if paint_row(ui, TblGlyph::Trash, "删除表格", true, true, false).clicked()
                        {
                            chosen = Some(TableMenuChoice::DeleteTable);
                        }
                    });
            });

        let rect = area.response.rect;
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let clicked_outside = ctx.input(|i| i.pointer.primary_clicked())
            && pointer.is_some_and(|p| !rect.contains(p));
        let opened_now = ctx.cumulative_frame_nr()
            == ctx
                .memory(|m| m.data.get_temp::<u64>(Id::unique("table_ctx_open_frame")))
                .unwrap_or(u64::MAX);
        let secondary_outside = !opened_now
            && ctx.input(|i| i.pointer.secondary_clicked())
            && pointer.is_some_and(|p| !rect.contains(p));
        if chosen.is_some()
            || clicked_outside
            || secondary_outside
            || ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.table_ctx_menu = None;
        }
        match chosen {
            Some(TableMenuChoice::Op(op)) => {
                self.apply_table_operation(ctx, block, op, Some((row, col)));
            }
            Some(TableMenuChoice::EditCaption) => {
                if let Some(Block::Table { caption, .. }) = self.doc.blocks.get(block) {
                    self.table_caption_dialog =
                        Some(crate::app::dialogs::table_dialog::TableCaptionDialogState {
                            idx: block,
                            text: caption.clone(),
                            focus: true,
                        });
                    ctx.request_repaint();
                }
            }
            Some(TableMenuChoice::DeleteTable) => {
                self.table_delete_confirm = Some(block);
            }
            None => {}
        }
    }

    /// 大纲面板右键菜单：展开 / 折叠所有小节，以及按一级 / 二级标题分级折叠与打开。
    pub(super) fn outline_context_menu(&mut self, ctx: &egui::Context) {
        if self.home
            || !self.config.show_sidebar
            || self.side_tab != SideTab::Outline
            || !self.config.show_outline
        {
            self.outline_ctx_menu = None;
            return;
        }
        let Some((pos, section_block)) = self.outline_ctx_menu else {
            return;
        };
        let theme = self.theme.clone();
        let foldable = foldable_outline_indices(&self.outline);
        let can_expand = !self.outline_folded.is_empty();
        let can_collapse = foldable.iter().any(|i| !self.outline_folded.contains(i));
        // 分级折叠：目标层级要「有可折叠的父标题」且状态会发生变化（目标条未折叠，
        // 或当前有更浅层级被折叠、本次会顺带展开它们）。
        let can_fold_level = |level: u8| {
            let level_items = outline_foldable_at_level(&self.outline, level);
            !level_items.is_empty()
                && (level_items.iter().any(|i| !self.outline_folded.contains(i))
                    || self
                        .outline_folded
                        .iter()
                        .any(|&i| self.outline.get(i).is_some_and(|it| it.level < level)))
        };
        // 分级打开：该级或更浅层级存在已折叠的标题才可点。
        let can_open_level = |level: u8| {
            self.outline_folded
                .iter()
                .any(|&i| self.outline.get(i).is_some_and(|it| it.level <= level))
        };
        #[derive(Clone, Copy)]
        enum Choice {
            ExpandAll,
            CollapseAll,
            FoldLevel(u8),
            OpenLevel(u8),
            AiSummary,
            AiContinue,
            AiPolish,
        }
        let mut chosen: Option<Choice> = None;
        let palette = editor_menu_palette(&theme);
        let outline_count = self.outline.len();
        let area = egui::Area::new(egui::Id::unique("outline_ctx_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .constrain(true)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.bg)
                    .stroke(egui::Stroke::new(1.0, palette.border))
                    .corner_radius(12.0)
                    .inner_margin(egui::Margin::same(6))
                    .shadow(palette.shadow)
                    .show(ui, |ui| {
                        ui.set_width(204.0);
                        ui.style_mut().interaction.selectable_labels = false;
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 1.0);

                        // 顶部摘要：与编辑区 / 表格右键菜单同一套紫色卡片语言，
                        // 让大纲菜单不再是突兀的灰色系统弹窗。
                        let (head, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 42.0),
                            egui::Sense::hover(),
                        );
                        let tile = egui::Rect::from_min_size(
                            egui::pos2(head.left() + 3.0, head.center().y - 15.0),
                            egui::vec2(30.0, 30.0),
                        );
                        ui.painter()
                            .rect_filled(tile, egui::CornerRadius::same(9), palette.soft);
                        ui.painter().rect_stroke(
                            tile,
                            egui::CornerRadius::same(9),
                            egui::Stroke::new(1.0, palette.soft_hover),
                            egui::StrokeKind::Inside,
                        );
                        paint_outline_menu_header_glyph(
                            ui.painter(),
                            tile.shrink(8.5),
                            palette.accent2,
                        );
                        let text_x = tile.right() + 10.0;
                        ui.painter().text(
                            egui::pos2(text_x, head.center().y - 7.5),
                            egui::Align2::LEFT_CENTER,
                            "文档大纲",
                            egui::FontId::new(13.0, egui::FontFamily::Name("markd-bold".into())),
                            theme.text,
                        );
                        ui.painter().text(
                            egui::pos2(text_x, head.center().y + 8.0),
                            egui::Align2::LEFT_CENTER,
                            format!("{outline_count} 个标题 · 快速折叠与展开"),
                            egui::FontId::proportional(10.0),
                            palette.dim,
                        );

                        menu_separator(ui, &theme);

                        let row = |ui: &mut egui::Ui,
                                   glyph: OutlineRowGlyph,
                                   text: &str,
                                   enabled: bool|
                         -> bool {
                            let rid = ui.make_persistent_id(("outline_ctx_row", text));
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 29.0),
                                egui::Sense::click(),
                            );
                            let hovered = enabled && resp.hovered();
                            let hover_p =
                                ui.ctx()
                                    .animate_bool_with_time(rid.with("hover"), hovered, 0.16);
                            if hover_p > 0.01 {
                                let hc = palette.soft_hover;
                                let a = (hc.a() as f32 * hover_p).round() as u8;
                                ui.painter().rect_filled(
                                    rect,
                                    egui::CornerRadius::same(7),
                                    Color32::from_rgba_unmultiplied(hc.r(), hc.g(), hc.b(), a),
                                );
                                let ac = palette.accent;
                                let a = (ac.a() as f32 * hover_p).round() as u8;
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        egui::pos2(rect.left() + 2.5, rect.center().y - 7.5),
                                        egui::vec2(2.5, 15.0),
                                    ),
                                    egui::CornerRadius::same(2),
                                    Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), a),
                                );
                            }
                            let text_color = if !enabled {
                                palette.dim.gamma_multiply(0.5)
                            } else if hover_p > 0.5 {
                                palette.accent2
                            } else {
                                theme.text
                            };
                            let icon_color = if !enabled {
                                palette.dim.gamma_multiply(0.45)
                            } else if hover_p > 0.5 {
                                palette.accent2
                            } else {
                                palette.dim
                            };
                            paint_outline_menu_row_glyph(
                                ui.painter(),
                                egui::Rect::from_center_size(
                                    egui::pos2(rect.left() + 17.0, rect.center().y),
                                    egui::vec2(15.0, 14.0),
                                ),
                                glyph,
                                icon_color,
                            );
                            ui.painter().text(
                                egui::pos2(rect.left() + 33.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                text,
                                egui::FontId::proportional(13.0),
                                text_color,
                            );
                            if hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            enabled && resp.clicked()
                        };

                        if row(ui, OutlineRowGlyph::ExpandAll, "展开所有小节", can_expand) {
                            chosen = Some(Choice::ExpandAll);
                        }
                        if row(
                            ui,
                            OutlineRowGlyph::CollapseAll,
                            "折叠所有小节",
                            can_collapse,
                        ) {
                            chosen = Some(Choice::CollapseAll);
                        }
                        menu_separator(ui, &theme);
                        if row(
                            ui,
                            OutlineRowGlyph::Fold(1),
                            "折叠一级标题",
                            can_fold_level(1),
                        ) {
                            chosen = Some(Choice::FoldLevel(1));
                        }
                        if row(
                            ui,
                            OutlineRowGlyph::Fold(2),
                            "折叠二级标题",
                            can_fold_level(2),
                        ) {
                            chosen = Some(Choice::FoldLevel(2));
                        }
                        if row(
                            ui,
                            OutlineRowGlyph::Open(2),
                            "打开二级标题",
                            can_open_level(2),
                        ) {
                            chosen = Some(Choice::OpenLevel(2));
                        }
                        if row(
                            ui,
                            OutlineRowGlyph::Open(1),
                            "打开一级标题",
                            can_open_level(1),
                        ) {
                            chosen = Some(Choice::OpenLevel(1));
                        }
                        menu_separator(ui, &theme);
                        if row(ui, OutlineRowGlyph::Ai, "AI 总结当前文档", true) {
                            chosen = Some(Choice::AiSummary);
                        }
                        if row(
                            ui,
                            OutlineRowGlyph::Ai,
                            "AI 续写此小节",
                            section_block.is_some(),
                        ) {
                            chosen = Some(Choice::AiContinue);
                        }
                        if row(
                            ui,
                            OutlineRowGlyph::Ai,
                            "AI 润色此小节",
                            section_block.is_some(),
                        ) {
                            chosen = Some(Choice::AiPolish);
                        }
                    });
            });
        let clicked_outside = ctx.input(|i| i.pointer.primary_clicked())
            && !area
                .response
                .rect
                .contains(ctx.input(|i| i.pointer.interact_pos().unwrap_or(egui::Pos2::ZERO)));
        let escaped = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if chosen.is_some() || clicked_outside || escaped {
            self.outline_ctx_menu = None;
        }
        match chosen {
            Some(Choice::ExpandAll) => self.outline_folded.clear(),
            Some(Choice::CollapseAll) => {
                for i in foldable {
                    self.outline_folded.insert(i);
                }
            }
            Some(Choice::FoldLevel(level)) => {
                outline_fold_level(&self.outline, &mut self.outline_folded, level);
            }
            Some(Choice::OpenLevel(level)) => {
                outline_open_level(&self.outline, &mut self.outline_folded, level);
            }
            Some(Choice::AiSummary) => {
                self.execute_outline_ai(None, super::markd_ai::OutlineAiAction::SummarizeDocument);
            }
            Some(Choice::AiContinue) => {
                self.execute_outline_ai(
                    section_block,
                    super::markd_ai::OutlineAiAction::ContinueSection,
                );
            }
            Some(Choice::AiPolish) => {
                self.execute_outline_ai(
                    section_block,
                    super::markd_ai::OutlineAiAction::PolishSection,
                );
            }
            None => {}
        }
    }

    /// 绘制右键菜单；位置来自编辑器本帧记录的空白右键。
    pub(super) fn editor_context_menu(&mut self, ctx: &egui::Context) {
        if self.home {
            self.editor.context_menu = None;
            self.editor.context_menu_block = None;
            self.image_ctx_menu = None;
            self.bookmark_ctx_menu = None;
            self.toc_ctx_menu = None;
            return;
        }
        // 表格右键菜单打开时，不吃通用编辑区菜单；若本帧用户又在空白处右键，
        // 则让通用菜单接管并收起表格菜单。
        if self.table_ctx_menu.is_some() {
            if self.editor.context_menu.is_some() {
                self.table_ctx_menu = None;
            } else {
                return;
            }
        }
        // 图片的右键有专用菜单（本地上传 / 云端覆盖），优先于通用编辑区菜单。
        if self.image_ctx_menu.is_some() {
            self.bookmark_ctx_menu = None;
            self.toc_ctx_menu = None;
            self.image_context_menu(ctx);
            return;
        }
        let Some(pos) = self.editor.context_menu else {
            return;
        };
        // 通用编辑区菜单弹出时，收起之前可能还开着的书签菜单。
        self.bookmark_ctx_menu = None;
        let tab_key = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
        let theme = self.theme.clone();
        let palette = editor_menu_palette(&theme);
        let mut close = false;
        let (menu_kind, menu_title, menu_subtitle) = match self
            .editor
            .context_menu_block
            .and_then(|i| self.doc.blocks.get(i))
        {
            Some(Block::Code { lang, .. }) => {
                let lang = lang.trim();
                let title = if lang.is_empty() {
                    "代码块".to_string()
                } else {
                    format!("代码块 · {lang}")
                };
                (
                    EditorMenuKind::Code,
                    title,
                    "AI 辅助与代码快捷操作".to_string(),
                )
            }
            Some(Block::CodeGroup { items, .. }) => (
                EditorMenuKind::CodeGroup,
                format!("代码组 · {} 组", items.len()),
                "AI 辅助与代码快捷操作".to_string(),
            ),
            Some(Block::Math { tex, source }) => {
                let chem = formula_block_is_chem(tex, source.as_str());
                let label = if chem { "化学公式" } else { "数学公式" };
                (
                    if chem {
                        EditorMenuKind::Chem
                    } else {
                        EditorMenuKind::Math
                    },
                    label.to_string(),
                    "公式块快捷操作".to_string(),
                )
            }
            Some(Block::Div { tag, .. }) if crate::ast::callout_kind(tag).is_some() => (
                EditorMenuKind::Callout,
                "内容提示".to_string(),
                "内容提示框快捷操作".to_string(),
            ),
            _ => (
                EditorMenuKind::General,
                "编辑".to_string(),
                "剪切、粘贴与格式快捷操作".to_string(),
            ),
        };
        let in_code_block = matches!(menu_kind, EditorMenuKind::Code | EditorMenuKind::CodeGroup);

        let area = egui::Area::new(Id::unique(("editor_context_menu", tab_key)))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .constrain(true)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.bg)
                    .stroke(Stroke::new(1.0, palette.border))
                    .corner_radius(12.0)
                    .inner_margin(6.0)
                    .shadow(palette.shadow)
                    .show(ui, |ui| {
                        // 固定菜单宽度。Area 的可用宽度默认是「屏幕剩余宽度」，
                        // 只设 min_width 会让每一行被撑到 600px 以上。
                        ui.set_width(232.0);
                        ui.spacing_mut().item_spacing = egui::vec2(2.0, 1.0);

                        editor_menu_header(
                            ui,
                            &menu_title,
                            &menu_subtitle,
                            menu_kind,
                            &theme,
                            &palette,
                        );
                        menu_separator(ui, &theme);

                        let enabled = self.has_selection();
                        let cut = menu_row(
                            ui,
                            Some(MenuIcon::Cut),
                            "剪切",
                            Some(shortcut("⌘X", "Ctrl+X")),
                            false,
                            enabled,
                            false,
                            &theme,
                        );
                        if cut.clicked() {
                            self.context_action(ContextAction::Cut, ctx);
                            close = true;
                        }

                        let copy = menu_row(
                            ui,
                            Some(MenuIcon::Copy),
                            "拷贝",
                            Some(shortcut("⌘C", "Ctrl+C")),
                            false,
                            enabled,
                            false,
                            &theme,
                        );
                        if copy.clicked() {
                            self.context_action(ContextAction::Copy, ctx);
                            close = true;
                        }

                        let paste = menu_row(
                            ui,
                            Some(MenuIcon::Paste),
                            "粘贴",
                            Some(shortcut("⌘V", "Ctrl+V")),
                            false,
                            true,
                            false,
                            &theme,
                        );
                        if paste.clicked() {
                            self.context_action(ContextAction::Paste, ctx);
                            close = true;
                        }

                        let paste_as = menu_row(
                            ui,
                            Some(MenuIcon::PasteAs),
                            "复制 / 粘贴为…",
                            None,
                            false,
                            true,
                            true,
                            &theme,
                        );
                        egui::Popup::menu(&paste_as)
                            .style(menu_style(&theme))
                            .show(|ui| {
                                ui.set_width(190.0);
                                ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                                for (label, action) in [
                                    ("复制为 Markdown", ContextAction::CopyMarkdown),
                                    ("复制为纯文本", ContextAction::CopyPlain),
                                    ("粘贴为纯文本", ContextAction::PastePlain),
                                ] {
                                    if menu_button_row(ui, label, None, false, &theme) {
                                        self.context_action(action, ctx);
                                        close = true;
                                        ui.close();
                                    }
                                }
                            });

                        menu_separator(ui, &theme);

                        if in_code_block {
                            let ai = menu_row(
                                ui,
                                Some(MenuIcon::Sparkle),
                                "AI 辅助",
                                None,
                                false,
                                true,
                                true,
                                &theme,
                            );
                            egui::Popup::menu(&ai).style(menu_style(&theme)).show(|ui| {
                                ui.set_width(200.0);
                                ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                                let (cap, _) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 24.0),
                                    Sense::hover(),
                                );
                                ui.painter().text(
                                    Pos2::new(cap.left() + 14.0, cap.center().y),
                                    Align2::LEFT_CENTER,
                                    "AI 编程助手 · 即将上线",
                                    FontId::proportional(10.5),
                                    palette.dim,
                                );
                                for label in
                                    ["解释这段代码", "生成注释", "优化代码", "生成单元测试"]
                                {
                                    if menu_icon_button_row(
                                        ui,
                                        Some(MenuIcon::Sparkle),
                                        label,
                                        None,
                                        false,
                                        &theme,
                                    ) {
                                        self.notify(ctx, "正在开发中，请稍后".to_string());
                                        close = true;
                                        ui.close();
                                    }
                                }
                            });
                            menu_separator(ui, &theme);
                        }

                        let paragraph = menu_row(
                            ui,
                            Some(MenuIcon::Paragraph),
                            "段落",
                            None,
                            false,
                            true,
                            true,
                            &theme,
                        );
                        egui::Popup::menu(&paragraph)
                            .style(menu_style(&theme))
                            .show(|ui| {
                                ui.set_width(190.0);
                                ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                                for (label, key, cmd) in [
                                    ("一级标题", "⌘1", Command::H1),
                                    ("二级标题", "⌘2", Command::H2),
                                    ("三级标题", "⌘3", Command::H3),
                                    ("四级标题", "⌘4", Command::H4),
                                    ("五级标题", "⌘5", Command::H5),
                                    ("六级标题", "⌘6", Command::H6),
                                ] {
                                    if menu_button_row(ui, label, Some(key), false, &theme) {
                                        self.execute(cmd, ctx);
                                        close = true;
                                        ui.close();
                                    }
                                }
                                menu_separator(ui, &theme);
                                for (label, key, cmd) in [
                                    ("引用", "⌥⌘Q", Command::Quote),
                                    ("有序列表", "⌥⌘O", Command::Ordered),
                                    ("无序列表", "⌥⌘U", Command::Bullet),
                                    ("任务列表", "⌥⌘X", Command::Task),
                                ] {
                                    if menu_button_row(ui, label, Some(key), false, &theme) {
                                        self.execute(cmd, ctx);
                                        close = true;
                                        ui.close();
                                    }
                                }
                                menu_separator(ui, &theme);
                                let is_paragraph = matches!(
                                    self.doc.blocks.get(self.editor.active),
                                    Some(Block::Paragraph { .. }) | Some(Block::Blank { .. })
                                );
                                if menu_button_row(ui, "段落", Some("⌘0"), is_paragraph, &theme)
                                {
                                    self.execute(Command::Paragraph, ctx);
                                    close = true;
                                    ui.close();
                                }
                            });

                        let format = menu_row(
                            ui,
                            Some(MenuIcon::Format),
                            "格式",
                            None,
                            false,
                            true,
                            true,
                            &theme,
                        );
                        egui::Popup::menu(&format)
                            .style(menu_style(&theme))
                            .show(|ui| {
                                ui.set_width(190.0);
                                ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                                for (label, key, cmd) in [
                                    ("加粗", "⌘B", Command::Bold),
                                    ("斜体", "⌘I", Command::Italic),
                                    ("下划线", "⌘U", Command::Underline),
                                    ("代码", "⌃`", Command::Code),
                                    ("删除线", "⌃⇧`", Command::Strike),
                                    ("高亮", "⇧⌘H", Command::Highlight),
                                ] {
                                    if menu_button_row(ui, label, Some(key), false, &theme) {
                                        self.execute(cmd, ctx);
                                        close = true;
                                        ui.close();
                                    }
                                }
                                menu_separator(ui, &theme);
                                if menu_button_row(ui, "超链接", Some("⌘K"), false, &theme) {
                                    self.execute(Command::Link, ctx);
                                    close = true;
                                    ui.close();
                                }
                                menu_separator(ui, &theme);
                                if menu_button_row(ui, "清除样式", Some("⌘\\"), false, &theme)
                                {
                                    self.execute(Command::ClearFormat, ctx);
                                    close = true;
                                    ui.close();
                                }
                            });

                        let insert = menu_row(
                            ui,
                            Some(MenuIcon::Insert),
                            "插入",
                            None,
                            false,
                            true,
                            true,
                            &theme,
                        );
                        egui::Popup::menu(&insert)
                            .style(menu_style(&theme))
                            .show(|ui| {
                                ui.set_width(190.0);
                                ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                                if menu_button_row(ui, "本地图片", Some("⌃⌘I"), false, &theme)
                                {
                                    self.execute(Command::Image, ctx);
                                    close = true;
                                    ui.close();
                                }
                                if menu_button_row(ui, "锚点（跳转链接）", None, false, &theme)
                                {
                                    self.execute(Command::Anchor, ctx);
                                    close = true;
                                    ui.close();
                                }
                                menu_separator(ui, &theme);
                                let display_formula = crate::render::FormulaInsertKind::Display;
                                for (label, key, cmd) in [
                                    ("代码块", "⌥⌘C", Command::CodeBlock),
                                    (
                                        display_formula.label(),
                                        display_formula.shortcut_hint(),
                                        Command::Math,
                                    ),
                                    ("表格", "⌥⌘T", Command::Table),
                                    ("B 站视频", "", Command::Video),
                                    ("文件", "", Command::Attachment),
                                ] {
                                    if menu_button_row(ui, label, Some(key), false, &theme) {
                                        self.execute(cmd, ctx);
                                        close = true;
                                        ui.close();
                                    }
                                }
                                menu_separator(ui, &theme);
                                if menu_button_row(ui, "水平分割线", Some("⌥⌘-"), false, &theme)
                                {
                                    self.execute(Command::Rule, ctx);
                                    close = true;
                                    ui.close();
                                }
                                if menu_button_row(ui, "在上方插入段落", None, false, &theme)
                                {
                                    self.context_action(ContextAction::ParagraphAbove, ctx);
                                    close = true;
                                    ui.close();
                                }
                                if menu_button_row(ui, "在下方插入段落", None, false, &theme)
                                {
                                    self.context_action(ContextAction::ParagraphBelow, ctx);
                                    close = true;
                                    ui.close();
                                }
                            });

                        let delete_block = match (menu_kind, self.editor.context_menu_block) {
                            (EditorMenuKind::Code, Some(i)) => Some((i, "删除代码块")),
                            (EditorMenuKind::CodeGroup, Some(i)) => Some((i, "删除代码组")),
                            (EditorMenuKind::Math, Some(i)) => Some((i, "删除数学公式")),
                            (EditorMenuKind::Chem, Some(i)) => Some((i, "删除化学公式")),
                            (EditorMenuKind::Callout, Some(i)) => Some((i, "删除内容提示")),
                            _ => None,
                        };
                        if let Some((idx, label)) = delete_block {
                            menu_separator(ui, &theme);
                            if menu_danger_row(ui, label, &theme).clicked() {
                                self.code_delete_confirm = Some(idx);
                                close = true;
                            }
                        }
                    });
            });

        // 点菜单外或按 Esc 关闭。子菜单在独立图层里，点中时也会关闭主菜单，
        // 但动作已经在同一帧执行完毕。
        let rect = area.response.rect;
        // 只用左键判断「点外部关闭」。右键本身也会产生 any_click，若把它算进来，
        // 菜单弹出的同一帧可能因为 Area 首次 sizing/约束而误判为点外面，
        // 表现就是「有时候右键能弹、有时候一闪而过」。
        let clicked_outside = ctx.input(|i| i.pointer.primary_clicked())
            && ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|p| !rect.contains(p));
        if close || clicked_outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.editor.context_menu = None;
            self.editor.context_menu_block = None;
        }
    }

    /// 图片图注编辑弹窗：输入 / 修改说明文字，确定后写回 `<figcaption>`；
    /// 清空后确定等于移除图注。弹窗里用局部变量收集结果，关闭后再改文档，
    /// 避免在闭包里同时借用 `self`。
    pub(super) fn image_caption_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.image_caption_dialog.take() else {
            return;
        };
        let mut open = true;
        let mut submit = false;
        let mut cancel = false;
        let had_caption = self
            .doc
            .blocks
            .get(dlg.block)
            .and_then(block_figure)
            .is_some_and(|f| !f.caption.trim().is_empty());
        let hint = if had_caption {
            "编辑图注文字（清空后确定可移除图注）"
        } else {
            "为这张图片添加图注（例如：图 1：系统整体架构）"
        };
        egui::Window::new("图片图注")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.label(hint);
                ui.add_space(6.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut dlg.text)
                        .desired_width(f32::INFINITY)
                        .hint_text("例如：图 1：系统整体架构"),
                );
                if dlg.focus {
                    resp.request_focus();
                    dlg.focus = false;
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("确定").clicked() {
                        submit = true;
                    }
                    if ui.button("取消").clicked() {
                        cancel = true;
                    }
                });
            });
        if submit {
            if let Some(src) = set_image_caption_source(&self.doc, dlg.block, dlg.no, &dlg.text) {
                let old = self
                    .doc
                    .blocks
                    .get(dlg.block)
                    .map(|b| b.source().to_string());
                if old.as_deref() != Some(src.as_str()) {
                    self.apply_image_source_edit(dlg.block, ImageSourceEdit::Replace(src));
                }
                self.status = if dlg.text.trim().is_empty() {
                    "已移除图注".to_string()
                } else {
                    "已更新图片图注".to_string()
                };
                ctx.request_repaint();
            } else {
                self.notify(
                    ctx,
                    "请选中独立的一张图片后再添加图注（混排正文中的图片暂不支持）".to_string(),
                );
            }
        } else if open && !cancel {
            self.image_caption_dialog = Some(dlg);
        } else {
            ctx.request_repaint();
        }
    }

    /// 图片专用右键菜单：打开 / 上传 / 复制到 / 缩放 / 转换语法 / 删除 /
    /// 剪切 / 拷贝 / 拷贝图片 / 另存为。紫色品牌化卡片 + 图标行 + 悬浮子菜单。
    fn image_context_menu(&mut self, ctx: &egui::Context) {
        let Some(target) = self.image_ctx_menu.clone() else {
            return;
        };
        // 通用菜单本帧可能也记了右键位置，图片菜单优先时直接丢掉它。
        self.editor.context_menu = None;
        self.editor.context_menu_block = None;
        let Some(resolved) = self.image_menu_resolve(&target) else {
            self.image_ctx_menu = None;
            return;
        };
        let ResolvedImage {
            block,
            no,
            alt,
            url,
            width,
            align,
            has_caption,
            is_figure,
        } = resolved;
        let is_data = crate::data_uri::is_data_image(&url);
        let remote = !is_data && crate::image_host::is_remote(&url);
        let local_path = if remote || is_data {
            None
        } else {
            self.image_menu_local_path(&url)
        };
        let thumb = if is_data {
            match self.images.data_uri_async(ctx, &url, true) {
                crate::render::ImageLoad::Ready(t) => Some(t),
                _ => None,
            }
        } else if remote {
            self.images.remote_texture(ctx, &url)
        } else {
            local_path
                .as_deref()
                .and_then(|p| self.images.texture(ctx, p))
        };
        let link_health = if remote {
            self.image_health.get(&url).cloned()
        } else {
            None
        };
        // 只读图片文件头拿原始尺寸，不再为右键菜单整图解码。
        let natural_size = local_path
            .as_deref()
            .and_then(|p| image::image_dimensions(p).ok())
            .or_else(|| {
                thumb.as_ref().map(|t| {
                    let s = t.size();
                    (s[0] as u32, s[1] as u32)
                })
            });
        let syntax = if is_figure {
            ImageSyntax::Html
        } else {
            source_image_syntax(
                self.doc
                    .blocks
                    .get(block)
                    .map(|b| b.source())
                    .unwrap_or_default(),
                no,
            )
            .unwrap_or(ImageSyntax::Markdown)
        };

        let dark = self.theme.kind.is_dark();
        // 与工具栏 / 块加号弹窗共用同一套品牌调色板：浅色白卡、深色蓝黑卡，
        // 强调色统一走主题紫，不再用偏灰的侧栏底色 `theme.panel`。
        let tp = super::paint::ToolbarPalette::from_dark(dark);
        let accent = tp.primary;
        let accent2 = tp.primary2;
        let soft = Color32::from_rgba_unmultiplied(
            accent.r(),
            accent.g(),
            accent.b(),
            if dark { 34 } else { 18 },
        );
        let danger = if dark {
            Color32::from_rgb(248, 113, 113)
        } else {
            Color32::from_rgb(220, 38, 38)
        };
        let shadow = egui::epaint::Shadow {
            offset: [0, 14],
            blur: 38,
            spread: 0,
            color: if dark {
                Color32::from_rgba_unmultiplied(0, 0, 0, 155)
            } else {
                Color32::from_rgba_unmultiplied(28, 36, 78, 62)
            },
        };
        let tab_key = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
        let open_id = Id::unique(("image_ctx_sub_open", tab_key));
        let sub_rect_id = Id::unique(("image_ctx_sub_rect", tab_key));
        let pending_id = Id::unique(("image_ctx_sub_pending", tab_key));
        let prev_open = ctx
            .data(|d| d.get_temp::<u8>(open_id))
            .and_then(|v| match v {
                1 => Some(ImageSubmenu::Scale),
                2 => Some(ImageSubmenu::Syntax),
                3 => Some(ImageSubmenu::Align),
                _ => None,
            });
        let prev_sub_rect = ctx.data(|d| d.get_temp::<egui::Rect>(sub_rect_id));

        let title = if !alt.trim().is_empty() {
            alt.trim().to_string()
        } else {
            image_menu_file_name(&url)
        };
        let mut title_short: String = title.chars().take(14).collect();
        if title.chars().count() > 14 {
            title_short.push('…');
        }
        let kind = if remote {
            "云端图片".to_string()
        } else if local_path.is_some() {
            "本地图片".to_string()
        } else {
            "本地图片 · 未找到".to_string()
        };
        let mut subtitle = kind;
        if let Some((w, h)) = natural_size {
            subtitle.push_str(&format!(" · {w}×{h}"));
        }
        if let Some(w) = width {
            subtitle.push_str(&format!(" · 宽 {w}px"));
        }

        let mut chosen: Option<ImageMenuAction> = None;
        let mut row_scale_rect: Option<egui::Rect> = None;
        let mut row_align_rect: Option<egui::Rect> = None;
        let mut row_convert_rect: Option<egui::Rect> = None;
        let mut row_scale_top = target.pos.y;
        let mut row_align_top = target.pos.y;
        let mut row_convert_top = target.pos.y;

        let area = egui::Area::new(Id::unique(("image_ctx_menu", tab_key)))
            .order(egui::Order::Foreground)
            .fixed_pos(target.pos)
            .constrain(true)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(tp.card)
                    .stroke(Stroke::new(1.0, tp.card_border))
                    .corner_radius(16.0)
                    .inner_margin(8.0)
                    .shadow(shadow)
                    .show(ui, |ui| {
                        ui.set_width(264.0);
                        ui.spacing_mut().item_spacing = egui::vec2(2.0, 1.0);

                        // 顶部预览卡：淡主题紫底 + 大圆角缩略图 + 粗体文件名 + 状态点信息。
                        let (head, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 64.0),
                            Sense::hover(),
                        );
                        let head_fill = if dark {
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 26)
                        } else {
                            super::paint::lerp_color(tp.card, accent, 0.055)
                        };
                        let head_border = Color32::from_rgba_unmultiplied(
                            accent.r(),
                            accent.g(),
                            accent.b(),
                            if dark { 44 } else { 26 },
                        );
                        ui.painter()
                            .rect_filled(head, egui::CornerRadius::same(12), head_fill);
                        ui.painter().rect_stroke(
                            head,
                            egui::CornerRadius::same(12),
                            Stroke::new(1.0, head_border),
                            egui::StrokeKind::Inside,
                        );
                        let thumb_rect = egui::Rect::from_min_size(
                            Pos2::new(head.left() + 10.0, head.center().y - 22.0),
                            Vec2::new(44.0, 44.0),
                        );
                        ui.painter()
                            .rect_filled(thumb_rect, egui::CornerRadius::same(10), soft);
                        if let Some(tex) = &thumb {
                            let ts = tex.size_vec2();
                            let scale = (thumb_rect.width() / ts.x.max(1.0))
                                .min(thumb_rect.height() / ts.y.max(1.0));
                            let draw = egui::Rect::from_center_size(
                                thumb_rect.center(),
                                Vec2::new(ts.x * scale, ts.y * scale),
                            );
                            ui.painter().with_clip_rect(thumb_rect.shrink(1.0)).image(
                                tex.id(),
                                draw,
                                egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            paint_image_menu_glyph(
                                ui.painter(),
                                egui::Rect::from_center_size(
                                    thumb_rect.center(),
                                    Vec2::splat(21.0),
                                ),
                                ImageMenuGlyph::CopyImage,
                                accent2,
                            );
                        }
                        ui.painter().rect_stroke(
                            thumb_rect,
                            egui::CornerRadius::same(10),
                            Stroke::new(
                                1.0,
                                Color32::from_rgba_unmultiplied(
                                    accent.r(),
                                    accent.g(),
                                    accent.b(),
                                    if dark { 58 } else { 38 },
                                ),
                            ),
                            egui::StrokeKind::Inside,
                        );
                        let tx = thumb_rect.right() + 11.0;
                        let title_galley = ui.painter().layout_no_wrap(
                            title_short,
                            FontId::new(13.2, egui::FontFamily::Name("markd-bold".into())),
                            tp.ink,
                        );
                        ui.painter().galley(
                            Pos2::new(tx, head.center().y - 18.0),
                            title_galley,
                            tp.ink,
                        );
                        let sub_galley = ui.painter().layout_no_wrap(
                            subtitle,
                            FontId::new(10.5, egui::FontFamily::Proportional),
                            tp.muted,
                        );
                        let sub_top = head.center().y + 4.0;
                        let status_dot = Pos2::new(tx + 3.0, sub_top + sub_galley.size().y * 0.5);
                        let status_color = if local_path.is_some() || remote {
                            accent
                        } else {
                            danger
                        };
                        ui.painter().circle_filled(status_dot, 2.4, status_color);
                        ui.painter()
                            .galley(Pos2::new(tx + 10.0, sub_top), sub_galley, tp.muted);

                        image_menu_separator(ui, &tp);

                        let paint_row = |ui: &mut egui::Ui,
                                         glyph: ImageMenuGlyph,
                                         label: &str,
                                         danger_row: bool,
                                         arrow: bool|
                         -> egui::Response {
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 32.0),
                                Sense::click(),
                            );
                            let hovered = resp.hovered();
                            let row_id = ui.scope_id().with(("image_menu_row", label));
                            let hover_t =
                                ui.ctx().animate_bool_with_time(row_id, hovered, 0.10) as f32;
                            let tone = if danger_row { danger } else { accent };
                            let hover_alpha = if danger_row {
                                if dark { 58.0 } else { 26.0 }
                            } else if dark {
                                64.0
                            } else {
                                26.0
                            };
                            if hover_t > 0.01 {
                                ui.painter().rect_filled(
                                    rect,
                                    egui::CornerRadius::same(9),
                                    Color32::from_rgba_unmultiplied(
                                        tone.r(),
                                        tone.g(),
                                        tone.b(),
                                        (hover_alpha * hover_t).round() as u8,
                                    ),
                                );
                            }
                            let icon_c = Pos2::new(rect.left() + 20.0, rect.center().y);
                            if hover_t > 0.01 {
                                ui.painter().rect_filled(
                                    egui::Rect::from_center_size(icon_c, Vec2::splat(22.0)),
                                    egui::CornerRadius::same(7),
                                    Color32::from_rgba_unmultiplied(
                                        tone.r(),
                                        tone.g(),
                                        tone.b(),
                                        ((if dark { 42.0 } else { 20.0 }) * hover_t).round() as u8,
                                    ),
                                );
                            }
                            let tc = if danger_row {
                                danger
                            } else {
                                super::paint::lerp_color(tp.ink, accent, hover_t)
                            };
                            let ic = if danger_row {
                                danger
                            } else {
                                super::paint::lerp_color(tp.ink_soft, accent, hover_t)
                            };
                            paint_image_menu_glyph(
                                ui.painter(),
                                egui::Rect::from_center_size(icon_c, Vec2::splat(15.0)),
                                glyph,
                                ic,
                            );
                            ui.painter().text(
                                Pos2::new(rect.left() + 39.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(13.0),
                                tc,
                            );
                            if arrow {
                                let slide = 1.2 * hover_t;
                                let c = Pos2::new(rect.right() - 14.0 + slide, rect.center().y);
                                let sc = super::paint::lerp_color(tp.muted, accent, hover_t);
                                ui.painter().line_segment(
                                    [c + Vec2::new(-1.6, -3.2), c + Vec2::new(1.6, 0.0)],
                                    Stroke::new(1.4, sc),
                                );
                                ui.painter().line_segment(
                                    [c + Vec2::new(1.6, 0.0), c + Vec2::new(-1.6, 3.2)],
                                    Stroke::new(1.4, sc),
                                );
                            }
                            if hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            resp
                        };

                        // 链接失效时菜单顶部先给一条醒目的红色警示，并说明原因（HTTP 404 等）。
                        if let Some(crate::render::ImageLinkHealth::Failed(reason)) = &link_health {
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 36.0),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(
                                rect,
                                egui::CornerRadius::same(10),
                                Color32::from_rgba_unmultiplied(
                                    danger.r(),
                                    danger.g(),
                                    danger.b(),
                                    if dark { 38 } else { 22 },
                                ),
                            );
                            ui.painter().rect_stroke(
                                rect,
                                egui::CornerRadius::same(10),
                                Stroke::new(
                                    1.0,
                                    Color32::from_rgba_unmultiplied(
                                        danger.r(),
                                        danger.g(),
                                        danger.b(),
                                        if dark { 78 } else { 46 },
                                    ),
                                ),
                                egui::StrokeKind::Inside,
                            );
                            let mut short: String = reason.chars().take(22).collect();
                            if reason.chars().count() > 22 {
                                short.push('…');
                            }
                            ui.painter().text(
                                Pos2::new(rect.left() + 12.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                format!("⚠ 图片链接已失效 · {short}"),
                                FontId::proportional(12.0),
                                danger,
                            );
                            resp.on_hover_text(format!("链接检测失败：{reason}\n{url}"));
                            ui.add_space(4.0);
                        }
                        if paint_row(
                            ui,
                            ImageMenuGlyph::Browser,
                            "在浏览器中打开图片…",
                            false,
                            false,
                        )
                        .clicked()
                        {
                            chosen = Some(ImageMenuAction::OpenExternal);
                        }
                        if paint_row(ui, ImageMenuGlyph::Upload, "上传图片", false, false).clicked()
                        {
                            chosen = Some(ImageMenuAction::Upload);
                        }
                        if paint_row(ui, ImageMenuGlyph::Folder, "复制图片到…", false, false)
                            .clicked()
                        {
                            chosen = Some(ImageMenuAction::CopyTo);
                        }
                        let inline_label = if is_data {
                            "取消 Base64 内联（还原为本地图片）"
                        } else {
                            "转为 Base64 内联（data URI）"
                        };
                        if paint_row(ui, ImageMenuGlyph::Code, inline_label, false, false).clicked()
                        {
                            chosen = Some(ImageMenuAction::ToggleInline);
                        }
                        if remote {
                            let (check_label, check_danger) = match &link_health {
                                Some(crate::render::ImageLinkHealth::Checking) => {
                                    ("正在检测图片链接…", false)
                                }
                                Some(crate::render::ImageLinkHealth::Failed(_)) => {
                                    ("重新检测图片链接", true)
                                }
                                _ => ("检测图片链接", false),
                            };
                            if paint_row(
                                ui,
                                ImageMenuGlyph::Browser,
                                check_label,
                                check_danger,
                                false,
                            )
                            .clicked()
                            {
                                chosen = Some(ImageMenuAction::CheckLink);
                            }
                        }
                        let r = paint_row(ui, ImageMenuGlyph::Scale, "缩放图片", false, true);
                        row_scale_rect = Some(r.rect);
                        row_scale_top = r.rect.top();
                        let r = paint_row(ui, ImageMenuGlyph::Align, "图片对齐", false, true);
                        row_align_rect = Some(r.rect);
                        row_align_top = r.rect.top();
                        let r = paint_row(ui, ImageMenuGlyph::Code, "转换图片语法", false, true);
                        row_convert_rect = Some(r.rect);
                        row_convert_top = r.rect.top();
                        let cap_label = if has_caption {
                            "编辑图注…"
                        } else {
                            "添加图注…"
                        };
                        if paint_row(ui, ImageMenuGlyph::Caption, cap_label, false, false).clicked()
                        {
                            chosen = Some(ImageMenuAction::EditCaption);
                        }
                        if has_caption
                            && paint_row(ui, ImageMenuGlyph::Caption, "移除图注", false, false)
                                .clicked()
                        {
                            chosen = Some(ImageMenuAction::RemoveCaption);
                        }
                        if paint_row(ui, ImageMenuGlyph::Trash, "删除图片", true, false).clicked()
                        {
                            chosen = Some(ImageMenuAction::Delete);
                        }

                        image_menu_separator(ui, &tp);

                        if paint_row(ui, ImageMenuGlyph::Cut, "剪切", false, false).clicked() {
                            chosen = Some(ImageMenuAction::Cut);
                        }
                        if paint_row(ui, ImageMenuGlyph::Copy, "拷贝", false, false).clicked() {
                            chosen = Some(ImageMenuAction::CopySyntax);
                        }
                        if paint_row(ui, ImageMenuGlyph::CopyImage, "拷贝图片", false, false)
                            .clicked()
                        {
                            chosen = Some(ImageMenuAction::CopyImage);
                        }

                        image_menu_separator(ui, &tp);

                        if paint_row(ui, ImageMenuGlyph::SaveAs, "将图像另存为…", false, false)
                            .clicked()
                        {
                            chosen = Some(ImageMenuAction::SaveAs);
                        }
                    });
            });
        let main_rect = area.response.rect;
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let hover_sub = if pointer.is_some_and(|p| row_scale_rect.is_some_and(|r| r.contains(p))) {
            Some(ImageSubmenu::Scale)
        } else if pointer.is_some_and(|p| row_convert_rect.is_some_and(|r| r.contains(p))) {
            Some(ImageSubmenu::Syntax)
        } else if pointer.is_some_and(|p| row_align_rect.is_some_and(|r| r.contains(p))) {
            Some(ImageSubmenu::Align)
        } else {
            None
        };
        // 鼠标从箭头行斜着移向子菜单时，会有一两帧落在行间空隙、下一行（甚至
        // 更下面的普通行）上；只认「正在箭头行上 / 已在子菜单矩形内」会让子菜单
        // 在到达前就闪没。这里把「当前子菜单行 → 子菜单」之间的整片漏斗区域都
        // 算作安全通道：只要指针还在通道里就保持当前子菜单打开。
        let prev_row_rect = match prev_open {
            Some(ImageSubmenu::Scale) => row_scale_rect,
            Some(ImageSubmenu::Syntax) => row_convert_rect,
            Some(ImageSubmenu::Align) => row_align_rect,
            None => None,
        };
        let in_sub_rect = |r: egui::Rect, p: Pos2| r.expand(3.0).contains(p);
        let in_prev_sub = pointer
            .zip(prev_sub_rect)
            .is_some_and(|(p, r)| r != egui::Rect::NOTHING && in_sub_rect(r, p));
        let in_travel_corridor = match (pointer, prev_open, prev_row_rect, prev_sub_rect) {
            (Some(p), Some(_), Some(row), Some(sub)) if sub != egui::Rect::NOTHING => {
                let pad = 4.0;
                let y_range_at = |x: f32| -> (f32, f32) {
                    if sub.left() >= row.right() - 2.0 {
                        let t =
                            ((x - row.left()) / (sub.left() - row.left()).max(1.0)).clamp(0.0, 1.0);
                        (
                            row.top() + (sub.top() - row.top()) * t - pad,
                            row.bottom() + (sub.bottom() - row.bottom()) * t + pad,
                        )
                    } else if sub.right() <= row.left() + 2.0 {
                        let t = ((row.right() - x) / (row.right() - sub.right()).max(1.0))
                            .clamp(0.0, 1.0);
                        (
                            row.top() + (sub.top() - row.top()) * t - pad,
                            row.bottom() + (sub.bottom() - row.bottom()) * t + pad,
                        )
                    } else {
                        (
                            row.top().min(sub.top()) - pad,
                            row.bottom().max(sub.bottom()) + pad,
                        )
                    }
                };
                let (x0, x1) = if sub.left() >= row.right() - 2.0 {
                    (row.left() - pad, sub.right() + pad)
                } else {
                    (sub.left() - pad, row.right() + pad)
                };
                if p.x < x0 || p.x > x1 {
                    false
                } else {
                    let (y0, y1) = y_range_at(p.x);
                    p.y >= y0 && p.y <= y1
                }
            }
            _ => false,
        };
        // 已有一个子菜单打开时，直接滑到另一条箭头行（例如从「缩放图片」竖直
        // 移到「转换图片语法」）先等一小会儿再切换；斜着穿过下一行奔向子菜单的
        // 途中经过它不会立刻换内容或关掉。
        let pending = ctx.data(|d| d.get_temp::<(u8, f64)>(pending_id));
        let now = ctx.input(|i| i.time);
        let mut next_pending: Option<(u8, f64)> = None;
        let open_sub = match (hover_sub, prev_open) {
            (Some(s), None) => Some(s),
            (Some(s), Some(prev)) if s == prev => Some(s),
            (Some(s), Some(prev)) => {
                let code = match s {
                    ImageSubmenu::Scale => 1u8,
                    ImageSubmenu::Syntax => 2u8,
                    ImageSubmenu::Align => 3u8,
                };
                let started = pending
                    .filter(|(t, _)| *t == code)
                    .map(|(_, started)| started)
                    .unwrap_or(now);
                if now - started >= 0.12 {
                    Some(s)
                } else {
                    next_pending = Some((code, started));
                    ctx.request_repaint_after(std::time::Duration::from_secs_f32(
                        ((0.12 - (now - started)).max(0.0)) as f32,
                    ));
                    Some(prev)
                }
            }
            (None, Some(prev)) => {
                if in_prev_sub || in_travel_corridor {
                    Some(prev)
                } else {
                    None
                }
            }
            (None, None) => None,
        };
        ctx.data_mut(|d| {
            d.insert_temp(
                open_id,
                match open_sub {
                    Some(ImageSubmenu::Scale) => 1u8,
                    Some(ImageSubmenu::Syntax) => 2u8,
                    Some(ImageSubmenu::Align) => 3u8,
                    None => 0u8,
                },
            );
            match next_pending {
                Some(v) => {
                    d.insert_temp(pending_id, v);
                }
                None => {
                    d.remove::<(u8, f64)>(pending_id);
                }
            }
        });

        let mut sub_rect = egui::Rect::NOTHING;
        if let Some(sub) = open_sub {
            let (anchor_y, sub_w) = match sub {
                ImageSubmenu::Scale => (row_scale_top - 8.0, 184.0),
                ImageSubmenu::Syntax => (row_convert_top - 8.0, 184.0),
                ImageSubmenu::Align => (row_align_top - 8.0, 184.0),
            };
            // 子菜单紧贴主菜单右缘（叠 1px，不留缝），避免指针横移时穿过空白帧；
            // 右侧空间不够时自动翻到左侧。
            let viewport = ctx.viewport_rect();
            let right_x = main_rect.right() - 1.0;
            let left_x = main_rect.left() - sub_w + 1.0;
            let sub_x = if right_x + sub_w <= viewport.right() - 4.0 {
                right_x
            } else if left_x >= viewport.left() + 4.0 {
                left_x
            } else {
                right_x.clamp(
                    viewport.left() + 4.0,
                    (viewport.right() - sub_w - 4.0).max(viewport.left() + 4.0),
                )
            };
            let sub_area = egui::Area::new(Id::unique(("image_ctx_submenu", tab_key)))
                .order(egui::Order::Foreground)
                .fixed_pos(Pos2::new(sub_x, anchor_y))
                .constrain(true)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(tp.card)
                        .stroke(Stroke::new(1.0, tp.card_border))
                        .corner_radius(14.0)
                        .inner_margin(8.0)
                        .shadow(shadow)
                        .show(ui, |ui| {
                            ui.set_width(sub_w);
                            ui.spacing_mut().item_spacing = egui::vec2(2.0, 1.0);
                            let paint_sub_row = |ui: &mut egui::Ui,
                                                 label: &str,
                                                 checked: bool,
                                                 hint: Option<&str>|
                             -> egui::Response {
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), 31.0),
                                    Sense::click(),
                                );
                                let hovered = resp.hovered();
                                let row_id = ui.scope_id().with(("image_sub_row", label));
                                let hover_t =
                                    ui.ctx().animate_bool_with_time(row_id, hovered, 0.10) as f32;
                                if hover_t > 0.01 {
                                    ui.painter().rect_filled(
                                        rect,
                                        egui::CornerRadius::same(8),
                                        Color32::from_rgba_unmultiplied(
                                            accent.r(),
                                            accent.g(),
                                            accent.b(),
                                            ((if dark { 64.0 } else { 26.0 }) * hover_t).round()
                                                as u8,
                                        ),
                                    );
                                }
                                let tc = super::paint::lerp_color(tp.ink, accent, hover_t);
                                ui.painter().text(
                                    Pos2::new(rect.left() + 10.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    label,
                                    FontId::proportional(12.8),
                                    tc,
                                );
                                if let Some(h) = hint {
                                    ui.painter().text(
                                        Pos2::new(rect.right() - 10.0, rect.center().y),
                                        Align2::RIGHT_CENTER,
                                        h,
                                        FontId::proportional(10.5),
                                        tp.muted,
                                    );
                                }
                                if checked {
                                    let c = Pos2::new(rect.right() - 12.0, rect.center().y);
                                    ui.painter().line_segment(
                                        [c + Vec2::new(-4.0, 0.0), c + Vec2::new(-1.0, 3.0)],
                                        Stroke::new(1.7, accent),
                                    );
                                    ui.painter().line_segment(
                                        [c + Vec2::new(-1.0, 3.0), c + Vec2::new(4.5, -3.5)],
                                        Stroke::new(1.7, accent),
                                    );
                                }
                                if hovered {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                resp
                            };
                            match sub {
                                ImageSubmenu::Scale => {
                                    let nat = natural_size
                                        .map(|(w, _)| w)
                                        .or(width)
                                        .unwrap_or(600)
                                        .max(1);
                                    for (label, pct) in
                                        [("25%", 25u32), ("50%", 50), ("75%", 75), ("100%", 100)]
                                    {
                                        let target_w =
                                            ((nat as f64 * pct as f64) / 100.0).round().max(16.0)
                                                as u32;
                                        let checked = width == Some(target_w);
                                        if paint_sub_row(ui, label, checked, None).clicked() {
                                            chosen =
                                                Some(ImageMenuAction::ScaleWidth(Some(target_w)));
                                        }
                                    }
                                    let fit_w = ((ctx.viewport_rect().width() * 0.55).round()
                                        as u32)
                                        .max(120);
                                    if paint_sub_row(ui, "适应窗口", width == Some(fit_w), None)
                                        .clicked()
                                    {
                                        chosen = Some(ImageMenuAction::ScaleWidth(Some(fit_w)));
                                    }
                                    if paint_sub_row(ui, "原始大小", width.is_none(), None)
                                        .clicked()
                                    {
                                        chosen = Some(ImageMenuAction::ScaleWidth(None));
                                    }
                                }
                                ImageSubmenu::Syntax => {
                                    for syn in [ImageSyntax::Markdown, ImageSyntax::Html] {
                                        let label = match syn {
                                            ImageSyntax::Markdown => "Markdown 图片",
                                            ImageSyntax::Html => "HTML 图片",
                                        };
                                        if paint_sub_row(ui, label, syntax == syn, None).clicked() {
                                            chosen = Some(ImageMenuAction::Convert(syn));
                                        }
                                    }
                                }
                                ImageSubmenu::Align => {
                                    for a in [
                                        crate::ast::Align::Left,
                                        crate::ast::Align::Center,
                                        crate::ast::Align::Right,
                                    ] {
                                        if paint_sub_row(ui, align_label(a), align == a, None)
                                            .clicked()
                                        {
                                            chosen = Some(ImageMenuAction::SetAlign(a));
                                        }
                                    }
                                }
                            }
                        });
                });
            sub_rect = sub_area.response.rect;
        }
        ctx.data_mut(|d| d.insert_temp(sub_rect_id, sub_rect));

        let clicked_outside = ctx.input(|i| i.pointer.primary_clicked())
            && pointer.is_some_and(|p| !main_rect.contains(p) && !sub_rect.contains(p));
        let escaped = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if chosen.is_some() || clicked_outside || escaped {
            self.image_ctx_menu = None;
            ctx.data_mut(|d| {
                d.insert_temp(open_id, 0u8);
                d.remove::<egui::Rect>(sub_rect_id);
                d.remove::<(u8, f64)>(pending_id);
            });
        }
        if let Some(action) = chosen {
            self.run_image_menu_action(ctx, block, no, &url, action);
        }
    }

    /// 图片右键菜单的目标解析：优先使用事件带来的 (块号, 序号)；文档已改动导致
    /// 对不上时按 URL 在文档里找第一张相同的图，避免菜单对着空白文档操作。
    fn image_menu_resolve(&self, target: &ImageMenuTarget) -> Option<ResolvedImage> {
        fn image_in_block(block: &Block, no: usize, bi: usize) -> Option<ResolvedImage> {
            if let Block::Div { tag, source, .. } = block
                && crate::ast::is_figure_tag(tag)
            {
                let fig = crate::ast::figure_info(source.as_str())?;
                return (no == 0).then(|| ResolvedImage {
                    block: bi,
                    no: 0,
                    alt: fig.alt,
                    url: fig.url,
                    width: fig.width,
                    align: fig.align,
                    has_caption: !fig.caption.trim().is_empty(),
                    is_figure: true,
                });
            }
            let Block::Paragraph { content, .. } = block else {
                return None;
            };
            let (alt, url, width) = content
                .iter()
                .filter_map(|i| match i {
                    crate::ast::Inline::Image { alt, url, width } => {
                        Some((alt.clone(), url.clone(), *width))
                    }
                    _ => None,
                })
                .nth(no)?;
            Some(ResolvedImage {
                block: bi,
                no,
                alt,
                url,
                width,
                align: crate::ast::Align::Center,
                has_caption: false,
                is_figure: false,
            })
        }
        if let Some(b) = self.doc.blocks.get(target.block)
            && let Some(img) = image_in_block(b, target.no, target.block)
            && img.url == target.url
        {
            return Some(img);
        }
        for (bi, b) in self.doc.blocks.iter().enumerate() {
            if let Some(img) = image_in_block(b, target.no, bi)
                && img.url == target.url
            {
                return Some(img);
            }
            // 块号可能因编辑漂移（例如 figure 整个块重写）；不限定序号再找一遍。
            if target.no != 0
                && let Some(img) = image_in_block(b, 0, bi)
                && img.url == target.url
            {
                return Some(img);
            }
        }
        None
    }

    fn image_menu_local_path(&self, url: &str) -> Option<PathBuf> {
        if crate::image_host::is_remote(url) {
            return None;
        }
        let base = self.doc.path.as_deref().and_then(|p| p.parent());
        crate::workspace::resolve(base, url).filter(|p| p.is_file())
    }

    fn image_menu_read_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        if crate::data_uri::is_data_image(url) {
            crate::data_uri::decode_data_uri(url)
                .map(|d| d.bytes)
                .ok_or_else(|| "Base64 内联图片无法解码".to_string())
        } else if crate::image_host::is_remote(url) {
            crate::image_host::fetch_remote_bytes(url)
        } else {
            let path = self
                .image_menu_local_path(url)
                .ok_or_else(|| format!("找不到本地图片：{url}"))?;
            std::fs::read(&path).map_err(|e| format!("读取图片失败：{e}"))
        }
    }

    fn apply_image_source_edit(&mut self, block: usize, edit: ImageSourceEdit) {
        self.doc.record();
        match edit {
            ImageSourceEdit::Replace(src) => {
                self.doc.edit_block(block, &src);
            }
            ImageSourceEdit::Remove => {
                let was_before_active = block < self.editor.active;
                if self.doc.blocks.len() <= 1 {
                    self.doc.edit_block(0, "");
                } else {
                    self.doc.remove_block(block);
                    if was_before_active && self.editor.active > 0 {
                        self.editor.active -= 1;
                    }
                    let n = self.doc.blocks.len();
                    self.editor.active = self.editor.active.min(n.saturating_sub(1));
                }
            }
        }
        self.on_changed();
    }

    fn run_image_menu_action(
        &mut self,
        ctx: &egui::Context,
        block: usize,
        no: usize,
        url: &str,
        action: ImageMenuAction,
    ) {
        match action {
            ImageMenuAction::OpenExternal => {
                if crate::data_uri::is_data_image(url) {
                    match crate::data_uri::decode_data_uri(url) {
                        Some(dec) => {
                            use std::hash::{Hash, Hasher};
                            let mut h = std::collections::hash_map::DefaultHasher::new();
                            url.hash(&mut h);
                            let ext = crate::data_uri::ext_for_mime(&dec.mime);
                            let tmp = std::env::temp_dir()
                                .join(format!("markd-inline-{:x}.{ext}", h.finish()));
                            match std::fs::write(&tmp, dec.bytes) {
                                Ok(()) => match super::tabs::open_with_default_app(&tmp) {
                                    Ok(()) => {
                                        self.status = format!("已打开内联图片：{}", tmp.display())
                                    }
                                    Err(e) => self.notify(ctx, format!("打开内联图片失败：{e}")),
                                },
                                Err(e) => self.notify(ctx, format!("写出内联图片失败：{e}")),
                            }
                        }
                        None => self.notify(ctx, "Base64 内联图片无法解码".to_string()),
                    }
                } else if crate::image_host::is_remote(url) {
                    super::tabs::open_external_url(url);
                    self.status = format!("已在浏览器中打开图片：{url}");
                } else if let Some(path) = self.image_menu_local_path(url) {
                    match super::tabs::open_with_default_app(&path) {
                        Ok(()) => self.status = format!("已打开图片：{}", path.display()),
                        Err(e) => self.notify(ctx, format!("打开图片失败：{e}")),
                    }
                } else {
                    self.notify(ctx, format!("找不到本地图片：{url}"));
                }
            }
            ImageMenuAction::Upload => {
                self.reupload_image(url, ctx);
            }
            ImageMenuAction::ToggleInline => {
                self.toggle_image_inline(url, ctx);
            }
            ImageMenuAction::CheckLink => {
                self.check_single_image_link(url, ctx);
            }
            ImageMenuAction::CopyTo => {
                let Some(dir) = rfd::FileDialog::new()
                    .set_title("复制图片到…")
                    .pick_folder()
                else {
                    return;
                };
                let name = image_menu_file_name(url);
                let dest = unique_image_dest(&dir, &name);
                match self.image_menu_read_bytes(url) {
                    Ok(bytes) => match std::fs::write(&dest, bytes) {
                        Ok(()) => {
                            self.status = format!("已复制图片到：{}", dest.display());
                            self.notify(ctx, format!("已复制图片到：{}", dest.display()));
                        }
                        Err(e) => self.notify(ctx, format!("复制图片失败：{e}")),
                    },
                    Err(e) => self.notify(ctx, e),
                }
            }
            ImageMenuAction::ScaleWidth(width) => {
                if let Some(src) = set_image_width_source(&self.doc, block, no, width) {
                    self.apply_image_source_edit(block, ImageSourceEdit::Replace(src));
                    self.status = match width {
                        Some(w) => format!("图片宽度：{w}px"),
                        None => "图片已恢复原始大小".to_string(),
                    };
                    ctx.request_repaint();
                }
            }
            ImageMenuAction::SetAlign(align) => {
                if let Some(src) = set_image_align_source(&self.doc, block, no, align) {
                    let old = self.doc.blocks.get(block).map(|b| b.source().to_string());
                    if old.as_deref() != Some(src.as_str()) {
                        self.apply_image_source_edit(block, ImageSourceEdit::Replace(src));
                    }
                    self.status = format!("图片对齐：{}", align_label(align));
                    ctx.request_repaint();
                } else {
                    self.notify(ctx, "请选中独立的一张图片后再调整对齐".to_string());
                }
            }
            ImageMenuAction::EditCaption => {
                let current = self
                    .doc
                    .blocks
                    .get(block)
                    .and_then(block_figure)
                    .map(|f| f.caption)
                    .unwrap_or_default();
                self.image_caption_dialog = Some(ImageCaptionDialog {
                    block,
                    no,
                    text: current,
                    focus: true,
                });
                ctx.request_repaint();
            }
            ImageMenuAction::RemoveCaption => {
                if let Some(src) = set_image_caption_source(&self.doc, block, no, "") {
                    self.apply_image_source_edit(block, ImageSourceEdit::Replace(src));
                    self.status = "已移除图注".to_string();
                    ctx.request_repaint();
                }
            }
            ImageMenuAction::Convert(syntax) => {
                if let Some(src) = convert_image_syntax_source(&self.doc, block, no, syntax) {
                    self.apply_image_source_edit(block, ImageSourceEdit::Replace(src));
                    self.status = format!("已转换为 {} 图片语法", syntax.label());
                    ctx.request_repaint();
                } else {
                    self.notify(
                        ctx,
                        "带图注或对齐的图片无法转换为 Markdown 语法，请先移除图注并恢复居中"
                            .to_string(),
                    );
                }
            }
            ImageMenuAction::Delete => {
                if let Some(edit) = delete_image_source(&self.doc, block, no) {
                    self.apply_image_source_edit(block, edit);
                    self.status = "已删除图片".to_string();
                    ctx.request_repaint();
                }
            }
            ImageMenuAction::Cut => {
                if let Some(token) = image_source_token(&self.doc, block, no) {
                    if let Some(edit) = delete_image_source(&self.doc, block, no) {
                        ctx.copy_text(token);
                        self.apply_image_source_edit(block, edit);
                        self.status = "已剪切图片".to_string();
                        self.notify(ctx, "已剪切图片".to_string());
                        ctx.request_repaint();
                    }
                }
            }
            ImageMenuAction::CopySyntax => {
                if let Some(token) = image_source_token(&self.doc, block, no) {
                    ctx.copy_text(token);
                    self.status = "已拷贝图片语法".to_string();
                    self.notify(ctx, "已拷贝图片语法".to_string());
                }
            }
            ImageMenuAction::CopyImage => match self.image_menu_read_bytes(url) {
                Ok(bytes) => match image::load_from_memory(&bytes) {
                    Ok(dyn_img) => {
                        let rgba = dyn_img.to_rgba8();
                        let (w, h) = rgba.dimensions();
                        let res = arboard::Clipboard::new().and_then(|mut clip| {
                            clip.set_image(arboard::ImageData {
                                width: w as usize,
                                height: h as usize,
                                bytes: std::borrow::Cow::Owned(rgba.into_raw()),
                            })
                        });
                        match res {
                            Ok(()) => {
                                self.status = "已拷贝图片到剪贴板".to_string();
                                self.notify(ctx, "已拷贝图片到剪贴板".to_string());
                            }
                            Err(e) => self.notify(ctx, format!("拷贝图片失败：{e}")),
                        }
                    }
                    Err(e) => self.notify(ctx, format!("图片无法解码：{e}")),
                },
                Err(e) => self.notify(ctx, e),
            },
            ImageMenuAction::SaveAs => {
                let name = image_menu_file_name(url);
                let Some(path) = rfd::FileDialog::new()
                    .set_title("将图像另存为…")
                    .set_file_name(&name)
                    .save_file()
                else {
                    return;
                };
                match self.image_menu_read_bytes(url) {
                    Ok(bytes) => match std::fs::write(&path, bytes) {
                        Ok(()) => {
                            self.status = format!("图片已另存为：{}", path.display());
                            self.notify(ctx, format!("图片已另存为：{}", path.display()));
                        }
                        Err(e) => self.notify(ctx, format!("保存图片失败：{e}")),
                    },
                    Err(e) => self.notify(ctx, e),
                }
            }
        }
    }

    /// 正文书签标记的右键菜单：顶部显示书签位置摘要，下面提供「管理书签」
    /// 与「删除书签」。配色跟随紫色书签主题，删除项用主题化的危险红色。
    pub(super) fn bookmark_context_menu(&mut self, ctx: &egui::Context) {
        if self.home {
            self.bookmark_ctx_menu = None;
            return;
        }
        let Some((id, pos)) = self.bookmark_ctx_menu.clone() else {
            return;
        };
        // 其他专用菜单优先时先收起自己，避免叠层。
        if self.editor.context_menu.is_some()
            || self.image_ctx_menu.is_some()
            || self.table_ctx_menu.is_some()
        {
            self.bookmark_ctx_menu = None;
            return;
        }
        let theme = self.theme.clone();
        let dark = theme.kind.is_dark();
        let accent = theme.bookmark_color();
        let accent2 = theme.bookmark_color2();
        let soft = Color32::from_rgba_unmultiplied(
            accent.r(),
            accent.g(),
            accent.b(),
            if dark { 46 } else { 24 },
        );
        let soft_hover = Color32::from_rgba_unmultiplied(
            accent.r(),
            accent.g(),
            accent.b(),
            if dark { 72 } else { 44 },
        );
        let danger = if dark {
            Color32::from_rgb(248, 113, 113)
        } else {
            Color32::from_rgb(220, 38, 38)
        };
        let danger_hover = Color32::from_rgba_unmultiplied(
            danger.r(),
            danger.g(),
            danger.b(),
            if dark { 42 } else { 24 },
        );
        let Some(info) = crate::anchor::bookmarks(&self.doc.blocks)
            .into_iter()
            .find(|b| b.id == id)
        else {
            // 文档已切换 / 书签已被别处删除：不再显示过期菜单。
            self.bookmark_ctx_menu = None;
            return;
        };
        let title = format!("书签 · 第 {} 行", info.line);
        let mut snip: String = info.snippet.chars().take(18).collect();
        if info.snippet.chars().count() > 18 {
            snip.push('…');
        }
        let subtitle = format!("列 {} · {}", info.col, snip);
        let mut manage = false;
        let mut delete = false;

        let area = egui::Area::new(Id::unique("bookmark_ctx_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .constrain(true)
            .show(ctx, |ui| {
                egui::Frame::menu(ui.style())
                    .fill(theme.panel)
                    .stroke(Stroke::new(1.0, theme.border))
                    .corner_radius(10.0)
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.set_width(220.0);
                        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);

                        // 顶部摘要：紫色圆角书签图标 + 行号 / 摘要。
                        let (head, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 48.0),
                            Sense::hover(),
                        );
                        let icon = Rect::from_min_size(
                            Pos2::new(head.left() + 7.0, head.center().y - 14.0),
                            Vec2::splat(28.0),
                        );
                        ui.painter()
                            .rect_filled(icon, egui::CornerRadius::same(8), soft);
                        paint_bookmark_solid(ui.painter(), icon.center(), 16.0, accent2);
                        ui.painter().text(
                            Pos2::new(icon.right() + 10.0, head.top() + 16.0),
                            Align2::LEFT_CENTER,
                            &title,
                            FontId::proportional(12.5),
                            theme.text,
                        );
                        ui.painter().text(
                            Pos2::new(icon.right() + 10.0, head.top() + 33.0),
                            Align2::LEFT_CENTER,
                            &subtitle,
                            FontId::proportional(10.5),
                            theme.dim,
                        );

                        menu_separator(ui, &theme);

                        // 「管理书签」：沿用书签紫色悬浮底。
                        let (row, resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 30.0),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(row, egui::CornerRadius::same(6), soft_hover);
                        }
                        let tint = if resp.hovered() { accent2 } else { accent };
                        let ico = Rect::from_center_size(
                            Pos2::new(row.left() + 17.0, row.center().y),
                            Vec2::splat(14.0),
                        );
                        paint_bookmark_outline(ui.painter(), ico, tint);
                        ui.painter().text(
                            Pos2::new(row.left() + 34.0, row.center().y),
                            Align2::LEFT_CENTER,
                            "管理书签",
                            FontId::proportional(13.0),
                            if resp.hovered() { accent2 } else { theme.text },
                        );
                        if resp.clicked() {
                            manage = true;
                        }

                        // 「删除书签」：危险色 + 垃圾桶图标。
                        let (row, resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 30.0),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                row,
                                egui::CornerRadius::same(6),
                                danger_hover,
                            );
                        }
                        let ico = Rect::from_center_size(
                            Pos2::new(row.left() + 17.0, row.center().y),
                            Vec2::splat(14.0),
                        );
                        paint_trash_icon(ui.painter(), ico, danger);
                        ui.painter().text(
                            Pos2::new(row.left() + 34.0, row.center().y),
                            Align2::LEFT_CENTER,
                            "删除书签",
                            FontId::proportional(13.0),
                            danger,
                        );
                        if resp.clicked() {
                            delete = true;
                        }
                    });
            });

        // 点击菜单外部 / 右键别处 / Esc 关闭。
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let clicked_outside = ctx.input(|i| i.pointer.primary_clicked())
            && pointer.is_some_and(|p| !area.response.rect.contains(p));
        let secondary_outside = ctx.input(|i| i.pointer.secondary_clicked())
            && pointer.is_some_and(|p| !area.response.rect.contains(p));
        if clicked_outside || secondary_outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.bookmark_ctx_menu = None;
        }
        if manage {
            self.bookmark_ctx_menu = None;
            self.open_bookmark_dialog(Some(id.clone()));
        }
        if delete {
            self.bookmark_ctx_menu = None;
            if editor::remove_bookmark(&mut self.doc, &id).is_some() {
                self.on_changed();
                if self.bookmark_dialog.selected.as_deref() == Some(id.as_str()) {
                    self.bookmark_dialog.selected = None;
                }
                self.status = "已删除书签".to_string();
                ctx.request_repaint();
            }
        }
    }

    /// 目录卡片的右键菜单：整卡折叠 / 展开、一键展开或折叠全部三级子标题、删除目录。
    /// 配色跟随当前紫色主题，与书签右键菜单保持同一套视觉语言。
    pub(super) fn toc_context_menu(&mut self, ctx: &egui::Context) {
        if self.home {
            self.toc_ctx_menu = None;
            return;
        }
        let Some((idx, pos)) = self.toc_ctx_menu else {
            return;
        };
        // 目录块已切走 / 被删除 / 变成其它块时不再显示过期菜单。
        if !matches!(self.doc.blocks.get(idx), Some(Block::Toc { .. })) {
            self.toc_ctx_menu = None;
            return;
        }
        // 其它专用菜单优先时收起自己，避免叠层。
        if self.editor.context_menu.is_some()
            || self.image_ctx_menu.is_some()
            || self.bookmark_ctx_menu.is_some()
            || self.table_ctx_menu.is_some()
        {
            self.toc_ctx_menu = None;
            return;
        }

        let theme = self.theme.clone();
        let dark = theme.kind.is_dark();
        let accent = theme.accent;
        let accent2 = theme.accent.lerp_to_gamma(theme.text, 0.18);
        let soft = Color32::from_rgba_unmultiplied(
            accent.r(),
            accent.g(),
            accent.b(),
            if dark { 46 } else { 24 },
        );
        let soft_hover = Color32::from_rgba_unmultiplied(
            accent.r(),
            accent.g(),
            accent.b(),
            if dark { 72 } else { 42 },
        );
        let danger = if dark {
            Color32::from_rgb(248, 113, 113)
        } else {
            Color32::from_rgb(220, 38, 38)
        };
        let danger_hover = Color32::from_rgba_unmultiplied(
            danger.r(),
            danger.g(),
            danger.b(),
            if dark { 42 } else { 24 },
        );

        let count = self.outline.iter().filter(|it| it.level <= 3).count();
        let folded = markd_ui_render::render::toc_is_folded(ctx, idx);
        let (can_expand, can_collapse) =
            markd_ui_render::render::toc_children_fold_state(ctx, idx, &self.outline);
        let title = format!("目录 · {count} 项");
        let subtitle = if folded {
            "已折叠 · 点击标题行可展开"
        } else {
            "已展开 · 右键快捷操作"
        };

        let mut clicked_row: Option<usize> = None;
        let area = egui::Area::new(Id::unique("toc_ctx_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .constrain(true)
            .show(ctx, |ui| {
                egui::Frame::menu(ui.style())
                    .fill(theme.panel)
                    .stroke(Stroke::new(1.0, theme.border))
                    .corner_radius(10.0)
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.set_width(234.0);
                        ui.style_mut().interaction.selectable_labels = false;
                        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);

                        // 顶部摘要：紫色圆角目录图标 + 条目数 / 折叠状态。
                        let (head, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 50.0),
                            Sense::hover(),
                        );
                        let icon = Rect::from_min_size(
                            Pos2::new(head.left() + 7.0, head.center().y - 14.0),
                            Vec2::splat(28.0),
                        );
                        ui.painter()
                            .rect_filled(icon, egui::CornerRadius::same(8), soft);
                        // 目录图标：三行圆点 + 横线。
                        for (i, (indent, short)) in [(0.0f32, 7.0f32), (2.0, 8.0), (0.0, 6.0)]
                            .into_iter()
                            .enumerate()
                        {
                            let cy = icon.top() + 9.0 + i as f32 * 5.0;
                            let dot = Pos2::new(icon.left() + 8.0 + indent, cy);
                            ui.painter().circle_filled(dot, 1.0, accent2);
                            let line = Rect::from_min_size(
                                Pos2::new(dot.x + 3.0, cy - 0.75),
                                Vec2::new(short, 1.5),
                            );
                            ui.painter()
                                .rect_filled(line, egui::CornerRadius::same(1), accent2);
                        }
                        ui.painter().text(
                            Pos2::new(icon.right() + 10.0, head.top() + 16.0),
                            Align2::LEFT_CENTER,
                            &title,
                            FontId::proportional(12.5),
                            theme.text,
                        );
                        ui.painter().text(
                            Pos2::new(icon.right() + 10.0, head.top() + 34.0),
                            Align2::LEFT_CENTER,
                            subtitle,
                            FontId::proportional(10.5),
                            theme.dim,
                        );

                        menu_separator(ui, &theme);

                        let mut row = |ui: &mut egui::Ui,
                                       row_id: usize,
                                       label: &str,
                                       enabled: bool,
                                       danger_row: bool|
                         -> bool {
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 30.0),
                                Sense::click(),
                            );
                            let hovered = enabled && resp.hovered();
                            if hovered {
                                let bg = if danger_row { danger_hover } else { soft_hover };
                                ui.painter()
                                    .rect_filled(rect, egui::CornerRadius::same(6), bg);
                                // 悬停时左侧亮起一小段主题色竖条，和目录卡片呼应。
                                ui.painter().rect_filled(
                                    Rect::from_min_size(
                                        Pos2::new(rect.left() + 2.0, rect.top() + 7.0),
                                        egui::vec2(2.0, 16.0),
                                    ),
                                    egui::CornerRadius::same(1),
                                    if danger_row { danger } else { accent },
                                );
                            }
                            let text_color = if danger_row {
                                danger
                            } else if !enabled {
                                theme.dim.gamma_multiply(0.55)
                            } else if hovered {
                                accent
                            } else {
                                theme.text
                            };
                            let icon_color = if danger_row {
                                danger
                            } else if !enabled {
                                theme.dim.gamma_multiply(0.5)
                            } else if hovered {
                                accent
                            } else {
                                theme.dim
                            };
                            let ico = Rect::from_center_size(
                                Pos2::new(rect.left() + 19.0, rect.center().y),
                                Vec2::splat(14.0),
                            );
                            match row_id {
                                0 => {
                                    // 折叠 / 展开：小卡片 + 折角箭头。
                                    let angle = if folded {
                                        0.0
                                    } else {
                                        std::f32::consts::FRAC_PI_2
                                    };
                                    let c = ico.center();
                                    let (s, co) = (angle.sin(), angle.cos());
                                    let rp = |dx: f32, dy: f32| -> Pos2 {
                                        c + Vec2::new(dx * co - dy * s, dx * s + dy * co)
                                    };
                                    ui.painter().line_segment(
                                        [rp(-2.4, -3.2), rp(0.8, 0.0)],
                                        Stroke::new(1.5, icon_color),
                                    );
                                    ui.painter().line_segment(
                                        [rp(0.8, 0.0), rp(-2.4, 3.2)],
                                        Stroke::new(1.5, icon_color),
                                    );
                                }
                                1 | 2 => {
                                    // 展开 / 折叠全部子标题：三行列表 + 右侧小箭头。
                                    for i in 0..3 {
                                        let cy = ico.top() + 3.0 + i as f32 * 4.0;
                                        let line = Rect::from_min_size(
                                            Pos2::new(ico.left() + 1.0, cy - 0.75),
                                            Vec2::new(if i == 1 { 7.0 } else { 9.0 }, 1.5),
                                        );
                                        ui.painter().rect_filled(
                                            line,
                                            egui::CornerRadius::same(1),
                                            icon_color,
                                        );
                                    }
                                    let c = Pos2::new(ico.right() - 2.5, ico.center().y);
                                    if row_id == 1 {
                                        // 展开：向下箭头。
                                        ui.painter().line_segment(
                                            [c + Vec2::new(-2.2, -1.2), c + Vec2::new(0.0, 1.2)],
                                            Stroke::new(1.4, icon_color),
                                        );
                                        ui.painter().line_segment(
                                            [c + Vec2::new(0.0, 1.2), c + Vec2::new(2.2, -1.2)],
                                            Stroke::new(1.4, icon_color),
                                        );
                                    } else {
                                        // 折叠：向右箭头。
                                        ui.painter().line_segment(
                                            [c + Vec2::new(-1.0, -2.2), c + Vec2::new(1.2, 0.0)],
                                            Stroke::new(1.4, icon_color),
                                        );
                                        ui.painter().line_segment(
                                            [c + Vec2::new(1.2, 0.0), c + Vec2::new(-1.0, 2.2)],
                                            Stroke::new(1.4, icon_color),
                                        );
                                    }
                                }
                                _ => paint_trash_icon(ui.painter(), ico, danger),
                            }
                            let label_color = if !enabled {
                                text_color
                            } else if danger_row {
                                danger
                            } else {
                                text_color
                            };
                            ui.painter().text(
                                Pos2::new(rect.left() + 38.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(13.0),
                                label_color,
                            );
                            if enabled && resp.clicked() {
                                clicked_row = Some(row_id);
                            }
                            hovered
                        };

                        let fold_label = if folded {
                            "展开目录"
                        } else {
                            "折叠目录"
                        };
                        row(ui, 0, fold_label, true, false);
                        row(ui, 1, "展开全部三级标题", can_expand, false);
                        row(ui, 2, "折叠全部三级标题", can_collapse, false);
                        menu_separator(ui, &theme);
                        row(ui, 3, "删除目录", true, true);
                    });
            });

        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let clicked_outside = ctx.input(|i| i.pointer.primary_clicked())
            && pointer.is_some_and(|p| !area.response.rect.contains(p));
        let secondary_outside = ctx.input(|i| i.pointer.secondary_clicked())
            && pointer.is_some_and(|p| !area.response.rect.contains(p));
        let escaped = ctx.input(|i| i.key_pressed(egui::Key::Escape));

        if clicked_row.is_some() || clicked_outside || secondary_outside || escaped {
            self.toc_ctx_menu = None;
        }
        match clicked_row {
            Some(0) => {
                markd_ui_render::render::toc_set_folded(ctx, idx, !folded);
                ctx.request_repaint();
            }
            Some(1) => {
                markd_ui_render::render::toc_set_all_children_open(ctx, idx, &self.outline, true);
                // 展开全部子标题时顺手把整卡展开，避免「点了展开却看不到」。
                markd_ui_render::render::toc_set_folded(ctx, idx, false);
                ctx.request_repaint();
            }
            Some(2) => {
                markd_ui_render::render::toc_set_all_children_open(ctx, idx, &self.outline, false);
                ctx.request_repaint();
            }
            Some(3) => {
                // 删除目录块，保留撤销记录；只剩这一块时退化成空段落。
                let was_before_active = idx < self.editor.active;
                self.doc.record();
                if self.doc.blocks.len() <= 1 {
                    self.doc.edit_block(idx, "");
                } else {
                    self.doc.remove_block(idx);
                }
                let n = self.doc.blocks.len();
                if was_before_active && self.editor.active > 0 {
                    self.editor.active -= 1;
                }
                self.editor.active = self.editor.active.min(n.saturating_sub(1));
                self.on_changed();
                self.status = "已删除目录".to_string();
                ctx.request_repaint();
            }
            _ => {}
        }
    }

    fn has_selection(&self) -> bool {
        self.editor.cross_sel.is_some()
            || self.editor.table_sel.is_some()
            || editor::selection_text(&self.doc, &self.editor).is_some()
    }

    fn context_action(&mut self, action: ContextAction, ctx: &egui::Context) {
        match action {
            ContextAction::Cut => {
                // 只选了表格单元格时 cut_selection 不会改文档（删格子容易连带破坏表格），
                // 提示语也要跟着改成「已复制」，否则用户以为行被删掉了。
                let cells_only = self.editor.cross_sel.is_none() && self.editor.table_sel.is_some();
                let html = self.selection_html();
                // 文本备选要 Markdown 源码（不是去掉标记的所见文本），剪切后粘回
                // 编辑区才能保住格式；源码必须在删之前取。
                let text = editor::copy_selection_markdown(&self.doc, &self.editor);
                if let Some(text) = text {
                    crate::clipboard::copy_rich(ctx, &text, html.as_deref().unwrap_or(""));
                    if cells_only {
                        self.notify(ctx, "已复制（表格单元格不支持剪切）".to_string());
                    } else {
                        editor::cut_selection(&mut self.doc, &mut self.editor);
                        self.notify(ctx, "已剪切".to_string());
                        self.on_changed();
                    }
                } else {
                    self.notify(ctx, "没有可剪切的内容".to_string());
                }
            }
            ContextAction::Copy => {
                if let Some(text) = editor::copy_selection_markdown(&self.doc, &self.editor) {
                    let html = self.selection_html().unwrap_or_default();
                    crate::clipboard::copy_rich(ctx, &text, &html);
                    self.notify(ctx, "已复制".to_string());
                } else {
                    self.notify(ctx, "没有可复制的内容".to_string());
                }
            }
            ContextAction::Paste => {
                if let Some(text) = clipboard_text() {
                    if editor::paste_text(&mut self.doc, &mut self.editor, &text) {
                        self.notify(ctx, "已粘贴".to_string());
                        self.on_changed();
                    }
                } else {
                    self.notify(ctx, "剪贴板里没有文本".to_string());
                }
            }
            ContextAction::CopyMarkdown => {
                if let Some(text) = editor::copy_selection_markdown(&self.doc, &self.editor) {
                    ctx.copy_text(text);
                    self.notify(ctx, "已复制为 Markdown".to_string());
                } else {
                    self.notify(ctx, "没有可复制的内容".to_string());
                }
            }
            ContextAction::CopyPlain => {
                if let Some(text) = editor::copy_selection(&self.doc, &self.editor) {
                    ctx.copy_text(text);
                    self.notify(ctx, "已复制为纯文本".to_string());
                } else {
                    self.notify(ctx, "没有可复制的内容".to_string());
                }
            }
            ContextAction::PastePlain => {
                if let Some(text) = clipboard_text() {
                    if editor::paste_text(&mut self.doc, &mut self.editor, &text) {
                        self.notify(ctx, "已粘贴为纯文本".to_string());
                        self.on_changed();
                    }
                } else {
                    self.notify(ctx, "剪贴板里没有文本".to_string());
                }
            }
            ContextAction::ParagraphAbove => {
                editor::insert_paragraph(&mut self.doc, &mut self.editor, true);
                self.on_changed();
            }
            ContextAction::ParagraphBelow => {
                editor::insert_paragraph(&mut self.doc, &mut self.editor, false);
                self.on_changed();
            }
        }
    }
}

fn clipboard_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

fn shortcut(mac: &'static str, other: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
}

#[derive(Clone, Copy)]
struct EditorMenuPalette {
    bg: Color32,
    border: Color32,
    accent: Color32,
    accent2: Color32,
    soft: Color32,
    soft_hover: Color32,
    dim: Color32,
    shadow: egui::epaint::Shadow,
}

/// 通用编辑区右键菜单配色：浅色用白卡片 + 淡紫高光，深色用深紫灰浮层；
/// 紫色取自品牌紫（与书签、目录、工具栏一致），比主题偏蓝的 accent 更协调。
fn editor_menu_palette(theme: &Theme) -> EditorMenuPalette {
    let dark = theme.kind.is_dark();
    let accent = theme.brand_purple();
    let accent2 = theme.brand_purple2();
    let bg = if dark {
        Color32::from_rgb(28, 30, 38)
    } else {
        Color32::WHITE
    };
    let border = if dark {
        Color32::from_rgb(60, 64, 82)
    } else {
        Color32::from_rgb(232, 234, 244)
    };
    let soft = Color32::from_rgba_unmultiplied(
        accent.r(),
        accent.g(),
        accent.b(),
        if dark { 42 } else { 16 },
    );
    let soft_hover = Color32::from_rgba_unmultiplied(
        accent.r(),
        accent.g(),
        accent.b(),
        if dark { 68 } else { 26 },
    );
    let shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 26,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(18, 22, 44, if dark { 150 } else { 46 }),
    };
    EditorMenuPalette {
        bg,
        border,
        accent,
        accent2,
        soft,
        soft_hover,
        dim: theme.dim,
        shadow,
    }
}

fn menu_style(theme: &Theme) -> egui::style::StyleModifier {
    let palette = editor_menu_palette(theme);
    let bg = palette.bg;
    let border = palette.border;
    let hover = palette.soft_hover;
    let shadow = palette.shadow;
    let text = theme.text;
    egui::style::StyleModifier::new(move |s| {
        s.visuals.panel_fill = bg;
        s.visuals.window_fill = bg;
        s.visuals.window_stroke = Stroke::new(1.0, border);
        s.visuals.window_corner_radius = egui::CornerRadius::same(11);
        s.visuals.menu_corner_radius = egui::CornerRadius::same(11);
        s.visuals.popup_shadow = shadow;
        s.visuals.override_text_color = Some(text);
        s.visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
        s.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        s.visuals.widgets.hovered.bg_fill = hover;
        s.visuals.widgets.hovered.weak_bg_fill = hover;
        s.visuals.widgets.active.bg_fill = hover;
        s.visuals.widgets.active.weak_bg_fill = hover;
        s.spacing.item_spacing = egui::vec2(2.0, 1.0);
        s.spacing.menu_margin = egui::Margin::same(6);
    })
}

/// 大纲右键菜单顶部图标：三行列表/大纲符号。
fn paint_outline_menu_header_glyph(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let s = egui::Stroke::new(1.45, color);
    for (i, frac) in [0.22_f32, 0.5, 0.78].iter().enumerate() {
        let y = rect.top() + rect.height() * frac;
        painter.circle_filled(egui::pos2(rect.left() + 1.2, y), 1.0, color);
        let end_x = rect.right() - if i == 0 { 0.0 } else { 1.5 + i as f32 };
        painter.line_segment([egui::pos2(rect.left() + 4.4, y), egui::pos2(end_x, y)], s);
    }
}

enum OutlineRowGlyph {
    ExpandAll,
    CollapseAll,
    Fold(u8),
    Open(u8),
    Ai,
}

/// 大纲右键菜单行图标：全展开 / 全折叠用双箭头，分级操作用 H1 / H2 圆角徽标。
fn paint_outline_menu_row_glyph(
    painter: &egui::Painter,
    rect: egui::Rect,
    glyph: OutlineRowGlyph,
    color: Color32,
) {
    let c = rect.center();
    match glyph {
        OutlineRowGlyph::ExpandAll | OutlineRowGlyph::CollapseAll => {
            let up = matches!(glyph, OutlineRowGlyph::CollapseAll);
            let dir = if up { -1.0 } else { 1.0 };
            let s = egui::Stroke::new(1.55, color);
            for dy in [-3.0_f32, 2.0] {
                let tip_y = c.y + (dy + 2.2) * dir;
                let tail_y = c.y + (dy - 2.2) * dir;
                painter.line_segment([egui::pos2(c.x - 4.8, tail_y), egui::pos2(c.x, tip_y)], s);
                painter.line_segment([egui::pos2(c.x, tip_y), egui::pos2(c.x + 4.8, tail_y)], s);
            }
        }
        OutlineRowGlyph::Ai => {
            // 四角星：与工具条 / 选区条同一套 AI 符号语言。
            let s = egui::Stroke::new(1.45, color);
            let r = 6.0;
            let c = rect.center();
            painter.line_segment([egui::pos2(c.x - r, c.y), egui::pos2(c.x + r, c.y)], s);
            painter.line_segment([egui::pos2(c.x, c.y - r), egui::pos2(c.x, c.y + r)], s);
            for (dx, dy) in [(-3.4_f32, -3.4_f32), (3.4, -3.4), (-3.4, 3.4), (3.4, 3.4)] {
                painter.line_segment(
                    [
                        egui::pos2(c.x + dx * 0.55, c.y + dy * 0.55),
                        egui::pos2(c.x + dx * 0.95, c.y + dy * 0.95),
                    ],
                    s,
                );
            }
        }
        OutlineRowGlyph::Fold(level) | OutlineRowGlyph::Open(level) => {
            let badge = egui::Rect::from_center_size(c, egui::vec2(17.0, 14.0));
            painter.rect_stroke(
                badge,
                egui::CornerRadius::same(4),
                egui::Stroke::new(1.05, color),
                egui::StrokeKind::Inside,
            );
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                format!("H{level}"),
                egui::FontId::new(8.5, egui::FontFamily::Name("markd-bold".into())),
                color,
            );
        }
    }
}

/// 右键菜单顶部摘要：紫色圆角图标块 + 标题 / 副标题，与表格、书签菜单同一套卡片语言。
fn editor_menu_header(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    kind: EditorMenuKind,
    theme: &Theme,
    palette: &EditorMenuPalette,
) {
    let (head, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 54.0), Sense::hover());
    let painter = ui.painter();
    let tile = Rect::from_min_size(
        Pos2::new(head.left() + 8.0, head.center().y - 18.0),
        Vec2::splat(36.0),
    );
    painter.rect_filled(tile, egui::CornerRadius::same(10), palette.soft);
    painter.rect_stroke(
        tile,
        egui::CornerRadius::same(10),
        Stroke::new(1.0, palette.soft_hover),
        egui::StrokeKind::Inside,
    );
    paint_editor_menu_header_glyph(painter, tile.shrink(10.0), kind, palette.accent2);
    let text_x = head.left() + 54.0;
    painter.text(
        Pos2::new(text_x, head.center().y - 8.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(13.5),
        theme.text,
    );
    painter.text(
        Pos2::new(text_x, head.center().y + 8.5),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(10.5),
        palette.dim,
    );
}

fn paint_editor_menu_header_glyph(
    painter: &egui::Painter,
    rect: Rect,
    kind: EditorMenuKind,
    color: Color32,
) {
    let c = rect.center();
    match kind {
        EditorMenuKind::Code | EditorMenuKind::CodeGroup => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "</>",
                FontId::monospace(11.0),
                color,
            );
        }
        EditorMenuKind::Math => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "∑",
                FontId::proportional(13.0),
                color,
            );
        }
        EditorMenuKind::Chem => {
            // 手绘锥形瓶轮廓，避免生僻符号字体缺字回退成方块。
            let pts = vec![
                Pos2::new(c.x - 1.7, c.y - 5.0),
                Pos2::new(c.x - 1.7, c.y - 2.2),
                Pos2::new(c.x - 4.8, c.y + 4.0),
                Pos2::new(c.x - 3.4, c.y + 5.0),
                Pos2::new(c.x + 3.4, c.y + 5.0),
                Pos2::new(c.x + 4.8, c.y + 4.0),
                Pos2::new(c.x + 1.7, c.y - 2.2),
                Pos2::new(c.x + 1.7, c.y - 5.0),
            ];
            painter.add(egui::Shape::line(pts, Stroke::new(1.35, color)));
            painter.line_segment(
                [
                    Pos2::new(c.x - 2.5, c.y - 5.0),
                    Pos2::new(c.x + 2.5, c.y - 5.0),
                ],
                Stroke::new(1.35, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 2.9, c.y + 1.5),
                    Pos2::new(c.x + 2.9, c.y + 1.5),
                ],
                Stroke::new(1.2, color),
            );
        }
        EditorMenuKind::Callout => {
            // 内容提示：圆角框里的感叹号，与工具栏「内容提示」图标的语义一致。
            let r = Rect::from_center_size(c, Vec2::new(13.0, 12.0));
            painter.rect_stroke(
                r,
                egui::CornerRadius::same(3),
                Stroke::new(1.35, color),
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y - 3.4), Pos2::new(c.x, c.y + 0.8)],
                Stroke::new(1.6, color),
            );
            painter.circle_filled(Pos2::new(c.x, c.y + 3.4), 0.95, color);
        }
        EditorMenuKind::General => {
            let s = Stroke::new(1.6, color);
            painter.line_segment([c + egui::vec2(-4.2, 4.2), c + egui::vec2(3.2, -3.2)], s);
            painter.line_segment([c + egui::vec2(-5.2, 5.2), c + egui::vec2(-3.6, 4.6)], s);
            painter.line_segment([c + egui::vec2(-5.2, 5.2), c + egui::vec2(-4.6, 3.6)], s);
            painter.line_segment([c + egui::vec2(1.8, -4.6), c + egui::vec2(4.6, -1.8)], s);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn menu_row(
    ui: &mut egui::Ui,
    icon: Option<MenuIcon>,
    label: &str,
    shortcut: Option<&str>,
    checked: bool,
    enabled: bool,
    arrow: bool,
    theme: &Theme,
) -> egui::Response {
    let palette = editor_menu_palette(theme);
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::click());
    let is_ai = matches!(icon, Some(MenuIcon::Sparkle));
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(7), palette.soft_hover);
        ui.painter().rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left() + 2.5, rect.center().y - 7.0),
                egui::vec2(2.5, 14.0),
            ),
            egui::CornerRadius::same(2),
            if is_ai {
                palette.accent2
            } else {
                palette.accent
            },
        );
    }
    let text_color = if !enabled {
        palette.dim.gamma_multiply(0.55)
    } else if hovered || is_ai {
        palette.accent2
    } else {
        theme.text
    };
    let icon_color = if !enabled {
        palette.dim.gamma_multiply(0.5)
    } else if hovered || is_ai {
        palette.accent2
    } else {
        palette.dim
    };
    let glyph_x = rect.left() + 17.0;
    if let Some(icon) = icon {
        let icon_rect =
            Rect::from_center_size(Pos2::new(glyph_x, rect.center().y), Vec2::splat(14.0));
        paint_icon_kind(ui.painter(), icon_rect, icon, icon_color);
    } else if checked {
        ui.painter().text(
            Pos2::new(glyph_x, rect.center().y),
            Align2::CENTER_CENTER,
            "✓",
            FontId::proportional(12.0),
            palette.accent,
        );
    }
    ui.painter().text(
        Pos2::new(rect.left() + 32.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        text_color,
    );
    if let Some(s) = shortcut {
        ui.painter().text(
            Pos2::new(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            s,
            FontId::proportional(10.5),
            palette.dim,
        );
    } else if arrow {
        ui.painter().text(
            Pos2::new(rect.right() - 12.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "›",
            FontId::proportional(15.0),
            if hovered {
                palette.accent2
            } else {
                palette.dim
            },
        );
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// 危险操作行（删除块）：红色文字 + 垃圾桶图标 + 柔和红底悬停。
fn menu_danger_row(ui: &mut egui::Ui, label: &str, theme: &Theme) -> egui::Response {
    let dark = theme.kind.is_dark();
    let danger = if dark {
        Color32::from_rgb(248, 113, 113)
    } else {
        Color32::from_rgb(220, 38, 38)
    };
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(
                danger.r(),
                danger.g(),
                danger.b(),
                if dark { 68 } else { 34 },
            ),
        );
        ui.painter().rect_filled(
            Rect::from_min_size(
                Pos2::new(rect.left() + 2.5, rect.center().y - 7.0),
                egui::vec2(2.5, 14.0),
            ),
            egui::CornerRadius::same(2),
            danger,
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 17.0, rect.center().y),
        Vec2::splat(14.0),
    );
    paint_trash_icon(ui.painter(), icon_rect, danger);
    ui.painter().text(
        Pos2::new(rect.left() + 32.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        danger,
    );
    resp
}

fn menu_button_row(
    ui: &mut egui::Ui,
    label: &str,
    shortcut: Option<&str>,
    checked: bool,
    theme: &Theme,
) -> bool {
    menu_row(ui, None, label, shortcut, checked, true, false, theme).clicked()
}

fn menu_icon_button_row(
    ui: &mut egui::Ui,
    icon: Option<MenuIcon>,
    label: &str,
    shortcut: Option<&str>,
    checked: bool,
    theme: &Theme,
) -> bool {
    menu_row(ui, icon, label, shortcut, checked, true, false, theme).clicked()
}

/// 图片右键菜单分隔线：比通用菜单更轻，左右内缩并由主题调色板控制颜色。
fn image_menu_separator(ui: &mut egui::Ui, tp: &super::paint::ToolbarPalette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.left() + 10.0, rect.center().y),
            Pos2::new(rect.right() - 10.0, rect.center().y),
        ],
        Stroke::new(1.0, tp.line),
    );
}

fn menu_separator(ui: &mut egui::Ui, theme: &Theme) {
    let palette = editor_menu_palette(theme);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.left() + 8.0, rect.center().y),
            Pos2::new(rect.right() - 8.0, rect.center().y),
        ],
        Stroke::new(1.0, palette.border),
    );
}

/// 表格右键菜单顶部图标：圆角表格框 + 网格线。
fn paint_table_grid_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let r = rect;
    painter.rect_stroke(
        r,
        egui::CornerRadius::same(2),
        Stroke::new(1.4, color),
        egui::StrokeKind::Inside,
    );
    let y1 = r.top() + r.height() * 0.36;
    let y2 = r.top() + r.height() * 0.68;
    painter.line_segment(
        [Pos2::new(r.left(), y1), Pos2::new(r.right(), y1)],
        Stroke::new(1.0, color),
    );
    painter.line_segment(
        [Pos2::new(r.left(), y2), Pos2::new(r.right(), y2)],
        Stroke::new(1.0, color),
    );
    painter.line_segment(
        [
            Pos2::new(r.center().x, r.top()),
            Pos2::new(r.center().x, r.bottom()),
        ],
        Stroke::new(1.0, color),
    );
}

/// 表格右键菜单行图标。
fn paint_table_menu_glyph(painter: &egui::Painter, rect: Rect, glyph: TblGlyph, color: Color32) {
    let c = rect.center();
    match glyph {
        TblGlyph::Plus => {
            painter.line_segment(
                [Pos2::new(c.x - 4.5, c.y), Pos2::new(c.x + 4.5, c.y)],
                Stroke::new(1.6, color),
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y - 4.5), Pos2::new(c.x, c.y + 4.5)],
                Stroke::new(1.6, color),
            );
        }
        TblGlyph::Minus => {
            painter.line_segment(
                [Pos2::new(c.x - 4.5, c.y), Pos2::new(c.x + 4.5, c.y)],
                Stroke::new(1.6, color),
            );
        }
        TblGlyph::Clear => {
            let r = Rect::from_center_size(c, Vec2::new(10.0, 9.0));
            painter.rect_stroke(
                r,
                egui::CornerRadius::same(2),
                Stroke::new(1.3, color),
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(r.left() + 1.5, r.bottom() - 1.5),
                    Pos2::new(r.right() - 1.5, r.top() + 1.5),
                ],
                Stroke::new(1.3, color),
            );
        }
        TblGlyph::Align => {
            painter.line_segment(
                [
                    Pos2::new(c.x - 5.0, c.y - 4.0),
                    Pos2::new(c.x + 5.0, c.y - 4.0),
                ],
                Stroke::new(1.4, color),
            );
            painter.line_segment(
                [Pos2::new(c.x - 3.0, c.y), Pos2::new(c.x + 3.0, c.y)],
                Stroke::new(1.4, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 5.0, c.y + 4.0),
                    Pos2::new(c.x - 1.0, c.y + 4.0),
                ],
                Stroke::new(1.4, color),
            );
        }
        TblGlyph::Caption => {
            // 与右上角旧标题按钮同造型：上方实心短标题条 + 下方表格卡片轮廓。
            let s = rect.width().min(rect.height()).max(10.0);
            let o = rect.center() - Vec2::splat(s / 2.0);
            let unit = s / 24.0;
            let at = |x: f32, y: f32| Pos2::new(o.x + x * unit, o.y + y * unit);
            let bar = Rect::from_min_max(at(5.6, 3.2), at(18.4, 5.6));
            painter.rect_filled(bar, 1.2 * unit, color);
            let frame = Rect::from_min_max(at(3.2, 8.6), at(20.8, 20.6));
            painter.rect_stroke(
                frame,
                2.8 * unit,
                Stroke::new((1.65 * unit).max(1.0), color),
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [at(4.2, 13.4), at(19.8, 13.4)],
                Stroke::new((1.15 * unit).max(0.85), color),
            );
        }
        TblGlyph::Trash => paint_trash_icon(painter, rect, color),
    }
}

/// 实心书签剪影（菜单顶部图标，与正文标记 / 书签弹窗同一造型）。
fn paint_bookmark_solid(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let hw = size * 0.29;
    let top = center.y - size * 0.32;
    let notch = center.y + size * 0.12;
    let bottom = center.y + size * 0.32;
    let cx = center.x;
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(cx - hw, top), Pos2::new(cx + hw, notch)),
        egui::CornerRadius::same(1),
        color,
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(cx - hw, notch),
            Pos2::new(cx, notch),
            Pos2::new(cx - hw, bottom),
        ],
        color,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(cx + hw, notch),
            Pos2::new(cx, notch),
            Pos2::new(cx + hw, bottom),
        ],
        color,
        Stroke::NONE,
    ));
}

/// 线性书签图标（菜单「管理书签」行）。
fn paint_bookmark_outline(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = Stroke::new(1.35, color);
    let pts = vec![
        Pos2::new(c.x - 4.2, c.y - 5.2),
        Pos2::new(c.x + 4.2, c.y - 5.2),
        Pos2::new(c.x + 4.2, c.y + 5.2),
        Pos2::new(c.x, c.y + 2.2),
        Pos2::new(c.x - 4.2, c.y + 5.2),
    ];
    painter.add(egui::Shape::closed_line(pts, s));
}

/// 线性垃圾桶图标（菜单「删除书签」行）。
fn paint_trash_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = Stroke::new(1.35, color);
    painter.line_segment(
        [
            Pos2::new(c.x - 5.2, c.y - 3.8),
            Pos2::new(c.x + 5.2, c.y - 3.8),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(c.x - 2.0, c.y - 5.4),
            Pos2::new(c.x + 2.0, c.y - 5.4),
        ],
        s,
    );
    painter.rect_stroke(
        Rect::from_min_max(
            Pos2::new(c.x - 3.8, c.y - 3.8),
            Pos2::new(c.x + 3.8, c.y + 5.4),
        ),
        egui::CornerRadius::same(1),
        s,
        egui::StrokeKind::Inside,
    );
    painter.line_segment(
        [
            Pos2::new(c.x - 1.2, c.y - 1.4),
            Pos2::new(c.x - 1.2, c.y + 3.0),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(c.x + 1.2, c.y - 1.4),
            Pos2::new(c.x + 1.2, c.y + 3.0),
        ],
        s,
    );
}

/// 用几何图形画 14×14 线性图标，避免为菜单再引入一套 SVG 资源。
fn paint_icon_kind(painter: &egui::Painter, rect: Rect, icon: MenuIcon, color: Color32) {
    let c = rect.center();
    let s = Stroke::new(1.3, color);
    match icon {
        MenuIcon::Cut => {
            painter.circle_stroke(Pos2::new(c.x - 3.0, c.y + 3.0), 2.2, s);
            painter.circle_stroke(Pos2::new(c.x + 3.0, c.y + 3.0), 2.2, s);
            painter.line_segment(
                [
                    Pos2::new(c.x - 1.6, c.y + 1.2),
                    Pos2::new(c.x + 4.0, c.y - 5.0),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 1.6, c.y + 1.2),
                    Pos2::new(c.x - 4.0, c.y - 5.0),
                ],
                s,
            );
        }
        MenuIcon::Copy => {
            let back = Rect::from_min_size(Pos2::new(c.x - 5.0, c.y - 5.0), Vec2::new(8.0, 9.0));
            let front = Rect::from_min_size(Pos2::new(c.x - 2.0, c.y - 2.5), Vec2::new(8.0, 9.0));
            painter.rect_stroke(back, 1.5, s, egui::StrokeKind::Inside);
            painter.rect_stroke(front, 1.5, s, egui::StrokeKind::Inside);
        }
        MenuIcon::Paste => {
            let body = Rect::from_min_size(Pos2::new(c.x - 5.0, c.y - 4.5), Vec2::new(10.0, 11.0));
            painter.rect_stroke(body, 2.0, s, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(c.x - 2.5, c.y - 6.0),
                    Pos2::new(c.x + 2.5, c.y - 6.0),
                ],
                s,
            );
        }
        MenuIcon::PasteAs => {
            let body = Rect::from_min_size(Pos2::new(c.x - 5.5, c.y - 4.0), Vec2::new(9.0, 10.0));
            painter.rect_stroke(body, 2.0, s, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(c.x + 1.0, c.y + 1.0),
                    Pos2::new(c.x + 6.0, c.y + 1.0),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 4.0, c.y - 1.5),
                    Pos2::new(c.x + 6.5, c.y + 1.0),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 4.0, c.y + 3.5),
                    Pos2::new(c.x + 6.5, c.y + 1.0),
                ],
                s,
            );
        }
        MenuIcon::Paragraph => {
            painter.line_segment(
                [
                    Pos2::new(c.x - 4.5, c.y - 5.0),
                    Pos2::new(c.x - 4.5, c.y + 5.0),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 4.5, c.y - 5.0),
                    Pos2::new(c.x + 2.5, c.y - 5.0),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 4.5, c.y - 1.0),
                    Pos2::new(c.x + 1.5, c.y - 1.0),
                ],
                s,
            );
            painter.circle_stroke(Pos2::new(c.x + 2.5, c.y - 1.0), 2.0, s);
        }
        MenuIcon::Format => {
            painter.text(
                Pos2::new(c.x, c.y - 1.0),
                Align2::CENTER_CENTER,
                "A",
                FontId::proportional(13.0),
                color,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 5.0, c.y + 5.0),
                    Pos2::new(c.x + 5.0, c.y + 5.0),
                ],
                s,
            );
        }
        MenuIcon::Insert => {
            painter.line_segment([Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)], s);
            painter.line_segment([Pos2::new(c.x, c.y - 5.0), Pos2::new(c.x, c.y + 5.0)], s);
        }
        MenuIcon::Upload => {
            painter.line_segment(
                [
                    Pos2::new(c.x - 5.0, c.y + 4.0),
                    Pos2::new(c.x + 5.0, c.y + 4.0),
                ],
                s,
            );
            painter.line_segment([Pos2::new(c.x, c.y - 5.0), Pos2::new(c.x, c.y + 2.0)], s);
            painter.line_segment(
                [Pos2::new(c.x - 3.0, c.y - 2.0), Pos2::new(c.x, c.y - 5.0)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x + 3.0, c.y - 2.0), Pos2::new(c.x, c.y - 5.0)],
                s,
            );
        }
        MenuIcon::Sparkle => {
            // 四角星：横竖两枚菱形叠加，右上角点一颗小星。
            let star = |center: Pos2, r: f32, w: f32| {
                vec![
                    egui::Shape::convex_polygon(
                        vec![
                            Pos2::new(center.x, center.y - r),
                            Pos2::new(center.x + w, center.y),
                            Pos2::new(center.x, center.y + r),
                            Pos2::new(center.x - w, center.y),
                        ],
                        color,
                        Stroke::NONE,
                    ),
                    egui::Shape::convex_polygon(
                        vec![
                            Pos2::new(center.x - r, center.y),
                            Pos2::new(center.x, center.y - w),
                            Pos2::new(center.x + r, center.y),
                            Pos2::new(center.x, center.y + w),
                        ],
                        color,
                        Stroke::NONE,
                    ),
                ]
            };
            painter.extend(star(Pos2::new(c.x - 0.8, c.y + 0.8), 4.9, 1.15));
            painter.extend(star(Pos2::new(c.x + 4.3, c.y - 4.3), 2.0, 0.55));
        }
    }
}

/// 图片右键菜单顶部 / 另存为用的默认文件名：从 URL 末尾取，去掉查询串并做百分号解码。
fn image_menu_file_name(url: &str) -> String {
    if crate::data_uri::is_data_image(url) {
        let mime = url
            .strip_prefix("data:")
            .and_then(|r| r.split([';', ',']).next())
            .unwrap_or("image/png");
        return format!("inline.{}", crate::data_uri::ext_for_mime(mime));
    }
    let clean = url.split(['?', '#']).next().unwrap_or(url);
    let raw = clean.rsplit('/').next().unwrap_or("image.png");
    let decoded = markd_core::percent_decode(raw);
    let name = decoded.trim();
    if name.is_empty() {
        "image.png".to_string()
    } else if name.contains('.') {
        name.to_string()
    } else {
        format!("{name}.png")
    }
}

/// 目标目录里已有同名文件时自动追加 `-1`、`-2`…，不覆盖用户原文件。
fn unique_image_dest(dir: &std::path::Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, e),
        _ => (name, ""),
    };
    for i in 1..10000 {
        let file = if ext.is_empty() {
            format!("{stem}-{i}")
        } else {
            format!("{stem}-{i}.{ext}")
        };
        let p = dir.join(file);
        if !p.exists() {
            return p;
        }
    }
    dir.join(if ext.is_empty() {
        format!("{stem}-copy")
    } else {
        format!("{stem}-copy.{ext}")
    })
}

/// 图片右键菜单行图标（统一 15px 线性风格，颜色跟随主题紫色/危险红）。
fn paint_image_menu_glyph(
    painter: &egui::Painter,
    rect: Rect,
    glyph: ImageMenuGlyph,
    color: Color32,
) {
    let c = rect.center();
    let s = Stroke::new(1.35, color);
    match glyph {
        ImageMenuGlyph::Browser => {
            painter.circle_stroke(c, 5.5, s);
            painter.line_segment(
                [Pos2::new(c.x - 5.5, c.y), Pos2::new(c.x + 5.5, c.y)],
                Stroke::new(1.0, color),
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y - 5.5), Pos2::new(c.x, c.y + 5.5)],
                Stroke::new(1.0, color),
            );
        }
        ImageMenuGlyph::Upload => {
            paint_icon_kind(painter, rect, MenuIcon::Upload, color);
        }
        ImageMenuGlyph::Folder => {
            let r = Rect::from_min_size(Pos2::new(c.x - 5.5, c.y - 3.5), Vec2::new(11.0, 8.0));
            painter.rect_stroke(r, egui::CornerRadius::same(2), s, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(c.x - 5.5, c.y - 3.5),
                    Pos2::new(c.x - 5.5, c.y - 5.0),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 5.5, c.y - 5.0),
                    Pos2::new(c.x - 1.5, c.y - 5.0),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 1.5, c.y - 5.0),
                    Pos2::new(c.x - 0.5, c.y - 3.5),
                ],
                s,
            );
        }
        ImageMenuGlyph::Scale => {
            // 对角双向箭头
            let a = Pos2::new(c.x - 4.5, c.y + 4.5);
            let b = Pos2::new(c.x + 4.5, c.y - 4.5);
            painter.line_segment([a, b], s);
            painter.line_segment([a, a + Vec2::new(3.5, 0.0)], s);
            painter.line_segment([a, a + Vec2::new(0.0, -3.5)], s);
            painter.line_segment([b, b + Vec2::new(-3.5, 0.0)], s);
            painter.line_segment([b, b + Vec2::new(0.0, 3.5)], s);
        }
        ImageMenuGlyph::Align => {
            // 居中对齐：三条长短不一、左右对称的横线
            for (dy, half) in [(-4.0, 5.0), (0.0, 3.0), (4.0, 5.0)] {
                painter.line_segment(
                    [
                        Pos2::new(c.x - half, c.y + dy),
                        Pos2::new(c.x + half, c.y + dy),
                    ],
                    s,
                );
            }
        }
        ImageMenuGlyph::Caption => {
            // 小图片 + 下方图注横线
            let r = Rect::from_min_size(Pos2::new(c.x - 5.5, c.y - 5.0), Vec2::new(11.0, 6.0));
            painter.rect_stroke(r, egui::CornerRadius::same(1), s, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(c.x - 4.5, c.y + 3.5),
                    Pos2::new(c.x + 4.5, c.y + 3.5),
                ],
                Stroke::new(1.2, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 2.5, c.y + 6.0),
                    Pos2::new(c.x + 2.5, c.y + 6.0),
                ],
                Stroke::new(1.0, color),
            );
        }
        ImageMenuGlyph::Code => {
            // </>
            let lc = Pos2::new(c.x - 4.6, c.y);
            painter.line_segment([lc + Vec2::new(2.2, -3.4), lc + Vec2::new(-1.4, 0.0)], s);
            painter.line_segment([lc + Vec2::new(-1.4, 0.0), lc + Vec2::new(2.2, 3.4)], s);
            let rc = Pos2::new(c.x + 4.6, c.y);
            painter.line_segment([rc + Vec2::new(-2.2, -3.4), rc + Vec2::new(1.4, 0.0)], s);
            painter.line_segment([rc + Vec2::new(1.4, 0.0), rc + Vec2::new(-2.2, 3.4)], s);
            painter.line_segment(
                [
                    Pos2::new(c.x + 1.6, c.y - 4.5),
                    Pos2::new(c.x - 1.6, c.y + 4.5),
                ],
                Stroke::new(1.2, color),
            );
        }
        ImageMenuGlyph::Trash => paint_trash_icon(painter, rect, color),
        ImageMenuGlyph::Cut => paint_icon_kind(painter, rect, MenuIcon::Cut, color),
        ImageMenuGlyph::Copy => paint_icon_kind(painter, rect, MenuIcon::Copy, color),
        ImageMenuGlyph::CopyImage => {
            let r = Rect::from_min_size(Pos2::new(c.x - 5.5, c.y - 4.5), Vec2::new(11.0, 9.0));
            painter.rect_stroke(r, egui::CornerRadius::same(2), s, egui::StrokeKind::Inside);
            painter.circle_filled(Pos2::new(c.x - 2.0, c.y - 1.6), 1.1, color);
            painter.line_segment(
                [
                    Pos2::new(c.x - 4.5, c.y + 3.0),
                    Pos2::new(c.x - 1.0, c.y - 0.4),
                ],
                Stroke::new(1.2, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 1.0, c.y - 0.4),
                    Pos2::new(c.x + 1.6, c.y + 2.0),
                ],
                Stroke::new(1.2, color),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 0.4, c.y + 3.4),
                    Pos2::new(c.x + 2.8, c.y + 1.0),
                ],
                Stroke::new(1.2, color),
            );
        }
        ImageMenuGlyph::SaveAs => {
            // 向下箭头 + 托盘
            painter.line_segment([Pos2::new(c.x, c.y - 5.0), Pos2::new(c.x, c.y + 1.8)], s);
            painter.line_segment(
                [Pos2::new(c.x - 2.8, c.y - 0.8), Pos2::new(c.x, c.y + 2.0)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x + 2.8, c.y - 0.8), Pos2::new(c.x, c.y + 2.0)],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 5.2, c.y + 4.8),
                    Pos2::new(c.x + 5.2, c.y + 4.8),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 5.2, c.y + 4.8),
                    Pos2::new(c.x - 5.2, c.y + 2.6),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 5.2, c.y + 4.8),
                    Pos2::new(c.x + 5.2, c.y + 2.6),
                ],
                s,
            );
        }
    }
}
