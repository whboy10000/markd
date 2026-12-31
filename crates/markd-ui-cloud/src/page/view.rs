//! 云盘整页入口：按设计稿 `markd-cloud-drive.html` 还原页面底色、大圆角应用卡片、
//! 渐变顶栏、命令栏、标签栏、同步横幅、内容卡片与右侧抽屉调度。

use super::dialogs::*;
use super::drawers::cloud_drawers;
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

    // 页面底色 + 顶部两团极淡的紫 / 蓝光晕。
    let bg_rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(bg_rect.expand2(vec2(0.0, page_h)), 0.0, pal.bg);
    if !is_dark(theme) {
        ui.painter().circle_filled(
            pos2(bg_rect.left() + page_w * 0.12, bg_rect.top() - 40.0),
            360.0,
            Color32::from_rgba_unmultiplied(124, 92, 255, 12),
        );
        ui.painter().circle_filled(
            pos2(bg_rect.left() + page_w * 0.92, bg_rect.top() - 30.0),
            320.0,
            Color32::from_rgba_unmultiplied(37, 99, 235, 12),
        );
    }

    let side_pad = if page_w < 720.0 { 8.0 } else { 12.0 };
    let top_pad = 10.0;
    let bottom_pad = 10.0;
    let app_w = (page_w - side_pad * 2.0).clamp(280.0, 1140.0);
    let left_pad = ((page_w - app_w) * 0.5).max(0.0);

    // ---- 未登录 / 未初始化 / 只读备份等待等前置状态 ----
    let ws = state.workspace.get(state.active_id()).cloned();
    let not_ready = matches!(ws, None | Some(WorkspaceState::NotInitialized))
        || (state.is_official_active() && ws.is_none());

    if state.is_official_active() && state.official.is_none() {
        ui.vertical(|ui| {
            ui.add_space(top_pad + 26.0);
            ui.horizontal(|ui| {
                ui.add_space(left_pad);
                status_card(
                    ui,
                    theme,
                    icons,
                    &pal,
                    app_w,
                    "arch:cloud",
                    "登录 Markd 账号",
                    "登录后，文档可同步到云端并在多台设备间秒开。\n也可以先添加自己的云盘（NAS / 云服务器 / S3 兼容存储）。",
                    |ui| {
                        if drive_button(ui, &pal, "立即登录 / 注册", Some(DIcon::Upload), DBtnKind::Primary, None).clicked() {
                            actions.push(CloudPageAction::LoginOfficial);
                        }
                        if drive_button(ui, &pal, "管理云盘", Some(DIcon::Settings), DBtnKind::Default, None).clicked() {
                            actions.push(CloudPageAction::ManageProviders);
                        }
                    },
                );
            });
            ui.add_space(bottom_pad);
        });
        return actions;
    }
    if not_ready && state.is_read_only_view() {
        ui.vertical(|ui| {
            ui.add_space(top_pad + 26.0);
            ui.horizontal(|ui| {
                ui.add_space(left_pad);
                status_card(
                    ui,
                    theme,
                    icons,
                    &pal,
                    app_w,
                    "arch:cloud",
                    "备份云盘正在等待镜像初始化",
                    "不需要手动初始化：当主云盘上传 / 新增文件时，Markd 会自动在备份云盘创建用户云目录并同步数据。",
                    |ui| {
                        if drive_button(ui, &pal, "刷新状态", Some(DIcon::Refresh), DBtnKind::Default, None).clicked() {
                            state.refresh();
                        }
                    },
                );
            });
            ui.add_space(bottom_pad);
        });
        return actions;
    }
    if not_ready && !state.is_official_active() {
        let title = format!("「{}」还没有初始化用户云目录", state.active_name());
        let dir_hint = cloud_dir_hint(state);
        let desc = "初始化后会在你的云盘存储里创建专属目录（notes / assets / .markd），之后所有上传下载都在这里进行。";
        ui.vertical(|ui| {
            ui.add_space(top_pad + 26.0);
            ui.horizontal(|ui| {
                ui.add_space(left_pad);
                status_card(ui, theme, icons, &pal, app_w, "arch:cloud", &title, desc, |ui| {
                    let label = if state.initializing { "正在初始化…" } else { "初始化用户云目录" };
                    ui.add_enabled_ui(!state.initializing, |ui| {
                        if drive_button(ui, &pal, label, Some(DIcon::Folder), DBtnKind::Primary, None).clicked() {
                            state.init_workspace();
                        }
                    });
                });
                if !dir_hint.is_empty() {
                    let _ = dir_hint;
                }
            });
            ui.add_space(bottom_pad);
        });
        return actions;
    }
    if let Some(WorkspaceState::OccupiedByOther { existing_account }) = &ws {
        let msg = format!("这个云目录已被账号 {existing_account} 占用，请更换用户目录名后重新初始化。");
        ui.vertical(|ui| {
            ui.add_space(top_pad + 26.0);
            ui.horizontal(|ui| {
                ui.add_space(left_pad);
                status_card(ui, theme, icons, &pal, app_w, "arch:cloud", "云目录被占用", &msg, |_ui| {});
            });
            ui.add_space(bottom_pad);
        });
        return actions;
    }

    state.ensure_folder_tree_loaded();
    let can_operate = !state.is_read_only_view();

    // 云盘页快捷键（焦点不在输入框时）：⌘/Ctrl+A 全选、Delete 批量删除、Esc 取消多选。
    if !ui.ctx().egui_wants_keyboard_input() {
        let (select_all, delete_pressed, esc) = ui.ctx().input(|i| {
            let m = i.modifiers.command || i.modifiers.ctrl;
            (
                m && i.key_pressed(egui::Key::A),
                i.key_pressed(egui::Key::Delete)
                    || ((i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Backspace)),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if esc && (!state.batch_selected.is_empty() || state.batch_delete_dialog.is_some()) {
            // 抽屉打开时 Esc 优先由抽屉处理
            if !state.sync_detail_open
                && !state.transfer_panel_open
                && !state.capacity_panel_open
                && state.history_dialog.is_none()
            {
                state.clear_batch_selection();
                state.batch_delete_dialog = None;
            }
        }
        if select_all && state.cloud_scope != CloudScope::Trash && can_operate {
            let ids: Vec<String> = collect_visible_files(state)
                .into_iter()
                .filter(|f| !f.is_dir())
                .map(|f| f.file_id)
                .collect();
            for id in ids {
                state.batch_selected.insert(id);
            }
        }
        if delete_pressed
            && !state.batch_selected.is_empty()
            && state.cloud_scope != CloudScope::Trash
            && state.batch_delete_dialog.is_none()
            && can_operate
        {
            state.open_batch_delete_dialog();
        }
    }

    // 布局尺寸自适应
    let compact_top = app_w < 700.0;
    let compact_cmd = app_w < 680.0;
    let inner_pad = if app_w < 720.0 { 10.0 } else { 14.0 };
    let topbar_h = if compact_top { 92.0 } else { 62.0 };
    let cmd_h = if compact_cmd { 92.0 } else { 55.0 };

    // 网页式居中大卡片（.app）
    ui.vertical(|ui| {
        ui.add_space(top_pad);
        // 用 horizontal_top 而不是 horizontal：后者只按交互控件高度分配子 Ui，
        // 会导致内部 ScrollArea 拿不到剩余窗口高度，文件列表被压成一两行。
        ui.horizontal_top(|ui| {
            ui.add_space(left_pad);
            let app_frame = egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(18)
                .inner_margin(Margin::same(0))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 34,
                    spread: 0,
                    color: if is_dark(theme) {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 90)
                    } else {
                        Color32::from_rgba_unmultiplied(31, 48, 96, 22)
                    },
                });
            app_frame.show(ui, |ui| {
                ui.set_width(app_w);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.vertical(|ui| {
                    ui.set_width(app_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                    // 1) 顶栏
                    drive_topbar(ui, theme, icons, &pal, state, &mut actions, app_w, compact_top, inner_pad, topbar_h);

                    // 2) 命令栏
                    drive_commandbar(ui, &pal, state, can_operate, app_w, compact_cmd, inner_pad, cmd_h);

                    // 3) 标签 + 筛选栏
                    drive_subbar(ui, &pal, state, app_w, inner_pad);

                    // 4) 同步横幅 + 错误 / 只读提示
                    drive_sync_banner(ui, &pal, state, app_w, inner_pad);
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
                        drive_slim_banner(ui, &pal, app_w, inner_pad, SlimTone::Amber, &msg);
                    }
                    if let Some(err) = state.last_error.clone() {
                        let mut dismiss = false;
                        drive_slim_banner_dismiss(ui, &pal, app_w, inner_pad, SlimTone::Red, &err, &mut dismiss);
                        if dismiss {
                            state.last_error = None;
                        }
                    }

                    // 5) 内容卡片：列表高度撑满剩余空间，窗口越高展示的文件越多。
                    let visible_files = collect_visible_files(state);
                    // 预留：卡片上方 8、卡片上下边框、卡片底部 8、应用卡片底部留白。
                    let list_h = (ui.available_height()
                        - 8.0
                        - D_CARD_HEAD_H
                        - D_HEAD_H
                        - 8.0
                        - bottom_pad)
                        .max(140.0);
                    drive_content_card(
                        ui,
                        theme,
                        icons,
                        &pal,
                        state,
                        can_operate,
                        &visible_files,
                        app_w,
                        inner_pad,
                        list_h,
                    );

                    ui.add_space(8.0);
                });
            });
        });
        ui.add_space(bottom_pad);
    });

    // 多选浮动条（在抽屉遮罩之下）
    if state.batch_delete_dialog.is_none() {
        drive_batch_bar_floating(ui.ctx(), &pal, state);
    }

    // 抽屉 / 弹窗
    cloud_drawers(ui.ctx(), theme, icons, &pal, state);
    cloud_dialogs(ui.ctx(), theme, icons, state);
    cloud_enhancement_dialogs(ui.ctx(), theme, icons, state);
    share_space_dialog(ui.ctx(), theme, state);
    if state.folder_panel_open {
        cloud_settings_window(ui.ctx(), theme, icons, state);
    }
    drive_toast(ui.ctx(), &pal, state);
    actions
}

