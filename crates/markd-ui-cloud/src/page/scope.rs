//! 云盘范围视图：标签栏 / 筛选 / 传输队列入口、回收站列表、多选浮动条与列宽。

use super::empty_state::*;
use super::style::*;
use super::view::*;
use super::*;

pub(super) const D_ROW_H: f32 = 44.0;
pub(super) const ROW_H: f32 = 44.0;
pub(super) const D_HEAD_H: f32 = 35.0;
pub(super) const D_CARD_HEAD_H: f32 = 40.0;
pub(super) const D_PAD: f32 = 14.0;
pub(super) const SUBBAR_H: f32 = 45.0;

/// 列表 / 网格响应式断点（对应设计稿 @media 920 / 720，按卡片实际宽度判断）。
#[derive(Clone, Copy)]
pub(super) struct DCols {
    pub(super) pad: f32,
    pub(super) cb_x: f32,
    pub(super) name_x: f32,
    pub(super) name_w: f32,
    pub(super) name_max_w: f32,
    pub(super) size_x: f32,
    pub(super) time_x: f32,
    pub(super) status_x: f32,
    pub(super) act_right: f32,
    pub(super) show_size: bool,
    pub(super) show_status: bool,
    pub(super) show_actions: bool,
    pub(super) narrow: bool,
}

/// 设计稿 .row / .head 的 grid 列：
/// `36px minmax(0,1fr) 78px 142px 86px 146px`，gap 8，左右 padding 14。
pub(super) fn d_columns(w: f32) -> DCols {
    let pad = D_PAD;
    let gap = 8.0;
    let cb = 36.0;
    let cb_x = pad;
    let name_x = pad + cb + gap;
    if w >= 860.0 {
        let usable = w - pad * 2.0;
        let fixed = cb + 78.0 + 142.0 + 86.0 + 146.0 + gap * 5.0;
        let name_w = (usable - fixed).max(160.0);
        let size_x = name_x + name_w + gap;
        let time_x = size_x + 78.0 + gap;
        let status_x = time_x + 142.0 + gap;
        let act_right = w - pad;
        let star_w = 22.0;
        let name_max_w = (name_w - 26.0 - 9.0 - star_w - 2.0).max(60.0);
        DCols {
            pad,
            cb_x,
            name_x,
            name_w,
            name_max_w,
            size_x,
            time_x,
            status_x,
            act_right,
            show_size: true,
            show_status: true,
            show_actions: true,
            narrow: false,
        }
    } else if w >= 680.0 {
        let usable = w - pad * 2.0;
        let fixed = 34.0 + 72.0 + 130.0 + 120.0 + gap * 4.0;
        let name_w = (usable - fixed).max(140.0);
        let name_x = pad + 34.0 + gap;
        let size_x = name_x + name_w + gap;
        let time_x = size_x + 72.0 + gap;
        let act_right = w - pad;
        let name_max_w = (name_w - 26.0 - 9.0 - 22.0 - 2.0).max(60.0);
        DCols {
            pad,
            cb_x,
            name_x,
            name_w,
            name_max_w,
            size_x,
            time_x,
            status_x: 0.0,
            act_right,
            show_size: true,
            show_status: false,
            show_actions: true,
            narrow: false,
        }
    } else {
        let time_w = 90.0;
        let name_w = (w - pad * 2.0 - 32.0 - gap - time_w - gap).max(90.0);
        let name_x = pad + 32.0 + gap;
        let time_x = name_x + name_w + gap;
        let name_max_w = (name_w - 26.0 - 9.0 - 22.0 - 2.0).max(48.0);
        DCols {
            pad,
            cb_x,
            name_x,
            name_w,
            name_max_w,
            size_x: 0.0,
            time_x,
            status_x: 0.0,
            act_right: w - pad,
            show_size: false,
            show_status: false,
            show_actions: false,
            narrow: true,
        }
    }
}

pub(super) fn now_ms_page() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 时间筛选：0 不限 / 1 今天 / 2 近 7 天 / 3 近 30 天。
pub(super) fn time_filter_label(v: u8) -> &'static str {
    match v {
        1 => "今天",
        2 => "近 7 天",
        3 => "近 30 天",
        _ => "不限",
    }
}

