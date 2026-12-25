//! 块级渲染入口：按 AST 块类型分派到行内 / 表格 / 代码块 / 图表 / 图片。

use super::*;
use markd_ui_architecture::{ArchitectureCanvas, ArchitectureGraph, ArchitectureStyle};

/// 文档内的架构图块：复用编辑器的自绘渲染器，但不显示锚点、不接管拖拽。
/// 高度按图形宽高比自适应，矮图不留大片空白，宽图也不会被压扁。
fn draw_architecture(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    max_width: f32,
) -> egui::Response {
    let graph = ArchitectureGraph::from_source(code);
    let bounds = graph.bounds_or_default();
    let width = (max_width - 24.0).max(320.0);
    let ratio = bounds.height() / bounds.width().max(1.0);
    let height = (width * ratio + 48.0).clamp(220.0, 420.0);
    let style = ArchitectureStyle::from_theme(
        theme.bg,
        theme.panel,
        theme.text,
        theme.dim,
        theme.accent,
        theme.border,
        theme.kind.is_dark(),
    );
    ArchitectureCanvas::draw_readonly(ui, &graph, &style, egui::vec2(width, height))
}

/// 代码面板的操作按钮（折叠 / 删除 / 复制 / 自动换行），从右往左排。
/// 普通代码块把它们画在功能栏那一行，YAML Front Matter 画在悬停浮现的悬浮条里，
/// 两处行为完全一致。`show_wrap = false` 时（YAML Front Matter）不画换行按钮。
/// 返回是否点了「复制」。
#[allow(dead_code)]
fn panel_buttons(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &mut RenderEnv<'_>,
    idx: usize,
    folded: bool,
    show_wrap: bool,
    wrap_active: bool,
) -> bool {
    let mut copied = false;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        // 最右：折叠/展开；其次删除（弹确认窗）；再复制；最左：自动换行
        let fold_label = if folded { "展开" } else { "折叠" };
        if ui
            .button(egui::RichText::new(fold_label).size(theme.body * 0.85))
            .on_hover_cursor(egui::CursorIcon::Default)
            .clicked()
        {
            env.actions.push(Action::FoldToggle(idx));
        }
        if !folded {
            if ui
                .button(egui::RichText::new("删除").size(theme.body * 0.85))
                .on_hover_cursor(egui::CursorIcon::Default)
                .clicked()
            {
                env.actions.push(Action::AskDeleteBlock(idx));
            }
            if ui
                .button(egui::RichText::new("复制").size(theme.body * 0.85))
                .on_hover_cursor(egui::CursorIcon::Default)
                .clicked()
            {
                copied = true;
            }
            if show_wrap && code_wrap_button(ui, theme, wrap_active) {
                env.actions.push(Action::ToggleCodeWrap);
            }
        }
    });
    copied
}

/// 代码正文的排版与滚动方式。
struct CodeBody {
    resp: egui::Response,
    galley: std::sync::Arc<egui::Galley>,
    /// 非换行模式下内容视口的裁剪矩形（屏幕坐标），用于裁剪选区 overlay。
    clip: Option<Rect>,
    /// 非换行模式且内容横向溢出时，悬浮滚动条所占条带的上缘（内容底边）。
    bar_top: Option<f32>,
}

/// 排版代码正文：
/// - `wrap = true`：按面板可用宽度折行（沿用 `layout_label`，会覆盖其 `max_width`）；
/// - `wrap = false`：整段按无限宽排版并放进横向 `ScrollArea`，只在内容溢出时显示
///   一条主题色悬浮滚动条；返回裁剪矩形与滚动条上缘供上层裁剪选区 / 排除滚动条点击。
#[allow(clippy::too_many_arguments)]
fn code_body(
    ui: &mut egui::Ui,
    theme: &Theme,
    id_salt: (&'static str, usize),
    lang: &str,
    code: &str,
    max_width: f32,
    wrap: bool,
    openness: f32,
) -> CodeBody {
    if wrap {
        let (resp, galley) = ui
            .scope(|ui| {
                ui.set_opacity(openness);
                layout_label(ui, code_job(code, lang, theme), max_width, Sense::hover())
            })
            .inner;
        CodeBody {
            resp,
            galley,
            clip: None,
            bar_top: None,
        }
    } else {
        ui.scope(|ui| {
            apply_code_scroll_style(ui, theme);
            ui.set_opacity(openness);
            let sc = egui::ScrollArea::horizontal()
                .id_salt(id_salt)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_opacity(openness);
                    // `code_job` 固定 `break_anywhere = true`，非换行必须覆盖掉，
                    // 否则长行仍会在任意字符处折断。
                    let mut job = code_job(code, lang, theme);
                    job.wrap.max_width = f32::INFINITY;
                    job.wrap.break_anywhere = false;
                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                    let resp = ui.add(
                        egui::Label::new(egui::WidgetText::Galley(galley.clone()))
                            .sense(Sense::hover()),
                    );
                    (resp, galley)
                });
            let (resp, galley) = sc.inner;
            let has_hscroll = sc.content_size.x > sc.inner_rect.width() + 0.5;
            let clip = sc.inner_rect.intersect(ui.clip_rect());
            CodeBody {
                resp,
                galley,
                clip: Some(clip),
                bar_top: has_hscroll.then_some(sc.inner_rect.bottom()),
            }
        })
        .inner
    }
}

/// 部分折叠时只渲染前 keep 行预览：保留语法高亮，但不提供滚动/选区交互，
/// 高度裁到 `keep * 行高 + 2`（对齐网页 `data-cb-fold="part"` 的 `height` + `overflow:hidden`）。
#[allow(clippy::too_many_arguments)]
fn code_partial_preview(
    ui: &mut egui::Ui,
    theme: &Theme,
    lang: &str,
    code: &str,
    keep_lines: usize,
    line_h: f32,
    max_width: f32,
    wrap: bool,
) -> egui::Response {
    let avail = max_width.min(ui.available_width()).max(40.0);
    let mut job = code_job(code, lang, theme);
    if wrap {
        job.wrap.max_width = avail;
        job.wrap.break_anywhere = true;
    } else {
        job.wrap.max_width = f32::INFINITY;
        job.wrap.break_anywhere = false;
    }
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let full_h = galley.size().y.max(line_h);
    let h = (keep_lines.max(1) as f32 * line_h + 2.0).min(full_h);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, h), Sense::hover());
    let clip = rect.intersect(ui.clip_rect());
    ui.painter()
        .with_clip_rect(clip)
        .galley(rect.min, galley, theme.text);
    resp
}

fn mix_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgba_unmultiplied(
        m(a.r(), b.r()),
        m(a.g(), b.g()),
        m(a.b(), b.b()),
        m(a.a(), b.a()),
    )
}

fn with_a(c: egui::Color32, a: f32) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// 折叠摘要卡（对齐网页 `.cb-fold-ui`）：
/// - 部分折叠：`已收起 N 行` + `保留前 K 行预览 · 共 T 行` + 紫色渐变「展开全部」；
/// - 完整折叠（关闭预览或行数太少）：`已折叠` + `语言 · T 行 · 首行摘要` + 柔和紫底「展开」。
/// 整条卡片可点击展开；返回卡片矩形。
#[allow(clippy::too_many_arguments)]
fn code_fold_summary(
    ui: &mut egui::Ui,
    theme: &Theme,
    idx: usize,
    lang_name: &str,
    code: &str,
    partial: bool,
    keep: usize,
    actions: &mut Vec<Action>,
) -> Rect {
    let dark = theme.kind.is_dark();
    let w = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::hover());
    let resp = ui.interact(
        rect,
        ui.make_persistent_id(("cb_fold_summary", idx)),
        Sense::click(),
    );
    let ht = ui.ctx().animate_bool_with_time(
        ui.make_persistent_id(("cb_fold_summary_h", idx)),
        resp.hovered(),
        0.14,
    );
    let p = ui.painter().clone();
    let primary = if dark {
        egui::Color32::from_rgb(154, 162, 255)
    } else {
        egui::Color32::from_rgb(99, 102, 241)
    };
    let primary2 = if dark {
        egui::Color32::from_rgb(183, 156, 255)
    } else {
        egui::Color32::from_rgb(139, 92, 246)
    };
    let card = if dark {
        egui::Color32::from_rgb(21, 28, 48)
    } else {
        egui::Color32::from_rgb(255, 255, 255)
    };
    let line = if dark {
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 23)
    } else {
        egui::Color32::from_rgba_unmultiplied(27, 34, 51, 26)
    };
    let ink = if dark {
        egui::Color32::from_rgb(240, 243, 255)
    } else {
        egui::Color32::from_rgb(26, 36, 56)
    };
    let soft = if dark {
        egui::Color32::from_rgb(170, 180, 210)
    } else {
        egui::Color32::from_rgb(85, 97, 123)
    };
    let radius = 12.0;
    // 卡片底：主色 5%→1.5% 的极浅渐变（悬停加深一档）+ 细描边 + 轻阴影。
    let top = mix_color(
        card,
        primary,
        if dark {
            0.13 + 0.04 * ht
        } else {
            0.05 + 0.025 * ht
        },
    );
    let bottom = mix_color(
        card,
        primary,
        if dark {
            0.07 + 0.03 * ht
        } else {
            0.015 + 0.015 * ht
        },
    );
    let border = mix_color(line, primary, if dark { 0.30 } else { 0.15 + 0.14 * ht });
    p.add(
        egui::epaint::Shadow {
            offset: [0, 1],
            blur: 2,
            spread: 0,
            color: if dark {
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 56)
            } else {
                egui::Color32::from_rgba_unmultiplied(20, 30, 60, 10)
            },
        }
        .as_shape(rect, radius),
    );
    p.rect_filled(rect, radius, bottom);
    p.add(crate::theme::rounded_vertical_gradient_shape(
        rect, radius, top, bottom,
    ));
    p.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );

    // 左侧 20x20 图标块
    let ic = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.center().y - 10.0),
        Vec2::splat(20.0),
    );
    if partial {
        paint_rounded_gradient_rect(&p, ic, 6.0, primary, primary2);
    } else {
        p.rect_filled(
            ic,
            egui::CornerRadius::same(6),
            with_a(primary, if dark { 0.20 } else { 0.10 }),
        );
    }
    let ic_col = if partial {
        egui::Color32::WHITE
    } else {
        primary
    };
    let c = ic.center();
    let s = 5.0;
    // chevron：部分折叠朝下（可继续展开），完整折叠朝上/下均可，这里统一用下箭头。
    p.add(egui::Shape::line(
        vec![
            Pos2::new(c.x - s, c.y - s * 0.45),
            Pos2::new(c.x, c.y + s * 0.55),
            Pos2::new(c.x + s, c.y - s * 0.45),
        ],
        egui::Stroke::new(1.8, ic_col),
    ));

    // 右侧胶囊按钮
    let lines = code.lines().count().max(1);
    let pill_label = if partial { "展开全部" } else { "展开" };
    let pill_font = egui::FontId::new(10.5, egui::FontFamily::Proportional);
    let pill_w = if partial { 62.0 } else { 46.0 };
    let pill_h = if partial { 24.0 } else { 22.0 };
    let pill = Rect::from_min_max(
        Pos2::new(rect.right() - 10.0 - pill_w, rect.center().y - pill_h * 0.5),
        Pos2::new(rect.right() - 10.0, rect.center().y + pill_h * 0.5),
    );
    if partial {
        paint_rounded_gradient_rect(&p, pill, 7.0, primary, primary2);
        p.text(
            pill.center(),
            egui::Align2::CENTER_CENTER,
            pill_label,
            pill_font,
            egui::Color32::WHITE,
        );
    } else {
        p.rect_filled(
            pill,
            egui::CornerRadius::same(6),
            with_a(primary, if dark { 0.22 } else { 0.10 }),
        );
        p.text(
            pill.center(),
            egui::Align2::CENTER_CENTER,
            pill_label,
            pill_font,
            primary,
        );
    }

    // 文本区
    let text_left = ic.right() + 8.0;
    let text_right = pill.left() - 8.0;
    let hidden = lines.saturating_sub(keep).max(1);
    let bold_font = egui::FontId::new(11.0, egui::FontFamily::Proportional);
    if partial {
        p.text(
            Pos2::new(text_left, rect.center().y - 1.0),
            egui::Align2::LEFT_BOTTOM,
            format!("已收起 {hidden} 行"),
            bold_font.clone(),
            ink,
        );
        let sub = format!("保留前 {keep} 行预览 · 共 {lines} 行");
        p.text(
            Pos2::new(text_left, rect.center().y + 1.5),
            egui::Align2::LEFT_TOP,
            sub,
            egui::FontId::new(10.0, egui::FontFamily::Proportional),
            soft,
        );
    } else {
        p.text(
            Pos2::new(text_left, rect.center().y - 1.0),
            egui::Align2::LEFT_BOTTOM,
            "已折叠",
            bold_font.clone(),
            ink,
        );
        let first = code.lines().next().unwrap_or("").trim();
        let mut snippet: String = first.chars().take(28).collect();
        if first.chars().count() > 28 {
            snippet.push('…');
        }
        let sub = if snippet.is_empty() {
            format!("{lang_name} · {lines} 行")
        } else {
            format!("{lang_name} · {lines} 行 · {snippet}")
        };
        let galley = ui.painter().layout_no_wrap(
            sub,
            egui::FontId::new(10.0, egui::FontFamily::Proportional),
            soft,
        );
        let clip = Rect::from_min_max(
            Pos2::new(text_left, rect.top() + 4.0),
            Pos2::new(text_right, rect.bottom() - 4.0),
        );
        p.with_clip_rect(clip).add(egui::Shape::galley(
            Pos2::new(text_left, rect.center().y + 1.5),
            galley,
            soft,
        ));
    }
    let _ = text_right;

    if resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        actions.push(Action::FoldToggle(idx));
    }
    rect
}

fn paint_rounded_gradient_rect(
    p: &egui::Painter,
    rect: Rect,
    radius: f32,
    top: egui::Color32,
    bottom: egui::Color32,
) {
    // 渐变方向按 145° 近似成竖向 + 横向叠色：左亮右深，与网页主色渐变观感一致。
    let r = egui::CornerRadius::same(radius as u8);
    p.rect_filled(rect, r, top);
    p.add(crate::theme::rounded_vertical_gradient_shape(
        rect, radius, top, bottom,
    ));
}

