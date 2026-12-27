//! 块左侧「+」快捷插入轻弹窗。
//!
//! 交互与视觉：
//! - 悬停块时左缘显示「+」按钮（在六点拖拽手柄左侧），点击打开弹窗；
//! - 弹窗采用 4 列卡片网格，按「文本 / 列表与提示 / 代码与图表 / 其他」分组；
//! - 选中条目后在目标块**下方**新增对应块，并把光标放进新块；
//! - 浅色 / 深色主题共用工具栏调色板，Esc、点外部、滚轮都会关闭。

use super::paint::{ToolbarPalette, lerp_color};
use super::*;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect, Sense, Stroke,
    StrokeKind, Vec2,
};

const W: f32 = 360.0;
const PAD: f32 = 12.0;
const COLS: usize = 4;
const GAP: f32 = 8.0;
const TILE_H: f32 = 46.0;
const ROW_GAP: f32 = 6.0;
const HEADER_H: f32 = 26.0;
const LABEL_H: f32 = 16.0;
const LABEL_GAP: f32 = 4.0;
const SECTION_GAP: f32 = 8.0;
const TILE_W: f32 = (W - PAD * 2.0 - GAP * (COLS as f32 - 1.0)) / COLS as f32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlusAction {
    Paragraph,
    Heading(u8),
    Bullet,
    Ordered,
    Task,
    Quote,
    Callout,
    CodeBlock,
    CodeGroup,
    Table,
    Rule,
    Formula,
    Mermaid,
    Footnote,
    Image,
}

#[derive(Clone, Copy)]
struct PlusItem {
    action: PlusAction,
    label: &'static str,
    icon: &'static str,
}

const TEXT_ITEMS: &[PlusItem] = &[
    PlusItem {
        action: PlusAction::Paragraph,
        label: "正文",
        icon: "ref_p",
    },
    PlusItem {
        action: PlusAction::Heading(1),
        label: "一级标题",
        icon: "ref_h1",
    },
    PlusItem {
        action: PlusAction::Heading(2),
        label: "二级标题",
        icon: "ref_h2",
    },
    PlusItem {
        action: PlusAction::Heading(3),
        label: "三级标题",
        icon: "ref_h3",
    },
    PlusItem {
        action: PlusAction::Heading(4),
        label: "四级标题",
        icon: "ref_h4",
    },
    PlusItem {
        action: PlusAction::Heading(5),
        label: "五级标题",
        icon: "ref_h5",
    },
    PlusItem {
        action: PlusAction::Heading(6),
        label: "六级标题",
        icon: "ref_h6",
    },
    PlusItem {
        action: PlusAction::Quote,
        label: "引用",
        icon: "ref_quote",
    },
];

const LIST_ITEMS: &[PlusItem] = &[
    PlusItem {
        action: PlusAction::Bullet,
        label: "无序列表",
        icon: "ref_list",
    },
    PlusItem {
        action: PlusAction::Ordered,
        label: "有序列表",
        icon: "ref_list",
    },
    PlusItem {
        action: PlusAction::Task,
        label: "任务列表",
        icon: "ref_list",
    },
    PlusItem {
        action: PlusAction::Callout,
        label: "提示框",
        icon: "ref_alert",
    },
];

const CODE_ITEMS: &[PlusItem] = &[
    PlusItem {
        action: PlusAction::CodeBlock,
        label: "代码块",
        icon: "ref_code_block",
    },
    PlusItem {
        action: PlusAction::CodeGroup,
        label: "代码组",
        icon: "ref_code_group",
    },
    PlusItem {
        action: PlusAction::Mermaid,
        label: "Mermaid",
        icon: "ref_diagram",
    },
    PlusItem {
        action: PlusAction::Formula,
        label: "公式块",
        icon: "ref_block_formula",
    },
];

const OTHER_ITEMS: &[PlusItem] = &[
    PlusItem {
        action: PlusAction::Table,
        label: "表格",
        icon: "ref_table",
    },
    PlusItem {
        action: PlusAction::Rule,
        label: "分割线",
        icon: "ref_hr",
    },
    PlusItem {
        action: PlusAction::Footnote,
        label: "脚注",
        icon: "ref_fn",
    },
    PlusItem {
        action: PlusAction::Image,
        label: "图片",
        icon: "ref_image",
    },
];

