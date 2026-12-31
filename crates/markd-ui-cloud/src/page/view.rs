//! 云盘整页入口与顶部区域：工具条、搜索、同步横幅、云盘切换与面包屑。

use super::dialogs::*;
use super::empty_state::*;
use super::file_list::*;
use super::scope::*;
use super::settings::*;
use super::share_space::share_space_dialog;
use super::style::*;
use super::*;

/// 首页右侧的 Markd 云盘整页。
pub fn cloud_page(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) -> Vec<CloudPageAction> {
    let mut actions = Vec::new();
    let pal = DrivePal::new(theme);
    let page_w = ui.available_width().max(320.0);
    let page_h = ui.available_height().max(200.0);
    ui.set_width(page_w);

    // 页面底色：--bg + 顶部两团极淡的紫 / 蓝径向光晕（对应设计稿 body 背景）。
    let bg_rect = ui.available_rect_before_wrap();
    ui.painter()
        .rect_filled(bg_rect.expand2(vec2(0.0, page_h)), 0.0, pal.bg);
    if !is_dark(theme) {
        ui.painter().circle_filled(
            pos2(bg_rect.left() + page_w * 0.12, bg_rect.top() - 40.0),
            360.0,
            Color32::from_rgba_unmultiplied(124, 92, 255, 14),
        );
        ui.painter().circle_filled(
            pos2(bg_rect.left() + page_w * 0.92, bg_rect.top() - 30.0),
            320.0,
            Color32::from_rgba_unmultiplied(37, 99, 235, 14),
        );
    }

    // 顶部通栏（设计稿 .topbar）。
    header_bar(ui, theme, icons, state, &mut actions);

    let narrow = page_w <= 760.0;
    let pad_x = if narrow { 14.0 } else { 20.0 };
    let side = ((page_w - 940.0) * 0.5).max(0.0) + pad_x;
    let inner_w = (page_w - side * 2.0).max(280.0);
    egui::Frame::new()
        .inner_margin(Margin {
            left: 0,
            right: 0,
            top: 18,
            bottom: 30,
        })
        .show(ui, |ui| {
            ui.set_width(page_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.add_space(side);
                ui.vertical(|ui| {
            ui.set_width(inner_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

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
                ui.add_space(10.0);
            }

            if let Some(err) = state.last_error.clone() {
                let mut dismiss = false;
                banner(ui, theme, RED, &err, Some(&mut dismiss));
                if dismiss {
                    state.last_error = None;
                }
                ui.add_space(10.0);
            }
            if let Some(notice) = state.last_notice.clone() {
                if !notice.is_empty() && !notice.starts_with("已同步") {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        icons.paint_ui(ui, rect.shrink(2.0), "arch:clipboard-line", 13.0, GREEN);
                        ui.add_space(2.0);
                        ui.label(RichText::new(&notice).size(12.5).color(pal.secondary));
                    });
                    ui.add_space(10.0);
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
            let can_operate = !state.is_read_only_view();

            // 云盘页快捷键（焦点不在输入框时）：⌘/Ctrl+A 全选，Delete 批量删除，Esc 取消多选。
            if !ui.ctx().egui_wants_keyboard_input() {
                let (cmd, select_all, delete_pressed, esc) = ui.ctx().input(|i| {
                    (
                        i.modifiers.command || i.modifiers.ctrl,
                        (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::A),
                        i.key_pressed(egui::Key::Delete)
                            || ((i.modifiers.command || i.modifiers.ctrl)
                                && i.key_pressed(egui::Key::Backspace)),
                        i.key_pressed(egui::Key::Escape),
                    )
                });
                let _ = cmd;
                if esc && (!state.batch_selected.is_empty() || state.batch_delete_dialog.is_some()) {
                    state.clear_batch_selection();
                    state.batch_delete_dialog = None;
                }
                if select_all && state.cloud_scope != CloudScope::Trash {
                    for f in state.files.clone() {
                        state.batch_selected.insert(f.file_id);
                    }
                }
                if delete_pressed
                    && !state.batch_selected.is_empty()
                    && state.cloud_scope != CloudScope::Trash
                    && state.batch_delete_dialog.is_none()
                {
                    state.open_batch_delete_dialog();
                }
            }

            // 操作工具栏（上传文件 / 上传文件夹 / 新建文件夹 + 搜索 + 视图切换）
            drive_toolbar(ui, &pal, state, can_operate);
            ui.add_space(10.0);
            drive_scope_bar(ui, &pal, state);

            // 同步提示条
            drive_sync_notice(ui, &pal, state);
            ui.add_space(14.0);

            // 子目录面包屑（根目录不显示，对应设计稿根目录布局）
            if !state.cwd.is_empty() {
                path_bar(ui, theme, state);
                ui.add_space(8.0);
            }

            if state.cloud_scope == CloudScope::Trash {
                drive_trash_area(ui, theme, &pal, state, can_operate);
            } else {
                drive_list_area(ui, theme, icons, &pal, state, can_operate);
            }
                });
            });
        });
    cloud_dialogs(ui.ctx(), theme, icons, state);
    cloud_enhancement_dialogs(ui.ctx(), theme, icons, state);
    sync_detail_dialog(ui.ctx(), theme, icons, state);
    share_space_dialog(ui.ctx(), theme, state);
    if state.folder_panel_open {
        cloud_settings_window(ui.ctx(), theme, icons, state);
    }
    actions
}

