//! 首页「Markd 云盘」整页（设计文档 7.1）。
//!
//! 视觉语言与首页其它云文件页 / 设置页保持一致：自绘圆角按钮、彩色文件图标、
//! 卡片式列表与状态胶囊；单击文件 = 秒开（走 `CloudUiState::open_file`），不弹下载框。

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, Pos2, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use markd_core_cloud::WorkspaceState;
use markd_core_cloud::model::{CloudFileMeta, OFFICIAL_PROVIDER_ID};
use markd_core_cloud::worker::UploadConflictPolicy;
use markd_core_theme::theme::Theme;
use markd_ui_icons::icons::IconCache;

use crate::state::{
    CloudUiState, DeleteDialog, DragEntry, ExportFormat, ItemMenuState, TagDialog, TransferMode,
    split_name_ext,
};

/// 页面里产生、需要主应用处理的动作。
#[derive(Clone, Debug)]
pub enum CloudPageAction {
    /// 打开设置窗口的「云盘」页（管理云盘提供方）。
    ManageProviders,
    /// 官方云盘「去登录」（主应用打开账号登录弹窗）。
    LoginOfficial,
    /// 云盘页打开了某个文件（主应用切换首页为编辑器）。
    None,
}

// ---------------------------------------------------------------------------
// 配色与基础绘制辅助
// ---------------------------------------------------------------------------

const GREEN: Color32 = Color32::from_rgb(22, 163, 74);
const RED: Color32 = Color32::from_rgb(209, 73, 73);

fn is_dark(theme: &Theme) -> bool {
    theme.kind.is_dark()
}

/// 上传文件时的文件选择框：官方云盘只允许挑 Markdown 文件；
/// 自定义云盘不加过滤，任意格式都能选（兼容数据备份等文件）。
fn pick_upload_files(state: &CloudUiState) -> Option<Vec<std::path::PathBuf>> {
    let dialog = rfd::FileDialog::new();
    let dialog = if state.is_official_active() {
        dialog.add_filter("Markdown", &["md", "markdown"])
    } else {
        dialog
    };
    dialog.pick_files()
}

/// 两个颜色按比例混合（t=0 → a，t=1 → b）。
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// 取颜色并指定透明度（叠在页面底色上形成浅色底）。
fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// 页面内卡片 / 输入框的底色（比 bg 略沉一档，深浅主题都成立）。
fn surface(theme: &Theme) -> Color32 {
    if is_dark(theme) {
        theme.panel
    } else {
        Color32::WHITE
    }
}

/// 悬停底色。
fn hover_bg(theme: &Theme) -> Color32 {
    if is_dark(theme) {
        Color32::from_rgba_unmultiplied(255, 255, 255, 18)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 11)
    }
}

/// 细分隔线颜色。
fn hairline(theme: &Theme) -> Color32 {
    if is_dark(theme) {
        theme.border
    } else {
        theme.table_line
    }
}

fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.1} MB", b / KB / KB)
    } else {
        format!("{:.2} GB", b / KB / KB / KB)
    }
}

fn fmt_time(ms: i64) -> String {
    use chrono::TimeZone;
    if ms <= 0 {
        return "—".to_string();
    }
    let dt = chrono::Local.timestamp_millis_opt(ms).single();
    match dt {
        Some(d) => d.format("%Y-%m-%d %H:%M").to_string(),
        None => "—".to_string(),
    }
}

/// 单行省略文本布局（超宽以 … 结尾，不换行）。
fn ellipsis_galley(
    ui: &Ui,
    text: &str,
    size: f32,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(
        text.to_string(),
        TextFormat {
            font_id: FontId::proportional(size),
            color,
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width: max_w.max(24.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

// ---------------------------------------------------------------------------
// 自绘按钮 / 输入框
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnStyle {
    /// 主操作：主题强调色实底。
    Primary,
    /// 次操作：描边 + 页面底色。
    Secondary,
    /// 列表行内的轻量文字按钮。
    Ghost,
    /// 行内删除（悬停泛红）。
    GhostDanger,
    /// 确认删除的浅红底按钮。
    DangerSoft,
}

/// 统一的自绘按钮：返回 Response（已带手型光标）。
fn btn(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    icon: Option<&str>,
    label: &str,
    style: BtnStyle,
    height: f32,
) -> Response {
    let enabled = ui.is_enabled();
    let small = height <= 28.0;
    let font = FontId::proportional(if small { 12.5 } else { 13.5 });
    let pad_x = if small { 8.0 } else { 14.0 };
    let icon_w = if icon.is_some() { 14.0 } else { 0.0 };
    let gap = if icon.is_some() { 5.0 } else { 0.0 };
    // 用占位色排版：真正颜色由后面 `painter.galley(..., fg)` 的 fallback 决定，
    // 否则写死白色会让浅色主题下次按钮（描边款）的白字融进白底看不见。
    let text_galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), font.clone(), Color32::PLACEHOLDER);
    let w = (text_galley.size().x + pad_x * 2.0 + icon_w + gap).max(height);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, height),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();

    let (fill, stroke, fg) = match style {
        BtnStyle::Primary => {
            let base = if down {
                mix(theme.accent, Color32::BLACK, 0.14)
            } else if hovered {
                mix(theme.accent, Color32::WHITE, 0.16)
            } else {
                theme.accent
            };
            (base, Stroke::NONE, Color32::WHITE)
        }
        BtnStyle::Secondary => {
            let base = if down {
                mix(surface(theme), theme.text, 0.14)
            } else if hovered {
                mix(surface(theme), theme.text, 0.07)
            } else {
                surface(theme)
            };
            (base, Stroke::new(1.0, theme.border), theme.text)
        }
        BtnStyle::Ghost => {
            let base = if down {
                mix(Color32::TRANSPARENT, theme.text, 0.14)
            } else if hovered {
                hover_bg(theme)
            } else {
                Color32::TRANSPARENT
            };
            (
                base,
                Stroke::NONE,
                if hovered {
                    theme.text
                } else {
                    mix(theme.dim, theme.text, 0.35)
                },
            )
        }
        BtnStyle::GhostDanger => {
            let base = if hovered {
                alpha(RED, if is_dark(theme) { 40 } else { 26 })
            } else {
                Color32::TRANSPARENT
            };
            (
                base,
                Stroke::NONE,
                if hovered {
                    RED
                } else {
                    mix(theme.dim, theme.text, 0.35)
                },
            )
        }
        BtnStyle::DangerSoft => {
            let base = alpha(RED, if hovered { 44 } else { 28 });
            (base, Stroke::NONE, RED)
        }
    };
    let (fill, fg) = if enabled {
        (fill, fg)
    } else {
        (fill.gamma_multiply(0.6), fg.gamma_multiply(0.45))
    };

    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(if small { 6 } else { 8 });
        let painter = ui.painter().clone();
        if fill.a() > 0 {
            painter.rect_filled(rect, radius, fill);
        }
        if stroke != Stroke::NONE {
            let s = if enabled {
                stroke
            } else {
                Stroke::new(stroke.width, stroke.color.gamma_multiply(0.5))
            };
            painter.rect_stroke(rect, radius, s, StrokeKind::Inside);
        }
        let content_w = text_galley.size().x + icon_w + gap;
        let start_x = rect.center().x - content_w * 0.5;
        if let Some(key) = icon {
            let icon_rect = Rect::from_center_size(
                pos2(start_x + icon_w * 0.5, rect.center().y),
                vec2(14.0, 14.0),
            );
            icons.paint_ui(ui, icon_rect, key, 14.0, fg);
        }
        painter.galley(
            pos2(
                start_x + icon_w + gap,
                rect.center().y - text_galley.size().y * 0.5,
            ),
            text_galley,
            fg,
        );
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// 自绘刷新图标：一段约 280° 的圆弧 + 顺时针箭头，`rotation` 控制旋转角度。
fn paint_refresh_icon(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    rotation: f32,
    color: Color32,
) {
    let stroke = Stroke::new(1.6, color);
    let start = -std::f32::consts::FRAC_PI_2 + rotation;
    let sweep = std::f32::consts::TAU * 0.78;
    let steps = 30usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = start + sweep * i as f32 / steps as f32;
        pts.push(pos2(
            center.x + a.cos() * radius,
            center.y + a.sin() * radius,
        ));
    }
    let end = *pts.last().unwrap();
    let a = start + sweep;
    let tangent = vec2(-a.sin(), a.cos());
    let normal = vec2(-tangent.y, tangent.x);
    let tip = end + tangent * 1.0;
    let base = end - tangent * 3.4;
    painter.line_segment([tip, base + normal * 3.1], stroke);
    painter.line_segment([tip, base - normal * 3.1], stroke);
    painter.add(egui::Shape::line(pts, stroke));
}

/// 顶部「云功能设置」左侧的紧凑刷新按钮：点击触发刷新并旋转图标。
fn refresh_icon_button(ui: &mut Ui, theme: &Theme, spin: Option<f32>) -> Response {
    let size = 32.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hovered = resp.hovered();
    let down = resp.is_pointer_button_down_on();
    let fill = if down {
        mix(surface(theme), theme.text, 0.14)
    } else if hovered {
        mix(surface(theme), theme.text, 0.07)
    } else {
        surface(theme)
    };
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().clone();
        painter.rect_filled(rect, CornerRadius::same(8), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, theme.border),
            StrokeKind::Inside,
        );
        // ease-out cubic：点击瞬间快速转起，尾部缓停，整圈 360°。
        let rotation = spin
            .map(|p| {
                let e = 1.0 - (1.0 - p).powi(3);
                e * std::f32::consts::TAU
            })
            .unwrap_or(0.0);
        paint_refresh_icon(&painter, rect.center(), 6.6, rotation, theme.text);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("刷新当前目录文件")
}

/// 带圆角边框的单行输入框（文字垂直居中）。
fn input_field(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut String,
    hint: &str,
    width: f32,
    height: f32,
    leading_icon: Option<&str>,
    icons: &mut IconCache,
) -> Response {
    let (rect, outer) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let text_rect = if let Some(key) = leading_icon {
        let icon_rect =
            Rect::from_center_size(pos2(rect.left() + 17.0, rect.center().y), vec2(14.0, 14.0));
        if key == "search" {
            // 放大镜：圆 + 斜柄
            let c = pos2(icon_rect.center().x - 1.5, icon_rect.center().y - 1.5);
            let stroke = Stroke::new(1.5, theme.dim);
            ui.painter().circle_stroke(c, 5.0, stroke);
            ui.painter().line_segment(
                [pos2(c.x + 3.6, c.y + 3.6), pos2(c.x + 7.2, c.y + 7.2)],
                stroke,
            );
        } else {
            icons.paint_ui(ui, icon_rect, key, 14.0, theme.dim);
        }
        Rect::from_min_max(pos2(rect.left() + 30.0, rect.top()), rect.right_bottom())
    } else {
        rect
    };
    let inner_rect = Rect::from_min_max(
        pos2(text_rect.left() + 2.0, text_rect.top() + 1.0),
        pos2(text_rect.right() - 10.0, text_rect.bottom() - 1.0),
    );
    // 先画底与描边，再让子 Ui 画文字（反过来的话底色会盖住输入内容）。
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), surface(theme));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.style_mut().visuals.weak_text_color = Some(theme.dim);
    let resp = child.add(
        egui::TextEdit::singleline(value)
            .frame(egui::Frame::NONE)
            .margin(Margin::same(0))
            .font(FontId::proportional(13.0))
            .text_color(theme.text)
            .min_size(vec2(inner_rect.width(), inner_rect.height()))
            .align(Align2::LEFT_CENTER)
            .desired_width(f32::INFINITY)
            .hint_text(RichText::new(hint).size(13.0).color(theme.dim)),
    );
    let focused = resp.has_focus();
    let border = if focused {
        theme.accent
    } else if outer.hovered() {
        mix(theme.border, theme.text, 0.25)
    } else {
        theme.border
    };
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    if outer.clicked() {
        resp.request_focus();
    }
    resp
}

/// 面包屑里的可点击文字（当前项不可点，颜色加重）。
fn crumb(ui: &mut Ui, theme: &Theme, label: &str, current: bool) -> Response {
    let font = FontId::proportional(13.5);
    let color = if current { theme.text } else { theme.accent };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(galley.size().x + 16.0, 26.0),
        if current {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    if !current && resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            alpha(theme.accent, if is_dark(theme) { 40 } else { 22 }),
        );
    }
    ui.painter().galley(
        pos2(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    if current {
        resp
    } else {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    }
}

fn chevron(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 26.0), Sense::hover());
    let c = rect.center();
    let stroke = Stroke::new(1.3, theme.dim.gamma_multiply(0.8));
    ui.painter()
        .line_segment([pos2(c.x - 2.2, c.y - 4.2), pos2(c.x + 2.2, c.y)], stroke);
    ui.painter()
        .line_segment([pos2(c.x + 2.2, c.y), pos2(c.x - 2.2, c.y + 4.2)], stroke);
}

/// 圆角提示条（错误 / 警告）。
fn banner(ui: &mut Ui, theme: &Theme, color: Color32, text: &str, dismiss: Option<&mut bool>) {
    let fill = alpha(color, if is_dark(theme) { 38 } else { 20 });
    let stroke = alpha(color, if is_dark(theme) { 110 } else { 70 });
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(10.0)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 2.0).max(0.0));
            ui.horizontal(|ui| {
                // 左侧小圆点
                let (dot, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.5, color);
                ui.add_space(2.0);
                let fg = if is_dark(theme) {
                    mix(color, Color32::WHITE, 0.45)
                } else {
                    color
                };
                ui.add(egui::Label::new(RichText::new(text).size(13.0).color(fg)).wrap());
                if let Some(flag) = dismiss {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Label::new(RichText::new("×").size(15.0).color(fg))
                                    .sense(Sense::click()),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("关闭")
                            .clicked()
                        {
                            *flag = true;
                        }
                    });
                }
            });
        });
}

// ---------------------------------------------------------------------------
// 页面入口
// ---------------------------------------------------------------------------

/// 首页右侧的 Markd 云盘整页。
pub fn cloud_page(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) -> Vec<CloudPageAction> {
    let mut actions = Vec::new();
    egui::Frame::new()
        .inner_margin(Margin {
            left: 24,
            right: 24,
            top: 16,
            bottom: 16,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            header_bar(ui, theme, icons, state, &mut actions);
            ui.add_space(12.0);

            if state.is_read_only_view() {
                let primary_name = state.provider_label(state.primary_id());
                let mut msg = format!(
                    "当前查看的是备份云盘「{}」（只读镜像，自动接收主云盘的同步）；如需新增 / 上传 / 重命名 / 删除，请先切回主云盘「{}」",
                    state.active_name(),
                    primary_name
                );
                if let Some(e) = state.backup_error(state.active_id()) {
                    msg.push_str(&format!("。最近一次同步错误：{e}"));
                }
                let mut dismiss = false;
                banner(ui, theme, Color32::from_rgb(217, 119, 6), &msg, Some(&mut dismiss));
                ui.add_space(8.0);
            }

            if let Some(err) = state.last_error.clone() {
                let mut dismiss = false;
                banner(ui, theme, RED, &err, Some(&mut dismiss));
                if dismiss {
                    state.last_error = None;
                }
                ui.add_space(8.0);
            }
            if let Some(notice) = state.last_notice.clone() {
                if !notice.is_empty() {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        icons.paint_ui(ui, rect.shrink(2.0), "arch:clipboard-line", 13.0, GREEN);
                        ui.add_space(2.0);
                        ui.label(RichText::new(&notice).size(12.5).color(theme.dim));
                    });
                    ui.add_space(8.0);
                }
            }

            // ---- 未登录（官方云盘）----
            if state.is_official_active() && state.official.is_none() {
                hero_card(
                    ui,
                    theme,
                    icons,
                    "登录 Markd 账号",
                    "登录后，文档可同步到云端并在多台设备间秒开。\n也可以先添加自己的云盘（NAS / 云服务器 / S3 兼容存储）。",
                    |ui, theme, icons| {
                        if btn(ui, theme, icons, Some("arch:cloud"), "立即登录 / 注册", BtnStyle::Primary, 34.0).clicked() {
                            actions.push(CloudPageAction::LoginOfficial);
                        }
                        if btn(ui, theme, icons, Some("arch:settings-3-line"), "管理云盘", BtnStyle::Secondary, 34.0)
                            .clicked()
                        {
                            actions.push(CloudPageAction::ManageProviders);
                        }
                    },
                );
                return;
            }

            // ---- 用户云目录尚未初始化 ----
            let ws = state.workspace.get(state.active_id()).cloned();
            let not_ready = matches!(ws, None | Some(WorkspaceState::NotInitialized))
                || (state.is_official_active() && ws.is_none());
            if not_ready && state.is_read_only_view() {
                // 备份云盘由后台在主云盘首次复制时自动初始化，这里只读等待，不允许改配置。
                hero_card(
                    ui,
                    theme,
                    icons,
                    "备份云盘正在等待镜像初始化",
                    "不需要手动初始化：当主云盘上传 / 新增文件时，Markd 会自动在备份云盘创建用户云目录并同步数据。",
                    |ui, theme, icons| {
                        if btn(ui, theme, icons, Some("arch:cloud"), "刷新状态", BtnStyle::Secondary, 34.0).clicked() {
                            state.refresh();
                        }
                    },
                );
                return;
            }
            if not_ready && !state.is_official_active() {
                let title = format!("「{}」还没有初始化用户云目录", state.active_name());
                let dir_hint = cloud_dir_hint(state);
                hero_card(
                    ui,
                    theme,
                    icons,
                    &title,
                    "初始化后会在你的云盘存储里创建专属目录（notes / assets / .markd），之后所有上传下载都在这里进行。",
                    |ui, theme, icons| {
                        let label = if state.initializing { "正在初始化…" } else { "初始化用户云目录" };
                        ui.add_enabled_ui(!state.initializing, |ui| {
                            if btn(ui, theme, icons, Some("arch:cloud"), label, BtnStyle::Primary, 34.0).clicked() {
                                state.init_workspace();
                            }
                        });
                    },
                );
                if !dir_hint.is_empty() {
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(format!("位置：{dir_hint}")).size(12.0).color(theme.dim));
                    });
                }
                return;
            }
            if let Some(WorkspaceState::OccupiedByOther { existing_account }) = &ws {
                banner(
                    ui,
                    theme,
                    RED,
                    &format!("这个云目录已被账号 {existing_account} 占用，请更换用户目录名后重新初始化。"),
                    None,
                );
                return;
            }

            state.ensure_folder_tree_loaded();
            if ui.available_width() >= 920.0 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    folder_sidebar(ui, theme, icons, state);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        path_bar(ui, theme, state);
                        ui.add_space(4.0);
                        list_area(ui, theme, icons, state);
                    });
                });
            } else {
                path_bar(ui, theme, state);
                ui.add_space(4.0);
                list_area(ui, theme, icons, state);
            }
        });
    cloud_dialogs(ui.ctx(), theme, icons, state);
    if state.folder_panel_open {
        cloud_settings_window(ui.ctx(), theme, icons, state);
    }
    actions
}