pub(super) fn kind_filter_label(v: u8) -> &'static str {
    match v {
        1 => "文件夹",
        2 => "Markdown",
        3 => "其他文档",
        _ => "全部",
    }
}

pub(super) fn entry_matches_time(ms: i64, filter_time: u8, now: i64) -> bool {
    use chrono::{Local, TimeZone};
    match filter_time {
        1 => {
            let Some(dt) = Local.timestamp_millis_opt(ms).single() else {
                return true;
            };
            dt.date_naive() == Local::now().date_naive()
        }
        2 => ms >= now - 7 * 24 * 60 * 60 * 1000,
        3 => ms >= now - 30 * 24 * 60 * 60 * 1000,
        _ => true,
    }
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
    let time_ok = entry_matches_time(e.deleted_at_ms, filter_time, now);
    kind_ok && time_ok
}

/// 设计稿 .badge：字号 11、高度 20、padding 2 8、圆角 999、可选 4px 圆点。
pub(super) fn chip_width(painter: &egui::Painter, text: &str, dot: bool) -> f32 {
    let g = painter.layout_no_wrap(text.to_string(), FontId::proportional(11.0), Color32::WHITE);
    g.size().x + if dot { 10.0 } else { 0.0 } + 16.0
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
    let g = painter.layout_no_wrap(text.to_string(), FontId::proportional(11.0), fg);
    let dot_w = if dot { 4.0 + 4.0 } else { 0.0 };
    let w = g.size().x + dot_w + 16.0;
    let pill = Rect::from_min_size(pos2(left, cy - 10.0), vec2(w, 20.0));
    painter.rect_filled(pill, CornerRadius::same(10), bg);
    if dot {
        painter.circle_filled(pos2(left + 10.0, cy), 2.0, fg);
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
        draw_pill_badge(painter, left, cy, "目录", pal.secondary, pal.surface_3, false);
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

/// 设计稿 .filter-btn：11.5px，首个词 muted，其余 secondary；激活态白底描边 + 主色。
fn filter_chip(
    ui: &mut Ui,
    pal: &DrivePal,
    title: &str,
    value: &str,
    active: bool,
    show_value: bool,
) -> Response {
    let title_g = ui
        .painter()
        .layout_no_wrap(title.to_string(), FontId::proportional(11.5), Color32::PLACEHOLDER);
    let value_g = ui.painter().layout_no_wrap(
        value.to_string(),
        FontId::proportional(11.5),
        Color32::PLACEHOLDER,
    );
    let gap = if show_value { 3.0 } else { 0.0 };
    let w = 9.0 + title_g.size().x + gap + if show_value { value_g.size().x } else { 0.0 } + 4.0 + 10.0 + 9.0;
    let h = 28.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let painter = ui.painter().clone();
    if active || hovered {
        let bg = if active { pal.surface } else { pal.surface_3 };
        painter.rect_filled(rect, CornerRadius::same(7), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0, if active { pal.border_strong } else { pal.border }),
            StrokeKind::Inside,
        );
    }
    let x = rect.left() + 9.0;
    let cy = rect.center().y;
    painter.galley(
        pos2(x, cy - title_g.size().y * 0.5),
        title_g.clone(),
        if active { pal.primary } else { pal.muted },
    );
    let mut cx = x + title_g.size().x + gap;
    if show_value {
        painter.galley(
            pos2(cx, cy - value_g.size().y * 0.5),
            value_g.clone(),
            if active { pal.primary } else { pal.secondary },
        );
        cx += value_g.size().x;
    }
    cx += 4.0;
    let cr = Rect::from_center_size(pos2(cx + 5.0, cy + 0.5), vec2(10.0, 10.0));
    paint_dicon(
        &painter,
        cr,
        DIcon::Chevron,
        if active { pal.primary } else { pal.muted },
        2.1,
    );
    resp
}

fn filter_menu_item(ui: &mut Ui, pal: &DrivePal, label: &str, selected: bool) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter().clone();
    if resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(6), pal.surface_3);
    }
    paint_dtext(
        &painter,
        pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        12.0,
        if selected { pal.primary } else { pal.text },
        selected,
    );
    if selected {
        let ir = Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y), vec2(12.0, 12.0));
        paint_dicon(&painter, ir, DIcon::Check, pal.primary, 2.2);
    }
    resp.clicked()
}