/// 工具栏：左侧三枚操作按钮，右侧搜索框 + 列表 / 网格分段切换。
pub(super) fn drive_toolbar(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
) {
    let full_w = ui.available_width();
    let not_ready_notice = state
        .is_read_only_notice()
        .unwrap_or("云盘尚未就绪，请先完成初始化");
    let narrow = full_w < 640.0;

    if narrow {
        drive_toolbar_left(ui, pal, state, can_operate, not_ready_notice);
        ui.add_space(9.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                drive_view_switcher(ui, pal, state);
                ui.add_space(7.0);
                drive_search_box(ui, pal, state);
            });
        });
    } else {
        ui.horizontal(|ui| {
            drive_toolbar_left(ui, pal, state, can_operate, not_ready_notice);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                drive_view_switcher(ui, pal, state);
                drive_search_box(ui, pal, state);
            });
        });
    }
}

pub(super) fn drive_toolbar_left(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
    not_ready_notice: &str,
) {
    ui.spacing_mut().item_spacing.x = 7.0;
    if drive_button(
        ui,
        pal,
        "上传文件",
        Some(DIcon::Upload),
        DBtnKind::Primary,
        None,
    )
    .clicked()
    {
        if !can_operate {
            state.last_notice = Some(not_ready_notice.to_string());
        } else if let Some(files) = pick_upload_files(state) {
            state.begin_upload_files(files);
        }
    }
    if drive_button(
        ui,
        pal,
        "上传文件夹",
        Some(DIcon::Folder),
        DBtnKind::Default,
        None,
    )
    .clicked()
    {
        if !can_operate {
            state.last_notice = Some(not_ready_notice.to_string());
        } else if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            state.begin_upload_dir(dir);
        }
    }
    if drive_button(
        ui,
        pal,
        "新建文件夹",
        Some(DIcon::Plus),
        DBtnKind::Default,
        None,
    )
    .clicked()
    {
        if !can_operate {
            state.last_notice = Some(not_ready_notice.to_string());
        } else {
            state.cloud_view_grid = false;
            state.inline.new_folder = Some("新建文件夹".to_string());
            state.inline.new_folder_fresh = true;
            state.inline.new_file = None;
        }
    }
    if drive_button(ui, pal, "分享管理", Some(DIcon::Share), DBtnKind::Default, None).clicked() {
        state.share_space_open(0);
    }
    if drive_button(ui, pal, "团队空间", Some(DIcon::Folder), DBtnKind::Default, None).clicked() {
        state.share_space_open(1);
    }
    if state.uploading > 0 {
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!("上传中 ×{}", state.uploading))
                .size(11.5)
                .color(pal.primary),
        );
    }
}

