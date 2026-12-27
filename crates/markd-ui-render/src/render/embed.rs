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

fn paint_check_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    painter.add(egui::Shape::line(
        vec![
            c + Vec2::new(-4.2, 0.2),
            c + Vec2::new(-1.2, 3.2),
            c + Vec2::new(4.4, -3.2),
        ],
        stroke,
    ));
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
        3 => paint_check_icon(p, center, Color32::from_rgb(16, 185, 129)),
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
    // 背景先占住绘制顺序（垫在所有内容之下）；描边与左侧竖条等量到整体高度后
    // 再画在内容之上，避免被头部/底栏的浅色底盖住。
    let bg_idx = ui.painter().add(egui::Shape::Noop);

    // ---------- 头部 ----------
    let (header, _) = ui.allocate_exact_size(Vec2::new(w, HEAD_H), Sense::hover());
    let dark = theme.kind.is_dark();
    {
        let p = ui.painter();
        p.rect_filled(
            header,
            egui::CornerRadius {
                nw: CARD_RADIUS,
                ne: CARD_RADIUS,
                sw: 0,
                se: 0,
            },
            mix(card_bg, primary, if dark { 0.055 } else { 0.03 }),
        );
        p.line_segment(
            [
                Pos2::new(header.left() + 14.0, header.bottom() - 0.5),
                Pos2::new(header.right() - 14.0, header.bottom() - 0.5),
            ],
            Stroke::new(1.0, mix(line, card_bg, 0.18)),
        );
        // 图标盒：浅紫底 + 品牌紫线稿，比一整块高饱和渐变更柔和耐看。
        let icon_rect = Rect::from_min_size(
            Pos2::new(header.left() + 15.0, header.top() + 9.0),
            Vec2::splat(24.0),
        );
        let cr = egui::CornerRadius::same(8);
        p.rect_filled(
            icon_rect,
            cr,
            mix(card_bg, primary, if dark { 0.17 } else { 0.11 }),
        );
        p.rect_stroke(
            icon_rect,
            cr,
            Stroke::new(1.0, mix(card_bg, primary, if dark { 0.28 } else { 0.18 })),
            egui::StrokeKind::Inside,
        );
        let glyph_rect = Rect::from_center_size(icon_rect.center(), Vec2::splat(14.0));
        paint_embed_glyph(p, glyph_rect, mix(primary, primary2, 0.35), 1.3);
    }
    // 头部按钮（从右往左）：删除、复制。复制成功后短暂显示对勾反馈。
    let copied_key = egui::Id::unique(("embed_copied", idx));
    let now = ui.input(|i| i.time);
    let copied_recent = ui
        .ctx()
        .data(|d| d.get_temp::<f64>(copied_key))
        .is_some_and(|t| now - t >= 0.0 && now - t < 1.25);
    if copied_recent {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }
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
    )
    .on_hover_text("移除块引用");
    let copy_resp = paint_small_icon_box(
        ui,
        egui::Id::unique(("embed_copy", idx)),
        copy_center,
        if copied_recent {
            Color32::from_rgba_unmultiplied(16, 185, 129, 26)
        } else {
            hover_bg
        },
        if copied_recent {
            Color32::from_rgb(16, 185, 129)
        } else {
            primary
        },
        muted,
        if copied_recent { 3 } else { 0 },
    )
    .on_hover_text(if copied_recent {
        "已复制块引用语法"
    } else {
        "复制块引用语法"
    });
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
            mix(card_bg, bcol, if dark { 0.13 } else { 0.08 }),
        );
        p.rect_stroke(
            badge_rect,
            egui::CornerRadius::same(6),
            Stroke::new(1.0, mix(card_bg, bcol, if dark { 0.22 } else { 0.14 })),
            egui::StrokeKind::Inside,
        );
        p.text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            badge_text,
            badge_font,
            mix(bcol, ink, if dark { 0.18 } else { 0.12 }),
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
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    ui.set_width((w - 20.0 - 18.0).max(20.0));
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
                                max_width: (w - 38.0).max(20.0),
                                cross_sel: None,
                                folded: &empty,
                                group_tab: 0,
                                code_wrap: true,
                                quote_first: true,
                                quote_last: true,
                            };
                            for (bi, b) in entry.blocks.iter().enumerate() {
                                ui.scope(|ui| {
                                    ui.set_width((w - 38.0).max(20.0));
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
                ui.add_space(18.0);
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
    let footer_bg = mix(card_bg, theme.panel, if dark { 0.42 } else { 0.52 });
    {
        let p = ui.painter();
        p.rect_filled(
            footer,
            egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: CARD_RADIUS,
                se: CARD_RADIUS,
            },
            footer_bg,
        );
        // 顶部虚线：比描边更轻一档，避免抢正文注意力。
        let dash = mix(line, footer_bg, 0.28);
        let mut x = footer.left() + 13.0;
        while x < footer.right() - 13.0 {
            let x1 = (x + 4.0).min(footer.right() - 13.0);
            p.line_segment(
                [
                    Pos2::new(x, footer.top() + 0.5),
                    Pos2::new(x1, footer.top() + 0.5),
                ],
                Stroke::new(1.0, dash),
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
            footer.right() - 12.0 - open_w - 22.0,
            footer.center().y - 12.0,
        ),
        Vec2::new(open_w + 22.0, 24.0),
    );
    let open_resp = ui
        .interact(
            open_rect,
            egui::Id::unique(("embed_open", idx)),
            Sense::click(),
        )
        .on_hover_text("跳转到引用来源");
    {
        let p = ui.painter();
        if open_resp.hovered() {
            p.rect_filled(
                open_rect,
                egui::CornerRadius::same(7),
                mix(footer_bg, primary, if dark { 0.20 } else { 0.10 }),
            );
        }
        p.text(
            Pos2::new(open_rect.left() + 7.0, footer.center().y),
            egui::Align2::LEFT_CENTER,
            open_text,
            open_font,
            primary,
        );
        paint_chevron(
            p,
            Pos2::new(open_rect.right() - 11.0, footer.center().y),
            primary,
        );
    }
    // 左侧语法：做成轻量代码胶囊，长语法在按钮前省略，不再像一行散落的灰字。
    let syntax = r.syntax();
    let chip_left = footer.left() + 12.0;
    let chip_max_w = (open_rect.left() - 10.0 - chip_left).max(24.0);
    let mut sjob = LayoutJob::default();
    sjob.wrap.max_width = (chip_max_w - 16.0).max(8.0);
    sjob.wrap.max_rows = 1;
    sjob.wrap.break_anywhere = true;
    sjob.append(
        &syntax,
        0.0,
        egui::TextFormat {
            font_id: FontId::new(11.0, FontFamily::Monospace),
            color: mix(muted, ink_soft, 0.25),
            ..Default::default()
        },
    );
    let sg = ui.fonts_mut(|f| f.layout_job(sjob));
    let chip_w = (sg.size().x + 16.0).min(chip_max_w);
    let chip_rect = Rect::from_min_size(
        Pos2::new(chip_left, footer.center().y - (sg.size().y + 8.0) * 0.5),
        Vec2::new(chip_w, sg.size().y + 8.0),
    );
    {
        let p = ui.painter();
        p.rect_filled(
            chip_rect,
            egui::CornerRadius::same(7),
            mix(footer_bg, card_bg, if dark { 0.42 } else { 0.55 }),
        );
        p.rect_stroke(
            chip_rect,
            egui::CornerRadius::same(7),
            Stroke::new(1.0, mix(footer_bg, line, 0.28)),
            egui::StrokeKind::Inside,
        );
        p.galley(
            Pos2::new(
                chip_rect.left() + 8.0,
                footer.center().y - sg.size().y * 0.5,
            ),
            sg,
            muted,
        );
    }

    let card_rect = Rect::from_min_max(
        Pos2::new(header.left(), start_y),
        Pos2::new(header.right(), footer.bottom()),
    );
    let hovered = ui.rect_contains_pointer(card_rect);
    let hover_t =
        ui.ctx()
            .animate_bool_with_time(egui::Id::unique(("embed_hover", idx)), hovered, 0.16);
    // 回填卡片背景 + 在内容之上描边与左侧 3px 渐变竖条。
    let painter = ui.painter();
    painter.set(
        bg_idx,
        egui::epaint::RectShape::filled(
            card_rect,
            egui::CornerRadius::same(CARD_RADIUS),
            mix(card_bg, primary, hover_t * if dark { 0.025 } else { 0.012 }),
        ),
    );
    if hover_t > 0.01 {
        let alpha = (hover_t * if dark { 34.0 } else { 22.0 }).round() as u8;
        painter.add(egui::epaint::RectShape::stroke(
            card_rect.expand(1.2),
            egui::CornerRadius::same(CARD_RADIUS + 1),
            Stroke::new(
                2.0,
                Color32::from_rgba_unmultiplied(primary.r(), primary.g(), primary.b(), alpha),
            ),
            egui::StrokeKind::Middle,
        ));
    }
    painter.add(egui::epaint::RectShape::stroke(
        card_rect,
        egui::CornerRadius::same(CARD_RADIUS),
        Stroke::new(
            1.0,
            mix(line, primary, hover_t * if dark { 0.42 } else { 0.34 }),
        ),
        egui::StrokeKind::Inside,
    ));
    let bar_col_top = mix(primary, card_bg, if dark { 0.06 } else { 0.04 });
    let bar_col_bottom = mix(primary2, card_bg, if dark { 0.06 } else { 0.04 });
    // 左侧 3px 渐变竖条必须沿卡片内缘的圆角轮廓裁切：直接给 3px 宽的
    // 圆角矩形套 16px 圆角会被 epaint 压成两个尖角，顶到卡片左上/左下角
    // 外面；这里与元数据卡片共用 `left_bar_mesh`，上下端沿圆弧平滑收拢。
    let bar = super::yfm::left_bar_mesh(
        card_rect,
        CARD_RADIUS as f32,
        1.0,
        3.0,
        bar_col_top,
        bar_col_bottom,
    );
    if !bar.indices.is_empty() {
        painter.add(bar);
    }

    // 动作：复制 / 删除 / 查看来源（正文内的点击一律不穿透成「点进源码编辑」）。
    if copy_resp.clicked() {
        ui.ctx().copy_text(syntax.clone());
        ui.ctx().data_mut(|d| d.insert_temp(copied_key, now));
        ui.ctx().request_repaint();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::embed::{EmbedBlockEntry, EmbedIndex, EmbedKind};
    use std::collections::HashMap;

    fn walk_rect<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a egui::epaint::RectShape>) {
        match shape {
            egui::Shape::Rect(r) => out.push(r),
            egui::Shape::Vec(v) => {
                for s in v {
                    walk_rect(s, out);
                }
            }
            _ => {}
        }
    }

    fn walk_mesh<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a egui::epaint::Mesh>) {
        match shape {
            egui::Shape::Mesh(m) => out.push(m),
            egui::Shape::Vec(v) => {
                for s in v {
                    walk_mesh(s, out);
                }
            }
            _ => {}
        }
    }

    /// 回归：左侧渐变竖条的下半段必须是 3px 宽的圆角细条，不能误把整张卡片的
    /// 下半区（正文 + 底栏）铺成一片高饱和品牌紫。同时验证新配色里不再出现
    /// 大面积刺眼的纯紫底色。
    #[test]
    fn embed_card_keeps_accent_bar_narrow_and_body_calm() {
        let theme = Theme::get(crate::theme::ThemeKind::Light);
        let src = Document::new(
            "解释为什么这个办法可行：PostgreSQL 用户名与操作系统用户账户分开。",
            None,
        );
        let r = EmbedRef {
            doc: "01.03-创建数据库".to_string(),
            target: "^blk-demo".to_string(),
        };
        let entry = EmbedBlockEntry {
            id: r.target.clone(),
            kind: EmbedKind::Paragraph,
            name: "1 解释为什么这个办法可行".to_string(),
            desc: String::new(),
            preview: "解释为什么这个办法可行".to_string(),
            syntax: r.syntax(),
            blocks: vec![src.blocks[0].clone()],
        };
        let mut map = HashMap::new();
        map.insert(r.syntax(), entry);
        let index = EmbedIndex {
            map,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(crate::embed::INDEX_CACHE_KEY),
                Arc::new(index),
            )
        });
        let mut images = ImageCache::new();
        let mut actions: Vec<Action> = Vec::new();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(980.0, 320.0))),
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    let mut env = RenderEnv {
                        theme: &theme,
                        ctx: &ctx,
                        images: &mut images,
                        base_dir: None,
                        outline: &[],
                        actions: &mut actions,
                        max_width: 960.0,
                        cross_sel: None,
                        folded: &HashSet::new(),
                        group_tab: 0,
                        code_wrap: true,
                        quote_first: true,
                        quote_last: true,
                    };
                    ui.scope(|ui| {
                        ui.set_width(960.0);
                        let _ = embed_card(ui, &theme, &mut env, 0, &r);
                    });
                });
            },
        );
        out.textures_delta.clear();
        let mut rects = Vec::new();
        for cs in &out.shapes {
            walk_rect(&cs.shape, &mut rects);
        }
        let brand_primary = Color32::from_rgb(99, 102, 241);
        let brand_primary2 = Color32::from_rgb(139, 92, 246);
        for rect in &rects {
            let big = rect.rect.width() > 20.0 && rect.rect.height() > 20.0;
            assert!(
                !(big && (rect.fill == brand_primary || rect.fill == brand_primary2)),
                "不应再出现大面积实心品牌紫底：{:?} fill={:?}",
                rect.rect,
                rect.fill
            );
        }
        // 左侧渐变竖条仍然存在：必须沿卡片内缘的圆角裁切，宽度保持 3px，
        // 上下端从圆弧收口（r=15、bar_w=3 时各缩进 6px），不能在卡片四角冒尖。
        let mut meshes = Vec::new();
        for cs in &out.shapes {
            walk_mesh(&cs.shape, &mut meshes);
        }
        let bar = meshes
            .iter()
            .copied()
            .find(|m| {
                let (mut min_x, mut max_x, mut min_y, mut max_y) = (
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                );
                for v in &m.vertices {
                    min_x = min_x.min(v.pos.x);
                    max_x = max_x.max(v.pos.x);
                    min_y = min_y.min(v.pos.y);
                    max_y = max_y.max(v.pos.y);
                }
                (max_x - min_x - 3.0).abs() < 0.2 && max_y - min_y > 20.0
            })
            .expect("块嵌入卡片左侧应有 3px 宽的渐变竖条网格");
        let bar_rect = Rect::from_min_max(
            bar.vertices
                .iter()
                .map(|v| v.pos)
                .fold(Pos2::new(f32::INFINITY, f32::INFINITY), |a, b| {
                    Pos2::new(a.x.min(b.x), a.y.min(b.y))
                }),
            bar.vertices
                .iter()
                .map(|v| v.pos)
                .fold(Pos2::new(f32::NEG_INFINITY, f32::NEG_INFINITY), |a, b| {
                    Pos2::new(a.x.max(b.x), a.y.max(b.y))
                }),
        );
        let card = rects
            .iter()
            .filter(|r| r.rect.width() > 100.0 && r.rect.height() > 50.0)
            .map(|r| r.rect)
            .filter(|r| {
                r.left() <= bar_rect.left() + 0.1
                    && r.right() >= bar_rect.right()
                    && r.top() <= bar_rect.top()
                    && r.bottom() >= bar_rect.bottom()
            })
            .min_by(|a, b| a.area().total_cmp(&b.area()))
            .expect("应能在卡片背景矩形内找到左侧竖条");
        let inner = card.shrink(1.0);
        let r = CARD_RADIUS as f32 - 1.0;
        let corner_off = r - (r * r - (r - 3.0) * (r - 3.0)).max(0.0).sqrt();
        let min_y = bar_rect.top();
        let max_y = bar_rect.bottom();
        assert!(
            (min_y - (inner.top() + corner_off)).abs() < 0.05,
            "左侧竖条上端应沿卡片圆角收口：min_y={min_y}, 期望={}",
            inner.top() + corner_off
        );
        assert!(
            (max_y - (inner.bottom() - corner_off)).abs() < 0.05,
            "左侧竖条下端应沿卡片圆角收口：max_y={max_y}, 期望={}",
            inner.bottom() - corner_off
        );
        for v in &bar.vertices {
            assert!(
                v.pos.x >= inner.left() - 0.01 && v.pos.x <= inner.left() + 3.01,
                "竖条不应超出卡片内缘左侧 3px：{:?}",
                v.pos
            );
        }
        let top_col = bar
            .vertices
            .iter()
            .min_by(|a, b| a.pos.y.total_cmp(&b.pos.y))
            .unwrap()
            .color;
        let bottom_col = bar
            .vertices
            .iter()
            .max_by(|a, b| a.pos.y.total_cmp(&b.pos.y))
            .unwrap()
            .color;
        assert_ne!(top_col, bottom_col, "左侧竖条应保留上下主题渐变");
        let card_bg = mix(Color32::WHITE, brand_primary, 0.012);
        let bar_top = mix(brand_primary, card_bg, 0.04);
        let bar_bottom = mix(brand_primary2, card_bg, 0.04);
        let t_bottom = (max_y - inner.top()) / inner.height();
        let t_top = (min_y - inner.top()) / inner.height();
        assert_eq!(
            bottom_col,
            mix(bar_top, bar_bottom, t_bottom),
            "竖条下端应在主题主色一到主色二的竖向渐变上"
        );
        assert_eq!(
            top_col,
            mix(bar_top, bar_bottom, t_top),
            "竖条上端应在主题主色一到主色二的竖向渐变上"
        );
    }
}