/// 代码块外观的面板：统一功能栏（语言 / 自动换行 / 行号 / 复制 / 删除 / 折叠 / 设置）
/// + 语法高亮代码区；折叠时只收起代码正文，功能栏完整保留、下方换成简洁的折叠摘要条。
/// `lang_editable=false` 时语言位显示固定标签——YAML Front Matter 走这条：外观与普通
/// 代码块一致，但语言恒为 yaml（`Action::SetLang` 也只对 Code 块生效，改它没有意义）。
/// 返回整块 Response，供上层判定点击激活与跨块拖选的选区矩形。
#[allow(clippy::too_many_arguments)]
fn code_panel(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &mut RenderEnv<'_>,
    idx: usize,
    lang: &str,
    code: &str,
    quote: usize,
    lang_editable: bool,
) -> egui::Response {
    let folded = env.folded.contains(&idx);
    // 折叠动画：1=完全展开、0=完全折叠，中间平滑过渡。
    let openness = env.ctx.animate_value_with_time(
        egui::Id::unique(("code_fold", idx)),
        if folded { 0.0 } else { 1.0 },
        0.18,
    );
    let lines = code.lines().count().max(1);
    let prefs = code_prefs(env.ctx);
    let marks = prefs.marks.get(&idx).cloned().unwrap_or_default();
    // YAML Front Matter 固定折行、不提供换行开关；普通代码块跟随全局偏好。
    let wrap = env.code_wrap || !lang_editable;
    let mut copied = false;
    let mut new_lang: Option<String> = None;
    let mut header_rect = Rect::NOTHING;
    let mut galley_at: Option<(std::sync::Arc<egui::Galley>, Pos2, Option<Rect>)> = None;
    let mut bar_top: Option<f32> = None;

    let hr = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if quote > 0 {
            ui.add_space(super::quote_indent(quote) + theme.quote_bar_width + super::QUOTE_PAD_X);
        }
        let r = ui
            .vertical(|ui| {
                code_panel_shell(
                    ui,
                    theme,
                    ui.make_persistent_id(("code_shell_hover", idx)),
                    prefs.shadow_scale,
                    |ui| {
                        let bar = code_bar(
                            ui,
                            theme,
                            idx,
                            lang,
                            code,
                            folded,
                            lang_editable,
                            env.actions,
                        );
                        header_rect = bar.header_rect;
                        copied |= bar.copied;
                        if let Some(l) = bar.new_lang {
                            new_lang = Some(l);
                        }
                        ui.add_space(5.0);
                        // 折叠预览：保留前 K 行（关闭预览或行数不足以裁切时走完整折叠）。
                        let keep_pref = prefs.fold_preview_lines.clamp(1, 50);
                        let keep = keep_pref.min(lines.saturating_sub(1)).max(1);
                        let partial_fold = folded && prefs.fold_preview && lines > keep_pref;
                        if folded || openness <= 0.0 {
                            if partial_fold {
                                // 中间代码卡：只画前 keep 行并裁切，整卡可点击展开。
                                let show_ln = prefs.show_line_numbers;
                                let line_h = theme.code_line_height();
                                let left_pad = if show_ln { 8.0 } else { 18.0 };
                                code_inner_card(
                                    ui,
                                    theme,
                                    egui::Margin {
                                        left: left_pad as i8,
                                        right: 14,
                                        top: 7,
                                        bottom: 0,
                                    },
                                    |ui| {
                                        ui.horizontal_top(|ui| {
                                            ui.spacing_mut().item_spacing.x = 0.0;
                                            if show_ln {
                                                ui.add_space(58.0);
                                            }
                                            ui.vertical(|ui| {
                                                let body_w = (env.max_width
                                                    - 12.0
                                                    - left_pad
                                                    - 14.0
                                                    - if show_ln { 58.0 } else { 0.0 })
                                                .max(120.0);
                                                let preview_src = code
                                                    .lines()
                                                    .take(keep)
                                                    .collect::<Vec<_>>()
                                                    .join("\n");
                                                let _ = code_partial_preview(
                                                    ui,
                                                    theme,
                                                    lang,
                                                    &preview_src,
                                                    keep,
                                                    line_h,
                                                    body_w,
                                                    wrap,
                                                );
                                            });
                                        });
                                    },
                                );
                                let preview_rect = Rect::from_min_size(
                                    Pos2::new(header_rect.left(), header_rect.bottom() + 5.0),
                                    Vec2::new(
                                        header_rect.width(),
                                        7.0 + keep as f32 * line_h + 2.0,
                                    ),
                                );
                                let preview_resp = ui.interact(
                                    preview_rect,
                                    ui.make_persistent_id(("cb_preview_expand", idx)),
                                    Sense::click(),
                                );
                                if preview_resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    env.actions.push(Action::FoldToggle(idx));
                                }
                                if show_ln {
                                    let gutter_body = Rect::from_min_max(
                                        Pos2::new(
                                            preview_rect.left() + 2.0,
                                            preview_rect.top() + 8.0,
                                        ),
                                        Pos2::new(
                                            preview_rect.left() + 56.0,
                                            preview_rect.bottom() - 4.0,
                                        ),
                                    );
                                    let _ = paint_code_gutter(
                                        ui,
                                        &ui.painter().clone(),
                                        theme,
                                        idx,
                                        keep,
                                        gutter_body,
                                        line_h,
                                        &marks,
                                        env.actions,
                                    );
                                }
                                ui.add_space(5.0);
                            }
                            let lang_name: String = if lang.is_empty() {
                                "纯文本".to_string()
                            } else {
                                lang.to_string()
                            };
                            let _ = code_fold_summary(
                                ui,
                                theme,
                                idx,
                                &lang_name,
                                code,
                                partial_fold,
                                keep,
                                env.actions,
                            );
                            return;
                        }
                        // 展开态：中间代码卡（白→#FBFCFF 渐变 + 圆角 + 细内描边）。
                        let show_ln = prefs.show_line_numbers;
                        let left_pad = if show_ln { 8.0 } else { 18.0 };
                        let mut code_body_out: Option<CodeBody> = None;
                        let card = code_inner_card(
                            ui,
                            theme,
                            egui::Margin {
                                left: left_pad as i8,
                                right: 14,
                                top: 7,
                                bottom: 7,
                            },
                            |ui| {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    if show_ln {
                                        ui.add_space(58.0);
                                    }
                                    ui.vertical(|ui| {
                                        let body_w = (env.max_width
                                            - 12.0
                                            - left_pad
                                            - 14.0
                                            - if show_ln { 58.0 } else { 0.0 })
                                        .max(120.0);
                                        let body = code_body(
                                            ui,
                                            theme,
                                            ("code_scroll", idx),
                                            lang,
                                            code,
                                            body_w,
                                            wrap,
                                            openness,
                                        );
                                        bar_top = body.bar_top;
                                        code_body_out = Some(body);
                                    });
                                });
                            },
                        );
                        let card_rect = card.response.rect;
                        if let Some(body) = code_body_out {
                            let text_origin = body.resp.rect.min;
                            galley_at = Some((body.galley.clone(), text_origin, body.clip));
                            if show_ln {
                                let line_h = theme.code_line_height();
                                let gutter_body = Rect::from_min_max(
                                    Pos2::new(card_rect.left() + 2.0, card_rect.top() + 8.0),
                                    Pos2::new(card_rect.left() + 56.0, card_rect.bottom() - 8.0),
                                );
                                let _ = paint_code_gutter(
                                    ui,
                                    &ui.painter().clone(),
                                    theme,
                                    idx,
                                    lines,
                                    gutter_body,
                                    line_h,
                                    &marks,
                                    env.actions,
                                );
                            }
                        }
                    },
                )
            })
            .inner;
        if quote > 0 {
            let rect = r.response.rect;
            let bw = theme.quote_bar_width;
            let bar_x = rect.left() - (bw + super::QUOTE_PAD_X);
            ui.painter().rect_filled(
                Rect::from_min_max(
                    Pos2::new(bar_x, rect.top()),
                    Pos2::new(bar_x + bw, rect.bottom()),
                ),
                1.0,
                theme.quote_bar,
            );
            ui.add_space(super::QUOTE_PAD_X);
        }
        r
    });
    let r = hr.inner;
    if copied {
        env.ctx.copy_text(code.to_string());
        env.actions.push(Action::Notify("复制成功".to_string()));
    }
    if let Some(l) = new_lang {
        env.actions.push(Action::SetLang(idx, l));
    }
    // 折叠态没有代码正文：不要再在摘要条上覆盖一层可点击的正文命中区，
    // 否则它会抢走折叠摘要的点击（整条摘要点击展开会失效），也会让点击摘要被当成激活块。
    if folded || openness <= 0.0 {
        return r.response;
    }
    let mut zone = Rect::from_min_max(
        Pos2::new(r.response.rect.left(), header_rect.bottom()),
        r.response.rect.right_bottom(),
    );
    if let Some(bt) = bar_top {
        zone.max.y = zone.max.y.min(bt);
    }
    let content = ui.interact(
        zone,
        ui.scope_id().with(("code_click", idx)),
        Sense::click(),
    );
    if let Some((galley, origin, clip)) = &galley_at {
        let len = code.chars().count();
        let band = (zone.left(), zone.right());
        if let Some((s0, e0)) = cross_sel_chars(env.cross_sel, idx, len) {
            let shapes = selection_shapes(
                galley,
                *origin,
                (s0, e0),
                selection_overlay(theme),
                Some(band),
            );
            if !shapes.is_empty() {
                match clip {
                    Some(clip) => {
                        ui.painter()
                            .with_clip_rect(*clip)
                            .add(egui::Shape::Vec(shapes));
                    }
                    None => {
                        ui.painter().add(egui::Shape::Vec(shapes));
                    }
                }
            }
        }
        let anchored_here = env.cross_sel.is_some_and(|(a, ..)| a == idx);
        let hit = |p: Pos2| {
            let below_bar = bar_top.is_none_or(|bt| p.y <= bt + 0.5);
            let in_band = p.x >= band.0
                && p.x <= band.1
                && p.y >= zone.top() - 2.0
                && p.y <= zone.bottom() + 2.0;
            in_band || (anchored_here && below_bar && r.response.rect.contains(p))
        };
        let char_at = |p: Pos2| galley.cursor_from_pos(p - *origin).index.0.min(len);
        let pressed_now = env
            .ctx
            .input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
        if pressed_now {
            if let Some(p) = env
                .ctx
                .input(|i| i.pointer.press_origin())
                .filter(|p| pointer_on_ui_layer(ui, *p))
                .filter(|p| hit(*p))
            {
                let (cell, caret) = press_cells(galley, p - *origin);
                env.actions.push(Action::PressCell(idx, cell, caret));
                env.actions.push(Action::CrossDrag(idx, caret, true));
            }
        } else if anchored_here
            && env.ctx.input(|i| i.pointer.primary_down())
            && let Some(q) = env
                .ctx
                .input(|i| i.pointer.interact_pos())
                .filter(|q| pointer_on_ui_layer(ui, *q))
                .filter(|q| hit(*q))
        {
            env.actions.push(Action::CrossDrag(idx, char_at(q), false));
        }
        if content.clicked()
            && !folded
            && let Some(p) = env
                .ctx
                .input(|i| i.pointer.interact_pos())
                .filter(|p| hit(*p))
        {
            env.actions.push(Action::Caret(idx, p - *origin));
        }
    }
    content.union(r.response)
}

/// 提示框图标：按参考页 `markdown-toolbar.html` 的五种 SVG 线稿自绘（24 网格）。
/// 提醒=铃铛、建议=灯泡、重要=星标、注意=三角、警告=六边形警示牌。
/// 弹窗预览与正文里的提示块共用这一份绘制，避免两处造型不一致。
pub fn paint_callout_icon(painter: &egui::Painter, rect: Rect, kind: CalloutKind, color: Color32) {
    let s = rect.width() / 24.0;
    let o = rect.min;
    let pt = |x: f32, y: f32| Pos2::new(o.x + x * s, o.y + y * s);
    let stroke = Stroke::new((1.9 * s).max(1.0), color);
    let poly = |pts: Vec<Pos2>, closed: bool| {
        if closed {
            painter.add(egui::Shape::closed_line(pts, stroke));
        } else {
            painter.add(egui::Shape::line(pts, stroke));
        }
    };
    let cubic = |p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, n: usize| -> Vec<Pos2> {
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let u = 1.0 - t;
                Pos2::new(
                    u * u * u * p0.x
                        + 3.0 * u * u * t * p1.x
                        + 3.0 * u * t * t * p2.x
                        + t * t * t * p3.x,
                    u * u * u * p0.y
                        + 3.0 * u * u * t * p1.y
                        + 3.0 * u * t * t * p2.y
                        + t * t * t * p3.y,
                )
            })
            .collect()
    };
    match kind {
        CalloutKind::Note => {
            // 铃铛：圆顶 + 两侧钟裙 + 底部横边 + 下摆小弧。
            let mut pts = Vec::new();
            for i in 0..=28 {
                let a = -(i as f32 / 28.0) * std::f32::consts::PI;
                pts.push(pt(12.0 + 6.0 * a.cos(), 8.5 + 6.0 * a.sin()));
            }
            let last = *pts.last().unwrap();
            pts.extend(cubic(last, pt(6.0, 15.0), pt(3.5, 15.0), pt(3.5, 17.0), 12));
            pts.push(pt(20.5, 17.0));
            pts.extend(cubic(
                pt(20.5, 17.0),
                pt(20.5, 15.0),
                pt(18.0, 15.0),
                pt(18.0, 8.5),
                12,
            ));
            poly(pts, false);
            let arc: Vec<Pos2> = (0..=14)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 - i as f32 / 14.0);
                    pt(12.0 + 2.2 * a.cos(), 20.5 + 2.2 * a.sin())
                })
                .collect();
            poly(arc, false);
        }
        CalloutKind::Tip => {
            let mut pts = Vec::new();
            for i in 0..=38 {
                let a = (-90.0 - i as f32 * 142.0 / 38.0).to_radians();
                pts.push(pt(12.0 + 6.5 * a.cos(), 9.5 + 6.5 * a.sin()));
            }
            let a = pts.last().copied().unwrap();
            pts.extend(cubic(a, pt(8.6, 15.8), pt(9.0, 16.4), pt(9.4, 17.0), 6));
            pts.push(pt(14.6, 17.0));
            pts.extend(cubic(
                pt(14.6, 17.0),
                pt(15.1, 16.4),
                pt(15.3, 15.6),
                pt(16.0, 14.6),
                6,
            ));
            for i in 0..=26 {
                let a = (52.0 - i as f32 * 142.0 / 26.0).to_radians();
                pts.push(pt(12.0 + 6.5 * a.cos(), 9.5 + 6.5 * a.sin()));
            }
            poly(pts, false);
            poly(vec![pt(9.2, 18.0), pt(14.8, 18.0)], false);
            poly(vec![pt(10.2, 21.0), pt(13.8, 21.0)], false);
        }
        CalloutKind::Important => {
            let pts = vec![
                pt(12.0, 3.0),
                pt(14.7, 8.6),
                pt(20.9, 9.5),
                pt(16.4, 13.8),
                pt(17.5, 19.9),
                pt(12.0, 17.1),
                pt(6.5, 19.9),
                pt(7.6, 13.8),
                pt(3.1, 9.5),
                pt(9.3, 8.6),
            ];
            poly(pts, true);
        }
        CalloutKind::Caution => {
            let pts = vec![pt(12.0, 3.6), pt(2.6, 19.4), pt(21.4, 19.4)];
            poly(pts, true);
            poly(vec![pt(12.0, 9.2), pt(12.0, 13.6)], false);
            painter.circle_filled(pt(12.0, 16.8), (1.05 * s).max(0.7), color);
        }
        CalloutKind::Warning => {
            let pts = vec![
                pt(8.2, 2.5),
                pt(15.8, 2.5),
                pt(21.5, 8.2),
                pt(21.5, 15.8),
                pt(15.8, 21.5),
                pt(8.2, 21.5),
                pt(2.5, 15.8),
                pt(2.5, 8.2),
            ];
            poly(pts, true);
            poly(vec![pt(12.0, 8.0), pt(12.0, 13.0)], false);
            painter.circle_filled(pt(12.0, 16.4), (1.05 * s).max(0.7), color);
        }
    }
}