pub(super) fn drive_view_switcher(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState) {
    // 设计稿 .segmented：padding 2、每个按钮 26×24、gap 2。
    let (rect, _) = ui.allocate_exact_size(vec2(58.0, 28.0), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(8), pal.seg_bg);
    let btn_w = 26.0;
    let btn_h = 24.0;
    let y = rect.center().y - btn_h * 0.5;
    for (i, grid) in [false, true].into_iter().enumerate() {
        let x = rect.left() + 2.0 + i as f32 * (btn_w + 2.0);
        let br = Rect::from_min_size(pos2(x, y), vec2(btn_w, btn_h));
        let active = state.cloud_view_grid == grid;
        let id = ui.scope_id().with(("cloud_view_btn", i));
        let resp = ui.interact(br, id, Sense::click());
        if active {
            painter.rect_filled(
                br.translate(vec2(0.0, 1.0)),
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(20, 35, 70, 10),
            );
            painter.rect_filled(br, CornerRadius::same(6), pal.surface);
        } else if resp.hovered() {
            painter.rect_filled(
                br,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(
                    255,
                    255,
                    255,
                    if is_dark_like(pal) { 16 } else { 110 },
                ),
            );
        }
        let fg = if active { pal.primary } else { pal.secondary };
        let ir = Rect::from_center_size(br.center(), vec2(13.0, 13.0));
        paint_dicon(
            &painter,
            ir,
            if grid { DIcon::Grid } else { DIcon::List },
            fg,
            2.0,
        );
        if resp.clicked() && !active {
            state.cloud_view_grid = grid;
        }
        resp.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if grid { "网格视图" } else { "列表视图" });
    }
}

pub(super) fn is_dark_like(pal: &DrivePal) -> bool {
    pal.text.r() > 180 && pal.bg.r() < 80
}

pub(super) fn drive_search_box(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState) -> Response {
    let search_id = ui.make_persistent_id("cloud_drive_search");
    let focused_now = ui.memory(|m| m.has_focus(search_id));
    let focus_t = ui
        .ctx()
        .animate_bool_with_time(search_id.with("focus_width"), focused_now, 0.20);
    let width = 165.0 + 25.0 * focus_t;
    let height = 30.0;
    let (rect, box_resp) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(
        rect.translate(vec2(0.0, 1.0)),
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied(20, 35, 70, 10),
    );
    painter.rect_filled(rect, CornerRadius::same(8), pal.surface);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, pal.border_strong),
        StrokeKind::Inside,
    );
    // 放大镜 13×13，距左 9px。
    let ir = Rect::from_center_size(
        pos2(rect.left() + 9.0 + 6.5, rect.center().y),
        vec2(13.0, 13.0),
    );
    paint_dicon(&painter, ir, DIcon::Search, pal.muted, 2.0);

    let inner = Rect::from_min_max(
        pos2(rect.left() + 28.0, rect.top() + 1.0),
        pos2(rect.right() - 10.0, rect.bottom() - 1.0),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.style_mut().visuals.weak_text_color = Some(pal.muted);
    child.style_mut().visuals.extreme_bg_color = Color32::TRANSPARENT;
    let resp = child.add(
        egui::TextEdit::singleline(&mut state.inline.search)
            .id(search_id)
            .frame(egui::Frame::NONE)
            .margin(Margin::same(0))
            .font(FontId::proportional(12.0))
            .text_color(pal.text)
            .hint_text(
                RichText::new("全盘搜索文件名 / 路径…")
                    .size(11.5)
                    .color(pal.muted),
            )
            .min_size(vec2(inner.width(), inner.height()))
            .desired_width(f32::INFINITY)
            .align(Align2::LEFT_CENTER),
    );
    if resp.has_focus() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, Color32::from_rgb(122, 165, 255)),
            StrokeKind::Outside,
        );
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(10),
            Stroke::new(3.0, Color32::from_rgba_unmultiplied(37, 99, 235, 30)),
            StrokeKind::Outside,
        );
    }
    box_resp
}

