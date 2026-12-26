use super::*;

pub(crate) fn paint_dropdown_caret(
    painter: &egui::Painter,
    center: egui::Pos2,
    color: egui::Color32,
) {
    let s = 4.0;
    let stroke = egui::Stroke::new(1.2, color);
    painter.line_segment(
        [egui::pos2(center.x - s, center.y - s * 0.35), center],
        stroke,
    );
    painter.line_segment(
        [center, egui::pos2(center.x + s, center.y - s * 0.35)],
        stroke,
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum TextStyleIcon {
    Font,
    Size,
    Bold,
    Italic,
    Underline,
    Strikethrough,
    Superscript,
    Subscript,
    Color,
    Direction,
    Align,
    LineHeight,
    Warp,
    List,
    FontSmaller,
    FontLarger,
    ClearStyle,
    Highlight,
}

/// 把字体存储值转成下拉/按钮里的显示名。
/// 系统字体存的是 "sys:markd-sys-xxx"，显示为清单里的 label。
pub(crate) fn font_display_name(value: &str) -> &str {
    if let Some(family) = value.strip_prefix("sys:") {
        markd_core_font::fonts::SYSTEM_FONTS
            .iter()
            .find(|f| f.family == family)
            .map(|f| f.label)
            .unwrap_or(value)
    } else {
        value
    }
}

/// 字体下拉项的显示文本：本机未安装且无兜底的字体追加「（未安装）」提示，
/// 避免用户选了却看到回退字体而困惑。有兜底链的字体由 `font_available` 判为可用。
/// 系统字体（`sys:` 前缀）本机有文件才显示，否则标注未安装。
#[allow(dead_code)]
pub(crate) fn font_menu_label(value: &str) -> String {
    let display = font_display_name(value);
    if let Some(family) = value.strip_prefix("sys:") {
        return if markd_core_font::fonts::system_font_available(family) {
            display.to_string()
        } else {
            format!("{display}（未安装）")
        };
    }
    if markd_core_font::fonts::font_available(display) {
        display.to_string()
    } else {
        format!("{display}（未安装）")
    }
}

/// 选中一个字体：把值写回 `family`，更新最近使用列表，
/// 系统字体则即时用 `ctx.add_font` 动态注册到 egui，保证选中即生效。
pub(crate) fn select_font(
    ctx: &egui::Context,
    family: &mut String,
    recent: &mut Vec<String>,
    value: &str,
) {
    if let Some(sys_family) = value.strip_prefix("sys:") {
        if let Some(bytes) = markd_core_font::fonts::system_font_bytes(sys_family) {
            let data = egui::FontData::from_owned(bytes);
            let insert = egui::FontInsert::new(
                sys_family,
                data,
                vec![egui::InsertFontFamily {
                    family: egui::FontFamily::Name(sys_family.into()),
                    priority: egui::FontPriority::Highest,
                }],
            );
            ctx.add_font(insert);
        }
    }
    *family = value.to_string();
    recent.retain(|f| f != value);
    recent.insert(0, value.to_string());
    recent.truncate(8);
}

/// 字体下拉的最大高度：超过就滚动，避免 32+ 项撑出屏幕无法访问。
const FONT_MENU_MAX_HEIGHT: f32 = 420.0;
/// 分组标题字号：比字体项（约 13pt）大，浅灰色，与字体项明显区分。
const FONT_GROUP_TITLE_SIZE: f32 = 14.0;

/// 画一个字体分组标题：大字号 + 浅灰，下方留白与字体项分隔。
fn font_group_title(ui: &mut egui::Ui, text: &str) {
    let color = ui
        .visuals()
        .widgets
        .noninteractive
        .fg_stroke
        .color
        .gamma_multiply(0.62);
    ui.add(egui::Label::new(
        egui::RichText::new(text)
            .size(FONT_GROUP_TITLE_SIZE)
            .color(color),
    ));
    ui.add_space(3.0);
}

/// 字体下拉的三组内容：最近使用 / 免费商用 / 系统字体，组间横线分隔。
/// 内容放进可滚动区域并限高，浅灰细滚动条；供 Ribbon 与抽屉两处下拉复用。
pub(crate) fn font_dropdown_items(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    family: &mut String,
    recent: &mut Vec<String>,
    width: f32,
) {
    ui.set_width(width);

    ui.scope(|ui| {
        // 滚动条调浅、调细，与之前 Ribbon 滚动条同一观感。
        ui.spacing_mut().scroll.bar_width = 7.0;
        let base = ui.visuals().extreme_bg_color;
        ui.visuals_mut().extreme_bg_color =
            crate::app::dialogs::architecture::lighten_scrollbar_bg(base);

        egui::ScrollArea::vertical()
            .id_salt("font_dropdown_scroll")
            .max_height(FONT_MENU_MAX_HEIGHT)
            .show(ui, |ui| {
                if !recent.is_empty() {
                    font_group_title(ui, "最近使用字体");
                    for value in recent.clone() {
                        let label = font_menu_label(&value);
                        if ui.selectable_value(family, value.clone(), label).clicked() {
                            select_font(ctx, family, recent, &value);
                        }
                    }
                    ui.separator();
                }

                font_group_title(ui, "免费商用字体");
                for name in markd_ui_architecture::ARCH_FONT_NAMES {
                    let label = font_menu_label(name);
                    if ui
                        .selectable_value(family, (*name).to_string(), label)
                        .clicked()
                    {
                        select_font(ctx, family, recent, name);
                    }
                }

                ui.separator();
                font_group_title(ui, "系统字体");
                for sys in markd_core_font::fonts::SYSTEM_FONTS {
                    let value = format!("sys:{}", sys.family);
                    let label = font_menu_label(&value);
                    if ui.selectable_value(family, value.clone(), label).clicked() {
                        select_font(ctx, family, recent, &value);
                    }
                }
            });
    });
}

#[allow(dead_code)]
pub(crate) fn short_font_label(name: &str) -> &'static str {
    match name {
        "思源黑体" => "思源黑",
        "思源宋体" => "思源宋",
        "思源等宽" | "等宽字体" => "等宽",
        "阿里巴巴普惠体" | "阿里普惠体" | "阿里普惠体3" => "阿里",
        "鸿蒙黑体" | "HarmonyOS Sans" => "鸿蒙",
        "MiSans" => "Mi",
        "OPPO Sans" => "OPPO",
        "钉钉进步体" => "进步",
        "抖音美好体" => "美好",
        "未来荧黑" => "荧黑",
        "霞鹜文楷" => "文楷",
        "霞鹜臻楷" => "臻楷",
        "优设标题黑" => "优黑",
        "优设标题圆" => "优圆",
        "站酷快乐体" => "快乐",
        "站酷高端黑" => "高端黑",
        "站酷文艺体" => "文艺",
        "站酷庆科黄油体" => "黄油",
        "站酷小薇LOGO体" => "小薇",
        "得意黑" => "得意",
        "庞门正道标题体" => "庞门",
        "仓耳渔阳体" => "渔阳",
        "荆南麦圆体" => "麦圆",
        "阿里妈妈东方大楷" => "东楷",
        "更纱黑体" => "更纱",
        "一点明体" => "一点",
        "汇文明朝体" => "汇文",
        "朱雀仿宋" => "朱雀",
        "微软雅黑" | "微软雅黑 UI" => "雅黑",
        "苹方" => "苹方",
        "宋体" => "宋体",
        "黑体" => "黑体",
        "冬青黑体" => "冬青",
        "Arial" => "Arial",
        "Georgia" => "Geo",
        "Times New Roman" => "Times",
        "Courier New" => "Courier",
        _ => "衬线",
    }
}

#[allow(dead_code)]
pub(crate) fn paint_text_style_box(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    icon: TextStyleIcon,
    label: &str,
    active: bool,
    hovered: bool,
    dropdown: bool,
    accent: egui::Color32,
) {
    let visuals = ui.visuals();
    let fg = visuals.widgets.active.fg_stroke.color;
    let bg = if active {
        visuals.selection.bg_fill
    } else if hovered {
        visuals.widgets.hovered.bg_fill
    } else {
        visuals.widgets.inactive.bg_fill
    };
    let stroke = egui::Stroke::new(
        1.0,
        if active {
            fg
        } else {
            visuals.widgets.noninteractive.bg_stroke.color
        },
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, bg);
    painter.rect_stroke(rect, 5.0, stroke, egui::StrokeKind::Inside);

    let icon_rect = egui::Rect::from_min_size(
        rect.min + egui::vec2(5.0, 2.0),
        egui::vec2(rect.width() - 10.0, RIBBON_ICON_H - 4.0),
    );
    let s = icon_rect.width() / 24.0;
    let ip = |x: f32, y: f32| egui::pos2(icon_rect.left() + x * s, icon_rect.top() + y * s);
    let istroke = egui::Stroke::new(1.8 * s / 1.6, fg);
    let istroke_thin = egui::Stroke::new(1.4 * s / 1.6, fg);
    let iseg = |x1: f32, y1: f32, x2: f32, y2: f32, st: egui::Stroke| {
        painter.line_segment([ip(x1, y1), ip(x2, y2)], st);
    };
    let ipath = |pts: &[(f32, f32)], st: egui::Stroke| {
        for pair in pts.windows(2) {
            painter.line_segment([ip(pair[0].0, pair[0].1), ip(pair[1].0, pair[1].1)], st);
        }
    };
    match icon {
        TextStyleIcon::Font => {
            iseg(7.0, 20.0, 7.0, 8.0, istroke);
            ipath(
                &[
                    (7.0, 8.0),
                    (9.0, 5.0),
                    (13.0, 4.0),
                    (17.0, 5.0),
                    (17.0, 8.0),
                ],
                istroke,
            );
            iseg(7.0, 13.0, 17.0, 13.0, istroke);
        }
        TextStyleIcon::Size => {
            ipath(&[(3.0, 7.0), (3.0, 5.0), (16.0, 5.0), (16.0, 7.0)], istroke);
            iseg(10.0, 5.0, 10.0, 19.0, istroke);
            iseg(8.0, 19.0, 12.0, 19.0, istroke);
            ipath(
                &[(15.0, 14.0), (15.0, 13.0), (21.0, 13.0), (21.0, 14.0)],
                istroke,
            );
            iseg(18.0, 13.0, 18.0, 20.0, istroke);
            iseg(17.0, 20.0, 19.0, 20.0, istroke);
        }
        TextStyleIcon::Bold => {
            ipath(
                &[
                    (7.0, 5.0),
                    (13.0, 5.0),
                    (16.0, 7.0),
                    (16.0, 10.0),
                    (13.0, 12.0),
                    (7.0, 12.0),
                    (7.0, 5.0),
                ],
                istroke,
            );
            ipath(
                &[
                    (13.0, 12.0),
                    (16.0, 13.0),
                    (17.0, 16.0),
                    (14.0, 19.0),
                    (7.0, 19.0),
                    (7.0, 12.0),
                ],
                istroke,
            );
        }
        TextStyleIcon::Italic => {
            iseg(11.0, 5.0, 17.0, 5.0, istroke);
            iseg(7.0, 19.0, 13.0, 19.0, istroke);
            iseg(14.0, 5.0, 10.0, 19.0, istroke);
        }
        TextStyleIcon::Underline => {
            ipath(
                &[
                    (7.0, 5.0),
                    (7.0, 10.0),
                    (9.0, 14.0),
                    (12.0, 15.0),
                    (15.0, 14.0),
                    (17.0, 10.0),
                    (17.0, 5.0),
                ],
                istroke,
            );
            iseg(5.0, 19.0, 19.0, 19.0, istroke);
        }
        TextStyleIcon::Strikethrough => {
            iseg(5.0, 12.0, 19.0, 12.0, istroke);
            ipath(
                &[
                    (16.0, 6.5),
                    (12.0, 5.0),
                    (11.0, 5.0),
                    (7.5, 8.5),
                    (11.0, 12.0),
                    (13.0, 12.0),
                    (16.5, 15.5),
                    (13.0, 19.0),
                    (11.5, 19.0),
                    (7.5, 17.5),
                ],
                istroke,
            );
        }
        TextStyleIcon::Superscript => {
            iseg(5.0, 7.0, 13.0, 17.0, istroke);
            iseg(13.0, 7.0, 5.0, 17.0, istroke);
            ipath(
                &[
                    (17.0, 11.0),
                    (21.0, 11.0),
                    (20.0, 9.0),
                    (17.5, 7.0),
                    (17.0, 7.0),
                    (21.0, 7.0),
                ],
                istroke_thin,
            );
        }
        TextStyleIcon::Subscript => {
            iseg(5.0, 7.0, 13.0, 17.0, istroke);
            iseg(13.0, 7.0, 5.0, 17.0, istroke);
            ipath(
                &[
                    (17.0, 20.0),
                    (21.0, 20.0),
                    (20.0, 18.0),
                    (17.5, 16.0),
                    (17.0, 16.0),
                    (21.0, 16.0),
                ],
                istroke_thin,
            );
        }
        TextStyleIcon::Color => {
            ipath(
                &[
                    (12.0, 21.0),
                    (7.0, 18.0),
                    (4.0, 13.0),
                    (5.0, 7.0),
                    (10.0, 3.0),
                    (17.0, 4.0),
                    (21.0, 9.0),
                    (20.0, 15.0),
                    (17.0, 18.0),
                    (13.0, 18.0),
                ],
                istroke,
            );
            painter.circle_filled(ip(8.0, 11.0), 1.2 * s, accent);
            painter.circle_filled(ip(12.0, 8.0), 1.2 * s, accent);
            painter.circle_filled(ip(17.0, 11.0), 1.2 * s, accent);
        }
        TextStyleIcon::Direction => {
            iseg(5.0, 20.0, 19.0, 20.0, istroke);
            ipath(&[(17.0, 24.0), (19.0, 20.0), (17.0, 18.0)], istroke);
            ipath(
                &[
                    (16.0, 4.0),
                    (10.0, 4.0),
                    (9.5, 6.0),
                    (10.0, 8.0),
                    (14.0, 8.0),
                ],
                istroke,
            );
            iseg(14.0, 15.0, 14.0, 4.0, istroke_thin);
            iseg(10.0, 15.0, 10.0, 4.0, istroke_thin);
        }
        TextStyleIcon::Align => {
            iseg(4.0, 6.0, 20.0, 6.0, istroke);
            iseg(4.0, 12.0, 14.0, 12.0, istroke);
            iseg(4.0, 18.0, 18.0, 18.0, istroke);
        }
        TextStyleIcon::LineHeight => {
            // RemixIcon line-height：左侧上下箭头 + 右侧三条行线。
            iseg(11.0, 5.0, 21.0, 5.0, istroke);
            iseg(9.0, 12.0, 21.0, 12.0, istroke);
            iseg(11.0, 19.0, 21.0, 19.0, istroke);
            ipath(&[(1.0, 7.0), (5.0, 3.0), (9.0, 7.0)], istroke);
            iseg(5.0, 3.0, 5.0, 11.0, istroke);
            ipath(&[(1.0, 17.0), (5.0, 21.0), (9.0, 17.0)], istroke);
            iseg(5.0, 13.0, 5.0, 21.0, istroke);
        }
        TextStyleIcon::Warp => {
            iseg(5.0, 4.0, 15.0, 4.0, istroke);
            iseg(10.0, 4.0, 10.0, 13.0, istroke);
            ipath(
                &[
                    (4.0, 17.0),
                    (6.0, 20.0),
                    (10.0, 21.0),
                    (14.0, 20.0),
                    (17.0, 17.0),
                ],
                istroke_thin,
            );
            ipath(&[(17.0, 17.0), (17.0, 13.0), (13.0, 13.0)], istroke_thin);
        }
        TextStyleIcon::List => {
            for y in [5.0, 12.0, 19.0] {
                painter.circle_stroke(ip(4.5, y), 1.5 * s, istroke_thin);
                iseg(9.0, y, 21.0, y, istroke_thin);
            }
        }
        TextStyleIcon::FontSmaller => {
            painter.text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                "A-",
                egui::FontId::proportional(11.0),
                fg,
            );
        }
        TextStyleIcon::FontLarger => {
            painter.text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                "A+",
                egui::FontId::proportional(11.0),
                fg,
            );
        }
        TextStyleIcon::ClearStyle => {
            painter.text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                "T",
                egui::FontId::proportional(14.0),
                fg,
            );
            iseg(6.0, 19.0, 18.0, 5.0, istroke);
        }
        TextStyleIcon::Highlight => {
            painter.text(
                icon_rect.center() - egui::vec2(0.0, 2.0),
                egui::Align2::CENTER_CENTER,
                "A",
                egui::FontId::proportional(14.0),
                fg,
            );
            painter.rect_filled(
                egui::Rect::from_min_size(ip(4.0, 17.0), egui::vec2(16.0, 4.0)),
                1.0,
                accent,
            );
        }
    }
    let bottom = rect.center_bottom() - egui::vec2(0.0, RIBBON_TEXT_H * 0.5);
    if dropdown {
        painter.text(
            egui::pos2(rect.left() + 8.0, bottom.y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(10.0),
            fg,
        );
        paint_dropdown_caret(&painter, egui::pos2(rect.right() - 9.0, bottom.y), fg);
    } else {
        painter.text(
            egui::pos2(rect.left() + 8.0, bottom.y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(10.0),
            fg,
        );
        if active {
            painter.circle_filled(egui::pos2(rect.right() - 8.0, bottom.y), 2.5, fg);
        }
    }
}

#[allow(dead_code)]
pub(crate) fn style_toggle_button(
    ui: &mut egui::Ui,
    icon: TextStyleIcon,
    label: &str,
    active: bool,
    accent: egui::Color32,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H), egui::Sense::click());
    paint_text_style_box(
        ui,
        rect,
        icon,
        label,
        active,
        response.hovered(),
        false,
        accent,
    );
    response
}