/// 居中大卡片（未登录 / 未初始化引导）。
fn hero_card(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    title: &str,
    desc: &str,
    buttons: impl FnOnce(&mut Ui, &Theme, &mut IconCache),
) {
    let avail_w = ui.available_width();
    let card_w = (avail_w - 32.0).clamp(380.0, 520.0);
    let pad = ((avail_w - card_w) * 0.5).max(0.0);
    ui.add_space(36.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        egui::Frame::new()
            .fill(surface(theme))
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(16.0)
            .inner_margin(Margin {
                left: 28,
                right: 28,
                top: 28,
                bottom: 26,
            })
            .show(ui, |ui| {
                ui.set_width(card_w - 56.0);
                ui.vertical_centered(|ui| {
                    let (chip, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                    ui.painter().rect_filled(
                        chip,
                        CornerRadius::same(14),
                        alpha(theme.accent, if is_dark(theme) { 46 } else { 24 }),
                    );
                    icons.paint_ui(ui, chip.shrink(14.0), "arch:cloud", 24.0, theme.accent);
                    ui.add_space(12.0);
                    ui.label(RichText::new(title).size(18.0).strong().color(theme.text));
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(RichText::new(desc).size(13.0).color(theme.dim)).wrap(),
                    );
                    ui.add_space(16.0);
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        buttons(ui, theme, icons);
                    });
                });
            });
    });
}

// ---------------------------------------------------------------------------
// 顶部：当前云盘 + 同步状态 + 操作
// ---------------------------------------------------------------------------

fn header_bar(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
    actions: &mut Vec<CloudPageAction>,
) {
    ui.horizontal(|ui| {
        // 云盘图标徽标
        let (chip, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
        let dark = is_dark(theme);
        ui.painter().rect_filled(
            chip,
            CornerRadius::same(10),
            alpha(theme.accent, if dark { 46 } else { 24 }),
        );
        icons.paint_ui(ui, chip.shrink(10.0), "arch:cloud", 20.0, theme.accent);
        ui.add_space(12.0);

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            provider_switcher(ui, theme, state, actions);
            let sub = header_subtitle(theme, state);
            ui.label(RichText::new(sub).size(12.0).color(theme.dim));
        });

        let logged_out = state.is_official_active() && state.official.is_none();
        let read_only = state.is_read_only_view();
        let ready = matches!(
            state.workspace.get(state.active_id()),
            Some(WorkspaceState::Ready(_))
        );
        let can_operate = !logged_out && ready && !read_only;
        let can_refresh = !logged_out && ready;

        // 三个文件操作按钮固定放在「当前云盘」与右侧「云功能设置」之间：
        // 即使尚未登录 / 云盘未就绪也照常显示，点击时提示先登录或初始化，避免按钮整排突然消失。
        ui.add_space(18.0);
        ui.spacing_mut().item_spacing.x = 6.0;
        let not_ready_notice = if let Some(msg) = state.is_read_only_notice() {
            msg
        } else if logged_out {
            "请先登录 Markd 账号后再上传或新建"
        } else {
            "云盘尚未就绪，请先完成初始化"
        };
        if btn(
            ui,
            theme,
            icons,
            Some("arch:upload-fill"),
            "上传文件",
            BtnStyle::Primary,
            26.0,
        )
        .clicked()
        {
            if !can_operate {
                state.last_notice = Some(not_ready_notice.to_string());
            } else if let Some(files) = pick_upload_files(state) {
                state.begin_upload_files(files);
            }
        }
        if btn(
            ui,
            theme,
            icons,
            Some("arch:folder-4-line"),
            "上传文件夹",
            BtnStyle::Secondary,
            26.0,
        )
        .clicked()
        {
            if !can_operate {
                state.last_notice = Some(not_ready_notice.to_string());
            } else if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                state.begin_upload_dir(dir);
            }
        }
        if btn(
            ui,
            theme,
            icons,
            Some("ui:add"),
            "新建文件夹",
            BtnStyle::Secondary,
            26.0,
        )
        .clicked()
        {
            if !can_operate {
                state.last_notice = Some(not_ready_notice.to_string());
            } else {
                // 在列表顶部原地插入一行「新建文件夹」：默认名称已全选，直接输入即可覆盖
                state.inline.new_folder = Some("新建文件夹".to_string());
                state.inline.new_folder_fresh = true;
                state.inline.new_file = None;
            }
        }
        ui.spacing_mut().item_spacing.x = 8.0;

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if can_operate {
                let syncing = state.syncing || state.uploading > 0;
                if btn(
                    ui,
                    theme,
                    icons,
                    None,
                    "立即同步",
                    BtnStyle::Secondary,
                    32.0,
                )
                .clicked()
                    && !syncing
                {
                    state.sync_now();
                }
                sync_pill(ui, theme, state);
            }
            // 云功能设置（文档云同步 / 同步文件夹），任何状态下都可打开
            if btn(
                ui,
                theme,
                icons,
                Some("arch:settings-3-line"),
                "云功能设置",
                BtnStyle::Secondary,
                32.0,
            )
            .clicked()
            {
                state.folder_panel_open = !state.folder_panel_open;
                if state.folder_panel_open {
                    state.folder_refresh();
                }
            }
            // 「云功能设置」左侧的刷新按钮：始终显示，点击后重新拉取当前目录并播放旋转 + 列表淡入动效
            let spin = state.refresh_spin_progress();
            if refresh_icon_button(ui, theme, spin).clicked() {
                if !can_refresh {
                    state.last_notice = Some(not_ready_notice.to_string());
                } else {
                    state.last_error = None;
                    state.refresh_with_animation();
                }
            }
            if can_operate {
                ui.spacing_mut().item_spacing.x = 6.0;
                let resp = input_field(
                    ui,
                    theme,
                    &mut state.inline.search,
                    "搜索当前目录",
                    168.0,
                    26.0,
                    Some("search"),
                    icons,
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    state.inline.search.clear();
                }
                if state.uploading > 0 {
                    ui.label(
                        RichText::new(format!("上传中 ×{}", state.uploading))
                            .size(11.5)
                            .color(theme.accent),
                    );
                }
            }
        });
    });
}

fn header_subtitle(theme: &Theme, state: &CloudUiState) -> String {
    let _ = theme;
    let role = if state.is_read_only_view() {
        if state.is_backup_enabled(state.active_id()) {
            "备份云盘 · 只读镜像 · "
        } else {
            "备份云盘 · 只读镜像 · "
        }
    } else {
        "主云盘 · "
    };
    let body = if state.is_official_active() {
        match &state.quota {
            Some(q) => format!(
                "Markd 官方云盘 · 已用 {} / {}",
                human_size(q.bytes_used),
                q.quota_bytes
                    .map(human_size)
                    .unwrap_or_else(|| "不限量".to_string())
            ),
            None => "Markd 官方云盘".to_string(),
        }
    } else {
        let kind = match state
            .providers
            .iter()
            .find(|(c, _)| c.id == state.active_id())
        {
            Some((cfg, _)) => match &cfg.kind {
                markd_core_cloud::ProviderKind::LocalDir { .. } => "本地挂载目录",
                markd_core_cloud::ProviderKind::WebDav { .. } => "WebDAV",
                markd_core_cloud::ProviderKind::S3 { .. } => "S3 兼容存储",
                markd_core_cloud::ProviderKind::Sftp { .. } => "SFTP",
                markd_core_cloud::ProviderKind::Official { .. } => "官方云盘",
            },
            None => "自定义云盘",
        };
        let (prefix, user_dir) = state
            .providers
            .iter()
            .find(|(c, _)| c.id == state.active_id())
            .map(|(c, _)| c.prefix_parts())
            .unwrap_or_default();
        format!("{kind} · 云目录 {prefix}/users/{user_dir}")
    };
    format!("{role}{body}")
}

/// 当前云盘切换：无边框标题 + 弹层选择。
fn provider_switcher(
    ui: &mut Ui,
    theme: &Theme,
    state: &mut CloudUiState,
    actions: &mut Vec<CloudPageAction>,
) {
    let mut options: Vec<(String, String)> = vec![(
        OFFICIAL_PROVIDER_ID.to_string(),
        "Markd 官方云盘".to_string(),
    )];
    for (c, _) in &state.providers {
        options.push((c.id.clone(), c.name.clone()));
    }
    let cur = state.active_id().to_string();
    let cur_name = format!(
        "{} · {}",
        state.active_name(),
        state.provider_role_label(state.active_id())
    );
    ui.scope(|ui| {
        let hover_fill = alpha(theme.accent, 26);
        let v = &mut ui.style_mut().visuals.widgets;
        for w in [&mut v.inactive, &mut v.hovered, &mut v.active, &mut v.open] {
            w.bg_fill = Color32::TRANSPARENT;
            w.weak_bg_fill = Color32::TRANSPARENT;
            w.bg_stroke = Stroke::NONE;
        }
        v.hovered.weak_bg_fill = hover_fill;
        v.active.weak_bg_fill = hover_fill;
        v.open.weak_bg_fill = hover_fill;
        ui.spacing_mut().button_padding = vec2(6.0, 3.0);
        ui.style_mut().spacing.combo_width = 180.0;
        egui::ComboBox::from_id_salt("cloud_active_provider")
            .height(28.0)
            .selected_text(
                RichText::new(cur_name)
                    .size(17.0)
                    .strong()
                    .color(theme.text),
            )
            .show_ui(ui, |ui| {
                ui.set_min_width(200.0);
                for (id, name) in &options {
                    let selected = *id == cur;
                    let role = state.provider_role_label(id);
                    let label = if role == "主" {
                        format!("{name}（主云盘）")
                    } else if role == "备份" {
                        format!("{name}（备份 · 只读）")
                    } else {
                        format!("{name}（未启用备份）")
                    };
                    let text = RichText::new(label).color(if selected {
                        theme.accent
                    } else {
                        theme.text
                    });
                    if ui.selectable_label(selected, text).clicked() && !selected {
                        state.active_pending = Some(id.clone());
                    }
                }
                ui.separator();
                if ui.button("管理云盘…").clicked() {
                    actions.push(CloudPageAction::ManageProviders);
                }
            });
    });
}

/// 同步状态胶囊：淡底 + 圆点 + 文字。
fn sync_pill(ui: &mut Ui, theme: &Theme, state: &CloudUiState) {
    let pending = state.sync_state.pending_uploads + state.sync_state.pending_downloads;
    let (text, color) = if state.syncing || state.uploading > 0 {
        ("正在同步…".to_string(), theme.accent)
    } else if pending > 0 {
        (format!("待同步 {pending}"), theme.accent)
    } else if state.sync_state.offline {
        ("离线".to_string(), theme.dim)
    } else {
        ("已同步".to_string(), GREEN)
    };
    let font = FontId::proportional(12.5);
    let galley = ui.painter().layout_no_wrap(text, font, color);
    let w = galley.size().x + 34.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(13),
        alpha(color, if is_dark(theme) { 40 } else { 24 }),
    );
    ui.painter()
        .circle_filled(pos2(rect.left() + 13.0, rect.center().y), 3.5, color);
    ui.painter().galley(
        pos2(rect.left() + 23.0, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    let _ = resp;
}

// ---------------------------------------------------------------------------
// 工具栏
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 左侧目录树
// ---------------------------------------------------------------------------

/// 左侧目录栏：只列文件夹（根目录 + 全部云端目录），可展开 / 折叠、点击进入；
/// 文件 / 文件夹行拖到某个目录节点上时移动到该目录。
fn folder_sidebar(ui: &mut Ui, theme: &Theme, icons: &mut IconCache, state: &mut CloudUiState) {
    const SIDEBAR_W: f32 = 188.0;
    let card_h = ui.available_height().max(220.0);
    let folders = state.folder_choices.clone();
    let cwd = state.cwd.clone();
    let pointer = ui.ctx().pointer_interact_pos();
    let released = ui.input(|i| i.pointer.any_released());
    let dragging = state.drag_entry.clone();
    let mut enter_target: Option<String> = None;
    let mut toggle_target: Option<String> = None;
    let mut drop_hovered: Option<String> = None;

    egui::Frame::new()
        .fill(surface(theme))
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(12.0)
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_width(SIDEBAR_W);
            ui.set_min_height(card_h - 2.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let (head, _) = ui.allocate_exact_size(vec2(SIDEBAR_W, HEAD_H), Sense::hover());
            ui.painter().text(
                pos2(head.left() + PAD_X, head.center().y),
                Align2::LEFT_CENTER,
                "目录",
                FontId::proportional(12.0),
                theme.dim,
            );
            ui.painter().line_segment(
                [
                    pos2(head.left(), head.bottom()),
                    pos2(head.right(), head.bottom()),
                ],
                Stroke::new(1.0, hairline(theme)),
            );
            let scroll_h = (ui.available_height() - 2.0).max(120.0);
            egui::ScrollArea::vertical()
                .id_salt("cloud_folder_sidebar")
                .auto_shrink([false, false])
                .max_height(scroll_h)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let row_w = ui.available_width();
                    // 根目录固定在最上方
                    let (rrect, rresp) =
                        ui.allocate_exact_size(vec2(row_w, 28.0), Sense::click());
                    let active = cwd.is_empty();
                    let hovered = rresp.contains_pointer();
                    let drop_hot = dragging.is_some()
                        && pointer.is_some_and(|p| rrect.contains(p));
                    if drop_hot {
                        drop_hovered = Some(String::new());
                    }
                    let bg = if active {
                        alpha(theme.accent, if is_dark(theme) { 44 } else { 22 })
                    } else if hovered || drop_hot {
                        hover_bg(theme)
                    } else {
                        Color32::TRANSPARENT
                    };
                    if bg != Color32::TRANSPARENT {
                        ui.painter()
                            .rect_filled(rrect.shrink2(vec2(5.0, 1.0)), CornerRadius::same(7), bg);
                    }
                    let icon_rect = Rect::from_min_size(
                        pos2(rrect.left() + 12.0, rrect.center().y - 8.0),
                        vec2(16.0, 16.0),
                    );
                    icons.paint_ui(
                        ui,
                        icon_rect,
                        "arch:cloud",
                        14.0,
                        if active { theme.accent } else { theme.dim },
                    );
                    ui.painter().text(
                        pos2(rrect.left() + 32.0, rrect.center().y),
                        Align2::LEFT_CENTER,
                        "根目录",
                        FontId::proportional(13.0),
                        if active { theme.accent } else { theme.text },
                    );
                    if rresp.clicked() {
                        enter_target = Some(String::new());
                    }

                    if state.folder_choices_loading && folders.is_empty() {
                        let (lr, _) =
                            ui.allocate_exact_size(vec2(row_w, 30.0), Sense::hover());
                        ui.painter().text(
                            pos2(lr.left() + 16.0, lr.center().y),
                            Align2::LEFT_CENTER,
                            "正在读取目录…",
                            FontId::proportional(12.0),
                            theme.dim,
                        );
                    }

                    for folder in &folders {
                        let depth = folder.matches('/').count();
                        // 任一祖先折叠则不显示
                        let mut hidden = false;
                        let mut prefix = String::new();
                        for (i, seg) in folder.split('/').enumerate() {
                            if i > 0 {
                                prefix.push('/');
                            }
                            prefix.push_str(seg);
                            if prefix != *folder && state.tree_collapsed.contains(&prefix) {
                                hidden = true;
                                break;
                            }
                        }
                        if hidden {
                            continue;
                        }
                        let has_children = folders
                            .iter()
                            .any(|f| f.starts_with(&format!("{folder}/")));
                        let collapsed = state.tree_collapsed.contains(folder);
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(row_w, 28.0), Sense::click());
                        let active = cwd == *folder;
                        let hovered = resp.contains_pointer();
                        let drop_hot = dragging.is_some()
                            && pointer.is_some_and(|p| rect.contains(p));
                        if drop_hot {
                            drop_hovered = Some(folder.clone());
                        }
                        let bg = if active {
                            alpha(theme.accent, if is_dark(theme) { 44 } else { 22 })
                        } else if hovered || drop_hot {
                            hover_bg(theme)
                        } else {
                            Color32::TRANSPARENT
                        };
                        if bg != Color32::TRANSPARENT {
                            ui.painter().rect_filled(
                                rect.shrink2(vec2(5.0, 1.0)),
                                CornerRadius::same(7),
                                bg,
                            );
                        }
                        let indent = 12.0 + depth as f32 * 14.0;
                        let mut arrow_clicked = false;
                        if has_children {
                            let ar = Rect::from_min_size(
                                pos2(rect.left() + indent - 2.0, rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            let aresp = ui.interact(
                                ar,
                                ui.scope_id().with(("cloud_tree_arrow", folder.as_str())),
                                Sense::click(),
                            );
                            let c = ar.center();
                            let stroke = Stroke::new(1.4, theme.dim);
                            if collapsed {
                                ui.painter().line_segment(
                                    [pos2(c.x - 2.0, c.y - 4.0), pos2(c.x + 2.2, c.y)],
                                    stroke,
                                );
                                ui.painter().line_segment(
                                    [pos2(c.x + 2.2, c.y), pos2(c.x - 2.0, c.y + 4.0)],
                                    stroke,
                                );
                            } else {
                                ui.painter().line_segment(
                                    [pos2(c.x - 4.0, c.y - 2.0), pos2(c.x, c.y + 2.2)],
                                    stroke,
                                );
                                ui.painter().line_segment(
                                    [pos2(c.x + 4.0, c.y - 2.0), pos2(c.x, c.y + 2.2)],
                                    stroke,
                                );
                            }
                            if aresp.clicked() {
                                arrow_clicked = true;
                            }
                        }
                        let icon_rect = Rect::from_min_size(
                            pos2(rect.left() + indent + 14.0, rect.center().y - 8.0),
                            vec2(16.0, 16.0),
                        );
                        icons.paint_ui(
                            ui,
                            icon_rect,
                            "arch:folder-4-line",
                            14.0,
                            if active { theme.accent } else { theme.dim },
                        );
                        let name = folder.rsplit('/').next().unwrap_or(folder.as_str());
                        ui.painter().text(
                            pos2(rect.left() + indent + 34.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            name,
                            FontId::proportional(12.5),
                            if active { theme.accent } else { theme.text },
                        );
                        if arrow_clicked {
                            toggle_target = Some(folder.clone());
                        } else if resp.clicked() {
                            enter_target = Some(folder.clone());
                        }
                    }
                    ui.add_space(8.0);
                });
        });

    if let Some(t) = toggle_target {
        if !state.tree_collapsed.remove(&t) {
            state.tree_collapsed.insert(t);
        }
    }
    if let Some(t) = enter_target {
        state.enter_dir(t);
    }
    if released {
        state.drag_hover_target = None;
        if let Some(entry) = state.drag_entry.take() {
            if let Some(dest) = drop_hovered {
                state.move_entry_to_folder(
                    &entry.file_id,
                    &entry.name,
                    entry.is_dir,
                    &entry.rel,
                    &dest,
                );
            }
        }
    } else if dragging.is_some() {
        state.drag_hover_target = drop_hovered;
    }
}

