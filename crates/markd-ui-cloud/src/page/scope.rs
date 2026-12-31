//! 云盘范围视图：范围切换栏、回收站区域、批量操作栏与列表列宽。

use super::empty_state::*;
use super::style::*;
use super::view::*;
use super::*;

pub(super) const D_ROW_H: f32 = 44.0;
pub(super) const ROW_H: f32 = 44.0;
pub(super) const D_HEAD_H: f32 = 32.0;
pub(super) const D_FOOT_H: f32 = 34.0;
pub(super) const D_CARD_HEAD_H: f32 = 38.0;
pub(super) const D_PAD: f32 = 16.0;

pub(super) struct DCols {
    pub(super) name_x: f32,
    pub(super) name_max_w: f32,
    pub(super) size_x: f32,
    pub(super) time_x: f32,
    pub(super) status_x: f32,
    pub(super) act_right: f32,
}

pub(super) fn d_columns(w: f32) -> DCols {
    // 设计稿 colgroup：37% / 10% / 18% / 11% / 24%，单元格左右内边距 16。
    let f_name = if w < 719.0 { 0.34 } else { 0.37 };
    let f_size = 0.10;
    let f_time = if w < 719.0 { 0.19 } else { 0.18 };
    let pad = if w < 520.0 { 10.0 } else { D_PAD };
    let c1 = w * f_name;
    let c2 = c1 + w * f_size;
    let c3 = c2 + w * f_time;
    let name_x = pad;
    let name_max_w = (c1 - name_x - 10.0).max(60.0);
    DCols {
        name_x,
        name_max_w,
        size_x: c1 + pad,
        time_x: c2 + pad,
        status_x: c3 + pad,
        act_right: w - pad,
    }
}

pub(super) fn draw_pill_badge(
    painter: &egui::Painter,
    left: f32,
    cy: f32,
    text: &str,
    fg: Color32,
    bg: Color32,
    dot: bool,
) {
    // 设计稿 .badge：字号 11、padding 2px 8px、圆点 4、gap 4。
    let g = painter.layout_no_wrap(text.to_string(), FontId::proportional(11.0), fg);
    let dot_w = if dot { 4.0 + 4.0 } else { 0.0 };
    let w = g.size().x + dot_w + 16.0;
    let pill = Rect::from_min_size(pos2(left, cy - 10.0), vec2(w, 20.0));
    painter.rect_filled(pill, CornerRadius::same(10), bg);
    if dot {
        painter.circle_filled(pos2(left + 8.0 + 2.0, cy), 2.0, fg);
    }
    let tx = left + 8.0 + dot_w;
    painter.galley(pos2(tx, cy - g.size().y * 0.5), g.clone(), fg);
    painter.galley(pos2(tx + 0.25, cy - g.size().y * 0.5), g, fg);
}

pub(super) fn drive_status_badge(
    painter: &egui::Painter,
    pal: &DrivePal,
    left: f32,
    cy: f32,
    is_dir: bool,
    cached: bool,
) {
    if is_dir {
        draw_pill_badge(
            painter,
            left,
            cy,
            "目录",
            pal.muted,
            if is_dark_like(pal) {
                Color32::from_rgb(43, 52, 70)
            } else {
                Color32::from_rgb(241, 243, 248)
            },
            true,
        );
    } else if cached {
        draw_pill_badge(
            painter,
            left,
            cy,
            "已缓存",
            pal.success,
            pal.success_soft,
            true,
        );
    } else {
        draw_pill_badge(
            painter,
            left,
            cy,
            "仅云端",
            pal.primary,
            pal.primary_soft,
            true,
        );
    }
}