#[allow(dead_code)]
pub(crate) fn style_menu_button<R>(
    ui: &mut egui::Ui,
    icon: TextStyleIcon,
    label: &str,
    active: bool,
    accent: egui::Color32,
    id_salt: &'static str,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, Option<egui::InnerResponse<R>>) {
    let (response, inner) = ui
        .push_id(id_salt, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("")
                    .min_size(egui::vec2(RIBBON_BOX_W, RIBBON_BOX_H))
                    .frame(false),
            )
            .ui(ui, content)
        })
        .inner;
    paint_text_style_box(
        ui,
        response.rect,
        icon,
        label,
        active,
        response.hovered(),
        true,
        accent,
    );
    (response, inner)
}

pub(crate) fn draw_mini_style_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: TextStyleIcon,
    color: egui::Color32,
    accent: egui::Color32,
) {
    let s = rect.width() / 16.0;
    let font = |text: &str, size: f32| {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(size * s),
            color,
        );
    };
    let line = |x1: f32, y1: f32, x2: f32, y2: f32| {
        painter.line_segment(
            [
                egui::pos2(rect.left() + x1 * s, rect.top() + y1 * s),
                egui::pos2(rect.left() + x2 * s, rect.top() + y2 * s),
            ],
            egui::Stroke::new(1.2 * s, color),
        );
    };
    match icon {
        TextStyleIcon::Bold => font("B", 13.0),
        TextStyleIcon::Italic => font("I", 13.0),
        TextStyleIcon::Underline => {
            font("U", 12.0);
            line(3.0, 14.0, 13.0, 14.0);
        }
        TextStyleIcon::Strikethrough => {
            font("S", 12.0);
            line(3.0, 8.0, 13.0, 8.0);
        }
        TextStyleIcon::Superscript => font("x²", 11.0),
        TextStyleIcon::Subscript => font("x₂", 11.0),
        TextStyleIcon::ClearStyle => {
            font("T", 13.0);
            line(3.0, 13.0, 13.0, 3.0);
        }
        TextStyleIcon::Warp => font("T~", 11.0),
        TextStyleIcon::LineHeight => {
            line(2.0, 2.0, 14.0, 2.0);
            line(2.0, 8.0, 14.0, 8.0);
            line(2.0, 14.0, 14.0, 14.0);
        }
        TextStyleIcon::List => {
            for y in [3.0, 8.0, 13.0] {
                painter.circle_filled(
                    egui::pos2(rect.left() + 2.5 * s, rect.top() + y * s),
                    1.0 * s,
                    color,
                );
                line(5.0, y, 14.0, y);
            }
        }
        TextStyleIcon::Color => {
            font("A", 12.0);
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 4.0 * s, rect.bottom() - 3.0 * s),
                    egui::vec2(8.0 * s, 2.0 * s),
                ),
                0.0,
                accent,
            );
        }
        TextStyleIcon::Highlight => {
            font("A", 12.0);
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 2.0 * s, rect.bottom() - 4.0 * s),
                    egui::vec2(12.0 * s, 3.0 * s),
                ),
                0.0,
                accent,
            );
        }
        TextStyleIcon::FontSmaller => font("A-", 11.0),
        TextStyleIcon::FontLarger => font("A+", 11.0),
        _ => font("A", 12.0),
    }
}