pub(super) fn is_dark_like(pal: &DrivePal) -> bool {
    pal.dark()
}

// ---------------------------------------------------------------------------
// 前置状态卡片
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn status_card(
    ui: &mut Ui,
    _theme: &Theme,
    icons: &mut IconCache,
    pal: &DrivePal,
    app_w: f32,
    icon_name: &str,
    title: &str,
    desc: &str,
    buttons: impl FnOnce(&mut Ui),
) {
    let card_w = app_w.min(560.0);
    let card = egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(18)
        .inner_margin(Margin::symmetric(34, 30))
        .shadow(egui::Shadow {
            offset: [0, 12],
            blur: 34,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(31, 48, 96, 20),
        });
    card.show(ui, |ui| {
        ui.set_width(card_w);
        ui.vertical_centered(|ui| {
            let (tile, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
            ui.painter().rect_filled(tile, CornerRadius::same(16), pal.primary_soft);
            icons.paint_ui(ui, tile.shrink(14.0), icon_name, 26.0, pal.primary);
            ui.add_space(10.0);
            ui.label(RichText::new(title).size(16.0).strong().color(pal.text));
            ui.add_space(5.0);
            for line in desc.split('\n') {
                ui.label(RichText::new(line).size(12.5).color(pal.secondary));
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    buttons(ui);
                });
            });
        });
    });
}