/// 顶部范围标签：全部文件 / 最近访问 / 收藏 / 回收站 + 类型 / 时间过滤 + 传输 / 冲突中心入口。
pub(super) fn drive_scope_bar(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState) {
    let conflict_count = state.conflicts.iter().filter(|c| !c.resolved).count();
    let active_tasks = state
        .transfers
        .iter()
        .filter(|t| {
            matches!(
                t.state,
                TransferTaskState::Running | TransferTaskState::Queued
            )
        })
        .count();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for scope in [
            CloudScope::Files,
            CloudScope::Recent,
            CloudScope::Favorites,
            CloudScope::Trash,
        ] {
            let active = state.cloud_scope == scope;
            let label = match scope {
                CloudScope::Trash if !state.trash_entries.is_empty() => {
                    format!("{} {}", scope.label(), state.trash_entries.len())
                }
                _ => scope.label().to_string(),
            };
            if drive_button(
                ui,
                pal,
                &label,
                None,
                if active {
                    DBtnKind::Primary
                } else {
                    DBtnKind::Default
                },
                None,
            )
            .clicked()
            {
                state.set_cloud_scope(scope);
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let tlabel = if active_tasks > 0 {
                format!("传输队列 · {active_tasks}")
            } else {
                "传输队列".to_string()
            };
            if drive_button(ui, pal, &tlabel, Some(DIcon::Download), DBtnKind::Sm, None).clicked() {
                state.transfer_panel_open = !state.transfer_panel_open;
                state.conflict_center_open = false;
            }
            if conflict_count > 0
                && drive_button(
                    ui,
                    pal,
                    &format!("冲突 {conflict_count}"),
                    None,
                    DBtnKind::SmDanger,
                    None,
                )
                .clicked()
            {
                state.conflict_center_open = !state.conflict_center_open;
                state.transfer_panel_open = false;
            }
        });
    });
    if state.cloud_scope != CloudScope::Trash {
        ui.add_space(7.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let kind_label = match state.filter_kind {
                1 => "类型：文件夹",
                2 => "类型：Markdown",
                3 => "类型：其他",
                _ => "类型：全部",
            };
            if drive_button(ui, pal, kind_label, None, DBtnKind::Sm, None).clicked() {
                state.filter_kind = (state.filter_kind + 1) % 4;
            }
            let time_label = match state.filter_time {
                1 => "时间：7 天内",
                2 => "时间：30 天内",
                _ => "时间：不限",
            };
            if drive_button(ui, pal, time_label, None, DBtnKind::Sm, None).clicked() {
                state.filter_time = (state.filter_time + 1) % 3;
            }
            if state.cloud_scope == CloudScope::Recent
                && drive_button(ui, pal, "清空最近记录", None, DBtnKind::Sm, None).clicked()
            {
                state.clear_recent();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("按住 ⌘/Ctrl 点击条目可多选")
                        .size(11.0)
                        .color(pal.muted),
                );
            });
        });
    }
}

pub(super) fn now_ms_page() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub(super) fn trash_entry_matches_kind_time(
    e: &markd_core_cloud::TrashEntry,
    filter_kind: u8,
    filter_time: u8,
    now: i64,
) -> bool {
    let kind_ok = match filter_kind {
        1 => e.is_dir,
        2 => !e.is_dir && (e.name.ends_with(".md") || e.name.ends_with(".markdown")),
        3 => !e.is_dir && !(e.name.ends_with(".md") || e.name.ends_with(".markdown")),
        _ => true,
    };
    let time_ok = match filter_time {
        1 => e.deleted_at_ms >= now - 7 * 24 * 60 * 60 * 1000,
        2 => e.deleted_at_ms >= now - 30 * 24 * 60 * 60 * 1000,
        _ => true,
    };
    kind_ok && time_ok
}