fn popup_frame(pal: &DrivePal) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(9)
        .inner_margin(Margin::same(5))
        .shadow(egui::Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: if pal.dark() {
                Color32::from_rgba_unmultiplied(0, 0, 0, 90)
            } else {
                Color32::from_rgba_unmultiplied(24, 42, 84, 28)
            },
        })
}

/// 设计稿 .subbar：左侧标签（带计数与滑动下划线），右侧筛选与传输队列入口。
pub(super) fn drive_subbar(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    app_w: f32,
    pad_x: f32,
) {
    let pal = *pal;
    let narrow = app_w < 720.0;
    let row_h = SUBBAR_H;
    let (row, _) = ui.allocate_exact_size(vec2(app_w, row_h), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(row, 0.0, pal.surface_subtle);
    painter.line_segment(
        [row.left_bottom(), row.right_bottom()],
        Stroke::new(1.0, pal.border),
    );

    // 各标签计数
    let trash_count = state.trash_entries.len();
    let recent_count = state.recent_metas().len();
    let fav_count = state
        .files
        .iter()
        .chain(state.all_files.iter())
        .filter(|f| !f.deleted && state.is_favorite(&f.file_id))
        .count();
    let total_count = state.files.iter().filter(|f| !f.deleted).count();
    let tabs: [(CloudScope, &str, usize); 4] = [
        (CloudScope::Files, "全部文件", total_count),
        (CloudScope::Recent, "最近访问", recent_count),
        (CloudScope::Favorites, "收藏", fav_count),
        (CloudScope::Trash, "回收站", trash_count),
    ];

    // 左侧标签
    let mut x = row.left() + pad_x;
    let mut active_rect: Option<Rect> = None;
    let cy = row.center().y - 1.0;
    for (scope, label, count) in tabs {
        let lg = painter.layout_no_wrap(
            label.to_string(),
            FontId::proportional(12.5),
            Color32::PLACEHOLDER,
        );
        let cg = painter.layout_no_wrap(
            count.to_string(),
            FontId::proportional(11.0),
            Color32::PLACEHOLDER,
        );
        let cw = (cg.size().x + 11.0).max(20.0);
        let tab_w = lg.size().x + 6.0 + cw + 14.0;
        let rect = Rect::from_min_size(pos2(x, row.top() + 2.0), vec2(tab_w, row_h - 4.0));
        let resp = ui.interact(rect, ui.id().with(("cloud_tab", scope)), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let active = state.cloud_scope == scope;
        let hovered = resp.hovered();
        if resp.clicked() {
            state.set_cloud_scope(scope);
        }
        let fg = if active {
            pal.primary
        } else if hovered {
            pal.text
        } else {
            pal.secondary
        };
        let tx = rect.left() + 7.0;
        painter.galley(pos2(tx, cy - lg.size().y * 0.5), lg.clone(), fg);
        let pill = Rect::from_center_size(
            pos2(tx + lg.size().x + 6.0 + cw * 0.5, cy),
            vec2(cw, 18.0),
        );
        let pill_bg = if active { pal.primary_soft } else { pal.surface_3 };
        let pill_fg = if active { pal.primary } else { pal.muted };
        painter.rect_filled(pill, CornerRadius::same(9), pill_bg);
        painter.galley(
            pos2(pill.center().x - cg.size().x * 0.5, cy - cg.size().y * 0.5),
            cg,
            pill_fg,
        );
        if active {
            active_rect = Some(rect);
            // 更准确的指示条：覆盖文字 + 计数整体宽度
            let ind = Rect::from_min_max(pos2(tx, rect.bottom() - 2.0), pos2(tx + lg.size().x + 6.0 + cw + 2.0, rect.bottom()));
            active_rect = Some(ind);
        }
        x += tab_w;
    }
    // 滑动下划线（0.32s 缓动）
    let fallback = Rect::from_min_size(pos2(row.left() + pad_x, row.bottom() - 2.0), vec2(40.0, 2.0));
    let target = active_rect.unwrap_or(fallback);
    let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let anim_id = ui.id().with("cloud_tab_ind");
    let prev: Option<(f32, f32)> = ui.ctx().memory(|m| m.data.get_temp(anim_id));
    let (cx, cw) = match prev {
        Some((px, pw)) => {
            let k = 1.0 - (-dt / 0.07).exp(); // 时间常数 ≈ 70ms，观感约 0.3s 收敛
            (px + (target.center().x - px) * k, pw + (target.width() - pw) * k)
        }
        None => (target.center().x, target.width()),
    };
    ui.ctx().memory_mut(|m| m.data.insert_temp(anim_id, (cx, cw)));
    if (cx - target.center().x).abs() > 0.15 || (cw - target.width()).abs() > 0.15 {
        ui.ctx().request_repaint();
    }
    let ind_rect = Rect::from_center_size(pos2(cx, row.bottom() - 1.5), vec2(cw, 2.5));
    painter.rect_filled(ind_rect, CornerRadius::same(2), pal.primary);

    // 右侧：传输队列、分隔线、时间 / 类型筛选
    let right_w = if narrow { 168.0 } else { 320.0 };
    let right_rect = Rect::from_min_max(
        pos2((row.right() - pad_x - right_w).max(x + 8.0), row.top()),
        pos2(row.right() - pad_x, row.bottom()),
    );
    let mut queue_resp: Option<Response> = None;
    let mut time_resp: Option<Response> = None;
    let mut kind_resp: Option<Response> = None;
    let mut clear_recent = false;
    let mut conflict_clicked = false;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(right_rect)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 0.0);
            // 传输队列（描边小按钮 + 数量角标）
            let task_count = state.transfers.len();
            let label = if narrow { "" } else { "传输队列" };
            let mut qr = drive_button(ui, &pal, label, Some(DIcon::Queue), DBtnKind::SmOutline, None);
            if task_count > 0 {
                let badge_c = pos2(qr.rect.right() - 5.0, qr.rect.top() + 5.0);
                let bp = ui.painter();
                bp.circle_filled(badge_c, 7.5, pal.primary);
                bp.text(
                    badge_c,
                    Align2::CENTER_CENTER,
                    if task_count > 9 { "9+".to_string() } else { task_count.to_string() },
                    FontId::proportional(9.5),
                    Color32::WHITE,
                );
            }
            qr = qr.on_hover_text("查看传输队列");
            queue_resp = Some(qr);
            // 分隔线
            let (drect, _) = ui.allocate_exact_size(vec2(1.0, 16.0), Sense::hover());
            ui.painter().rect_filled(drect, 0.0, pal.border_strong);
            // 时间筛选
            let active_time = state.filter_time != 0;
            if narrow {
                time_resp = Some(filter_chip(ui, &pal, "时间", "", active_time, false));
            } else {
                time_resp = Some(filter_chip(
                    ui,
                    &pal,
                    "时间：",
                    time_filter_label(state.filter_time),
                    active_time,
                    true,
                ));
            }
            // 类型筛选
            let active_kind = state.filter_kind != 0;
            if narrow {
                kind_resp = Some(filter_chip(ui, &pal, "类型", "", active_kind, false));
            } else {
                kind_resp = Some(filter_chip(
                    ui,
                    &pal,
                    "类型：",
                    kind_filter_label(state.filter_kind),
                    active_kind,
                    true,
                ));
            }
            // 冲突中心入口：仅在确实有未解决冲突时出现
            let unresolved = state.conflicts.iter().filter(|c| !c.resolved).count();
            if unresolved > 0 {
                if drive_button(
                    ui,
                    &pal,
                    &format!("冲突 {unresolved}"),
                    Some(DIcon::History),
                    DBtnKind::SmDanger,
                    None,
                )
                .clicked()
                {
                    conflict_clicked = true;
                }
            }
            // 最近访问：清空记录
            if state.cloud_scope == CloudScope::Recent {
                let lbl = if narrow { "清空" } else { "清空最近记录" };
                if drive_button(ui, &pal, lbl, None, DBtnKind::Sm, None).clicked() {
                    clear_recent = true;
                }
            }
        },
    );
    if clear_recent {
        state.clear_recent();
    }
    if conflict_clicked {
        state.conflict_center_open = !state.conflict_center_open;
        state.transfer_panel_open = false;
    }
    if let Some(r) = queue_resp {
        if r.clicked() {
            state.transfer_panel_open = !state.transfer_panel_open;
            if state.transfer_panel_open {
                state.sync_detail_open = false;
                state.capacity_panel_open = false;
            }
        }
    }
    if let Some(r) = kind_resp {
        egui::Popup::menu(&r).gap(4.0).width(156.0).frame(popup_frame(&pal)).show(|ui| {
            ui.set_width(146.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
            for v in 0..4u8 {
                if filter_menu_item(ui, &pal, kind_filter_label(v), state.filter_kind == v) {
                    state.filter_kind = v;
                    ui.close();
                }
            }
        });
    }
    if let Some(r) = time_resp {
        egui::Popup::menu(&r).gap(4.0).width(156.0).frame(popup_frame(&pal)).show(|ui| {
            ui.set_width(146.0);
            ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
            for v in 0..4u8 {
                if filter_menu_item(ui, &pal, time_filter_label(v), state.filter_time == v) {
                    state.filter_time = v;
                    ui.close();
                }
            }
        });
    }
}