// ---------------------------------------------------------------------------
// 顶栏
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn drive_topbar(
    ui: &mut Ui,
    _theme: &Theme,
    icons: &mut IconCache,
    pal: &DrivePal,
    state: &mut CloudUiState,
    actions: &mut Vec<CloudPageAction>,
    app_w: f32,
    compact: bool,
    pad_x: f32,
    height: f32,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(app_w, height), Sense::hover());
    paint_topbar_band(ui.painter(), rect, 18.0, pal);
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, pal.border),
    );
    let painter = ui.painter().clone();

    // 品牌区
    let brand_top = if compact { rect.top() + 9.0 } else { rect.top() + (height - 38.0) * 0.5 };
    let logo = Rect::from_min_size(pos2(rect.left() + pad_x, brand_top), vec2(38.0, 38.0));
    gradient_round_rect(
        &painter,
        logo,
        11.0,
        Color32::from_rgb(74, 107, 255),
        Color32::from_rgb(38, 71, 232),
        true,
    );
    icons.paint_ui(ui, logo.shrink(8.5), "arch:cloud", 21.0, Color32::WHITE);

    let title = state.active_name();
    let right_reserve = if compact { 0.0 } else { 332.0 };
    let max_title_w = if compact {
        (app_w - pad_x * 2.0 - 48.0 - 48.0).max(120.0)
    } else {
        (app_w - pad_x * 2.0 - 48.0 - 48.0 - right_reserve).max(120.0)
    };
    let tg = ellipsis_galley(ui, &title, 15.0, pal.text, max_title_w);
    let title_x = logo.right() + 11.0;
    let title_y = if compact { logo.top() + 11.0 } else { logo.center().y - 9.5 };
    painter.galley(pos2(title_x, title_y - tg.size().y * 0.5 + 1.0), tg.clone(), pal.text);
    // 切换云盘胶囊
    let pill_x = title_x + tg.size().x + 7.0;
    let mut pill_child = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(pos2(pill_x, title_y - 4.0), vec2(90.0, 22.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    provider_switcher_pill(&mut pill_child, pal, state, actions);
    // 副标题
    if !compact {
        let sub = format!("主云盘 · {}", state.active_name());
        paint_dtext(
            &painter,
            pos2(title_x, title_y + 19.0),
            Align2::LEFT_CENTER,
            &sub,
            11.5,
            pal.muted,
            false,
        );
    }

    // 右侧控件
    let right_rect = if compact {
        Rect::from_min_max(
            pos2(rect.left() + pad_x, rect.top() + 50.0),
            pos2(rect.right() - pad_x, rect.bottom() - 6.0),
        )
    } else {
        Rect::from_min_max(
            pos2(rect.right() - pad_x - right_reserve, rect.top()),
            pos2(rect.right() - pad_x, rect.bottom()),
        )
    };
    let settings_resp = {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(right_rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 8.0;

        // 历史版本（最右）
        let hist_resp = drive_button(&mut child, pal, "", Some(DIcon::History), DBtnKind::Icon, Some(29.0))
            .on_hover_text("历史版本（当前列表最近修改的文件；或在列表中右键某个文件）");
        if hist_resp.clicked() {
            open_history_for_context(state, &hist_resp);
        }

        // 立即同步
        let sync_label = if state.syncing { "同步中…" } else { "立即同步" };
        let sync_resp = child.add_enabled_ui(!state.syncing, |ui| {
            drive_button(ui, pal, sync_label, Some(DIcon::Refresh), DBtnKind::SmPrimary, None)
        }).inner;
        if sync_resp.clicked() {
            if can_sync_now(state) {
                state.sync_now();
            }
        }

        // 状态胶囊
        drive_status_pill(&mut child, pal, state);

        // 云功能设置（窄屏只留图标，避免顶栏溢出）
        let set_resp = if compact {
            drive_button(&mut child, pal, "", Some(DIcon::Settings), DBtnKind::SmOutline, Some(29.0))
                .on_hover_text("云功能设置")
        } else {
            drive_button(
                &mut child,
                pal,
                "云功能设置",
                Some(DIcon::Settings),
                DBtnKind::SmOutline,
                None,
            )
        };
        set_resp
    };
    settings_popup(&settings_resp, pal, state);
}

fn can_sync_now(state: &CloudUiState) -> bool {
    !state.syncing && !state.is_read_only_view()
}

fn open_history_for_context(state: &mut CloudUiState, resp: &Response) {
    let visible = collect_visible_files(state);
    let mut target: Option<(String, String)> = None;
    if state.batch_selected.len() == 1 {
        if let Some(id) = state.batch_selected.iter().next() {
            if let Some(f) = visible.iter().find(|f| f.file_id == *id && !f.is_dir()) {
                target = Some((f.file_id.clone(), f.name.clone()));
            }
        }
    }
    if target.is_none() {
        if let Some(f) = visible
            .iter()
            .filter(|f| !f.is_dir())
            .max_by_key(|f| f.updated_at_ms)
        {
            target = Some((f.file_id.clone(), f.name.clone()));
        }
    }
    if let Some((id, name)) = target {
        state.sync_detail_open = false;
        state.transfer_panel_open = false;
        state.capacity_panel_open = false;
        state.open_history(&id, &name);
    } else {
        let _ = resp;
        state.last_notice = Some("当前列表没有可查看历史版本的文件".to_string());
    }
}

fn drive_status_pill(ui: &mut Ui, pal: &DrivePal, state: &CloudUiState) {
    let pending = state.sync_state.pending_uploads + state.sync_state.pending_downloads;
    let (text, fg, bg, syncing, pending_tone) = if state.syncing {
        ("同步中".to_string(), pal.primary, pal.primary_soft, true, false)
    } else if state.sync_state.offline {
        ("离线".to_string(), pal.amber, pal.amber_soft, false, true)
    } else if pending > 0 {
        (format!("{pending} 项待同步"), pal.amber, pal.amber_soft, false, true)
    } else {
        ("已同步".to_string(), pal.success, pal.success_soft, false, false)
    };
    let g = ui.painter().layout_no_wrap(text, FontId::proportional(11.5), Color32::PLACEHOLDER);
    let extra = if syncing { 11.0 + 5.0 } else { 6.0 + 5.0 };
    let w = 10.0 + extra + g.size().x + 10.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, CornerRadius::same(14), bg);
    if syncing {
        // 旋转弧线（模拟原型 .spin）
        let c = pos2(rect.left() + 10.0 + 5.5, rect.center().y);
        let t = ui.input(|i| i.time) as f32;
        let start = t * 6.0;
        let n = 10;
        let mut pts = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let a = start + std::f32::consts::TAU * 0.78 * i as f32 / n as f32;
            pts.push(pos2(c.x + a.cos() * 4.8, c.y + a.sin() * 4.8));
        }
        p.add(egui::Shape::line(pts, Stroke::new(1.7, fg)));
        ui.ctx().request_repaint();
    } else {
        let c = pos2(rect.left() + 10.0 + 3.0, rect.center().y);
        p.circle_filled(c, 5.2, alpha(fg, if pending_tone { 30 } else { 34 }));
        p.circle_filled(c, 3.0, fg);
    }
    p.galley(
        pos2(rect.left() + 10.0 + extra, rect.center().y - g.size().y * 0.5),
        g,
        fg,
    );
    let _ = resp.on_hover_text(if syncing {
        "正在与云端同步"
    } else if pending > 0 {
        "有本地变更等待同步"
    } else {
        "云端与本地已同步"
    });
}

