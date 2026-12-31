//! 右侧悬浮抽屉：同步详情、传输队列、容量详情、历史版本（设计稿 .drawer）。

use super::style::*;
use super::*;

const DRAWER_W: f32 = 306.0;
const DRAWER_TOP: f32 = 72.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DrawerKind {
    Sync,
    Queue,
    Capacity,
    History,
}

impl DrawerKind {
    fn key(self) -> &'static str {
        match self {
            DrawerKind::Sync => "sync",
            DrawerKind::Queue => "queue",
            DrawerKind::Capacity => "capacity",
            DrawerKind::History => "history",
        }
    }
}

/// 当前应当展示的抽屉（同一时刻只开一个；按优先级取）。
fn active_drawer(state: &CloudUiState) -> Option<DrawerKind> {
    if state.sync_detail_open {
        Some(DrawerKind::Sync)
    } else if state.transfer_panel_open {
        Some(DrawerKind::Queue)
    } else if state.capacity_panel_open {
        Some(DrawerKind::Capacity)
    } else if state.history_dialog.is_some() {
        Some(DrawerKind::History)
    } else {
        None
    }
}

fn close_drawer(state: &mut CloudUiState, kind: DrawerKind) {
    match kind {
        DrawerKind::Sync => state.sync_detail_open = false,
        DrawerKind::Queue => state.transfer_panel_open = false,
        DrawerKind::Capacity => state.capacity_panel_open = false,
        DrawerKind::History => state.history_dialog = None,
    }
}

/// 抽屉外壳：浅遮罩 + 右上浮层卡片 + 头部（标题 / 副标题 / 关闭按钮）。
fn drawer_shell<B, F>(
    ctx: &egui::Context,
    pal: &DrivePal,
    kind: DrawerKind,
    title: &str,
    subtitle: &str,
    max_h: f32,
    body: B,
    footer: Option<F>,
) -> bool
where
    B: FnOnce(&mut Ui, f32),
    F: FnOnce(&mut Ui) -> bool,
{
    let pal = *pal;
    let screen = ctx.content_rect();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let anim_id = egui::Id::unique(("cloud_drawer_anim", kind.key()));
    let mut t: f32 = ctx.memory(|m| m.data.get_temp(anim_id)).unwrap_or(0.0);
    t = (t + dt / 0.22).min(1.0);
    ctx.memory_mut(|m| m.data.insert_temp(anim_id, t));
    if t < 1.0 {
        ctx.request_repaint();
    }
    let eased = 1.0 - (1.0 - t).powi(3);
    let mut closed = false;
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        closed = true;
    }

    // 半透明遮罩：点击空白处关闭
    let mask_id = egui::Id::unique("cloud_drawer_mask");
    egui::Area::new(mask_id)
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            if resp.clicked() {
                closed = true;
            }
            let dark = pal.dark();
            let a = if dark { 0.28 } else { 0.13 } * eased;
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_rgba_unmultiplied(18, 27, 50, (a * 255.0) as u8),
            );
        });

    let w = DRAWER_W.min(screen.width() - 32.0).max(240.0);
    let right = 20.0_f32.min(screen.width() * 0.04);
    let top = if screen.height() < 560.0 { (screen.height() * 0.08).max(10.0) } else { DRAWER_TOP };
    let available_h = (screen.height() - top - 24.0).max(220.0);
    let target_h = max_h.min(460.0).min(available_h);
    let body_max_h = (target_h - 56.0 - if footer.is_some() { 50.0 } else { 0.0 }).max(120.0);
    let x = screen.right() - right - w + (1.0 - eased) * 26.0;
    let pos = pos2(x, top);

    egui::Area::new(egui::Id::unique(("cloud_drawer", kind.key())))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let frame = egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.border))
                .corner_radius(13)
                .inner_margin(Margin::same(0))
                .shadow(egui::Shadow {
                    offset: [0, 18],
                    blur: 44,
                    spread: 0,
                    color: if pal.dark() {
                        Color32::from_rgba_unmultiplied(0, 0, 0, 110)
                    } else {
                        Color32::from_rgba_unmultiplied(24, 42, 84, 38)
                    },
                });
            frame.show(ui, |ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                // 头部 56px
                let (hrect, _) = ui.allocate_exact_size(vec2(w, 56.0), Sense::hover());
                let painter = ui.painter().clone();
                painter.rect_filled(
                    hrect,
                    CornerRadius { nw: 13, ne: 13, sw: 0, se: 0 },
                    if pal.dark() { pal.surface } else { pal.surface },
                );
                paint_dtext(
                    &painter,
                    pos2(hrect.left() + 15.0, hrect.top() + 18.0),
                    Align2::LEFT_CENTER,
                    title,
                    13.5,
                    pal.text,
                    true,
                );
                paint_dtext(
                    &painter,
                    pos2(hrect.left() + 15.0, hrect.top() + 37.0),
                    Align2::LEFT_CENTER,
                    subtitle,
                    11.0,
                    pal.muted,
                    false,
                );
                painter.line_segment(
                    [hrect.left_bottom(), hrect.right_bottom()],
                    Stroke::new(1.0, pal.border),
                );
                // 关闭按钮 26×26（直接浮在头部右侧，不占布局高度）
                let close_rect = Rect::from_center_size(pos2(hrect.right() - 22.0, hrect.center().y), vec2(26.0, 26.0));
                let cr = ui
                    .interact(close_rect, ui.scope_id().with(("drawer_close", kind.key())), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("关闭");
                if cr.hovered() {
                    ui.painter().rect_filled(close_rect, CornerRadius::same(7), pal.surface_3);
                }
                paint_dicon(
                    ui.painter(),
                    close_rect.shrink(6.5),
                    DIcon::Close,
                    if cr.hovered() { pal.text } else { pal.muted },
                    2.0,
                );
                if cr.clicked() {
                    closed = true;
                }
                // body 统一左右 14px 内边距
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(14.0);
                    ui.vertical(|ui| {
                        ui.set_width((w - 28.0).max(120.0));
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        body(ui, body_max_h);
                    });
                    ui.add_space(14.0);
                });
                if let Some(foot) = footer {
                    let (frect, _) = ui.allocate_exact_size(vec2(w, 50.0), Sense::hover());
                    let fp = ui.painter().clone();
                    fp.line_segment(
                        [frect.left_top(), frect.right_top()],
                        Stroke::new(1.0, pal.border),
                    );
                    let inner = frect.shrink2(vec2(14.0, 10.0));
                    let mut child = ui.new_child(
                        UiBuilder::new()
                            .max_rect(inner)
                            .layout(Layout::right_to_left(Align::Center)),
                    );
                    child.spacing_mut().item_spacing.x = 7.0;
                    if foot(&mut child) {
                        closed = true;
                    }
                }
            });
        });

    // 点遮罩或按 Esc 关闭时把动画进度清零，下次打开重新滑入
    if closed {
        ctx.memory_mut(|m| m.data.insert_temp(anim_id, 0.0_f32));
    }
    closed
}

