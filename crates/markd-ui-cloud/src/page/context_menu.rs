//! 云盘空白处与条目右键菜单。

use super::style::*;
use super::*;
use markd_core_cloud::model::is_markdown_name;

#[derive(Clone, Copy)]
pub(super) enum BlankMenuAction {
    Paste,
    NewFile,
    UploadFile,
    UploadFolder,
    Refresh,
}

/// 列表空白处右键菜单：新建文件 / 上传文件 / 上传文件夹 / 刷新。
/// 返回 (选中的动作, 菜单是否保持打开)。
/// 右键「输出转换」：选择保存位置后请求云端内容并转换写出。
pub(super) fn export_cloud_file(
    menu: &ItemMenuState,
    format: ExportFormat,
    state: &mut CloudUiState,
) {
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
pub(super) fn encode_link_path(rel: &str) -> String {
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
pub(super) fn create_desktop_shortcut(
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

pub(super) fn blank_context_menu(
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
pub(super) enum ItemMenuAction {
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
    Favorite,
    ShortcutPin,
    ShortcutDesktop,
    AiSummary,
    AiOrganize,
    Delete,
}

#[derive(Clone, Copy)]
pub(super) enum CtxIcon {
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
    Ai,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SubKind {
    Export,
    AddTo,
    Shortcut,
}

/// 子菜单展开状态（跨帧记住，避免指针移入子菜单时主菜单行失去 hover 导致闪退）。
#[derive(Clone, Copy)]
pub(super) struct SubState {
    kind: SubKind,
    anchor_top: f32,
}

/// 自绘右键菜单小图标（线性风格，避免引入额外图标资源）。
pub(super) fn paint_ctx_icon(ui: &Ui, rect: Rect, kind: CtxIcon, color: Color32) {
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
        CtxIcon::Ai => {
            // 四角星闪光
            p.line_segment([c + vec2(0.0, -s * 0.65), c + vec2(0.0, s * 0.65)], st);
            p.line_segment([c + vec2(-s * 0.65, 0.0), c + vec2(s * 0.65, 0.0)], st);
            p.line_segment(
                [c + vec2(-s * 0.34, -s * 0.34), c + vec2(s * 0.34, s * 0.34)],
                st,
            );
            p.line_segment(
                [c + vec2(s * 0.34, -s * 0.34), c + vec2(-s * 0.34, s * 0.34)],
                st,
            );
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
pub(super) fn item_context_menu(
    ctx: &egui::Context,
    theme: &Theme,
    menu: &ItemMenuState,
    just_opened: bool,
    is_favorite: bool,
) -> (Option<ItemMenuAction>, bool) {
    const MENU_W: f32 = 204.0;
    const PAD: f32 = 6.0;
    const ITEM_H: f32 = 30.0;
    const SEP_H: f32 = 9.0;
    let (rows, seps) = if menu.is_dir {
        (8.0, 4.0)
    } else if is_markdown_name(&menu.name) {
        (16.0, 7.0)
    } else {
        (14.0, 6.0)
    };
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
                        let fav_label = if is_favorite {
                            "取消收藏"
                        } else {
                            "收藏"
                        };
                        let r = draw_row(ui, CtxIcon::Shortcut, fav_label, false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Favorite);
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
                        if is_markdown_name(&menu.name) {
                            let r = draw_row(ui, CtxIcon::Ai, "AI 总结（本地副本）", false, false);
                            if r.clicked() {
                                action = Some(ItemMenuAction::AiSummary);
                            }
                            let r = draw_row(ui, CtxIcon::Ai, "AI 整理标题与标签", false, false);
                            if r.clicked() {
                                action = Some(ItemMenuAction::AiOrganize);
                            }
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
                        let fav_label = if is_favorite {
                            "取消收藏"
                        } else {
                            "收藏"
                        };
                        let r = draw_row(ui, CtxIcon::Shortcut, fav_label, false, false);
                        if r.clicked() {
                            action = Some(ItemMenuAction::Favorite);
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