fn callout_mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        m(a.r(), b.r()),
        m(a.g(), b.g()),
        m(a.b(), b.b()),
        m(a.a(), b.a()),
    )
}

/// 把提示块内容拆成「自定义标题 + 正文」：
/// 插入弹窗写入的 `> [!NOTE]` 后第一行是 `**标题**`，解析后是首个 `Strong`；
/// 没有显式标题的旧写法（`> [!NOTE]\n> 正文`）返回 `None`，标题回退到类型默认名。
pub(crate) fn split_callout_content(content: &[Inline]) -> (Option<Vec<Inline>>, &[Inline]) {
    if let Some(Inline::Strong(title)) = content.first() {
        let body = match content.get(1) {
            Some(Inline::Break) => &content[2..],
            _ => &content[1..],
        };
        return (Some(title.clone()), body);
    }
    (None, content)
}

/// 提示框：`> [!NOTE]` / `> [!TIP]` 等标记解析出的 Div。
/// 造型对齐参考页 `.md-callout`：整圈浅色底 + 细描边圆角卡片、左侧 3px 竖条、
/// 26×26 图标盒、标题与正文两行；颜色随语义类型变化，浅色 / 深色都跟随主题表面。
fn callout_panel(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &mut RenderEnv<'_>,
    idx: usize,
    kind: CalloutKind,
    content: &[Inline],
    color: Color32,
) -> egui::Response {
    let dark = theme.kind.is_dark();
    // 语义色与参考页 `.md-callout.note/tip/important/warn/danger` 的 `--co` 一致。
    let base = match kind {
        CalloutKind::Note => Color32::from_rgb(0x3b, 0x82, 0xf6),
        CalloutKind::Tip => Color32::from_rgb(0x10, 0xb9, 0x81),
        CalloutKind::Important => Color32::from_rgb(0x8b, 0x5c, 0xf6),
        CalloutKind::Caution => Color32::from_rgb(0xf5, 0x9e, 0x0b),
        CalloutKind::Warning => Color32::from_rgb(0xf4, 0x3f, 0x5e),
    };
    let paper = theme.bg;
    let paper_ink = theme.text;
    let paper_soft = callout_mix(theme.text, theme.bg, 0.32);
    let line = if dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 18)
    } else {
        Color32::from_rgba_unmultiplied(20, 30, 60, 18)
    };
    let bg = callout_mix(paper, base, if dark { 0.13 } else { 0.07 });
    let border = callout_mix(base, line, if dark { 0.66 } else { 0.76 });
    let title_color = callout_mix(base, paper_ink, 0.24);
    let icon_bg = callout_mix(paper, base, if dark { 0.18 } else { 0.13 });
    let icon_color = callout_mix(base, paper_ink, if dark { 0.24 } else { 0.18 });
    let icon_ring = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 41);

    let (custom_title, body_slice) = split_callout_content(content);
    let title_text: String = match &custom_title {
        Some(parts) => inline_plain(parts),
        None => kind.title().to_string(),
    };
    let text_size = theme.body * 0.9;
    let avail_w = ui.available_width();

    let outer = egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(14)
        .inner_margin(egui::Margin {
            left: 18,
            right: 16,
            top: 13,
            bottom: 13,
        })
        .show(ui, |ui| {
            ui.set_width((avail_w - 36.0).max(10.0));
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 11.0;
                let (raw_icon, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                let icon_rect = raw_icon.translate(Vec2::new(0.0, 1.0));
                let ip = ui.painter();
                ip.rect_filled(icon_rect, egui::CornerRadius::same(8), icon_bg);
                ip.rect_stroke(
                    icon_rect,
                    egui::CornerRadius::same(8),
                    Stroke::new(1.0, icon_ring),
                    egui::StrokeKind::Inside,
                );
                paint_callout_icon(
                    ip,
                    Rect::from_center_size(icon_rect.center(), Vec2::splat(16.0)),
                    kind,
                    icon_color,
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.label(
                        egui::RichText::new(title_text)
                            .size(text_size)
                            .strong()
                            .color(title_color),
                    );
                    ui.add_space(2.0);
                    if !body_slice.is_empty() {
                        text_response(
                            ui, body_slice, theme, text_size, paper_soft, false, env, idx, None,
                        );
                    } else {
                        ui.add_space(1.0);
                    }
                });
            });
        });
    let rect = outer.response.rect;
    // 左侧 3px 竖条：上下各缩 12px，右侧圆头（CSS `border-radius:0 99px 99px 0`）。
    let bar_h = (rect.height() - 24.0).max(0.0);
    if bar_h > 0.0 {
        let bar = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + 12.0),
            Vec2::new(3.0, bar_h),
        );
        let bar_color = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 209);
        ui.painter().rect_filled(
            bar,
            egui::CornerRadius {
                nw: 0,
                sw: 0,
                ne: 2,
                se: 2,
            },
            bar_color,
        );
    }
    let _ = color;
    outer.response
}

/// 目录的折叠状态键：整卡折叠（标题栏箭头 / 右键菜单）与父级三级子标题展开集合。
/// 统一使用全局 root Id，app 层右键菜单可以直接读写同一份临时状态。
fn toc_open_key(idx: usize) -> egui::Id {
    egui::Id::unique(("markd_toc_open", idx))
}

fn toc_fold_key(idx: usize) -> egui::Id {
    egui::Id::unique(("markd_toc_folded", idx))
}

/// 目录整卡当前是否处于折叠状态（只保留标题行）。
pub fn toc_is_folded(ctx: &egui::Context, idx: usize) -> bool {
    ctx.data_mut(|d| d.get_temp::<bool>(toc_fold_key(idx)).unwrap_or(false))
}

/// 设置目录整卡折叠状态，并请求重绘让高度过渡动画立即开始。
pub fn toc_set_folded(ctx: &egui::Context, idx: usize, folded: bool) {
    ctx.data_mut(|d| d.insert_temp(toc_fold_key(idx), folded));
    ctx.request_repaint();
}

/// 返回带三级子标题的父级标题块下标（按文档出现顺序）。
fn toc_child_parents(outline: &[OutlineItem]) -> Vec<usize> {
    let mut parents: Vec<usize> = Vec::new();
    let mut with_child: HashSet<usize> = HashSet::new();
    for it in outline {
        if it.level <= 2 {
            parents.push(it.block);
        } else if it.level == 3 {
            if let Some(&p) = parents.last() {
                with_child.insert(p);
            }
        }
    }
    parents.retain(|p| with_child.contains(p));
    parents
}

/// 右键菜单用：返回 (是否还能展开, 是否还能折叠) —— 仅在存在三级子标题时有意义。
pub fn toc_children_fold_state(
    ctx: &egui::Context,
    idx: usize,
    outline: &[OutlineItem],
) -> (bool, bool) {
    let parents = toc_child_parents(outline);
    let open_set: HashSet<usize> = ctx
        .data_mut(|d| d.get_temp::<HashSet<usize>>(toc_open_key(idx)))
        .unwrap_or_default();
    let can_expand = parents.iter().any(|p| !open_set.contains(p));
    let can_collapse = parents.iter().any(|p| open_set.contains(p));
    (can_expand, can_collapse)
}

/// 一次性展开 / 折叠目录里所有父级下的三级子标题。
pub fn toc_set_all_children_open(
    ctx: &egui::Context,
    idx: usize,
    outline: &[OutlineItem],
    open: bool,
) {
    let set: HashSet<usize> = if open {
        toc_child_parents(outline).into_iter().collect()
    } else {
        HashSet::new()
    };
    ctx.data_mut(|d| d.insert_temp(toc_open_key(idx), set));
    ctx.request_repaint();
}