fn section_title(ui: &mut Ui, pal: &DrivePal, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    paint_dtext(
        ui.painter(),
        pos2(rect.left() + 15.0, rect.bottom() - 6.0),
        Align2::LEFT_BOTTOM,
        text,
        11.5,
        pal.secondary,
        true,
    );
}

fn toast_pill(painter: &egui::Painter, rect: Rect, pal: &DrivePal, text: &str) {
    painter.rect_filled(rect, CornerRadius::same(8), pal.surface_subtle);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, pal.border),
        StrokeKind::Inside,
    );
    paint_dtext(
        painter,
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        11.5,
        pal.muted,
        false,
    );
}

pub(super) fn cloud_drawers(
    ctx: &egui::Context,
    _theme: &Theme,
    _icons: &mut IconCache,
    pal: &DrivePal,
    state: &mut CloudUiState,
) {
    let pal = *pal;
    let Some(kind) = active_drawer(state) else {
        return;
    };
    let closed = match kind {
        DrawerKind::Sync => draw_sync_detail(ctx, &pal, state),
        DrawerKind::Queue => draw_transfer_queue(ctx, &pal, state),
        DrawerKind::Capacity => draw_capacity(ctx, &pal, state),
        DrawerKind::History => draw_history(ctx, &pal, state),
    };
    if closed {
        close_drawer(state, kind);
    } else {
        // 若用户点了另一个入口的开关，确保抽屉之间互斥
        let should_close = match kind {
            DrawerKind::Sync => !state.sync_detail_open,
            DrawerKind::Queue => !state.transfer_panel_open,
            DrawerKind::Capacity => !state.capacity_panel_open,
            DrawerKind::History => state.history_dialog.is_none(),
        };
        if should_close {
            close_drawer(state, kind);
        }
    }
}

// ---------------------------------------------------------------------------
// 同步详情
// ---------------------------------------------------------------------------

fn action_badge(
    action: markd_core_cloud::sync::SyncFileAction,
) -> (&'static str, Color32) {
    use markd_core_cloud::sync::SyncFileAction;
    match action {
        SyncFileAction::Upload => ("上传", Color32::from_rgb(16, 153, 102)),
        SyncFileAction::Download => ("下载", Color32::from_rgb(48, 85, 255)),
        SyncFileAction::Update => ("更新", Color32::from_rgb(118, 87, 245)),
        SyncFileAction::Delete => ("删除", Color32::from_rgb(224, 79, 95)),
        SyncFileAction::Conflict => ("冲突副本", Color32::from_rgb(217, 130, 11)),
    }
}