/// 回收站面板：列表 + 恢复 / 彻底删除 / 清空（均带二次确认）。
pub(super) fn drive_trash_area(
    ui: &mut Ui,
    _theme: &Theme,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
) {
    let pal = *pal;
    let w = ui.available_width().max(320.0);
    let card_h = ui.available_height().max(280.0);
    let now = now_ms_page();
    let query = state.inline.search.trim().to_lowercase();
    let entries: Vec<markd_core_cloud::TrashEntry> = state
        .trash_entries
        .iter()
        .filter(|e| {
            (query.is_empty()
                || e.name.to_lowercase().contains(&query)
                || e.parent.to_lowercase().contains(&query))
                && trash_entry_matches_kind_time(e, state.filter_kind, state.filter_time, now)
        })
        .cloned()
        .collect();
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(12)
        .inner_margin(Margin::same(0))
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: pal.shadow,
        })
        .show(ui, |ui| {
            ui.set_width(w);
            ui.set_min_height((card_h - 2.0).max(260.0));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let (head, _) = ui.allocate_exact_size(vec2(w, D_CARD_HEAD_H), Sense::hover());
            let hp = ui.painter().clone();
            let f_ic = Rect::from_center_size(
                pos2(head.left() + D_PAD + 7.5, head.center().y),
                vec2(15.0, 15.0),
            );
            paint_dicon(&hp, f_ic, DIcon::Delete, pal.primary, 1.9);
            paint_dtext(
                &hp,
                pos2(head.left() + D_PAD + 22.0, head.center().y),
                Align2::LEFT_CENTER,
                "回收站",
                13.5,
                pal.text,
                true,
            );
            paint_dtext(
                &hp,
                pos2(head.left() + D_PAD + 72.0, head.center().y),
                Align2::LEFT_CENTER,
                &format!("共 {} 项 · 默认保留 30 天", entries.len()),
                11.0,
                pal.muted,
                false,
            );
            // 右侧清空按钮
            let mut clear_now = false;
            ui.scope_builder(
                UiBuilder::new().max_rect(Rect::from_min_max(
                    pos2(head.right() - D_PAD - 112.0, head.top() + 7.0),
                    pos2(head.right() - D_PAD, head.bottom() - 7.0),
                )),
                |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if state.trash_confirm_empty {
                            if drive_button(ui, &pal, "确认清空", None, DBtnKind::SmDanger, None)
                                .clicked()
                            {
                                clear_now = true;
                            }
                            if drive_button(ui, &pal, "取消", None, DBtnKind::Sm, None).clicked()
                            {
                                state.trash_confirm_empty = false;
                            }
                        } else if drive_button(
                            ui,
                            &pal,
                            "清空回收站",
                            Some(DIcon::Delete),
                            DBtnKind::Sm,
                            None,
                        )
                        .clicked()
                        {
                            state.trash_confirm_empty = true;
                        }
                    });
                },
            );
            if clear_now && can_operate {
                state.empty_trash();
                state.trash_confirm_empty = false;
            }
            hp.line_segment(
                [head.left_bottom(), head.right_bottom()],
                Stroke::new(1.0, pal.border),
            );
            if state.trash_loading {
                drive_empty_state(
                    ui,
                    &pal,
                    true,
                    false,
                    false,
                    card_h - D_CARD_HEAD_H,
                    false,
                    state,
                    can_operate,
                    &mut None,
                );
                return;
            }
            if entries.is_empty() {
                drive_empty_state(
                    ui,
                    &pal,
                    false,
                    false,
                    true,
                    card_h - D_CARD_HEAD_H,
                    false,
                    state,
                    can_operate,
                    &mut None,
                );
                ui.painter().text(
                    pos2(ui.min_rect().center().x, ui.min_rect().center().y + 80.0),
                    Align2::CENTER_CENTER,
                    "回收站是空的",
                    FontId::proportional(13.0),
                    pal.muted,
                );
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt(format!("cloud_drive_trash:{}", state.active_id()))
                .auto_shrink([false, false])
                .max_height(card_h - D_CARD_HEAD_H - D_FOOT_H)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    for (idx, e) in entries.iter().enumerate() {
                        let (rect, _) = ui.allocate_exact_size(vec2(w, 58.0), Sense::hover());
                        let p = ui.painter().clone();
                        if idx % 2 == 1 {
                            p.rect_filled(rect, 0.0, pal.row_hover);
                        }
                        p.line_segment(
                            [
                                pos2(rect.left() + D_PAD, rect.bottom()),
                                pos2(rect.right() - D_PAD, rect.bottom()),
                            ],
                            Stroke::new(1.0, pal.row_line),
                        );
                        let ir = Rect::from_center_size(
                            pos2(rect.left() + D_PAD + 15.0, rect.center().y),
                            vec2(26.0, 26.0),
                        );
                        paint_drive_file_icon(&p, ir, &pal, e.is_dir, &e.name);
                        let tx = rect.left() + D_PAD + 40.0;
                        let max_w = (w - D_PAD * 2.0 - 40.0 - 200.0).max(120.0);
                        let g = ellipsis_galley(ui, &e.name, 12.5, pal.text, max_w);
                        p.galley(pos2(tx, rect.center().y - 15.0), g, pal.text);
                        let where_txt = if e.parent.is_empty() {
                            "根目录".to_string()
                        } else {
                            e.parent.clone()
                        };
                        let mut meta = format!("{} · 剩余 {} 天", where_txt, e.remaining_days(now));
                        if e.is_dir {
                            meta.push_str(&format!(" · {} 个文件", e.item_count));
                        } else {
                            meta.push_str(&format!(" · {}", human_size(e.size)));
                        }
                        let mg = ellipsis_galley(ui, &meta, 11.0, pal.muted, max_w);
                        p.galley(pos2(tx, rect.center().y + 4.0), mg, pal.muted);
                        // 右侧操作按钮
                        let btn_rect = Rect::from_min_max(
                            pos2(rect.right() - D_PAD - 178.0, rect.top() + 14.0),
                            pos2(rect.right() - D_PAD, rect.bottom() - 14.0),
                        );
                        let mut restore = false;
                        let mut purge = false;
                        let mut cancel = false;
                        let confirming =
                            state.trash_confirm_purge.as_deref() == Some(e.file_id.as_str());
                        let mut child = ui.new_child(
                            UiBuilder::new()
                                .max_rect(btn_rect)
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        child.spacing_mut().item_spacing.x = 6.0;
                        if confirming {
                            if drive_button(
                                &mut child,
                                &pal,
                                "确认删除",
                                None,
                                DBtnKind::SmDanger,
                                None,
                            )
                            .clicked()
                            {
                                purge = true;
                            }
                            if drive_button(&mut child, &pal, "取消", None, DBtnKind::Sm, None)
                                .clicked()
                            {
                                cancel = true;
                            }
                        } else {
                            if drive_button(
                                &mut child,
                                &pal,
                                "恢复",
                                None,
                                DBtnKind::SmPrimary,
                                None,
                            )
                            .clicked()
                            {
                                restore = true;
                            }
                            if drive_button(
                                &mut child,
                                &pal,
                                "彻底删除",
                                None,
                                DBtnKind::SmDanger,
                                None,
                            )
                            .clicked()
                            {
                                state.trash_confirm_purge = Some(e.file_id.clone());
                            }
                        }
                        if restore && can_operate {
                            state.restore_trash(&e.file_id, &e.name);
                        }
                        if purge && can_operate {
                            state.purge_trash(&e.file_id);
                            state.trash_confirm_purge = None;
                        }
                        if cancel {
                            state.trash_confirm_purge = None;
                        }
                    }
                });
            // footer
            let (foot, _) = ui.allocate_exact_size(vec2(w, D_FOOT_H), Sense::hover());
            let fp = ui.painter().clone();
            fp.rect_filled(
                foot,
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 11,
                    se: 11,
                },
                pal.foot_bg,
            );
            fp.line_segment(
                [foot.left_top(), foot.right_top()],
                Stroke::new(1.0, pal.border),
            );
            fp.text(
                pos2(foot.left() + D_PAD, foot.center().y),
                Align2::LEFT_CENTER,
                "删除的文件会先进入回收站，到期后自动清理",
                FontId::proportional(11.0),
                pal.muted,
            );
        });
}