/// 目录块：对齐参考页 `.md-toc` 的完整外观（卡片底色/描边/圆角/内边距、
/// 12.5px 粗体「目录」标题、13px 条目、二级缩进 16px、悬停主题色过渡与平滑跳转）。
/// 一级、二级标题始终展示，三级挂到最近的上级标题下默认折叠；整卡可折叠并支持右键菜单。
fn toc_panel(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &mut RenderEnv<'_>,
    idx: usize,
) -> egui::Response {
    const PAD_X: f32 = 20.0;
    const PAD_Y: f32 = 15.0;
    const RADIUS: u8 = 16;
    const TITLE_SIZE: f32 = 13.0;
    const HEAD_W: f32 = 28.0;
    const OUTER_GAP: f32 = 9.0;
    // 目录沿用产品紫色主题，不跟随默认偏蓝的 `theme.accent`。
    let toc_accent = theme.brand_purple();

    // 目录收录 1–3 级标题：一级、二级始终展示，三级挂到最近的上级标题下，
    // 默认折叠，点父级右侧的箭头展开 / 收起，避免长文档目录一屏放不下。
    #[derive(Clone)]
    struct TocGroup {
        parent: OutlineItem,
        children: Vec<OutlineItem>,
    }
    let mut groups: Vec<TocGroup> = Vec::new();
    for it in env.outline.iter() {
        if it.level <= 2 {
            groups.push(TocGroup {
                parent: it.clone(),
                children: Vec::new(),
            });
        } else if it.level == 3 {
            if let Some(g) = groups.last_mut() {
                g.children.push(it.clone());
            }
        }
    }

    // 展开 / 折叠状态存进全局 egui 临时数据，跟文档滚动持久；
    // 整卡折叠由标题栏箭头和右键菜单共用同一份状态。
    let open_key = toc_open_key(idx);
    let fold_key = toc_fold_key(idx);
    let mut open_set: HashSet<usize> = ui
        .data_mut(|d| d.get_temp::<HashSet<usize>>(open_key))
        .unwrap_or_default();
    let folded = ui
        .data_mut(|d| d.get_temp::<bool>(fold_key))
        .unwrap_or(false);
    let expand_t = ui.ctx().animate_bool_with_time(
        ui.make_persistent_id(("toc_fold_anim", idx)),
        !folded,
        0.18,
    );

    ui.add_space(OUTER_GAP);
    let card_w = ui.available_width().max(1.0);
    let inner_w = (card_w - PAD_X * 2.0).max(1.0);

    // 标题：「目录」+ 左侧主题色竖条 + 右侧条目数胶囊。
    let mut title_job = LayoutJob::default();
    title_job.wrap.max_width = inner_w;
    title_job.append(
        "目录",
        0.0,
        TextFormat {
            font_id: FontId::new(TITLE_SIZE, FontFamily::Name("markd-bold".into())),
            color: theme.heading,
            extra_letter_spacing: 0.4,
            line_height: Some(HEAD_W),
            ..Default::default()
        },
    );
    let title_galley = ui.fonts_mut(|f| f.layout_job(title_job));
    let count_text = format!(
        "{} 项",
        env.outline.iter().filter(|it| it.level <= 3).count()
    );
    let mut count_job = LayoutJob::default();
    count_job.append(
        &count_text,
        0.0,
        TextFormat {
            font_id: FontId::new(10.5, FontFamily::Proportional),
            color: toc_accent,
            line_height: Some(20.0),
            ..Default::default()
        },
    );
    let count_galley = ui.fonts_mut(|f| f.layout_job(count_job));
    let count_w = count_galley.size().x + 16.0;

    // 预排版全部条目，并计算每个父分组展开到哪一档。
    struct RowLayout {
        item: OutlineItem,
        indent: f32,
        toggle: bool,
        galley: std::sync::Arc<egui::Galley>,
        h: f32,
    }
    let layout_row =
        |ui: &mut egui::Ui, it: &OutlineItem, indent: f32, toggle: bool, w: f32| -> RowLayout {
            let lh = match it.level {
                1 => 1.65,
                2 => 1.68,
                _ => 1.62,
            };
            let size = match it.level {
                1 => 13.5,
                2 => 13.0,
                _ => 12.2,
            };
            let text_left = if it.level == 1 { 15.0 } else { 14.0 };
            let right_reserve = if toggle { 24.0 } else { 0.0 };
            let mut job = LayoutJob::default();
            job.wrap.max_width = (w - indent - text_left - right_reserve).max(24.0);
            let family = if it.level == 1 {
                FontFamily::Name("markd-bold".into())
            } else {
                FontFamily::Proportional
            };
            job.append(
                &it.title,
                0.0,
                TextFormat {
                    font_id: FontId::new(size, family),
                    color: theme.quote,
                    line_height: Some(size * lh),
                    ..Default::default()
                },
            );
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            let pad = match it.level {
                1 => 7.0,
                2 => 6.0,
                _ => 5.0,
            };
            let h = (galley.size().y + pad * 2.0).max(if it.level == 1 { 34.0 } else { 30.0 });
            RowLayout {
                item: it.clone(),
                indent,
                toggle,
                galley,
                h,
            }
        };

    // 先算展开进度（带动画），再算总高度。
    let mut row_plans: Vec<(RowLayout, Vec<(RowLayout, usize, f32)>, bool)> = Vec::new();
    let mut total_rows_h = 0.0f32;
    for g in &groups {
        let has_children = !g.children.is_empty();
        let open = has_children && open_set.contains(&g.parent.block);
        let t = if has_children {
            ui.ctx().animate_bool_with_time(
                ui.make_persistent_id(("toc_open", idx, g.parent.block)),
                open,
                0.18,
            )
        } else {
            0.0
        };
        let indent = match g.parent.level {
            1 => 0.0,
            _ => 18.0,
        };
        let mut kids = Vec::new();
        let mut kid_sum = 0.0f32;
        for c in &g.children {
            let r = layout_row(ui, c, 38.0, false, inner_w);
            kid_sum += r.h;
            kids.push((r, g.parent.block, t));
        }
        let parent = layout_row(ui, &g.parent, indent, has_children, inner_w);
        // 折叠的三级条目不计入卡片高度，展开动画期间按进度平滑增高。
        total_rows_h += parent.h + kid_sum * t;
        row_plans.push((parent, kids, open));
    }
    let header_h = HEAD_W + 8.0;
    let full_h = PAD_Y * 2.0
        + header_h
        + if groups.is_empty() {
            24.0
        } else {
            total_rows_h + 12.0
        };
    // 整卡折叠后只保留标题行；展开/收起时卡片高度随动画平滑过渡。
    let collapsed_h = PAD_Y * 2.0 + HEAD_W;
    let card_h = collapsed_h + (full_h - collapsed_h) * expand_t;

    let (card, base_resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
    let painter = ui.painter().clone();
    // 卡片：柔和圆角 + 主题色描边过渡；比纯 table-head 更轻盈。
    let card_bg = theme.table_head;
    painter.rect(
        card,
        egui::CornerRadius::same(RADIUS),
        card_bg,
        Stroke::new(1.0, theme.border),
        egui::StrokeKind::Inside,
    );
    // 顶部细主题装饰线，给目录卡片一点层次感。
    let strip_w = (inner_w * 0.22).clamp(34.0, 92.0);
    let strip = Rect::from_min_size(
        Pos2::new(card.left() + PAD_X, card.top() + 0.0),
        Vec2::new(strip_w, 2.0),
    );
    // 顶部装饰条走紫色渐变（#6366f1 → #8b5cf6 / 深色 #8b93ff → #a78bfa），
    // 与书签等品牌紫 UI 保持同一套配色。
    let mut strip_mesh = egui::Mesh::default();
    let a = toc_accent;
    let b = theme.brand_purple2();
    let left = strip.left_top();
    let right_top = strip.right_top();
    let right_bottom = strip.right_bottom();
    let left_bottom = strip.left_bottom();
    let base = strip_mesh.vertices.len() as u32;
    strip_mesh.colored_vertex(left, a);
    strip_mesh.colored_vertex(right_top, b);
    strip_mesh.colored_vertex(right_bottom, b);
    strip_mesh.colored_vertex(left_bottom, a);
    strip_mesh.add_triangle(base, base + 1, base + 2);
    strip_mesh.add_triangle(base, base + 2, base + 3);
    painter.add(egui::Shape::mesh(strip_mesh));

    let head_top = card.top() + PAD_Y;
    let head_rect = Rect::from_min_size(
        Pos2::new(card.left() + PAD_X - 6.0, head_top - 5.0),
        Vec2::new(inner_w + 12.0, HEAD_W + 10.0),
    );
    let head_resp = ui.interact(
        head_rect,
        ui.make_persistent_id(("toc_head", idx)),
        Sense::click(),
    );
    if head_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let head_hover = ui.ctx().animate_bool_with_time(
        ui.make_persistent_id(("toc_head_hover", idx)),
        head_resp.hovered(),
        0.14,
    );
    if head_hover > 0.01 {
        let bg = theme
            .accent
            .lerp_to_gamma(card_bg, 0.93)
            .gamma_multiply(head_hover);
        painter.rect_filled(head_rect, egui::CornerRadius::same(10), bg);
    }

    // 左侧竖条
    let bar = Rect::from_min_size(
        Pos2::new(card.left() + PAD_X, head_top + 7.0),
        Vec2::new(3.0, 14.0),
    );
    painter.rect_filled(bar, egui::CornerRadius::same(2), toc_accent);
    painter.galley(
        Pos2::new(card.left() + PAD_X + 10.0, head_top),
        title_galley,
        theme.heading,
    );
    // 右侧计数胶囊
    let badge = Rect::from_min_size(
        Pos2::new(
            card.right() - PAD_X - count_w,
            head_top + (HEAD_W - 20.0) * 0.5,
        ),
        Vec2::new(count_w, 20.0),
    );
    painter.rect_filled(
        badge,
        egui::CornerRadius::same(10),
        toc_accent.lerp_to_gamma(theme.table_head, 0.88),
    );
    painter.galley(
        Pos2::new(badge.left() + 8.0, badge.top()),
        count_galley,
        toc_accent,
    );

    // 标题栏折叠箭头：在计数胶囊左侧，展开时朝下、折叠后朝右。
    let fold_c = Pos2::new(badge.left() - 17.0, head_top + HEAD_W * 0.5);
    let fold_rect = Rect::from_center_size(fold_c, Vec2::new(24.0, 24.0));
    let fold_hover = fold_rect.contains(head_resp.hover_pos().unwrap_or(Pos2::ZERO));
    if fold_hover {
        painter.rect_filled(
            fold_rect,
            egui::CornerRadius::same(7),
            toc_accent.lerp_to_gamma(card_bg, 0.86),
        );
    }
    let chev_color = if head_resp.hovered() {
        toc_accent
    } else {
        theme.dim
    };
    let fold_a = expand_t * std::f32::consts::FRAC_PI_2;
    let fold_rot = |dx: f32, dy: f32| -> Pos2 {
        let (s, c) = (fold_a.sin(), fold_a.cos());
        fold_c + Vec2::new(dx * c - dy * s, dx * s + dy * c)
    };
    let fp1 = fold_rot(-2.6, -4.0);
    let fp2 = fold_rot(1.2, 0.0);
    let fp3 = fold_rot(-2.6, 4.0);
    painter.line_segment([fp1, fp2], Stroke::new(1.6, chev_color));
    painter.line_segment([fp2, fp3], Stroke::new(1.6, chev_color));

    if head_resp.clicked() {
        let next = !folded;
        ui.data_mut(|d| d.insert_temp(fold_key, next));
        ui.ctx().request_repaint();
    }

    // 分隔线（折叠时随动画淡出）。
    let div_y = head_top + header_h - 2.0;
    if expand_t > 0.01 {
        painter.line_segment(
            [
                Pos2::new(card.left() + PAD_X, div_y),
                Pos2::new(card.right() - PAD_X, div_y),
            ],
            Stroke::new(1.0, theme.border.gamma_multiply(expand_t)),
        );
    }

    // 折叠动画期间正文区域按卡片当前底边裁切，避免条目画到卡片外面。
    let body_top = div_y + 8.0;
    let body_clip = Rect::from_min_max(
        Pos2::new(card.left(), body_top),
        Pos2::new(card.right(), (card.bottom() - 4.0).max(body_top)),
    );
    let body_painter = painter.with_clip_rect(body_clip);

    // 右键目录卡片任意位置：弹出 app 层目录菜单（折叠 / 全部展开 / 删除）。
    let pointer = ui.ctx().input(|i| i.pointer.interact_pos());
    if ui.ctx().input(|i| i.pointer.secondary_clicked()) {
        if let Some(p) = pointer {
            if card.contains(p) {
                env.actions.push(Action::TocContextMenu(idx, p));
            }
        }
    }

    let mut toggle_req: Option<usize> = None;
    let mut jump_req: Option<usize> = None;
    // 整卡折叠时不绘制也不注册条目交互，避免折叠后的不可见行拦截下方正文点击。
    if expand_t > 0.01 && body_clip.height() > 0.5 {
        let mut y = body_top;
        if groups.is_empty() {
            let mut job = LayoutJob::default();
            job.append(
                "文档中暂无标题，添加一级或二级标题后会自动生成目录",
                0.0,
                TextFormat {
                    font_id: FontId::new(12.0, FontFamily::Proportional),
                    color: theme.dim,
                    ..Default::default()
                },
            );
            let g = ui.fonts_mut(|f| f.layout_job(job));
            body_painter.galley(
                Pos2::new(card.left() + PAD_X, y),
                g,
                theme.dim.gamma_multiply(expand_t),
            );
        }
        for (gi, (parent, kids, open)) in row_plans.into_iter().enumerate() {
            // 父级（一级 / 二级）行
            let row = Rect::from_min_size(
                Pos2::new(card.left() + PAD_X - 6.0, y),
                Vec2::new(inner_w + 12.0, parent.h),
            );
            let resp_id = ui.make_persistent_id(("toc_parent", idx, gi, parent.item.block));
            let resp = ui.interact(row.intersect(body_clip), resp_id, Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let hover_t =
                ui.ctx()
                    .animate_bool_with_time(resp_id.with("hover"), resp.hovered(), 0.14);
            if hover_t > 0.01 {
                let bg = theme
                    .accent
                    .lerp_to_gamma(card_bg, 0.88)
                    .gamma_multiply(hover_t);
                body_painter.rect_filled(row, egui::CornerRadius::same(9), bg);
            }
            let base_color = if parent.item.level == 1 {
                theme.heading
            } else {
                theme.quote
            };
            let color = base_color.lerp_to_gamma(toc_accent, hover_t);
            let text_x =
                row.left() + 6.0 + parent.indent + if parent.item.level == 1 { 15.0 } else { 14.0 };
            let text_y = y + (parent.h - parent.galley.size().y) * 0.5;
            body_painter.galley_with_override_text_color(
                Pos2::new(text_x, text_y),
                parent.galley.clone(),
                color,
            );

            // 左侧小圆点 / 空心圆点
            let dot_c = Pos2::new(row.left() + 6.0 + parent.indent + 3.0, y + parent.h * 0.5);
            if parent.item.level == 1 {
                body_painter.circle_filled(dot_c, 3.0, toc_accent.lerp_to_gamma(color, 0.25));
            } else {
                body_painter.circle_filled(dot_c, 2.6, card_bg);
                body_painter.circle_stroke(
                    dot_c,
                    2.6,
                    Stroke::new(1.4, theme.dim.lerp_to_gamma(theme.quote, 0.45)),
                );
            }

            // 折叠箭头：只给有三级子标题的父级画，展开时旋转 90°。
            let mut toggle_rect = Rect::NOTHING;
            if parent.toggle {
                let t = ui.ctx().animate_bool_with_time(
                    ui.make_persistent_id(("toc_open_anim", idx, parent.item.block)),
                    open,
                    0.18,
                );
                let chev_c = Pos2::new(row.right() - 17.0, y + parent.h * 0.5);
                toggle_rect = Rect::from_center_size(chev_c, Vec2::new(26.0, parent.h.min(26.0)));
                if resp.hovered() && toggle_rect.contains(resp.hover_pos().unwrap_or(Pos2::ZERO)) {
                    body_painter.rect_filled(
                        toggle_rect,
                        egui::CornerRadius::same(7),
                        toc_accent.lerp_to_gamma(card_bg, 0.85),
                    );
                }
                let chev_color = theme.dim.lerp_to_gamma(toc_accent, t);
                let a = t * std::f32::consts::FRAC_PI_2;
                let rot = |dx: f32, dy: f32| -> Pos2 {
                    let (s, c) = (a.sin(), a.cos());
                    chev_c + Vec2::new(dx * c - dy * s, dx * s + dy * c)
                };
                let p1 = rot(-2.6, -4.0);
                let p2 = rot(1.2, 0.0);
                let p3 = rot(-2.6, 4.0);
                body_painter.line_segment([p1, p2], Stroke::new(1.6, chev_color));
                body_painter.line_segment([p2, p3], Stroke::new(1.6, chev_color));
            }

            if resp.clicked() {
                let on_toggle =
                    parent.toggle && toggle_rect.contains(resp.hover_pos().unwrap_or(Pos2::ZERO));
                if on_toggle {
                    toggle_req = Some(parent.item.block);
                } else {
                    jump_req = Some(parent.item.block);
                }
            }
            y += parent.h;

            // 三级子标题
            if !kids.is_empty() {
                let t = ui.ctx().animate_bool_with_time(
                    ui.make_persistent_id(("toc_open_anim", idx, kids[0].1)),
                    open,
                    0.18,
                );
                if t > 0.005 {
                    let block_h: f32 = kids.iter().map(|(r, _, _)| r.h).sum();
                    let clip = Rect::from_min_size(
                        Pos2::new(card.left() + PAD_X, y),
                        Vec2::new(inner_w, block_h * t),
                    )
                    .intersect(card)
                    .intersect(body_clip);
                    body_painter.with_clip_rect(clip).line_segment(
                        [
                            Pos2::new(card.left() + PAD_X + 26.0, y),
                            Pos2::new(card.left() + PAD_X + 26.0, y + block_h * t - 2.0),
                        ],
                        Stroke::new(1.0, theme.border),
                    );
                    let mut ky = y;
                    for (ki, (kid, _, _)) in kids.iter().enumerate() {
                        let row = Rect::from_min_size(
                            Pos2::new(card.left() + PAD_X - 6.0, ky),
                            Vec2::new(inner_w + 12.0, kid.h),
                        );
                        let kid_id =
                            ui.make_persistent_id(("toc_child", idx, gi, ki, kid.item.block));
                        let kresp = ui.interact(row.intersect(clip), kid_id, Sense::click());
                        let kt = ui.ctx().animate_bool_with_time(
                            kid_id.with("hover"),
                            kresp.hovered(),
                            0.14,
                        );
                        if kt > 0.01 {
                            let bg = theme
                                .accent
                                .lerp_to_gamma(card_bg, 0.90)
                                .gamma_multiply(kt * t);
                            body_painter.rect_filled(row, egui::CornerRadius::same(9), bg);
                        }
                        let kcolor = theme
                            .dim
                            .lerp_to_gamma(theme.quote, 0.55)
                            .lerp_to_gamma(toc_accent, kt);
                        let tx = row.left() + 6.0 + kid.indent + 14.0;
                        let ty = ky + (kid.h - kid.galley.size().y) * 0.5;
                        let clipped = painter.with_clip_rect(clip);
                        clipped.galley_with_override_text_color(
                            Pos2::new(tx, ty),
                            kid.galley.clone(),
                            kcolor.gamma_multiply(t),
                        );
                        // 三级条目前的小横线
                        clipped.line_segment(
                            [
                                Pos2::new(row.left() + 6.0 + kid.indent - 2.0, ky + kid.h * 0.5),
                                Pos2::new(row.left() + 6.0 + kid.indent + 6.0, ky + kid.h * 0.5),
                            ],
                            Stroke::new(1.2, theme.dim.gamma_multiply(t)),
                        );
                        if kresp.hovered() && t > 0.5 {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if kresp.clicked() && t > 0.7 {
                            jump_req = Some(kid.item.block);
                        }
                        ky += kid.h;
                    }
                    y += block_h * t;
                }
            }
        }
    }

    if let Some(block) = toggle_req {
        if !open_set.remove(&block) {
            open_set.insert(block);
        }
        ui.data_mut(|d| d.insert_temp(open_key, open_set));
    }
    if let Some(block) = jump_req {
        env.actions.push(Action::Jump(block));
    }

    ui.add_space(OUTER_GAP);
    base_resp
}

pub fn render_block(
    ui: &mut egui::Ui,
    idx: usize,
    block: &Block,
    env: &mut RenderEnv<'_>,
    dimmed: bool,
) -> egui::Response {
    let theme = env.theme;
    let color = if dimmed { theme.dim } else { theme.text };
    let inner = ui.scope(|ui| {
        if dimmed {
            ui.set_opacity(0.5);
        }
        match block {
            Block::Heading { level, content, .. } => {
                // 标题上下留白：尽量紧凑，且与编辑态（标题无额外留白）接近，
                // 否则进出编辑时整块会跳动。之前 8/6px 让 H1–H3 行距明显偏大。
                ui.add_space(if *level <= 2 { 3.0 } else { 2.0 });
                let style = theme.heading_style(*level).clone();
                let r = text_response(
                    ui,
                    content,
                    theme,
                    style.size,
                    theme.heading,
                    style.bold,
                    env,
                    idx,
                    Some(TextBlockStyle::Heading(&style)),
                );
                ui.add_space(3.0);
                r
            }
            Block::Paragraph { content, source } => {
                // 整段就是一条块引用 `![[文档#^块ID]]` / `![[文档#标题]]`：渲染成卡片。
                if let Some(r) = crate::embed::parse_embed_syntax(source.as_str()) {
                    return super::embed::embed_card(ui, theme, env, idx, &r);
                }
                if content.len() == 1 {
                    if let Inline::Image { alt, url, width } = &content[0] {
                        let (resp, resized) = image_preview(
                            ui,
                            alt,
                            url,
                            theme,
                            env.ctx,
                            env.images,
                            env.base_dir,
                            *width,
                            crate::ast::Align::Center,
                            None,
                            (idx, 0),
                        );
                        if let Some(w) = resized {
                            env.actions.push(Action::ResizeImage(idx, 0, w));
                        }
                        if let Some(a) = image_context_action(&resp, idx, 0, url, env.ctx) {
                            env.actions.push(a);
                        }
                        return resp;
                    }
                }
                // 连续多行图片（中间没有空行）会被解析成同一个段落：
                // 逐张渲染成图片预览，否则会退化成一行行「[图片: …]」占位文字。
                if content.iter().any(|i| matches!(i, Inline::Image { .. }))
                    && content
                        .iter()
                        .all(|i| matches!(i, Inline::Image { .. } | Inline::Break))
                {
                    let mut merged: Option<egui::Response> = None;
                    let mut no = 0usize;
                    for inl in content {
                        if let Inline::Image { alt, url, width } = inl {
                            let (r, resized) = image_preview(
                                ui,
                                alt,
                                url,
                                theme,
                                env.ctx,
                                env.images,
                                env.base_dir,
                                *width,
                                crate::ast::Align::Center,
                                None,
                                (idx, no),
                            );
                            if let Some(w) = resized {
                                env.actions.push(Action::ResizeImage(idx, no, w));
                            }
                            if let Some(a) = image_context_action(&r, idx, no, url, env.ctx) {
                                env.actions.push(a);
                            }
                            no += 1;
                            merged = Some(match merged.take() {
                                Some(prev) => prev.union(r),
                                None => r,
                            });
                        }
                    }
                    return merged.expect("段落里至少有一张图片");
                }
                // 「整段只有一个附件链接」才升成文件卡片；句中夹的文件链接仍是普通链接。
                if let Some((url, label, kind)) = attachment_of(content) {
                    return file_panel(ui, theme, env, idx, url, &label, kind);
                }
                let style = theme.paragraph.clone();
                text_response(
                    ui,
                    content,
                    theme,
                    style.size,
                    color,
                    false,
                    env,
                    idx,
                    Some(TextBlockStyle::Paragraph(&style)),
                )
            }
            Block::Div {
                tag,
                content,
                source,
            } => {
                // 带图注 / 对齐的图片容器：`<figure>` 里渲染成「图片 + 图注」，
                // 对齐方式来自标签的 text-align，宽度 / 缩放与普通图片同一条链路。
                if crate::ast::is_figure_tag(tag)
                    && let Some(fig) = crate::ast::figure_info(source.as_str())
                {
                    let caption = (!fig.caption.trim().is_empty()).then_some(fig.caption.as_str());
                    let (resp, resized) = image_preview(
                        ui,
                        &fig.alt,
                        &fig.url,
                        theme,
                        env.ctx,
                        env.images,
                        env.base_dir,
                        fig.width,
                        fig.align,
                        caption,
                        (idx, 0),
                    );
                    if let Some(w) = resized {
                        env.actions.push(Action::ResizeImage(idx, 0, w));
                    }
                    if let Some(a) = image_context_action(&resp, idx, 0, &fig.url, env.ctx) {
                        env.actions.push(a);
                    }
                    return resp;
                }
                // 提示框是 `> [!WARNING]` / `> [!TIP]` 解析出来的特殊 Div，先按语义画。
                if let Some(kind) = callout_kind(tag) {
                    return callout_panel(ui, theme, env, idx, kind, content, color);
                }
                // 内嵌 HTML 的盒子：`<div style="background:#eee; padding:10px">提示框</div>`
                // 画成灰底圆角框，没写 background 就只留内边距（不凭空给个框骗人）。
                // 高度由 Frame 自己推进游标，编辑器按 `adv` 量回真实高度，不需要额外表。
                let st = crate::html_style::style_of(tag, theme.body);
                egui::Frame::NONE
                    .fill(
                        st.background
                            .map(|[r, g, b]| egui::Color32::from_rgb(r, g, b))
                            .unwrap_or(egui::Color32::TRANSPARENT),
                    )
                    .corner_radius(6.0)
                    .inner_margin(st.padding_px.unwrap_or(10.0))
                    .show(ui, |ui| {
                        text_response(ui, content, theme, theme.body, color, false, env, idx, None)
                    })
                    .inner
            }
            Block::Quote { level, content, .. } => {
                // 对齐参考网页 `blockquote`：左侧竖线 + 18px/13px 内边距 + 右侧圆角背景。
                // 连续引用行由编辑器按「同级别连续块」合成一个背景/竖线组；
                // 这里只负责第一行上内边距、最后一行下内边距与文字起始缩进。
                let indent = super::quote_indent(*level);
                let pad_left = indent + theme.quote_bar_width + super::QUOTE_PAD_X;
                let first = env.quote_first;
                let last = env.quote_last;
                let outer = ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    if first {
                        ui.add_space(super::QUOTE_PAD_Y);
                    }
                    let r = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            ui.add_space(pad_left);
                            let avail = (ui.available_width() - super::QUOTE_PAD_X).max(80.0);
                            // 不能用 `allocate_ui_with_layout(Vec2::new(avail, 0.0), ..)`：
                            // 横向布局垂直居中，零高度的子 Ui 会被放进 `interact_size.y`
                            // 行的正中，引用正文相对编辑态（TextEdit 有真实高度、顶对齐）
                            // 往下偏约 10px；点进引用编辑时整块会向上跳一截。
                            // 这里像编辑态一样按顶对齐起一个宽度受限的 scope，两态行高一致。
                            let resp = ui
                                .scope_builder(
                                    egui::UiBuilder::new()
                                        .layout(egui::Layout::top_down(egui::Align::Min)),
                                    |ui| {
                                        ui.set_width(avail);
                                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                                        text_response(
                                            ui,
                                            content,
                                            theme,
                                            theme.body,
                                            theme.quote,
                                            true,
                                            env,
                                            idx,
                                            None,
                                        )
                                    },
                                )
                                .inner;
                            resp
                        })
                        .inner;
                    if last {
                        ui.add_space(super::QUOTE_PAD_Y);
                    }
                    r
                });
                let mut resp = outer.inner;
                // 用文字实际矩形外扩首尾内边距作为引用块区域：`ui.vertical`
                // 的 response 在光标已被外层顶下时会把父 Ui 的 min_rect 算进来，
                // 竖线高度会凭空多出一截（编辑态没有），两态就对不上了。
                if first {
                    resp.rect.min.y -= super::QUOTE_PAD_Y;
                }
                if last {
                    resp.rect.max.y += super::QUOTE_PAD_Y;
                }
                resp
            }
            Block::ListItem { item, .. } => {
                let indent = (item.indent.min(12) as f32) * 8.0;
                ui.horizontal(|ui| {
                    ui.add_space(indent);
                    // 标记与正文更紧凑：默认 item_spacing 是 8px，列表看着离得太远。
                    ui.spacing_mut().item_spacing.x = 5.0;
                    match item.checked {
                        Some(checked) => {
                            let style = marker_style(&item.marker).unwrap_or("");
                            if style.is_empty() || style == "checkbox" {
                                // 默认任务列表复选框放大一档（默认 14px 偏小），并加深方框描边，
                                // 否则浅色主题下白底白框几乎看不见。
                                ui.spacing_mut().icon_width = 19.0;
                                ui.spacing_mut().icon_width_inner = 11.0;
                                ui.spacing_mut().icon_spacing = 3.0;
                                let v = &mut ui.visuals_mut().widgets;
                                v.inactive.bg_stroke = egui::Stroke::new(1.0, theme.dim);
                                v.hovered.bg_stroke = egui::Stroke::new(1.0, theme.accent);
                                v.active.bg_stroke = egui::Stroke::new(1.0, theme.accent);
                                let mut c = checked;
                                let cb = ui.checkbox(&mut c, "");
                                if cb.clicked() {
                                    env.actions.push(Action::ToggleTask(idx));
                                }
                            } else {
                                // 自定义任务样式（空心方块 / 圆圈 / 星形…）：与弹窗预览同一套形状，
                                // 点击标记同样切换勾选状态。
                                ui.spacing_mut().item_spacing.x = 7.0;
                                let d = (theme.body * 0.82).clamp(13.0, 18.0);
                                let color = if checked {
                                    theme.dim
                                } else {
                                    theme.dim.lerp_to_gamma(theme.text, 0.55)
                                };
                                let resp = task_list_marker(ui, style, checked, color, d);
                                if resp.clicked() {
                                    env.actions.push(Action::ToggleTask(idx));
                                }
                            }
                        }
                        None => {
                            let level = list_level(item.indent);
                            if is_ordered_marker(&item.marker) {
                                // 有序列表：顶层数字，子层依次用 a. / i.；带样式 ID 的按预设编号。
                                let mut f = theme.fmt(theme.body);
                                f.color = theme.dim;
                                let mut job = LayoutJob::default();
                                job.append(&ordered_list_marker(&item.marker, level), 0.0, f);
                                ui.label(job);
                            } else if let Some(style) = marker_style(&item.marker) {
                                // 无序预设样式：用对应图形作为项目符号。
                                let d = (theme.body * 0.78).clamp(12.0, 18.0);
                                let color = theme.dim.lerp_to_gamma(theme.text, 0.55);
                                draw_list_bullet_style(ui, style, level, color, d);
                            } else {
                                // 传统无序列表：标记形状随层级变化（实心圆 → 空心圆 → 小方块）。
                                let d = (theme.body * 0.6).clamp(7.0, 14.0);
                                let color = theme.dim.lerp_to_gamma(theme.text, 0.55);
                                draw_list_bullet(ui, level, color, d);
                            }
                        }
                    }
                    text_response(
                        ui,
                        &item.content,
                        theme,
                        theme.body,
                        color,
                        false,
                        env,
                        idx,
                        None,
                    )
                })
                .inner
            }
            Block::Code {
                lang, code, quote, ..
            } => match if *quote == 0 {
                video_source_of(lang, code)
            } else {
                None
            } {
                // ```video 围栏画成播放器卡片（引用内的仍按代码块走，卡片要整幅宽度）。
                Some(src) => video_panel(ui, theme, env, idx, &src, code.trim()),
                None => code_panel(ui, theme, env, idx, lang, code, *quote, true),
            },
            Block::CodeGroup { items, .. } => {
                let folded = env.folded.contains(&idx);
                let openness = env.ctx.animate_value_with_time(
                    egui::Id::unique(("code_group_fold", idx)),
                    if folded { 0.0 } else { 1.0 },
                    0.18,
                );
                let active = env.group_tab.min(items.len().saturating_sub(1));
                let item = &items[active];
                let lines = item.code.lines().count();
                let mut copied = false;
                let mut switch_tab: Option<usize> = None;
                let mut new_lang: Option<String> = None;
                let mut add_tab = false;
                let mut remove_tab = false;
                let mut header_rect = Rect::NOTHING;
                let mut bar_top: Option<f32> = None;
                let hr = ui.horizontal(|ui| {
                    let r = ui
                        .vertical(|ui| {
                            code_panel_shell(
                                ui,
                                theme,
                                ui.make_persistent_id(("code_shell_hover", idx)),
                                code_prefs(env.ctx).shadow_scale,
                                |ui| {
                                    header_rect = code_header_frame(theme)
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                // 左侧：先「+ / −」增删标签，再是语言标签。
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                if !folded {
                                                    let (a, r) = code_group_tab_buttons(
                                                        ui,
                                                        theme,
                                                        items.len() > 1,
                                                    );
                                                    add_tab |= a;
                                                    remove_tab |= r;
                                                }
                                                for (i, it) in items.iter().enumerate() {
                                                    if code_group_tab(
                                                        ui,
                                                        theme,
                                                        i == active,
                                                        &it.lang,
                                                    ) {
                                                        switch_tab = Some(i);
                                                    }
                                                }
                                                // 右侧：与代码块一致的操作按钮。
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.spacing_mut().item_spacing.x = 8.0;
                                                        let fold_label = if folded {
                                                            "展开"
                                                        } else {
                                                            "折叠"
                                                        };
                                                        if ui
                                                            .button(
                                                                egui::RichText::new(fold_label)
                                                                    .size(theme.body * 0.85),
                                                            )
                                                            .on_hover_cursor(
                                                                egui::CursorIcon::Default,
                                                            )
                                                            .clicked()
                                                        {
                                                            env.actions
                                                                .push(Action::FoldToggle(idx));
                                                        }
                                                        if !folded {
                                                            if ui
                                                                .button(
                                                                    egui::RichText::new("删除")
                                                                        .size(theme.body * 0.85),
                                                                )
                                                                .on_hover_cursor(
                                                                    egui::CursorIcon::Default,
                                                                )
                                                                .clicked()
                                                            {
                                                                env.actions.push(
                                                                    Action::AskDeleteBlock(idx),
                                                                );
                                                            }
                                                            if ui
                                                                .button(
                                                                    egui::RichText::new("复制")
                                                                        .size(theme.body * 0.85),
                                                                )
                                                                .on_hover_cursor(
                                                                    egui::CursorIcon::Default,
                                                                )
                                                                .clicked()
                                                            {
                                                                copied = true;
                                                            }
                                                            // 自动换行开关（与代码块同款图标按钮）。
                                                            if code_wrap_button(
                                                                ui,
                                                                theme,
                                                                env.code_wrap,
                                                            ) {
                                                                env.actions
                                                                    .push(Action::ToggleCodeWrap);
                                                            }
                                                            // 语言下拉：改的是当前标签的语言。
                                                            if let Some(l) = language_combo(
                                                                ui,
                                                                ("code_group_lang", idx),
                                                                &item.lang,
                                                            ) {
                                                                new_lang = Some(l);
                                                            }
                                                        }
                                                    },
                                                );
                                            });
                                        })
                                        .response
                                        .rect;
                                    ui.add_space(6.0);
                                    code_divider(ui, theme);
                                    ui.add_space(6.0);
                                    if openness <= 0.0 {
                                        ui.label(
                                            egui::RichText::new(format!("已折叠 {lines} 行代码"))
                                                .size(theme.body * 0.9)
                                                .italics()
                                                .color(theme.dim),
                                        )
                                    } else {
                                        let body = code_body(
                                            ui,
                                            theme,
                                            ("code_group_scroll", idx),
                                            &item.lang,
                                            &item.code,
                                            env.max_width,
                                            env.code_wrap,
                                            openness,
                                        );
                                        bar_top = body.bar_top;
                                        body.resp
                                    }
                                },
                            )
                        })
                        .inner;
                    r
                });
                let r = hr.inner;
                if copied {
                    env.ctx.copy_text(item.code.clone());
                    env.actions.push(Action::Notify("复制成功".to_string()));
                }
                if let Some(t) = switch_tab {
                    env.actions.push(Action::CodeGroupTab(idx, t));
                }
                if add_tab {
                    env.actions.push(Action::CodeGroupAddTab(idx));
                }
                if remove_tab {
                    env.actions.push(Action::CodeGroupRemoveTab(idx));
                }
                if let Some(l) = new_lang {
                    env.actions.push(Action::CodeGroupLang(idx, l));
                }
                // 代码区（功能栏以下的留白）整块可点击进入编辑，标签栏除外。
                let mut zone = Rect::from_min_max(
                    Pos2::new(r.response.rect.left(), header_rect.bottom()),
                    r.response.rect.right_bottom(),
                );
                if let Some(bt) = bar_top {
                    zone.max.y = zone.max.y.min(bt);
                }
                let content = ui.interact(
                    zone,
                    ui.scope_id().with(("code_group_click", idx)),
                    Sense::click(),
                );
                content.union(r.response)
            }
            Block::LiveTable { source, .. } => {
                let outcome = markd_ui_livetable::render_block(ui, theme, idx, source.as_str());
                if let Some(src) = outcome.source {
                    env.actions.push(Action::LiveTableSource(idx, src));
                }
                if outcome.remove {
                    env.actions.push(Action::AskDeleteBlock(idx));
                }
                // 返回覆盖整张活表卡片的 hover 响应：编辑区据此把块记进
                // block_rects，否则点击活表内部会被空白点击逻辑误判并抢走焦点。
                let resp = ui.interact(
                    outcome.rect,
                    ui.scope_id().with(("livetable_block", idx)),
                    Sense::hover(),
                );
                return resp;
            }
            Block::Table {
                caption,
                head,
                rows,
                align,
                source,
            } => {
                // 表格块按 table-block-preview.html 的样式绘制：外框 16px 圆角、
                // 顶部 44px 快捷工具条、表头淡靛蓝底、当前列/活动格高亮。
                // 列宽支持「智能列宽」（按内容分配，渲染态/编辑态共用同一套口径）。
                let pal = table_palette(theme);
                let display = table_display(env.ctx);
                let cols = head
                    .len()
                    .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
                    .max(1);
                let avail = ui.available_width().min(env.max_width).max(120.0);
                // 量宽度用可见文本：隐藏行也参与，保证点「展开全部」时列宽不跳。
                let mut plain_grid: Vec<Vec<String>> = Vec::with_capacity(rows.len() + 1);
                plain_grid.push(head.iter().map(|c| crate::ast::inline_plain(c)).collect());
                for row in rows {
                    plain_grid.push(row.iter().map(|c| crate::ast::inline_plain(c)).collect());
                }
                let saved_weights = crate::ast::table_width_weights(source.as_str());
                let col_widths = table_column_widths_weighted(
                    ui,
                    theme,
                    cols,
                    avail,
                    display.smart_width,
                    &plain_grid,
                    saved_weights.as_deref(),
                );
                // 正在拖拽分隔线时用实时列宽覆盖（松手后写回源码再按权重还原）。
                let col_widths = table_col_drag_widths(env.ctx, idx, &col_widths);
                let cell_key = egui::Id::unique(("table_cell_ref", idx));
                // 长表格折叠：只渲染前 N 个数据行，底部给一键展开/收起入口。
                let visible_data_rows = table_visible_data_rows(env.ctx, idx, rows.len());
                let rows_expanded = table_rows_expanded(env.ctx, idx);
                let has_partial = display.partial_display && rows.len() > display.partial_rows;
                let active_cell = ui
                    .ctx()
                    .memory(|m| m.data.get_temp::<(usize, usize)>(cell_key))
                    .filter(|(r, c)| *r <= visible_data_rows && *c < cols);
                let show_bar = table_bar_visible(env.ctx);
                // 表格正文与表头都跟正文同字号：小字号放在表格里发虚，
                // 放大到与正文一致后笔画更清晰，阅读密度也可接受。
                let text_size = theme.body;
                let head_size = theme.body;
                let mut row_rects: Vec<Vec<egui::Rect>> = Vec::new();
                let mut sticky_header_rect: Option<egui::Rect> = None;
                let mut footer_clicked = false;
                let mut op: Option<markd_ui_shared::TableOp> = None;
                let mut copy_req = false;
                let mut delete_req = false;
                let mut bar_notify: Option<String> = None;
                let mut bar_show: Option<bool> = None;
                let mut bar_settings = false;
                let mut bar_export_csv = false;
                let mut bar_import_csv = false;
                let mut bar_caption = false;
                let mut caption_clicked = false;
                let mut caption_resp: Option<egui::Response> = None;
                if let Some((clicked, resp)) = table_caption_ui(ui, theme, idx, caption, avail) {
                    caption_clicked = clicked;
                    caption_resp = Some(resp);
                }
                let r = egui::Frame::new()
                    .fill(pal.paper)
                    .corner_radius(16.0)
                    .inner_margin(egui::Margin::ZERO)
                    .show(ui, |ui| {
                        // 表格正文列宽按 `avail` 分配，外框和工具条也必须锁在同一宽度，
                        // 否则工具条按父 Ui 的可用宽度撑开外框，正文右侧就会留一截空白。
                        ui.set_min_width(avail);
                        ui.set_max_width(avail);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                        if show_bar {
                            let out = table_bar(
                                ui,
                                theme,
                                TableBarParams {
                                    idx,
                                    rows: rows.len() + 1,
                                    cols,
                                    active: active_cell,
                                    aligns: align,
                                    show_bar: true,
                                    has_caption: !caption.trim().is_empty(),
                                    caption: caption.as_str(),
                                },
                            );
                            if out.op.is_some() {
                                op = out.op;
                            }
                            if out.copy {
                                copy_req = true;
                            }
                            if out.edit_caption {
                                bar_caption = true;
                            }
                            if out.delete {
                                delete_req = true;
                            }
                            if let Some(v) = out.set_show {
                                bar_show = Some(v);
                                set_table_bar_visible(env.ctx, v);
                            }
                            if out.open_settings {
                                bar_settings = true;
                            }
                            if out.export_csv {
                                bar_export_csv = true;
                            }
                            if out.import_csv {
                                bar_import_csv = true;
                            }
                            if out.notify.is_some() {
                                bar_notify = out.notify;
                            }
                        }
                        egui::Grid::new(("md_table", idx))
                            .spacing(Vec2::new(0.0, 0.0))
                            .min_col_width(0.0)
                            .max_col_width(avail)
                            .show(ui, |ui| {
                                // ---- 表头行 ----
                                let mut rects = Vec::new();
                                for ci in 0..cols {
                                    let cell_w = col_widths[ci];
                                    let inner = (cell_w - 26.0).max(2.0);
                                    let cell = head.get(ci).cloned().unwrap_or_default();
                                    let a =
                                        align.get(ci).copied().unwrap_or(crate::ast::Align::Left);
                                    let active_col = active_cell.map(|(_, c)| c) == Some(ci);
                                    let active_here = active_cell == Some((0, ci));
                                    let fill = table_cell_fill(
                                        &pal,
                                        display.zebra,
                                        true,
                                        0,
                                        active_here,
                                        false,
                                        active_col,
                                    );
                                    let fr = egui::Frame::NONE
                                        .fill(fill)
                                        .inner_margin(egui::Margin {
                                            left: 13,
                                            right: 13,
                                            top: 8,
                                            bottom: 8,
                                        })
                                        .show(ui, |ui| {
                                            ui.set_min_width(inner);
                                            ui.set_max_width(inner);
                                            ui.set_min_height((head_size * 1.25).max(20.0));
                                            if crate::ast::inline_plain(&cell).trim().is_empty() {
                                                let mut job = LayoutJob::default();
                                                job.append(
                                                    "—",
                                                    0.0,
                                                    egui::text::TextFormat {
                                                        font_id: FontId::proportional(head_size),
                                                        color: pal.alpha(pal.muted, 0.5),
                                                        ..Default::default()
                                                    },
                                                );
                                                align_cell_label(ui, job, inner, a, theme, &[]);
                                            } else {
                                                let styles = crate::ast::inline_code_styles(&cell);
                                                align_cell_label(
                                                    ui,
                                                    build_layout(
                                                        &cell,
                                                        theme,
                                                        head_size,
                                                        pal.head_ink(),
                                                        true,
                                                    ),
                                                    inner,
                                                    a,
                                                    theme,
                                                    &styles,
                                                );
                                            }
                                        });
                                    rects.push(fr.response.rect);
                                }
                                row_rects.push(rects);
                                ui.end_row();

                                // ---- 数据行（长表格折叠时只画前 N 行） ----
                                for (row_i, row) in rows.iter().take(visible_data_rows).enumerate()
                                {
                                    let ri = row_i + 1;
                                    let mut rects = Vec::new();
                                    for ci in 0..cols {
                                        let cell_w = col_widths[ci];
                                        let inner = (cell_w - 26.0).max(2.0);
                                        let cell = row.get(ci).cloned().unwrap_or_default();
                                        let a = align
                                            .get(ci)
                                            .copied()
                                            .unwrap_or(crate::ast::Align::Left);
                                        let active_here = active_cell == Some((ri, ci));
                                        let active_row = active_cell.map(|(r, _)| r) == Some(ri);
                                        let active_col = active_cell.map(|(_, c)| c) == Some(ci);
                                        let fill = table_cell_fill(
                                            &pal,
                                            display.zebra,
                                            false,
                                            row_i,
                                            active_here,
                                            active_row,
                                            active_col,
                                        );
                                        let text_color =
                                            if ci == 0 { pal.ink } else { pal.ink_soft };
                                        let plain = crate::ast::inline_plain(&cell);
                                        let empty = plain.trim().is_empty();
                                        let fr = egui::Frame::NONE
                                            .fill(fill)
                                            .inner_margin(egui::Margin {
                                                left: 13,
                                                right: 13,
                                                top: 8,
                                                bottom: 8,
                                            })
                                            .show(ui, |ui| {
                                                ui.set_min_width(inner);
                                                ui.set_max_width(inner);
                                                ui.set_min_height((text_size * 1.25).max(20.0));
                                                if empty {
                                                    let mut job = LayoutJob::default();
                                                    job.append(
                                                        "—",
                                                        0.0,
                                                        egui::text::TextFormat {
                                                            font_id: FontId::proportional(
                                                                text_size,
                                                            ),
                                                            color: pal.alpha(pal.muted, 0.5),
                                                            ..Default::default()
                                                        },
                                                    );
                                                    align_cell_label(ui, job, inner, a, theme, &[]);
                                                } else {
                                                    let styles = crate::ast::inline_code_styles(&cell);
                                                    align_cell_label(
                                                        ui,
                                                        build_layout(
                                                            &cell,
                                                            theme,
                                                            text_size,
                                                            text_color,
                                                            ci == 0,
                                                        ),
                                                        inner,
                                                        a,
                                                        theme,
                                                        &styles,
                                                    );
                                                }
                                            });
                                        rects.push(fr.response.rect);
                                    }
                                    row_rects.push(rects);
                                    ui.end_row();
                                }
                            });

                        // 长表格折叠入口：全宽一行，点击展开全部 / 收起到前 N 行。
                        if has_partial {
                            footer_clicked = table_partial_footer(
                                ui,
                                theme,
                                &pal,
                                idx,
                                avail,
                                rows.len(),
                                visible_data_rows,
                                display.partial_rows.max(1),
                                rows_expanded,
                            );
                        }

                        // 单线分隔 + 活动单元格描边：按「框线样式」决定是否画列线/行线。
                        let p = ui.painter().clone();
                        let grid_top = row_rects
                            .first()
                            .and_then(|r| r.first())
                            .map(|r| r.top())
                            .unwrap_or(0.0);
                        let grid_bottom = row_rects
                            .last()
                            .and_then(|r| r.first())
                            .map(|r| r.bottom())
                            .unwrap_or(0.0);
                        paint_table_grid_lines(&p, &pal, display.border, &row_rects, active_cell);

                        // 表头冻结：表头滚出视口上沿时，在可视区顶部重画一条表头覆盖层。
                        // 这里只画静态表头，不接管点击（点它不会误选被盖住的正文行）。
                        if display.freeze_header
                            && !row_rects.is_empty()
                            && grid_top < ui.clip_rect().top() - 0.5
                            && ui.clip_rect().top() < grid_bottom
                        {
                            let clip_top = ui.clip_rect().top();
                            let first = &row_rects[0];
                            if let (Some(left_rect), Some(right_rect)) =
                                (first.first(), first.last())
                            {
                                let full_w = right_rect.right() - left_rect.left();
                                let header_h = left_rect.height();
                                let sticky_rect = egui::Rect::from_min_size(
                                    Pos2::new(left_rect.left(), clip_top),
                                    Vec2::new(full_w, header_h),
                                );
                                // 不透明底先盖住从下面滚过去的行。
                                p.rect_filled(sticky_rect, 0.0, pal.paper);
                                let mut x = left_rect.left();
                                let mut galleys: Vec<(
                                    std::sync::Arc<egui::Galley>,
                                    Pos2,
                                    Color32,
                                )> = Vec::new();
                                for ci in 0..cols {
                                    let w = col_widths[ci];
                                    let cell_rect = egui::Rect::from_min_size(
                                        Pos2::new(x, clip_top),
                                        Vec2::new(w, header_h),
                                    );
                                    let active_col = active_cell.map(|(_, c)| c) == Some(ci);
                                    let active_here = active_cell == Some((0, ci));
                                    let fill = table_cell_fill(
                                        &pal,
                                        display.zebra,
                                        true,
                                        0,
                                        active_here,
                                        false,
                                        active_col,
                                    );
                                    p.rect_filled(cell_rect, 0.0, fill);
                                    let inner = (w - 26.0).max(2.0);
                                    let cell = head.get(ci).cloned().unwrap_or_default();
                                    let a =
                                        align.get(ci).copied().unwrap_or(crate::ast::Align::Left);
                                    let ink = pal.head_ink();
                                    let mut job =
                                        if crate::ast::inline_plain(&cell).trim().is_empty() {
                                            let mut job = LayoutJob::default();
                                            job.append(
                                                "—",
                                                0.0,
                                                egui::text::TextFormat {
                                                    font_id: FontId::proportional(head_size),
                                                    color: pal.alpha(pal.muted, 0.5),
                                                    ..Default::default()
                                                },
                                            );
                                            job
                                        } else {
                                            build_layout(&cell, theme, head_size, ink, true)
                                        };
                                    job.wrap.max_width = inner;
                                    job.wrap.break_anywhere = true;
                                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                                    let gx = match a {
                                        crate::ast::Align::Left => cell_rect.left() + 13.0,
                                        crate::ast::Align::Center => {
                                            cell_rect.center().x - galley.size().x / 2.0
                                        }
                                        crate::ast::Align::Right => {
                                            cell_rect.right() - 13.0 - galley.size().x
                                        }
                                    };
                                    let gy = cell_rect.center().y - galley.size().y / 2.0;
                                    galleys.push((galley, Pos2::new(gx, gy), ink));
                                    x += w;
                                }
                                for (galley, pos, color) in galleys {
                                    p.galley(pos, galley, color);
                                }
                                // 顶部表头的底边用强分隔线；列线沿用框线设置。
                                p.line_segment(
                                    [sticky_rect.left_bottom(), sticky_rect.right_bottom()],
                                    Stroke::new(1.0, pal.line_strong),
                                );
                                if display.border == crate::workspace::TableBorderStyle::All {
                                    let mut vx = left_rect.left();
                                    for w in col_widths.iter().take(cols.saturating_sub(1)) {
                                        vx += *w;
                                        p.line_segment(
                                            [
                                                Pos2::new(vx, sticky_rect.top()),
                                                Pos2::new(vx, sticky_rect.bottom()),
                                            ],
                                            Stroke::new(1.0, pal.line),
                                        );
                                    }
                                }
                                sticky_header_rect = Some(sticky_rect);
                            }
                        }
                    });
                // 子单元格底色/线条会盖掉 Frame 的圆角描边：在内容之上裁圆角并重描外框。
                paint_table_rounded_frame(
                    ui.painter(),
                    r.response.rect,
                    16.0,
                    theme.bg,
                    Stroke::new(1.0, pal.line_strong),
                );

                // 列分隔线拖拽：悬停变左右拖拽指针，按住左右拖动调整相邻两列宽度。
                let resize = table_column_resize_ui(ui, theme, idx, &col_widths, &row_rects);
                let resize_active = resize.active;
                if let Some(widths) = resize.commit {
                    env.actions.push(Action::TableColumnWidths(idx, widths));
                }

                if footer_clicked {
                    set_table_rows_expanded(env.ctx, idx, !rows_expanded);
                    env.ctx.request_repaint();
                }

                // 工具条动作交给 app 层统一处理。
                if let Some(op_done) = op {
                    env.actions.push(Action::TableOp(idx, op_done));
                }
                if bar_caption || caption_clicked {
                    env.actions.push(Action::OpenTableCaption(idx));
                }
                if delete_req {
                    env.actions.push(Action::AskDeleteTable(idx));
                }
                if let Some(v) = bar_show {
                    env.actions.push(Action::SetTableQuickBar(v));
                }
                if bar_settings {
                    env.actions.push(Action::OpenTableSettings);
                }
                if bar_export_csv {
                    env.actions.push(Action::TableExportCsv(idx));
                }
                if bar_import_csv {
                    env.actions.push(Action::TableImportCsv(idx));
                }
                if let Some(msg) = bar_notify {
                    env.actions.push(Action::Notify(msg));
                }
                if copy_req {
                    // 复制整张表（包括折叠隐藏的行），与用户预期一致。
                    let mut grid_s: Vec<Vec<String>> = Vec::new();
                    grid_s.push(head.iter().map(|c| crate::ast::inline_plain(c)).collect());
                    for row in rows {
                        grid_s.push(row.iter().map(|c| crate::ast::inline_plain(c)).collect());
                    }
                    env.ctx.copy_text(table_tsv(&grid_s));
                    env.actions
                        .push(Action::Notify("已复制表格内容（含表头）".to_string()));
                }

                // 单元格点击与悬停：逐格登记交互，而不是给整张表再盖一层
                // `Sense::click()`——后者会抢走表格工具条按钮与折叠栏的点击。
                // 冻结表头覆盖层不接管点击，否则会误选被它盖住的正文行。
                for (ri, rects) in row_rects.iter().enumerate() {
                    if resize_active {
                        break;
                    }
                    for (ci, rect) in rects.iter().enumerate() {
                        let resp = ui.interact(
                            *rect,
                            egui::Id::unique(("table_cell_hit", idx, ri, ci)),
                            Sense::click(),
                        );
                        let ptr = ui.input(|i| i.pointer.interact_pos());
                        let blocked = ptr
                            .is_some_and(|p| sticky_header_rect.is_some_and(|sr| sr.contains(p)));
                        if blocked {
                            continue;
                        }
                        if resp.hovered() {
                            ui.ctx()
                                .memory_mut(|m| m.data.insert_temp(cell_key, (ri, ci)));
                        }
                        if resp.clicked() {
                            let end = resp
                                .interact_pointer_pos()
                                .map(|p| p.x > rect.center().x)
                                .unwrap_or(false);
                            env.actions.push(Action::TableCellClick(idx, ri, ci, end));
                        }
                    }
                }
                // 表格内按住拖动：只把经过的那几格交给编辑器选。
                if !resize_active
                    && let Some(range) = table_drag_range(
                        &row_rects,
                        ui.input(|i| i.pointer.press_origin()),
                        ui.input(|i| i.pointer.interact_pos()),
                        ui.input(|i| i.pointer.is_decidedly_dragging()),
                    )
                {
                    env.actions.push(Action::TableDrag(idx, range));
                }
                // 选中格子的底色。
                if let Some(sel) = ui
                    .ctx()
                    .memory(|m| m.data.get_temp::<markd_ui_shared::TableSel>(table_sel_id()))
                    && sel.0 == idx
                {
                    paint_table_sel(ui, theme, &row_rects, markd_ui_shared::table_sel_rect(sel));
                }
                // 表格边缘悬浮加号：左侧插入行 / 表头上沿插入列。
                if let Some(op_done) =
                    table_edge_plus_menu(ui, theme, &pal, idx, &row_rects, sticky_header_rect)
                {
                    let (r, c) = match op_done {
                        markd_ui_shared::TableOp::InsertRow(row) => {
                            (row, active_cell.map(|(_, c)| c).unwrap_or(0))
                        }
                        markd_ui_shared::TableOp::InsertCol(col) => {
                            (active_cell.map(|(r, _)| r).unwrap_or(0), col)
                        }
                        _ => (0, 0),
                    };
                    env.actions.push(Action::TableOpAt(idx, r, c, op_done));
                }
                // 单元格内右键：交给 app 层画表格专用菜单（插入行列 / 清空 / 对齐）。
                if !resize_active
                    && ui.ctx().input(|i| i.pointer.secondary_clicked())
                    && let Some(p) = ui
                        .ctx()
                        .input(|i| i.pointer.interact_pos())
                        .or_else(|| ui.ctx().input(|i| i.pointer.hover_pos()))
                    && !sticky_header_rect.is_some_and(|sr| sr.contains(p))
                    && let Some((ri, ci)) = hit_cell(&row_rects, p)
                {
                    env.actions.push(Action::TableContextMenu(idx, ri, ci, p));
                }
                let _ = source;
                match caption_resp {
                    Some(cr) => r.response.union(cr),
                    None => r.response,
                }
            }
            Block::Rule { .. } => {
                let w = ui.available_width();
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::click());
                ui.painter().line_segment(
                    [
                        Pos2::new(r.min.x, r.center().y),
                        Pos2::new(r.max.x, r.center().y),
                    ],
                    Stroke::new(1.0, theme.border),
                );
                resp
            }
            Block::Math { tex, source } => {
                // `$$...$$` 与遗留 `\[...\]` 块级公式都交给 `markd-math`
                // 排成原生显示列表，独占一行、居中显示。
                let latex = crate::ast::display_math_tex(source.as_str())
                    // 多行源码里出现空行时解析器仍认得这个块，用 `tex` 兜底，
                    // 保证多行源码照样渲染成公式而非裸文本。
                    .or_else(|| (!tex.trim().is_empty()).then(|| tex.trim().to_string()));
                if let Some(latex) = latex {
                    let r = panel_frame(theme).show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            let max_w = env.max_width;
                            if markd_math::is_chem_latex(&latex)
                                && markd_math::paint_display_chem(ui, &latex, theme, max_w)
                                    .is_some()
                            {
                                return;
                            }
                            if markd_math::paint_display_math(
                                ui,
                                &latex,
                                env.images.math_cache(),
                                theme,
                                max_w,
                            )
                            .is_none()
                            {
                                // 渲染失败时至少把 LaTeX 原文显示出来，方便排查。
                                let mut f = theme.mono_fmt();
                                f.color = theme.heading;
                                let mut job = LayoutJob::default();
                                job.append(&latex, 0.0, f);
                                wrapped_label(ui, job, max_w, Sense::hover());
                            }
                        })
                    });
                    return r.response.interact(Sense::click());
                }
                let r = panel_frame(theme).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        let mut f = theme.mono_fmt();
                        f.color = theme.heading;
                        let mut job = LayoutJob::default();
                        job.append(&math_pretty(tex), 0.0, f);
                        wrapped_label(ui, job, env.max_width, Sense::hover())
                    })
                });
                r.response.interact(Sense::click())
            }
            Block::Diagram {
                kind: dkind, code, ..
            } => {
                if *dkind == DiagramKind::LiveTable {
                    let outcome = markd_ui_livetable::render_block(ui, theme, idx, code);
                    if let Some(src) = outcome.source {
                        env.actions.push(Action::LiveTableSource(idx, src));
                    }
                    if outcome.remove {
                        env.actions.push(Action::AskDeleteBlock(idx));
                    }
                    let resp = ui.interact(
                        outcome.rect,
                        ui.scope_id().with(("livetable_block", idx)),
                        Sense::hover(),
                    );
                    return resp;
                }
                let folded = env.folded.contains(&idx);
                // 折叠动画：与代码块一致。
                let openness = env.ctx.animate_value_with_time(
                    egui::Id::unique(("diagram_fold", idx)),
                    if folded { 0.0 } else { 1.0 },
                    0.18,
                );
                let lines = code.lines().count();
                let mut copied = false;
                let mut new_lang: Option<String> = None;
                // Mermaid Studio 生成的 V13 配置写在正文开头的 YAML frontmatter 里；
                // 先把它剥掉再按首行关键字分派，否则首行是 `---` 会落入原始代码回退。
                let (_, body) = split_mermaid_frontmatter(code);
                // 解析 frontmatter 配置（主题 / 字体 / 间距 / 曲线 / 手绘风格 / 标题），
                // 派生一份仅用于图表绘制的主题，让 Mermaid Studio 里配的样式真正生效。
                let cfg = if *dkind == DiagramKind::Mermaid {
                    MermaidConfig::parse(code)
                } else {
                    MermaidConfig::default()
                };
                let diagram_theme = cfg.apply_theme(theme);
                let draw_theme = &diagram_theme;
                let themed = cfg.has_theme_config();
                // 图类型：按首行关键字分发到对应的自绘渲染器。
                let kind = body
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .map(|l| l.trim().to_lowercase())
                    .unwrap_or_default();
                // 原生思维导图由围栏类型决定，不再依赖首行是不是 "mindmap"；
                // 旧文档里的 ```mermaid + mindmap 仍然兼容。
                let is_mindmap = *dkind == DiagramKind::MindMap || kind.starts_with("mindmap");
                // 原生 Git 图走自研渲染器；Mermaid 围栏里的旧 gitGraph 模板仍由
                // Mermaid 自己画，两条路径互不串线。
                let is_gitgraph = *dkind == DiagramKind::GitGraph;
                // 原生架构图：```architecture 围栏，正文是 @node / @edge 指令。
                let is_architecture = *dkind == DiagramKind::Architecture;
                let r = panel_frame(theme).show(ui, |ui| {
                    // 功能栏：左语言 + 右操作按钮（默认 mermaid，选其它语言即转为普通代码块）。
                    code_header_frame(theme).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(l) = language_combo(
                                ui,
                                ("diagram_lang", idx),
                                if is_mindmap {
                                    "mindmap"
                                } else if is_gitgraph {
                                    "gitgraph"
                                } else if is_architecture {
                                    "architecture"
                                } else {
                                    "mermaid"
                                },
                            ) {
                                new_lang = Some(l);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if is_mindmap || is_gitgraph || is_architecture {
                                        if ui
                                            .button(
                                                egui::RichText::new("编辑").size(theme.body * 0.85),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::Default)
                                            .clicked()
                                        {
                                            env.actions.push(if is_mindmap {
                                                Action::EditMindMap(idx)
                                            } else if is_architecture {
                                                Action::EditArchitecture(idx)
                                            } else {
                                                Action::EditGitGraph(idx)
                                            });
                                        }
                                    } else if *dkind == DiagramKind::Mermaid
                                        && ui
                                            .button(
                                                egui::RichText::new("编辑").size(theme.body * 0.85),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::Default)
                                            .clicked()
                                    {
                                        env.actions.push(Action::EditMermaid(idx));
                                    }
                                    let fold_label = if folded { "展开" } else { "折叠" };
                                    if ui
                                        .button(
                                            egui::RichText::new(fold_label).size(theme.body * 0.85),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::Default)
                                        .clicked()
                                    {
                                        env.actions.push(Action::FoldToggle(idx));
                                    }
                                    if !folded {
                                        // 与代码块一致：删除按钮弹确认窗，确定才删、取消不删
                                        if ui
                                            .button(
                                                egui::RichText::new("删除").size(theme.body * 0.85),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::Default)
                                            .clicked()
                                        {
                                            env.actions.push(Action::AskDeleteBlock(idx));
                                        }
                                        if ui
                                            .button(
                                                egui::RichText::new("复制").size(theme.body * 0.85),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::Default)
                                            .clicked()
                                        {
                                            copied = true;
                                        }
                                    }
                                },
                            );
                        });
                    });
                    ui.add_space(6.0);
                    code_divider(ui, theme);
                    ui.add_space(6.0);
                    // 图表区：完全折叠只留提示；过渡中图表淡出、提示淡入。
                    if openness <= 0.0 {
                        ui.label(
                            egui::RichText::new(format!("已折叠 {lines} 行代码"))
                                .size(theme.body * 0.9)
                                .italics()
                                .color(theme.dim),
                        )
                    } else {
                        // 渲染器支持流程图/时序图/饼图等；其余类型按代码保真显示，
                        // 绝不乱画。每个分支返回图表「内容区域」的响应——用它做块定位，
                        // 不覆盖右上角的按钮行（否则点「折叠」会连带着把块激活成编辑态）。
                        let draw_body = |ui: &mut egui::Ui, th: &Theme| -> egui::Response {
                            if is_mindmap {
                                draw_mindmap(ui, body, th)
                            } else if is_architecture {
                                draw_architecture(ui, body, th, env.max_width)
                            } else if is_gitgraph {
                                // 文档里也用竖排提交历史表：和弹窗同一套布局，
                                // 最新在上、主干在左、分支向右展开。
                                draw_gitgraph_table(ui, body, th, None).response
                            } else if kind.starts_with("architecture") {
                                draw_mermaid_architecture(ui, body, th)
                            } else if kind.starts_with("eventmodeling") {
                                draw_eventmodeling(ui, body, th)
                            } else if kind.starts_with("ishikawa") {
                                draw_ishikawa(ui, body, th)
                            } else if kind.starts_with("usecase") {
                                draw_usecase(ui, body, th)
                            } else if kind.starts_with("venn") {
                                draw_venn(ui, body, th)
                            } else if kind.starts_with("treeview") {
                                draw_treeview(ui, body, th)
                            } else if kind.starts_with("wardley") {
                                draw_wardley(ui, body, th)
                            } else if kind.starts_with("json") {
                                draw_json(ui, body, th)
                            } else if kind.starts_with("yaml") {
                                draw_yaml(ui, body, th)
                            } else if kind.starts_with("pie") {
                                draw_pie(ui, body, th)
                            } else if kind.starts_with("sequencediagram") {
                                draw_sequence(ui, body, th)
                            } else if kind.starts_with("flowchart") || kind.starts_with("graph") {
                                draw_flow_with_config(ui, body, th, &cfg)
                            } else if kind.starts_with("statediagram") {
                                // 状态图结构与流程图同构：边直接复用流程图布局绘制
                                draw_flow_with_config(ui, &transform_state_to_flow(body), th, &cfg)
                            } else if kind.starts_with("classdiagram") {
                                let (nodes, edges) = parse_class(body);
                                draw_boxes_edges(ui, th, &nodes, &edges)
                            } else if kind.starts_with("erdiagram") {
                                let (nodes, edges) = parse_er(body);
                                draw_boxes_edges(ui, th, &nodes, &edges)
                            } else if kind.starts_with("gantt") {
                                draw_gantt(ui, body, th)
                            } else if kind.starts_with("journey") {
                                draw_journey(ui, body, th)
                            } else if kind.starts_with("gitgraph") {
                                draw_git(ui, body, th)
                            } else if kind.starts_with("timeline") {
                                draw_timeline(ui, body, th)
                            } else if kind.starts_with("quadrantchart") {
                                draw_quadrant(ui, body, th)
                            } else if kind.starts_with("xychart") {
                                draw_xychart(ui, body, th)
                            } else if kind.starts_with("radar") {
                                draw_radar(ui, body, th)
                            } else if kind.starts_with("sankey") {
                                draw_sankey(ui, body, th)
                            } else if kind.starts_with("treemap") {
                                draw_treemap(ui, body, th)
                            } else if kind.starts_with("c4") {
                                draw_c4(ui, body, th)
                            } else if kind.starts_with("block") {
                                draw_block(ui, body, th)
                            } else if kind.starts_with("requirement") {
                                draw_requirement(ui, body, th)
                            } else if kind.starts_with("packet") {
                                draw_packet(ui, body, th)
                            } else if kind.starts_with("kanban") {
                                draw_kanban(ui, body, th)
                            } else if kind.starts_with("swimlane") {
                                draw_swimlane(ui, body, th)
                            } else if kind.starts_with("cynefin") {
                                draw_cynefin(ui, body, th)
                            } else if kind.starts_with("railroad") {
                                draw_railroad(ui, body, th)
                            } else {
                                ui.vertical(|ui| {
                                    ui.set_min_width(env.max_width - 24.0);
                                    for line in code.lines() {
                                        ui.label(
                                            egui::RichText::new(line)
                                                .monospace()
                                                .small()
                                                .color(th.dim),
                                        );
                                    }
                                })
                                .response
                            }
                        };
                        let title = cfg.title.clone().filter(|t| !t.trim().is_empty());
                        let body_resp = if themed {
                            // 配置了主题：给图表区铺一层派生主题的背景（暗色主题即深色底），
                            // 让 theme/themeVariables 的背景与文字配色都能看到效果。
                            egui::Frame::NONE
                                .fill(draw_theme.code_bg)
                                .corner_radius(6.0)
                                .inner_margin(10.0)
                                .show(ui, |ui| {
                                    ui.set_min_width((env.max_width - 28.0).max(160.0));
                                    ui.set_opacity(openness);
                                    if let Some(t) = &title {
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                egui::RichText::new(t)
                                                    .size((draw_theme.body * 1.15).max(16.0))
                                                    .strong()
                                                    .color(draw_theme.text),
                                            );
                                            ui.add_space(6.0);
                                        });
                                    }
                                    draw_body(ui, draw_theme)
                                })
                                .inner
                        } else {
                            ui.scope(|ui| {
                                ui.set_opacity(openness);
                                if let Some(t) = &title {
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            egui::RichText::new(t)
                                                .size((draw_theme.body * 1.15).max(16.0))
                                                .strong()
                                                .color(draw_theme.text),
                                        );
                                        ui.add_space(6.0);
                                    });
                                }
                                draw_body(ui, draw_theme)
                            })
                            .inner
                        };
                        if openness < 1.0 {
                            ui.scope(|ui| {
                                ui.set_opacity(1.0 - openness);
                                ui.label(
                                    egui::RichText::new(format!("已折叠 {lines} 行代码"))
                                        .size(theme.body * 0.9)
                                        .italics()
                                        .color(theme.dim),
                                );
                            });
                        }
                        body_resp
                    }
                });
                if copied {
                    env.ctx.copy_text(code.clone());
                    env.actions.push(Action::Notify("复制成功".to_string()));
                }
                if let Some(l) = new_lang {
                    env.actions.push(Action::SetLang(idx, l));
                }
                // 只用图表内容区域做块定位，避免覆盖层挡住右上角的折叠/复制按钮。
                // 矩形扩到整个面板，跨块拖选时整块叠一层选区色。
                let content = r.inner.interact(Sense::click());
                content.union(r.response)
            }
            Block::FrontMatter { yaml, .. } => {
                // 文档元数据卡片（1:1 对齐参考页 `.md-yfm`）：头部工具条
                // 编辑 / 复制 / 折叠 / 移除，主体展示标题、状态、摘要、元信息与标签。
                yfm_panel(ui, theme, env, idx, yaml)
            }
            Block::Footnote { id, content, .. } => {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("[^{}]", id))
                            .small()
                            .color(theme.accent),
                    );
                    text_response(
                        ui,
                        content,
                        theme,
                        theme.body * 0.9,
                        theme.quote,
                        false,
                        env,
                        idx,
                        None,
                    )
                })
                .inner
            }
            Block::Toc { .. } => toc_panel(ui, theme, env, idx),
            Block::Blank { .. } => {
                let (_, resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), crate::BLANK_ROW_HEIGHT),
                    Sense::click(),
                );
                resp
            }
        }
    });
    inner.inner
}