fn draw_sync_detail(ctx: &egui::Context, pal: &DrivePal, state: &mut CloudUiState) -> bool {
    let detail = state.last_sync_detail.clone();
    let provider = state.active_name();
    let subtitle = format!("主云盘 · {provider}");
    let sync_clicked = std::rc::Rc::new(std::cell::Cell::new(false));
    let sync_ref = sync_clicked.clone();
    let footer = Some(move |ui: &mut Ui| -> bool {
        if drive_button(ui, pal, "立即同步", Some(DIcon::Refresh), DBtnKind::Primary, Some(96.0)).clicked() {
            sync_ref.set(true);
        }
        if drive_button(ui, pal, "关闭", None, DBtnKind::Default, Some(84.0)).clicked() {
            return true;
        }
        false
    });
    let closed = drawer_shell(
        ctx,
        pal,
        DrawerKind::Sync,
        "同步详情",
        &subtitle,
        560.0,
        |ui, body_h| {
            egui::ScrollArea::vertical()
                .id_salt("cloud_sync_drawer_body")
                .auto_shrink([false, false])
                .max_height(body_h)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    if let Some(d) = &detail {
                        // 概览卡
                        ui.add_space(12.0);
                        let (card, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 74.0), Sense::hover());
                        let p = ui.painter().clone();
                        gradient_round_rect(
                            &p,
                            card,
                            10.0,
                            if pal.dark() { Color32::from_rgb(22, 54, 46) } else { Color32::from_rgb(235, 250, 244) },
                            if pal.dark() { Color32::from_rgb(26, 62, 52) } else { Color32::from_rgb(244, 253, 249) },
                            true,
                        );
                        p.rect_stroke(
                            card,
                            CornerRadius::same(10),
                            Stroke::new(1.0, if pal.dark() { Color32::from_rgb(36, 92, 74) } else { Color32::from_rgb(205, 238, 223) }),
                            StrokeKind::Inside,
                        );
                        paint_dtext(&p, pos2(card.left() + 12.0, card.top() + 22.0), Align2::LEFT_CENTER, "已同步完成", 12.5, pal.success, true);
                        paint_dtext(&p, pos2(card.left() + 12.0, card.top() + 42.0), Align2::LEFT_CENTER, &format!("同步于 {}", fmt_time_rel(d.at_ms)), 11.0, pal.muted, false);
                        let mut x = card.left() + 12.0;
                        for (label, col) in [
                            (format!("上传 {} 个", d.uploaded), pal.success),
                            (format!("应用 {} 条", d.applied), pal.primary),
                            (format!("冲突 {} 个", d.conflicts.len()), if d.conflicts.is_empty() { pal.muted } else { pal.amber }),
                        ] {
                            let g = p.layout_no_wrap(label, FontId::proportional(10.5), col);
                            let w = g.size().x + 12.0;
                            if x + w > card.right() - 8.0 { break; }
                            let pill = Rect::from_min_size(pos2(x, card.bottom() - 26.0), vec2(w, 18.0));
                            p.rect_filled(pill, CornerRadius::same(9), alpha(col, if pal.dark() { 44 } else { 26 }));
                            p.galley(pos2(x + 6.0, pill.center().y - g.size().y * 0.5), g, col);
                            x += w + 5.0;
                        }
                        // 错误列表
                        if !d.errors.is_empty() {
                            ui.add_space(8.0);
                            for err in &d.errors {
                                let g = ui.painter().layout(
                                    err.clone(),
                                    FontId::proportional(11.0),
                                    pal.danger,
                                    (DRAWER_W - 52.0).max(120.0),
                                );
                                let h = g.size().y + 14.0;
                                let (rr, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, h), Sense::hover());
                                ui.painter().rect_filled(rr, CornerRadius::same(8), pal.danger_soft);
                                ui.painter().galley(pos2(rr.left() + 10.0, rr.top() + 7.0), g, pal.danger);
                                ui.add_space(4.0);
                            }
                        }
                    } else {
                        ui.add_space(12.0);
                        let (r, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 58.0), Sense::hover());
                        toast_pill(ui.painter(), r, pal, "还没有同步记录，点击「立即同步」开始");
                        ui.add_space(10.0);
                    }
                    if let Some(d) = &detail {
                        ui.add_space(12.0);
                        section_title(ui, pal, &format!("本次同步文件（{}）", d.files.len()));
                        if d.files.is_empty() {
                            let (r, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 42.0), Sense::hover());
                            toast_pill(ui.painter(), r, pal, "本次没有文件变更，云端与本地已是最新");
                        } else {
                            for f in &d.files {
                                let (rect, resp) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 42.0), Sense::click());
                                let p = ui.painter().clone();
                                if resp.hovered() {
                                    p.rect_filled(rect, CornerRadius::same(8), pal.row_hover);
                                }
                                let ir = Rect::from_center_size(pos2(rect.left() + 13.0, rect.center().y), vec2(24.0, 24.0));
                                paint_drive_file_icon(&p, ir, pal, false, &f.name);
                                let tx = rect.left() + 31.0;
                                let max_w = (rect.width() - 31.0 - 72.0).max(60.0);
                                let ng = ellipsis_galley(ui, &f.name, 12.0, pal.text, max_w);
                                p.galley(pos2(tx, rect.center().y - 12.0), ng, pal.text);
                                let dir = f
                                    .rel_path
                                    .rsplit_once('/')
                                    .map(|(p, _)| p.to_string())
                                    .filter(|p| !p.is_empty())
                                    .unwrap_or_else(|| "根目录".to_string());
                                let mg = ellipsis_galley(ui, &format!("所在目录：{dir}"), 10.5, pal.muted, max_w);
                                p.galley(pos2(tx, rect.center().y + 3.0), mg, pal.muted);
                                let (label, col) = action_badge(f.action);
                                let g = p.layout_no_wrap(label.to_string(), FontId::proportional(10.5), col);
                                let bw = g.size().x + 14.0;
                                let pill = Rect::from_min_size(pos2(rect.right() - bw, rect.center().y - 9.0), vec2(bw, 18.0));
                                p.rect_filled(pill, CornerRadius::same(9), alpha(col, if pal.dark() { 46 } else { 24 }));
                                p.galley(pos2(pill.left() + 7.0, pill.center().y - g.size().y * 0.5), g, col);
                                if resp.secondary_clicked() || resp.clicked() {
                                    // 在同步详情里点击文件：进入它所在目录并定位（如果是 Markdown 则打开）
                                    state.open_file(&f.file_id);
                                    state.sync_detail_open = false;
                                }
                            }
                        }
                    }
                    // 时间线
                    ui.add_space(12.0);
                    section_title(ui, pal, "同步时间线");
                    let entries: Vec<(i64, &str, String, Color32)> = if let Some(d) = &detail {
                        let mut v: Vec<(i64, &str, String, Color32)> = Vec::new();
                        if !d.errors.is_empty() {
                            v.push((d.at_ms, "同步出现错误", format!("{} 项错误，可在同步设置中重试", d.errors.len()), pal.danger));
                        }
                        if !d.conflicts.is_empty() {
                            v.push((d.at_ms, "生成冲突副本", format!("{} 个文件保留了冲突副本", d.conflicts.len()), pal.amber));
                        }
                        if !d.files.is_empty() {
                            let up = d.files.iter().filter(|f| matches!(f.action, markd_core_cloud::sync::SyncFileAction::Upload)).count();
                            let down = d.files.iter().filter(|f| matches!(f.action, markd_core_cloud::sync::SyncFileAction::Download)).count();
                            v.push((d.at_ms, "处理变更文件", format!("上传 {up} 个 · 下载 {down} 个 · 共 {}", d.files.len()), pal.primary));
                        }
                        v.push((d.at_ms, "同步完成", format!("上传 {} 个，应用 {} 条变更", d.uploaded, d.applied), pal.success));
                        v
                    } else {
                        vec![
                            (0, "等待首次同步", "连接主云盘后，这里会记录每次同步的文件变更".to_string(), pal.muted),
                        ]
                    };
                    for (i, (at, title, desc, col)) in entries.iter().enumerate() {
                        let (rect, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 42.0), Sense::hover());
                        let p = ui.painter().clone();
                        let dot = pos2(rect.left() + 8.0, rect.top() + 12.0);
                        if i + 1 < entries.len() {
                            p.line_segment([dot, pos2(dot.x, rect.bottom() + 2.0)], Stroke::new(1.5, pal.border));
                        }
                        p.circle_filled(dot, 4.5, alpha(*col, 40));
                        p.circle_filled(dot, 2.5, *col);
                        let tx = rect.left() + 22.0;
                        paint_dtext(&p, pos2(tx, rect.top() + 11.0), Align2::LEFT_CENTER, title, 12.0, pal.text, true);
                        if *at > 0 {
                            paint_dtext(&p, pos2(rect.right(), rect.top() + 11.0), Align2::RIGHT_CENTER, &time_short(*at), 10.5, pal.muted, false);
                        }
                        let dg = ellipsis_galley(ui, desc, 11.0, pal.muted, rect.width() - 22.0);
                        p.galley(pos2(tx, rect.top() + 23.0), dg, pal.muted);
                    }
                    ui.add_space(10.0);
                });
        },
        footer,
    );
    if sync_clicked.get() {
        state.sync_now();
    }
    closed
}