pub(super) fn drive_sync_notice(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState) {
    let w = ui.available_width();
    // 设计稿 .sync-notice：padding 7px 11px，字号 11.5，圆角 9。
    let (rect, _) = ui.allocate_exact_size(vec2(w, 33.0), Sense::hover());
    let painter = ui.painter().clone();
    gradient_round_rect(&painter, rect, 9.0, pal.notice_start, pal.notice_end, true);
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, pal.notice_border),
        StrokeKind::Inside,
    );
    let pending = state.sync_state.pending_uploads + state.sync_state.pending_downloads;
    let detail = if state.syncing || state.uploading > 0 {
        "正在同步…".to_string()
    } else if pending > 0 {
        format!("待同步：{pending} 项变更待处理")
    } else if let Some(n) = state.last_notice.as_ref() {
        if n.starts_with("已同步") {
            n.clone()
        } else {
            "已同步：所有文件均为最新".to_string()
        }
    } else {
        "已同步：所有文件均为最新".to_string()
    };
    let (head, rest) = if let Some(r) = detail.strip_prefix("已同步：") {
        ("已同步", Some(r.to_string()))
    } else if let Some(r) = detail.strip_prefix("已同步") {
        ("已同步", Some(r.trim_start_matches('：').to_string()))
    } else {
        (detail.as_str(), None)
    };
    let ic = Rect::from_center_size(
        pos2(rect.left() + 11.0 + 6.5, rect.center().y),
        vec2(13.0, 13.0),
    );
    paint_dicon(&painter, ic, DIcon::Check, pal.success, 2.0);
    let tx = rect.left() + 11.0 + 13.0 + 6.0;
    let g = painter.layout_no_wrap(
        head.to_string(),
        FontId::proportional(11.5),
        Color32::PLACEHOLDER,
    );
    let head_w = g.size().x;
    let head_y = rect.center().y - g.size().y * 0.5;
    painter.galley(pos2(tx, head_y), g, pal.notice_text);
    painter.galley(
        pos2(tx + 0.3, head_y),
        painter.layout_no_wrap(
            head.to_string(),
            FontId::proportional(11.5),
            pal.notice_text,
        ),
        pal.notice_text,
    );
    if let Some(rest) = rest {
        let txt = format!("：{rest}");
        paint_dtext(
            &painter,
            pos2(tx + head_w + 1.0, rect.center().y),
            Align2::LEFT_CENTER,
            &txt,
            11.5,
            pal.notice_text,
            false,
        );
    }
    // 右侧「查看同步详情 →」
    let link = "查看同步详情";
    let lg = painter.layout_no_wrap(
        link.to_string(),
        FontId::proportional(11.5),
        pal.notice_link,
    );
    let aw = 11.0;
    let link_w = lg.size().x + 3.0 + aw + 2.0;
    let link_rect = Rect::from_min_max(
        pos2(rect.right() - 11.0 - link_w, rect.top()),
        pos2(rect.right() - 11.0, rect.bottom()),
    );
    let lresp = ui.interact(
        link_rect,
        ui.scope_id().with("cloud_sync_notice_detail"),
        Sense::click(),
    );
    let lcolor = if lresp.hovered() {
        pal.notice_link.gamma_multiply(1.15)
    } else {
        pal.notice_link
    };
    let lg = painter.layout_no_wrap(link.to_string(), FontId::proportional(11.5), lcolor);
    painter.galley(
        pos2(link_rect.left(), rect.center().y - lg.size().y * 0.5),
        lg.clone(),
        lcolor,
    );
    let ar = Rect::from_center_size(
        pos2(
            link_rect.left() + lg.size().x + 3.0 + aw * 0.5,
            rect.center().y,
        ),
        vec2(aw, aw),
    );
    paint_dicon(&painter, ar, DIcon::ArrowRight, lcolor, 2.0);
    if lresp.hovered() {
        painter.line_segment(
            [
                pos2(link_rect.left(), rect.center().y + 8.0),
                pos2(link_rect.left() + link_rect.width(), rect.center().y + 8.0),
            ],
            Stroke::new(1.0, lcolor),
        );
    }
    if lresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        // 打开「同步详情」：列出本次同步具体涉及了哪些文件，而不是跳去云功能设置
        state.sync_detail_open = true;
    }
}

