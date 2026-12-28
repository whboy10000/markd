//! 代码块 / 代码组 / Front Matter 共用的盒子外框、功能栏、分隔线与滚动条样式。
//!
//! 这些外框原先寄居在 `markd-ui-chart::frames`，但它只服务代码域；
//! 抽取 `markd-ui-code` 时一并收编，避免图表 crate 反向承担代码块样式。
//! 图表自己的 `panel_frame` / `selection_overlay` 仍留在 chart。

use markd_core::theme::{Theme, rounded_vertical_gradient_shape};

fn lerp_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

/// 代码块盒子圆角（对齐参考网页 `pre.md-code` 的 18px）。
pub const CODE_PANEL_RADIUS: f32 = 18.0;

/// 外壳内容区四周内边距：对齐网页 `pre.md-code` 的 `padding: 56px 6px 6px`
///（顶部 7px 功能栏 + 6px 下边距，左右 6px，底 6px）。
pub const CODE_SHELL_PAD: f32 = 6.0;
/// 外壳内部卡片（功能栏 / 代码卡 / 折叠摘要卡）的圆角，对齐网页 12px。
pub const CODE_INNER_RADIUS: f32 = 12.0;
/// 代码内卡片上下内边距：7px（与参考网页 `.md-code code` 的 7px 上下内边距一致）。
/// 渲染态与编辑态共用；悬浮语言按钮也按这个内边距反推最后一行代码的中心。
pub const CODE_CARD_PAD_Y: f32 = 7.0;

/// 外壳内部的「代码卡」：白色→#FBFCFF 竖向渐变底 + 细内描边 + 1px 内阴影，
/// 对齐参考网页 `.md-code code`。背景与阴影先预留 Shape 槽位、量出矩形后回填，
/// 永远画在代码文字之下。
pub fn code_inner_card<R>(
    ui: &mut egui::Ui,
    theme: &Theme,
    margin: egui::Margin,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    code_inner_card_with_bg(ui, theme, margin, false, add_contents)
}

/// 与外壳共用背景的代码内卡片：只保留内边距与内容，不铺白色渐变底、
/// 内描边和内阴影，让外层 `code_panel_shell` 的底色/渐变直接透出来。
/// 用于代码组预览态，避免「外盒 + 内盒」两层底色不一致显得晃眼。
pub fn code_inner_card_blended<R>(
    ui: &mut egui::Ui,
    theme: &Theme,
    margin: egui::Margin,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    code_inner_card_with_bg(ui, theme, margin, true, add_contents)
}

fn code_inner_card_with_bg<R>(
    ui: &mut egui::Ui,
    theme: &Theme,
    margin: egui::Margin,
    blend_with_shell: bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let painter = ui.painter().clone();
    let idx_shadow = (!blend_with_shell).then(|| painter.add(egui::Shape::Noop));
    let idx_base = (!blend_with_shell).then(|| painter.add(egui::Shape::Noop));
    let idx_grad = (!blend_with_shell).then(|| painter.add(egui::Shape::Noop));
    let idx_stroke = (!blend_with_shell).then(|| painter.add(egui::Shape::Noop));

    let out = egui::Frame::NONE.inner_margin(margin).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add_contents(ui)
    });
    let Some(idx_shadow) = idx_shadow else {
        return out;
    };
    let idx_base = idx_base.unwrap();
    let idx_grad = idx_grad.unwrap();
    let idx_stroke = idx_stroke.unwrap();
    let rect = out.response.rect;
    let dark = theme.kind.is_dark();
    let radius = CODE_INNER_RADIUS;
    let (top, bottom, border, shadow) = if dark {
        (
            egui::Color32::from_rgb(21, 29, 51),
            egui::Color32::from_rgb(18, 26, 46),
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 19),
            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 56),
        )
    } else {
        (
            egui::Color32::from_rgb(255, 255, 255),
            egui::Color32::from_rgb(251, 252, 255),
            egui::Color32::from_rgba_unmultiplied(27, 34, 51, 22),
            egui::Color32::from_rgba_unmultiplied(20, 30, 60, 10),
        )
    };
    painter.set(
        idx_shadow,
        egui::epaint::Shadow {
            offset: [0, 1],
            blur: 2,
            spread: 0,
            color: shadow,
        }
        .as_shape(rect, radius),
    );
    painter.set(
        idx_base,
        egui::epaint::RectShape::filled(rect, radius, bottom),
    );
    if top != bottom {
        painter.set(
            idx_grad,
            rounded_vertical_gradient_shape(rect, radius, top, bottom),
        );
    }
    painter.set(
        idx_stroke,
        egui::epaint::RectShape::new(
            rect,
            radius,
            egui::Color32::TRANSPARENT,
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        ),
    );
    out
}