fn time_short(ms: i64) -> String {
    use chrono::{Local, TimeZone};
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| t.format("%H:%M").to_string())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// 传输队列
// ---------------------------------------------------------------------------

fn draw_transfer_queue(ctx: &egui::Context, pal: &DrivePal, state: &mut CloudUiState) -> bool {
    let count = state.transfers.len();
    let subtitle = format!("{count} 个任务");
    let clear_clicked = std::rc::Rc::new(std::cell::Cell::new(false));
    let clear_ref = clear_clicked.clone();
    let footer = Some(move |ui: &mut Ui| -> bool {
        if drive_button(ui, pal, "完成", None, DBtnKind::Primary, Some(78.0)).clicked() {
            return true;
        }
        let resp = drive_button(ui, pal, "清除已完成", None, DBtnKind::Default, Some(96.0));
        if resp.clicked() {
            clear_ref.set(true);
        }
        false
    });
    let closed = drawer_shell(
        ctx,
        pal,
        DrawerKind::Queue,
        "传输队列",
        &subtitle,
        480.0,
        |ui, body_h| {
            egui::ScrollArea::vertical()
                .id_salt("cloud_transfer_drawer_body")
                .auto_shrink([false, false])
                .max_height(body_h)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    if state.transfers.is_empty() {
                        let (rect, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, body_h.max(180.0)), Sense::hover());
                        let p = ui.painter().clone();
                        let cy = rect.top() + 64.0;
                        let cx = rect.center().x;
                        let ir = Rect::from_center_size(pos2(cx, cy), vec2(46.0, 46.0));
                        p.rect_filled(ir, CornerRadius::same(13), pal.surface_3);
                        paint_dicon(&p, ir.shrink(11.0), DIcon::Queue, pal.muted, 1.8);
                        paint_dtext(&p, pos2(cx, cy + 44.0), Align2::CENTER_CENTER, "暂无传输任务", 12.5, pal.secondary, true);
                        paint_dtext(&p, pos2(cx, cy + 64.0), Align2::CENTER_CENTER, "上传的文件会显示在这里", 11.0, pal.muted, false);
                        return;
                    }
                    ui.add_space(11.0);
                    section_title(ui, pal, "上传进度");
                    let now_t = ui.input(|i| i.time) as f32;
                    let tasks = state.transfers.clone();
                    for t in &tasks {
                        let (rect, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 58.0), Sense::hover());
                        let p = ui.painter().clone();
                        let (label, pct_text, pct_col, frac, kind_done, kind_failed) = match t.state {
                            TransferTaskState::Done => ("已完成", format!("{}%", 100), pal.success, Some(1.0), true, false),
                            TransferTaskState::Failed => ("失败", "失败".to_string(), pal.danger, Some(1.0), false, true),
                            TransferTaskState::Queued => ("等待中", "等待中".to_string(), pal.muted, Some(0.0), false, false),
                            TransferTaskState::Canceled => ("已取消", "已取消".to_string(), pal.muted, Some(0.0), false, false),
                            TransferTaskState::Running => {
                                if let Some((done, total)) = t.progress {
                                    let f = if total > 0 { (done as f32 / total as f32).clamp(0.0, 1.0) } else { 0.0 };
                                    ("上传中", format!("{}%", (f * 100.0).round() as i32), pal.primary, Some(f), false, false)
                                } else {
                                    ("上传中", format!("{}%", 48), pal.primary, None, false, false)
                                }
                            }
                        };
                        let _ = label;
                        let max_name_w = rect.width() - 62.0;
                        let ng = ellipsis_galley(ui, &t.title, 12.5, pal.text, max_name_w);
                        p.galley(pos2(rect.left(), rect.top() + 10.0), ng, pal.text);
                        p.text(
                            pos2(rect.right(), rect.top() + 12.0),
                            Align2::RIGHT_CENTER,
                            pct_text,
                            FontId::proportional(11.0),
                            pct_col,
                        );
                        let meta = if t.detail.is_empty() {
                            t.kind.clone()
                        } else {
                            format!("{} · {}", t.kind, t.detail)
                        };
                        let mg = ellipsis_galley(ui, &meta, 10.5, pal.muted, rect.width());
                        p.galley(pos2(rect.left(), rect.top() + 26.0), mg, pal.muted);
                        // 进度条轨道
                        let bar = Rect::from_min_size(pos2(rect.left(), rect.top() + 43.0), vec2(rect.width(), 4.0));
                        p.rect_filled(bar, CornerRadius::same(2), if pal.dark() { pal.surface_3 } else { Color32::from_rgb(235, 239, 248) });
                        match frac {
                            Some(f) if f > 0.0 => {
                                let fill = Rect::from_min_size(bar.min, vec2((bar.width() * f).max(3.0), bar.height()));
                                if kind_done {
                                    p.rect_filled(fill, CornerRadius::same(2), pal.success);
                                } else if kind_failed {
                                    p.rect_filled(fill, CornerRadius::same(2), pal.danger);
                                } else {
                                    gradient_round_rect(&p, fill, 2.0, pal.primary, pal.violet, true);
                                }
                            }
                            Some(_) => {}
                            None => {
                                // 不确定进度：沿轨道滑动的小段渐变条
                                let seg_w = (bar.width() * 0.36).max(28.0);
                                let span = (bar.width() - seg_w).max(0.0);
                                let phase = (now_t * 0.85) % 1.0;
                                let sx = if phase < 0.5 { phase * 2.0 } else { (1.0 - phase) * 2.0 };
                                let seg = Rect::from_min_size(
                                    pos2(bar.left() + span * sx, bar.top()),
                                    vec2(seg_w, bar.height()),
                                );
                                gradient_round_rect(&p, seg, 2.0, pal.primary, pal.violet, true);
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                    ui.add_space(8.0);
                });
        },
        footer,
    );
    if clear_clicked.get() {
        state.clear_finished_transfers();
    }
    closed
}