pub(crate) fn mini_style_button(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    icon: TextStyleIcon,
    tooltip: &str,
    active: bool,
    accent: egui::Color32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
    let visuals = ui.visuals();
    let bg = if active || response.hovered() || response.clicked() {
        TYPO_TILE_ACTIVE
    } else {
        TYPO_TILE_BG
    };
    let fg = visuals.widgets.active.fg_stroke.color;
    let stroke_color = visuals.widgets.noninteractive.bg_stroke.color;
    let icon_rect = rect.shrink(2.0);
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, bg);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, stroke_color),
        egui::StrokeKind::Inside,
    );
    if icon == TextStyleIcon::Italic {
        cache.paint_ui(
            ui,
            icon_rect,
            "arch:italic",
            icon_rect.width().min(icon_rect.height()),
            fg,
        );
    } else {
        draw_mini_style_icon(&painter, rect.shrink(1.0), icon, fg, accent);
    }
    response.on_hover_text(tooltip)
}

pub(crate) fn color_swatch(ui: &mut egui::Ui, color: egui::Color32, size: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let rgba = color.to_array();
    let opaque = egui::Color32::from_rgb(rgba[0], rgba[1], rgba[2]);
    ui.painter().rect_filled(rect, 2.0, opaque);
    ui.painter().rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(180)),
        egui::StrokeKind::Inside,
    );
    response.clicked()
}