const SECTIONS: &[(&str, &[PlusItem])] = &[
    ("文本", TEXT_ITEMS),
    ("列表与提示", LIST_ITEMS),
    ("代码与图表", CODE_ITEMS),
    ("其他", OTHER_ITEMS),
];

pub(super) struct BlockPlusMenuState {
    pub(super) block: usize,
    anchor: Rect,
    opened_at: f64,
}

impl BlockPlusMenuState {
    pub(super) fn new(block: usize, anchor: Rect, now: f64) -> Self {
        Self {
            block,
            anchor,
            opened_at: now,
        }
    }
}

pub(super) enum BlockPlusOutcome {
    None,
    Close,
    Pick(usize, PlusAction),
}

fn rows_of(items: &[PlusItem]) -> usize {
    items.len().div_ceil(COLS).max(1)
}

fn menu_height() -> f32 {
    let sections: f32 = SECTIONS
        .iter()
        .enumerate()
        .map(|(i, (_, items))| {
            let rows = rows_of(items) as f32;
            let body = rows * TILE_H + (rows - 1.0) * ROW_GAP;
            LABEL_H
                + LABEL_GAP
                + body
                + if i + 1 < SECTIONS.len() {
                    SECTION_GAP
                } else {
                    0.0
                }
        })
        .sum();
    PAD * 2.0 + HEADER_H + 8.0 + sections
}

fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn ease_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

/// 找到弹窗屏幕位置：优先贴在「+」右侧并顶部对齐，放不下时翻到左侧 / 夹回屏幕内。
fn popup_pos(anchor: Rect, screen: Rect, height: f32) -> Pos2 {
    let mut x = anchor.right() + 10.0;
    if x + W > screen.right() - 8.0 {
        x = anchor.left() - W - 10.0;
    }
    let x = x
        .max(screen.left() + 8.0)
        .min((screen.right() - 8.0 - W).max(screen.left() + 8.0));
    let y = (anchor.top() - 6.0).clamp(
        screen.top() + 8.0,
        (screen.bottom() - 8.0 - height).max(screen.top() + 8.0),
    );
    Pos2::new(x.round(), y.round())
}