fn settings_popup(resp: &Response, pal: &DrivePal, state: &mut CloudUiState) {
    let popup_w = 246.0;
    egui::Popup::menu(resp)
        .gap(6.0)
        .width(popup_w)
        .frame(
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(10)
                .inner_margin(Margin::same(5))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 32,
                    spread: 0,
                    color: if is_dark_like(pal) {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 90)
                    } else {
                        Color32::from_rgba_unmultiplied(24, 42, 84, 30)
                    },
                }),
        )
        .show(|ui| {
            ui.set_width(popup_w - 10.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
            let (hr, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
            paint_dtext(
                ui.painter(),
                pos2(hr.left() + 9.0, hr.center().y),
                Align2::LEFT_CENTER,
                "云功能设置",
                11.5,
                pal.muted,
                true,
            );

            let auto = state.doc_auto_sync;
            if setting_switch_row(ui, pal, "auto", "自动同步", "文件变更时自动上传", auto) {
                state.set_doc_auto_sync(!auto);
            }
            let wifi = state.cloud_wifi_only;
            if setting_switch_row(ui, pal, "wifi", "仅 Wi-Fi 同步", "节省移动流量", wifi) {
                state.cloud_wifi_only = !wifi;
            }
            let stars = state.cloud_show_stars;
            if setting_switch_row(ui, pal, "stars", "显示收藏星标", "列表中常驻星标按钮", stars) {
                state.cloud_show_stars = !stars;
            }
            ui.add_space(2.0);
            let (sep, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().line_segment(
                [sep.left_center(), sep.right_center()],
                Stroke::new(1.0, pal.border),
            );
            let (lr, lresp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
            if lresp.hovered() {
                ui.painter().rect_filled(lr, CornerRadius::same(6), pal.surface_subtle);
            }
            paint_dtext(
                ui.painter(),
                pos2(lr.left() + 9.0, lr.center().y),
                Align2::LEFT_CENTER,
                "打开完整云功能设置…",
                12.0,
                pal.primary,
                false,
            );
            if lresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                state.folder_panel_open = true;
                ui.close();
            }
        });
}

fn setting_switch_row(
    ui: &mut Ui,
    pal: &DrivePal,
    key: &'static str,
    title: &str,
    desc: &str,
    on: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    let p = ui.painter().clone();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(7), pal.surface_subtle);
    }
    paint_dtext(&p, pos2(rect.left() + 10.0, rect.top() + 14.0), Align2::LEFT_CENTER, title, 12.0, pal.text, false);
    paint_dtext(&p, pos2(rect.left() + 10.0, rect.top() + 29.0), Align2::LEFT_CENTER, desc, 10.5, pal.muted, false);
    let sw = Rect::from_center_size(pos2(rect.right() - 10.0 - 16.0, rect.center().y), vec2(32.0, 18.0));
    paint_switch(ui, &p, sw, pal, on, ui.scope_id().with(("cloud_set_sw", key)));
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn paint_switch(ui: &Ui, p: &egui::Painter, rect: Rect, pal: &DrivePal, on: bool, id: egui::Id) {
    let t = ui.ctx().animate_bool_with_time(id, on, 0.18);
    let off_bg = if pal.dark() { Color32::from_rgb(66, 76, 100) } else { Color32::from_rgb(215, 222, 236) };
    let bg = mix(off_bg, pal.primary, t);
    p.rect_filled(rect, CornerRadius::same(9), bg);
    let knob_x = rect.left() + 2.0 + 14.0 * t + 7.0;
    let c = pos2(knob_x, rect.center().y);
    p.circle_filled(c + vec2(0.0, 1.0), 7.0, Color32::from_rgba_unmultiplied(0, 0, 0, 28));
    p.circle_filled(c, 7.0, Color32::WHITE);
}

// ---------------------------------------------------------------------------
// 云盘切换胶囊
// ---------------------------------------------------------------------------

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
    let w = g.size().x + 4.0 + 11.0 + 14.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 21.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter().clone();
    painter.rect_filled(
        rect,
        CornerRadius::same(6),
        if hovered {
            mix(pal.primary_soft, pal.primary, if pal.dark() { 0.10 } else { 0.08 })
        } else {
            pal.primary_soft
        },
    );
    let fg = pal.primary;
    painter.galley(
        pos2(rect.left() + 7.0, rect.center().y - g.size().y * 0.5),
        g.clone(),
        fg,
    );
    let cx = rect.right() - 11.0;
    let cy = rect.center().y;
    painter.line_segment([pos2(cx - 3.0, cy - 1.5), pos2(cx, cy + 1.5)], Stroke::new(1.7, fg));
    painter.line_segment([pos2(cx, cy + 1.5), pos2(cx + 3.0, cy - 1.5)], Stroke::new(1.7, fg));
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("切换云盘");
    let popup_w = 226.0;
    egui::Popup::menu(&resp)
        .gap(6.0)
        .width(popup_w)
        .frame(
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(10)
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
                    ui.painter().rect_filled(row, CornerRadius::same(6), pal.primary_soft);
                } else if rresp.hovered() {
                    ui.painter().rect_filled(row, CornerRadius::same(6), pal.surface_subtle);
                }
                let col = if selected { pal.primary } else { pal.text };
                let lg = ui
                    .painter()
                    .layout_no_wrap(label, FontId::proportional(11.5), Color32::PLACEHOLDER);
                let clip = Rect::from_min_max(
                    pos2(row.left() + 8.0, row.top()),
                    pos2(row.right() - if selected { 24.0 } else { 8.0 }, row.bottom()),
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
            let (sep, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().line_segment([sep.left_center(), sep.right_center()], Stroke::new(1.0, pal.border));
            let (mr, mresp) = ui.allocate_exact_size(vec2(ui.available_width(), 27.0), Sense::click());
            if mresp.hovered() {
                ui.painter().rect_filled(mr, CornerRadius::same(6), pal.surface_subtle);
            }
            paint_dtext(
                ui.painter(),
                pos2(mr.left() + 8.0, mr.center().y),
                Align2::LEFT_CENTER,
                "管理云盘…",
                11.5,
                pal.text,
                false,
            );
            if mresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                actions.push(CloudPageAction::ManageProviders);
                ui.close();
            }
        });
}

// ---------------------------------------------------------------------------
// 命令栏
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn drive_commandbar(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
    app_w: f32,
    compact: bool,
    pad_x: f32,
    height: f32,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(app_w, height), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, pal.surface);
    ui.painter()
        .line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, pal.border));

    let not_ready_notice = state
        .is_read_only_notice()
        .unwrap_or("云盘尚未就绪，请先完成初始化");
    let search_w = if app_w < 900.0 { 200.0 } else { 264.0 };

    let mut draw_actions = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        if drive_button(ui, pal, "上传文件", Some(DIcon::Upload), DBtnKind::Primary, None).clicked() {
            if !can_operate {
                state.last_notice = Some(not_ready_notice.to_string());
            } else if let Some(files) = pick_upload_files(state) {
                state.begin_upload_files(files);
            }
        }
        if drive_button(ui, pal, "上传文件夹", Some(DIcon::FolderUp), DBtnKind::Default, None).clicked() {
            if !can_operate {
                state.last_notice = Some(not_ready_notice.to_string());
            } else if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                state.begin_upload_dir(dir);
            }
        }
        if drive_button(ui, pal, "新建文件夹", Some(DIcon::Plus), DBtnKind::Default, None).clicked() {
            if !can_operate {
                state.last_notice = Some(not_ready_notice.to_string());
            } else {
                state.cloud_view_grid = false;
                state.inline.new_folder = Some("新建文件夹".to_string());
                state.inline.new_folder_fresh = true;
                state.inline.new_file = None;
            }
        }
    };

    if compact {
        let row1 = Rect::from_min_max(
            pos2(rect.left() + pad_x, rect.top() + 8.0),
            pos2(rect.right() - pad_x, rect.top() + 42.0),
        );
        let mut c1 = ui.new_child(
            UiBuilder::new()
                .max_rect(row1)
                .layout(Layout::left_to_right(Align::Center)),
        );
        draw_actions(&mut c1);

        let row2 = Rect::from_min_max(
            pos2(rect.left() + pad_x, rect.bottom() - 42.0),
            pos2(rect.right() - pad_x, rect.bottom() - 8.0),
        );
        let mut c2 = ui.new_child(
            UiBuilder::new()
                .max_rect(row2)
                .layout(Layout::right_to_left(Align::Center)),
        );
        c2.spacing_mut().item_spacing.x = 8.0;
        drive_view_switcher(&mut c2, pal, state);
        let sw = 60.0_f32;
        let search_w2 = (row2.width() - sw - 8.0).max(80.0);
        drive_search_box(&mut c2, pal, state, search_w2);
    } else {
        let row = Rect::from_min_max(
            pos2(rect.left() + pad_x, rect.top()),
            pos2(rect.right() - pad_x, rect.bottom()),
        );
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(row)
                .layout(Layout::left_to_right(Align::Center)),
        );
        draw_actions(&mut child);
        let mut right = ui.new_child(
            UiBuilder::new()
                .max_rect(row)
                .layout(Layout::right_to_left(Align::Center)),
        );
        right.spacing_mut().item_spacing.x = 8.0;
        drive_view_switcher(&mut right, pal, state);
        drive_search_box(&mut right, pal, state, search_w);
    }
}

