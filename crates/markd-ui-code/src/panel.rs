//! 渲染态代码块 / 代码组。
//!
//! 原先内联在 `markd-ui-render/src/render/block.rs`，与表格/图片/图表等通用块级
//! 渲染混在同一个 3000+ 行文件里。抽取到 `markd-ui-code` 后，代码域拥有自己的
//! 折叠摘要、部分预览、行号 gutter、跨块选区与点击命中等全部逻辑；通用渲染层
//! 只把 [`CodeRenderEnv`] 打包传入，保持一条清晰的依赖边界：
//! `markd-ui-render` → `markd-ui-code` → `markd-core` / `markd-ui-shared`。

use std::collections::HashSet;

use egui::{self, Color32, Pos2, Rect, Sense, Vec2};
use markd_core::ast::CodeGroupItem;
use markd_core::theme::{Theme, rounded_vertical_gradient_shape};
use markd_ui_shared::{
    Action, cross_sel_chars, cursor_index_at_pos, layout_label, pointer_on_ui_layer, press_cells,
    selection_shapes,
};

use crate::code_ui::{
    CODE_GUTTER_W, code_bar, code_block_overlay, code_float_probe, code_group_overlay, code_prefs,
    paint_code_group_marker, paint_code_gutter, paint_code_gutter_divider,
};
use crate::frames::{
    CODE_CARD_PAD_Y, apply_code_scroll_style, code_inner_card, code_inner_card_blended,
    code_panel_shell,
};
use crate::mask_view::{self, MaskHit, MaskSpan};
use crate::syntax::{CodeScope, code_job_bg_for};

/// 代码块 / 代码组渲染需要的通用渲染环境字段。
///
/// 由 `markd-ui-render` 的 `RenderEnv` 逐字段打包传入，避免代码域反向依赖
/// 整个渲染环境（图片缓存、大纲、引用上下文等都与代码无关）。
pub struct CodeRenderEnv<'a> {
    pub ctx: &'a egui::Context,
    pub actions: &'a mut Vec<Action>,
    pub max_width: f32,
    pub cross_sel: Option<(usize, usize, usize, usize)>,
    pub folded: &'a HashSet<usize>,
    pub group_tab: usize,
    pub code_wrap: bool,
}

/// 叠在代码面板底色之上的选区颜色（与通用渲染层同口径）。
fn selection_overlay(theme: &Theme) -> Color32 {
    let c = theme.selection;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 110)
}

/// 引用块内边距（对齐参考网页 `blockquote{padding:13px 18px}`）。
const QUOTE_PAD_X: f32 = 18.0;

/// 引用左侧竖线相对正文列左缘的缩进：顶层引用（level=1）直接顶格对齐
/// 正文/标题左缘；嵌套引用每多一层才缩进 8px。
fn quote_indent(level: usize) -> f32 {
    level.saturating_sub(1).min(4) as f32 * 8.0
}

/// 代码正文的排版与滚动方式。
struct CodeBody {
    resp: egui::Response,
    galley: std::sync::Arc<egui::Galley>,
    /// 非换行模式下内容视口的裁剪矩形（屏幕坐标），用于裁剪选区 overlay。
    clip: Option<Rect>,
    /// 非换行模式且内容横向溢出时，悬浮滚动条所占条带的上缘（内容底边）。
    bar_top: Option<f32>,
    /// 本帧遮蔽区的屏幕矩形与展开态。
    mask_hits: Vec<MaskHit>,
}