// ---------------------------------------------------------------------------
// 路径面包屑
// ---------------------------------------------------------------------------

fn path_bar(ui: &mut Ui, theme: &Theme, state: &mut CloudUiState) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let root_label = state.active_name();
        let mut target: Option<String> = None;
        if crumb(ui, theme, &root_label, state.cwd.is_empty()).clicked() && !state.cwd.is_empty() {
            target = Some(String::new());
        }
        let cwd = state.cwd.clone();
        let mut acc = String::new();
        for seg in cwd.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            chevron(ui, theme);
            let is_last = acc.len() == cwd.len();
            if crumb(ui, theme, seg, is_last).clicked() && !is_last {
                target = Some(acc.clone());
            }
        }
        let q = state.inline.search.trim().to_lowercase();
        let shown = state
            .files
            .iter()
            .filter(|f| q.is_empty() || f.name.to_lowercase().contains(&q))
            .count();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !state.files.is_empty() {
                let label = if q.is_empty() {
                    format!("共 {shown} 项")
                } else {
                    format!("匹配 {shown} / {} 项", state.files.len())
                };
                ui.label(RichText::new(label).size(12.0).color(theme.dim));
            } else {
                // 目录没有子项时也把右端占住，避免布局抖动
                ui.label(RichText::new("").size(12.0));
            }
        });
        if let Some(t) = target {
            state.enter_dir(t);
        }
    });
}

// ---------------------------------------------------------------------------
// 列表卡片
// ---------------------------------------------------------------------------

const ROW_H: f32 = 42.0;
const HEAD_H: f32 = 34.0;
const PAD_X: f32 = 16.0;
const GAP: f32 = 8.0;
const ACTIONS_W: f32 = 190.0;
const STATUS_W: f32 = 84.0;
const TIME_W: f32 = 134.0;
const SIZE_W: f32 = 72.0;

struct Cols {
    name_w: f32,
    size_x: f32,
    time_x: f32,
    status_x: f32,
    actions_x: f32,
}

fn columns(w: f32) -> Cols {
    let actions_x = w - PAD_X - ACTIONS_W;
    let status_x = actions_x - STATUS_W;
    let time_x = status_x - TIME_W;
    let size_x = time_x - SIZE_W;
    let name_w = (size_x - PAD_X - GAP).max(120.0);
    Cols {
        name_w,
        size_x,
        time_x,
        status_x,
        actions_x,
    }
}