pub(super) fn drive_view_switcher(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState) {
    // 设计稿 .view-switch：padding 2、按钮 28×27、gap 2。
    let (rect, _) = ui.allocate_exact_size(vec2(64.0, 31.0), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(8), pal.surface_3);
    let btn_w = 28.0;
    let btn_h = 27.0;
    let y = rect.center().y - btn_h * 0.5;
    for (i, grid) in [false, true].into_iter().enumerate() {
        let br = Rect::from_min_size(pos2(rect.left() + 2.0 + i as f32 * (btn_w + 2.0), y), vec2(btn_w, btn_h));
        let active = state.cloud_view_grid == grid;
        let id = ui.scope_id().with(("cloud_view_btn", i));
        let resp = ui.interact(br, id, Sense::click());
        if active {
            painter.rect_filled(
                br.translate(vec2(0.0, 1.0)),
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(23, 32, 56, 12),
            );
            painter.rect_filled(br, CornerRadius::same(6), pal.surface);
        } else if resp.hovered() {
            painter.rect_filled(br, CornerRadius::same(6), alpha(pal.surface, if pal.dark() { 40 } else { 160 }));
        }
        let fg = if active { pal.primary } else { pal.muted };
        let ir = Rect::from_center_size(br.center(), vec2(14.0, 14.0));
        paint_dicon(&painter, ir, if grid { DIcon::Grid } else { DIcon::List }, fg, 1.9);
        if resp.clicked() && !active {
            state.cloud_view_grid = grid;
        }
        resp.on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(if grid { "网格视图" } else { "列表视图" });
    }
}

pub(super) fn drive_search_box(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    width: f32,
) -> Response {
    let search_id = ui.make_persistent_id("cloud_drive_search");
    let focused_now = ui.memory(|m| m.has_focus(search_id));
    let focus_t = ui
        .ctx()
        .animate_bool_with_time(search_id.with("focus_width"), focused_now, 0.18);
    let height = 33.0;
    let (rect, _box_resp) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter().clone();
    if focused_now {
        let ring = rect.expand(3.0);
        painter.rect_filled(ring, CornerRadius::same(11), alpha(pal.primary, if pal.dark() { 34 } else { 26 }));
    }
    let bg = if focused_now {
        pal.surface
    } else {
        mix(pal.surface_subtle, pal.surface, focus_t * 0.6)
    };
    painter.rect_filled(rect, CornerRadius::same(9), bg);
    let border = if focused_now {
        pal.primary
    } else if _box_resp.hovered() {
        pal.border_strong
    } else {
        pal.border
    };
    painter.rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0, border), StrokeKind::Inside);
    let ir = Rect::from_center_size(pos2(rect.left() + 10.0 + 7.0, rect.center().y), vec2(14.0, 14.0));
    paint_dicon(&painter, ir, DIcon::Search, if focused_now { pal.primary } else { pal.muted }, 1.9);

    let has_value = !state.inline.search.is_empty();
    let right_pad = if has_value { 30.0 } else { 34.0 };
    let inner = Rect::from_min_max(
        pos2(rect.left() + 28.0, rect.top() + 1.5),
        pos2(rect.right() - right_pad, rect.bottom() - 1.5),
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
            .font(FontId::proportional(12.5))
            .text_color(pal.text)
            .hint_text(RichText::new("全盘搜索文件名 / 路径…").size(12.0).color(pal.muted))
            .min_size(vec2(inner.width(), inner.height()))
            .desired_width(f32::INFINITY)
            .align(Align2::LEFT_CENTER),
    );
    // ⌘K / Ctrl+K 聚焦搜索
    let modk = ui.input(|i| {
        (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::K)
    });
    if modk {
        resp.request_focus();
    }
    let has_value = !state.inline.search.is_empty();
    if has_value {
        let cr = Rect::from_center_size(pos2(rect.right() - 7.0 - 10.0, rect.center().y), vec2(20.0, 20.0));
        let cresp = ui
            .interact(cr, search_id.with("clear"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("清空搜索");
        if cresp.hovered() {
            painter.rect_filled(cr, CornerRadius::same(5), pal.surface_3);
        }
        paint_dicon(&painter, cr.shrink(4.5), DIcon::Close, if cresp.hovered() { pal.text } else { pal.muted }, 1.9);
        if cresp.clicked() {
            state.inline.search.clear();
        }
    } else if !focused_now {
        let kb = Rect::from_min_size(pos2(rect.right() - 8.0 - 30.0, rect.center().y - 8.5), vec2(28.0, 17.0));
        painter.rect_filled(kb, CornerRadius::same(4), pal.surface);
        painter.rect_stroke(kb, CornerRadius::same(4), Stroke::new(1.0, pal.border), StrokeKind::Inside);
        paint_dtext(&painter, kb.center(), Align2::CENTER_CENTER, "⌘K", 10.0, pal.muted, true);
    }
    resp
}

// ---------------------------------------------------------------------------
// 同步横幅 / 提示
// ---------------------------------------------------------------------------

fn drive_sync_banner(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState, app_w: f32, pad_x: f32) {
    let pending = state.sync_state.pending_uploads + state.sync_state.pending_downloads;
    #[derive(Clone, Copy, PartialEq)]
    enum Tone { Green, Blue, Amber }
    let (tone, msg, fg, bg, border) = if state.syncing {
        (
            Tone::Blue,
            "正在与云端校验文件并同步变更…".to_string(),
            pal.primary,
            pal.primary_soft,
            if pal.dark() { Color32::from_rgb(58, 76, 140) } else { Color32::from_rgb(213, 223, 255) },
        )
    } else if state.sync_state.offline {
        (
            Tone::Amber,
            "当前处于离线状态，恢复网络后会自动继续同步".to_string(),
            pal.amber,
            pal.amber_soft,
            if pal.dark() { Color32::from_rgb(102, 76, 40) } else { Color32::from_rgb(248, 224, 186) },
        )
    } else if pending > 0 {
        (
            Tone::Amber,
            format!("有 {pending} 项本地变更待同步，点击「立即同步」上传"),
            pal.amber,
            pal.amber_soft,
            if pal.dark() { Color32::from_rgb(102, 76, 40) } else { Color32::from_rgb(248, 224, 186) },
        )
    } else {
        let text = if let Some(d) = &state.last_sync_detail {
            format!("已同步：上传 {} 个，应用 {} 条变更 · {}", d.uploaded, d.applied, fmt_time_rel(d.at_ms))
        } else if let Some(n) = &state.last_notice {
            if n.starts_with("已同步") {
                n.clone()
            } else {
                "已同步：云端文件已是最新".to_string()
            }
        } else {
            "已同步：云端文件已是最新".to_string()
        };
        (
            Tone::Green,
            text,
            if pal.dark() { pal.notice_text } else { Color32::from_rgb(12, 125, 85) },
            pal.success_soft,
            pal.notice_border,
        )
    };
    ui.add_space(12.0);
    let (row, _) = ui.allocate_exact_size(vec2(app_w, 31.0), Sense::hover());
    let banner = Rect::from_min_max(
        pos2(row.left() + pad_x, row.top()),
        pos2(row.right() - pad_x, row.bottom()),
    );
    let p = ui.painter().clone();
    p.rect_filled(banner, CornerRadius::same(9), bg);
    p.rect_stroke(banner, CornerRadius::same(9), Stroke::new(1.0, border), StrokeKind::Inside);

    // 徽标 17×17
    let badge = Rect::from_center_size(pos2(banner.left() + 12.0 + 8.5, banner.center().y), vec2(17.0, 17.0));
    p.circle_filled(badge.center(), 8.5, alpha(fg, if pal.dark() { 44 } else { 32 }));
    match tone {
        Tone::Green => paint_dicon(&p, badge.shrink(3.2), DIcon::Check, fg, 2.2),
        Tone::Amber => paint_dicon(&p, badge.shrink(3.2), DIcon::History, fg, 2.0),
        Tone::Blue => {
            let c = badge.center();
            let t = ui.input(|i| i.time) as f32;
            let start = t * 5.5;
            let n = 10;
            let mut pts = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let a = start + std::f32::consts::TAU * 0.78 * i as f32 / n as f32;
                pts.push(pos2(c.x + a.cos() * 4.2, c.y + a.sin() * 4.2));
            }
            p.add(egui::Shape::line(pts, Stroke::new(1.7, fg)));
            ui.ctx().request_repaint();
        }
    }
    // 右侧详情入口
    let link_text = "查看同步详情";
    let lg = p.layout_no_wrap(link_text.to_string(), FontId::proportional(11.5), Color32::PLACEHOLDER);
    let link_w = 4.0 + lg.size().x + 3.0 + 11.0 + 4.0;
    let link_rect = Rect::from_min_size(
        pos2(banner.right() - 8.0 - link_w, banner.center().y - 11.0),
        vec2(link_w, 22.0),
    );
    let lr = ui.interact(link_rect, ui.scope_id().with("cloud_sync_detail_link"), Sense::click());
    if lr.hovered() {
        p.rect_filled(link_rect, CornerRadius::same(5), Color32::from_rgba_unmultiplied(0, 0, 0, if pal.dark() { 28 } else { 10 }));
    }
    let lfg = alpha(fg, if lr.hovered() { 255 } else { 224 });
    p.galley(pos2(link_rect.left() + 4.0, link_rect.center().y - lg.size().y * 0.5), lg, lfg);
    let ax = link_rect.right() - 9.0;
    let ay = link_rect.center().y;
    p.line_segment([pos2(ax - 4.0, ay), pos2(ax + 3.0, ay)], Stroke::new(1.6, lfg));
    p.line_segment([pos2(ax + 0.5, ay - 2.8), pos2(ax + 3.4, ay)], Stroke::new(1.6, lfg));
    p.line_segment([pos2(ax + 3.4, ay), pos2(ax + 0.5, ay + 2.8)], Stroke::new(1.6, lfg));
    if lr.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        state.sync_detail_open = true;
        state.transfer_panel_open = false;
        state.capacity_panel_open = false;
    }
    // 左侧文案
    let text_max = (link_rect.left() - (badge.right() + 8.0) - 12.0).max(60.0);
    let mg = ellipsis_galley(ui, &msg, 11.5, fg, text_max);
    p.galley(pos2(badge.right() + 8.0, banner.center().y - mg.size().y * 0.5), mg, fg);
}