/// 居中大卡片（未登录 / 未初始化引导）。
pub(super) fn hero_card(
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

/// 顶部通栏（设计稿 .topbar）：品牌图标 + 云盘名/切换胶囊/副标题 + 右侧状态与操作。
pub(super) fn header_bar(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
    actions: &mut Vec<CloudPageAction>,
) {
    let pal = DrivePal::new(theme);
    let full_w = ui.available_width().max(320.0);
    let narrow = full_w < 620.0;
    let pad_x = if full_w <= 760.0 { 14.0 } else { 20.0 };
    let side = ((full_w - 940.0) * 0.5).max(0.0) + pad_x;
    let inner_w = (full_w - side * 2.0).max(260.0);
    // 设计稿 .topbar-inner：padding 9px 20px；品牌图标 34、按钮 30。
    let total_h = if narrow {
        9.0 + 36.0 + 10.0 + 30.0 + 9.0
    } else {
        9.0 + 36.0 + 9.0
    };
    let (rect, _) = ui.allocate_exact_size(vec2(full_w, total_h), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0.0, pal.topbar);
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, pal.border),
    );

    let inner_rect = Rect::from_min_size(
        pos2(rect.left() + side, rect.top() + 9.0),
        vec2(inner_w, total_h - 18.0),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    child.spacing_mut().item_spacing = vec2(0.0, 0.0);

    let logged_out = state.is_official_active() && state.official.is_none();
    let ready = matches!(
        state.workspace.get(state.active_id()),
        Some(WorkspaceState::Ready(_))
    );
    let can_operate = !logged_out && ready && !state.is_read_only_view();
    let can_refresh = !logged_out && ready;
    let not_ready_notice = if let Some(msg) = state.is_read_only_notice() {
        msg.to_string()
    } else if logged_out {
        "请先登录 Markd 账号后再上传或新建".to_string()
    } else {
        "云盘尚未就绪，请先完成初始化".to_string()
    };

    let mut brand = |ui: &mut Ui, state: &mut CloudUiState, actions: &mut Vec<CloudPageAction>| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            // 34×34 蓝紫渐变品牌图标（140deg：#5b8cff → #3b6ef5 → #7c5cff）
            let (chip, chip_resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            let p = ui.painter().clone();
            p.rect_filled(
                chip.translate(vec2(0.0, 3.0)).expand(1.0),
                CornerRadius::same(10),
                Color32::from_rgba_unmultiplied(59, 110, 245, 40),
            );
            gradient_round_rect_stops(
                &p,
                chip,
                10.0,
                &[
                    (0.0, Color32::from_rgb(91, 140, 255)),
                    (0.52, Color32::from_rgb(59, 110, 245)),
                    (1.0, Color32::from_rgb(124, 92, 255)),
                ],
                false,
            );
            // inset 0 1px 0 rgba(255,255,255,.35)
            p.line_segment(
                [
                    pos2(chip.left() + 5.0, chip.top() + 1.3),
                    pos2(chip.right() - 5.0, chip.top() + 1.3),
                ],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
            );
            // 白色云朵 + 云内上传箭头（设计稿 svg 19×19）
            let cloud_rect = Rect::from_center_size(chip.center(), vec2(20.0, 20.0));
            icons.paint_ui(ui, cloud_rect, "arch:cloud", 20.0, Color32::WHITE);
            let c = chip.center();
            let arrow = Stroke::new(1.5, Color32::WHITE);
            p.line_segment([pos2(c.x, c.y + 4.4), pos2(c.x, c.y + 0.3)], arrow);
            p.line_segment([pos2(c.x - 2.1, c.y + 2.3), pos2(c.x, c.y + 0.3)], arrow);
            p.line_segment([pos2(c.x + 2.1, c.y + 2.3), pos2(c.x, c.y + 0.3)], arrow);
            let _ = chip_resp;

            let title = state.active_name();
            let role = if state.is_read_only_view() {
                "备份云盘"
            } else {
                "主云盘"
            };
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    ui.label(RichText::new(&title).size(14.5).strong().color(pal.text));
                    provider_switcher_pill(ui, &pal, state, actions);
                });
                let sub = format!("{role} · {title}");
                ui.label(RichText::new(sub).size(11.0).color(pal.muted));
            });
        });
    };

    if !narrow {
        child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            brand(ui, state, actions);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                drive_header_controls(ui, &pal, state, can_operate, can_refresh, &not_ready_notice);
            });
        });
    } else {
        child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            brand(ui, state, actions);
        });
        child.add_space(10.0);
        child.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                drive_header_controls(ui, &pal, state, can_operate, can_refresh, &not_ready_notice);
            });
        });
    }
}

