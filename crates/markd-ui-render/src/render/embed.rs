//! 块引用卡片：`![[文档名#^块ID]]` / `![[文档名#标题]]`。
//!
//! 造型对齐参考网页 `.md-embed`：16px 圆角卡片、左侧 3px 紫蓝渐变竖条、
//! 头部图标 + 文档/标题面包屑 + 类型徽标 + 复制/删除按钮、正文只读渲染、
//! 底栏虚线分隔 + 语法 + 「查看来源」。

use super::*;
use crate::embed::{self, EmbedIndex, EmbedRef};
use egui::RichText;
use std::sync::Arc;

const CARD_RADIUS: u8 = 16;
const HEAD_H: f32 = 42.0;
const FOOT_H: f32 = 33.0;

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
    )
}

/// 参考页 24 网格的 embed 图标：左右方括号 + 中间向右箭头。
pub fn paint_embed_glyph(painter: &egui::Painter, rect: Rect, color: Color32, width: f32) {
    let s = rect.width() / 24.0;
    let p = |x: f32, y: f32| rect.min + Vec2::new(x * s, y * s);
    let stroke = Stroke::new(width * s, color);
    // 左括号：M8 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h3
    let l = vec![
        p(8.0, 3.0),
        p(5.0, 3.0),
        p(3.0, 5.0),
        p(3.0, 17.0),
        p(5.0, 19.0),
        p(8.0, 19.0),
    ];
    painter.add(egui::Shape::line(l, stroke));
    // 右括号：M16 3h3a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-3
    let r = vec![
        p(16.0, 3.0),
        p(19.0, 3.0),
        p(21.0, 5.0),
        p(21.0, 17.0),
        p(19.0, 19.0),
        p(16.0, 19.0),
    ];
    painter.add(egui::Shape::line(r, stroke));
    // 中间箭头：M9 12h6M12.5 9l3 3-3 3
    painter.line_segment([p(9.0, 12.0), p(15.0, 12.0)], stroke);
    painter.line_segment([p(12.5, 9.0), p(15.0, 12.0)], stroke);
    painter.line_segment([p(12.5, 15.0), p(15.0, 12.0)], stroke);
}

fn palette(
    theme: &Theme,
) -> (
    Color32,
    Color32,
    Color32,
    Color32,
    Color32,
    Color32,
    Color32,
) {
    // (card, line, ink, ink_soft, muted, primary, primary2)
    let dark = theme.kind.is_dark();
    let rgba = Color32::from_rgba_unmultiplied;
    if dark {
        (
            rgba(22, 28, 47, 255),
            rgba(255, 255, 255, 18),
            rgba(231, 235, 245, 255),
            rgba(170, 180, 204, 255),
            rgba(107, 119, 150, 255),
            rgba(139, 147, 255, 255),
            rgba(167, 139, 250, 255),
        )
    } else {
        (
            rgba(255, 255, 255, 255),
            rgba(20, 30, 60, 18),
            rgba(27, 34, 51, 255),
            rgba(90, 100, 120, 255),
            rgba(154, 163, 184, 255),
            rgba(99, 102, 241, 255),
            rgba(139, 92, 246, 255),
        )
    }
}

fn paint_copy_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.25, color);
    let back = Rect::from_min_size(c + Vec2::new(-5.0, -5.0), Vec2::new(8.0, 8.0));
    painter.rect_stroke(back, 2.0, stroke, egui::StrokeKind::Middle);
    let front = Rect::from_min_size(c + Vec2::new(-2.0, -2.0), Vec2::new(8.0, 8.0));
    painter.rect_stroke(front, 2.0, stroke, egui::StrokeKind::Middle);
}

fn paint_close_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.45, color);
    painter.line_segment([c + Vec2::new(-4.2, -4.2), c + Vec2::new(4.2, 4.2)], stroke);
    painter.line_segment([c + Vec2::new(-4.2, 4.2), c + Vec2::new(4.2, -4.2)], stroke);
}