#[derive(Clone, Copy, PartialEq)]
enum SlimTone {
    Amber,
    Red,
}

fn drive_slim_banner(ui: &mut Ui, pal: &DrivePal, app_w: f32, pad_x: f32, tone: SlimTone, msg: &str) {
    let mut _dismiss = false;
    drive_slim_banner_dismiss(ui, pal, app_w, pad_x, tone, msg, &mut _dismiss);
}

fn drive_slim_banner_dismiss(
    ui: &mut Ui,
    pal: &DrivePal,
    app_w: f32,
    pad_x: f32,
    tone: SlimTone,
    msg: &str,
    dismiss: &mut bool,
) {
    let (fg, bg, border) = match tone {
        SlimTone::Amber => (pal.amber, pal.amber_soft, if pal.dark() { Color32::from_rgb(102, 76, 40) } else { Color32::from_rgb(248, 224, 186) }),
        SlimTone::Red => (pal.danger, pal.danger_soft, if pal.dark() { Color32::from_rgb(104, 52, 62) } else { Color32::from_rgb(246, 205, 212) }),
    };
    ui.add_space(8.0);
    let text_w = (app_w - pad_x * 2.0 - 40.0).max(80.0);
    let g = ui.painter().layout(msg.to_string(), FontId::proportional(11.5), fg, text_w);
    let h = g.size().y + 16.0;
    let (row, _) = ui.allocate_exact_size(vec2(app_w, h), Sense::hover());
    let rect = Rect::from_min_max(
        pos2(row.left() + pad_x, row.top()),
        pos2(row.right() - pad_x, row.bottom()),
    );
    let p = ui.painter().clone();
    p.rect_filled(rect, CornerRadius::same(9), bg);
    p.rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0, border), StrokeKind::Inside);
    p.galley(pos2(rect.left() + 12.0, rect.top() + 8.0), g, fg);
    let cr = Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y), vec2(20.0, 20.0));
    let cresp = ui.interact(cr, ui.scope_id().with(("slim_close", msg.len())), Sense::click());
    if cresp.hovered() {
        p.rect_filled(cr, CornerRadius::same(5), alpha(fg, 22));
    }
    paint_dicon(&p, cr.shrink(4.5), DIcon::Close, fg, 1.8);
    if cresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        *dismiss = true;
    }
}

// ---------------------------------------------------------------------------
// 内容卡片
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn drive_content_card(
    ui: &mut Ui,
    _theme: &Theme,
    icons: &mut IconCache,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
    visible_files: &[CloudFileMeta],
    app_w: f32,
    pad_x: f32,
    max_list_h: f32,
) {
    ui.add_space(8.0);
    let left = pad_x;
    let card_w = app_w - pad_x * 2.0;
    ui.horizontal_top(|ui| {
        ui.add_space(left);
        ui.vertical(|ui| {
            ui.set_width(card_w);
            let card_frame = egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(13)
                .inner_margin(Margin::same(0))
                .shadow(egui::Shadow {
                    offset: [0, 2],
                    blur: 10,
                    spread: 0,
                    color: if pal.dark() {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 60)
                    } else {
                        Color32::from_rgba_unmultiplied(31, 48, 96, 12)
                    },
                });
            card_frame.show(ui, |ui| {
                ui.set_width(card_w);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                // 卡片头 40px
                let (head, _) = ui.allocate_exact_size(vec2(card_w, D_CARD_HEAD_H), Sense::hover());
                let p = ui.painter().clone();
                // 顶部极浅渐变头底
                p.rect_filled(
                    head,
                    CornerRadius { nw: 13, ne: 13, sw: 0, se: 0 },
                    if pal.dark() { pal.surface } else { Color32::from_rgb(252, 253, 255) },
                );
                p.line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(1.0, pal.border));
                drive_content_head(ui, &p, pal, state, visible_files, head, card_w);

                // 内容
                if state.cloud_scope == CloudScope::Trash {
                    drive_trash_body(ui, pal, state, can_operate, card_w, max_list_h + D_HEAD_H);
                } else {
                    let is_search = !state.inline.search.trim().is_empty();
                    drive_list_body(
                        ui,
                        _theme,
                        icons,
                        pal,
                        state,
                        can_operate,
                        visible_files,
                        is_search,
                        card_w,
                        max_list_h,
                    );
                }
            });
        });
    });
}