pub(crate) fn apply_font_color(
    color: &mut egui::Color32,
    recent: &mut Vec<egui::Color32>,
    picked: egui::Color32,
) {
    let rgba = picked.to_array();
    *color = egui::Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], color.a());
    remember_color(recent, *color);
}

pub(crate) fn hsv_color(h: f32, s: f32, v: f32) -> egui::Color32 {
    let h = h.rem_euclid(1.0) * 6.0;
    let sector = h.floor() as i32;
    let f = h - sector as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match sector {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    egui::Color32::from_rgb(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
    )
}

pub(crate) fn font_color_picker(
    ui: &mut egui::Ui,
    color: &mut egui::Color32,
    recent: &mut Vec<egui::Color32>,
) {
    if recent.is_empty() {
        recent.extend([
            egui::Color32::from_rgb(0xF4, 0x43, 0x36),
            egui::Color32::from_rgb(0x8A, 0x4B, 0xC8),
            egui::Color32::from_rgb(0x2F, 0x5C, 0xD9),
            egui::Color32::from_rgb(0x27, 0xB6, 0xD6),
            egui::Color32::from_rgb(0xA8, 0xE0, 0xE8),
        ]);
    }
    ui.set_width(244.0);
    ui.horizontal(|ui| {
        ui.strong("字体颜色");
        ui.add_space(4.0);
        let _ = ui.button("⌖").on_hover_text("固定颜色面板");
    });
    ui.separator();

    ui.label("最近使用颜色");
    ui.horizontal(|ui| {
        for swatch in recent.clone() {
            if color_swatch(ui, swatch, 20.0) {
                apply_font_color(color, recent, swatch);
            }
        }
    });

    ui.separator();
    ui.label("常用色板");
    for row in 0..6 {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            for col in 0..12 {
                let swatch = if row == 0 {
                    let gray = 255 - col as u8 * 21;
                    egui::Color32::from_rgb(gray, gray, gray)
                } else {
                    let h = col as f32 / 12.0;
                    let s = match row {
                        1 => 0.30,
                        2 => 0.55,
                        3 => 0.80,
                        4 => 1.0,
                        _ => 1.0,
                    };
                    let v = if row == 5 { 0.72 } else { 1.0 };
                    hsv_color(h, s, v)
                };
                if color_swatch(ui, swatch, 15.0) {
                    apply_font_color(color, recent, swatch);
                }
            }
        });
    }

    ui.separator();
    ui.label("标准颜色");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
        for swatch in [
            egui::Color32::from_rgb(0xE5, 0x1B, 0x1B),
            egui::Color32::from_rgb(0xF5, 0x6B, 0x00),
            egui::Color32::from_rgb(0xFF, 0xC1, 0x07),
            egui::Color32::from_rgb(0x9C, 0xD0, 0x15),
            egui::Color32::from_rgb(0x1D, 0xC2, 0x6A),
            egui::Color32::from_rgb(0x0D, 0xC1, 0xB5),
            egui::Color32::from_rgb(0x19, 0x76, 0xD2),
            egui::Color32::from_rgb(0x22, 0x3B, 0xA8),
            egui::Color32::from_rgb(0x61, 0x35, 0xB4),
            egui::Color32::from_rgb(0xC2, 0x1D, 0x75),
        ] {
            if color_swatch(ui, swatch, 18.0) {
                apply_font_color(color, recent, swatch);
            }
        }
    });

    ui.separator();
    for label in ["更多颜色", "取色器"] {
        ui.collapsing(label, |ui| {
            ui.spacing_mut().slider_width = 220.0;
            egui::color_picker::color_picker_color32(
                ui,
                color,
                egui::color_picker::Alpha::OnlyBlend,
            );
            remember_color(recent, *color);
        });
    }

    ui.separator();
    ui.horizontal(|ui| {
        ui.label("透明度");
        let mut alpha = color.a();
        ui.add(egui::Slider::new(&mut alpha, 0..=255));
        ui.add(egui::DragValue::new(&mut alpha).speed(1.0));
        let rgba = color.to_array();
        *color = egui::Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], alpha);
    });
}