fn list_area(ui: &mut Ui, theme: &Theme, icons: &mut IconCache, state: &mut CloudUiState) {
    let w = ui.available_width().max(320.0);
    let card_h = ui.available_height().max(220.0);
    let cols = columns(w);
    let mut blank_menu_at: Option<Pos2> = None;
    let mut item_menu_at: Option<ItemMenuState> = None;

    egui::Frame::new()
        .fill(surface(theme))
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(12.0)
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_width(w);
            ui.set_min_height(card_h - 2.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // 表头
            let (head_rect, _) = ui.allocate_exact_size(vec2(w, HEAD_H), Sense::hover());
            let head_bg = if is_dark(theme) {
                theme.panel
            } else {
                theme.table_head
            };
            ui.painter().rect_filled(
                head_rect,
                CornerRadius {
                    nw: 11,
                    ne: 11,
                    sw: 0,
                    se: 0,
                },
                head_bg,
            );
            let hfont = FontId::proportional(12.0);
            let hy = head_rect.center().y;
            let hx = head_rect.left();
            ui.painter().text(
                pos2(hx + PAD_X, hy),
                Align2::LEFT_CENTER,
                "名称",
                hfont.clone(),
                theme.dim,
            );
            ui.painter().text(
                pos2(hx + cols.size_x, hy),
                Align2::LEFT_CENTER,
                "大小",
                hfont.clone(),
                theme.dim,
            );
            ui.painter().text(
                pos2(hx + cols.time_x, hy),
                Align2::LEFT_CENTER,
                "修改时间",
                hfont.clone(),
                theme.dim,
            );
            ui.painter().text(
                pos2(hx + cols.status_x, hy),
                Align2::LEFT_CENTER,
                "状态",
                hfont.clone(),
                theme.dim,
            );
            ui.painter().text(
                pos2(hx + cols.actions_x, hy),
                Align2::LEFT_CENTER,
                "操作",
                hfont,
                theme.dim,
            );
            ui.painter().line_segment(
                [
                    pos2(hx, head_rect.bottom()),
                    pos2(hx + w, head_rect.bottom()),
                ],
                Stroke::new(1.0, hairline(theme)),
            );

            let creating = state.inline.new_folder.clone();

            let creating_file = state.inline.new_file.clone();

            // 加载中（正在新建文件夹 / 文件时保留列表区，让新建行立即可见）
            if state.listing
                && state.files.is_empty()
                && creating.is_none()
                && creating_file.is_none()
            {
                let r = empty_box(ui, theme, icons, true, "", "", |_, _, _| {});
                if r.secondary_clicked() {
                    blank_menu_at = r
                        .interact_pointer_pos()
                        .or_else(|| ui.ctx().pointer_latest_pos());
                }
                return;
            }

            let filter = state.inline.search.trim().to_lowercase();
            let files: Vec<CloudFileMeta> = state
                .files
                .iter()
                .filter(|f| filter.is_empty() || f.name.to_lowercase().contains(&filter))
                .cloned()
                .collect();

            if files.is_empty() && creating.is_none() && creating_file.is_none() {
                let (title, desc) = if state.files.is_empty() {
                    (
                        "这个文件夹还是空的",
                        "把本地 Markdown 上传到云盘，或点击下方按钮开始",
                    )
                } else {
                    ("没有匹配的文件", "换个关键字试试，或清空搜索框查看全部")
                };
                let r = empty_box(ui, theme, icons, false, title, desc, |ui, theme, icons| {
                    if state.files.is_empty()
                        && btn(
                            ui,
                            theme,
                            icons,
                            Some("arch:upload-fill"),
                            "上传文件",
                            BtnStyle::Primary,
                            32.0,
                        )
                        .clicked()
                    {
                        if let Some(picked) = pick_upload_files(state) {
                            state.begin_upload_files(picked);
                        }
                    }
                });
                if r.secondary_clicked() {
                    blank_menu_at = r
                        .interact_pointer_pos()
                        .or_else(|| ui.ctx().pointer_latest_pos());
                }
                return;
            }

            let mut open_id: Option<String> = None;
            let mut enter_id: Option<String> = None;
            let mut delete_id: Option<String> = None;
            let mut version_req: Option<(String, i64)> = None;
            let mut shortcut_click: Option<(String, bool, String)> = None;
            let mut shortcut_remove: Option<String> = None;
            let mut drag_drop_folder: Option<String> = None;
            let dragging_entry = state.drag_entry.clone();
            let pointer_released = ui.input(|i| i.pointer.any_released());
            let pointer_pos = ui.ctx().pointer_interact_pos();

            let scroll_h = (ui.available_height() - 2.0).max(120.0);
            let list_opacity = state.list_reveal_opacity();
            egui::ScrollArea::vertical()
                .id_salt("cloud_page_list")
                .auto_shrink([false, false])
                .max_height(scroll_h)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    if list_opacity < 0.999 {
                        ui.set_opacity(list_opacity);
                    }
                    let row_w = ui.available_width();
                    let cols = columns(row_w);
                    // 根目录顶部：「快捷访问」条（右键「添加快捷方式到 → 云盘快捷访问」添加）
                    if state.cwd.is_empty() {
                        let quick: Vec<_> = state
                            .shortcuts
                            .iter()
                            .filter(|s| s.provider_id == state.active_id())
                            .cloned()
                            .collect();
                        if !quick.is_empty() {
                            let (bar, _) =
                                ui.allocate_exact_size(vec2(row_w, 40.0), Sense::hover());
                            let painter = ui.painter();
                            painter.line_segment(
                                [
                                    pos2(bar.left(), bar.bottom()),
                                    pos2(bar.right(), bar.bottom()),
                                ],
                                Stroke::new(1.0, hairline(theme)),
                            );
                            painter.text(
                                pos2(bar.left() + PAD_X, bar.center().y),
                                Align2::LEFT_CENTER,
                                "快捷访问",
                                FontId::proportional(12.0),
                                theme.dim,
                            );
                            let mut x = bar.left() + PAD_X + 62.0;
                            for s in &quick {
                                let galley = painter.layout_no_wrap(
                                    s.name.clone(),
                                    FontId::proportional(12.5),
                                    theme.text,
                                );
                                let cw = galley.size().x + 40.0;
                                if x + cw > bar.right() - 8.0 {
                                    break;
                                }
                                let cr = Rect::from_min_size(
                                    pos2(x, bar.center().y - 12.0),
                                    vec2(cw, 24.0),
                                );
                                let id = egui::Id::unique(("cloud_shortcut", s.file_id.as_str()));
                                let resp = ui.interact(cr, id, Sense::click());
                                let bg = if resp.hovered() {
                                    alpha(theme.accent, if is_dark(theme) { 30 } else { 18 })
                                } else if is_dark(theme) {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 12)
                                } else {
                                    Color32::from_rgb(242, 244, 248)
                                };
                                painter.rect_filled(cr, CornerRadius::same(12), bg);
                                painter.galley(
                                    pos2(cr.left() + 10.0, cr.center().y - galley.size().y * 0.5),
                                    galley,
                                    theme.text,
                                );
                                // 右侧 × 移除（不删除云端文件）
                                let xr = Rect::from_min_size(
                                    pos2(cr.right() - 18.0, cr.center().y - 8.0),
                                    vec2(16.0, 16.0),
                                );
                                let xid =
                                    egui::Id::unique(("cloud_shortcut_x", s.file_id.as_str()));
                                let xresp = ui.interact(xr, xid, Sense::click());
                                let xc = if xresp.hovered() { RED } else { theme.dim };
                                let c = xr.center();
                                painter.line_segment(
                                    [c + vec2(-3.5, -3.0), c + vec2(3.5, 3.0)],
                                    Stroke::new(1.3, xc),
                                );
                                painter.line_segment(
                                    [c + vec2(3.5, -3.0), c + vec2(-3.5, 3.0)],
                                    Stroke::new(1.3, xc),
                                );
                                if xresp.clicked() {
                                    shortcut_remove = Some(s.file_id.clone());
                                } else if resp.clicked() {
                                    shortcut_click =
                                        Some((s.file_id.clone(), s.is_dir, s.rel.clone()));
                                }
                                x += cw + 6.0;
                            }
                        }
                    }
                    // 列表顶部原地插入的「新建文件 / 新建文件夹」行：输入名称 → 回车 / 点「创建」即创建
                    let has_creating = creating.is_some() || creating_file.is_some();
                    if let Some(name) = creating_file.clone() {
                        new_entry_inline_row(ui, theme, icons, state, false, name, row_w, &cols);
                        if !files.is_empty() || creating.is_some() {
                            let sep = Rect::from_min_size(ui.cursor().min, vec2(row_w, 1.0));
                            ui.painter().line_segment(
                                [sep.left_center(), sep.right_center()],
                                Stroke::new(1.0, hairline(theme)),
                            );
                        }
                    }
                    if let Some(name) = creating.clone() {
                        new_entry_inline_row(ui, theme, icons, state, true, name, row_w, &cols);
                        if !files.is_empty() {
                            let sep = Rect::from_min_size(ui.cursor().min, vec2(row_w, 1.0));
                            ui.painter().line_segment(
                                [sep.left_center(), sep.right_center()],
                                Stroke::new(1.0, hairline(theme)),
                            );
                        }
                    }
                    if files.is_empty() && has_creating {
                        // 目录原本为空、正在新建：在新建行下方给一行轻提示
                        let (r, _) = ui.allocate_exact_size(vec2(row_w, 44.0), Sense::hover());
                        ui.painter().text(
                            pos2(r.left() + PAD_X, r.center().y),
                            Align2::LEFT_CENTER,
                            "输入名称后按回车创建，按 Esc 取消",
                            FontId::proportional(12.0),
                            theme.dim,
                        );
                    }
                    let total = files.len();
                    for (idx, f) in files.iter().enumerate() {
                        let is_dir = f.is_dir();
                        let (rect, row_resp) =
                            ui.allocate_exact_size(vec2(row_w, ROW_H), Sense::click_and_drag());
                        if row_resp.drag_started() {
                            state.drag_entry = Some(DragEntry {
                                file_id: f.file_id.clone(),
                                name: f.name.clone(),
                                is_dir,
                                rel: state.rel_in_cwd(&f.name),
                            });
                        }
                        if row_resp.dragged() {
                            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                        }
                        let drop_hot = is_dir
                            && dragging_entry
                                .as_ref()
                                .is_some_and(|d| d.file_id != f.file_id)
                            && pointer_pos.is_some_and(|p| rect.contains(p));
                        if drop_hot {
                            ui.painter().rect_filled(
                                rect.shrink2(vec2(5.0, 1.5)),
                                CornerRadius::same(8),
                                alpha(theme.accent, if is_dark(theme) { 60 } else { 32 }),
                            );
                            if pointer_released {
                                drag_drop_folder = Some(state.rel_in_cwd(&f.name));
                            }
                        }
                        if row_resp.secondary_clicked() {
                            if let Some(pos) = row_resp
                                .interact_pointer_pos()
                                .or_else(|| ui.ctx().pointer_latest_pos())
                            {
                                item_menu_at = Some(ItemMenuState {
                                    file_id: f.file_id.clone(),
                                    name: f.name.clone(),
                                    is_dir,
                                    rel: state.rel_in_cwd(&f.name),
                                    rev: f.rev,
                                    pos,
                                });
                            }
                        }
                        let hovered = row_resp.contains_pointer();
                        if hovered {
                            ui.painter().rect_filled(
                                rect.shrink2(vec2(5.0, 1.5)),
                                CornerRadius::same(8),
                                alpha(theme.accent, if is_dark(theme) { 30 } else { 14 }),
                            );
                        }
                        let mut action_taken = false;
                        let mut row_disabled_click = false;

                        // 名称列
                        let renamed = state
                            .inline
                            .rename
                            .clone()
                            .filter(|(id, _)| *id == f.file_id);
                        if let Some((_, cur)) = renamed {
                            row_disabled_click = true;
                            let mut buf = cur;
                            let edit_w = (cols.name_w - 132.0).clamp(140.0, 260.0);
                            let box_rect = Rect::from_min_max(
                                pos2(rect.left() + PAD_X, rect.center().y - 15.0),
                                pos2(rect.left() + PAD_X + edit_w, rect.center().y + 15.0),
                            );
                            // 先画底与描边，再让子 Ui 画文字
                            ui.painter().rect_filled(
                                box_rect,
                                CornerRadius::same(8),
                                surface(theme),
                            );
                            let inner = box_rect.shrink2(vec2(8.0, 1.0));
                            let mut child = ui.new_child(
                                UiBuilder::new()
                                    .max_rect(inner)
                                    .layout(Layout::left_to_right(Align::Center)),
                            );
                            child.style_mut().visuals.weak_text_color = Some(theme.dim);
                            let resp = child.add(
                                egui::TextEdit::singleline(&mut buf)
                                    .frame(egui::Frame::NONE)
                                    .margin(Margin::same(0))
                                    .font(FontId::proportional(13.5))
                                    .text_color(theme.text)
                                    .min_size(vec2(inner.width(), inner.height()))
                                    .align(Align2::LEFT_CENTER)
                                    .desired_width(f32::INFINITY),
                            );
                            let focused = resp.has_focus();
                            ui.painter().rect_stroke(
                                box_rect,
                                CornerRadius::same(8),
                                Stroke::new(1.0, if focused { theme.accent } else { theme.border }),
                                StrokeKind::Inside,
                            );
                            if !focused && ui.ctx().memory(|m| m.focused().is_none()) {
                                resp.request_focus();
                            }
                            state.inline.rename = Some((f.file_id.clone(), buf.clone()));
                            let enter = focused && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let esc = focused && ui.input(|i| i.key_pressed(egui::Key::Escape));
                            let btns_rect = Rect::from_min_max(
                                pos2(box_rect.right() + 8.0, rect.top()),
                                pos2(box_rect.right() + 128.0, rect.bottom()),
                            );
                            let mut child2 = ui.new_child(
                                UiBuilder::new()
                                    .max_rect(btns_rect)
                                    .layout(Layout::left_to_right(Align::Center)),
                            );
                            child2.spacing_mut().item_spacing.x = 4.0;
                            if btn(
                                &mut child2,
                                theme,
                                icons,
                                None,
                                "保存",
                                BtnStyle::Primary,
                                26.0,
                            )
                            .clicked()
                                || enter
                            {
                                let t = buf.trim().to_string();
                                if !t.is_empty() && t != f.name {
                                    state.rename_entry(&f.file_id, t);
                                }
                                state.inline.rename = None;
                                action_taken = true;
                            }
                            if btn(
                                &mut child2,
                                theme,
                                icons,
                                None,
                                "取消",
                                BtnStyle::Ghost,
                                26.0,
                            )
                            .clicked()
                                || esc
                            {
                                state.inline.rename = None;
                                action_taken = true;
                            }
                        } else {
                            // 图标
                            let icon_rect = Rect::from_center_size(
                                pos2(rect.left() + PAD_X + 10.0, rect.center().y),
                                vec2(20.0, 20.0),
                            );
                            if is_dir {
                                icons.paint_ui(
                                    ui,
                                    icon_rect,
                                    "arch:folder-4-line",
                                    19.0,
                                    theme.accent,
                                );
                            } else if f.name.to_ascii_lowercase().ends_with(".md")
                                || f.name.to_ascii_lowercase().ends_with(".markdown")
                            {
                                icons.paint_color_icon(ui, icon_rect, "arch:markdown");
                            } else {
                                icons.paint_ui(ui, icon_rect, "arch:file-3-line", 18.0, theme.dim);
                            }
                            // 名称文字（带状态后缀）
                            let progress = state.progress.get(&f.file_id).copied();
                            let pending = state.pending_open.contains_key(&f.file_id);
                            let suffix = if let Some((done, total)) = progress {
                                let pct = total
                                    .filter(|t| *t > 0)
                                    .map(|t| done as f64 / t as f64 * 100.0)
                                    .unwrap_or(0.0);
                                format!("  下载中 {pct:.0}%")
                            } else if pending {
                                "  正在打开…".to_string()
                            } else {
                                String::new()
                            };
                            let name_w = (cols.name_w - 34.0).max(60.0);
                            let name_color = if is_dir { theme.text } else { theme.text };
                            let galley =
                                ellipsis_galley(ui, &f.name, 14.0, name_color, name_w - 74.0);
                            let name_x = rect.left() + PAD_X + 26.0;
                            ui.painter().galley(
                                pos2(name_x, rect.center().y - galley.size().y * 0.5),
                                galley.clone(),
                                name_color,
                            );
                            let tag_suffix = state
                                .file_tags
                                .get(&f.file_id)
                                .map(|tags| {
                                    let shown: Vec<String> =
                                        tags.iter().take(2).map(|t| format!("#{t}")).collect();
                                    if shown.is_empty() {
                                        String::new()
                                    } else {
                                        format!("  {}", shown.join(" "))
                                    }
                                })
                                .unwrap_or_default();
                            if !suffix.is_empty() || !tag_suffix.is_empty() {
                                let text = format!("{suffix}{tag_suffix}");
                                let col = if progress.is_some() || pending {
                                    theme.accent
                                } else if suffix.is_empty() {
                                    theme.accent
                                } else {
                                    theme.dim
                                };
                                ui.painter().text(
                                    pos2(name_x + galley.size().x + 2.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &text,
                                    FontId::proportional(12.0),
                                    col,
                                );
                            }
                        }

                        // 大小
                        let size_text = if is_dir {
                            "—".to_string()
                        } else {
                            human_size(f.size)
                        };
                        ui.painter().text(
                            pos2(rect.left() + cols.size_x, rect.center().y),
                            Align2::LEFT_CENTER,
                            size_text,
                            FontId::proportional(12.5),
                            theme.dim,
                        );
                        // 修改时间
                        ui.painter().text(
                            pos2(rect.left() + cols.time_x, rect.center().y),
                            Align2::LEFT_CENTER,
                            fmt_time(f.updated_at_ms),
                            FontId::proportional(12.5),
                            theme.dim,
                        );
                        // 状态胶囊
                        if !is_dir {
                            let cached = state.cached_ids.contains(&f.file_id);
                            let (txt, color) = if cached {
                                ("已缓存", GREEN)
                            } else {
                                ("仅云端", theme.dim)
                            };
                            let g = ui.painter().layout_no_wrap(
                                txt.to_string(),
                                FontId::proportional(11.5),
                                color,
                            );
                            let pill_w = g.size().x + 18.0;
                            let pill = Rect::from_min_size(
                                pos2(rect.left() + cols.status_x, rect.center().y - 10.0),
                                vec2(pill_w, 20.0),
                            );
                            ui.painter().rect_filled(
                                pill,
                                CornerRadius::same(10),
                                alpha(color, if is_dark(theme) { 44 } else { 26 }),
                            );
                            ui.painter().galley(
                                pos2(pill.left() + 9.0, pill.center().y - g.size().y * 0.5),
                                g,
                                color,
                            );
                        }

                        // 操作列（右对齐）
                        let act_rect = Rect::from_min_max(
                            pos2(rect.left() + cols.actions_x - 4.0, rect.top()),
                            pos2(rect.right() - PAD_X + 6.0, rect.bottom()),
                        );
                        let mut act_ui = ui.new_child(
                            UiBuilder::new()
                                .max_rect(act_rect)
                                .layout(Layout::right_to_left(Align::Center)),
                        );
                        act_ui.spacing_mut().item_spacing.x = 2.0;
                        let confirm =
                            state.inline.delete_confirm.as_deref() == Some(f.file_id.as_str());
                        if confirm {
                            if btn(
                                &mut act_ui,
                                theme,
                                icons,
                                None,
                                "确认删除",
                                BtnStyle::DangerSoft,
                                26.0,
                            )
                            .clicked()
                            {
                                delete_id = Some(f.file_id.clone());
                                state.inline.delete_confirm = None;
                                action_taken = true;
                            }
                            if btn(
                                &mut act_ui,
                                theme,
                                icons,
                                None,
                                "取消",
                                BtnStyle::Ghost,
                                26.0,
                            )
                            .clicked()
                            {
                                state.inline.delete_confirm = None;
                                action_taken = true;
                            }
                        } else {
                            if btn(
                                &mut act_ui,
                                theme,
                                icons,
                                None,
                                "删除",
                                BtnStyle::GhostDanger,
                                26.0,
                            )
                            .clicked()
                            {
                                state.inline.delete_confirm = Some(f.file_id.clone());
                                action_taken = true;
                            }
                            if btn(
                                &mut act_ui,
                                theme,
                                icons,
                                None,
                                "重命名",
                                BtnStyle::Ghost,
                                26.0,
                            )
                            .clicked()
                            {
                                state.inline.rename = Some((f.file_id.clone(), f.name.clone()));
                                action_taken = true;
                            }
                            if !is_dir
                                && btn(
                                    &mut act_ui,
                                    theme,
                                    icons,
                                    None,
                                    "下载到…",
                                    BtnStyle::Ghost,
                                    26.0,
                                )
                                .clicked()
                            {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    state.download_to(&f.file_id, dir);
                                }
                                action_taken = true;
                            }
                            if !is_dir
                                && f.rev > 1
                                && btn(
                                    &mut act_ui,
                                    theme,
                                    icons,
                                    None,
                                    "历史",
                                    BtnStyle::Ghost,
                                    26.0,
                                )
                                .clicked()
                            {
                                version_req = Some((f.file_id.clone(), f.rev - 1));
                                action_taken = true;
                            }
                        }

                        // 行点击：目录进入 / 文件秒开
                        if !action_taken && !row_disabled_click && row_resp.clicked() {
                            if is_dir {
                                enter_id = Some(f.file_id.clone());
                            } else {
                                open_id = Some(f.file_id.clone());
                            }
                        }
                        if !action_taken && !row_disabled_click && hovered {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }

                        // 行分隔线（最后一行不画）
                        if idx + 1 < total {
                            let y = rect.bottom();
                            ui.painter().line_segment(
                                [pos2(rect.left() + PAD_X, y), pos2(rect.right() - PAD_X, y)],
                                Stroke::new(1.0, hairline(theme)),
                            );
                        }
                    }
                    // 行尾到列表底部之间的空白：右键也能弹出菜单
                    let used = ui.min_rect().height();
                    let remain = (scroll_h - used).max(0.0);
                    if remain > 1.0 {
                        let (_, blank) =
                            ui.allocate_exact_size(vec2(row_w, remain), Sense::click());
                        if blank.secondary_clicked() {
                            blank_menu_at = blank
                                .interact_pointer_pos()
                                .or_else(|| ui.ctx().pointer_latest_pos());
                        }
                    }
                });

            if let Some(dest) = drag_drop_folder {
                if let Some(entry) = state.drag_entry.take() {
                    state.move_entry_to_folder(
                        &entry.file_id,
                        &entry.name,
                        entry.is_dir,
                        &entry.rel,
                        &dest,
                    );
                }
            } else if pointer_released {
                state.drag_entry = None;
            }
            if let Some(fid) = shortcut_remove {
                state.remove_shortcut(&fid);
            }
            if let Some((fid, is_dir, rel)) = shortcut_click {
                if is_dir {
                    state.enter_dir(rel);
                } else {
                    state.open_file(&fid);
                }
            }
            if let Some(id) = enter_id {
                if let Some(f) = files.iter().find(|f| f.file_id == id) {
                    let rel = if state.cwd.is_empty() {
                        f.name.clone()
                    } else {
                        format!("{}/{}", state.cwd, f.name)
                    };
                    state.enter_dir(rel);
                }
            }
            if let Some(id) = open_id {
                state.open_file(&id);
            }
            if let Some(id) = delete_id {
                state.delete_entry(&id);
            }
            if let Some((id, rev)) = version_req {
                state.read_version(&id, rev);
            }
        });

    // 列表空白处右键菜单
    let just_opened = blank_menu_at.is_some();
    if let Some(pos) = blank_menu_at {
        state.blank_menu = Some(pos);
        state.item_menu = None;
    }
    let has_clipboard = state.cloud_clipboard.is_some();
    if let Some(pos) = state.blank_menu {
        let (action, keep_open) =
            blank_context_menu(ui.ctx(), theme, pos, just_opened, has_clipboard);
        if !keep_open {
            state.blank_menu = None;
        }
        if let Some(action) = action {
            state.blank_menu = None;
            match action {
                BlankMenuAction::Paste => state.paste_clipboard(),
                BlankMenuAction::NewFile => {
                    state.inline.new_file = Some("未命名.md".to_string());
                    state.inline.new_file_fresh = true;
                    state.inline.new_folder = None;
                    state.inline.new_folder_fresh = false;
                }
                BlankMenuAction::UploadFile => {
                    if let Some(picked) = pick_upload_files(state) {
                        state.begin_upload_files(picked);
                    }
                }
                BlankMenuAction::UploadFolder => {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        state.begin_upload_dir(dir);
                    }
                }
                BlankMenuAction::Refresh => {
                    state.refresh();
                }
            }
        }
    }

    // 条目右键菜单（文件夹 / 文件）
    let just_opened_item = item_menu_at.is_some();
    if let Some(m) = item_menu_at {
        state.item_menu = Some(m);
        state.blank_menu = None;
    }
    if let Some(menu) = state.item_menu.clone() {
        let (action, keep_open) = item_context_menu(ui.ctx(), theme, &menu, just_opened_item);
        if !keep_open {
            state.item_menu = None;
        }
        if let Some(action) = action {
            state.item_menu = None;
            match action {
                ItemMenuAction::Copy => {
                    state.copy_to_clipboard(&menu.file_id, &menu.name, menu.is_dir);
                }
                ItemMenuAction::Rename => {
                    state.inline.rename = Some((menu.file_id.clone(), menu.name.clone()));
                    state.inline.delete_confirm = None;
                }
                ItemMenuAction::Share => {
                    let text = format!("{}（Markd 云盘 · {}）", menu.rel, state.active_name());
                    ui.ctx().copy_text(text.clone());
                    state.last_notice = Some(format!("已复制分享路径：{text}"));
                }
                ItemMenuAction::Open => {
                    if menu.is_dir {
                        state.enter_dir(menu.rel.clone());
                    } else {
                        state.open_file(&menu.file_id);
                    }
                }
                ItemMenuAction::Preview => {
                    state.preview_file(&menu.file_id, menu.rev, &menu.name);
                }
                ItemMenuAction::ExportHtml => {
                    export_cloud_file(&menu, ExportFormat::Html, state);
                }
                ItemMenuAction::ExportTxt => {
                    export_cloud_file(&menu, ExportFormat::Txt, state);
                }
                ItemMenuAction::Download => {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        if menu.is_dir {
                            state.batch_download(&menu.file_id, dir);
                        } else {
                            state.download_to(&menu.file_id, dir);
                        }
                    }
                }
                ItemMenuAction::CopyLink => {
                    let link = format!(
                        "markd://cloud/{}/{}",
                        state.active_id(),
                        encode_link_path(&menu.rel)
                    );
                    ui.ctx().copy_text(link.clone());
                    state.last_notice = Some(format!("已复制链接：{link}"));
                }
                ItemMenuAction::OtherDevice => {
                    let link = format!(
                        "markd://cloud/{}/{}",
                        state.active_id(),
                        encode_link_path(&menu.rel)
                    );
                    state.last_notice = Some(format!(
                        "在其他设备打开 Markd 云盘，进入「{}」查看「{}」（{}）",
                        if state.cwd.is_empty() {
                            "根目录"
                        } else {
                            &state.cwd
                        },
                        menu.name,
                        link
                    ));
                }
                ItemMenuAction::History => {
                    state.open_history(&menu.file_id, &menu.name);
                }
                ItemMenuAction::Move => {
                    state.open_transfer_dialog(
                        TransferMode::Move,
                        &menu.file_id,
                        &menu.name,
                        menu.is_dir,
                    );
                }
                ItemMenuAction::CopyTo => {
                    state.open_transfer_dialog(
                        TransferMode::Copy,
                        &menu.file_id,
                        &menu.name,
                        menu.is_dir,
                    );
                }
                ItemMenuAction::AddToSync => {
                    if let Some(local) = rfd::FileDialog::new().pick_folder() {
                        let pid = state.active_id().to_string();
                        let cloud_root = if menu.is_dir {
                            menu.rel.clone()
                        } else {
                            // 文件：同步其所在目录
                            menu.rel
                                .rsplit_once('/')
                                .map(|(p, _)| p.to_string())
                                .unwrap_or_default()
                        };
                        state.folder_add(pid, cloud_root, local.to_string_lossy().to_string());
                        state.last_notice = Some(format!("已添加到同步文件夹：{}", menu.name));
                    }
                }
                ItemMenuAction::ShortcutPin => {
                    state.add_shortcut(&menu.file_id, &menu.name, menu.is_dir, &menu.rel);
                }
                ItemMenuAction::ShortcutDesktop => {
                    match create_desktop_shortcut(&menu, state.active_id()) {
                        Ok(path) => {
                            state.last_notice =
                                Some(format!("已创建桌面快捷方式：{}", path.display()));
                        }
                        Err(e) => {
                            state.last_error = Some(format!("创建桌面快捷方式失败：{e}"));
                        }
                    }
                }
                ItemMenuAction::Tags => {
                    let draft = state
                        .file_tags
                        .get(&menu.file_id)
                        .map(|t| t.join(" "))
                        .unwrap_or_default();
                    state.tag_dialog = Some(TagDialog {
                        file_id: menu.file_id.clone(),
                        name: menu.name.clone(),
                        draft,
                    });
                }
                ItemMenuAction::Delete => {
                    state.delete_dialog = Some(DeleteDialog {
                        file_id: menu.file_id.clone(),
                        name: menu.name.clone(),
                        is_dir: menu.is_dir,
                    });
                }
            }
        }
    }

    // 版本预览浮层
    if let Some((fid, rev, text)) = state.version_preview.clone() {
        let _ = fid;
        let mut open = true;
        let title = state
            .preview_title
            .clone()
            .unwrap_or_else(|| format!("历史版本 r{rev}"));
        egui::Window::new(title)
            .id(egui::Id::unique("cloud_version_preview"))
            .open(&mut open)
            .default_width(520.0)
            .default_height(360.0)
            .collapsible(false)
            .show(ui.ctx(), |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&text).monospace().size(12.5)).wrap());
                });
            });
        if !open {
            state.version_preview = None;
            state.preview_title = None;
        }
    }
}

/// 卡片内的空态 / 加载态。
fn empty_box(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    loading: bool,
    title: &str,
    desc: &str,
    actions: impl FnOnce(&mut Ui, &Theme, &mut IconCache),
) -> Response {
    let h = (ui.available_height() - 6.0).max(200.0);
    // 先占位一块带点击感的背景：空白处右键可弹出菜单，内部按钮后注册仍然优先响应
    let (bg_rect, bg_resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(bg_rect)
            .layout(Layout::top_down(Align::Center)),
    );
    child.add_space((h * 0.22).min(90.0));
    if loading {
        child.add(egui::Spinner::new().size(22.0).color(theme.accent));
        child.add_space(10.0);
        child.label(RichText::new(title).size(13.5).color(theme.dim));
        return bg_resp;
    }
    let (chip, _) = child.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
    child.painter().rect_filled(
        chip,
        CornerRadius::same(14),
        alpha(theme.accent, if is_dark(theme) { 40 } else { 22 }),
    );
    icons.paint_ui(
        &mut child,
        chip.shrink(14.0),
        "arch:cloud",
        24.0,
        theme.accent,
    );
    child.add_space(12.0);
    child.label(RichText::new(title).size(15.0).strong().color(theme.text));
    child.add_space(4.0);
    child.label(RichText::new(desc).size(12.5).color(theme.dim));
    child.add_space(12.0);
    actions(&mut child, theme, icons);
    bg_resp
}