/// 指针命中哪一行哪一列的单元格（表格工具栏的行列基准）。
pub(super) fn hit_cell(row_rects: &[Vec<Rect>], p: Pos2) -> Option<(usize, usize)> {
    for (ri, row) in row_rects.iter().enumerate() {
        for (ci, r) in row.iter().enumerate() {
            if r.contains(p) {
                return Some((ri, ci));
            }
        }
    }
    None
}

pub use markd_ui_shared::{TABLE_SEL_KEY, table_sel_id};

/// 指针落在哪一格：缝隙里（行列之间的间距）按最近的行、最近的列归位。
fn table_cell_near(row_rects: &[Vec<Rect>], p: Pos2) -> (usize, usize) {
    /// 到一维区间 [lo, hi] 的距离（落在区间内为 0）。
    fn axis_dist(v: f32, lo: f32, hi: f32) -> f32 {
        if v < lo {
            lo - v
        } else if v > hi {
            v - hi
        } else {
            0.0
        }
    }
    let mut rows: Vec<(usize, f32)> = Vec::new();
    for (ri, row) in row_rects.iter().enumerate() {
        let band = row.iter().fold(None::<(f32, f32)>, |acc, r| {
            Some(match acc {
                Some((lo, hi)) => (lo.min(r.top()), hi.max(r.bottom())),
                None => (r.top(), r.bottom()),
            })
        });
        if let Some((lo, hi)) = band {
            rows.push((ri, axis_dist(p.y, lo, hi)));
        }
    }
    let ri = rows
        .iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| *i)
        .unwrap_or(0);
    let cols = row_rects.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut cs: Vec<(usize, f32)> = Vec::new();
    for ci in 0..cols {
        let mut band: Option<(f32, f32)> = None;
        for row in row_rects {
            if let Some(r) = row.get(ci) {
                band = Some(match band {
                    Some((lo, hi)) => (lo.min(r.left()), hi.max(r.right())),
                    None => (r.left(), r.right()),
                });
            }
        }
        if let Some((lo, hi)) = band {
            cs.push((ci, axis_dist(p.x, lo, hi)));
        }
    }
    let ci = cs
        .iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| *i)
        .unwrap_or(0);
    (ri, ci)
}