pub(super) fn show(
    ctx: &egui::Context,
    theme: &Theme,
    st: &BlockPlusMenuState,
) -> BlockPlusOutcome {
    let screen = ctx.content_rect();
    let height = menu_height();
    let now = ctx.input(|i| i.time);
    let open_t = ease_out((now - st.opened_at) / 0.14) as f32;
    if open_t < 1.0 {
        ctx.request_repaint();
    }

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return BlockPlusOutcome::Close;
    }
    if ctx.input(|i| {
        i.smooth_scroll_delta.length_sq() > 0.0
            || i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::MouseWheel { .. } | egui::Event::Text(_) | egui::Event::Paste(_)
                )
            })
    }) {
        return BlockPlusOutcome::Close;
    }

    let dark = theme.kind.is_dark();
    let tp = ToolbarPalette::from_dark(dark);

    let pos = popup_pos(st.anchor, screen, height);
    // 入场轻移 6px 并淡入，避免弹窗生硬弹出。
    let draw_pos = Pos2::new(pos.x, pos.y + 6.0 * (1.0 - open_t));

    let mut outcome = BlockPlusOutcome::None;
    let mut popup_rect = Rect::NOTHING;
    let mut item_clicks: Option<(usize, PlusAction)> = None;

    egui::Area::new(egui::Id::unique("markd_block_plus_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(draw_pos)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(W, height), Sense::hover());
            popup_rect = rect;
            let opacity = open_t.clamp(0.0, 1.0);
            ui.set_opacity(opacity);
            let mut p = ui.painter().with_clip_rect(rect.intersect(screen));
            p.set_opacity(opacity);

            let bg = if dark {
                Color32::from_rgba_unmultiplied(19, 25, 43, 252)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 252)
            };
            let border = if dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 34)
            } else {
                Color32::from_rgba_unmultiplied(20, 30, 60, 30)
            };
            let shadow = egui::epaint::Shadow {
                offset: [0, 16],
                blur: 40,
                spread: 0,
                color: if dark {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 150)
                } else {
                    Color32::from_rgba_unmultiplied(25, 35, 80, 58)
                },
            };
            p.add(shadow.as_shape(rect, CornerRadius::same(16)));
            p.rect_filled(rect, CornerRadius::same(16), bg);
            p.rect_stroke(
                rect,
                CornerRadius::same(16),
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );

            let x0 = rect.left() + PAD;
            let mut y = rect.top() + PAD;

            // 顶部标题行：主色柔光加号徽标 + 标题 + 右侧提示。
            let badge = Rect::from_min_size(Pos2::new(x0, y + 1.0), Vec2::splat(22.0));
            p.rect_filled(
                badge,
                CornerRadius::same(7),
                with_alpha(tp.primary, if dark { 0.18 } else { 0.11 }),
            );
            p.rect_stroke(
                badge,
                CornerRadius::same(7),
                Stroke::new(1.0, with_alpha(tp.primary, if dark { 0.34 } else { 0.22 })),
                StrokeKind::Inside,
            );
            let bc = badge.center();
            let arm = 4.2;
            let bstroke = Stroke::new(1.55, tp.primary);
            p.line_segment(
                [bc + Vec2::new(-arm, 0.0), bc + Vec2::new(arm, 0.0)],
                bstroke,
            );
            p.line_segment(
                [bc + Vec2::new(0.0, -arm), bc + Vec2::new(0.0, arm)],
                bstroke,
            );

            let title_galley = ui.painter().layout_no_wrap(
                "插入内容".to_string(),
                FontId::new(13.0, FontFamily::Name("markd-bold".into())),
                tp.ink,
            );
            p.galley(
                Pos2::new(
                    badge.right() + 8.0,
                    badge.center().y - title_galley.size().y * 0.5,
                ),
                title_galley,
                tp.ink,
            );
            let hint_galley = ui.painter().layout_no_wrap(
                "在下方新增块".to_string(),
                FontId::new(10.0, FontFamily::Proportional),
                tp.muted,
            );
            p.galley(
                Pos2::new(
                    rect.right() - PAD - hint_galley.size().x,
                    badge.center().y - hint_galley.size().y * 0.5,
                ),
                hint_galley,
                tp.muted,
            );
            y += HEADER_H + 8.0;

            let mut item_idx = 0usize;
            for (section_idx, (section_title, items)) in SECTIONS.iter().enumerate() {
                // 分组标题：左侧 4px 主色圆点 + 小号粗体标签。
                let dot = Pos2::new(x0 + 3.0, y + LABEL_H * 0.5);
                p.circle_filled(
                    dot,
                    2.0,
                    with_alpha(tp.primary, if dark { 0.85 } else { 0.72 }),
                );
                p.text(
                    Pos2::new(x0 + 11.0, y + LABEL_H * 0.5),
                    Align2::LEFT_CENTER,
                    *section_title,
                    FontId::new(10.0, FontFamily::Name("markd-bold".into())),
                    tp.muted,
                );
                y += LABEL_H + LABEL_GAP;

                for (i, item) in items.iter().enumerate() {
                    let col = i % COLS;
                    let row = i / COLS;
                    let tile = Rect::from_min_size(
                        Pos2::new(
                            x0 + col as f32 * (TILE_W + GAP),
                            y + row as f32 * (TILE_H + ROW_GAP),
                        ),
                        Vec2::new(TILE_W, TILE_H),
                    );
                    let id = ui.scope_id().with(("block_plus_tile", item_idx));
                    let resp = ui.interact(tile, id, Sense::click());
                    let hover_t =
                        ctx.animate_bool_with_time(id.with("hover"), resp.hovered(), 0.10);
                    if resp.hovered() {
                        ctx.set_cursor_icon(CursorIcon::PointingHand);
                    }
                    let lift = 1.0 * hover_t;
                    let draw_tile = tile.translate(Vec2::new(0.0, -lift));

                    // 卡片静默底色与主题协调：浅色用白底轻染主题色（不再是灰块），
                    // 深色用低透明度白；悬停时再叠加更明显的主题色底、描边与柔光。
                    let idle_bg = if dark {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 12)
                    } else {
                        lerp_color(tp.card, tp.primary, 0.035)
                    };
                    let hot_bg = lerp_color(tp.card, tp.primary, if dark { 0.16 } else { 0.11 });
                    let bg_col = lerp_color(idle_bg, hot_bg, hover_t);
                    let ring = lerp_color(tp.line, with_alpha(tp.primary, 0.46), hover_t);
                    if hover_t > 0.01 {
                        let soft = egui::epaint::Shadow {
                            offset: [0, 5],
                            blur: 14,
                            spread: 0,
                            color: with_alpha(tp.primary, 0.16 * hover_t),
                        };
                        p.add(soft.as_shape(draw_tile, CornerRadius::same(10)));
                    }
                    p.rect_filled(draw_tile, CornerRadius::same(10), bg_col);
                    p.rect_stroke(
                        draw_tile,
                        CornerRadius::same(10),
                        Stroke::new(1.0, ring),
                        StrokeKind::Inside,
                    );

                    let icon_color = lerp_color(tp.ink_soft, tp.primary, hover_t);
                    let icon_rect = Rect::from_center_size(
                        Pos2::new(draw_tile.center().x, draw_tile.top() + 16.0),
                        Vec2::splat(17.0),
                    );
                    super::paint::toolbar_icon(&p, icon_rect, icon_color, item.icon);

                    let label_color = lerp_color(tp.ink_soft, tp.ink, hover_t);
                    p.text(
                        Pos2::new(draw_tile.center().x, draw_tile.top() + 33.5),
                        Align2::CENTER_CENTER,
                        item.label,
                        FontId::new(11.2, FontFamily::Proportional),
                        label_color,
                    );

                    if resp.clicked() {
                        item_clicks = Some((st.block, item.action));
                    }
                    item_idx += 1;
                }

                y += rows_of(items) as f32 * TILE_H + (rows_of(items) as f32 - 1.0) * ROW_GAP;
                if section_idx + 1 < SECTIONS.len() {
                    y += SECTION_GAP;
                }
            }
        });

    if let Some((block, action)) = item_clicks {
        outcome = BlockPlusOutcome::Pick(block, action);
        return outcome;
    }

    // 点击弹窗与加号以外的区域：关闭，让这次点击继续落到下面的编辑器 / 其它弹窗。
    if ctx.input(|i| i.pointer.primary_pressed()) {
        let pressed = ctx.input(|i| i.pointer.interact_pos());
        if let Some(pos) = pressed {
            let inside_popup = popup_rect.expand(2.0).contains(pos);
            let on_anchor = st.anchor.expand(5.0).contains(pos);
            if !inside_popup && !on_anchor {
                outcome = BlockPlusOutcome::Close;
            }
        }
    }
    outcome
}