/// 多选批量操作条（已选 N 项 + 收藏 / 移动 / 复制 / 删除 / 取消）。
pub(super) fn drive_batch_bar(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    w: f32,
) -> bool {
    let count = state.batch_selected.len();
    if count == 0 {
        return false;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, 0.0, pal.primary_soft);
    p.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, pal.border),
    );
    let items = state.selected_batch_items();
    let inner = rect.shrink2(vec2(D_PAD, 7.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 6.0;
    child.label(
        RichText::new(format!("已选 {count} 项"))
            .size(12.0)
            .strong()
            .color(pal.primary),
    );
    if drive_button(&mut child, pal, "收藏", None, DBtnKind::Sm, None).clicked() {
        state.batch_toggle_favorite();
    }
    if drive_button(&mut child, pal, "移动", None, DBtnKind::Sm, None).clicked() {
        state.open_batch_transfer_dialog(TransferMode::Move, items.clone());
    }
    if drive_button(&mut child, pal, "复制", None, DBtnKind::Sm, None).clicked() {
        state.open_batch_transfer_dialog(TransferMode::Copy, items.clone());
    }
    if drive_button(&mut child, pal, "删除", None, DBtnKind::SmDanger, None).clicked() {
        state.open_batch_delete_dialog();
    }
    child.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if drive_button(ui, pal, "取消选择", None, DBtnKind::Sm, None).clicked() {
            state.clear_batch_selection();
        }
    });
    true
}