fn cloud_dir_hint(state: &CloudUiState) -> String {
    if state.is_official_active() {
        format!("官方云盘 · 账号独立目录 · 设备 {}", state.device_id())
    } else {
        match state
            .providers
            .iter()
            .find(|(c, _)| c.id == state.active_id())
        {
            Some((cfg, _)) => {
                let (prefix, user_dir) = cfg.prefix_parts();
                match &cfg.kind {
                    markd_core_cloud::ProviderKind::LocalDir { root, .. } => {
                        format!(
                            "{}/{}/users/{}/notes",
                            root.trim_end_matches('/'),
                            prefix,
                            user_dir
                        )
                    }
                    markd_core_cloud::ProviderKind::WebDav { endpoint, root, .. } => {
                        format!(
                            "{}/{}/{}/users/{}/notes",
                            endpoint.trim_end_matches('/'),
                            root.trim_matches('/'),
                            prefix,
                            user_dir
                        )
                    }
                    markd_core_cloud::ProviderKind::S3 {
                        endpoint, bucket, ..
                    } => {
                        format!("s3://{bucket}/{prefix}/users/{user_dir}/notes  ({endpoint})")
                    }
                    markd_core_cloud::ProviderKind::Sftp { endpoint, root, .. } => {
                        format!(
                            "{}/{}/{}/users/{}/notes",
                            endpoint,
                            root.trim_matches('/'),
                            prefix,
                            user_dir
                        )
                    }
                    markd_core_cloud::ProviderKind::Official { .. } => String::new(),
                }
            }
            None => String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// 云功能设置弹窗（文档云同步 / 同步文件夹）
// ---------------------------------------------------------------------------

/// 紧凑两段式设置面板：文档云同步开关 + 同步文件夹（本地 ⇄ 云端双向对齐）。
fn cloud_settings_window(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    const WIN_W: f32 = 536.0;
    let mut close = false;
    let win_frame = egui::Frame::new()
        .fill(theme.bg)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(12.0)
        .inner_margin(Margin::same(16));
    egui::Window::new(RichText::new("云功能设置").size(15.0).strong().color(theme.text))
        .id(egui::Id::unique("cloud_feature_settings"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(win_frame)
        .default_width(WIN_W)
        .show(ctx, |ui| {
            ui.set_width(WIN_W);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            // 自绘标题栏：浅色底 + 云图标 + 标题 + 右侧关闭按钮，去掉系统灰条
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (ir, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                ui.painter().rect_filled(
                    ir,
                    CornerRadius::same(7),
                    alpha(theme.accent, if is_dark(theme) { 46 } else { 24 }),
                );
                icons.paint_ui(ui, ir.shrink(5.0), "arch:cloud", 16.0, theme.accent);
                ui.label(RichText::new("云功能设置").size(15.0).strong().color(theme.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (cr, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(cr, CornerRadius::same(6), hover_bg(theme));
                    }
                    let c = cr.center();
                    let col = if resp.hovered() { theme.text } else { theme.dim };
                    let stroke = Stroke::new(1.5, col);
                    ui.painter().line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], stroke);
                    ui.painter().line_segment([c + vec2(4.5, -4.5), c + vec2(-4.5, 4.5)], stroke);
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(10.0);
            doc_sync_card(ui, theme, icons, state);
            ui.add_space(8.0);
            folder_sync_card(ui, theme, icons, state);
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "双向同步：本地删除会同步删除云端文件；云端删除会把本地文件移入本机回收站（~/.markd/cloud/trash/folder-sync），可随时找回。",
                    )
                    .size(11.0)
                    .color(theme.dim),
                )
                .wrap(),
            );
        });
    if close {
        state.folder_panel_open = false;
    }
}

/// 卡片外壳（圆角 + 细描边 + 白底/面板底）。
fn settings_card(ui: &mut Ui, theme: &Theme, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(surface(theme))
        .stroke(Stroke::new(1.0, hairline(theme)))
        .corner_radius(10.0)
        .inner_margin(Margin {
            left: 14,
            right: 14,
            top: 12,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 2.0).max(0.0));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            add(ui);
        });
}

/// 小标签胶囊（如「自动上云」）。
fn tag_pill(ui: &mut Ui, theme: &Theme, text: &str, color: Color32) {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(10.5), color);
    let (rect, _) = ui.allocate_exact_size(vec2(g.size().x + 12.0, 17.0), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(4),
        alpha(color, if is_dark(theme) { 40 } else { 24 }),
    );
    ui.painter().galley(
        pos2(rect.left() + 6.0, rect.center().y - g.size().y * 0.5),
        g,
        color,
    );
}

/// 区块 1：文档云同步（自动上云 / 开关 / 上传目标）。
fn doc_sync_card(ui: &mut Ui, theme: &Theme, icons: &mut IconCache, state: &mut CloudUiState) {
    settings_card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            ui.label(
                RichText::new("文档云同步")
                    .size(14.0)
                    .strong()
                    .color(theme.text),
            );
            tag_pill(ui, theme, "自动上云", theme.accent);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let cur = state.doc_sync_enabled;
                let color = if cur { GREEN } else { theme.dim };
                ui.scope(|ui| {
                    let v = &mut ui.style_mut().visuals.widgets;
                    for w in [&mut v.inactive, &mut v.hovered, &mut v.active, &mut v.open] {
                        w.bg_fill = Color32::TRANSPARENT;
                        w.weak_bg_fill = Color32::TRANSPARENT;
                        w.bg_stroke = Stroke::NONE;
                    }
                    v.hovered.weak_bg_fill = hover_bg(theme);
                    v.active.weak_bg_fill = hover_bg(theme);
                    v.open.weak_bg_fill = hover_bg(theme);
                    egui::ComboBox::from_id_salt("cloud_doc_sync_switch")
                        .width(60.0)
                        .selected_text(
                            RichText::new(if cur {
                                "已开启  ⌄"
                            } else {
                                "已关闭  ⌄"
                            })
                            .size(12.5)
                            .color(color),
                        )
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(cur, RichText::new("已开启").color(theme.text))
                                .clicked()
                                && !cur
                            {
                                state.set_doc_sync(true);
                            }
                            if ui
                                .selectable_label(!cur, RichText::new("已关闭").color(theme.text))
                                .clicked()
                                && cur
                            {
                                state.set_doc_sync(false);
                            }
                        });
                });
            });
        });
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new("本地打开的文档按间隔静默上传，云端文档保存即同步；点标签页小云可立即手动上传。")
                    .size(12.0)
                    .color(theme.dim),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new("自动同步间隔").size(11.5).color(theme.dim));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let cur = state.doc_sync_interval_secs;
                let label = match cur {
                    0..=45 => "30 秒",
                    46..=90 => "1 分钟",
                    91..=450 => "5 分钟",
                    _ => "15 分钟",
                };
                ui.scope(|ui| {
                    let v = &mut ui.style_mut().visuals.widgets;
                    for w in [&mut v.inactive, &mut v.hovered, &mut v.active, &mut v.open] {
                        w.bg_fill = Color32::TRANSPARENT;
                        w.weak_bg_fill = Color32::TRANSPARENT;
                        w.bg_stroke = Stroke::NONE;
                    }
                    v.hovered.weak_bg_fill = hover_bg(theme);
                    v.active.weak_bg_fill = hover_bg(theme);
                    v.open.weak_bg_fill = hover_bg(theme);
                    egui::ComboBox::from_id_salt("cloud_doc_sync_interval")
                        .width(74.0)
                        .selected_text(
                            RichText::new(format!("{label}  ⌄"))
                                .size(12.0)
                                .color(theme.text),
                        )
                        .show_ui(ui, |ui| {
                            for (secs, txt) in [
                                (30u64, "30 秒"),
                                (60, "1 分钟"),
                                (300, "5 分钟"),
                                (900, "15 分钟"),
                            ] {
                                if ui
                                    .selectable_label(
                                        cur == secs,
                                        RichText::new(txt).color(theme.text),
                                    )
                                    .clicked()
                                    && cur != secs
                                {
                                    state.set_doc_sync_interval(secs);
                                }
                            }
                        });
                });
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new("默认同步目录").size(11.5).color(theme.dim));
            let resp = ui.add(
                egui::TextEdit::singleline(&mut state.doc_sync_folder)
                    .hint_text("本地文档（留空 = 根目录）")
                    .desired_width(150.0),
            );
            if resp.changed() {
                state.mark_doc_sync_folder_changed();
            }
            ui.label(RichText::new("新文档首次同步").size(11.0).color(theme.dim));
        });
        ui.add_space(9.0);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().line_segment(
            [line.left_center(), line.right_center()],
            Stroke::new(1.0, hairline(theme)),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let (r, _) = ui.allocate_exact_size(vec2(15.0, 16.0), Sense::hover());
            icons.paint_ui(ui, r.shrink(1.0), "arch:cloud", 13.0, theme.accent);
            ui.label(RichText::new("上传到").size(11.5).color(theme.dim));
            ui.label(
                RichText::new(state.active_name())
                    .size(11.5)
                    .color(theme.text),
            );
            ui.label(RichText::new(" / 我的设备").size(11.5).color(theme.dim));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let dev = state.device_id();
                let short: String = dev.chars().take(8).collect();
                ui.label(
                    RichText::new(format!("设备 {short}"))
                        .size(11.0)
                        .color(theme.dim),
                );
            });
        });
    });
}

/// 区块 2：同步文件夹（状态行 + 可折叠的关联管理与新增表单）。
fn folder_sync_card(ui: &mut Ui, theme: &Theme, icons: &mut IconCache, state: &mut CloudUiState) {
    let links = state.folder_links.clone();
    let enabled_count = links.iter().filter(|l| l.link.enabled).count();
    let total = links.len();
    settings_card(ui, theme, |ui| {
        // 标题行（整行可点，折叠/展开）
        let header_resp = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                ui.label(
                    RichText::new("同步文件夹")
                        .size(14.0)
                        .strong()
                        .color(theme.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (status, color) = if total == 0 {
                        ("未开启".to_string(), theme.dim)
                    } else if enabled_count > 0 {
                        (format!("已开启 · {enabled_count} 个"), GREEN)
                    } else {
                        ("已暂停".to_string(), theme.dim)
                    };
                    ui.label(RichText::new(status).size(12.0).color(color));
                    let (cr, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
                    let cy = cr.center().y;
                    let cx = cr.center().x;
                    let stroke = Stroke::new(1.4, theme.dim);
                    if state.folder_section_open {
                        let p = ui.painter();
                        p.line_segment([pos2(cx - 4.0, cy - 2.0), pos2(cx, cy + 2.2)], stroke);
                        p.line_segment([pos2(cx + 4.0, cy - 2.0), pos2(cx, cy + 2.2)], stroke);
                    } else {
                        let p = ui.painter();
                        p.line_segment([pos2(cx - 2.0, cy - 4.0), pos2(cx + 2.2, cy)], stroke);
                        p.line_segment([pos2(cx + 2.2, cy), pos2(cx - 2.0, cy + 4.0)], stroke);
                    }
                });
            })
            .response
            .interact(Sense::click());
        if header_resp.clicked() {
            state.folder_section_open = !state.folder_section_open;
        }
        if header_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        ui.add_space(3.0);
        ui.add(
            egui::Label::new(
                RichText::new("指定一个本地文件夹，与云端目录保持双向同步：本地增删改会同步到云端，云端改动也会同步回本地。")
                    .size(12.0)
                    .color(theme.dim),
            )
            .wrap(),
        );

        // 折叠态：只显示一行入口
        if !state.folder_section_open {
            ui.add_space(8.0);
            let row = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    icons.paint_ui(ui, r.shrink(1.0), "arch:folder-4-line", 17.0, theme.accent);
                    ui.label(RichText::new("同步文件夹").size(13.0).color(theme.text));
                    ui.label(
                        RichText::new(if total == 0 {
                            "未开启".to_string()
                        } else {
                            format!("{total} 个文件夹")
                        })
                        .size(12.0)
                        .color(theme.dim),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (cr, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
                        let c = cr.center();
                        let stroke = Stroke::new(1.4, theme.dim);
                        ui.painter().line_segment(
                            [pos2(c.x - 2.0, c.y - 4.0), pos2(c.x + 2.2, c.y)],
                            stroke,
                        );
                        ui.painter().line_segment(
                            [pos2(c.x + 2.2, c.y), pos2(c.x - 2.0, c.y + 4.0)],
                            stroke,
                        );
                    });
                })
                .response
                .interact(Sense::click());
            if row.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if row.clicked() {
                state.folder_section_open = true;
            }
            return;
        }

        ui.add_space(9.0);

        // 已有链接
        if links.is_empty() {
            egui::Frame::new()
                .fill(if is_dark(theme) {
                    theme.panel
                } else {
                    theme.table_head
                })
                .corner_radius(8.0)
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.set_width((ui.available_width() - 2.0).max(0.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        icons.paint_ui(ui, r.shrink(2.0), "arch:folder-4-line", 14.0, theme.accent);
                        ui.label(
                            RichText::new(
                                "还没有关联的文件夹，在下方选择本地文件夹和云端目录即可开启。",
                            )
                            .size(12.0)
                            .color(theme.dim),
                        );
                    });
                });
        } else {
            for (i, item) in links.iter().enumerate() {
                if i > 0 {
                    ui.add_space(6.0);
                }
                folder_link_row(ui, theme, icons, state, item);
            }
        }

        // 新增关联表单
        ui.add_space(10.0);
        let (sep, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().line_segment(
            [sep.left_center(), sep.right_center()],
            Stroke::new(1.0, hairline(theme)),
        );
        ui.add_space(9.0);
        ui.label(
            RichText::new("新增同步文件夹")
                .size(12.0)
                .strong()
                .color(theme.text),
        );
        ui.add_space(6.0);

        let mut options: Vec<(String, String)> = vec![(
            OFFICIAL_PROVIDER_ID.to_string(),
            "Markd 官方云盘".to_string(),
        )];
        for (c, _) in &state.providers {
            options.push((c.id.clone(), c.name.clone()));
        }
        if state.folder_draft_provider.is_empty() {
            state.folder_draft_provider = state.active_id().to_string();
        }
        if !options
            .iter()
            .any(|(id, _)| *id == state.folder_draft_provider)
        {
            state.folder_draft_provider = options[0].0.clone();
        }
        let form_w = ui.available_width();
        let gap = 10.0;
        let prov_w = 176.0_f32.min(form_w * 0.42);
        let cloud_w = (form_w - prov_w - gap).max(140.0);

        // 第一行：云盘 + 云端目录并排，省掉一行高度
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.vertical(|ui| {
                ui.set_width(prov_w);
                ui.label(RichText::new("云盘").size(11.5).color(theme.dim));
                ui.add_space(3.0);
                let cur_provider = state.folder_draft_provider.clone();
                let cur_name = options
                    .iter()
                    .find(|(id, _)| *id == cur_provider)
                    .map(|(_, n)| n.clone())
                    .unwrap_or_else(|| "选择云盘".to_string());
                ui.scope(|ui| {
                    ui.spacing_mut().button_padding = vec2(8.0, 6.0);
                    egui::ComboBox::from_id_salt("folder_draft_provider")
                        .width(prov_w - 2.0)
                        .selected_text(RichText::new(cur_name).size(12.5).color(theme.text))
                        .show_ui(ui, |ui| {
                            for (id, name) in &options {
                                let selected = *id == state.folder_draft_provider;
                                if ui
                                    .selectable_label(
                                        selected,
                                        RichText::new(name).color(theme.text),
                                    )
                                    .clicked()
                                {
                                    state.folder_draft_provider = id.clone();
                                }
                            }
                        });
                });
            });
            ui.vertical(|ui| {
                ui.set_width(cloud_w);
                ui.label(RichText::new("云端目录").size(11.5).color(theme.dim));
                ui.add_space(3.0);
                input_field(
                    ui,
                    theme,
                    &mut state.folder_draft_cloud,
                    "留空 = 云盘根目录，例如：笔记/项目",
                    cloud_w,
                    30.0,
                    Some("arch:folder-4-line"),
                    icons,
                );
            });
        });
        ui.add_space(7.0);

        // 本地文件夹
        ui.label(RichText::new("本地文件夹").size(11.5).color(theme.dim));
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            let picker_w = 98.0;
            let field_w = (form_w - picker_w - 7.0).max(160.0);
            input_field(
                ui,
                theme,
                &mut state.folder_draft_local,
                "本机文件夹的绝对路径，例如：/Users/me/笔记",
                field_w,
                30.0,
                Some("arch:hard-drive-3-line"),
                icons,
            );
            if btn(
                ui,
                theme,
                icons,
                Some("arch:folder-open-line"),
                "选择文件夹…",
                BtnStyle::Secondary,
                30.0,
            )
            .clicked()
            {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    state.folder_draft_local = dir.to_string_lossy().to_string();
                    if state.folder_draft_cloud.trim().is_empty() {
                        if let Some(name) = dir.file_name() {
                            state.folder_draft_cloud = name.to_string_lossy().to_string();
                        }
                    }
                }
            }
        });
        ui.add_space(8.0);

        // 校验提示 + 操作按钮
        let local_trim = state.folder_draft_local.trim().to_string();
        let local_ok = !local_trim.is_empty() && std::path::Path::new(&local_trim).is_dir();
        let local_msg = if local_trim.is_empty() {
            None
        } else if !local_ok {
            Some("这个路径不存在或不是文件夹")
        } else {
            None
        };
        if let Some(msg) = local_msg {
            ui.label(RichText::new(msg).size(11.5).color(RED));
            ui.add_space(4.0);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            let can_add = local_ok;
            ui.add_enabled_ui(can_add, |ui| {
                if btn(
                    ui,
                    theme,
                    icons,
                    Some("arch:cloud"),
                    "开启同步",
                    BtnStyle::Primary,
                    30.0,
                )
                .clicked()
                {
                    let provider = state.folder_draft_provider.clone();
                    let cloud = state.folder_draft_cloud.trim().to_string();
                    state.folder_add(provider, cloud, local_trim.clone());
                    state.folder_draft_cloud.clear();
                    state.folder_draft_local.clear();
                }
            });
            if btn(ui, theme, icons, None, "清空", BtnStyle::Ghost, 30.0).clicked() {
                state.folder_draft_cloud.clear();
                state.folder_draft_local.clear();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("自动每 10 秒巡检一次，也可随时手动立即同步")
                        .size(11.0)
                        .color(theme.dim),
                );
            });
        });
    });
}

