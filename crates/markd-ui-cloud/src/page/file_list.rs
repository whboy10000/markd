//! 云盘文件列表 / 网格视图与条目交互。

use super::context_menu::*;
use super::empty_state::*;
use super::inline_row::*;
use super::scope::*;
use super::style::*;
use super::*;
use crate::state::CloudAiFileAction;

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
    let list_top = rows_top;
    let first = (((viewport_top - list_top) / D_ROW_H).floor() as isize).max(0) as usize;
    let visible_n = (viewport_h.max(0.0) / D_ROW_H).ceil() as usize + 2;
    let first = first.min(total);
    let last = (first + visible_n).min(total);
    (first, last)
}

/// 当前范围 + 搜索 + 类型 / 时间筛选后的文件列表（已排序）。
pub(super) fn collect_visible_files(state: &CloudUiState) -> Vec<CloudFileMeta> {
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
    let mut files: Vec<CloudFileMeta> = base
        .into_iter()
        .filter(|f| {
            if f.deleted {
                return false;
            }
            let query_ok = filter.is_empty()
                || f.name.to_lowercase().contains(&filter)
                || f.rel_path().to_lowercase().contains(&filter);
            let lower = f.name.to_lowercase();
            let is_md = lower.ends_with(".md") || lower.ends_with(".markdown");
            let kind_ok = match kind_filter {
                1 => f.is_dir(),
                2 => !f.is_dir() && is_md,
                3 => !f.is_dir() && !is_md,
                _ => true,
            };
            let time_ok = entry_matches_time(f.updated_at_ms, time_filter, now);
            query_ok && kind_ok && time_ok
        })
        .collect();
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
    files
}