impl MarkdApp {
    pub(super) fn block_plus_overlay(&mut self, ctx: &egui::Context) {
        if self.home || self.config.reading_view {
            self.block_plus = None;
            return;
        }
        let Some(st) = self.block_plus.as_ref() else {
            return;
        };
        if st.block >= self.doc.blocks.len() {
            self.block_plus = None;
            return;
        }
        match show(ctx, &self.theme, st) {
            BlockPlusOutcome::None => {}
            BlockPlusOutcome::Close => self.block_plus = None,
            BlockPlusOutcome::Pick(block, action) => {
                self.block_plus = None;
                self.apply_block_plus_action(block, action, ctx);
            }
        }
    }

    fn apply_block_plus_action(&mut self, block: usize, action: PlusAction, ctx: &egui::Context) {
        if self.config.reading_view || self.readonly_blocks_edit() || self.doc.blocks.is_empty() {
            return;
        }
        // 阅读视图 / 终端聚焦等只读状态不走这里；其余情况把「当前块」临时定位到
        // 用户点「+」的那一块，复用现有插入命令（它们都在活动块下方新增并聚焦）。
        let idx = block.min(self.doc.blocks.len() - 1);
        self.editor.active = idx;
        self.editor.cross_sel = None;
        self.editor.sel = None;
        self.editor.last_sel = None;
        self.editor.table_sel = None;
        self.editor.table_text_sel = None;
        self.editor.table_focus = None;
        self.editor.table_focus_caret = None;
        self.editor.table_focus_range = None;
        self.editor.table_focus_select_all = false;

        match action {
            PlusAction::Paragraph => {
                // 下一块本来就是空段落时直接聚焦它，避免连续堆出两条空行。
                if matches!(
                    self.doc.blocks.get(idx + 1),
                    Some(crate::ast::Block::Blank { .. })
                ) {
                    let blank = idx + 1;
                    self.editor.active = blank;
                    self.editor.focus_req = Some(blank);
                    self.editor.scroll_req = Some(blank);
                    self.editor.scroll_top = false;
                    self.editor.caret_req = Some((blank, 0));
                    self.editor.select_req = None;
                    self.editor.last_cursor = 0;
                } else {
                    self.insert_placeholder_block("", None);
                }
                self.on_changed();
            }
            PlusAction::Heading(level) => {
                let level = level.clamp(1, 6) as usize;
                let tpl = format!("{} 标题", "#".repeat(level));
                // 空标题在 Markdown 里会被 trim 成普通段落，因此带占位文字并
                // 整段选中：用户直接打字即可替换。
                self.insert_placeholder_block(&tpl, Some((0, 2)));
                self.on_changed();
            }
            PlusAction::Bullet => {
                self.insert_placeholder_block("- 列表项", Some((0, 3)));
                self.on_changed();
            }
            PlusAction::Ordered => {
                self.insert_placeholder_block("1. 列表项", Some((0, 3)));
                self.on_changed();
            }
            PlusAction::Task => {
                self.insert_placeholder_block("- [ ] 任务", Some((0, 2)));
                self.on_changed();
            }
            PlusAction::Quote => {
                self.insert_placeholder_block("> 引用内容", Some((0, 4)));
                self.on_changed();
            }
            PlusAction::Callout => self.execute(Command::NoteBox, ctx),
            PlusAction::CodeBlock => self.execute(Command::CodeBlock, ctx),
            PlusAction::CodeGroup => self.execute(Command::CodeGroup, ctx),
            PlusAction::Rule => self.execute(Command::Rule, ctx),
            PlusAction::Formula => self.execute(Command::Math, ctx),
            PlusAction::Mermaid => self.execute(Command::Flowchart, ctx),
            PlusAction::Footnote => self.execute(Command::Footnote, ctx),
            PlusAction::Image => self.execute(Command::Image, ctx),
            PlusAction::Table => {
                let tpl = super::menu::table_template(4, 3);
                editor::insert_template(&mut self.doc, &mut self.editor, &tpl);
                self.on_changed();
            }
        }
    }

    /// 在活动块下方插入一个带占位文字的块；`select` 为新块缓冲区里要选中的
    /// 占位文字区间（字符下标），这样用户直接输入就能替换占位内容。
    fn insert_placeholder_block(&mut self, template: &str, select: Option<(usize, usize)>) {
        editor::insert_template(&mut self.doc, &mut self.editor, template);
        let new_idx = self.editor.active;
        match select {
            Some((a, b)) => {
                self.editor.last_cursor = b;
                self.editor.sel = Some((a, b));
                self.editor.last_sel = Some((new_idx, a, b));
                self.editor.select_req = Some((new_idx, a, b));
                self.editor.caret_req = None;
            }
            None => {
                self.editor.last_cursor = 0;
                self.editor.sel = None;
                self.editor.last_sel = None;
                self.editor.select_req = None;
                self.editor.caret_req = Some((new_idx, 0));
            }
        }
    }
}