/// 一条已关联的同步文件夹：路径、状态、操作按钮。
fn folder_link_row(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
    item: &markd_core_cloud::worker::FolderLinkStatus,
) {
    let link = &item.link;
    let local_name = std::path::Path::new(&link.local_root)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| link.local_root.clone());
    let cloud_display = if link.cloud_root.is_empty() {
        "云盘根目录".to_string()
    } else {
        link.cloud_root.clone()
    };
    let provider_name = state.provider_label(&link.provider_id);
    let paused = !link.enabled;

    egui::Frame::new()
        .fill(if is_dark(theme) {
            theme.panel
        } else {
            theme.table_head
        })
        .stroke(Stroke::new(1.0, hairline(theme)))
        .corner_radius(8.0)
        .inner_margin(Margin::symmetric(10, 9))
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 2.0).max(0.0));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                ui.painter().rect_filled(
                    r,
                    CornerRadius::same(7),
                    alpha(theme.accent, if is_dark(theme) { 44 } else { 24 }),
                );
                icons.paint_ui(
                    ui,
                    r.shrink(5.0),
                    "arch:folder-4-line",
                    16.0,
                    if paused { theme.dim } else { theme.accent },
                );
                // 左侧文字列固定宽度，给右侧操作按钮留出空间，避免长路径把按钮挤到文字上
                let confirming_now =
                    state.folder_confirm_remove.as_deref() == Some(link.id.as_str());
                let actions_w = if confirming_now { 136.0 } else { 190.0 };
                let text_w = (ui.available_width() - actions_w - 4.0).max(140.0);
                ui.allocate_ui_with_layout(
                    vec2(text_w, 34.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(text_w);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(ellipsis_str(&local_name, 16))
                                        .size(13.0)
                                        .strong()
                                        .color(theme.text),
                                )
                                .truncate(),
                            );
                            let (tag, color) = if paused {
                                ("已暂停", theme.dim)
                            } else if item.syncing {
                                ("同步中…", theme.accent)
                            } else if item.last_sync_ms == 0 {
                                ("等待首次同步", theme.accent)
                            } else if item.ok {
                                ("已同步", GREEN)
                            } else {
                                ("同步异常", RED)
                            };
                            tag_pill(ui, theme, tag, color);
                        });
                        let path_line = format!(
                            "本地 {}  ⇄  云端 {} / {}",
                            ellipsis_str(&link.local_root, 20),
                            provider_name,
                            cloud_display
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(ellipsis_str(&path_line, 48))
                                    .size(11.0)
                                    .color(theme.dim),
                            )
                            .truncate(),
                        );
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let confirming =
                        state.folder_confirm_remove.as_deref() == Some(link.id.as_str());
                    if confirming {
                        if btn(
                            ui,
                            theme,
                            icons,
                            None,
                            "确认解除",
                            BtnStyle::DangerSoft,
                            24.0,
                        )
                        .clicked()
                        {
                            state.folder_remove(&link.id);
                        }
                        if btn(ui, theme, icons, None, "取消", BtnStyle::Ghost, 24.0).clicked() {
                            state.folder_confirm_remove = None;
                        }
                    } else {
                        if btn(
                            ui,
                            theme,
                            icons,
                            None,
                            "解除关联",
                            BtnStyle::GhostDanger,
                            24.0,
                        )
                        .clicked()
                        {
                            state.folder_confirm_remove = Some(link.id.clone());
                        }
                        let toggle_label = if paused { "恢复" } else { "暂停" };
                        if btn(ui, theme, icons, None, toggle_label, BtnStyle::Ghost, 24.0)
                            .clicked()
                        {
                            state.folder_set_enabled(&link.id, paused);
                        }
                        ui.add_enabled_ui(!item.syncing, |ui| {
                            if btn(
                                ui,
                                theme,
                                icons,
                                None,
                                "立即同步",
                                BtnStyle::Secondary,
                                24.0,
                            )
                            .clicked()
                            {
                                state.folder_sync_now(&link.id);
                            }
                        });
                    }
                });
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (color, text) = if paused {
                    (
                        theme.dim,
                        format!(
                            "已暂停自动同步 · 最近一次：{}",
                            if item.summary.is_empty() {
                                "尚未同步".into()
                            } else {
                                item.summary.clone()
                            }
                        ),
                    )
                } else if item.syncing {
                    (theme.accent, "正在对齐本地与云端…".to_string())
                } else if item.last_sync_ms == 0 {
                    (theme.dim, "尚未同步，点击「立即同步」开始".to_string())
                } else {
                    (
                        if item.ok { GREEN } else { RED },
                        format!("{} · {}", fmt_time(item.last_sync_ms), item.summary),
                    )
                };
                let (dot, _) = ui.allocate_exact_size(vec2(7.0, 14.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 2.7, color);
                ui.label(RichText::new(text).size(11.5).color(color));
            });
        });
}

/// 路径过长时中间省略（保留首尾便于辨认）。
fn ellipsis_str(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 8 {
        return s.to_string();
    }
    let head = (max_chars - 1) / 2;
    let tail = max_chars - 1 - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(chars[chars.len() - tail..].iter());
    out
}

#[derive(Clone, Copy)]
enum BlankMenuAction {
    Paste,
    NewFile,
    UploadFile,
    UploadFolder,
    Refresh,
}

/// 列表空白处右键菜单：新建文件 / 上传文件 / 上传文件夹 / 刷新。
/// 返回 (选中的动作, 菜单是否保持打开)。
/// 右键「输出转换」：选择保存位置后请求云端内容并转换写出。
fn export_cloud_file(menu: &ItemMenuState, format: ExportFormat, state: &mut CloudUiState) {
    let (stem, _) = split_name_ext(&menu.name);
    let default_name = format!("{stem}.{}", format.ext());
    let filter_name = format!("{} 文件", format.label());
    let picked = rfd::FileDialog::new()
        .add_filter(filter_name, &[format.ext()])
        .set_file_name(&default_name)
        .save_file();
    let Some(mut dst) = picked else { return };
    if dst.extension().is_none() {
        let mut name = dst
            .file_name()
            .map(|s| s.to_os_string())
            .unwrap_or_default();
        name.push(".");
        name.push(format.ext());
        dst.set_file_name(name);
    }
    state.export_file(&menu.file_id, menu.rev, &menu.name, format, dst);
}

/// 链接路径：逐字符做最小百分号转义（空格 / 中文等保留可读字符，只转义分隔与保留字符）。
fn encode_link_path(rel: &str) -> String {
    let mut out = String::new();
    for ch in rel.chars() {
        match ch {
            ' ' => out.push_str("%20"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            '%' => out.push_str("%25"),
            _ => out.push(ch),
        }
    }
    out
}

/// 在桌面创建一个 Markdown 快捷方式（指向云盘逻辑路径），重名自动加序号。
fn create_desktop_shortcut(
    menu: &ItemMenuState,
    provider_id: &str,
) -> std::io::Result<std::path::PathBuf> {
    let desktop = std::env::var_os("HOME")
        .map(|h| std::path::PathBuf::from(h).join("Desktop"))
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "未找到桌面目录"))?;
    std::fs::create_dir_all(&desktop)?;
    let (stem, _) = split_name_ext(&menu.name);
    let base = format!("{stem} - 云盘快捷方式");
    let mut path = desktop.join(format!("{base}.md"));
    let mut n = 2;
    while path.exists() {
        path = desktop.join(format!("{base} {n}.md"));
        n += 1;
    }
    let link = format!(
        "markd://cloud/{}/{}",
        provider_id,
        encode_link_path(&menu.rel)
    );
    let body = format!(
        "# {} 的云盘快捷方式\n\n[在 Markd 云盘中打开]({})\n\n- 云盘位置：`{}`\n- 类型：{}\n",
        menu.name,
        link,
        menu.rel,
        if menu.is_dir { "文件夹" } else { "文件" }
    );
    std::fs::write(&path, body)?;
    Ok(path)
}

fn blank_context_menu(
    ctx: &egui::Context,
    theme: &Theme,
    click_pos: Pos2,
    just_opened: bool,
    has_clipboard: bool,
) -> (Option<BlankMenuAction>, bool) {
    const MENU_W: f32 = 176.0;
    const ITEM_H: f32 = 30.0;
    const PAD: f32 = 6.0;
    let item_count = if has_clipboard { 5.0 } else { 4.0 };
    let est_h: f32 = PAD * 2.0 + ITEM_H * item_count + 11.0;
    let screen = ctx.viewport_rect();
    let pos = pos2(
        click_pos.x.clamp(
            screen.left() + 8.0,
            (screen.right() - MENU_W - 8.0).max(screen.left() + 8.0),
        ),
        click_pos.y.clamp(
            screen.top() + 8.0,
            (screen.bottom() - est_h - 8.0).max(screen.top() + 8.0),
        ),
    );
    let dark = is_dark(theme);
    let fill = if dark {
        Color32::from_rgb(30, 32, 37)
    } else {
        Color32::WHITE
    };
    let border = if dark {
        Color32::from_rgb(58, 63, 76)
    } else {
        Color32::from_rgb(224, 228, 236)
    };
    let mut action: Option<BlankMenuAction> = None;
    let area = egui::Area::new(egui::Id::unique("cloud_blank_context_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(10.0)
                .inner_margin(Margin::same(PAD as i8))
                .shadow(egui::Shadow {
                    offset: [0, 5],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if dark { 110 } else { 40 }),
                })
                .show(ui, |ui| {
                    ui.set_width(MENU_W - PAD * 2.0);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let item = |ui: &mut Ui, label: &str| -> bool {
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), ITEM_H),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(6),
                                if dark {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                                } else {
                                    alpha(theme.accent, 18)
                                },
                            );
                        }
                        ui.painter().text(
                            pos2(rect.left() + 10.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(13.5),
                            theme.text,
                        );
                        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                    };
                    if has_clipboard && item(ui, "粘贴") {
                        action = Some(BlankMenuAction::Paste);
                    }
                    if item(ui, "新建文件") {
                        action = Some(BlankMenuAction::NewFile);
                    }
                    if item(ui, "上传文件") {
                        action = Some(BlankMenuAction::UploadFile);
                    }
                    if item(ui, "上传文件夹") {
                        action = Some(BlankMenuAction::UploadFolder);
                    }
                    // 分隔线
                    let (sep, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 11.0), Sense::hover());
                    ui.painter().line_segment(
                        [
                            pos2(sep.left() + 2.0, sep.center().y),
                            pos2(sep.right() - 2.0, sep.center().y),
                        ],
                        Stroke::new(1.0, hairline(theme)),
                    );
                    if item(ui, "刷新") {
                        action = Some(BlankMenuAction::Refresh);
                    }
                });
        });
    let rect = area.response.rect;
    let mut keep = true;
    if !just_opened {
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let outside = ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|p| !rect.contains(p));
        if esc || outside {
            keep = false;
        }
    }
    if action.is_some() {
        keep = false;
    }
    (action, keep)
}

#[derive(Clone, Copy)]
enum ItemMenuAction {
    Copy,
    Rename,
    Share,
    Open,
    Preview,
    ExportHtml,
    ExportTxt,
    Download,
    CopyLink,
    OtherDevice,
    History,
    Move,
    CopyTo,
    AddToSync,
    Tags,
    ShortcutPin,
    ShortcutDesktop,
    Delete,
}

#[derive(Clone, Copy)]
enum CtxIcon {
    Copy,
    Rename,
    Share,
    Open,
    Preview,
    Convert,
    Download,
    Link,
    Devices,
    History,
    Move,
    CopyTo,
    Add,
    Tag,
    Shortcut,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SubKind {
    Export,
    AddTo,
    Shortcut,
}

/// 子菜单展开状态（跨帧记住，避免指针移入子菜单时主菜单行失去 hover 导致闪退）。
#[derive(Clone, Copy)]
struct SubState {
    kind: SubKind,
    anchor_top: f32,
}

/// 自绘右键菜单小图标（线性风格，避免引入额外图标资源）。
fn paint_ctx_icon(ui: &Ui, rect: Rect, kind: CtxIcon, color: Color32) {
    let p = ui.painter();
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.5;
    let st = Stroke::new(1.4, color);
    match kind {
        CtxIcon::Copy | CtxIcon::CopyTo => {
            let back =
                Rect::from_center_size(c + vec2(-s * 0.22, -s * 0.22), vec2(s * 1.25, s * 1.25));
            let front =
                Rect::from_center_size(c + vec2(s * 0.22, s * 0.22), vec2(s * 1.25, s * 1.25));
            p.rect_stroke(back, CornerRadius::same(2), st, StrokeKind::Middle);
            p.rect_stroke(front, CornerRadius::same(2), st, StrokeKind::Middle);
        }
        CtxIcon::Rename => {
            p.line_segment(
                [c + vec2(-s * 0.62, s * 0.62), c + vec2(s * 0.55, -s * 0.55)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.25, -s * 0.62), c + vec2(s * 0.62, -s * 0.25)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.62, s * 0.62), c + vec2(-s * 0.28, s * 0.52)],
                st,
            );
        }
        CtxIcon::Share | CtxIcon::Shortcut => {
            // 方框 + 右上箭头
            p.line_segment(
                [
                    c + vec2(-s * 0.55, -s * 0.15),
                    c + vec2(-s * 0.55, s * 0.55),
                ],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.55, s * 0.55), c + vec2(s * 0.15, s * 0.55)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.15, s * 0.55), c + vec2(s * 0.15, s * 0.1)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.1, -s * 0.55), c + vec2(s * 0.55, -s * 0.55)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.55, -s * 0.55), c + vec2(s * 0.55, s * 0.1)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.55, -s * 0.55), c + vec2(-s * 0.05, s * 0.05)],
                st,
            );
        }
        CtxIcon::Open => {
            // 方框 + 斜箭头（打开）
            p.line_segment(
                [
                    c + vec2(-s * 0.55, -s * 0.15),
                    c + vec2(-s * 0.55, s * 0.55),
                ],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.55, s * 0.55), c + vec2(s * 0.15, s * 0.55)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.15, s * 0.55), c + vec2(s * 0.15, s * 0.1)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.1, -s * 0.55), c + vec2(s * 0.55, -s * 0.55)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.55, -s * 0.55), c + vec2(s * 0.55, s * 0.1)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.55, -s * 0.55), c + vec2(-s * 0.05, s * 0.05)],
                st,
            );
        }
        CtxIcon::Preview => {
            // 文档 + 放大镜
            let doc = Rect::from_center_size(c + vec2(-s * 0.12, 0.0), vec2(s * 1.15, s * 1.35));
            p.rect_stroke(doc, CornerRadius::same(2), st, StrokeKind::Middle);
            p.line_segment(
                [c + vec2(-s * 0.25, -s * 0.25), c + vec2(s * 0.1, -s * 0.25)],
                st,
            );
            p.line_segment([c + vec2(-s * 0.25, 0.0), c + vec2(s * 0.05, 0.0)], st);
            p.circle_stroke(c + vec2(s * 0.35, s * 0.35), s * 0.32, st);
            p.line_segment(
                [c + vec2(s * 0.55, s * 0.55), c + vec2(s * 0.78, s * 0.78)],
                st,
            );
        }
        CtxIcon::Convert => {
            // 双向箭头（转换）
            p.line_segment(
                [
                    c + vec2(-s * 0.62, -s * 0.28),
                    c + vec2(s * 0.62, -s * 0.28),
                ],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.32, -s * 0.55), c + vec2(s * 0.62, -s * 0.28)],
                st,
            );
            p.line_segment([c + vec2(s * 0.32, 0.0), c + vec2(s * 0.62, -s * 0.28)], st);
            p.line_segment(
                [c + vec2(-s * 0.62, s * 0.28), c + vec2(s * 0.62, s * 0.28)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.32, 0.0), c + vec2(-s * 0.62, s * 0.28)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.32, s * 0.55), c + vec2(-s * 0.62, s * 0.28)],
                st,
            );
        }
        CtxIcon::Download => {
            p.line_segment([c + vec2(0.0, -s * 0.62), c + vec2(0.0, s * 0.22)], st);
            p.line_segment(
                [c + vec2(-s * 0.36, -s * 0.14), c + vec2(0.0, s * 0.22)],
                st,
            );
            p.line_segment([c + vec2(s * 0.36, -s * 0.14), c + vec2(0.0, s * 0.22)], st);
            p.line_segment(
                [c + vec2(-s * 0.55, s * 0.36), c + vec2(-s * 0.55, s * 0.6)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.55, s * 0.6), c + vec2(s * 0.55, s * 0.6)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.55, s * 0.6), c + vec2(s * 0.55, s * 0.36)],
                st,
            );
        }
        CtxIcon::Link => {
            // 两节相扣的链环
            p.circle_stroke(c + vec2(-s * 0.28, s * 0.28), s * 0.35, st);
            p.circle_stroke(c + vec2(s * 0.28, -s * 0.28), s * 0.35, st);
            p.line_segment(
                [c + vec2(-s * 0.1, s * 0.1), c + vec2(s * 0.1, -s * 0.1)],
                st,
            );
        }
        CtxIcon::Devices => {
            // 显示器 + 手机
            let mon =
                Rect::from_center_size(c + vec2(-s * 0.16, -s * 0.1), vec2(s * 1.15, s * 0.85));
            p.rect_stroke(mon, CornerRadius::same(1), st, StrokeKind::Middle);
            p.line_segment(
                [c + vec2(-s * 0.16, s * 0.32), c + vec2(-s * 0.16, s * 0.62)],
                st,
            );
            let phone =
                Rect::from_center_size(c + vec2(s * 0.62, s * 0.38), vec2(s * 0.42, s * 0.72));
            p.rect_stroke(phone, CornerRadius::same(1), st, StrokeKind::Middle);
        }
        CtxIcon::History => {
            // 时钟
            p.circle_stroke(c, s * 0.62, st);
            p.line_segment([c, c + vec2(0.0, -s * 0.34)], st);
            p.line_segment([c, c + vec2(s * 0.28, 0.0)], st);
        }
        CtxIcon::Move => {
            p.line_segment([c + vec2(-s * 0.6, 0.0), c + vec2(s * 0.45, 0.0)], st);
            p.line_segment([c + vec2(s * 0.15, -s * 0.32), c + vec2(s * 0.48, 0.0)], st);
            p.line_segment([c + vec2(s * 0.15, s * 0.32), c + vec2(s * 0.48, 0.0)], st);
            p.line_segment(
                [
                    c + vec2(-s * 0.55, -s * 0.55),
                    c + vec2(-s * 0.55, s * 0.55),
                ],
                st,
            );
        }
        CtxIcon::Add => {
            p.line_segment([c + vec2(-s * 0.55, 0.0), c + vec2(s * 0.55, 0.0)], st);
            p.line_segment([c + vec2(0.0, -s * 0.55), c + vec2(0.0, s * 0.55)], st);
        }
        CtxIcon::Tag => {
            let pts = vec![
                c + vec2(-s * 0.62, -s * 0.18),
                c + vec2(-s * 0.15, -s * 0.62),
                c + vec2(s * 0.62, -s * 0.62),
                c + vec2(s * 0.62, s * 0.15),
                c + vec2(s * 0.15, s * 0.62),
                c + vec2(-s * 0.62, s * 0.15),
            ];
            for i in 0..pts.len() {
                p.line_segment([pts[i], pts[(i + 1) % pts.len()]], st);
            }
            p.circle_filled(c + vec2(s * 0.28, -s * 0.28), 1.5, color);
        }
        CtxIcon::Delete => {
            p.line_segment(
                [
                    c + vec2(-s * 0.55, -s * 0.42),
                    c + vec2(s * 0.55, -s * 0.42),
                ],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.2, -s * 0.55), c + vec2(s * 0.2, -s * 0.55)],
                st,
            );
            p.line_segment(
                [
                    c + vec2(-s * 0.42, -s * 0.42),
                    c + vec2(-s * 0.34, s * 0.58),
                ],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.42, -s * 0.42), c + vec2(s * 0.34, s * 0.58)],
                st,
            );
            p.line_segment(
                [c + vec2(-s * 0.34, s * 0.58), c + vec2(s * 0.34, s * 0.58)],
                st,
            );
        }
    }
}