/// 文件 / 文件夹名称（扩展名浅灰；搜索时关键字黄底高亮）。
fn name_layout(
    ui: &Ui,
    name: &str,
    query: &str,
    pal: &DrivePal,
    max_w: f32,
    size: f32,
) -> std::sync::Arc<egui::Galley> {
    if !query.trim().is_empty() {
        return highlight_galley(ui, name, query, size, pal.text, max_w);
    }
    let mut job = LayoutJob::default();
    let base_fmt = TextFormat {
        font_id: FontId::proportional(size),
        color: pal.text,
        ..Default::default()
    };
    let ext_fmt = TextFormat {
        font_id: FontId::proportional(size),
        color: pal.muted,
        ..Default::default()
    };
    let split_at = name.rfind('.').filter(|p| *p > 0);
    match split_at {
        Some(p) => {
            job.append(&name[..p], 0.0, base_fmt);
            job.append(&name[p..], 0.0, ext_fmt);
        }
        None => job.append(name, 0.0, base_fmt),
    }
    job.wrap = TextWrapping {
        max_width: max_w.max(24.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.painter().layout_job(job)
}

/// 行内 25×25 图标操作按钮（设计稿 .row-actions button）。
fn row_action_btn(
    ui: &mut Ui,
    pal: &DrivePal,
    rect: Rect,
    icon: DIcon,
    tip: &str,
    danger: bool,
    amber: bool,
) -> bool {
    let resp = ui
        .interact(
            rect,
            ui.scope_id()
                .with(("row_act", rect.left() as i32, rect.top() as i32, tip)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip);
    let painter = ui.painter();
    if resp.hovered() {
        let bg = if danger {
            pal.danger_soft
        } else {
            pal.surface_3
        };
        painter.rect_filled(rect, CornerRadius::same(6), bg);
    }
    let fg = if danger && resp.hovered() {
        pal.danger
    } else if amber {
        pal.amber
    } else if resp.hovered() {
        pal.text
    } else {
        pal.secondary
    };
    paint_dicon(painter, rect.shrink(6.0), icon, fg, 1.9);
    resp.clicked()
}

fn sort_arrow(painter: &egui::Painter, pos: Pos2, asc: bool, active: bool, pal: &DrivePal) {
    let col = if active { pal.primary } else { pal.muted };
    let s = 2.6;
    if asc {
        painter.add(egui::Shape::convex_polygon(
            vec![
                pos2(pos.x - s, pos.y + 2.2),
                pos2(pos.x + s, pos.y + 2.2),
                pos2(pos.x, pos.y - 1.8),
            ],
            col,
            Stroke::NONE,
        ));
    } else {
        painter.add(egui::Shape::convex_polygon(
            vec![
                pos2(pos.x - s, pos.y - 2.2),
                pos2(pos.x + s, pos.y - 2.2),
                pos2(pos.x, pos.y + 1.8),
            ],
            col,
            Stroke::NONE,
        ));
    }
}

fn sort_header(
    ui: &mut Ui,
    pal: &DrivePal,
    rect: Rect,
    label: &str,
    key: u8,
    state: &mut CloudUiState,
) {
    let resp = ui
        .interact(
            rect,
            ui.scope_id().with(("cloud_sort", key)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    let active = state.cloud_sort_key == key;
    let painter = ui.painter().clone();
    let fg = if resp.hovered() || active {
        pal.text
    } else {
        pal.muted
    };
    let g = painter.layout_no_wrap(label.to_string(), FontId::proportional(11.0), fg);
    let x = rect.left();
    let cy = rect.center().y;
    painter.galley(pos2(x, cy - g.size().y * 0.5), g.clone(), fg);
    if active {
        sort_arrow(
            &painter,
            pos2(x + g.size().x + 7.0, cy),
            !state.cloud_sort_desc,
            true,
            pal,
        );
    } else if resp.hovered() {
        sort_arrow(&painter, pos2(x + g.size().x + 7.0, cy), true, false, pal);
    }
    if resp.clicked() {
        if state.cloud_sort_key == key {
            state.cloud_sort_desc = !state.cloud_sort_desc;
        } else {
            state.cloud_sort_key = key;
            state.cloud_sort_desc = key != 0;
        }
    }
}

/// 表格卡片内容区（列表 / 网格），由 view 的 content card 统一包裹（已含头部）。
#[allow(clippy::too_many_arguments)]
pub(super) fn drive_list_body(
    ui: &mut Ui,
    theme: &Theme,
    _icons: &mut IconCache,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
    files: &[CloudFileMeta],
    is_search: bool,
    w: f32,
    max_list_h: f32,
) {
    let pal = *pal;
    let mut blank_menu_at: Option<Pos2> = None;
    let mut item_menu_at: Option<ItemMenuState> = None;
    let query = state.inline.search.trim().to_lowercase();
    let creating_dir = state.inline.new_folder.clone();
    let creating_file = state.inline.new_file.clone();
    let has_creating = creating_dir.is_some() || creating_file.is_some();
    let grid = state.cloud_view_grid;
    let cols = d_columns(w);

    if grid && !has_creating {
        grid_body(
            ui,
            theme,
            pal,
            state,
            can_operate,
            files,
            &query,
            &mut item_menu_at,
            w,
            max_list_h,
        );
    } else {
        let inline_h = if has_creating { D_ROW_H } else { 0.0 };
        let thead_h = D_HEAD_H;
        let rows_total = files.len();
        let viewport_h = max_list_h.max(120.0);
        let body_h = viewport_h + inline_h;
        // 表头（整行浅底 + 细分隔线 + 排序可点）
        let (hrect, _) = ui.allocate_exact_size(vec2(w, thead_h), Sense::hover());
        let hp = ui.painter().clone();
        hp.rect_filled(hrect, 0.0, pal.surface_subtle);
        hp.line_segment(
            [hrect.left_bottom(), hrect.right_bottom()],
            Stroke::new(1.0, pal.border),
        );
        let hy = hrect.center().y;
        // 全选复选框
        let cb_rect =
            Rect::from_center_size(pos2(hrect.left() + cols.cb_x + 7.5, hy), vec2(15.0, 15.0));
        let cb_hit = cb_rect.expand(6.0);
        let cb_resp = ui
            .interact(
                cb_hit,
                ui.scope_id().with("cloud_select_all"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("全选当前列表");
        let selected_n = files
            .iter()
            .filter(|f| state.batch_selected.contains(&f.file_id))
            .count();
        let cb_state = if rows_total == 0 || selected_n == 0 {
            CheckState::Off
        } else if selected_n >= rows_total {
            CheckState::On
        } else {
            CheckState::Indeterminate
        };
        paint_checkbox(&hp, cb_rect, &pal, cb_state, cb_resp.hovered());
        if cb_resp.clicked() {
            if cb_state == CheckState::On {
                for f in files {
                    state.batch_selected.remove(&f.file_id);
                }
            } else {
                for f in files {
                    state.batch_selected.insert(f.file_id.clone());
                }
            }
        }
        // 排序列
        sort_header(
            ui,
            &pal,
            Rect::from_min_max(
                pos2(hrect.left() + cols.name_x, hrect.top()),
                pos2(hrect.left() + cols.name_x + 90.0, hrect.bottom()),
            ),
            "名称",
            0,
            state,
        );
        if cols.show_size {
            sort_header(
                ui,
                &pal,
                Rect::from_min_max(
                    pos2(hrect.left() + cols.size_x, hrect.top()),
                    pos2(hrect.left() + cols.size_x + 55.0, hrect.bottom()),
                ),
                "大小",
                1,
                state,
            );
        }
        sort_header(
            ui,
            &pal,
            Rect::from_min_max(
                pos2(hrect.left() + cols.time_x, hrect.top()),
                pos2(hrect.left() + cols.time_x + 80.0, hrect.bottom()),
            ),
            "修改时间",
            2,
            state,
        );
        if cols.show_status {
            paint_dtext(
                &hp,
                pos2(hrect.left() + cols.status_x, hy),
                Align2::LEFT_CENTER,
                "状态",
                11.0,
                pal.muted,
                false,
            );
        }
        if cols.show_actions {
            paint_dtext(
                &hp,
                pos2(hrect.right() - cols.pad, hy),
                Align2::RIGHT_CENTER,
                "操作",
                11.0,
                pal.muted,
                false,
            );
        }

        // 原地新建行
        let mut submit_new: Option<bool> = None;
        if let Some(name) = creating_dir.clone() {
            new_entry_inline_row(ui, theme, _icons, state, true, name, w, &cols);
        } else if let Some(name) = creating_file.clone() {
            new_entry_inline_row(ui, theme, _icons, state, false, name, w, &cols);
        }
        let _ = &mut submit_new;

        if state.listing && files.is_empty() && !has_creating {
            drive_empty_state(
                ui,
                &pal,
                true,
                false,
                false,
                viewport_h,
                true,
                state,
                can_operate,
                &mut blank_menu_at,
            );
        } else if files.is_empty() && !has_creating {
            drive_empty_state(
                ui,
                &pal,
                false,
                query.is_empty() && state.cloud_scope == CloudScope::Files,
                !query.is_empty() || is_search,
                viewport_h,
                true,
                state,
                can_operate,
                &mut blank_menu_at,
            );
        } else if !files.is_empty() {
            let list_layout = egui::Layout::top_down(Align::LEFT);
            let _ = list_layout;
            // 虚拟滚动：仅渲染视口附近的行
            let pointer_pos = ui.ctx().pointer_latest_pos();
            let pointer_released = ui.input(|i| i.pointer.any_released());
            let dragging_entry = state.drag_entry.clone();
            let mut drag_drop_folder: Option<String> = None;
            let mut enter_id: Option<String> = None;
            let mut open_id: Option<String> = None;
            let mut toggle_select: Option<String> = None;
            let mut inline_action: Option<&'static str> = None;

            // 滚动区域内的卡片背景需要与卡片一致
            egui::ScrollArea::vertical()
                .id_salt(format!(
                    "cloud_drive_list:{}:{}",
                    state.active_id(),
                    state.cloud_scope as u8
                ))
                .auto_shrink([false, false])
                .max_height(viewport_h)
                .show_viewport(ui, |ui, viewport| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let vis_h = viewport.height().max(viewport_h);
                    let (first, last) = visible_row_range(files.len(), 0.0, viewport.min.y, vis_h);
                    ui.set_min_height((files.len() as f32 * D_ROW_H).max(viewport_h));
                    if first > 0 {
                        ui.add_space(first as f32 * D_ROW_H);
                    }
                    for idx in first..last {
                        let f = &files[idx];
                        let is_dir = f.is_dir();
                        // 行使用固定 44px；横向铺满列表宽度
                        let (row_rect, _) =
                            ui.allocate_exact_size(vec2(w, D_ROW_H), Sense::hover());
                        let row_resp = ui.interact(
                            row_rect,
                            ui.scope_id()
                                .with(("cloud_row", state.cloud_scope as u8, &f.file_id)),
                            Sense::click_and_drag(),
                        );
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
                            && pointer_pos.is_some_and(|p| row_rect.contains(p));
                        if drop_hot {
                            ui.painter().rect_filled(
                                row_rect.shrink2(vec2(5.0, 2.0)),
                                CornerRadius::same(7),
                                alpha(pal.primary, if pal.dark() { 40 } else { 24 }),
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
                            ui.painter().rect_filled(row_rect, 0.0, pal.primary_soft);
                        } else if hovered && !drop_hot {
                            ui.painter().rect_filled(row_rect, 0.0, pal.row_hover);
                        }
                        if idx + 1 < files.len() {
                            ui.painter().line_segment(
                                [
                                    pos2(row_rect.left() + cols.pad, row_rect.bottom()),
                                    pos2(row_rect.right() - cols.pad, row_rect.bottom()),
                                ],
                                Stroke::new(1.0, pal.row_line),
                            );
                        }
                        let cy = row_rect.center().y;
                        // 行复选框
                        let cb_rect = Rect::from_center_size(
                            pos2(row_rect.left() + cols.cb_x + 7.5, cy),
                            vec2(15.0, 15.0),
                        );
                        let cb_resp = ui
                            .interact(
                                cb_rect.expand(5.0),
                                ui.scope_id().with(("cloud_row_cb", &f.file_id)),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        paint_checkbox(
                            ui.painter(),
                            cb_rect,
                            &pal,
                            if selected {
                                CheckState::On
                            } else {
                                CheckState::Off
                            },
                            cb_resp.hovered(),
                        );
                        if cb_resp.clicked() {
                            toggle_select = Some(f.file_id.clone());
                        }
                        let mut inner_action = false;
                        if cb_resp.clicked() {
                            inner_action = true;
                        }
                        // 图标
                        let icon_rect = Rect::from_center_size(
                            pos2(row_rect.left() + cols.name_x + 13.0, cy),
                            vec2(26.0, 26.0),
                        );
                        paint_drive_file_icon(ui.painter(), icon_rect, &pal, is_dir, &f.name);
                        let tx = row_rect.left() + cols.name_x + 35.0;
                        let name_end_x = row_rect.left() + cols.name_x + 35.0 + cols.name_max_w;
                        let renamed = state
                            .inline
                            .rename
                            .clone()
                            .filter(|(id, _)| *id == f.file_id);
                        if let Some((_, cur)) = renamed {
                            inline_action = Some("renaming");
                            let mut buf = cur;
                            let box_w = (name_end_x - tx).clamp(120.0, 280.0);
                            let box_rect = Rect::from_min_max(
                                pos2(tx, cy - 13.5),
                                pos2(tx + box_w, cy + 13.5),
                            );
                            let painter = ui.painter().clone();
                            painter.rect_filled(box_rect, CornerRadius::same(6), pal.surface);
                            let inner = box_rect.shrink2(vec2(7.0, 1.0));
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
                            if !focused && ui.ctx().memory(|m| m.focused().is_none()) {
                                resp.request_focus();
                            }
                            let focused_now = resp.has_focus();
                            painter.rect_stroke(
                                box_rect,
                                CornerRadius::same(6),
                                Stroke::new(
                                    1.5,
                                    if focused_now {
                                        pal.primary
                                    } else {
                                        pal.border_strong
                                    },
                                ),
                                StrokeKind::Inside,
                            );
                            state.inline.rename = Some((f.file_id.clone(), buf.clone()));
                            let enter = (focused_now || resp.lost_focus())
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let esc = focused_now && ui.input(|i| i.key_pressed(egui::Key::Escape));
                            let blur_commit = resp.lost_focus()
                                && !enter
                                && !esc
                                && ui.ctx().memory(|m| m.focused().is_some());
                            if enter || blur_commit {
                                let t = buf.trim().to_string();
                                if !t.is_empty() && t != f.name {
                                    state.rename_entry(&f.file_id, t);
                                }
                                state.inline.rename = None;
                            } else if esc {
                                state.inline.rename = None;
                            }
                        } else {
                            let g = name_layout(ui, &f.name, &query, &pal, cols.name_max_w, 12.5);
                            ui.painter().galley(
                                pos2(tx, cy - g.size().y * 0.5),
                                g.clone(),
                                pal.text,
                            );
                            let used_w = g.size().x;
                            // 收藏星标（紧跟在名称后）
                            let favorite = state.is_favorite(&f.file_id);
                            let show_star =
                                state.cloud_show_stars && (favorite || hovered || selected);
                            let mut star_at: Option<Rect> = None;
                            if show_star {
                                let sx = (tx + used_w + 5.0).min(tx + cols.name_max_w + 4.0);
                                let sr =
                                    Rect::from_center_size(pos2(sx + 8.0, cy), vec2(20.0, 20.0));
                                star_at = Some(sr);
                                let sresp =
                                    ui.interact(
                                        sr,
                                        ui.scope_id().with(("cloud_row_star", &f.file_id)),
                                        Sense::click(),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(
                                        if favorite { "取消收藏" } else { "收藏" },
                                    );
                                let sp = ui.painter();
                                if sresp.hovered() {
                                    sp.rect_filled(sr, CornerRadius::same(5), pal.surface_3);
                                }
                                paint_dicon(
                                    sp,
                                    sr.shrink(3.5),
                                    if favorite { DIcon::StarOn } else { DIcon::Star },
                                    if favorite { pal.amber } else { pal.muted },
                                    1.9,
                                );
                                if sresp.clicked() {
                                    state.toggle_favorite(&f.file_id, &f.name);
                                    inner_action = true;
                                }
                            }
                            // 进度 / 打开中 / 标签后缀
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
                                let sx = star_at
                                    .map(|r| r.right() + 2.0)
                                    .unwrap_or(tx + used_w + 4.0);
                                let avail = (tx + cols.name_max_w + 22.0 - sx).max(20.0);
                                let sg = ellipsis_galley(ui, &text, 11.5, col, avail);
                                ui.painter()
                                    .galley(pos2(sx, cy - sg.size().y * 0.5), sg, col);
                            }
                        }
                        if inline_action != Some("renaming") {
                            // 大小 / 修改时间 / 状态
                            if cols.show_size {
                                let size_text = if is_dir {
                                    "–".to_string()
                                } else {
                                    human_size(f.size)
                                };
                                paint_dtext(
                                    ui.painter(),
                                    pos2(row_rect.left() + cols.size_x, cy),
                                    Align2::LEFT_CENTER,
                                    &size_text,
                                    11.5,
                                    pal.muted,
                                    false,
                                );
                            }
                            paint_dtext(
                                ui.painter(),
                                pos2(row_rect.left() + cols.time_x, cy),
                                Align2::LEFT_CENTER,
                                &fmt_time_rel(f.updated_at_ms),
                                11.5,
                                pal.muted,
                                false,
                            );
                            if cols.show_status {
                                let cached =
                                    f.is_markdown() && state.cached_ids.contains(&f.file_id);
                                drive_status_badge(
                                    ui.painter(),
                                    &pal,
                                    row_rect.left() + cols.status_x,
                                    cy,
                                    is_dir,
                                    cached,
                                );
                            }
                            // 悬停操作区（5 个图标按钮）
                            if cols.show_actions && (hovered || selected) {
                                let keys: [(&str, DIcon, &str, bool); 5] = [
                                    ("history", DIcon::History, "查看历史版本", false),
                                    ("download", DIcon::Download, "下载到本地", false),
                                    (
                                        "fav",
                                        if state.is_favorite(&f.file_id) {
                                            DIcon::StarOn
                                        } else {
                                            DIcon::Star
                                        },
                                        if state.is_favorite(&f.file_id) {
                                            "取消收藏"
                                        } else {
                                            "收藏"
                                        },
                                        false,
                                    ),
                                    ("rename", DIcon::Rename, "重命名", false),
                                    ("delete", DIcon::Delete, "删除", true),
                                ];
                                // 从右到左：delete 最右，history 最左
                                let mut cx = row_rect.right() - cols.pad;
                                for (key, icon, tip, danger) in keys.iter().rev() {
                                    let br = Rect::from_min_size(
                                        pos2(cx - 25.0, cy - 13.0),
                                        vec2(25.0, 26.0),
                                    );
                                    cx -= 27.0;
                                    let amber = *key == "fav" && state.is_favorite(&f.file_id);
                                    if row_action_btn(ui, &pal, br, *icon, tip, *danger, amber) {
                                        match *key {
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
                                            "fav" => {
                                                state.toggle_favorite(&f.file_id, &f.name);
                                            }
                                            "rename" => {
                                                if can_operate {
                                                    state.cloud_view_grid = false;
                                                    state.inline.rename =
                                                        Some((f.file_id.clone(), f.name.clone()));
                                                    state.inline.delete_confirm = None;
                                                } else {
                                                    state.last_notice = state
                                                        .is_read_only_notice()
                                                        .map(|s| s.to_string());
                                                }
                                            }
                                            "delete" => {
                                                if can_operate {
                                                    state.delete_dialog = Some(DeleteDialog {
                                                        file_id: f.file_id.clone(),
                                                        name: f.name.clone(),
                                                        is_dir,
                                                    });
                                                } else {
                                                    state.last_notice = state
                                                        .is_read_only_notice()
                                                        .map(|s| s.to_string());
                                                }
                                            }
                                            _ => {}
                                        }
                                        inner_action = true;
                                        state.item_menu = None;
                                    }
                                }
                            }
                        }
                        // 行点击（按住 ⌘/Ctrl 点击切换多选；普通点击打开 / 进入）
                        if !inner_action
                            && !drop_hot
                            && inline_action != Some("renaming")
                            && row_resp.clicked()
                        {
                            let mods = ui.input(|i| i.modifiers);
                            if mods.command || mods.ctrl {
                                toggle_select = Some(f.file_id.clone());
                            } else if is_dir {
                                enter_id = Some(f.file_id.clone());
                            } else {
                                open_id = Some(f.file_id.clone());
                            }
                        }
                    }
                    if last < files.len() {
                        ui.add_space((files.len() - last) as f32 * D_ROW_H);
                    }
                });
            if let Some(id) = toggle_select {
                state.toggle_batch_select(&id);
            }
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
            if let Some(id) = enter_id {
                if let Some(f) = files.iter().find(|f| f.file_id == id) {
                    state.enter_dir(f.rel_path());
                }
            }
            if let Some(id) = open_id {
                state.open_file(&id);
            }
            let _ = body_h;
        }
    }

    // 空白处 / 条目右键菜单与原版保持一致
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
                BlankMenuAction::Refresh => state.refresh(),
            }
        }
    }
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
            apply_item_menu_action(action, &menu, state);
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

/// 网格视图（设计稿 .grid / .card）。
#[allow(clippy::too_many_arguments)]
fn grid_body(
    ui: &mut Ui,
    _theme: &Theme,
    pal: DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
    files: &[CloudFileMeta],
    query: &str,
    item_menu_at: &mut Option<ItemMenuState>,
    w: f32,
    max_list_h: f32,
) {
    let gap = 10.0;
    let pad = D_PAD;
    let usable = (w - pad * 2.0).max(200.0);
    let n_cols = ((usable + gap) / 160.0).floor().clamp(2.0, 7.0) as usize;
    let card_w = ((usable - gap * (n_cols as f32 - 1.0)) / n_cols as f32).max(120.0);
    let card_h = 126.0;
    let rows = files.len().div_ceil(n_cols);
    let total_h = (rows as f32 * (card_h + gap) - gap + pad * 2.0).max(0.0);
    let content_h = max_list_h.max(card_h + pad * 2.0);
    let mut toggle_select: Option<String> = None;
    let mut enter_id: Option<String> = None;
    let mut open_id: Option<String> = None;
    let mut notify: Option<String> = None;
    egui::ScrollArea::vertical()
        .id_salt(format!(
            "cloud_drive_grid:{}:{}",
            state.active_id(),
            state.cloud_scope as u8
        ))
        .auto_shrink([false, false])
        .max_height(content_h)
        .show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.set_min_height(total_h.max(content_h));
            ui.add_space(pad * 0.7);
            for row in 0..rows {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(gap, 0.0);
                    ui.add_space(pad);
                    for c in 0..n_cols {
                        let idx = row * n_cols + c;
                        if idx >= files.len() {
                            break;
                        }
                        let f = &files[idx];
                        let (crect, cresp) =
                            ui.allocate_exact_size(vec2(card_w, card_h), Sense::click_and_drag());
                        let selected = state.batch_selected.contains(&f.file_id);
                        let hovered = cresp.contains_pointer();
                        let painter = ui.painter().clone();
                        painter.rect_filled(
                            crect,
                            CornerRadius::same(10),
                            if selected {
                                pal.primary_soft
                            } else {
                                pal.surface
                            },
                        );
                        if hovered {
                            painter.rect_filled(
                                crect.translate(vec2(0.0, 1.0)),
                                CornerRadius::same(10),
                                color_mix_soft(pal.shadow, 20),
                            );
                        }
                        painter.rect_stroke(
                            crect,
                            CornerRadius::same(10),
                            Stroke::new(
                                1.0,
                                if selected {
                                    pal.primary
                                } else if hovered {
                                    pal.border_strong
                                } else {
                                    pal.border
                                },
                            ),
                            StrokeKind::Inside,
                        );
                        // 图标 34×34
                        let icon_rect = Rect::from_min_size(
                            pos2(crect.left() + 12.0, crect.top() + 12.0),
                            vec2(34.0, 34.0),
                        );
                        paint_drive_file_icon(&painter, icon_rect, &pal, f.is_dir(), &f.name);
                        // 收藏星标（右上）
                        let favorite = state.is_favorite(&f.file_id);
                        let show_star = state.cloud_show_stars && (favorite || hovered || selected);
                        if show_star {
                            let sr = Rect::from_center_size(
                                pos2(crect.right() - 20.0, crect.top() + 20.0),
                                vec2(20.0, 20.0),
                            );
                            let sresp = ui
                                .interact(
                                    sr,
                                    ui.scope_id().with(("cloud_card_star", &f.file_id)),
                                    Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if sresp.hovered() {
                                painter.rect_filled(sr, CornerRadius::same(5), pal.surface_3);
                            }
                            paint_dicon(
                                &painter,
                                sr.shrink(3.5),
                                if favorite { DIcon::StarOn } else { DIcon::Star },
                                if favorite { pal.amber } else { pal.muted },
                                1.9,
                            );
                            if sresp.clicked() {
                                state.toggle_favorite(&f.file_id, &f.name);
                                continue;
                            }
                        }
                        // 复选框：悬停 / 选中时出现在左上
                        if hovered || selected {
                            let cb = Rect::from_center_size(
                                pos2(crect.left() + 20.0, crect.top() + 20.0),
                                vec2(15.0, 15.0),
                            );
                            paint_checkbox(
                                &painter,
                                cb,
                                &pal,
                                if selected {
                                    CheckState::On
                                } else {
                                    CheckState::Off
                                },
                                true,
                            );
                            let cb_resp = ui
                                .interact(
                                    cb.expand(5.0),
                                    ui.scope_id().with(("cloud_card_cb", &f.file_id)),
                                    Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if cb_resp.clicked() {
                                toggle_select = Some(f.file_id.clone());
                                continue;
                            }
                        }
                        // 名称（最多两行）
                        let name_g = name_layout(ui, &f.name, query, &pal, card_w - 24.0, 12.5);
                        painter.galley(
                            pos2(crect.left() + 12.0, crect.top() + 56.0),
                            name_g,
                            pal.text,
                        );
                        // 大小
                        let size_text = if f.is_dir() {
                            "文件夹".to_string()
                        } else {
                            human_size(f.size)
                        };
                        paint_dtext(
                            &painter,
                            pos2(crect.left() + 12.0, crect.bottom() - 34.0),
                            Align2::LEFT_CENTER,
                            &size_text,
                            11.0,
                            pal.muted,
                            false,
                        );
                        // 状态徽标 + 时间
                        let cached = f.is_markdown() && state.cached_ids.contains(&f.file_id);
                        if f.is_dir() {
                            draw_pill_badge(
                                &painter,
                                crect.left() + 12.0,
                                crect.bottom() - 15.0,
                                "目录",
                                pal.secondary,
                                pal.surface_3,
                                false,
                            );
                        } else if cached {
                            draw_pill_badge(
                                &painter,
                                crect.left() + 12.0,
                                crect.bottom() - 15.0,
                                "已缓存",
                                pal.success,
                                pal.success_soft,
                                true,
                            );
                        } else {
                            draw_pill_badge(
                                &painter,
                                crect.left() + 12.0,
                                crect.bottom() - 15.0,
                                "仅云端",
                                pal.primary,
                                pal.primary_soft,
                                true,
                            );
                        }
                        paint_dtext(
                            &painter,
                            pos2(crect.right() - 12.0, crect.bottom() - 15.0),
                            Align2::RIGHT_CENTER,
                            &fmt_time_rel(f.updated_at_ms),
                            10.5,
                            pal.muted,
                            false,
                        );
                        if cresp.drag_started() {
                            state.drag_entry = Some(DragEntry {
                                file_id: f.file_id.clone(),
                                name: f.name.clone(),
                                is_dir: f.is_dir(),
                                rel: f.rel_path(),
                            });
                        }
                        if cresp.secondary_clicked() {
                            if let Some(pos) = cresp
                                .interact_pointer_pos()
                                .or_else(|| ui.ctx().pointer_latest_pos())
                            {
                                *item_menu_at = Some(ItemMenuState {
                                    file_id: f.file_id.clone(),
                                    name: f.name.clone(),
                                    is_dir: f.is_dir(),
                                    rel: f.rel_path(),
                                    rev: f.rev,
                                    pos,
                                });
                            }
                        } else if cresp.clicked() {
                            let mods = ui.input(|i| i.modifiers);
                            if mods.command || mods.ctrl {
                                toggle_select = Some(f.file_id.clone());
                            } else if f.is_dir() {
                                enter_id = Some(f.file_id.clone());
                            } else {
                                open_id = Some(f.file_id.clone());
                            }
                        }
                        let _ = can_operate;
                        let _ = &mut notify;
                    }
                });
                ui.add_space(gap);
            }
            ui.add_space(pad * 0.5);
        });
    if !files.is_empty() {
        // 空网格不显示占位
    } else {
        let mut blank = None;
        drive_empty_state(
            ui,
            &pal,
            state.listing,
            files.is_empty() && query.is_empty(),
            !query.is_empty(),
            max_list_h.max(120.0),
            false,
            state,
            can_operate,
            &mut blank,
        );
        if let Some(p) = blank {
            state.blank_menu = Some(p);
        }
    }
    if let Some(id) = toggle_select {
        state.toggle_batch_select(&id);
    }
    if let Some(id) = enter_id {
        if let Some(f) = files.iter().find(|f| f.file_id == id) {
            state.enter_dir(f.rel_path());
        }
    }
    if let Some(id) = open_id {
        state.open_file(&id);
    }
}

fn color_mix_soft(shadow: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(shadow.r(), shadow.g(), shadow.b(), a.min(shadow.a()))
}

fn apply_item_menu_action(action: ItemMenuAction, menu: &ItemMenuState, state: &mut CloudUiState) {
    match action {
        ItemMenuAction::Copy => state.copy_to_clipboard(&menu.file_id, &menu.name, menu.is_dir),
        ItemMenuAction::Rename => {
            state.cloud_view_grid = false;
            state.inline.rename = Some((menu.file_id.clone(), menu.name.clone()));
            state.inline.delete_confirm = None;
        }
        ItemMenuAction::Share => state.share_space_open_for_file(&menu.file_id, &menu.name),
        ItemMenuAction::Open => {
            if menu.is_dir {
                state.enter_dir(menu.rel.clone());
            } else {
                state.open_file(&menu.file_id);
            }
        }
        ItemMenuAction::Preview => state.preview_file(&menu.file_id, menu.rev, &menu.name),
        ItemMenuAction::ExportHtml => export_cloud_file(menu, ExportFormat::Html, state),
        ItemMenuAction::ExportTxt => export_cloud_file(menu, ExportFormat::Txt, state),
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
        ItemMenuAction::History => state.open_history(&menu.file_id, &menu.name),
        ItemMenuAction::Move => {
            state.open_transfer_dialog(TransferMode::Move, &menu.file_id, &menu.name, menu.is_dir);
        }
        ItemMenuAction::CopyTo => {
            state.open_transfer_dialog(TransferMode::Copy, &menu.file_id, &menu.name, menu.is_dir);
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
        ItemMenuAction::ShortcutDesktop => match create_desktop_shortcut(menu, state.active_id()) {
            Ok(path) => {
                state.last_notice = Some(format!("已创建桌面快捷方式：{}", path.display()));
            }
            Err(e) => {
                state.last_error = Some(format!("创建桌面快捷方式失败：{e}"));
            }
        },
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
        ItemMenuAction::Favorite => state.toggle_favorite(&menu.file_id, &menu.name),
        ItemMenuAction::AiSummary => {
            state.request_ai_file_action(&menu.file_id, &menu.name, CloudAiFileAction::Summarize);
        }
        ItemMenuAction::AiOrganize => {
            state.request_ai_file_action(
                &menu.file_id,
                &menu.name,
                CloudAiFileAction::OrganizeTitleAndTags,
            );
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
        assert!(
            last <= 20,
            "first screen should render a small window, got {last}"
        );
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