/// 顶部标题旁的云盘切换胶囊（「主 ⌄」，设计稿 .brand-switch）。
pub(super) fn provider_switcher_pill(
    ui: &mut Ui,
    pal: &DrivePal,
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
    let role = state.provider_role_label(state.active_id());
    let short = match role {
        "主" => "主",
        "备份" => "备份",
        _ => "未启用",
    };
    let g = ui.painter().layout_no_wrap(
        short.to_string(),
        FontId::proportional(11.0),
        Color32::PLACEHOLDER,
    );
    let w = g.size().x + 3.0 + 10.0 + 14.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 20.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter().clone();
    painter.rect_filled(
        rect,
        CornerRadius::same(10),
        if hovered {
            pal.primary_soft
        } else {
            pal.surface_subtle
        },
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(
            1.0,
            if hovered {
                Color32::from_rgb(201, 217, 255)
            } else {
                pal.border
            },
        ),
        StrokeKind::Inside,
    );
    let fg = if hovered { pal.primary } else { pal.secondary };
    painter.galley(
        pos2(rect.left() + 7.0, rect.center().y - g.size().y * 0.5),
        g.clone(),
        fg,
    );
    // chevron（10×10，stroke 2.5）
    let cx = rect.left() + 7.0 + g.size().x + 3.0 + 5.0;
    let cy = rect.center().y;
    painter.line_segment(
        [pos2(cx - 2.6, cy - 1.4), pos2(cx, cy + 1.2)],
        Stroke::new(1.7, fg),
    );
    painter.line_segment(
        [pos2(cx, cy + 1.2), pos2(cx + 2.6, cy - 1.4)],
        Stroke::new(1.7, fg),
    );
    let resp = resp
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("切换云盘");
    let popup_w = 226.0;
    egui::Popup::menu(&resp)
        .gap(6.0)
        .width(popup_w)
        .frame(
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(9)
                .inner_margin(Margin::same(4))
                .shadow(egui::Shadow {
                    offset: [0, 10],
                    blur: 28,
                    spread: 0,
                    color: if is_dark_like(pal) {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 80)
                    } else {
                        Color32::from_rgba_unmultiplied(24, 42, 84, 30)
                    },
                }),
        )
        .show(|ui| {
            ui.set_width(popup_w - 8.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
            for (id, name) in &options {
                let selected = *id == cur;
                let r = state.provider_role_label(id);
                let label = if r == "主" {
                    format!("{name}（主云盘）")
                } else if r == "备份" {
                    format!("{name}（备份 · 只读）")
                } else {
                    format!("{name}（未启用备份）")
                };
                let (row, rresp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                if selected {
                    ui.painter()
                        .rect_filled(row, CornerRadius::same(6), pal.primary_soft);
                } else if rresp.hovered() {
                    ui.painter()
                        .rect_filled(row, CornerRadius::same(6), pal.surface_subtle);
                }
                let col = if selected { pal.primary } else { pal.text };
                let lg = ui.painter().layout_no_wrap(
                    label,
                    FontId::proportional(11.5),
                    Color32::PLACEHOLDER,
                );
                let clip = Rect::from_min_max(
                    pos2(row.left() + 8.0, row.top()),
                    pos2(
                        row.right() - if selected { 24.0 } else { 8.0 },
                        row.bottom(),
                    ),
                );
                ui.painter().with_clip_rect(clip).galley(
                    pos2(row.left() + 8.0, row.center().y - lg.size().y * 0.5),
                    lg,
                    col,
                );
                if selected {
                    let (cx, cy) = (row.right() - 13.0, row.center().y);
                    ui.painter().line_segment(
                        [pos2(cx - 4.0, cy), pos2(cx - 1.0, cy + 3.0)],
                        Stroke::new(1.6, pal.primary),
                    );
                    ui.painter().line_segment(
                        [pos2(cx - 1.0, cy + 3.0), pos2(cx + 4.0, cy - 3.0)],
                        Stroke::new(1.6, pal.primary),
                    );
                }
                if rresp.on_hover_cursor(CursorIcon::PointingHand).clicked() && !selected {
                    state.active_pending = Some(id.clone());
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("管理云盘…").clicked() {
                actions.push(CloudPageAction::ManageProviders);
                ui.close();
            }
        });
}

pub(super) fn drive_header_controls(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
    can_refresh: bool,
    not_ready_notice: &str,
) {
    ui.spacing_mut().item_spacing.x = 7.0;
    // right_to_left：从最右的刷新开始依次向左排
    let spin = state.refresh_spin_progress();
    if drive_refresh_button(ui, pal, spin).clicked() {
        if !can_refresh {
            state.last_notice = Some(not_ready_notice.to_string());
        } else {
            state.last_error = None;
            state.refresh_with_animation();
        }
    }
    if can_operate {
        let syncing = state.syncing || state.uploading > 0;
        if drive_button(
            ui,
            pal,
            "立即同步",
            Some(DIcon::Refresh),
            DBtnKind::Primary,
            None,
        )
        .clicked()
            && !syncing
        {
            state.sync_now();
        }
        drive_sync_pill(ui, pal, state);
    }
    if drive_button(
        ui,
        pal,
        "云功能设置",
        Some(DIcon::Settings),
        DBtnKind::Default,
        None,
    )
    .clicked()
    {
        state.folder_panel_open = !state.folder_panel_open;
        if state.folder_panel_open {
            state.folder_refresh();
        }
    }
}

pub(super) fn drive_refresh_button(ui: &mut Ui, pal: &DrivePal, spin: Option<f32>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let hovered = resp.hovered();
    let down = resp.is_pointer_button_down_on();
    if ui.is_rect_visible(rect) {
        let painter = ui.painter().clone();
        let bg = if down {
            Color32::from_rgb(245, 247, 252)
        } else if hovered {
            Color32::from_rgb(251, 252, 255)
        } else {
            pal.surface
        };
        painter.rect_filled(
            rect.translate(vec2(0.0, 1.0)),
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(20, 35, 70, 10),
        );
        painter.rect_filled(rect, CornerRadius::same(8), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(
                1.0,
                if hovered {
                    Color32::from_rgb(185, 198, 220)
                } else {
                    pal.border_strong
                },
            ),
            StrokeKind::Inside,
        );
        let rotation = spin
            .map(|p| {
                let e = 1.0 - (1.0 - p).powi(3);
                e * std::f32::consts::TAU
            })
            .unwrap_or(0.0);
        paint_refresh_icon(&painter, rect.center(), 5.2, rotation, pal.text);
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("刷新当前目录文件")
}

pub(super) fn drive_sync_pill(ui: &mut Ui, pal: &DrivePal, state: &CloudUiState) {
    let pending = state.sync_state.pending_uploads + state.sync_state.pending_downloads;
    let syncing = state.syncing || state.uploading > 0 || pending > 0;
    let (text, fg, bg, border) = if syncing {
        (
            if state.syncing || state.uploading > 0 {
                "同步中".to_string()
            } else {
                format!("待同步 {pending}")
            },
            pal.primary,
            pal.primary_soft,
            Color32::from_rgb(205, 220, 255),
        )
    } else if state.sync_state.offline {
        (
            "离线".to_string(),
            pal.secondary,
            pal.surface_subtle,
            pal.border,
        )
    } else {
        (
            "已同步".to_string(),
            pal.success,
            pal.success_soft,
            Color32::from_rgb(199, 237, 220),
        )
    };
    let g = ui
        .painter()
        .layout_no_wrap(text, FontId::proportional(11.5), Color32::PLACEHOLDER);
    // 胶囊：padding 4px 10px、圆点 6、gap 6、上下边框 1
    let w = g.size().x + 10.0 * 2.0 + 6.0 + 6.0 + 2.0;
    let h = (g.size().y + 8.0 + 2.0).max(24.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let painter = ui.painter().clone();
    let pill_r = (h * 0.5).round().clamp(0.0, 255.0) as u8;
    painter.rect_filled(rect, CornerRadius::same(pill_r), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(pill_r),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let dc = pos2(rect.left() + 11.0 + 3.0, rect.center().y);
    // box-shadow: 0 0 0 2px currentColor(.14)
    painter.circle_filled(dc, 5.0, alpha(fg, 36));
    let pulse = if syncing {
        0.55 + 0.45 * (ui.input(|i| i.time) as f32 * 4.0).sin().abs()
    } else {
        1.0
    };
    painter.circle_filled(dc, 3.0, fg.gamma_multiply(pulse));
    let tx = rect.left() + 11.0 + 6.0 + 6.0;
    painter.galley(pos2(tx, rect.center().y - g.size().y * 0.5), g.clone(), fg);
    painter.galley(pos2(tx + 0.3, rect.center().y - g.size().y * 0.5), g, fg);
}

// ---------------------------------------------------------------------------
// 工具栏
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 左侧目录树
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// 路径面包屑
// ---------------------------------------------------------------------------

pub(super) fn path_bar(ui: &mut Ui, theme: &Theme, state: &mut CloudUiState) {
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
        if let Some(t) = target {
            state.enter_dir(t);
        }
    });
}

// ---------------------------------------------------------------------------
// 云盘主页列表 / 网格（设计稿 markd-cloud-drive.html 1:1 样式）
// ---------------------------------------------------------------------------