/// 条目右键菜单：顶部快捷操作（复制 / 重命名 / 分享），下方按类型（文件夹 / 文件）展示完整操作。
fn item_context_menu(
    ctx: &egui::Context,
    theme: &Theme,
    menu: &ItemMenuState,
    just_opened: bool,
) -> (Option<ItemMenuAction>, bool) {
    const MENU_W: f32 = 204.0;
    const PAD: f32 = 6.0;
    const ITEM_H: f32 = 30.0;
    const SEP_H: f32 = 9.0;
    let (rows, seps) = if menu.is_dir { (7.0, 4.0) } else { (13.0, 6.0) };
    let est_h = PAD * 2.0 + 54.0 + seps * SEP_H + rows * ITEM_H;
    let screen = ctx.viewport_rect();
    let pos = pos2(
        menu.pos.x.clamp(
            screen.left() + 8.0,
            (screen.right() - MENU_W - 8.0).max(screen.left() + 8.0),
        ),
        menu.pos.y.clamp(
            screen.top() + 8.0,
            (screen.bottom() - est_h - 8.0).max(screen.top() + 8.0),
        ),
    );
    let dark = is_dark(theme);
    let fill = if dark {
        Color32::from_rgb(30, 32, 37)
    } else {
        Color32::WHITE
    };
    let border = if dark {
        Color32::from_rgb(58, 63, 76)
    } else {
        Color32::from_rgb(224, 228, 236)
    };
    let hover_fill = if dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 16)
    } else {
        alpha(theme.accent, 18)
    };
    let sub_id = egui::Id::unique("cloud_item_submenu");
    if just_opened {
        ctx.data_mut(|d| d.remove::<SubState>(sub_id));
    }
    let inner_w = MENU_W - PAD * 2.0;
    let mut action: Option<ItemMenuAction> = None;
    let mut hover_sub: Option<SubState> = None;
    let area = egui::Area::new(egui::Id::unique("cloud_item_context_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(10.0)
                .inner_margin(Margin::same(PAD as i8))
                .shadow(egui::Shadow {
                    offset: [0, 5],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if dark { 110 } else { 40 }),
                })
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    // 顶部三个图标按钮：复制 / 重命名 / 分享
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let bw = (inner_w - 8.0) / 3.0;
                        let mut quick =
                            |ui: &mut Ui, kind: CtxIcon, label: &str, act: ItemMenuAction| {
                                let (r, resp) =
                                    ui.allocate_exact_size(vec2(bw, 54.0), Sense::click());
                                if resp.hovered() {
                                    ui.painter()
                                        .rect_filled(r, CornerRadius::same(7), hover_fill);
                                }
                                let ir = Rect::from_center_size(
                                    pos2(r.center().x, r.top() + 19.0),
                                    vec2(20.0, 20.0),
                                );
                                paint_ctx_icon(ui, ir, kind, theme.text);
                                ui.painter().text(
                                    pos2(r.center().x, r.top() + 40.0),
                                    Align2::CENTER_CENTER,
                                    label,
                                    FontId::proportional(11.5),
                                    theme.text,
                                );
                                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    action = Some(act);
                                }
                            };
                        quick(ui, CtxIcon::Copy, "复制", ItemMenuAction::Copy);
                        quick(ui, CtxIcon::Rename, "重命名", ItemMenuAction::Rename);
                        quick(ui, CtxIcon::Share, "分享", ItemMenuAction::Share);
                    });
                    let sep = |ui: &mut Ui| {
                        let (r, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), SEP_H), Sense::hover());
                        ui.painter().line_segment(
                            [
                                pos2(r.left() + 2.0, r.center().y),
                                pos2(r.right() - 2.0, r.center().y),
                            ],
                            Stroke::new(1.0, hairline(theme)),
                        );
                    };
                    let draw_row = |ui: &mut Ui,
                                    icon: CtxIcon,
                                    label: &str,
                                    arrow: bool,
                                    danger: bool|
                     -> Response {
                        let (r, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), ITEM_H),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(r, CornerRadius::same(6), hover_fill);
                        }
                        let ir = Rect::from_center_size(
                            pos2(r.left() + 16.0, r.center().y),
                            vec2(17.0, 17.0),
                        );
                        let col = if danger && resp.hovered() {
                            RED
                        } else {
                            theme.text
                        };
                        paint_ctx_icon(ui, ir, icon, col);
                        ui.painter().text(
                            pos2(r.left() + 32.0, r.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(13.5),
                            col,
                        );
                        if arrow {
                            let c = pos2(r.right() - 13.0, r.center().y);
                            let st = Stroke::new(1.3, theme.dim);
                            ui.painter()
                                .line_segment([c + vec2(-2.5, -4.0), c + vec2(1.5, 0.0)], st);
                            ui.painter()
                                .line_segment([c + vec2(1.5, 0.0), c + vec2(-2.5, 4.0)], st);
                        }
                        resp.on_hover_cursor(CursorIcon::PointingHand)
                    };

                    sep(ui);
                    if menu.is_dir {
                        let r = draw_row(ui, CtxIcon::Open, "打开", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Open);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Download, "批量下载", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Download);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Move, "移动到", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Move);
                        }
                        let r = draw_row(ui, CtxIcon::CopyTo, "复制到", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::CopyTo);
                        }
                        let r = draw_row(ui, CtxIcon::Add, "添加到", true, false);
                        if r.hovered() || r.clicked() {
                            hover_sub = Some(SubState {
                                kind: SubKind::AddTo,
                                anchor_top: r.rect.top(),
                            });
                        }
                        let r = draw_row(ui, CtxIcon::Tag, "标签", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Tags);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Delete, "删除文件夹", false, true);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Delete);
                        }
                    } else {
                        let r = draw_row(ui, CtxIcon::Open, "打开", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Open);
                        }
                        let r = draw_row(ui, CtxIcon::Preview, "预览", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Preview);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Convert, "导出转换", true, false);
                        if r.hovered() || r.clicked() {
                            hover_sub = Some(SubState {
                                kind: SubKind::Export,
                                anchor_top: r.rect.top(),
                            });
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Download, "下载", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Download);
                        }
                        let r = draw_row(ui, CtxIcon::Link, "复制链接", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::CopyLink);
                        }
                        let r = draw_row(ui, CtxIcon::Devices, "其他设备查看", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::OtherDevice);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::History, "历史版本", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::History);
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Move, "移动到", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Move);
                        }
                        let r = draw_row(ui, CtxIcon::CopyTo, "复制到", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::CopyTo);
                        }
                        let r = draw_row(ui, CtxIcon::Add, "添加到", true, false);
                        if r.hovered() || r.clicked() {
                            hover_sub = Some(SubState {
                                kind: SubKind::AddTo,
                                anchor_top: r.rect.top(),
                            });
                        }
                        let r = draw_row(ui, CtxIcon::Tag, "标签", false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Tags);
                        }
                        let r = draw_row(ui, CtxIcon::Shortcut, "添加快捷方式到", true, false);
                        if r.hovered() || r.clicked() {
                            hover_sub = Some(SubState {
                                kind: SubKind::Shortcut,
                                anchor_top: r.rect.top(),
                            });
                        }
                        sep(ui);
                        let r = draw_row(ui, CtxIcon::Delete, "删除文件", false, true);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Delete);
                        }
                    }
                });
        });
    let main_rect = area.response.rect;

    // 子菜单（导出转换 / 添加到 / 添加快捷方式到）
    let prev_sub: Option<SubState> = ctx.data(|d| d.get_temp::<SubState>(sub_id));
    let active_sub = hover_sub.or(prev_sub);
    let mut sub_rect: Option<Rect> = None;
    if let Some(st) = active_sub {
        ctx.data_mut(|d| d.insert_temp(sub_id, st));
        const SUB_W: f32 = 168.0;
        const SUB_PAD: f32 = 6.0;
        const SUB_ITEM_H: f32 = 30.0;
        let sub_h = match st.kind {
            SubKind::Export => SUB_PAD * 2.0 + SUB_ITEM_H * 2.0,
            SubKind::AddTo => SUB_PAD * 2.0 + SUB_ITEM_H,
            SubKind::Shortcut => SUB_PAD * 2.0 + SUB_ITEM_H * 2.0,
        };
        let sx =
            (main_rect.right() - 3.0).min((screen.right() - SUB_W - 8.0).max(screen.left() + 8.0));
        let sy = st.anchor_top.clamp(
            screen.top() + 8.0,
            (screen.bottom() - sub_h - 8.0).max(screen.top() + 8.0),
        );
        let sub_area = egui::Area::new(egui::Id::unique("cloud_item_submenu_area"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(sx, sy))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(fill)
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(10.0)
                    .inner_margin(Margin::same(SUB_PAD as i8))
                    .shadow(egui::Shadow {
                        offset: [0, 5],
                        blur: 16,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(
                            0,
                            0,
                            0,
                            if dark { 110 } else { 40 },
                        ),
                    })
                    .show(ui, |ui| {
                        ui.set_width(SUB_W - SUB_PAD * 2.0);
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        let draw_sub_row = |ui: &mut Ui, label: &str| -> bool {
                            let (r, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), SUB_ITEM_H),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.painter()
                                    .rect_filled(r, CornerRadius::same(6), hover_fill);
                            }
                            ui.painter().text(
                                pos2(r.left() + 14.0, r.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(13.0),
                                theme.text,
                            );
                            resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                        };
                        match st.kind {
                            SubKind::Export => {
                                if draw_sub_row(ui, "导出为 HTML…") {
                                    action = Some(ItemMenuAction::ExportHtml);
                                }
                                if draw_sub_row(ui, "导出为纯文本…") {
                                    action = Some(ItemMenuAction::ExportTxt);
                                }
                            }
                            SubKind::AddTo => {
                                if draw_sub_row(ui, "同步文件夹…") {
                                    action = Some(ItemMenuAction::AddToSync);
                                }
                            }
                            SubKind::Shortcut => {
                                if draw_sub_row(ui, "云盘快捷访问") {
                                    action = Some(ItemMenuAction::ShortcutPin);
                                }
                                if draw_sub_row(ui, "桌面") {
                                    action = Some(ItemMenuAction::ShortcutDesktop);
                                }
                            }
                        }
                    });
            });
        sub_rect = Some(sub_area.response.rect);
    }

    let mut keep = true;
    if !just_opened {
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let outside = ctx.input(|i| i.pointer.any_pressed())
            && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| {
                !main_rect.contains(p) && !sub_rect.is_some_and(|r| r.contains(p))
            });
        if esc || outside {
            keep = false;
        }
    }
    if action.is_some() {
        keep = false;
    }
    if !keep {
        ctx.data_mut(|d| d.remove::<SubState>(sub_id));
    }
    (action, keep)
}

/// 云盘页弹窗：移动到 / 复制到 目标选择、删除确认、标签编辑。
/// 编辑器标签页首次手动上传本地文档时，全应用范围显示的「上传到」确认面板。
/// 默认填充设置里的默认同步目录，用户可改到任意云盘文件夹或现场新建。
pub fn tab_upload_dialog(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    let Some(dlg) = state.tab_upload_dialog.clone() else {
        return;
    };
    let mut open = true;
    let mut cancel = false;
    let mut confirm = false;
    let mut target = dlg.target_parent.clone();
    let mut new_folder = dlg.new_folder.clone();
    let mut new_fresh = dlg.new_folder_fresh;
    let mut create_folder: Option<String> = None;
    let choices = state.folder_choices.clone();
    let loading = state.folder_choices_loading;
    egui::Window::new("上传到云盘")
        .id(egui::Id::unique("cloud_tab_upload_dialog"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(440.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(
                RichText::new(format!("要上传：「{}」", dlg.name))
                    .size(13.0)
                    .color(theme.text),
            );
            ui.add_space(4.0);
            let target_label = if target.is_empty() {
                "根目录".to_string()
            } else {
                format!("根目录 / {}", target.replace('/', " / "))
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new("目标位置：").size(12.0).color(theme.dim));
                ui.label(
                    RichText::new(target_label)
                        .size(12.0)
                        .strong()
                        .color(theme.accent),
                );
            });
            ui.add_space(8.0);
            if loading {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(14.0).color(theme.accent));
                    ui.label(
                        RichText::new("正在读取云盘目录…")
                            .size(12.0)
                            .color(theme.dim),
                    );
                });
            }
            egui::ScrollArea::vertical()
                .id_salt("cloud_tab_upload_folders")
                .max_height(200.0)
                .show(ui, |ui| {
                    if ui.selectable_label(target.is_empty(), "根目录").clicked() {
                        target.clear();
                    }
                    for f in &choices {
                        let depth = f.matches('/').count();
                        let name = f.rsplit('/').next().unwrap_or(f.as_str());
                        let pad = "    ".repeat(depth);
                        let label = format!("{pad}{name}");
                        if ui.selectable_label(target == *f, label).clicked() {
                            target = f.clone();
                        }
                    }
                });
            ui.add_space(6.0);
            if btn(
                ui,
                theme,
                icons,
                Some("ui:add"),
                "在此新建文件夹",
                BtnStyle::Secondary,
                26.0,
            )
            .clicked()
            {
                new_folder = Some(String::new());
                new_fresh = true;
            }
            if let Some(mut nf) = new_folder.clone() {
                let mut cancel_nf = false;
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut nf)
                            .hint_text("新文件夹名称")
                            .desired_width(220.0),
                    );
                    if new_fresh {
                        resp.request_focus();
                        new_fresh = false;
                    }
                    let submitted =
                        resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (btn(ui, theme, icons, None, "创建", BtnStyle::Primary, 26.0).clicked()
                        || submitted)
                        && !nf.trim().is_empty()
                    {
                        create_folder = Some(nf.trim().to_string());
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 26.0).clicked() {
                        cancel_nf = true;
                    }
                });
                if cancel_nf {
                    new_folder = None;
                    new_fresh = false;
                } else if create_folder.is_none() {
                    new_folder = Some(nf);
                }
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new("上传后，这篇文档之后的自动同步会继续更新这里选中的云端文件。")
                    .size(11.5)
                    .color(theme.dim),
            );
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn(ui, theme, icons, None, "上传到此处", BtnStyle::Primary, 30.0).clicked() {
                    confirm = true;
                }
                if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                    cancel = true;
                }
            });
        });
    if !open || cancel {
        state.tab_upload_dialog = None;
    } else if let Some(d) = state.tab_upload_dialog.as_mut() {
        d.target_parent = target.clone();
        d.new_folder = new_folder.clone();
        d.new_folder_fresh = new_fresh;
        if let Some(name) = create_folder {
            let _ = state.create_folder_in_tab_upload_dialog(&name);
        } else if confirm {
            state.confirm_tab_upload_dialog();
        }
    }
}