/// 代码块 / 代码组 / Front Matter 编辑态共用的「盒子外壳」：
/// - 背景默认是参考网页 `pre.md-code` 的竖向渐变（浅色 #EDF1FD → #F4F7FF，
///   深色 #0D1427 → #10182C）；设置页覆盖 `ThemeColor::CodeBg` 时退化为所选纯色；
/// - 底部两层柔和阴影（近距离 1px 环境影 + 向下偏移的大模糊投影），
///   鼠标移入盒子时阴影与描边按 0.24s 平滑增强到网页 `:hover` 档位；
/// - `shadow_scale` 来自设置页「代码块阴影」（0 关闭，1 为网页默认，最大 2 倍）。
/// 背景与阴影在内容之前预留 Shape 槽位、量出面板矩形后再回填，因此永远画在子控件之下。
pub fn code_panel_shell<R>(
    ui: &mut egui::Ui,
    theme: &Theme,
    hover_id: egui::Id,
    shadow_scale: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let painter = ui.painter().clone();
    let idx_ambient = painter.add(egui::Shape::Noop);
    let idx_main = painter.add(egui::Shape::Noop);
    let idx_main2 = painter.add(egui::Shape::Noop);
    let idx_base = painter.add(egui::Shape::Noop);
    let idx_grad = painter.add(egui::Shape::Noop);
    let idx_stroke = painter.add(egui::Shape::Noop);

    let out = egui::Frame::NONE
        .inner_margin(egui::Margin::same(CODE_SHELL_PAD as i8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui)
        });
    let rect = out.response.rect;
    let ctx = ui.ctx();
    let hovered = ctx
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|p| rect.contains(p));
    let hover_t = ctx.animate_bool_with_time(hover_id.with("hover"), hovered, 0.24);
    let dark = theme.kind.is_dark();
    let radius = CODE_PANEL_RADIUS;

    // 1) 底部阴影：放大系数同时缩放偏移、模糊与内收量（对齐 CSS spread 负值）。
    let scale = shadow_scale.clamp(0.0, 2.0);
    if scale > 0.001 {
        let ambient_col = if dark {
            lerp_color(
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 64),
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 77),
                hover_t,
            )
        } else {
            lerp_color(
                egui::Color32::from_rgba_unmultiplied(20, 30, 60, 10),
                egui::Color32::from_rgba_unmultiplied(20, 30, 60, 13),
                hover_t,
            )
        };
        let amb = egui::epaint::Shadow {
            offset: [0, (1.0 * scale).round().clamp(0.0, 127.0) as i8],
            blur: (2.0 * scale).round().clamp(1.0, 255.0) as u8,
            spread: 0,
            color: ambient_col,
        };
        painter.set(idx_ambient, amb.as_shape(rect, radius));

        // 主阴影用「两层线性羽化」叠加逼近网页 CSS 的高斯投影
        //（0 16px 34px -26px rgba(28,40,90,.35) → 悬停 0 22px 46px -28px rgba(28,40,90,.48)）：
        // 近层收口边缘，远层拉出 20~40px 的柔和拖尾。
        let layer = |painter: &egui::Painter,
                     idx: egui::layers::ShapeIdx,
                     off_y: f32,
                     blur: f32,
                     shrink: f32,
                     alpha: f32| {
            let sx = (shrink * scale).min(rect.width() * 0.42);
            let sy = (shrink * scale).min(rect.height() * 0.42);
            let shadow_rect = rect.shrink2(egui::vec2(sx, sy));
            let color = if dark {
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, (alpha * 255.0).round() as u8)
            } else {
                egui::Color32::from_rgba_unmultiplied(28, 40, 90, (alpha * 255.0).round() as u8)
            };
            let sh = egui::epaint::Shadow {
                offset: [0, (off_y * scale).round().clamp(0.0, 127.0) as i8],
                blur: (blur * scale).round().clamp(1.0, 255.0) as u8,
                spread: 0,
                color,
            };
            painter.set(idx, sh.as_shape(shadow_rect, radius));
        };
        if dark {
            layer(
                &painter,
                idx_main,
                20.0 + 6.0 * hover_t,
                44.0 + 8.0 * hover_t,
                28.0 + 2.0 * hover_t,
                0.44 + 0.06 * hover_t,
            );
            layer(
                &painter,
                idx_main2,
                20.0 + 6.0 * hover_t,
                48.0 + 56.0 * hover_t,
                22.0 + 4.0 * hover_t,
                0.16 + 0.10 * hover_t,
            );
        } else {
            layer(
                &painter,
                idx_main,
                16.0 + 6.0 * hover_t,
                34.0 + 12.0 * hover_t,
                26.0 + 2.0 * hover_t,
                0.34,
            );
            layer(
                &painter,
                idx_main2,
                16.0 + 6.0 * hover_t,
                62.0 + 42.0 * hover_t,
                20.0 + 4.0 * hover_t,
                0.13 + 0.05 * hover_t,
            );
        }
    }

    // 2) 背景：先铺一层主题纯色底（兼容未覆盖的默认 code_bg，并托住圆角抗锯齿），
    //    未自定义时再叠网页同款竖向渐变。
    painter.set(
        idx_base,
        egui::epaint::RectShape::filled(rect, radius, theme.code_bg),
    );
    if theme.code_bg_top != theme.code_bg_bottom {
        painter.set(
            idx_grad,
            rounded_vertical_gradient_shape(rect, radius, theme.code_bg_top, theme.code_bg_bottom),
        );
    }

    // 3) 描边：默认紫调细线（浅色 primary 16% / 深色 18%），悬停加深到网页 :hover 档位。
    let base_line = if dark {
        egui::Color32::from_rgba_unmultiplied(154, 162, 255, 46)
    } else {
        egui::Color32::from_rgba_unmultiplied(99, 102, 241, 41)
    };
    let hover_line = if dark {
        egui::Color32::from_rgba_unmultiplied(154, 162, 255, 109)
    } else {
        egui::Color32::from_rgba_unmultiplied(99, 102, 241, 97)
    };
    let stroke_col = lerp_color(base_line, hover_line, hover_t);
    painter.set(
        idx_stroke,
        egui::epaint::RectShape::new(
            rect,
            radius,
            egui::Color32::TRANSPARENT,
            egui::Stroke::new(1.0, stroke_col),
            egui::StrokeKind::Inside,
        ),
    );

    out
}