fn drive_content_head(
    ui: &mut Ui,
    p: &egui::Painter,
    pal: &DrivePal,
    state: &mut CloudUiState,
    visible_files: &[CloudFileMeta],
    head: Rect,
    card_w: f32,
) {
    let h = head.height();
    let mut x = head.left() + 14.0;
    let cy = head.center().y;

    // 范围标题
    let (scope_icon, scope_title): (Option<DIcon>, String) = match state.cloud_scope {
        CloudScope::Files => {
            // 返回按钮（有 cwd 或处于全盘搜索时展示）
            if !state.cwd.is_empty() {
                let br = Rect::from_center_size(pos2(x + 11.0, cy), vec2(22.0, 22.0));
                let bresp = ui.interact(br, ui.scope_id().with("cloud_head_back"), Sense::click());
                if bresp.hovered() {
                    p.rect_filled(br, CornerRadius::same(6), pal.surface_3);
                }
                paint_dicon(p, br.shrink(4.5), DIcon::Back, pal.secondary, 1.9);
                if bresp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("返回上一级").clicked() {
                    let parent = state
                        .cwd
                        .trim_end_matches('/')
                        .rsplit_once('/')
                        .map(|(a, _)| a.to_string())
                        .unwrap_or_default();
                    state.enter_dir(parent);
                }
                x += 26.0;
            }
            (Some(DIcon::Folder), state.active_name())
        }
        CloudScope::Recent => (Some(DIcon::History), "最近访问".to_string()),
        CloudScope::Favorites => (Some(DIcon::StarOn), "收藏".to_string()),
        CloudScope::Trash => (Some(DIcon::Delete), "回收站".to_string()),
    };
    if let Some(ic) = scope_icon {
        let ir = Rect::from_center_size(pos2(x + 8.0, cy), vec2(16.0, 16.0));
        paint_dicon(p, ir, ic, if state.cloud_scope == CloudScope::Favorites { pal.amber } else if state.cloud_scope == CloudScope::Trash { pal.muted } else { pal.primary }, 1.9);
        x += 22.0;
    }

    // 根名称 / 当前目录
    let has_cwd = state.cloud_scope == CloudScope::Files && !state.cwd.is_empty();
    let crumb_max = (card_w * 0.34).max(90.0);
    if !has_cwd {
        let g = ellipsis_galley(ui, &scope_title, 13.0, pal.text, crumb_max);
        let gw = g.size().x;
        let gr = Rect::from_min_size(pos2(x, cy - 12.0), vec2(gw + 2.0, 24.0));
        let gresp = ui.interact(gr, ui.scope_id().with("cloud_crumb_root"), Sense::click());
        if gresp.hovered() && state.cloud_scope == CloudScope::Files {
            p.rect_filled(gr.expand2(vec2(3.0, 0.0)), CornerRadius::same(5), pal.surface_3);
        }
        p.galley(pos2(x, cy - g.size().y * 0.5), g, pal.text);
        x += gw;
    } else {
        // 根链接
        let root_name = state.active_name();
        let root_max = (crumb_max * 0.6).max(70.0);
        let rg = ellipsis_galley(ui, &root_name, 13.0, pal.text, root_max);
        let rw = rg.size().x;
        let rr = Rect::from_min_size(pos2(x, cy - 12.0), vec2(rw + 2.0, 24.0));
        let rresp = ui.interact(rr, ui.scope_id().with("cloud_crumb_root_link"), Sense::click());
        if rresp.hovered() {
            p.rect_filled(rr.expand2(vec2(3.0, 0.0)), CornerRadius::same(5), pal.surface_3);
        }
        p.galley(pos2(x, cy - rg.size().y * 0.5), rg, if rresp.hovered() { pal.primary } else { pal.text });
        if rresp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("回到根目录").clicked() {
            state.enter_dir(String::new());
        }
        x += rw + 6.0;
        paint_dtext(p, pos2(x, cy), Align2::LEFT_CENTER, "/", 13.0, pal.muted, false);
        x += 10.0;
        let cur = state.cwd.rsplit('/').next().unwrap_or(&state.cwd).to_string();
        let cur_max = (card_w * 0.3).max(60.0);
        let cg = ellipsis_galley(ui, &cur, 13.0, pal.text, cur_max);
        p.galley(pos2(x, cy - cg.size().y * 0.5), cg.clone(), pal.text);
        x += cg.size().x;
    }

    // 回收站清空入口
    if state.cloud_scope == CloudScope::Trash && !visible_files.is_empty() {
        let (label, danger) = if state.trash_confirm_empty {
            ("确认清空全部？", true)
        } else {
            ("清空回收站", true)
        };
        let _ = danger;
        let g = p.layout_no_wrap(label.to_string(), FontId::proportional(11.5), Color32::PLACEHOLDER);
        let rw = g.size().x + 16.0;
        let rr = Rect::from_min_size(pos2(x + 10.0, cy - 12.0), vec2(rw, 24.0));
        let resp = ui.interact(rr, ui.scope_id().with("cloud_trash_empty_btn"), Sense::click());
        if resp.hovered() {
            p.rect_filled(rr, CornerRadius::same(6), pal.danger_soft);
        }
        p.galley(pos2(rr.left() + 8.0, cy - g.size().y * 0.5), g, pal.danger);
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            if state.trash_confirm_empty {
                state.empty_trash();
                state.trash_confirm_empty = false;
            } else {
                state.trash_confirm_empty = true;
            }
        }
        x += rw + 10.0;
    }
    let _ = x;

    // 右侧 meta（右 -> 左）
    let mut rx = head.right() - 14.0;
    let narrow = card_w < 620.0;

    // 容量胶囊
    let used = state
        .quota
        .as_ref()
        .map(|q| q.bytes_used)
        .unwrap_or_else(|| visible_files.iter().filter(|f| !f.is_dir()).map(|f| f.size).sum());
    let cap = state.quota.as_ref().and_then(|q| q.quota_bytes).filter(|v| *v > 0);
    let pct = cap.map(|c| (used as f64 / c as f64 * 100.0).clamp(0.0, 100.0) as f32);
    let usage_text = match cap {
        Some(c) => format!("已用 {} / {}", human_size(used), fmt_quota_short(c)),
        None => format!("已用 {}", human_size(used)),
    };
    let ug = p.layout_no_wrap(usage_text, FontId::proportional(11.5), Color32::PLACEHOLDER);
    let bar_w = 74.0;
    let show_bar = !narrow;
    let usage_w = 6.0 + ug.size().x + 7.0 + if show_bar { bar_w + 7.0 } else { 0.0 } + 11.0 + 6.0;
    if rx - usage_w > x + 90.0 {
        let ur = Rect::from_min_max(pos2(rx - usage_w, cy - 14.0), pos2(rx, cy + 14.0));
        let resp = ui.interact(ur, ui.scope_id().with("cloud_usage_btn"), Sense::click());
        if resp.hovered() {
            p.rect_filled(ur, CornerRadius::same(7), pal.surface_3);
        }
        let mut ux = ur.left() + 6.0;
        p.galley(pos2(ux, cy - ug.size().y * 0.5), ug.clone(), if resp.hovered() { pal.secondary } else { pal.muted });
        ux += ug.size().x + 7.0;
        if show_bar {
            let bar = Rect::from_min_size(pos2(ux, cy - 2.5), vec2(bar_w, 5.0));
            p.rect_filled(bar, CornerRadius::same(3), pal.surface_3);
            if let Some(pc) = pct {
                let fw = (bar_w * (pc / 100.0)).max(if used > 0 { 3.0 } else { 0.0 });
                if fw > 0.0 {
                    gradient_round_rect(
                        p,
                        Rect::from_min_size(bar.min, vec2(fw, 5.0)),
                        3.0,
                        Color32::from_rgb(83, 117, 255),
                        Color32::from_rgb(138, 107, 255),
                        true,
                    );
                }
            }
            ux += bar_w + 7.0;
        }
        // 小箭头（右向）
        let ax = ux + 4.0;
        p.line_segment([pos2(ax - 3.0, cy - 2.6), pos2(ax + 0.2, cy)], Stroke::new(1.6, if resp.hovered() { pal.primary } else { pal.muted }));
        p.line_segment([pos2(ax + 0.2, cy), pos2(ax - 3.0, cy + 2.6)], Stroke::new(1.6, if resp.hovered() { pal.primary } else { pal.muted }));
        if resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("查看容量详情").clicked() {
            state.capacity_panel_open = true;
            state.sync_detail_open = false;
            state.transfer_panel_open = false;
        }
        rx = ur.left();
    }

    // 共 N 项 · 占用
    if !narrow {
        let (count, bytes) = if state.cloud_scope == CloudScope::Trash {
            let now = now_ms_page();
            let q = state.inline.search.trim().to_lowercase();
            let filtered: Vec<_> = state
                .trash_entries
                .iter()
                .filter(|e| trash_entry_matches_kind_time(e, state.filter_kind, state.filter_time, now))
                .filter(|e| q.is_empty() || e.name.to_lowercase().contains(&q))
                .collect();
            (filtered.len(), filtered.iter().filter(|e| !e.is_dir).map(|e| e.size).sum::<u64>())
        } else {
            (
                visible_files.len(),
                visible_files.iter().filter(|f| !f.is_dir()).map(|f| f.size).sum::<u64>(),
            )
        };
        let text = format!("共 {count} 项 · 占用 {}", human_size(bytes));
        let tg = p.layout_no_wrap(text, FontId::proportional(11.5), Color32::PLACEHOLDER);
        let tw = tg.size().x + 18.0;
        if rx - tw > x + 70.0 {
            let sep_x = rx - 10.0;
            if rx - tw - 10.0 > x + 40.0 {
                p.line_segment([pos2(sep_x, cy - 6.5), pos2(sep_x, cy + 6.5)], Stroke::new(1.0, pal.border_strong));
            }
            p.galley(pos2(rx - 10.0 - tg.size().x, cy - tg.size().y * 0.5), tg, pal.muted);
            rx = rx - tw;
        }
    }

    // 同步时间（宽卡片时展示）
    if card_w >= 760.0 {
        let at = state.last_sync_detail.as_ref().map(|d| d.at_ms);
        let (dot_col, txt) = match at {
            Some(ms) => (pal.success, format!("同步于 {}", fmt_time_rel(ms))),
            None => (pal.muted, "尚未同步".to_string()),
        };
        let tg = p.layout_no_wrap(txt, FontId::proportional(11.5), Color32::PLACEHOLDER);
        let tw = tg.size().x + 13.0 + 18.0;
        if rx - tw > x + 70.0 {
            let sep_x = rx - 10.0;
            p.line_segment([pos2(sep_x, cy - 6.5), pos2(sep_x, cy + 6.5)], Stroke::new(1.0, pal.border_strong));
            let dot = pos2(rx - 10.0 - tw + 4.0, cy);
            p.circle_filled(dot, 4.5, alpha(dot_col, 38));
            p.circle_filled(dot, 2.5, dot_col);
            p.galley(pos2(dot.x + 8.0, cy - tg.size().y * 0.5), tg, dot_col);
            let _ = h;
        }
    }
}