// ---------------------------------------------------------------------------
// 容量详情
// ---------------------------------------------------------------------------

fn fmt_quota(bytes: u64) -> String {
    let gb = 1024.0 * 1024.0 * 1024.0;
    if bytes as f64 >= gb {
        format!("{:.2} GB", bytes as f64 / gb)
    } else {
        human_size(bytes)
    }
}

fn draw_capacity(ctx: &egui::Context, pal: &DrivePal, state: &mut CloudUiState) -> bool {
    let provider = state.active_name();
    let subtitle = format!("主云盘 · {provider}");
    let quota = state.quota.clone();
    // 汇总文件大小（优先 all_files 去重，否则当前目录）
    let all: Vec<CloudFileMeta> = if state.all_files.is_empty() {
        state.files.clone()
    } else {
        state.all_files.clone()
    };
    let active_bytes: u64 = all.iter().filter(|f| !f.is_dir() && !f.deleted).map(|f| f.size).sum();
    let trash_bytes: u64 = state.trash_entries.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
    let used = quota.as_ref().map(|q| q.bytes_used).unwrap_or(active_bytes);
    let cap = quota.as_ref().and_then(|q| q.quota_bytes).filter(|v| *v > 0);
    let (pct, remain_text, num_right) = match cap {
        Some(c) => {
            let p = (used as f64 / c as f64 * 100.0).clamp(0.0, 100.0);
            (
                p,
                format!("已使用 {:.2}% · 剩余 {}", p, fmt_quota(c.saturating_sub(used))),
                format!("/ {}", fmt_quota(c)),
            )
        }
        None => (0.0, "未设置容量上限".to_string(), String::new()),
    };
    let mut top_files: Vec<&CloudFileMeta> = all.iter().filter(|f| !f.is_dir() && !f.deleted).collect();
    top_files.sort_by(|a, b| b.size.cmp(&a.size));
    top_files.truncate(5);
    let top_refs: Vec<(String, u64)> = top_files.iter().map(|f| (f.name.clone(), f.size)).collect();
    let has_trash = trash_bytes > 0;
    let trash_size_text = fmt_quota(trash_bytes);
    let empty_trash = std::rc::Rc::new(std::cell::Cell::new(false));
    let empty_ref = empty_trash.clone();
    let footer = Some(move |ui: &mut Ui| -> bool {
        if drive_button(ui, pal, "关闭", None, DBtnKind::Primary, Some(78.0)).clicked() {
            return true;
        }
        if has_trash {
            let label = "清空回收站";
            if drive_button(ui, pal, label, Some(DIcon::Delete), DBtnKind::SmDanger, Some(112.0)).clicked() {
                empty_ref.set(true);
            }
        }
        false
    });
    let closed = drawer_shell(
        ctx,
        pal,
        DrawerKind::Capacity,
        "容量详情",
        &subtitle,
        460.0,
        |ui, body_h| {
            egui::ScrollArea::vertical()
                .id_salt("cloud_capacity_drawer_body")
                .auto_shrink([false, false])
                .max_height(body_h)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    // 渐变概览卡
                    ui.add_space(10.0);
                    let (r, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 86.0), Sense::hover());
                    let p = ui.painter().clone();
                    let (g0, g1, bd) = if pal.dark() {
                        (Color32::from_rgb(34, 36, 78), Color32::from_rgb(46, 34, 76), Color32::from_rgb(66, 62, 116))
                    } else {
                        (Color32::from_rgb(244, 246, 255), Color32::from_rgb(248, 244, 255), Color32::from_rgb(230, 234, 244))
                    };
                    gradient_round_rect(&p, r, 11.0, g0, g1, true);
                    p.rect_stroke(r, CornerRadius::same(11), Stroke::new(1.0, bd), StrokeKind::Inside);
                    // 大号已用容量 + / 上限
                    let ng = p.layout_no_wrap(fmt_quota(used), FontId::proportional(21.0), pal.text);
                    p.galley(pos2(r.left() + 14.0, r.top() + 13.0), ng.clone(), pal.text);
                    if !num_right.is_empty() {
                        p.text(
                            pos2(r.left() + 14.0 + ng.size().x + 6.0, r.top() + 26.0),
                            Align2::LEFT_CENTER,
                            num_right,
                            FontId::proportional(12.0),
                            pal.muted,
                        );
                    }
                    paint_dtext(&p, pos2(r.left() + 14.0, r.top() + 44.0), Align2::LEFT_CENTER, &remain_text, 11.0, pal.muted, false);
                    let bar = Rect::from_min_size(pos2(r.left() + 14.0, r.bottom() - 21.0), vec2(r.width() - 28.0, 7.0));
                    p.rect_filled(bar, CornerRadius::same(4), if pal.dark() { Color32::from_rgba_unmultiplied(255, 255, 255, 22) } else { Color32::from_rgb(227, 232, 246) });
                    let fill_w = (bar.width() * (pct as f32 / 100.0)).max(if used > 0 { 4.0 } else { 0.0 });
                    if fill_w > 0.0 {
                        let fill = Rect::from_min_size(bar.min, vec2(fill_w, bar.height()));
                        gradient_round_rect(&p, fill, 4.0, Color32::from_rgb(74, 107, 255), Color32::from_rgb(143, 70, 241), true);
                    }
                    ui.add_space(14.0);
                    section_title(ui, pal, "容量构成");
                    let other = used.saturating_sub(active_bytes);
                    let rows = [
                        ("当前云盘文件", active_bytes, Color32::from_rgb(118, 87, 245)),
                        ("其他云端数据", other, Color32::from_rgb(61, 96, 255)),
                    ];
                    for (label, bytes, col) in rows {
                        let (rr, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 32.0), Sense::hover());
                        let p = ui.painter().clone();
                        p.line_segment([rr.left_bottom(), rr.right_bottom()], Stroke::new(1.0, pal.row_line));
                        let sw = Rect::from_center_size(pos2(rr.left() + 4.0, rr.center().y), vec2(8.0, 8.0));
                        p.rect_filled(sw, CornerRadius::same(2), col);
                        paint_dtext(&p, pos2(rr.left() + 16.0, rr.center().y), Align2::LEFT_CENTER, label, 12.0, pal.secondary, false);
                        paint_dtext(&p, pos2(rr.right(), rr.center().y), Align2::RIGHT_CENTER, &fmt_quota(bytes), 12.0, pal.text, true);
                    }
                    if has_trash {
                        ui.add_space(8.0);
                        let (nr, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 20.0), Sense::hover());
                        let p = ui.painter().clone();
                        p.circle_filled(pos2(nr.left() + 4.0, nr.center().y), 3.0, pal.danger);
                        let msg = format!("回收站另有 {trash_size_text} 待清理（暂不计入已用容量）");
                        let g = ellipsis_galley(ui, &msg, 11.0, pal.muted, nr.width() - 16.0);
                        p.galley(pos2(nr.left() + 12.0, nr.center().y - g.size().y * 0.5), g, pal.muted);
                    }
                    ui.add_space(16.0);
                    section_title(ui, pal, "占用最大的文件");
                    if top_refs.is_empty() {
                        let (e, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 36.0), Sense::hover());
                        toast_pill(ui.painter(), e, pal, "暂无文件占用记录");
                    } else {
                        let max_size = top_refs.first().map(|(_, s)| *s).unwrap_or(1).max(1);
                        for (name, size) in &top_refs {
                            let (rr, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 42.0), Sense::hover());
                            let p = ui.painter().clone();
                            let ng = ellipsis_galley(ui, name, 11.5, pal.secondary, rr.width() - 58.0);
                            p.galley(pos2(rr.left(), rr.top() + 9.0 - ng.size().y * 0.5), ng, pal.secondary);
                            paint_dtext(&p, pos2(rr.right(), rr.top() + 9.0), Align2::RIGHT_CENTER, &human_size(*size), 11.0, pal.muted, true);
                            let bar = Rect::from_min_size(pos2(rr.left(), rr.top() + 24.0), vec2(rr.width(), 4.0));
                            p.rect_filled(bar, CornerRadius::same(2), pal.surface_3);
                            let w = (bar.width() * (*size as f32 / max_size as f32)).max(bar.width() * 0.04);
                            gradient_round_rect(&p, Rect::from_min_size(bar.min, vec2(w, 4.0)), 2.0, Color32::from_rgb(143, 70, 241), Color32::from_rgb(74, 107, 255), true);
                        }
                    }
                    ui.add_space(8.0);
                });
        },
        footer,
    );
    if empty_trash.get() {
        // 危险操作：跳转到回收站并要求二次确认
        state.set_cloud_scope(CloudScope::Trash);
        state.trash_confirm_empty = true;
        return true;
    }
    closed
}