/// 代码块 / 代码组「不自动换行」时的横向滚动条样式。
///
/// 编辑区外层把 egui 自带的滚动条透明度全压成 0（由编辑器自绘悬浮条），
/// 子级 ScrollArea 会继承那套设置；所以代码区在自己的 scope 里恢复一条
/// 悬浮滚动条：只在内容真的横向溢出时出现，占内容下方 8px 不遮住代码，
/// 滑块用主题色（`foreground_color = true` 读 `fg_stroke.color`）。
pub fn apply_code_scroll_style(ui: &mut egui::Ui, theme: &Theme) {
    let s = &mut ui.spacing_mut().scroll;
    s.floating = true;
    s.bar_width = 8.0;
    s.floating_width = 4.0;
    s.floating_allocated_width = 8.0;
    s.bar_inner_margin = 0.0;
    s.bar_outer_margin = 0.0;
    s.handle_min_length = 24.0;
    s.foreground_color = true;
    s.dormant_background_opacity = 0.0;
    s.active_background_opacity = 0.0;
    s.interact_background_opacity = 0.0;
    s.dormant_handle_opacity = 0.45;
    s.active_handle_opacity = 0.65;
    s.interact_handle_opacity = 0.95;
    s.fade.strength = 0.0;
    let v = &mut ui.visuals_mut().widgets;
    v.inactive.fg_stroke.color = theme.dim;
    v.hovered.fg_stroke.color = theme.dim.lerp_to_gamma(theme.text, 0.55);
    v.active.fg_stroke.color = theme.text;
    let radius = egui::CornerRadius::same(4);
    v.inactive.corner_radius = radius;
    v.hovered.corner_radius = radius;
    v.active.corner_radius = radius;
}

/// 代码块功能栏与代码区之间的细分隔线。
pub fn code_divider(ui: &mut egui::Ui, theme: &Theme) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme.border);
}

/// Front Matter「部分源码模式」里露出的 `---` 围栏行（只读）。
///
/// 编辑缓冲里只有 yaml 正文，围栏是 `EditKind::rebuild` 写回时补的语法，所以这一行
/// 不像正文那样可编辑——与行内 `**` / `==` 在光标落入时露出是同一个口径：看得见
/// 标记，但光标放不进去。只在编辑态画（点进 YAML Front Matter 的编辑区就出现），
/// 渲染态仍然只看得到内容。
///
/// 字体/字号必须与 yaml 正文一致（`theme.mono` + 等宽），`item_spacing.y` 归零，
/// 三行才拼得像同一段源码，而不是「围栏 + 空档 + 正文」。
pub fn front_matter_fence(ui: &mut egui::Ui, theme: &Theme) {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.label(
        egui::RichText::new("---")
            .font(egui::FontId::monospace(theme.mono))
            .color(theme.dim),
    );
}

/// 闭合围栏：画在 yaml 正文最后一行之下，但不占布局。
///
/// 编辑框的 `desired_rows` 为闭合围栏多留一行，这一行正好放围栏——直接排一个
/// widget 的话围栏会落到那行空档**之下**，看起来像源码里凭空多了一个空行。
pub fn front_matter_fence_below(
    ui: &egui::Ui,
    out: &egui::text_edit::TextEditOutput,
    theme: &Theme,
) {
    let Some(row) = out.galley.rows.last() else {
        return;
    };
    ui.painter().text(
        out.galley_pos + egui::vec2(0.0, row.max_y()),
        egui::Align2::LEFT_TOP,
        "---",
        egui::FontId::monospace(theme.mono),
        theme.dim,
    );
}

/// 代码块顶部功能栏的背景框：比显示区深一档（`code_header`），横贯盒子宽度。
pub fn code_header_frame(theme: &Theme) -> egui::Frame {
    egui::Frame::NONE
        .fill(theme.code_header)
        .stroke(egui::Stroke::new(1.0, theme.border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 5))
}