pub(crate) fn mini_font_color_button<R>(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    id: &'static str,
    color: egui::Color32,
    size: egui::Vec2,
    tint: egui::Color32,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, Option<egui::InnerResponse<R>>) {
    let (response, inner) = ui
        .push_id(id, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .ui(ui, content)
        })
        .inner;
    let rect = response.rect;
    let split = rect.left() + rect.width() * 0.72;
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(split, rect.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(split, rect.top()), rect.max);
    let right_bg = if response.hovered() || response.clicked() {
        TYPO_ALIGN_ACTIVE
    } else {
        TYPO_FAMILY_BG
    };
    let painter = ui.painter();
    painter.rect_filled(left, 3.0, TYPO_FAMILY_BG);
    painter.rect_filled(right, 3.0, right_bg);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(210)),
        egui::StrokeKind::Inside,
    );
    let glyph_bar = left.shrink(3.0);
    painter.text(
        egui::pos2(glyph_bar.center().x, rect.top() + 8.0),
        egui::Align2::CENTER_CENTER,
        "A",
        egui::FontId::proportional(13.0),
        tint,
    );
    painter.line_segment(
        [
            egui::pos2(glyph_bar.left(), rect.top() + 16.0),
            egui::pos2(glyph_bar.right(), rect.top() + 16.0),
        ],
        egui::Stroke::new(3.0, color),
    );
    let caret = 10.0;
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(right.center(), egui::vec2(caret, caret)),
        "arch:arrow-down-s-line",
        caret,
        tint,
    );
    (response.on_hover_text("字体颜色"), inner)
}

