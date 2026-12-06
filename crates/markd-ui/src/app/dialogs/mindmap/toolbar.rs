use super::*;

/// 思维导图工具卡：与主编辑器工具条同尺寸、同版式——上方图标、下方文字。
/// 用于需要「选中 / 禁用」状态的开关型功能。
pub(crate) fn mind_tool_toggle(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    selected: bool,
    enabled: bool,
    hover: &str,
    theme: &Theme,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(56.7, 64.3), sense);
    if ui.is_rect_visible(rect) {
        let bg = if selected {
            theme.accent.gamma_multiply(0.14)
        } else if enabled && resp.hovered() {
            ui.visuals().widgets.hovered.weak_bg_fill
        } else {
            ui.visuals().widgets.inactive.weak_bg_fill
        };
        let fg = if !enabled {
            theme.dim.gamma_multiply(0.55)
        } else if selected {
            theme.accent
        } else {
            ui.visuals().text_color()
        };
        let painter = ui.painter();
        painter.rect_filled(rect, egui::CornerRadius::same(7), bg);
        if selected {
            painter.rect_stroke(
                rect,
                egui::CornerRadius::same(7),
                egui::Stroke::new(1.2, theme.accent),
                egui::StrokeKind::Inside,
            );
        }
        let icon_rect = egui::Rect::from_min_max(
            rect.min,
            egui::pos2(rect.max.x, rect.top() + rect.height() * 0.56),
        );
        super::paint::toolbar_icon(painter, icon_rect, fg, icon);
        painter.text(
            egui::pos2(rect.center().x, rect.top() + rect.height() * 0.79),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(10.5),
            fg,
        );
    }
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(hover)
    } else {
        resp
    }
}

/// 导出弹窗里的格式卡片：PNG / JPG / SVG。选中时蓝框 + 右上角折角。
pub(crate) fn mind_export_format_card(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    enabled: bool,
    theme: &Theme,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(88.0, 38.0), egui::Sense::click());
    let painter = ui.painter();
    let fill = if selected {
        theme.accent.gamma_multiply(0.06)
    } else {
        theme.panel
    };
    painter.rect_filled(rect, egui::CornerRadius::same(6), fill);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(6),
        if selected {
            egui::Stroke::new(1.6, theme.accent)
        } else {
            egui::Stroke::new(1.0, theme.border)
        },
        egui::StrokeKind::Inside,
    );
    if selected {
        let c = rect.right_top();
        painter.add(egui::Shape::convex_polygon(
            vec![
                c + egui::vec2(-12.0, 0.0),
                c,
                c + egui::vec2(0.0, 12.0),
            ],
            theme.accent,
            egui::Stroke::NONE,
        ));
    }
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(14.0),
        if enabled { theme.text } else { theme.dim },
    );
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// 导出预览的缩放条：缩小 / 放大 / 适配窗口。
pub(crate) fn mind_export_icon_button(
    ui: &mut egui::Ui,
    icon: &str,
    tip: &str,
    theme: &Theme,
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(26.0, 24.0), egui::Sense::click());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, egui::CornerRadius::same(4), theme.panel);
    }
    let fg = if resp.hovered() {
        theme.accent
    } else {
        theme.dim
    };
    super::paint::toolbar_icon(painter, rect, fg, icon);
    resp.on_hover_text(tip).clicked()
}

/// 把导出用的 SVG 栅格化成纹理显示。SVG 不变时直接复用上一次的纹理。
pub(crate) fn mind_export_preview(
    ui: &mut egui::Ui,
    svg: &str,
    viewport: egui::Vec2,
    zoom: f32,
    transparent: bool,
) {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    svg.hash(&mut hasher);
    let id = egui::Id::NULL.with(("markd::mindmap::export-preview", hasher.finish()));
    let cached = ui.data_mut(|d| d.get_temp::<egui::TextureHandle>(id));
    let texture = cached.or_else(|| {
        let (w, h, rgba) = crate::render::rasterize_svg(svg, 1.0)?;
        let image =
            egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], &rgba);
        let handle = ui.ctx().load_texture(
            "mindmap-export-preview",
            image,
            egui::TextureOptions::LINEAR,
        );
        ui.data_mut(|d| d.insert_temp(id, handle.clone()));
        Some(handle)
    });
    let (rect, _) = ui.allocate_exact_size(viewport, egui::Sense::hover());
    let Some(texture) = texture else {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "预览生成失败",
            egui::FontId::proportional(13.0),
            ui.visuals().text_color().gamma_multiply(0.6),
        );
        return;
    };
    let tex_size = texture.size_vec2();
    // 先按预览区大小做一次适配缩放，zoom 再作为相对倍率叠加，
    // 否则大图默认 100% 时只能看到左上角的一小部分。
    let inner = egui::vec2(
        (viewport.x - 18.0).max(40.0),
        (viewport.y - 18.0).max(40.0),
    );
    let fit = (inner.x / tex_size.x).min(inner.y / tex_size.y);
    let scale = (fit * zoom).clamp(0.05, 4.0);
    let size = tex_size * scale;
    // 在预览区内水平、垂直都居中；超出时由裁剪矩形裁掉，不改导出结果。
    let img_rect = egui::Rect::from_center_size(rect.center(), size);
    let painter = ui.painter().with_clip_rect(rect);
    if transparent {
        painter.rect_filled(img_rect, 4.0, egui::Color32::from_gray(232));
    }
    painter.image(
        texture.id(),
        img_rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}