/// 回收站内容区（不带卡片外框与头部，由 view 的 content card 统一包裹）。
pub(super) fn drive_trash_body(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    can_operate: bool,
    w: f32,
    body_h: f32,
) {
    let pal = *pal;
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
    let cols = d_columns(w);
    // 表头
    let (hrect, _) = ui.allocate_exact_size(vec2(w, D_HEAD_H), Sense::hover());
    let hp = ui.painter().clone();
    hp.rect_filled(hrect, 0.0, pal.surface_subtle);
    hp.line_segment([hrect.left_bottom(), hrect.right_bottom()], Stroke::new(1.0, pal.border));
    let hy = hrect.center().y;
    paint_dtext(&hp, pos2(hrect.left() + cols.name_x, hy), Align2::LEFT_CENTER, "名称", 11.0, pal.muted, false);
    paint_dtext(&hp, pos2(hrect.left() + cols.time_x, hy), Align2::LEFT_CENTER, "删除时间", 11.0, pal.muted, false);
    if cols.show_status {
        paint_dtext(&hp, pos2(hrect.left() + cols.status_x, hy), Align2::LEFT_CENTER, "状态", 11.0, pal.muted, false);
    }
    if cols.show_actions {
        paint_dtext(&hp, pos2(hrect.right() - cols.pad, hy), Align2::RIGHT_CENTER, "操作", 11.0, pal.muted, false);
    }
    if state.trash_loading {
        drive_empty_state(ui, &pal, true, false, false, body_h - D_HEAD_H, true, state, can_operate, &mut None);
        return;
    }
    if entries.is_empty() {
        drive_empty_state(ui, &pal, false, false, true, body_h - D_HEAD_H, true, state, can_operate, &mut None);
        return;
    }
    let list_h = (body_h - D_HEAD_H).max(120.0);
    egui::ScrollArea::vertical()
        .id_salt(format!("cloud_drive_trash:{}", state.active_id()))
        .auto_shrink([false, false])
        .max_height(list_h)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for e in entries.iter() {
                let (rect, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
                let p = ui.painter().clone();
                p.line_segment(
                    [
                        pos2(rect.left() + cols.pad, rect.bottom()),
                        pos2(rect.right() - cols.pad, rect.bottom()),
                    ],
                    Stroke::new(1.0, pal.row_line),
                );
                let fb = Rect::from_center_size(
                    pos2(rect.left() + cols.cb_x + 7.5, rect.center().y),
                    vec2(15.0, 15.0),
                );
                paint_checkbox(&p, fb, &pal, CheckState::Off, false);
                let ir = Rect::from_center_size(
                    pos2(rect.left() + cols.name_x + 13.0, rect.center().y),
                    vec2(26.0, 26.0),
                );
                paint_drive_file_icon(&p, ir, &pal, e.is_dir, &e.name);
                let tx = rect.left() + cols.name_x + 35.0;
                let max_w = cols.name_max_w;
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
                p.galley(pos2(tx, rect.center().y + 3.0), mg, pal.muted);
                let time = fmt_time_rel(e.deleted_at_ms);
                paint_dtext(
                    &p,
                    pos2(rect.left() + cols.time_x, rect.center().y),
                    Align2::LEFT_CENTER,
                    &time,
                    11.5,
                    pal.muted,
                    false,
                );
                if cols.show_status {
                    draw_pill_badge(
                        &p,
                        rect.left() + cols.status_x,
                        rect.center().y,
                        "待清理",
                        pal.amber,
                        pal.amber_soft,
                        true,
                    );
                }
                // 恢复 / 彻底删除（第二次点击确认）
                let confirming = state.trash_confirm_purge.as_deref() == Some(e.file_id.as_str());
                let btn_w = if confirming { 138.0 } else { 122.0 };
                let btn_rect = Rect::from_min_max(
                    pos2(rect.right() - cols.pad - btn_w, rect.top() + 8.0),
                    pos2(rect.right() - cols.pad, rect.bottom() - 8.0),
                );
                let mut restore = false;
                let mut purge = false;
                let mut cancel = false;
                let mut child = ui.new_child(
                    UiBuilder::new()
                        .max_rect(btn_rect)
                        .layout(Layout::right_to_left(Align::Center)),
                );
                child.spacing_mut().item_spacing.x = 5.0;
                if confirming {
                    if drive_button(&mut child, &pal, "确认彻底删除", None, DBtnKind::SmDanger, None).clicked() {
                        purge = true;
                    }
                    if drive_button(&mut child, &pal, "取消", None, DBtnKind::Sm, None).clicked() {
                        cancel = true;
                    }
                } else {
                    if drive_button(&mut child, &pal, "彻底删除", Some(DIcon::Delete), DBtnKind::SmDanger, None).clicked() {
                        state.trash_confirm_purge = Some(e.file_id.clone());
                    }
                    if drive_button(&mut child, &pal, "恢复", Some(DIcon::Restore), DBtnKind::SmPrimary, None).clicked() {
                        restore = true;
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
}

/// 多选后的浮动操作条（设计稿 .selbar：底部居中深色胶囊，带滑入淡入）。
pub(super) fn drive_batch_bar_floating(ctx: &egui::Context, pal: &DrivePal, state: &mut CloudUiState) {
    let count = state.batch_selected.len();
    if count == 0 {
        state.batch_bar_anim = 0.0;
        return;
    }
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    state.batch_bar_anim = (state.batch_bar_anim + dt / 0.22).min(1.0);
    let t = state.batch_bar_anim;
    let eased = 1.0 - (1.0 - t).powi(3);
    if t < 1.0 {
        ctx.request_repaint();
    }
    let pal = *pal;
    let items = state.selected_batch_items();
    let mut do_fav = false;
    let mut do_delete = false;
    let mut do_move = false;
    let mut do_copy = false;
    let mut do_download = false;
    let mut do_clear = false;

    egui::Area::new(egui::Id::new("cloud_selection_bar"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, [0.0, -22.0 + (1.0 - eased) * 26.0])
        .interactable(true)
        .show(ctx, |ui| {
            let alpha_mul = eased;
            let bg = Color32::from_rgb(27, 36, 64);
            let frame = egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), (242.0 * alpha_mul) as u8))
                .corner_radius(12)
                .inner_margin(Margin::symmetric(14, 7))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 30,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(15, 24, 48, (70.0 * alpha_mul) as u8),
                });
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.label(
                        RichText::new(format!("已选 {count} 项"))
                            .size(12.0)
                            .strong()
                            .color(Color32::from_rgb(228, 236, 255)),
                    );
                    ui.add_space(6.0);
                    let btn = |ui: &mut Ui, label: &str, icon: DIcon, danger: bool| -> bool {
                        let g = ui.painter().layout_no_wrap(
                            label.to_string(),
                            FontId::proportional(12.0),
                            Color32::PLACEHOLDER,
                        );
                        let w = 8.0 + 13.0 + 5.0 + g.size().x + 8.0;
                        let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
                        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                        let p = ui.painter();
                        if resp.hovered() {
                            let hb = if danger {
                                Color32::from_rgba_unmultiplied(224, 79, 95, 60)
                            } else {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 22)
                            };
                            p.rect_filled(rect, CornerRadius::same(7), hb);
                        }
                        let fg = if danger {
                            Color32::from_rgb(255, 170, 178)
                        } else {
                            Color32::from_rgb(220, 228, 246)
                        };
                        let ir = Rect::from_center_size(pos2(rect.left() + 8.0 + 6.5, rect.center().y), vec2(13.0, 13.0));
                        paint_dicon(p, ir, icon, fg, 1.9);
                        p.galley(pos2(rect.left() + 8.0 + 13.0 + 5.0, rect.center().y - g.size().y * 0.5), g, fg);
                        resp.clicked()
                    };
                    if btn(ui, "下载", DIcon::Download, false) {
                        do_download = true;
                    }
                    if btn(ui, "收藏", DIcon::Star, false) {
                        do_fav = true;
                    }
                    if btn(ui, "删除", DIcon::Delete, true) {
                        do_delete = true;
                    }
                    // 移动 / 复制收进「更多」，保留原有批量能力
                    let (more_rect, more_resp) = ui.allocate_exact_size(vec2(26.0, 28.0), Sense::click());
                    let more_resp = more_resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("更多操作");
                    if more_resp.hovered() {
                        ui.painter().rect_filled(more_rect, CornerRadius::same(7), Color32::from_rgba_unmultiplied(255, 255, 255, 22));
                    }
                    paint_dtext(ui.painter(), more_rect.center(), Align2::CENTER_CENTER, "更多", 11.5, Color32::from_rgb(204, 214, 236), false);
                    egui::Popup::menu(&more_resp).gap(6.0).width(120.0).frame(popup_frame(&pal)).show(|ui| {
                        ui.set_width(110.0);
                        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                        if filter_menu_item(ui, &pal, "移动到…", false) {
                            do_move = true;
                            ui.close();
                        }
                        if filter_menu_item(ui, &pal, "复制到…", false) {
                            do_copy = true;
                            ui.close();
                        }
                    });
                    // 分隔
                    let (d, _) = ui.allocate_exact_size(vec2(1.0, 14.0), Sense::hover());
                    ui.painter().rect_filled(d, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 36));
                    let (xr, xresp) = ui.allocate_exact_size(vec2(26.0, 28.0), Sense::click());
                    let xresp = xresp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("取消选择");
                    if xresp.hovered() {
                        ui.painter().rect_filled(xr, CornerRadius::same(7), Color32::from_rgba_unmultiplied(255, 255, 255, 22));
                    }
                    paint_dicon(ui.painter(), xr.shrink(7.0), DIcon::Close, Color32::from_rgb(204, 214, 236), 2.0);
                    if xresp.clicked() {
                        do_clear = true;
                    }
                });
            });
        });
    if do_fav {
        state.batch_toggle_favorite();
    }
    if do_delete {
        state.open_batch_delete_dialog();
    }
    if do_move {
        state.open_batch_transfer_dialog(TransferMode::Move, items.clone());
    }
    if do_copy {
        state.open_batch_transfer_dialog(TransferMode::Copy, items.clone());
    }
    if do_clear {
        state.clear_batch_selection();
    }
    if do_download {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            for it in &items {
                if it.is_dir {
                    state.batch_download(&it.file_id, dir.clone());
                } else {
                    state.download_to(&it.file_id, dir.clone());
                }
            }
        }
    }
}