/// 表格单元格矩形选区的两端格子：`((起行, 起列), (止行, 止列))`，行列含表头行。
pub type TableCellRect = ((usize, usize), (usize, usize));

/// 表格内拖选的判定（渲染态与编辑态共用同一套规则）：
/// - 按下点不在单元格上，或还没拖起来 → `None`：本帧不表态，按「整块」跨块选区走；
/// - 按下点与指针都在表内 → `Some(Some((起格, 止格)))`：只选中经过的那几格；
/// - 指针拖出表格边界 → `Some(None)`：整张表交给跨块选区，好把它和上下文一起选走。
pub fn table_drag_range(
    row_rects: &[Vec<Rect>],
    press: Option<Pos2>,
    pointer: Option<Pos2>,
    dragging: bool,
) -> Option<Option<TableCellRect>> {
    let from = hit_cell(row_rects, press?)?;
    if !dragging {
        return None;
    }
    let p = pointer?;
    let bounds = row_rects
        .iter()
        .flatten()
        .fold(None::<Rect>, |acc, r| Some(acc.map_or(*r, |a| a.union(*r))))?;
    if !bounds.expand(2.0).contains(p) {
        return Some(None);
    }
    Some(Some((from, table_cell_near(row_rects, p))))
}

/// 选中格子的底色：叠在单元格内容之上（半透明，文字依然清晰），
/// 与代码块/图表那套选区叠加层同一口径。
pub fn paint_table_sel(ui: &egui::Ui, theme: &Theme, row_rects: &[Vec<Rect>], sel: TableCellRect) {
    let ((r0, c0), (r1, c1)) = sel;
    let color = selection_overlay(theme);
    for (ri, row) in row_rects.iter().enumerate() {
        if ri < r0 || ri > r1 {
            continue;
        }
        for (ci, r) in row.iter().enumerate() {
            if ci >= c0 && ci <= c1 {
                ui.painter().rect_filled(*r, 0.0, color);
            }
        }
    }
}

// ---------------- 图表主题配色与通用「盒子+连线」布局 ----------------