pub(crate) fn mini_split_icon_menu_button<R>(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    id: &'static str,
    icon_key: &'static str,
    tooltip: &str,
    size: egui::Vec2,
    tint: egui::Color32,
    left_bg: egui::Color32,
    active_bg: egui::Color32,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, Option<egui::InnerResponse<R>>) {
    let (response, inner) = ui
        .push_id(id, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .ui(ui, content)
        })
        .inner;
    let rect = response.rect;
    let split = rect.left() + rect.width() * 0.72;
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(split, rect.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(split, rect.top()), rect.max);
    let right_bg = if response.hovered() || response.clicked() {
        active_bg
    } else {
        TYPO_TILE_BG
    };
    let painter = ui.painter();
    painter.rect_filled(left, 3.0, left_bg);
    painter.rect_filled(right, 3.0, right_bg);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(210)),
        egui::StrokeKind::Inside,
    );
    let icon = (size.y * 0.72).min(17.0);
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(
            egui::pos2(left.left() + left.width() * 0.5, rect.center().y),
            egui::vec2(icon, icon),
        ),
        icon_key,
        icon,
        tint,
    );
    let caret = 10.0;
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(right.center(), egui::vec2(caret, caret)),
        "arch:arrow-down-s-line",
        caret,
        tint,
    );
    (response.on_hover_text(tooltip), inner)
}