/// 排版代码正文：
/// - `wrap = true`：按面板可用宽度折行（沿用 `layout_label`，会覆盖其 `max_width`）；
/// - `wrap = false`：整段按无限宽排版并放进横向 `ScrollArea`，只在内容溢出时显示
///   一条主题色悬浮滚动条；返回裁剪矩形与滚动条上缘供上层裁剪选区 / 排除滚动条点击。
#[allow(clippy::too_many_arguments)]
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
    block: usize,
    tab: usize,
    spans: &[MaskSpan],
    scope: CodeScope,
) -> CodeBody {
    if wrap {
        let (resp, galley) = ui
            .scope(|ui| {
                ui.set_opacity(openness);
                layout_label(
                    ui,
                    code_job_bg_for(ui.ctx(), code, lang, theme, scope),
                    max_width,
                    Sense::hover(),
                )
            })
            .inner;
        let hits = mask_view::build_hits(ui.ctx(), &galley, resp.rect.min, None, block, tab, spans);
        mask_view::paint_hits(ui, theme, &hits, None);
        CodeBody {
            resp,
            galley,
            clip: None,
            bar_top: None,
            mask_hits: hits,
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
                    // `code_job_bg_for` 固定 `break_anywhere = true`，非换行必须覆盖掉，
                    // 否则长行仍会在任意字符处折断。
                    let mut job = code_job_bg_for(ui.ctx(), code, lang, theme, scope);
                    job.wrap.max_width = f32::INFINITY;
                    job.wrap.break_anywhere = false;
                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                    let resp = ui.add(
                        egui::Label::new(egui::WidgetText::Galley(galley.clone()))
                            .sense(Sense::hover()),
                    );
                    let clip = ui.clip_rect();
                    let hits = mask_view::build_hits(
                        ui.ctx(),
                        &galley,
                        resp.rect.min,
                        Some(clip),
                        block,
                        tab,
                        spans,
                    );
                    mask_view::paint_hits(ui, theme, &hits, Some(clip));
                    (resp, galley, hits)
                });
            let (resp, galley, hits) = sc.inner;
            let has_hscroll = sc.content_size.x > sc.inner_rect.width() + 0.5;
            let clip = sc.inner_rect.intersect(ui.clip_rect());
            CodeBody {
                resp,
                galley,
                clip: Some(clip),
                bar_top: has_hscroll.then_some(sc.inner_rect.bottom()),
                mask_hits: hits,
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
    spans: &[MaskSpan],
    scope: CodeScope,
) -> egui::Response {
    let avail = max_width.min(ui.available_width()).max(40.0);
    let mut job = code_job_bg_for(ui.ctx(), code, lang, theme, scope);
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
        .galley(rect.min, galley.clone(), theme.text);
    // 部分折叠预览也遮住敏感内容；点击整卡展开后再悬停 / 点击胶囊查看。
    mask_view::paint_preview(ui, theme, &galley, rect.min, Some(clip), spans);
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
pub fn code_fold_summary(
    ui: &mut egui::Ui,
    theme: &Theme,
    idx: usize,
    lang_name: &str,
    code: &str,
    partial: bool,
    keep: usize,
    prefs: &crate::code_ui::CodePrefs,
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
    p.add(rounded_vertical_gradient_shape(rect, radius, top, bottom));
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
        let snippet = mask_view::masked_snippet(code, prefs, 28);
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
    p.add(rounded_vertical_gradient_shape(rect, radius, top, bottom));
}

/// 代码块外观的面板：统一功能栏（语言 / 自动换行 / 行号 / 复制 / 删除 / 折叠 / 设置）
/// + 语法高亮代码区；折叠时只收起代码正文，功能栏完整保留、下方换成简洁的折叠摘要条。
/// `lang_editable=false` 时语言位显示固定标签——YAML Front Matter 走这条：外观与普通
/// 代码块一致，但语言恒为 yaml（`Action::SetLang` 也只对 Code 块生效，改它没有意义）。
/// 返回整块 Response，供上层判定点击激活与跨块拖选的选区矩形。
#[allow(clippy::too_many_arguments)]
pub fn render_code_panel(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &mut CodeRenderEnv<'_>,
    idx: usize,
    lang: &str,
    code: &str,
    quote: usize,
    lang_editable: bool,
) -> egui::Response {
    render_code_inner(
        ui,
        theme,
        env,
        idx,
        lang,
        code,
        quote,
        lang_editable,
        None,
        egui::Id::unique(("code_fold", idx)),
    )
}

/// 渲染代码组（多语言分组切换的代码区）。
///
/// 与 [`render_code_panel`] 共用同一套正文卡片、折叠预览、折叠摘要、行号 gutter、
/// 跨块选区与点击命中；区别只在顶栏换成 [`code_group_bar`]，语言与分组状态
/// 通过 `CodeGroup*` 动作回传给上层。
pub fn render_code_group(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &mut CodeRenderEnv<'_>,
    idx: usize,
    items: &[CodeGroupItem],
    quote: usize,
) -> egui::Response {
    let active = env.group_tab.min(items.len().saturating_sub(1));
    let (lang, code) = items
        .get(active)
        .map(|it| (it.lang.as_str(), it.code.as_str()))
        .unwrap_or(("", ""));
    render_code_inner(
        ui,
        theme,
        env,
        idx,
        lang,
        code,
        quote,
        true,
        Some((items, active)),
        egui::Id::unique(("code_group_fold", idx)),
    )
}

/// 渲染态内卡片：代码组与外层 shell 共用同一底色（`blended=true`），
/// 普通代码块保留独立白卡。
fn render_inner_card<R>(
    ui: &mut egui::Ui,
    theme: &Theme,
    margin: egui::Margin,
    blended: bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    if blended {
        code_inner_card_blended(ui, theme, margin, add_contents)
    } else {
        code_inner_card(ui, theme, margin, add_contents)
    }
}

/// 代码块 / 代码组共享的渲染主体。
#[allow(clippy::too_many_arguments)]
fn render_code_inner(
    ui: &mut egui::Ui,
    theme: &Theme,
    env: &mut CodeRenderEnv<'_>,
    idx: usize,
    lang: &str,
    code: &str,
    quote: usize,
    lang_editable: bool,
    group: Option<(&[CodeGroupItem], usize)>,
    fold_id: egui::Id,
) -> egui::Response {
    let folded = env.folded.contains(&idx);
    // 折叠动画：1=完全展开、0=完全折叠，中间平滑过渡。
    let openness = env
        .ctx
        .animate_value_with_time(fold_id, if folded { 0.0 } else { 1.0 }, 0.18);
    let lines = code.lines().count().max(1);
    let prefs = code_prefs(env.ctx);
    let marks = prefs.marks.get(&idx).cloned().unwrap_or_default();
    let tab_idx = group.map(|(_, active)| active).unwrap_or(0);
    // 代码组与代码块各用一套代码字族（设置 → 高级里可分别选）。
    let scope = if group.is_some() {
        CodeScope::Group
    } else {
        CodeScope::Block
    };
    let mask_spans = mask_view::spans_for(code, &prefs);
    // YAML Front Matter 固定折行、不提供换行开关；普通代码块跟随全局偏好。
    let wrap = env.code_wrap || !lang_editable;
    let mut copied = false;
    let mut new_lang: Option<String> = None;
    let mut switch_tab: Option<usize> = None;
    let mut add_tab = false;
    let mut remove_tab = false;
    let mut header_rect = Rect::NOTHING;
    let mut galley_at: Option<(std::sync::Arc<egui::Galley>, Pos2, Option<Rect>)> = None;
    let mut bar_top: Option<f32> = None;
    let mut mask_hits: Vec<MaskHit> = Vec::new();

    let hr = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if quote > 0 {
            ui.add_space(quote_indent(quote) + theme.quote_bar_width + QUOTE_PAD_X);
        }
        let r = ui
            .vertical(|ui| {
                code_panel_shell(
                    ui,
                    theme,
                    ui.make_persistent_id(("code_shell_hover", idx)),
                    prefs.shadow_scale,
                    |ui| {
                        // 功能栏开启时，代码块与代码组都不再占顶部 44px：复制 / 删除 / 折叠 /
                        // 设置收进第一行右上角的悬浮盒，语言按钮落在右下角；只有收起功能栏时
                        // 才保留最小控制簇并给它留 5px。
                        let bar_rect = if let Some((items, active)) = group {
                            if !prefs.show_toolbar {
                                let bar = crate::code_ui::code_group_bar(
                                    ui,
                                    theme,
                                    idx,
                                    items,
                                    active,
                                    code,
                                    folded,
                                    lang_editable,
                                    env.actions,
                                );
                                copied |= bar.copied;
                                if let Some(l) = bar.new_lang {
                                    new_lang = Some(l);
                                }
                                if let Some(t) = bar.switch_tab {
                                    switch_tab = Some(t);
                                }
                                add_tab |= bar.add_tab;
                                remove_tab |= bar.remove_tab;
                                bar.header_rect
                            } else {
                                Rect::NOTHING
                            }
                        } else {
                            let bar = code_bar(ui, theme, idx, lang, code, folded, env.actions);
                            copied |= bar.copied;
                            if let Some(l) = bar.new_lang {
                                new_lang = Some(l);
                            }
                            bar.header_rect
                        };
                        header_rect = bar_rect;
                        if !prefs.show_toolbar {
                            ui.add_space(5.0);
                        }
                        // 折叠预览：保留前 K 行（关闭预览或行数不足以裁切时走完整折叠）。
                        let keep_pref = prefs.fold_preview_lines.clamp(1, 50);
                        let keep = keep_pref.min(lines.saturating_sub(1)).max(1);
                        let partial_fold = folded && prefs.fold_preview && lines > keep_pref;
                        if folded || openness <= 0.0 {
                            if partial_fold {
                                // 折叠保留预览：预览卡上方补一条细分隔线，把预览与外壳顶边、
                                // 下方折叠摘要卡分开，层次更清楚。
                                ui.add_space(3.0);
                                let sep_w = ui.available_width();
                                let (sep_r, _) =
                                    ui.allocate_exact_size(Vec2::new(sep_w, 1.0), Sense::hover());
                                let sep_col = if theme.kind.is_dark() {
                                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, 40)
                                } else {
                                    egui::Color32::from_rgba_unmultiplied(27, 34, 51, 44)
                                };
                                ui.painter().hline(
                                    sep_r.x_range().shrink(8.0),
                                    sep_r.top() + 0.5,
                                    egui::Stroke::new(1.0, sep_col),
                                );
                                ui.add_space(6.0);
                                // 中间代码卡：只画前 keep 行并裁切，整卡可点击展开。
                                let show_ln = prefs.show_line_numbers;
                                let line_h = theme.code_line_height();
                                let left_pad = 8.0;
                                let preview_card = render_inner_card(
                                    ui,
                                    theme,
                                    egui::Margin {
                                        left: left_pad as i8,
                                        right: 14,
                                        top: CODE_CARD_PAD_Y as i8,
                                        bottom: 0,
                                    },
                                    group.is_some(),
                                    |ui| {
                                        ui.horizontal_top(|ui| {
                                            ui.spacing_mut().item_spacing.x = 0.0;
                                            // 行号栏宽度恒定占位：关闭行号时也保留同样宽度，切换时正文不横移。
                                            ui.add_space(CODE_GUTTER_W);
                                            ui.vertical(|ui| {
                                                let body_w = (env.max_width
                                                    - 12.0
                                                    - left_pad
                                                    - 14.0
                                                    - CODE_GUTTER_W)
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
                                                    &mask_spans,
                                                    scope,
                                                );
                                            });
                                        });
                                    },
                                );
                                let preview_rect = preview_card.response.rect;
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
                                let gutter_body = Rect::from_min_max(
                                    Pos2::new(preview_rect.left() + 2.0, preview_rect.top() + 8.0),
                                    Pos2::new(
                                        preview_rect.left() + 2.0 + CODE_GUTTER_W,
                                        preview_rect.bottom() - 4.0,
                                    ),
                                );
                                if show_ln {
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
                                } else {
                                    paint_code_gutter_divider(
                                        &ui.painter().clone(),
                                        theme,
                                        gutter_body,
                                    );
                                }
                                ui.add_space(5.0);
                            }
                            let lang_name: String = if lang.is_empty() {
                                "Plain Text".to_string()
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
                                &prefs,
                                env.actions,
                            );
                            return;
                        }
                        // 展开态：中间代码卡（与外壳同色的 #F6F7FF 底 + 圆角，无内描边）。
                        let show_ln = prefs.show_line_numbers;
                        let left_pad = 8.0;
                        let mut code_body_out: Option<CodeBody> = None;
                        let card = render_inner_card(
                            ui,
                            theme,
                            egui::Margin {
                                left: left_pad as i8,
                                right: 14,
                                top: CODE_CARD_PAD_Y as i8,
                                bottom: CODE_CARD_PAD_Y as i8,
                            },
                            group.is_some(),
                            |ui| {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    // 行号栏宽度恒定占位：关闭行号时也保留同样宽度，切换时正文不横移。
                                    ui.add_space(CODE_GUTTER_W);
                                    ui.vertical(|ui| {
                                        let body_w = (env.max_width
                                            - 12.0
                                            - left_pad
                                            - 14.0
                                            - CODE_GUTTER_W)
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
                                            idx,
                                            tab_idx,
                                            &mask_spans,
                                            scope,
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
                            mask_hits = body.mask_hits.clone();
                            galley_at = Some((body.galley.clone(), text_origin, body.clip));
                            let line_h = theme.code_line_height();
                            let gutter_body = Rect::from_min_max(
                                Pos2::new(card_rect.left() + 2.0, card_rect.top() + 8.0),
                                Pos2::new(
                                    card_rect.left() + 2.0 + CODE_GUTTER_W,
                                    card_rect.bottom() - 8.0,
                                ),
                            );
                            if show_ln {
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
                            } else {
                                paint_code_gutter_divider(
                                    &ui.painter().clone(),
                                    theme,
                                    gutter_body,
                                );
                            }
                        }
                    },
                )
            })
            .inner;
        if quote > 0 {
            // 引用背景与左侧竖线由编辑器按连续引用组统一画（含圆角裁切），
            // 这里不再叠一条独立直角竖线，否则会把圆角收口盖成直角。
            ui.add_space(QUOTE_PAD_X);
        }
        r
    });
    let r = hr.inner;
    if group.is_some() {
        paint_code_group_marker(ui, theme, r.response.rect);
    }
    if copied {
        env.ctx.copy_text(code.to_string());
        env.actions.push(Action::Notify("复制成功".to_string()));
    }
    if group.is_some() {
        if let Some(t) = switch_tab {
            env.actions.push(Action::CodeGroupTab(idx, t));
        }
        if add_tab {
            env.actions.push(Action::CodeGroupAddTab(idx));
        }
        if remove_tab {
            env.actions.push(Action::CodeGroupRemoveTab(idx));
        }
        if let Some(l) = new_lang.clone() {
            env.actions.push(Action::CodeGroupLang(idx, l));
        }
    } else if let Some(l) = new_lang.clone() {
        env.actions.push(Action::SetLang(idx, l));
    }
    let shell_rect = r.response.rect;
    // 折叠态没有代码正文：不要再在摘要条上覆盖一层可点击的正文命中区，
    // 否则它会抢走折叠摘要的点击（整条摘要点击展开会失效），也会让点击摘要被当成激活块。
    let folded_now = folded || openness <= 0.0;
    let mut content: Option<egui::Response> = None;
    if !folded_now {
        // 正文命中区从代码卡片开始（代码块与代码组都已去掉顶部功能栏）。
        let zone_top = if header_rect == Rect::NOTHING {
            shell_rect.top() + 6.0
        } else {
            header_rect.bottom()
        };
        let mut zone = Rect::from_min_max(
            Pos2::new(shell_rect.left(), zone_top),
            shell_rect.right_bottom(),
        );
        if let Some(bt) = bar_top {
            zone.max.y = zone.max.y.min(bt);
        }
        let c = ui.interact(
            zone,
            ui.scope_id().with(if group.is_some() {
                ("code_group_click", idx)
            } else {
                ("code_click", idx)
            }),
            Sense::click(),
        );
        // 悬浮操作盒 / 语言按钮的命中区要避开跨块拖选的「按下/延伸」：
        // 点按钮不能顺带在代码里锚出选区。命中区只在控件可见时生效，默认隐藏时点击穿透到正文。
        // 代码块与代码组共用同一套悬浮可见性：三行内悬停操作盒 / 语言按钮任一热区
        // 会一起露出，超过三行时语言按钮移到右下角并在悬停热区或进入编辑后显示。
        let float_probe = code_float_probe(
            ui,
            idx,
            lang,
            code,
            folded,
            shell_rect,
            lang_editable,
            false,
        );
        let on_float = |p: Pos2| {
            (float_probe.lang_visible && float_probe.lang_rect.expand(2.0).contains(p))
                || (float_probe.act_visible && float_probe.act_rect.expand(2.0).contains(p))
        };
        if let Some((galley, origin, clip)) = &galley_at {
            let len = code.chars().count();
            // 代码块/代码组的正文从左侧内边距与行号栏之后开始（`origin.x`）。
            // 选区行带左缘必须从正文列起画：用 `zone.left()`（外壳左缘）会让
            // 整行被选中时把左侧内边距 / 行号栏也涂成蓝色，看起来像选中了
            // 左边没选中的空白。右缘仍铺到卡片右缘（整行选中时延伸到行尾）。
            let band = (origin.x, zone.right());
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
                if on_float(p) {
                    return false;
                }
                let below_bar = bar_top.is_none_or(|bt| p.y <= bt + 0.5);
                let in_band = p.x >= band.0
                    && p.x <= band.1
                    && p.y >= zone.top() - 2.0
                    && p.y <= zone.bottom() + 2.0;
                in_band || (anchored_here && below_bar && r.response.rect.contains(p))
            };
            let char_at = |p: Pos2| cursor_index_at_pos(galley, p - *origin).min(len);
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
                    // 点遮蔽胶囊不启动跨块拖选（否则会清掉选区或让块进入编辑）。
                    if mask_view::hit_index_at(&mask_hits, p).is_none() {
                        let (cell, caret) = press_cells(galley, p - *origin);
                        env.actions.push(Action::PressCell(idx, cell, caret));
                        env.actions.push(Action::CrossDrag(idx, caret, true));
                    }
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
            if let Some(p) = env.ctx.input(|i| i.pointer.hover_pos())
                && mask_view::hit_index_at(&mask_hits, p).is_some()
            {
                env.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if c.clicked() && !folded {
                if let Some(p) = env.ctx.input(|i| i.pointer.interact_pos()) {
                    let now = env.ctx.input(|i| i.time);
                    // 点遮蔽胶囊只切换临时展开，不激活代码块、不移动光标。
                    if !mask_view::click_hit_at(env.ctx, &mask_hits, p, now) && hit(p) {
                        env.actions.push(Action::Caret(idx, p - *origin));
                    }
                }
            }
        }
        content = Some(c);
    }
    // 最后绘制并注册交互：后注册 = 同层最上方，点悬浮操作盒 / 语言按钮优先于正文的激活/选区。
    // 渲染态没有进入编辑区域，代码组的语言按钮保持隐藏（`engaged=false`）。
    let overlay = if let Some((items, active)) = group {
        code_group_overlay(
            ui,
            theme,
            idx,
            items,
            active,
            code,
            folded,
            shell_rect,
            lang_editable,
            false,
            env.actions,
        )
    } else {
        code_block_overlay(
            ui,
            theme,
            idx,
            lang,
            code,
            folded,
            shell_rect,
            lang_editable,
            false,
            env.actions,
        )
    };
    if let Some(t) = overlay.switch_tab {
        switch_tab = Some(t);
    }
    add_tab |= overlay.add_tab;
    remove_tab |= overlay.remove_tab;
    if let Some(l) = overlay.new_lang {
        new_lang = Some(l);
    }
    copied |= overlay.copied;

    if copied {
        env.ctx.copy_text(code.to_string());
        env.actions.push(Action::Notify("复制成功".to_string()));
    }
    if group.is_some() {
        if let Some(t) = switch_tab {
            env.actions.push(Action::CodeGroupTab(idx, t));
        }
        if add_tab {
            env.actions.push(Action::CodeGroupAddTab(idx));
        }
        if remove_tab {
            env.actions.push(Action::CodeGroupRemoveTab(idx));
        }
        if let Some(l) = new_lang.clone() {
            env.actions.push(Action::CodeGroupLang(idx, l));
        }
    } else if let Some(l) = new_lang.clone() {
        env.actions.push(Action::SetLang(idx, l));
    }
    match content {
        Some(c) => c.union(r.response),
        None => r.response,
    }
}
