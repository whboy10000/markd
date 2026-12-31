//! 云盘文件列表 / 网格视图与条目交互。

use super::context_menu::*;
use super::empty_state::*;
use super::inline_row::*;
use super::scope::*;
use super::style::*;
use super::*;


/// 计算虚拟列表需要渲染的可见行区间 `[first, last)`（含 1 行上下缓冲）。
pub(super) fn visible_row_range(
    total: usize,
    rows_top: f32,
    viewport_top: f32,
    viewport_h: f32,
) -> (usize, usize) {
    if total == 0 {
        return (0, 0);
    }
    let first = (((viewport_top - rows_top) / D_ROW_H).floor() as isize).max(0) as usize;
    let visible_n = (viewport_h.max(0.0) / D_ROW_H).ceil() as usize + 2;
    let first = first.min(total);
    let last = (first + visible_n).min(total);
    (first, last)
}

pub(super) fn drive_list_area(
    ui: &mut Ui,
    theme: &Theme,
    icons: &mut IconCache,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
) {
    let pal = *pal;
    let w = ui.available_width().max(320.0);
    let card_h = ui.available_height().max(280.0);
    let mut blank_menu_at: Option<Pos2> = None;
    let mut item_menu_at: Option<ItemMenuState> = None;

    let loading = state.listing;
    let creating = state.inline.new_folder.clone();
    let creating_file = state.inline.new_file.clone();
    let filter = state.inline.search.trim().to_lowercase();
    let scope = state.cloud_scope;
    let now = now_ms_page();
    let kind_filter = state.filter_kind;
    let time_filter = state.filter_time;
    let base: Vec<CloudFileMeta> = match scope {
        CloudScope::Files => {
            if filter.is_empty() {
                state.files.clone()
            } else if state.all_files.is_empty() {
                state.files.clone()
            } else {
                state.all_files.clone()
            }
        }
        CloudScope::Recent => state.recent_metas(),
        CloudScope::Favorites => state.favorite_metas(),
        CloudScope::Trash => Vec::new(),
    };
    let day_ms = 24 * 60 * 60 * 1000i64;
    let mut files: Vec<CloudFileMeta> = base
        .into_iter()
        .filter(|f| {
            if f.deleted {
                return false;
            }
            let query_ok = filter.is_empty()
                || f.name.to_lowercase().contains(&filter)
                || f.rel_path().to_lowercase().contains(&filter);
            let kind_ok = match kind_filter {
                1 => f.is_dir(),
                2 => {
                    !f.is_dir()
                        && (f.name.to_lowercase().ends_with(".md")
                            || f.name.to_lowercase().ends_with(".markdown"))
                }
                3 => {
                    !f.is_dir()
                        && !(f.name.to_lowercase().ends_with(".md")
                            || f.name.to_lowercase().ends_with(".markdown"))
                }
                _ => true,
            };
            let time_ok = match time_filter {
                1 => f.updated_at_ms >= now - 7 * day_ms,
                2 => f.updated_at_ms >= now - 30 * day_ms,
                _ => true,
            };
            query_ok && kind_ok && time_ok
        })
        .collect();
    let global_view =
        !filter.is_empty() || matches!(scope, CloudScope::Recent | CloudScope::Favorites);
    let sort_key = state.cloud_sort_key;
    let sort_desc = state.cloud_sort_desc;
    files.sort_by(|a, b| {
        let ad = a.is_dir();
        let bd = b.is_dir();
        if ad != bd {
            return if ad {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            };
        }
        let ord = match sort_key {
            1 => a.size.cmp(&b.size),
            2 => a.updated_at_ms.cmp(&b.updated_at_ms),
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        };
        let ord = if sort_desc { ord.reverse() } else { ord };
        ord.then_with(|| a.name.cmp(&b.name))
    });
    let filtered_count = files.len();
    let has_creating = creating.is_some() || creating_file.is_some();
    let search_active = !filter.is_empty()
        || !matches!(scope, CloudScope::Files)
        || kind_filter > 0
        || time_filter > 0;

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

            // ---- 卡片头：文件夹图标 + 当前云盘名 + 「共 N 项」胶囊 ----
            let (head, _) = ui.allocate_exact_size(vec2(w, D_CARD_HEAD_H), Sense::hover());
            let hp = ui.painter().clone();
            let f_ic = Rect::from_center_size(
                pos2(head.left() + D_PAD + 7.5, head.center().y),
                vec2(15.0, 15.0),
            );
            paint_dicon(&hp, f_ic, DIcon::Folder, pal.primary, 1.9);
            let header_title = if !filter.is_empty() {
                format!("搜索：{}", state.inline.search.trim())
            } else {
                match scope {
                    CloudScope::Files => state.active_name(),
                    CloudScope::Recent => "最近访问".to_string(),
                    CloudScope::Favorites => "收藏".to_string(),
                    CloudScope::Trash => "回收站".to_string(),
                }
            };
            paint_dtext(
                &hp,
                pos2(head.left() + D_PAD + 22.0, head.center().y),
                Align2::LEFT_CENTER,
                &header_title,
                13.5,
                pal.text,
                true,
            );
            let count_txt = format!("共 {filtered_count} 项");
            let cg = hp.layout_no_wrap(count_txt, FontId::proportional(11.0), Color32::PLACEHOLDER);
            let pill_w = cg.size().x + 16.0;
            let pill = Rect::from_min_size(
                pos2(head.right() - D_PAD - pill_w, head.center().y - 10.0),
                vec2(pill_w, 20.0),
            );
            hp.rect_filled(pill, CornerRadius::same(10), pal.surface_subtle);
            hp.rect_stroke(
                pill,
                CornerRadius::same(10),
                Stroke::new(1.0, pal.border),
                StrokeKind::Inside,
            );
            hp.galley(
                pos2(
                    pill.center().x - cg.size().x * 0.5,
                    pill.center().y - cg.size().y * 0.5,
                ),
                cg,
                pal.secondary,
            );

            // ---- 多选批量操作条 ----
            if drive_batch_bar(ui, &pal, state, w) {
                // 批量条自带底部分隔线；继续渲染列表 / 网格
            }

            // ---- 列表表头（仅列表视图显示） ----
            let save_cols = d_columns(w);
            if !state.cloud_view_grid {
                let (hrect, _) = ui.allocate_exact_size(vec2(w, D_HEAD_H), Sense::hover());
                let hpainter = ui.painter().clone();
                hpainter.rect_filled(hrect, 0.0, pal.surface_subtle);
                hpainter.line_segment(
                    [hrect.left_top(), hrect.right_top()],
                    Stroke::new(1.0, pal.border),
                );
                hpainter.line_segment(
                    [hrect.left_bottom(), hrect.right_bottom()],
                    Stroke::new(1.0, pal.border),
                );
                let hy = hrect.center().y;
                let mut sort_click: Option<u8> = None;
                let mut draw_sort_head = |left: f32, right: f32, x0: f32, label: &str, key: u8| {
                    let rect = Rect::from_min_max(
                        pos2(hrect.left() + left, hrect.top()),
                        pos2(hrect.left() + right, hrect.bottom()),
                    );
                    let resp = ui.interact(
                        rect,
                        ui.scope_id().with(("cloud_sort_head", key)),
                        Sense::click(),
                    );
                    let active = sort_key == key;
                    let x = hrect.left() + x0;
                    let fg = if active || resp.hovered() {
                        pal.primary
                    } else {
                        pal.muted
                    };
                    let g = hpainter.layout_no_wrap(
                        label.to_string(),
                        FontId::proportional(11.0),
                        Color32::PLACEHOLDER,
                    );
                    hpainter.galley(pos2(x, hy - g.size().y * 0.5), g.clone(), fg);
                    hpainter.galley(pos2(x + 0.25, hy - g.size().y * 0.5), g.clone(), fg);
                    let arrow = if active {
                        if sort_desc { "▼" } else { "▲" }
                    } else {
                        "↕"
                    };
                    let acolor = if active {
                        pal.primary
                    } else {
                        alpha(pal.muted, 115)
                    };
                    hpainter.text(
                        pos2(x + g.size().x + 4.0, hy),
                        Align2::LEFT_CENTER,
                        arrow,
                        FontId::proportional(9.0),
                        acolor,
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        sort_click = Some(key);
                    }
                };
                let col1 = w * if w < 719.0 { 0.34 } else { 0.37 };
                let col2 = col1 + w * 0.10;
                let col3 = col2 + w * if w < 719.0 { 0.19 } else { 0.18 };
                draw_sort_head(0.0, col1, save_cols.name_x, "名称", 0);
                draw_sort_head(col1, col2, save_cols.size_x - hrect.left(), "大小", 1);
                draw_sort_head(col2, col3, save_cols.time_x - hrect.left(), "修改时间", 2);
                paint_dtext(
                    &hpainter,
                    pos2(hrect.left() + save_cols.status_x, hy),
                    Align2::LEFT_CENTER,
                    "状态",
                    11.0,
                    pal.muted,
                    true,
                );
                paint_dtext(
                    &hpainter,
                    pos2(hrect.right() - D_PAD, hy),
                    Align2::RIGHT_CENTER,
                    "操作",
                    11.0,
                    pal.muted,
                    true,
                );
                if let Some(k) = sort_click {
                    if state.cloud_sort_key == k {
                        state.cloud_sort_desc = !state.cloud_sort_desc;
                    } else {
                        state.cloud_sort_key = k;
                        state.cloud_sort_desc = false;
                    }
                }
            }

            // 行尾到列表底部之间的空白：右键也能弹出菜单
            let pointer_released = ui.input(|i| i.pointer.any_released());
            let pointer_pos = ui.ctx().pointer_interact_pos();
            let dragging_entry = state.drag_entry.clone();

            let mut open_id: Option<String> = None;
            let mut enter_id: Option<String> = None;
            let mut version_req: Option<(String, i64)> = None;
            let mut shortcut_click: Option<(String, bool, String)> = None;
            let mut shortcut_remove: Option<String> = None;
            let mut drag_drop_folder: Option<String> = None;

            let body_h = (ui.available_height() - D_FOOT_H - 2.0).max(120.0);

            let show_loading = loading && state.files.is_empty() && !has_creating;
            let show_empty = !show_loading && files.is_empty() && !has_creating;

            if state.cloud_view_grid {
                // ================= 网格视图 =================
                let scroll_opacity = state.list_reveal_opacity();
                egui::ScrollArea::vertical()
                    .id_salt(format!(
                        "cloud_drive_grid:{}:{}:{:?}",
                        state.active_id(),
                        state.cwd,
                        state.cloud_scope
                    ))
                    .auto_shrink([false, false])
                    .max_height(body_h)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        if scroll_opacity < 0.999 {
                            ui.set_opacity(scroll_opacity);
                        }
                        if show_loading {
                            drive_empty_state(
                                ui,
                                &pal,
                                true,
                                false,
                                false,
                                body_h,
                                false,
                                state,
                                can_operate,
                                &mut blank_menu_at,
                            );
                            return;
                        }
                        if show_empty {
                            drive_empty_state(
                                ui,
                                &pal,
                                false,
                                state.files.is_empty(),
                                search_active,
                                body_h,
                                false,
                                state,
                                can_operate,
                                &mut blank_menu_at,
                            );
                            return;
                        }
                        let area_w = ui.available_width();
                        // 设计稿 .grid-view：padding 4px 16px 16px，minmax(165px,1fr)，gap 10。
                        ui.add_space(4.0);
                        let pad = 16.0;
                        let gap = 10.0;
                        let card_w_min = 165.0;
                        let cols_n = (((area_w - pad * 2.0 + gap) / (card_w_min + gap)).floor()
                            as usize)
                            .max(1);
                        let card_w = ((area_w - pad * 2.0 - gap * (cols_n - 1) as f32)
                            / cols_n as f32)
                            .max(120.0);
                        let card_h = 145.0;
                        for chunk in files.chunks(cols_n) {
                            let (row_rect, _) =
                                ui.allocate_exact_size(vec2(area_w, card_h + gap), Sense::hover());
                            for (ci, f) in chunk.iter().enumerate() {
                                let is_dir = f.is_dir();
                                // 位置必须相对当前滚动行 `row_rect` 的左缘计算；直接写
                                // `pad` 会落到窗口/侧栏的绝对坐标，把整组卡片推到左侧被裁掉。
                                let card = Rect::from_min_size(
                                    pos2(
                                        row_rect.left() + pad + ci as f32 * (card_w + gap),
                                        row_rect.top(),
                                    ),
                                    vec2(card_w, card_h),
                                );
                                let resp = ui.interact(
                                    card,
                                    ui.scope_id().with(("cloud_grid_card", f.file_id.as_str())),
                                    Sense::click(),
                                );
                                let hovered = resp.hovered();
                                let selected = state.batch_selected.contains(&f.file_id);
                                let painter = ui.painter().clone();
                                if hovered || selected {
                                    // 0 6px 14px rgba(37,99,235,.08)
                                    painter.rect_filled(
                                        card.translate(vec2(0.0, 4.0)).expand(1.0),
                                        CornerRadius::same(10),
                                        Color32::from_rgba_unmultiplied(37, 99, 235, 20),
                                    );
                                }
                                painter.rect_filled(
                                    card,
                                    CornerRadius::same(10),
                                    if selected {
                                        pal.primary_soft
                                    } else {
                                        pal.surface
                                    },
                                );
                                painter.rect_stroke(
                                    card,
                                    CornerRadius::same(10),
                                    Stroke::new(
                                        1.0,
                                        if selected {
                                            pal.primary
                                        } else if hovered {
                                            Color32::from_rgb(195, 214, 255)
                                        } else {
                                            pal.border
                                        },
                                    ),
                                    StrokeKind::Inside,
                                );
                                if selected {
                                    let chk = Rect::from_center_size(
                                        pos2(card.right() - 17.0, card.top() + 17.0),
                                        vec2(16.0, 16.0),
                                    );
                                    painter.circle_filled(chk.center(), 8.0, pal.primary);
                                    paint_dicon(
                                        &painter,
                                        chk.shrink(3.0),
                                        DIcon::Check,
                                        Color32::WHITE,
                                        2.4,
                                    );
                                }
                                if resp.secondary_clicked() {
                                    if let Some(pos) = resp
                                        .interact_pointer_pos()
                                        .or_else(|| ui.ctx().pointer_latest_pos())
                                    {
                                        item_menu_at = Some(ItemMenuState {
                                            file_id: f.file_id.clone(),
                                            name: f.name.clone(),
                                            is_dir,
                                            rel: f.rel_path(),
                                            rev: f.rev,
                                            pos,
                                        });
                                    }
                                }
                                // 图标 34×34，卡片内边距 12
                                let icon_rect = Rect::from_min_size(
                                    pos2(card.left() + 12.0, card.top() + 12.0),
                                    vec2(34.0, 34.0),
                                );
                                paint_drive_file_icon(&painter, icon_rect, &pal, is_dir, &f.name);
                                // 文件名 + 扩展名（12px）
                                let name_x = card.left() + 12.0;
                                let name_max = card.width() - 24.0;
                                let (base, ext) = split_name_ext(&f.name);
                                let ext_g = painter.layout_no_wrap(
                                    ext.to_string(),
                                    FontId::proportional(12.0),
                                    Color32::PLACEHOLDER,
                                );
                                let ext_w = if ext.is_empty() { 0.0 } else { ext_g.size().x };
                                let base_g = dtext_galley(
                                    ui,
                                    base,
                                    12.0,
                                    pal.text,
                                    false,
                                    (name_max - ext_w).max(24.0),
                                );
                                let name_y = card.top() + 55.0;
                                painter.galley(pos2(name_x, name_y), base_g.clone(), pal.text);
                                if !ext.is_empty() {
                                    painter.galley(
                                        pos2(name_x + base_g.size().x, name_y),
                                        ext_g,
                                        pal.muted,
                                    );
                                }
                                // 元信息：大小 / 状态（10.5px）
                                let meta_y = card.top() + 86.0;
                                let (left_meta, right_meta, right_fg) = if is_dir {
                                    ("文件夹".to_string(), String::new(), pal.muted)
                                } else {
                                    let cached = state.cached_ids.contains(&f.file_id);
                                    (
                                        human_size(f.size),
                                        if cached { "已缓存" } else { "仅云端" }.to_string(),
                                        if cached { pal.success } else { pal.primary },
                                    )
                                };
                                let left_meta = if global_view {
                                    let rel = f.rel_path();
                                    let parent = rel.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
                                    if parent.is_empty() {
                                        left_meta
                                    } else {
                                        parent.to_string()
                                    }
                                } else {
                                    left_meta
                                };
                                painter.text(
                                    pos2(name_x, meta_y),
                                    Align2::LEFT_CENTER,
                                    left_meta,
                                    FontId::proportional(10.5),
                                    pal.muted,
                                );
                                if !right_meta.is_empty() {
                                    painter.text(
                                        pos2(card.right() - 12.0, meta_y),
                                        Align2::RIGHT_CENTER,
                                        right_meta,
                                        FontId::proportional(10.5),
                                        right_fg,
                                    );
                                }
                                // 分隔线 + 4 个紧凑操作图标（24 高）
                                let div_y = card.top() + 101.0;
                                painter.line_segment(
                                    [
                                        pos2(card.left() + 12.0, div_y),
                                        pos2(card.right() - 12.0, div_y),
                                    ],
                                    Stroke::new(1.0, pal.row_line),
                                );
                                let mut action_taken = false;
                                let acts = [
                                    ("history", DIcon::History, false, "历史版本"),
                                    ("download", DIcon::Download, false, "下载到本地"),
                                    ("rename", DIcon::Rename, false, "重命名"),
                                    ("delete", DIcon::Delete, true, "删除"),
                                ];
                                let mut bx = card.left() + 12.0;
                                for (key, icon, danger, tip) in acts {
                                    let br = Rect::from_min_size(
                                        pos2(bx, div_y + 6.0),
                                        vec2(21.0, 24.0),
                                    );
                                    let bresp = ui.interact(
                                        br,
                                        ui.scope_id().with((
                                            "cloud_grid_act",
                                            f.file_id.as_str(),
                                            key,
                                        )),
                                        Sense::click(),
                                    );
                                    if bresp.hovered() {
                                        painter.rect_filled(
                                            br,
                                            CornerRadius::same(6),
                                            if danger {
                                                pal.danger_soft
                                            } else {
                                                pal.primary_soft
                                            },
                                        );
                                    }
                                    let fg = if bresp.hovered() {
                                        if danger { pal.danger } else { pal.primary }
                                    } else {
                                        pal.secondary
                                    };
                                    let ir = Rect::from_center_size(br.center(), vec2(11.0, 11.0));
                                    paint_dicon(&painter, ir, icon, fg, 2.0);
                                    let bresp = bresp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(tip);
                                    if bresp.clicked() {
                                        action_taken = true;
                                        match key {
                                            "history" => {
                                                if is_dir {
                                                    state.last_notice = Some(format!(
                                                        "「{}」暂无更早的历史版本",
                                                        f.name
                                                    ));
                                                } else {
                                                    state.open_history(&f.file_id, &f.name);
                                                }
                                            }
                                            "download" => {
                                                if let Some(dir) =
                                                    rfd::FileDialog::new().pick_folder()
                                                {
                                                    if is_dir {
                                                        state.batch_download(&f.file_id, dir);
                                                    } else {
                                                        state.download_to(&f.file_id, dir);
                                                    }
                                                }
                                            }
                                            "rename" => {
                                                if !can_operate {
                                                    state.last_notice = Some(
                                                        state
                                                            .is_read_only_notice()
                                                            .unwrap_or(
                                                                "云盘尚未就绪，请先完成初始化",
                                                            )
                                                            .to_string(),
                                                    );
                                                } else {
                                                    state.cloud_view_grid = false;
                                                    state.inline.rename =
                                                        Some((f.file_id.clone(), f.name.clone()));
                                                }
                                            }
                                            _ => {
                                                if !can_operate {
                                                    state.last_notice = Some(
                                                        state
                                                            .is_read_only_notice()
                                                            .unwrap_or(
                                                                "云盘尚未就绪，请先完成初始化",
                                                            )
                                                            .to_string(),
                                                    );
                                                } else {
                                                    state.delete_dialog = Some(DeleteDialog {
                                                        file_id: f.file_id.clone(),
                                                        name: f.name.clone(),
                                                        is_dir,
                                                    });
                                                }
                                            }
                                        }
                                    }
                                    bx += 22.0;
                                }
                                if !action_taken && resp.clicked() {
                                    let multi = ui.input(|i| {
                                        i.modifiers.command || i.modifiers.ctrl || i.modifiers.shift
                                    });
                                    if multi {
                                        state.toggle_batch_select(&f.file_id);
                                    } else {
                                        state.clear_batch_selection();
                                        if is_dir {
                                            enter_id = Some(f.file_id.clone());
                                        } else {
                                            open_id = Some(f.file_id.clone());
                                        }
                                    }
                                }
                                if hovered && !action_taken {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                            }
                        }
                        // 网格空白区域右键菜单
                        let used = ui.min_rect().height();
                        let remain = (body_h - used - 4.0).max(0.0);
                        if remain > 1.0 {
                            let (_, blank) =
                                ui.allocate_exact_size(vec2(area_w, remain), Sense::click());
                            if blank.secondary_clicked() {
                                blank_menu_at = blank
                                    .interact_pointer_pos()
                                    .or_else(|| ui.ctx().pointer_latest_pos());
                            }
                        }
                    });
            } else {
                // ================= 列表视图 =================
                let scroll_h = body_h;
                let list_opacity = state.list_reveal_opacity();
                egui::ScrollArea::vertical()
                    .id_salt(format!(
                        "cloud_drive_list:{}:{}:{:?}",
                        state.active_id(),
                        state.cwd,
                        state.cloud_scope
                    ))
                    .auto_shrink([false, false])
                    .max_height(scroll_h)
                    .show_viewport(ui, |ui, viewport| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        if list_opacity < 0.999 {
                            ui.set_opacity(list_opacity);
                        }
                        let row_w = ui.available_width();
                        let cols = d_columns(row_w);
                        if show_loading {
                            drive_empty_state(
                                ui,
                                &pal,
                                true,
                                false,
                                false,
                                scroll_h,
                                true,
                                state,
                                can_operate,
                                &mut blank_menu_at,
                            );
                            return;
                        }
                        // 快捷访问（根目录，仅用户主动添加后出现）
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
                                let bp = ui.painter().clone();
                                bp.line_segment(
                                    [
                                        pos2(bar.left(), bar.bottom()),
                                        pos2(bar.right(), bar.bottom()),
                                    ],
                                    Stroke::new(1.0, pal.row_line),
                                );
                                bp.text(
                                    pos2(bar.left() + D_PAD, bar.center().y),
                                    Align2::LEFT_CENTER,
                                    "快捷访问",
                                    FontId::proportional(12.0),
                                    pal.muted,
                                );
                                let mut x = bar.left() + D_PAD + 62.0;
                                for s in &quick {
                                    let galley = bp.layout_no_wrap(
                                        s.name.clone(),
                                        FontId::proportional(12.5),
                                        pal.text,
                                    );
                                    let cw = galley.size().x + 40.0;
                                    if x + cw > bar.right() - 8.0 {
                                        break;
                                    }
                                    let cr = Rect::from_min_size(
                                        pos2(x, bar.center().y - 12.0),
                                        vec2(cw, 24.0),
                                    );
                                    let id =
                                        egui::Id::unique(("cloud_shortcut", s.file_id.as_str()));
                                    let resp = ui.interact(cr, id, Sense::click());
                                    let bg = if resp.hovered() {
                                        pal.primary_soft
                                    } else {
                                        pal.surface_subtle
                                    };
                                    bp.rect_filled(cr, CornerRadius::same(12), bg);
                                    bp.galley(
                                        pos2(
                                            cr.left() + 10.0,
                                            cr.center().y - galley.size().y * 0.5,
                                        ),
                                        galley,
                                        pal.text,
                                    );
                                    let xr = Rect::from_min_size(
                                        pos2(cr.right() - 18.0, cr.center().y - 8.0),
                                        vec2(16.0, 16.0),
                                    );
                                    let xid =
                                        egui::Id::unique(("cloud_shortcut_x", s.file_id.as_str()));
                                    let xresp = ui.interact(xr, xid, Sense::click());
                                    let xc = if xresp.hovered() {
                                        pal.danger
                                    } else {
                                        pal.muted
                                    };
                                    let c = xr.center();
                                    bp.line_segment(
                                        [c + vec2(-3.5, -3.0), c + vec2(3.5, 3.0)],
                                        Stroke::new(1.3, xc),
                                    );
                                    bp.line_segment(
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
                        // 新建文件夹 / 新建文件行
                        if let Some(name) = creating_file.clone() {
                            new_entry_inline_row(
                                ui, theme, icons, state, false, name, row_w, &cols,
                            );
                            if !files.is_empty() || creating.is_some() {
                                let sep = Rect::from_min_size(ui.cursor().min, vec2(row_w, 1.0));
                                ui.painter().line_segment(
                                    [sep.left_center(), sep.right_center()],
                                    Stroke::new(1.0, pal.row_line),
                                );
                            }
                        }
                        if let Some(name) = creating.clone() {
                            new_entry_inline_row(ui, theme, icons, state, true, name, row_w, &cols);
                            if !files.is_empty() {
                                let sep = Rect::from_min_size(ui.cursor().min, vec2(row_w, 1.0));
                                ui.painter().line_segment(
                                    [sep.left_center(), sep.right_center()],
                                    Stroke::new(1.0, pal.row_line),
                                );
                            }
                        }
                        if show_empty {
                            drive_empty_state(
                                ui,
                                &pal,
                                false,
                                state.files.is_empty(),
                                search_active,
                                scroll_h,
                                true,
                                state,
                                can_operate,
                                &mut blank_menu_at,
                            );
                            // 继续允许右键空白（已由 drive_empty_state 处理），直接返回
                            return;
                        }
                        if files.is_empty() && has_creating {
                            let (r, _) = ui.allocate_exact_size(vec2(row_w, 44.0), Sense::hover());
                            ui.painter().text(
                                pos2(r.left() + D_PAD, r.center().y),
                                Align2::LEFT_CENTER,
                                "输入名称后按回车创建，按 Esc 取消",
                                FontId::proportional(12.0),
                                pal.muted,
                            );
                        }
                        let total = files.len();
                        let action_text = row_w >= 719.0;
                        // 虚拟滚动：只渲染视口内的行（10,000 文件仍保持 60fps）。
                        let rows_top = ui.cursor().top();
                        let (first, last) = visible_row_range(
                            total,
                            rows_top,
                            viewport.top(),
                            viewport.height(),
                        );
                        if first > 0 {
                            ui.add_space(first as f32 * D_ROW_H);
                        }
                        for idx in first..last {
                            let f = &files[idx];
                            let is_dir = f.is_dir();
                            let (rect, row_resp) = ui
                                .allocate_exact_size(vec2(row_w, D_ROW_H), Sense::click_and_drag());
                            if row_resp.drag_started() {
                                state.drag_entry = Some(DragEntry {
                                    file_id: f.file_id.clone(),
                                    name: f.name.clone(),
                                    is_dir,
                                    rel: f.rel_path(),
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
                                    rect.shrink2(vec2(6.0, 2.0)),
                                    CornerRadius::same(8),
                                    alpha(pal.primary, 28),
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
                                        rel: f.rel_path(),
                                        rev: f.rev,
                                        pos,
                                    });
                                }
                            }
                            let hovered = row_resp.contains_pointer();
                            let selected = state.batch_selected.contains(&f.file_id);
                            if selected {
                                ui.painter().rect_filled(rect, 0.0, pal.primary_soft);
                            } else if hovered && !drop_hot {
                                ui.painter().rect_filled(rect, 0.0, pal.row_hover);
                            }
                            // 行分隔线
                            if idx + 1 < total {
                                let y = rect.bottom();
                                ui.painter().line_segment(
                                    [pos2(rect.left(), y), pos2(rect.right(), y)],
                                    Stroke::new(1.0, pal.row_line),
                                );
                            }
                            let mut action_taken = false;
                            let mut row_disabled_click = false;

                            let renamed = state
                                .inline
                                .rename
                                .clone()
                                .filter(|(id, _)| *id == f.file_id);
                            if let Some((_, cur)) = renamed {
                                row_disabled_click = true;
                                let mut buf = cur;
                                let box_l = rect.left() + cols.name_x + 35.0;
                                let edit_w = (cols.name_max_w - 46.0).clamp(120.0, 250.0);
                                let box_rect = Rect::from_min_max(
                                    pos2(box_l, rect.center().y - 13.0),
                                    pos2(box_l + edit_w, rect.center().y + 13.0),
                                );
                                ui.painter().rect_filled(
                                    box_rect,
                                    CornerRadius::same(8),
                                    pal.surface,
                                );
                                let inner = box_rect.shrink2(vec2(8.0, 1.0));
                                let mut child = ui.new_child(
                                    UiBuilder::new()
                                        .max_rect(inner)
                                        .layout(Layout::left_to_right(Align::Center)),
                                );
                                child.style_mut().visuals.weak_text_color = Some(pal.muted);
                                let resp = child.add(
                                    egui::TextEdit::singleline(&mut buf)
                                        .frame(egui::Frame::NONE)
                                        .margin(Margin::same(0))
                                        .return_key(None)
                                        .font(FontId::proportional(12.5))
                                        .text_color(pal.text)
                                        .min_size(vec2(inner.width(), inner.height()))
                                        .align(Align2::LEFT_CENTER)
                                        .desired_width(f32::INFINITY),
                                );
                                let focused = resp.has_focus();
                                ui.painter().rect_stroke(
                                    box_rect,
                                    CornerRadius::same(8),
                                    Stroke::new(
                                        1.0,
                                        if focused {
                                            pal.primary
                                        } else {
                                            pal.border_strong
                                        },
                                    ),
                                    StrokeKind::Inside,
                                );
                                if !focused && ui.ctx().memory(|m| m.focused().is_none()) {
                                    resp.request_focus();
                                }
                                state.inline.rename = Some((f.file_id.clone(), buf.clone()));
                                let enter = (focused || resp.lost_focus())
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                let esc = focused && ui.input(|i| i.key_pressed(egui::Key::Escape));
                                let btns_rect = Rect::from_min_max(
                                    pos2(box_rect.right() + 8.0, rect.top()),
                                    pos2(
                                        (box_rect.right() + 128.0).min(rect.right() - 8.0),
                                        rect.bottom(),
                                    ),
                                );
                                let mut child2 = ui.new_child(
                                    UiBuilder::new()
                                        .max_rect(btns_rect)
                                        .layout(Layout::left_to_right(Align::Center)),
                                );
                                child2.spacing_mut().item_spacing.x = 4.0;
                                if drive_button(
                                    &mut child2,
                                    &pal,
                                    "保存",
                                    None,
                                    DBtnKind::SmPrimary,
                                    None,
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
                                if drive_button(&mut child2, &pal, "取消", None, DBtnKind::Sm, None)
                                    .clicked()
                                    || esc
                                {
                                    state.inline.rename = None;
                                    action_taken = true;
                                }
                            } else {
                                // 26×26 文件 / 文件夹图标（设计稿 .file-icon）
                                let icon_rect = Rect::from_center_size(
                                    pos2(rect.left() + cols.name_x + 13.0, rect.center().y),
                                    vec2(26.0, 26.0),
                                );
                                paint_drive_file_icon(
                                    ui.painter(),
                                    icon_rect,
                                    &pal,
                                    is_dir,
                                    &f.name,
                                );
                                // 名称（12.5px，扩展名浅灰）
                                let name_x = rect.left() + cols.name_x + 35.0;
                                let (base, ext) = split_name_ext(&f.name);
                                let ext_g = ui.painter().layout_no_wrap(
                                    ext.to_string(),
                                    FontId::proportional(12.5),
                                    Color32::PLACEHOLDER,
                                );
                                let ext_w = if ext.is_empty() { 0.0 } else { ext_g.size().x };
                                let base_g = dtext_galley(
                                    ui,
                                    base,
                                    12.5,
                                    pal.text,
                                    false,
                                    (cols.name_max_w - 35.0 - ext_w).max(24.0),
                                );
                                let name_y = rect.center().y - base_g.size().y * 0.5;
                                ui.painter()
                                    .galley(pos2(name_x, name_y), base_g.clone(), pal.text);
                                let mut used_w = base_g.size().x;
                                if !ext.is_empty() {
                                    ui.painter().galley(
                                        pos2(name_x + used_w, name_y),
                                        ext_g,
                                        pal.muted,
                                    );
                                    used_w += ext_w;
                                }
                                // 进度 / 标签后缀（保留原有功能）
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
                                    let col = if progress.is_some()
                                        || pending
                                        || tag_suffix.starts_with("  #")
                                    {
                                        pal.primary
                                    } else {
                                        pal.muted
                                    };
                                    ui.painter().text(
                                        pos2(name_x + used_w + 4.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        &text,
                                        FontId::proportional(12.0),
                                        col,
                                    );
                                }
                            }

                            // 大小 / 修改时间
                            let size_text = if is_dir {
                                "–".to_string()
                            } else {
                                human_size(f.size)
                            };
                            paint_dtext(
                                ui.painter(),
                                pos2(rect.left() + cols.size_x, rect.center().y),
                                Align2::LEFT_CENTER,
                                &size_text,
                                12.0,
                                pal.secondary,
                                false,
                            );
                            paint_dtext(
                                ui.painter(),
                                pos2(rect.left() + cols.time_x, rect.center().y),
                                Align2::LEFT_CENTER,
                                &fmt_time(f.updated_at_ms),
                                12.0,
                                pal.secondary,
                                false,
                            );
                            // 状态胶囊
                            let cached = state.cached_ids.contains(&f.file_id);
                            drive_status_badge(
                                ui.painter(),
                                &pal,
                                rect.left() + cols.status_x,
                                rect.center().y,
                                is_dir,
                                cached,
                            );

                            // 操作列：四个带图标的文字按钮，右对齐
                            let acts = [
                                ("history", DIcon::History, false, "历史"),
                                ("download", DIcon::Download, false, "下载"),
                                ("rename", DIcon::Rename, false, "重命名"),
                                ("delete", DIcon::Delete, true, "删除"),
                            ];
                            let mut x_right = rect.left() + cols.act_right;
                            let mut clicked_act: Option<&str> = None;
                            for (key, icon, danger, label) in acts.iter().rev() {
                                let gal = ui.painter().layout_no_wrap(
                                    label.to_string(),
                                    FontId::proportional(11.5),
                                    Color32::PLACEHOLDER,
                                );
                                // 设计稿 .action-btn：高 24、padding 0 6、图标 11、gap 3、圆角 6。
                                let bw = if action_text {
                                    gal.size().x + 11.0 + 3.0 + 12.0
                                } else {
                                    23.0
                                };
                                let br = Rect::from_min_size(
                                    pos2(x_right - bw, rect.center().y - 12.0),
                                    vec2(bw, 24.0),
                                );
                                let bresp = ui.interact(
                                    br,
                                    ui.scope_id()
                                        .with(("cloud_row_act", f.file_id.as_str(), *key)),
                                    Sense::click(),
                                );
                                if bresp.hovered() {
                                    ui.painter().rect_filled(
                                        br,
                                        CornerRadius::same(6),
                                        if *danger {
                                            pal.danger_soft
                                        } else {
                                            pal.primary_soft
                                        },
                                    );
                                }
                                let fg = if bresp.hovered() {
                                    if *danger { pal.danger } else { pal.primary }
                                } else {
                                    pal.secondary
                                };
                                if action_text {
                                    let ir = Rect::from_min_size(
                                        pos2(br.left() + 6.0, br.center().y - 5.5),
                                        vec2(11.0, 11.0),
                                    );
                                    paint_dicon(ui.painter(), ir, *icon, fg, 2.0);
                                    ui.painter().galley(
                                        pos2(
                                            br.left() + 6.0 + 11.0 + 3.0,
                                            br.center().y - gal.size().y * 0.5,
                                        ),
                                        gal,
                                        fg,
                                    );
                                } else {
                                    let ir = Rect::from_center_size(br.center(), vec2(11.0, 11.0));
                                    paint_dicon(ui.painter(), ir, *icon, fg, 2.0);
                                }
                                let bresp = bresp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(match *key {
                                        "history" => "历史版本",
                                        "download" => "下载到本地",
                                        "rename" => "重命名",
                                        _ => "删除",
                                    });
                                if bresp.clicked() {
                                    clicked_act = Some(*key);
                                }
                                x_right = br.left() - 3.0;
                            }
                            if let Some(key) = clicked_act {
                                action_taken = true;
                                match key {
                                    "history" => {
                                        if is_dir {
                                            state.last_notice =
                                                Some(format!("「{}」暂无更早的历史版本", f.name));
                                        } else {
                                            version_req = Some((f.file_id.clone(), f.rev));
                                            state.open_history(&f.file_id, &f.name);
                                        }
                                    }
                                    "download" => {
                                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                            if is_dir {
                                                state.batch_download(&f.file_id, dir);
                                            } else {
                                                state.download_to(&f.file_id, dir);
                                            }
                                        }
                                    }
                                    "rename" => {
                                        if !can_operate {
                                            state.last_notice = Some(
                                                state
                                                    .is_read_only_notice()
                                                    .unwrap_or("云盘尚未就绪，请先完成初始化")
                                                    .to_string(),
                                            );
                                        } else {
                                            state.inline.rename =
                                                Some((f.file_id.clone(), f.name.clone()));
                                            state.inline.delete_confirm = None;
                                        }
                                    }
                                    _ => {
                                        if !can_operate {
                                            state.last_notice = Some(
                                                state
                                                    .is_read_only_notice()
                                                    .unwrap_or("云盘尚未就绪，请先完成初始化")
                                                    .to_string(),
                                            );
                                        } else {
                                            state.delete_dialog = Some(DeleteDialog {
                                                file_id: f.file_id.clone(),
                                                name: f.name.clone(),
                                                is_dir,
                                            });
                                        }
                                    }
                                }
                            }

                            // 行点击：目录进入 / 文件秒开；按住 ⌘/Ctrl（或 Shift）点击多选
                            if !action_taken && !row_disabled_click && row_resp.clicked() {
                                let multi = ui.input(|i| {
                                    i.modifiers.command || i.modifiers.ctrl || i.modifiers.shift
                                });
                                if multi {
                                    state.toggle_batch_select(&f.file_id);
                                } else {
                                    state.clear_batch_selection();
                                    if is_dir {
                                        enter_id = Some(f.file_id.clone());
                                    } else {
                                        open_id = Some(f.file_id.clone());
                                    }
                                }
                            }
                            if !action_taken && !row_disabled_click && hovered {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                        }
                        if last < total {
                            ui.add_space((total - last) as f32 * D_ROW_H);
                        }
                    });
            }

            // ---- 卡片底部：排序提示 + 总数 / 占用 ----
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
            let hint = if state.cloud_view_grid {
                "网格视图 · 点击卡片打开文件"
            } else {
                "文件夹优先显示 · 点击表头可排序"
            };
            fp.text(
                pos2(foot.left() + D_PAD, foot.center().y),
                Align2::LEFT_CENTER,
                hint,
                FontId::proportional(11.0),
                pal.muted,
            );
            let total_count = filtered_count;
            let total_bytes: u64 = files.iter().map(|f| f.size).sum();
            let quota_info = state.quota.as_ref().map(|q| (q.bytes_used, q.quota_bytes));
            let fmt_sec = |color: Color32, _strong: bool| TextFormat {
                font_id: FontId::proportional(11.0),
                color,
                ..Default::default()
            };
            let mut job = LayoutJob::default();
            job.append(&format!("{total_count}"), 0.0, fmt_sec(pal.secondary, true));
            job.append(" 项内容，占用 ", 0.0, fmt_sec(pal.muted, false));
            job.append(&human_size(total_bytes), 0.0, fmt_sec(pal.secondary, true));
            if let Some((used, cap)) = quota_info {
                job.append(" · 云端已用 ", 0.0, fmt_sec(pal.muted, false));
                match cap {
                    Some(limit) if limit > 0 => {
                        job.append(
                            &format!("{} / {}", human_size(used), human_size(limit)),
                            0.0,
                            fmt_sec(pal.secondary, true),
                        );
                    }
                    _ => {
                        job.append(&human_size(used), 0.0, fmt_sec(pal.secondary, true));
                    }
                }
            }
            let fg = fp.layout_job(job);
            fp.galley(
                pos2(
                    foot.right() - D_PAD - fg.size().x,
                    foot.center().y - fg.size().y * 0.5,
                ),
                fg,
                Color32::PLACEHOLDER,
            );

            // 拖拽移动落点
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
                    state.enter_dir(f.rel_path());
                }
            }
            if let Some(id) = open_id {
                state.open_file(&id);
            }
            let _ = version_req;
        });

    // 空白处右键菜单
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
                    state.cloud_view_grid = false;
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

    // 条目右键菜单
    let just_opened_item = item_menu_at.is_some();
    if let Some(m) = item_menu_at {
        state.item_menu = Some(m);
        state.blank_menu = None;
    }
    if let Some(menu) = state.item_menu.clone() {
        let (action, keep_open) = item_context_menu(
            ui.ctx(),
            theme,
            &menu,
            just_opened_item,
            state.is_favorite(&menu.file_id),
        );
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
                    state.cloud_view_grid = false;
                    state.inline.rename = Some((menu.file_id.clone(), menu.name.clone()));
                    state.inline.delete_confirm = None;
                }
                ItemMenuAction::Share => {
                    state.share_space_open_for_file(&menu.file_id, &menu.name);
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
                ItemMenuAction::Favorite => {
                    state.toggle_favorite(&menu.file_id, &menu.name);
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

    // 版本预览浮层（保留原有行为）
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


#[cfg(test)]
mod virtual_scroll_tests {
    use super::*;

    #[test]
    fn empty_list_returns_empty_range() {
        assert_eq!(visible_row_range(0, 0.0, 0.0, 600.0), (0, 0));
    }

    #[test]
    fn ten_thousand_rows_render_only_viewport_window() {
        let (first, last) = visible_row_range(10_000, 0.0, 0.0, 600.0);
        assert_eq!(first, 0);
        assert!(last <= 20, "first screen should render a small window, got {last}");
        let (first, last) = visible_row_range(10_000, 0.0, 44.0 * 5000.0, 600.0);
        assert_eq!(first, 5000);
        assert!(last - first <= 20, "window too large: {}", last - first);
        let (first, last) = visible_row_range(10_000, 0.0, 44.0 * 9999.0, 600.0);
        assert_eq!(first, 9999);
        assert_eq!(last, 10_000);
    }

    #[test]
    fn overscroll_clamps_to_tail() {
        let (first, last) = visible_row_range(100, 0.0, 44.0 * 500.0, 600.0);
        assert_eq!(first, 100);
        assert_eq!(last, 100);
    }
}