fn fmt_quota_short(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else {
        human_size(bytes)
    }
}

// ---------------------------------------------------------------------------
// Toast（最近提示 / 通知）
// ---------------------------------------------------------------------------

fn drive_toast(ctx: &egui::Context, pal: &DrivePal, state: &mut CloudUiState) {
    let notice = state.last_notice.clone().unwrap_or_default();
    if notice.is_empty() || notice.starts_with("已同步") {
        return;
    }
    let now = ctx.input(|i| i.time);
    let timer_id = egui::Id::unique("cloud_toast_timer");
    let mut timer: Option<(String, f64)> = ctx.memory(|m| m.data.get_temp(timer_id));
    let start = match &timer {
        Some((t, at)) if *t == notice => *at,
        _ => {
            timer = Some((notice.clone(), now));
            ctx.memory_mut(|m| m.data.insert_temp(timer_id, timer.clone()));
            now
        }
    };
    let elapsed = (now - start) as f32;
    if elapsed > 3.6 || elapsed < 0.0 {
        return;
    }
    let fade = if elapsed > 3.0 { (1.0 - (elapsed - 3.0) / 0.6).clamp(0.0, 1.0) } else { 1.0 };
    let slide = (1.0 - (elapsed / 0.22).min(1.0)).powi(2);
    ctx.request_repaint();
    let _ = pal;
    egui::Area::new(egui::Id::unique("cloud_toast_area"))
        .order(egui::Order::Tooltip)
        .anchor(Align2::RIGHT_BOTTOM, [-24.0, -24.0 + slide * 14.0])
        .interactable(false)
        .show(ctx, |ui| {
            let bg = Color32::from_rgba_unmultiplied(27, 36, 64, (246.0 * fade) as u8);
            let g = ui.painter().layout_no_wrap(notice.clone(), FontId::proportional(12.0), Color32::WHITE);
            let w = g.size().x + 28.0;
            let h = g.size().y.max(18.0) + 16.0;
            let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(10),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
                StrokeKind::Inside,
            );
            ui.painter().galley(
                pos2(rect.left() + 14.0, rect.center().y - g.size().y * 0.5),
                g,
                Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * fade) as u8),
            );
        });
}