fn cloud_dialogs(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    // 上传到文件夹（手动上传确认）
    if let Some(dlg) = state.upload_dialog.clone() {
        let mut open = true;
        let mut cancel = false;
        let mut confirm = false;
        let mut target = dlg.target_parent.clone();
        let mut keep_root = dlg.keep_root_folder;
        let mut conflict = dlg.conflict;
        let mut new_folder = dlg.new_folder.clone();
        let mut new_fresh = dlg.new_folder_fresh;
        let mut create_folder: Option<String> = None;
        let choices = state.folder_choices.clone();
        let loading = state.folder_choices_loading;
        let has_dir = dlg.sources.iter().any(|p| p.is_dir());
        let file_count = dlg
            .sources
            .iter()
            .filter(|p| p.is_file())
            .count();
        let dir_count = dlg.sources.iter().filter(|p| p.is_dir()).count();
        let summary = if has_dir {
            if dir_count == 1 && file_count == 0 {
                let name = dlg
                    .sources
                    .first()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "文件夹".into());
                format!("文件夹「{name}」")
            } else {
                format!("{file_count} 个文件、{dir_count} 个文件夹")
            }
        } else {
            format!("{file_count} 个文件")
        };
        egui::Window::new("上传到文件夹")
            .id(egui::Id::unique("cloud_upload_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(460.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(
                    RichText::new(format!("要上传：{summary}"))
                        .size(13.0)
                        .color(theme.text),
                );
                ui.add_space(4.0);
                let target_label = if target.is_empty() {
                    "根目录".to_string()
                } else {
                    format!("根目录 / {}", target.replace('/', " / "))
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("目标位置：").size(12.0).color(theme.dim));
                    ui.label(
                        RichText::new(target_label)
                            .size(12.0)
                            .strong()
                            .color(theme.accent),
                    );
                });
                ui.add_space(8.0);
                if loading {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(theme.accent));
                        ui.label(
                            RichText::new("正在读取云盘目录…")
                                .size(12.0)
                                .color(theme.dim),
                        );
                    });
                }
                egui::ScrollArea::vertical()
                    .id_salt("cloud_upload_folders")
                    .max_height(210.0)
                    .show(ui, |ui| {
                        if ui.selectable_label(target.is_empty(), "根目录").clicked() {
                            target.clear();
                        }
                        for f in &choices {
                            let depth = f.matches('/').count();
                            let name = f.rsplit('/').next().unwrap_or(f.as_str());
                            let pad = "    ".repeat(depth);
                            let label = format!("{pad}{name}");
                            if ui.selectable_label(target == *f, label).clicked() {
                                target = f.clone();
                            }
                        }
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if btn(
                        ui,
                        theme,
                        icons,
                        Some("ui:add"),
                        "在此新建文件夹",
                        BtnStyle::Secondary,
                        26.0,
                    )
                    .clicked()
                    {
                        new_folder = Some(String::new());
                        new_fresh = true;
                    }
                });
                if let Some(mut nf) = new_folder.clone() {
                    let mut cancel_nf = false;
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut nf)
                                .hint_text("新文件夹名称")
                                .desired_width(220.0),
                        );
                        if new_fresh {
                            resp.request_focus();
                            new_fresh = false;
                        }
                        let submitted =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if (btn(ui, theme, icons, None, "创建", BtnStyle::Primary, 26.0).clicked()
                            || submitted)
                            && !nf.trim().is_empty()
                        {
                            create_folder = Some(nf.trim().to_string());
                        }
                        if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 26.0)
                            .clicked()
                        {
                            cancel_nf = true;
                        }
                    });
                    if cancel_nf {
                        new_folder = None;
                        new_fresh = false;
                    } else if create_folder.is_none() {
                        new_folder = Some(nf);
                    }
                }
                ui.add_space(8.0);
                if has_dir {
                    ui.checkbox(
                        &mut keep_root,
                        "保留本地文件夹名称（例如上传「项目A」会放到 目标/项目A/…）",
                    );
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("同名文件：").size(12.0).color(theme.dim));
                    egui::ComboBox::from_id_salt("cloud_upload_conflict")
                        .width(150.0)
                        .selected_text(match conflict {
                            UploadConflictPolicy::KeepBoth => "保留两者（自动编号）",
                            UploadConflictPolicy::Overwrite => "覆盖已有文件",
                            UploadConflictPolicy::Skip => "跳过这些文件",
                        })
                        .show_ui(ui, |ui| {
                            for (p, label) in [
                                (UploadConflictPolicy::KeepBoth, "保留两者（自动编号）"),
                                (UploadConflictPolicy::Overwrite, "覆盖已有文件"),
                                (UploadConflictPolicy::Skip, "跳过这些文件"),
                            ] {
                                if ui.selectable_label(conflict == p, label).clicked() {
                                    conflict = p;
                                }
                            }
                        });
                });
                if state.is_official_active() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("官方云盘仅支持 Markdown 文件，其他格式会自动跳过。")
                            .size(11.5)
                            .color(theme.dim),
                    );
                }
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, theme, icons, None, "上传到此处", BtnStyle::Primary, 30.0)
                        .clicked()
                    {
                        confirm = true;
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked()
                    {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            state.upload_dialog = None;
        } else {
            // 先写回本帧在弹窗里的修改，再执行创建文件夹 / 确认上传等动作。
            if let Some(d) = state.upload_dialog.as_mut() {
                d.target_parent = target.clone();
                d.keep_root_folder = keep_root;
                d.conflict = conflict;
                d.new_folder = new_folder.clone();
                d.new_folder_fresh = new_fresh;
            }
            if let Some(name) = create_folder {
                let _ = state.create_folder_in_upload_dialog(&name);
            } else if confirm {
                state.confirm_upload_dialog();
            }
        }
    }

    // 移动到 / 复制到
    if let Some(dlg) = state.transfer_dialog.clone() {
        let mut open = true;
        let mut target = dlg.target.clone();
        let mut confirm = false;
        let mut cancel = false;
        let choices = state.folder_choices.clone();
        let loading = state.folder_choices_loading;
        let src_prefix = format!("{}/", dlg.source_rel);
        let title = match dlg.mode {
            TransferMode::Move => "移动到",
            TransferMode::Copy => "复制到",
        };
        egui::Window::new(title)
            .id(egui::Id::unique("cloud_transfer_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(420.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new(format!("选择「{}」的目标文件夹", dlg.name))
                        .size(13.0)
                        .color(theme.text),
                );
                ui.add_space(8.0);
                if loading {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(16.0).color(theme.accent));
                        ui.label(
                            RichText::new("正在读取云盘目录…")
                                .size(12.0)
                                .color(theme.dim),
                        );
                    });
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("cloud_transfer_folders")
                        .max_height(220.0)
                        .show(ui, |ui| {
                            let root_selected = target.is_empty();
                            if ui
                                .selectable_label(root_selected, "根目录（云盘根）")
                                .clicked()
                            {
                                target.clear();
                            }
                            for f in &choices {
                                if dlg.is_dir
                                    && (*f == dlg.source_rel || f.starts_with(&src_prefix))
                                {
                                    continue;
                                }
                                let selected = target == *f;
                                if ui.selectable_label(selected, f).clicked() {
                                    target = f.clone();
                                }
                            }
                        });
                }
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ok_label = if dlg.mode == TransferMode::Move {
                        "移动到这里"
                    } else {
                        "复制到这里"
                    };
                    if btn(ui, theme, icons, None, ok_label, BtnStyle::Primary, 30.0).clicked() {
                        confirm = true;
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            state.transfer_dialog = None;
        } else if confirm {
            state.confirm_transfer(target);
        } else if let Some(d) = state.transfer_dialog.as_mut() {
            d.target = target;
        }
    }

    // 删除确认
    if let Some(dlg) = state.delete_dialog.clone() {
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new(if dlg.is_dir {
            "删除文件夹"
        } else {
            "删除文件"
        })
        .id(egui::Id::unique("cloud_delete_dialog"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(360.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(
                RichText::new(format!("确定删除「{}」吗？", dlg.name))
                    .size(13.0)
                    .strong()
                    .color(theme.text),
            );
            ui.add_space(4.0);
            let desc = if dlg.is_dir {
                "文件夹及其中所有内容都会从云端删除（历史版本仍保留）。"
            } else {
                "文件会从云端删除，历史版本仍保留。"
            };
            ui.label(RichText::new(desc).size(12.0).color(theme.dim));
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn(
                    ui,
                    theme,
                    icons,
                    None,
                    "确认删除",
                    BtnStyle::DangerSoft,
                    30.0,
                )
                .clicked()
                {
                    confirm = true;
                }
                if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                    cancel = true;
                }
            });
        });
        if !open || cancel {
            state.delete_dialog = None;
        } else if confirm {
            state.delete_dialog = None;
            state.delete_entry(&dlg.file_id);
        }
    }

    // 标签编辑
    if let Some(dlg) = state.tag_dialog.clone() {
        let mut open = true;
        let mut draft = dlg.draft.clone();
        let mut save = false;
        let mut cancel = false;
        egui::Window::new("标签")
            .id(egui::Id::unique("cloud_tag_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(380.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(
                    RichText::new(format!("为「{}」设置标签", dlg.name))
                        .size(13.0)
                        .color(theme.text),
                );
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::singleline(&mut draft)
                        .hint_text("多个标签用空格或逗号分隔，例如：工作 重要")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("标签仅保存在本机（~/.markd/cloud/tags.json），不会写入云端。")
                        .size(11.0)
                        .color(theme.dim),
                );
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, theme, icons, None, "保存", BtnStyle::Primary, 30.0).clicked() {
                        save = true;
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            state.tag_dialog = None;
        } else if save {
            state.tag_dialog = None;
            state.save_tags(&dlg.file_id, &draft);
        } else if let Some(d) = state.tag_dialog.as_mut() {
            d.draft = draft;
        }
    }

    // 历史版本列表
    if let Some(dlg) = state.history_dialog.clone() {
        let mut open = true;
        let mut preview_req: Option<i64> = None;
        egui::Window::new(format!("历史版本 · {}", dlg.name))
            .id(egui::Id::unique("cloud_history_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(440.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                if dlg.loading {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(16.0).color(theme.accent));
                        ui.label(RichText::new("正在读取历史版本…").size(12.0).color(theme.dim));
                    });
                } else if let Some(err) = &dlg.error {
                    ui.label(RichText::new(err).size(12.5).color(RED));
                    ui.add_space(4.0);
                    ui.label(RichText::new("自定义云盘（本地目录 / WebDAV / S3 / SFTP）会把历史版本保存在 .markd/versions/ 下。").size(11.0).color(theme.dim));
                } else if dlg.versions.is_empty() {
                    ui.label(RichText::new("这个文件还没有历史版本").size(12.5).color(theme.dim));
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("cloud_history_list")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            for v in &dlg.versions {
                                let (rect, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 38.0),
                                    Sense::click(),
                                );
                                if resp.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(6),
                                        alpha(theme.accent, if is_dark(theme) { 26 } else { 16 }),
                                    );
                                }
                                let time = chrono::DateTime::from_timestamp_millis(v.updated_at_ms)
                                    .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
                                    .unwrap_or_else(|| "—".to_string());
                                ui.painter().text(
                                    pos2(rect.left() + 10.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    format!("r{}", v.rev),
                                    FontId::proportional(13.0),
                                    theme.text,
                                );
                                ui.painter().text(
                                    pos2(rect.left() + 72.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    time,
                                    FontId::proportional(12.0),
                                    theme.dim,
                                );
                                ui.painter().text(
                                    pos2(rect.left() + 220.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    human_size(v.size),
                                    FontId::proportional(12.0),
                                    theme.dim,
                                );
                                ui.painter().text(
                                    pos2(rect.right() - 12.0, rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    "查看",
                                    FontId::proportional(12.5),
                                    theme.accent,
                                );
                                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    preview_req = Some(v.rev);
                                }
                            }
                        });
                }
            });
        if let Some(rev) = preview_req {
            state.preview_title = Some(format!("{} · 历史版本 r{rev}", dlg.name));
            state.read_version(&dlg.file_id, rev);
        }
        if !open {
            state.history_dialog = None;
        }
    }
}

// ---------------------------------------------------------------------------
// 列表内「新建文件夹」行
// ---------------------------------------------------------------------------

/// 列表顶部原地出现的「新建文件 / 新建文件夹」行：图标 + 自动聚焦/全选的名称输入框 +
/// 时间列 + 操作列（创建 / 取消）。回车或点「创建」提交，Esc 或点「取消」关闭。
fn new_entry_inline_row(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
    is_dir: bool,
    name: String,
    row_w: f32,
    cols: &Cols,
) {
    let (rect, row_resp) = ui.allocate_exact_size(vec2(row_w, ROW_H), Sense::hover());
    // 整行浅强调色底，明确这是「正在新增」的条目
    ui.painter().rect_filled(
        rect.shrink2(vec2(5.0, 1.5)),
        CornerRadius::same(8),
        alpha(theme.accent, if is_dark(theme) { 26 } else { 12 }),
    );
    let _ = row_resp;

    // 图标：文件夹 / Markdown 文件
    let icon_rect = Rect::from_center_size(
        pos2(rect.left() + PAD_X + 10.0, rect.center().y),
        vec2(20.0, 20.0),
    );
    if is_dir {
        icons.paint_ui(ui, icon_rect, "arch:folder-4-line", 19.0, theme.accent);
    } else {
        icons.paint_color_icon(ui, icon_rect, "arch:markdown");
    }

    // 名称输入框：占满名称列（至少 160 宽）
    let box_l = rect.left() + PAD_X + 26.0;
    let box_r = (rect.left() + cols.size_x - 12.0).max(box_l + 160.0);
    let box_rect = Rect::from_min_max(
        pos2(box_l, rect.center().y - 14.0),
        pos2(box_r, rect.center().y + 14.0),
    );
    ui.painter()
        .rect_filled(box_rect, CornerRadius::same(7), surface(theme));
    let inner = box_rect.shrink2(vec2(8.0, 1.0));

    let mut buf = name;
    let mut submit = false;
    let mut cancel = false;
    let focused;
    {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.style_mut().visuals.weak_text_color = Some(theme.dim);
        let resp = child.add(
            egui::TextEdit::singleline(&mut buf)
                .frame(egui::Frame::NONE)
                .margin(Margin::same(0))
                .font(FontId::proportional(13.5))
                .text_color(theme.text)
                .min_size(vec2(inner.width(), inner.height()))
                .align(Align2::LEFT_CENTER)
                .desired_width(f32::INFINITY)
                .hint_text(
                    RichText::new(if is_dir {
                        "新建文件夹"
                    } else {
                        "新建文件.md"
                    })
                    .size(13.5)
                    .color(theme.dim),
                ),
        );
        let mut has_focus = resp.has_focus();
        let fresh = if is_dir {
            state.inline.new_folder_fresh
        } else {
            state.inline.new_file_fresh
        };
        if fresh {
            // 打开首帧：聚焦并把默认名称整体选中，直接打字即可替换
            resp.request_focus();
            let id = resp.id;
            let n = buf.chars().count();
            let mut ts = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            ts.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(n),
            )));
            ts.store(ui.ctx(), id);
            if is_dir {
                state.inline.new_folder_fresh = false;
            } else {
                state.inline.new_file_fresh = false;
            }
            has_focus = true;
        }
        focused = has_focus;
        if has_focus && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
        }
        if has_focus && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
    }
    ui.painter().rect_stroke(
        box_rect,
        CornerRadius::same(7),
        Stroke::new(1.0, if focused { theme.accent } else { theme.border }),
        StrokeKind::Inside,
    );

    // 大小列：—
    ui.painter().text(
        pos2(rect.left() + cols.size_x, rect.center().y),
        Align2::LEFT_CENTER,
        "—",
        FontId::proportional(12.5),
        theme.dim,
    );
    // 修改时间列：今天 HH:MM
    let now_text = format!("今天 {}", chrono::Local::now().format("%H:%M"));
    ui.painter().text(
        pos2(rect.left() + cols.time_x, rect.center().y),
        Align2::LEFT_CENTER,
        now_text,
        FontId::proportional(12.5),
        theme.dim,
    );
    // 状态列：「新建」小胶囊
    {
        let g = ui.painter().layout_no_wrap(
            "新建".to_string(),
            FontId::proportional(11.5),
            theme.accent,
        );
        let pill = Rect::from_min_size(
            pos2(rect.left() + cols.status_x, rect.center().y - 10.0),
            vec2(g.size().x + 18.0, 20.0),
        );
        ui.painter().rect_filled(
            pill,
            CornerRadius::same(10),
            alpha(theme.accent, if is_dark(theme) { 44 } else { 26 }),
        );
        ui.painter().galley(
            pos2(pill.left() + 9.0, pill.center().y - g.size().y * 0.5),
            g,
            theme.accent,
        );
    }

    // 操作列：创建 / 取消（右对齐，和普通行一致）
    let act_rect = Rect::from_min_max(
        pos2(rect.left() + cols.actions_x - 4.0, rect.top()),
        pos2(rect.right() - PAD_X + 6.0, rect.bottom()),
    );
    {
        let mut act_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(act_rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        act_ui.spacing_mut().item_spacing.x = 4.0;
        if btn(
            &mut act_ui,
            theme,
            icons,
            None,
            "创建",
            BtnStyle::Primary,
            26.0,
        )
        .clicked()
        {
            submit = true;
        }
        if btn(
            &mut act_ui,
            theme,
            icons,
            None,
            "取消",
            BtnStyle::Ghost,
            26.0,
        )
        .clicked()
        {
            cancel = true;
        }
    }

    if cancel {
        if is_dir {
            state.inline.new_folder = None;
            state.inline.new_folder_fresh = false;
        } else {
            state.inline.new_file = None;
            state.inline.new_file_fresh = false;
        }
        return;
    }
    if submit {
        let mut trimmed = buf.trim().to_string();
        if !is_dir {
            // 新建文件统一落在 Markdown 扩展名上，便于创建后直接打开
            let lower = trimmed.to_ascii_lowercase();
            if !lower.ends_with(".md") && !lower.ends_with(".markdown") {
                trimmed.push_str(".md");
            }
        }
        let invalid = trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case(".md")
            || trimmed.chars().count() > 120
            || trimmed.contains('/')
            || trimmed.contains('\\');
        if invalid {
            // 名称不合法：留在原地让用户修改（与云端校验口径一致）
            if is_dir {
                state.inline.new_folder = Some(buf);
            } else {
                state.inline.new_file = Some(buf);
            }
        } else if is_dir {
            state.create_folder(trimmed);
        } else {
            state.create_file(trimmed);
        }
        return;
    }
    if is_dir {
        state.inline.new_folder = Some(buf);
    } else {
        state.inline.new_file = Some(buf);
    }
}

#[cfg(test)]
mod link_encode_tests {
    use super::encode_link_path;

    #[test]
    fn encode_link_path_preserves_chinese_utf8() {
        let rel = "资料/day03-LangChain与向量数据库.md";
        assert_eq!(encode_link_path(rel), rel);
        assert!(encode_link_path(rel).chars().any(|c| c == '与'));
    }

    #[test]
    fn encode_link_path_escapes_reserved_chars_only() {
        assert_eq!(
            encode_link_path("笔记/a b#c?d%e/中文.md"),
            "笔记/a%20b%23c%3Fd%25e/中文.md"
        );
    }
}