fn paint_chevron(painter: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    painter.line_segment([c + Vec2::new(-2.2, -3.6), c + Vec2::new(1.4, 0.0)], stroke);
    painter.line_segment([c + Vec2::new(-2.2, 3.6), c + Vec2::new(1.4, 0.0)], stroke);
}

fn paint_small_icon_box(
    ui: &mut egui::Ui,
    id: egui::Id,
    center: Pos2,
    hover_bg: Color32,
    hover_fg: Color32,
    normal_fg: Color32,
    kind: u8,
) -> egui::Response {
    let rect = Rect::from_center_size(center, Vec2::splat(24.0));
    let resp = ui.interact(rect, id, Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, egui::CornerRadius::same(7), hover_bg);
    }
    let color = if resp.hovered() { hover_fg } else { normal_fg };
    match kind {
        0 => paint_copy_icon(p, center, color),
        1 => paint_close_icon(p, center, color),
        2 => paint_chevron(p, center + Vec2::new(-1.0, 0.0), color),
        _ => {}
    }
    resp
}

fn galley_at(
    ui: &egui::Ui,
    text: String,
    pos: Pos2,
    size: f32,
    color: Color32,
    strong: bool,
    max_w: f32,
) -> (f32, f32) {
    let mut font = egui::TextFormat {
        font_id: FontId::proportional(size),
        color,
        ..Default::default()
    };
    if strong {
        // 用主题粗体字族承载中文粗体，与弹窗标题保持一致。
        font.font_id = FontId::new(size, FontFamily::Name("markd-bold".into()));
    }
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_w.max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.append(text.trim(), 0.0, font);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let w = galley.size().x.min(max_w);
    let h = galley.size().y;
    ui.painter().galley(pos, galley, color);
    (w, h)
}

fn body_theme(theme: &Theme) -> Theme {
    let mut t = theme.clone();
    t.body = 13.5;
    t.mono = 12.0;
    t.paragraph.size = 13.5;
    t.paragraph.indent = 0.0;
    t.paragraph.lh = 1.8;
    t.paragraph.spacing = 6.0;
    for s in &mut t.heading_styles {
        s.size = (s.size * 0.72).max(13.0);
    }
    t
}