pub(crate) fn mini_split_menu_button<R>(
    ui: &mut egui::Ui,
    cache: &mut markd_ui_icons::icons::IconCache,
    id: &'static str,
    label: &str,
    tooltip: &'static str,
    size: egui::Vec2,
    label_color: egui::Color32,
    left_bg: egui::Color32,
    label_font_size: f32,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, Option<egui::InnerResponse<R>>) {
    let (response, inner) = ui
        .push_id(id, |ui| {
            egui::containers::menu::MenuButton::from_button(
                egui::Button::new("").min_size(size).frame(false),
            )
            .ui(ui, content)
        })
        .inner;
    let rect = response.rect;
    let split = rect.left() + rect.width() * 0.7;
    let left = egui::Rect::from_min_max(rect.min, egui::pos2(split, rect.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(split, rect.top()), rect.max);
    let right_bg = if response.hovered() || response.clicked() {
        TYPO_TILE_ACTIVE
    } else {
        TYPO_TILE_BG
    };
    let painter = ui.painter();
    painter.rect_filled(left, 3.0, left_bg);
    painter.rect_filled(right, 3.0, right_bg);
    painter.rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(210)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        egui::pos2(left.left() + 6.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(label_font_size),
        label_color,
    );
    let caret = 10.0;
    cache.paint_ui(
        ui,
        egui::Rect::from_center_size(right.center(), egui::vec2(caret, caret)),
        "arch:arrow-down-s-line",
        caret,
        label_color,
    );
    (response.on_hover_text(tooltip), inner)
}