// ---------------------------------------------------------------------------
// 历史版本
// ---------------------------------------------------------------------------

fn draw_history(ctx: &egui::Context, pal: &DrivePal, state: &mut CloudUiState) -> bool {
    let Some(dlg) = state.history_dialog.clone() else {
        return true;
    };
    let subtitle = dlg.name.clone();
    let versions = dlg.versions.clone();
    let has_compare = versions.len() >= 2;
    let preview_req = std::rc::Rc::new(std::cell::Cell::new(None::<i64>));
    let preview_ref = preview_req.clone();
    let compare_clicked = std::rc::Rc::new(std::cell::Cell::new(false));
    let compare_ref = compare_clicked.clone();
    let footer = Some(move |ui: &mut Ui| -> bool {
        if drive_button(ui, pal, "关闭", None, DBtnKind::Primary, Some(78.0)).clicked() {
            return true;
        }
        if has_compare {
            if drive_button(ui, pal, "对比最近两个版本", None, DBtnKind::Default, None).clicked() {
                compare_ref.set(true);
            }
        }
        false
    });
    let closed = drawer_shell(
        ctx,
        pal,
        DrawerKind::History,
        "历史版本",
        &subtitle,
        460.0,
        |ui, body_h| {
            egui::ScrollArea::vertical()
                .id_salt("cloud_history_drawer_body")
                .auto_shrink([false, false])
                .max_height(body_h)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ui.add_space(10.0);
                    if dlg.loading {
                        let (r, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 54.0), Sense::hover());
                        toast_pill(ui.painter(), r, pal, "正在读取历史版本…");
                        return;
                    }
                    if let Some(err) = &dlg.error {
                        let (r, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 56.0), Sense::hover());
                        let p = ui.painter().clone();
                        p.rect_filled(r, CornerRadius::same(9), pal.danger_soft);
                        let g = p.layout(err.clone(), FontId::proportional(11.5), pal.danger, r.width() - 20.0);
                        p.galley(pos2(r.left() + 10.0, r.top() + 9.0), g, pal.danger);
                        return;
                    }
                    if versions.is_empty() {
                        let (r, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 44.0), Sense::hover());
                        toast_pill(ui.painter(), r, pal, "这个文件还没有历史版本");
                        return;
                    }
                    let max_rev = versions.iter().map(|v| v.rev).max().unwrap_or(0);
                    section_title(ui, pal, &format!("共 {} 个版本", versions.len()));
                    for v in &versions {
                        let (card, _) = ui.allocate_exact_size(vec2(DRAWER_W - 28.0, 58.0), Sense::hover());
                        let c = card.shrink2(vec2(0.0, 4.0));
                        let p = ui.painter().clone();
                        p.rect_filled(c, CornerRadius::same(9), pal.surface);
                        p.rect_stroke(c, CornerRadius::same(9), Stroke::new(1.0, pal.border), StrokeKind::Inside);
                        let tag = if v.rev == max_rev { "当前版本" } else { "历史版本" };
                        let title = format!("r{} · {}", v.rev, tag);
                        paint_dtext(&p, pos2(c.left() + 10.0, c.top() + 18.0), Align2::LEFT_CENTER, &title, 12.0, pal.text, true);
                        let time = chrono::DateTime::from_timestamp_millis(v.updated_at_ms)
                            .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
                            .unwrap_or_else(|| "—".to_string());
                        paint_dtext(&p, pos2(c.left() + 10.0, c.bottom() - 15.0), Align2::LEFT_CENTER, &format!("{time} · {}", human_size(v.size)), 11.0, pal.muted, false);
                        let view_rect = Rect::from_center_size(pos2(c.right() - 10.0 - 24.0, c.center().y), vec2(48.0, 26.0));
                        let vr = ui
                            .interact(view_rect, ui.scope_id().with(("cloud_ver_view", v.rev)), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("查看该版本内容");
                        let bg = if vr.hovered() { pal.surface_3 } else { pal.surface };
                        p.rect_filled(view_rect, CornerRadius::same(7), bg);
                        p.rect_stroke(view_rect, CornerRadius::same(7), Stroke::new(1.0, if vr.hovered() { pal.border_strong } else { pal.border }), StrokeKind::Inside);
                        paint_dtext(&p, view_rect.center(), Align2::CENTER_CENTER, "查看", 11.5, pal.secondary, false);
                        if vr.clicked() {
                            preview_ref.set(Some(v.rev));
                        }
                        if v.rev == max_rev {
                            // 当前版本标记仅在悬停标题提示里体现，不额外占位
                        }
                    }
                    ui.add_space(10.0);
                });
        },
        footer,
    );
    if let Some(rev) = preview_req.get() {
        state.preview_title = Some(format!("{} · 历史版本 r{rev}", dlg.name));
        state.read_version(&dlg.file_id, rev);
        return true;
    }
    if compare_clicked.get() {
        let mut revs: Vec<i64> = versions.iter().map(|v| v.rev).collect();
        revs.sort_unstable();
        if revs.len() >= 2 {
            state.compare_versions(&dlg.file_id, revs[revs.len() - 2], revs[revs.len() - 1]);
        }
        return true;
    }
    closed
}