/// 画整张块引用卡片。找不到目标时仍保留同款外框，正文给出失效提示。
pub(super) fn embed_card(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &mut RenderEnv<'_>,
    idx: usize,
    r: &EmbedRef,
) -> egui::Response {
    let (card_bg, line, ink, ink_soft, muted, primary, primary2) = palette(theme);
    let card_bg = mix(
        card_bg,
        primary,
        if theme.kind.is_dark() { 0.035 } else { 0.012 },
    );
    let accent = theme.accent;
    let hover_bg = if theme.kind.is_dark() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
    } else {
        Color32::from_rgba_unmultiplied(20, 30, 60, 10)
    };
    let err = Color32::from_rgb(244, 63, 94);
    let index = env
        .ctx
        .data(|d| d.get_temp::<Arc<EmbedIndex>>(egui::Id::unique(embed::INDEX_CACHE_KEY)));
    let entry = index.as_ref().and_then(|i| i.lookup(&r.syntax()));

    ui.add_space(7.0);
    let start_y = ui.cursor().min.y;
    let w = ui.available_width().max(80.0);
    // 背景 / 描边 / 左侧竖条先占住绘制顺序（在内容之下），量到整体高度后再回填。
    let bg_idx = ui.painter().add(egui::Shape::Noop);
    let border_idx = ui.painter().add(egui::Shape::Noop);
    let bar_top_idx = ui.painter().add(egui::Shape::Noop);
    let bar_bottom_idx = ui.painter().add(egui::Shape::Noop);

    // ---------- 头部 ----------
    let (header, _) = ui.allocate_exact_size(Vec2::new(w, HEAD_H), Sense::hover());
    {
        let p = ui.painter();
        p.rect_filled(
            header,
            0.0,
            mix(
                card_bg,
                primary,
                if theme.kind.is_dark() { 0.07 } else { 0.045 },
            ),
        );
        p.line_segment(
            [
                Pos2::new(header.left() + 1.0, header.bottom() - 0.5),
                Pos2::new(header.right() - 1.0, header.bottom() - 0.5),
            ],
            Stroke::new(1.0, line),
        );
        // 图标盒 24×24 紫蓝渐变
        let icon_rect = Rect::from_min_size(
            Pos2::new(header.left() + 15.0, header.top() + 9.0),
            Vec2::splat(24.0),
        );
        let cr = egui::CornerRadius::same(8);
        p.rect_filled(icon_rect, cr, primary);
        // 右下角叠一层 primary2 形成 135° 渐变观感
        let tri = Rect::from_min_max(
            Pos2::new(icon_rect.left() + 7.0, icon_rect.top() + 7.0),
            icon_rect.max,
        );
        let clip = p.with_clip_rect(tri);
        clip.rect_filled(icon_rect, cr, primary2);
        p.rect_stroke(
            icon_rect,
            cr,
            Stroke::new(1.0, mix(primary, Color32::WHITE, 0.22)),
            egui::StrokeKind::Inside,
        );
        let glyph_rect = Rect::from_center_size(icon_rect.center(), Vec2::splat(14.0));
        paint_embed_glyph(p, glyph_rect, Color32::WHITE, 1.15);
    }
    // 头部按钮（从右往左）：删除、复制
    let remove_center = Pos2::new(header.right() - 10.0 - 12.0, header.center().y);
    let copy_center = Pos2::new(remove_center.x - 24.0 - 2.0, header.center().y);
    let remove_resp = paint_small_icon_box(
        ui,
        egui::Id::unique(("embed_remove", idx)),
        remove_center,
        Color32::from_rgba_unmultiplied(244, 63, 94, 26),
        err,
        muted,
        1,
    );
    let copy_resp = paint_small_icon_box(
        ui,
        egui::Id::unique(("embed_copy", idx)),
        copy_center,
        hover_bg,
        primary,
        muted,
        0,
    );
    // 类型徽标
    let kind = entry.as_ref().map(|e| e.kind);
    let badge_text = match kind {
        Some(k) => k.label(),
        None => "失效",
    };
    let badge_font = FontId::new(10.0, FontFamily::Name("markd-code-bold".into()));
    let badge_text_w = ui
        .fonts_mut(|f| f.layout_no_wrap(badge_text.to_string(), badge_font.clone(), primary))
        .size()
        .x;
    let badge_w = badge_text_w.max(20.0) + 14.0;
    let badge_rect = Rect::from_min_size(
        Pos2::new(
            copy_center.x - 12.0 - 8.0 - badge_w,
            header.center().y - 9.5,
        ),
        Vec2::new(badge_w, 19.0),
    );
    {
        let p = ui.painter();
        let bcol = if kind.is_some() { primary } else { err };
        p.rect_filled(
            badge_rect,
            egui::CornerRadius::same(6),
            mix(card_bg, bcol, 0.11),
        );
        p.rect_stroke(
            badge_rect,
            egui::CornerRadius::same(6),
            Stroke::new(1.0, mix(card_bg, bcol, 0.18)),
            egui::StrokeKind::Inside,
        );
        p.text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            badge_text,
            badge_font,
            bcol,
        );
    }
    // 面包屑：文档名 / 标题
    let crumb_left = header.left() + 15.0 + 24.0 + 8.0;
    let crumb_right = badge_rect.left() - 8.0;
    let crumb_w = (crumb_right - crumb_left).max(20.0);
    let doc_w = (crumb_w * 0.30).clamp(36.0, 120.0);
    let (_, _) = galley_at(
        ui,
        r.doc.clone(),
        Pos2::new(crumb_left, header.center().y - 8.0),
        12.0,
        muted,
        false,
        doc_w - 6.0,
    );
    let slash_x = crumb_left + doc_w;
    ui.painter().text(
        Pos2::new(slash_x, header.center().y),
        egui::Align2::CENTER_CENTER,
        "/",
        FontId::proportional(12.0),
        muted.gamma_multiply(0.55),
    );
    let title = entry
        .as_ref()
        .map(|e| e.name.clone())
        .unwrap_or_else(|| r.target.clone());
    let title_x = slash_x + 8.0;
    let _ = galley_at(
        ui,
        title,
        Pos2::new(title_x, header.center().y - 8.0),
        12.0,
        if kind.is_some() { ink } else { err },
        true,
        (crumb_right - title_x).max(10.0),
    );

    // ---------- 正文 ----------
    let mut body_actions: Vec<Action> = Vec::new();
    let body_env_rect = ui
        .scope(|ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(18.0);
                ui.vertical(|ui| {
                    ui.set_width((w - 18.0 - 16.0).max(20.0));
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(11.0);
                    if let Some(entry) = entry {
                        if entry.blocks.is_empty() {
                            ui.label(
                                RichText::new("（这个章节没有正文内容）")
                                    .size(11.5)
                                    .color(muted)
                                    .italics(),
                            );
                        } else {
                            let bt = body_theme(theme);
                            let empty = HashSet::new();
                            let mut sub_env = RenderEnv {
                                theme: &bt,
                                ctx: env.ctx,
                                images: env.images,
                                base_dir: env.base_dir,
                                outline: &[],
                                actions: &mut body_actions,
                                max_width: (w - 34.0).max(20.0),
                                cross_sel: None,
                                folded: &empty,
                                group_tab: 0,
                                code_wrap: true,
                                quote_first: true,
                                quote_last: true,
                            };
                            for (bi, b) in entry.blocks.iter().enumerate() {
                                ui.scope(|ui| {
                                    ui.set_width((w - 34.0).max(20.0));
                                    render_block(ui, 900_000 + bi, b, &mut sub_env, false);
                                });
                                if bi + 1 < entry.blocks.len() {
                                    ui.add_space(3.0);
                                }
                            }
                        }
                    } else {
                        ui.add_space(1.0);
                        ui.label(
                            RichText::new("未找到引用的块")
                                .size(12.0)
                                .strong()
                                .color(err),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("目标文档可能未打开，或标题 / 块 ID 已被改名、删除。")
                                .size(11.5)
                                .color(ink_soft),
                        );
                        ui.add_space(2.0);
                    }
                    ui.add_space(10.0);
                });
                ui.add_space(16.0);
            })
            .response
            .rect
        })
        .inner;

    // ---------- 底栏 ----------
    let footer_top = body_env_rect.bottom().max(header.bottom());
    let footer = Rect::from_min_max(
        Pos2::new(header.left(), footer_top),
        Pos2::new(header.right(), footer_top + FOOT_H),
    );
    // 占位撑开布局游标
    let _ = ui.allocate_rect(footer, Sense::hover());
    {
        let p = ui.painter();
        p.rect_filled(
            footer,
            egui::CornerRadius::same(0),
            mix(
                card_bg,
                primary,
                if theme.kind.is_dark() { 0.05 } else { 0.025 },
            ),
        );
        // 顶部虚线
        let mut x = footer.left() + 1.0;
        while x < footer.right() - 1.0 {
            let x1 = (x + 4.0).min(footer.right() - 1.0);
            p.line_segment(
                [
                    Pos2::new(x, footer.top() + 0.5),
                    Pos2::new(x1, footer.top() + 0.5),
                ],
                Stroke::new(1.0, line),
            );
            x += 8.0;
        }
    }
    // 底栏「查看来源」按钮
    let open_text = "查看来源";
    let open_font = FontId::new(11.0, FontFamily::Name("markd-bold".into()));
    let open_w = ui
        .fonts_mut(|f| f.layout_no_wrap(open_text.to_string(), open_font.clone(), primary))
        .size()
        .x;
    let open_rect = Rect::from_min_size(
        Pos2::new(
            footer.right() - 11.0 - open_w - 16.0,
            footer.center().y - 11.0,
        ),
        Vec2::new(open_w + 16.0, 22.0),
    );
    let open_resp = ui.interact(
        open_rect,
        egui::Id::unique(("embed_open", idx)),
        Sense::click(),
    );
    {
        let p = ui.painter();
        if open_resp.hovered() {
            p.rect_filled(open_rect, egui::CornerRadius::same(6), hover_bg);
        }
        p.text(
            Pos2::new(open_rect.left() + 5.0, footer.center().y),
            egui::Align2::LEFT_CENTER,
            open_text,
            open_font,
            primary,
        );
        paint_chevron(
            p,
            Pos2::new(open_rect.right() - 8.5, footer.center().y),
            primary,
        );
    }
    // 左侧语法
    let syntax = r.syntax();
    let syntax_x = footer.left() + 16.0;
    let syntax_max = (open_rect.left() - 10.0 - syntax_x).max(20.0);
    let mut sjob = LayoutJob::default();
    sjob.wrap.max_width = syntax_max;
    sjob.wrap.max_rows = 1;
    sjob.wrap.break_anywhere = true;
    sjob.append(
        &syntax,
        0.0,
        egui::TextFormat {
            font_id: FontId::new(11.0, FontFamily::Monospace),
            color: muted,
            ..Default::default()
        },
    );
    let sg = ui.fonts_mut(|f| f.layout_job(sjob));
    ui.painter().galley(
        Pos2::new(syntax_x, footer.center().y - sg.size().y * 0.5),
        sg,
        muted,
    );

    let card_rect = Rect::from_min_max(
        Pos2::new(header.left(), start_y),
        Pos2::new(header.right(), footer.bottom()),
    );
    // 回填卡片背景 / 描边 / 左侧竖条（这些占位在内容之前，不会盖住文字和按钮）。
    let hovered = ui.rect_contains_pointer(card_rect);
    let painter = ui.painter();
    painter.set(
        bg_idx,
        egui::epaint::RectShape::filled(card_rect, egui::CornerRadius::same(CARD_RADIUS), card_bg),
    );
    let border_col = if hovered {
        mix(
            line,
            primary,
            if theme.kind.is_dark() { 0.30 } else { 0.38 },
        )
    } else {
        line
    };
    painter.set(
        border_idx,
        egui::epaint::RectShape::stroke(
            card_rect,
            egui::CornerRadius::same(CARD_RADIUS),
            Stroke::new(1.0, border_col),
            egui::StrokeKind::Inside,
        ),
    );
    let mid_y = card_rect.center().y;
    painter.set(
        bar_top_idx,
        egui::epaint::RectShape::filled(
            Rect::from_min_max(card_rect.min, Pos2::new(card_rect.left() + 3.0, mid_y)),
            egui::CornerRadius {
                nw: CARD_RADIUS,
                sw: 0,
                ne: 0,
                se: 0,
            },
            primary,
        ),
    );
    painter.set(
        bar_bottom_idx,
        egui::epaint::RectShape::filled(
            Rect::from_min_max(Pos2::new(card_rect.left(), mid_y), card_rect.max),
            egui::CornerRadius {
                nw: 0,
                sw: CARD_RADIUS,
                ne: 0,
                se: 0,
            },
            primary2,
        ),
    );

    // 动作：复制 / 删除 / 查看来源（正文内的点击一律不穿透成「点进源码编辑」）。
    if copy_resp.clicked() {
        ui.ctx().copy_text(syntax.clone());
        env.actions
            .push(Action::Notify(format!("已复制块引用语法 {syntax}")));
    }
    if remove_resp.clicked() {
        env.actions.push(Action::EmbedRemove(idx));
    }
    if open_resp.clicked() {
        env.actions.push(Action::EmbedOpen(syntax.clone()));
    }
    if hovered && (copy_resp.hovered() || remove_resp.hovered() || open_resp.hovered()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    // 兜底：嵌入正文里的表格/代码等被点击时，动作只进临时 vec，不会影响当前文档。
    body_actions.clear();
    ui.add_space(7.0);
    let _ = (ink, accent, ink_soft, primary2);
    ui.interact(
        card_rect,
        egui::Id::unique(("embed_card", idx)),
        Sense::hover(),
    )
}
