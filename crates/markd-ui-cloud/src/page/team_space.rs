//! 首页侧栏「位置 → 团队空间」独立页面。
//!
//! 原先混在云盘「分享与团队空间」弹窗里的团队空间能力（空间列表、新建 / 加入、
//! 成员与角色、邀请链接、空间文件浏览）全部迁移到这里，复用 `CloudUiState`
//! 的 `share_space` 状态与 `share_space_call` 后台请求通道。

use super::share_space::{fmt_ms, jopt, jstr, now_millis_local, role_label, short_id};
use crate::state::ShareSpaceUi;
use super::style::*;
use super::*;

/// 团队空间整页入口。
pub fn team_space_page(
    ui: &mut Ui,
    theme: &Theme,
    state: &mut CloudUiState,
) -> Vec<CloudPageAction> {
    let mut actions = Vec::new();
    let pal = DrivePal::new(theme);
    let page_w = ui.available_width().max(320.0);
    let page_h = ui.available_height().max(200.0);
    ui.set_width(page_w);

    // 页面底色 + 顶部两团极淡的紫 / 蓝光晕（与云盘主界面一致）。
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

    // 未登录：引导登录 Markd 账号（团队空间依赖官方云盘账号）。
    if state.official.is_none() {
        ui.vertical(|ui| {
            ui.add_space(top_pad + 26.0);
            ui.horizontal(|ui| {
                ui.add_space(left_pad);
                app_card(&pal).show(ui, |ui| {
                    ui.set_width(app_w);
                    ui.set_min_height(300.0);
                    ui.vertical_centered(|ui| {
                        ui.add_space(42.0);
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(54.0, 54.0), Sense::hover());
                        let tile = Rect::from_center_size(icon_rect.center(), vec2(54.0, 54.0));
                        ui.painter()
                            .rect_filled(tile, CornerRadius::same(16), pal.primary_soft);
                        paint_team_glyph(ui.painter(), tile.shrink(15.0), pal.primary);
                        ui.add_space(16.0);
                        ui.label(
                            RichText::new("登录 Markd 账号后使用团队空间")
                                .size(16.5)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "登录后可以创建或加入团队空间，邀请成员协作并浏览空间文件。",
                            )
                            .size(12.0)
                            .color(pal.muted),
                        );
                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            let total_w = 240.0;
                            ui.add_space(((ui.available_width() - total_w) * 0.5).max(0.0));
                            if drive_button(
                                ui,
                                &pal,
                                "立即登录 / 注册",
                                Some(DIcon::Upload),
                                DBtnKind::Primary,
                                None,
                            )
                            .clicked()
                            {
                                actions.push(CloudPageAction::LoginOfficial);
                            }
                            if drive_button(
                                ui,
                                &pal,
                                "管理云盘",
                                Some(DIcon::Settings),
                                DBtnKind::Default,
                                None,
                            )
                            .clicked()
                            {
                                actions.push(CloudPageAction::ManageProviders);
                            }
                        });
                    });
                });
            });
            ui.add_space(bottom_pad);
        });
        return actions;
    }

    state.ensure_team_space_loaded();

    let inner_pad = if app_w < 720.0 { 10.0 } else { 14.0 };
    ui.vertical(|ui| {
        ui.add_space(top_pad);
        ui.horizontal_top(|ui| {
            ui.add_space(left_pad);
            app_card(&pal).show(ui, |ui| {
                ui.set_width(app_w);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.vertical(|ui| {
                    ui.set_width(app_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                    team_topbar(ui, &pal, state, app_w, inner_pad, 64.0);
                    team_banner(ui, &pal, state, app_w, inner_pad);

                    let body_w = app_w - inner_pad * 2.0;
                    let body_h = (ui.available_height() - 10.0).max(160.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(inner_pad);
                        ui.allocate_ui_with_layout(
                            vec2(body_w, body_h),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(body_w);
                                let gap = 10.0;
                                if body_w >= 640.0 {
                                    let left_w = 272.0;
                                    let right_w = (body_w - left_w - gap).max(240.0);
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                        team_left_panel(ui, &pal, state, left_w, body_h);
                                        ui.add_space(gap);
                                        team_right_panel(ui, &pal, state, right_w, body_h);
                                    });
                                } else {
                                    let left_h = (body_h * 0.38).clamp(170.0, 260.0);
                                    let right_h = (body_h - left_h - gap).max(140.0);
                                    team_left_panel(ui, &pal, state, body_w, left_h);
                                    ui.add_space(gap);
                                    team_right_panel(ui, &pal, state, body_w, right_h);
                                }
                            },
                        );
                    });
                    ui.add_space(10.0);
                });
            });
        });
        ui.add_space(bottom_pad);
    });

    actions
}

fn app_card(pal: &DrivePal) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(18)
        .inner_margin(Margin::same(0))
        .shadow(egui::Shadow {
            offset: [0, 12],
            blur: 34,
            spread: 0,
            color: if pal.dark() {
                Color32::from_rgba_unmultiplied(0, 0, 0, 90)
            } else {
                Color32::from_rgba_unmultiplied(31, 48, 96, 22)
            },
        })
}

fn panel_card(pal: &DrivePal, fill: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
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
        })
}

fn paint_team_glyph(painter: &egui::Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let st_w = (s * 0.075).max(1.0);
    // 后位的人：小一号、偏右上。
    let back_head = pos2(c.x + s * 0.19, c.y - s * 0.12);
    painter.circle_stroke(back_head, s * 0.13, Stroke::new(st_w * 0.9, color));
    paint_arc(
        painter,
        pos2(back_head.x, c.y + s * 0.31),
        s * 0.21,
        std::f32::consts::PI * 1.12,
        std::f32::consts::PI * 1.88,
        Stroke::new(st_w * 0.9, color),
    );
    // 前位的人：大一号、偏左下。
    let front_head = pos2(c.x - s * 0.10, c.y - s * 0.15);
    painter.circle_stroke(front_head, s * 0.17, Stroke::new(st_w, color));
    paint_arc(
        painter,
        pos2(front_head.x, c.y + s * 0.33),
        s * 0.30,
        std::f32::consts::PI * 1.08,
        std::f32::consts::PI * 1.92,
        Stroke::new(st_w, color),
    );
}

fn paint_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    a0: f32,
    a1: f32,
    stroke: Stroke,
) {
    let mut pts = Vec::with_capacity(17);
    for i in 0..=16 {
        let a = a0 + (a1 - a0) * i as f32 / 16.0;
        pts.push(pos2(center.x + a.cos() * radius, center.y + a.sin() * radius));
    }
    painter.add(egui::Shape::line(pts, stroke));
}

fn team_topbar(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    app_w: f32,
    pad_x: f32,
    height: f32,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(app_w, height), Sense::hover());
    paint_topbar_band(ui.painter(), rect, 18.0, pal);
    ui.painter()
        .line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, pal.border));
    let painter = ui.painter().clone();

    let logo = Rect::from_min_size(
        pos2(rect.left() + pad_x, rect.top() + (height - 38.0) * 0.5),
        vec2(38.0, 38.0),
    );
    gradient_round_rect(
        &painter,
        logo,
        11.0,
        Color32::from_rgb(108, 92, 255),
        Color32::from_rgb(72, 56, 224),
        true,
    );
    paint_team_glyph(&painter, logo.shrink(9.5), Color32::WHITE);

    let title = "团队空间";
    paint_dtext(
        &painter,
        pos2(logo.right() + 11.0, logo.center().y - 8.0),
        Align2::LEFT_CENTER,
        title,
        15.0,
        pal.text,
        true,
    );
    paint_dtext(
        &painter,
        pos2(logo.right() + 11.0, logo.center().y + 10.0),
        Align2::LEFT_CENTER,
        "创建或加入团队空间，与成员协作共享文件",
        11.5,
        pal.muted,
        false,
    );

    let right = Rect::from_min_max(
        pos2(rect.right() - pad_x - 150.0, rect.top()),
        pos2(rect.right() - pad_x, rect.bottom()),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(right)
            .layout(Layout::right_to_left(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 8.0;
    if drive_button(
        &mut child,
        pal,
        "刷新",
        Some(DIcon::Refresh),
        DBtnKind::SmOutline,
        None,
    )
    .clicked()
    {
        state.refresh_team_space();
    }
    if state.share_space.loading {
        child.add(egui::Spinner::new().size(13.0).color(pal.primary));
    }
}

fn team_banner(ui: &mut Ui, pal: &DrivePal, state: &mut CloudUiState, app_w: f32, pad_x: f32) {
    let error = state.share_space.error.clone();
    let notice = state.share_space.notice.clone();
    if error.is_none() && notice.is_none() {
        return;
    }
    let mut dismiss_error = false;
    let mut dismiss_notice = false;
    egui::Frame::new()
        .inner_margin(Margin {
            left: pad_x as i8,
            right: pad_x as i8,
            top: 8,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.set_width(app_w);
            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
            if let Some(e) = error {
                let mut closed = false;
                egui::Frame::new()
                    .fill(pal.danger_soft)
                    .stroke(Stroke::new(1.0, alpha(pal.danger, 70)))
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(app_w - pad_x * 2.0 - 24.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Label::new(RichText::new(e).size(11.5).color(pal.danger))
                                    .wrap(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if drive_button(
                                    ui,
                                    pal,
                                    "关闭",
                                    None,
                                    DBtnKind::Sm,
                                    Some(44.0),
                                )
                                .clicked()
                                {
                                    closed = true;
                                }
                            });
                        });
                    });
                if closed {
                    dismiss_error = true;
                }
            }
            if let Some(n) = notice {
                let mut closed = false;
                egui::Frame::new()
                    .fill(pal.primary_soft)
                    .stroke(Stroke::new(1.0, alpha(pal.primary, 60)))
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(app_w - pad_x * 2.0 - 24.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Label::new(RichText::new(n).size(11.5).color(pal.primary))
                                    .wrap(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if drive_button(
                                    ui,
                                    pal,
                                    "关闭",
                                    None,
                                    DBtnKind::Sm,
                                    Some(44.0),
                                )
                                .clicked()
                                {
                                    closed = true;
                                }
                            });
                        });
                    });
                if closed {
                    dismiss_notice = true;
                }
            }
        });
    if dismiss_error {
        state.share_space.error = None;
    }
    if dismiss_notice {
        state.share_space.notice = None;
    }
}

fn team_input(
    ui: &mut Ui,
    pal: &DrivePal,
    value: &mut String,
    hint: &str,
    width: f32,
) -> Response {
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border_strong))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(9, 6))
        .show(ui, |ui| {
            ui.set_width((width - 20.0).max(40.0));
            ui.add(
                egui::TextEdit::singleline(value)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::same(0))
                    .font(FontId::proportional(12.0))
                    .text_color(pal.text)
                    .hint_text(RichText::new(hint).size(11.5).color(pal.muted))
                    .desired_width(f32::INFINITY)
                    .min_size(vec2((width - 20.0).max(40.0), 18.0)),
            )
        })
        .inner
}

fn role_color(role: &str, pal: &DrivePal) -> Color32 {
    match role {
        "owner" => pal.violet,
        "admin" => pal.primary,
        "editor" => pal.success,
        _ => pal.muted,
    }
}

fn left_panel_header(ui: &mut Ui, pal: &DrivePal, w: f32, count: usize, loading: bool) {
    let (head, _) = ui.allocate_exact_size(vec2(w, 42.0), Sense::hover());
    let p = ui.painter().clone();
    p.line_segment(
        [head.left_bottom(), head.right_bottom()],
        Stroke::new(1.0, pal.border),
    );
    p.text(
        pos2(head.left() + 14.0, head.center().y),
        Align2::LEFT_CENTER,
        "我的团队空间",
        FontId::proportional(12.5),
        pal.text,
    );
    let title_w = 82.0;
    p.text(
        pos2(head.left() + 14.0 + title_w + 4.0, head.center().y),
        Align2::LEFT_CENTER,
        &format!("共 {count} 个"),
        FontId::proportional(10.5),
        pal.muted,
    );
    if loading {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    pos2(head.right() - 34.0, head.top()),
                    pos2(head.right() - 10.0, head.bottom()),
                ))
                .layout(Layout::right_to_left(Align::Center)),
        );
        child.add(egui::Spinner::new().size(12.0).color(pal.primary));
    }
}

fn team_left_panel(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    width: f32,
    height: f32,
) {
    panel_card(pal, pal.surface_subtle).show(ui, |ui| {
        ui.set_width(width);
        ui.set_height(height);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let ss = state.share_space.clone();
        left_panel_header(ui, pal, width, ss.spaces.len(), ss.loading);

        egui::ScrollArea::vertical()
            .id_salt("cloud_team_left_scroll")
            .max_height((height - 43.0).max(60.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(width - 24.0);
                        ui.spacing_mut().item_spacing = vec2(0.0, 7.0);

                        if ss.spaces.is_empty() {
                            egui::Frame::new()
                                .fill(pal.surface)
                                .stroke(Stroke::new(1.0, pal.border))
                                .corner_radius(10)
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_width(width - 48.0);
                                    ui.label(
                                        RichText::new("还没有加入任何团队空间，可在下方创建或粘贴邀请链接加入。")
                                            .size(11.5)
                                            .color(pal.muted),
                                    );
                                });
                        } else {
                            let row_w = width - 24.0;
                            for sp in &ss.spaces {
                                let sid = jstr(sp, "space_id");
                                let name = jstr(sp, "name");
                                let role = jstr(sp, "role");
                                let active = ss.space_id.as_deref() == Some(sid.as_str());
                                if space_row(ui, pal, row_w, &name, &role, active).clicked() {
                                    let id = Some(sid.clone());
                                    if !active {
                                        state.select_space(id);
                                    }
                                }
                            }
                        }

                        ui.add_space(3.0);
                        section_divider(ui, pal, width - 24.0);
                        ui.add_space(3.0);

                        // ── 新建团队空间 ──
                        ui.label(
                            RichText::new("新建团队空间")
                                .size(12.0)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(3.0);
                        let mut name = ss.new_space_name.clone();
                        if team_input(ui, pal, &mut name, "空间名称", width - 24.0).changed() {
                            state.share_space.new_space_name = name;
                        }
                        let mut desc = ss.new_space_desc.clone();
                        if team_input(ui, pal, &mut desc, "简介（可选）", width - 24.0).changed() {
                            state.share_space.new_space_desc = desc;
                        }
                        if drive_button(ui, pal, "创建团队空间", Some(DIcon::Plus), DBtnKind::SmPrimary, None)
                            .clicked()
                        {
                            state.submit_space_create();
                        }

                        ui.add_space(4.0);
                        section_divider(ui, pal, width - 24.0);
                        ui.add_space(4.0);

                        // ── 加入团队空间 ──
                        ui.label(
                            RichText::new("加入团队空间")
                                .size(12.0)
                                .strong()
                                .color(pal.text),
                        );
                        ui.add_space(3.0);
                        let mut tok = ss.invite_token_input.clone();
                        if team_input(ui, pal, &mut tok, "粘贴邀请链接或令牌", width - 24.0)
                            .changed()
                        {
                            state.share_space.invite_token_input = tok;
                        }
                        if drive_button(ui, pal, "接受邀请", None, DBtnKind::SmOutline, None).clicked() {
                            state.submit_invite_accept();
                        }
                    });
            });
    });
}

fn section_divider(ui: &mut Ui, pal: &DrivePal, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, pal.border);
}

fn space_row(
    ui: &mut Ui,
    pal: &DrivePal,
    width: f32,
    name: &str,
    role: &str,
    active: bool,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter().clone();
    if active {
        p.rect_filled(rect, CornerRadius::same(9), pal.primary_soft);
        p.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0, alpha(pal.primary, 90)),
            StrokeKind::Inside,
        );
    } else if hovered {
        p.rect_filled(rect, CornerRadius::same(9), pal.surface_3);
    }
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(17.0, 17.0));
    paint_team_glyph(&p, icon_rect, if active { pal.primary } else { pal.secondary });
    let role_w = 42.0;
    let name_w = (width - 38.0 - role_w - 12.0).max(40.0);
    let color = if active { pal.primary } else { pal.text };
    let g = ellipsis_galley(ui, name, 12.5, color, name_w);
    p.galley(
        pos2(rect.left() + 36.0, rect.center().y - g.size().y * 0.5),
        g,
        color,
    );
    p.text(
        pos2(rect.right() - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        role_label(role),
        FontId::proportional(10.5),
        role_color(role, pal),
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn team_right_panel(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    width: f32,
    height: f32,
) {
    panel_card(pal, pal.surface).show(ui, |ui| {
        ui.set_width(width);
        ui.set_height(height);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let ss = state.share_space.clone();
        let Some(sid) = ss.space_id.clone() else {
            empty_detail(ui, pal, width, height, ss.spaces.is_empty());
            return;
        };
        let current = ss
            .spaces
            .iter()
            .find(|sp| jstr(sp, "space_id") == sid)
            .cloned();
        let name = current
            .as_ref()
            .map(|sp| jstr(sp, "name"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "团队空间".into());
        let role = current
            .as_ref()
            .map(|sp| jstr(sp, "role"))
            .unwrap_or_default();

        detail_header(ui, pal, state, width, &name, &role, &ss);

        egui::ScrollArea::vertical()
            .id_salt("cloud_team_right_scroll")
            .max_height((height - 65.0).max(80.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width(width - 28.0);
                        ui.spacing_mut().item_spacing = vec2(0.0, 10.0);
                        files_section(ui, pal, &ss, width - 28.0);
                        members_section(ui, pal, state, &ss, width - 28.0);
                        invites_section(ui, pal, state, &ss, width - 28.0);
                    });
            });
    });
}

fn empty_detail(ui: &mut Ui, pal: &DrivePal, width: f32, height: f32, no_spaces: bool) {
    ui.vertical_centered(|ui| {
        ui.add_space((height * 0.18).clamp(20.0, 90.0));
        let (icon_rect, _) = ui.allocate_exact_size(vec2(58.0, 58.0), Sense::hover());
        let tile = Rect::from_center_size(icon_rect.center(), vec2(58.0, 58.0));
        ui.painter()
            .rect_filled(tile, CornerRadius::same(16), pal.primary_soft);
        paint_team_glyph(ui.painter(), tile.shrink(15.0), pal.primary);
        ui.add_space(14.0);
        ui.label(
            RichText::new(if no_spaces {
                "还没有团队空间"
            } else {
                "选择一个团队空间"
            })
            .size(15.0)
            .strong()
            .color(pal.text),
        );
        ui.add_space(5.0);
        ui.label(
            RichText::new(if no_spaces {
                "在左侧「新建团队空间」，或粘贴邀请链接加入已有的团队空间。"
            } else {
                "从左侧选择已加入的团队空间，查看空间文件、成员与邀请链接。"
            })
            .size(12.0)
            .color(pal.muted),
        );
    });
    let _ = width;
}

fn detail_header(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    width: f32,
    name: &str,
    role: &str,
    ss: &ShareSpaceUi,
) {
    let (head, _) = ui.allocate_exact_size(vec2(width, 64.0), Sense::hover());
    let p = ui.painter().clone();
    p.line_segment(
        [head.left_bottom(), head.right_bottom()],
        Stroke::new(1.0, pal.border),
    );
    let title_x = head.left() + 16.0;
    let g = ellipsis_galley(ui, name, 15.0, pal.text, width - 230.0);
    p.galley(pos2(title_x, head.top() + 12.0), g.clone(), pal.text);
    let meta = format!(
        "空间 ID {} · 角色：{}",
        short_id(&ss.space_id.clone().unwrap_or_default()),
        role_label(role)
    );
    p.text(
        pos2(title_x, head.top() + 40.0),
        Align2::LEFT_CENTER,
        &meta,
        FontId::proportional(11.0),
        pal.muted,
    );

    let btn_rect = Rect::from_min_max(
        pos2(head.right() - 240.0, head.top() + 16.0),
        pos2(head.right() - 14.0, head.bottom() - 16.0),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(btn_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 8.0;
    let mut delete = false;
    let mut leave = false;
    if role == "owner" {
        if drive_button(&mut child, pal, "删除空间", Some(DIcon::Delete), DBtnKind::SmDanger, None)
            .clicked()
        {
            delete = true;
        }
    } else if drive_button(&mut child, pal, "退出空间", None, DBtnKind::SmOutline, None).clicked() {
        leave = true;
    }
    if drive_button(&mut child, pal, "刷新", Some(DIcon::Refresh), DBtnKind::SmOutline, None)
        .clicked()
    {
        state.refresh_team_space();
    }
    if delete {
        if let Some(sid) = ss.space_id.clone() {
            state.share_space_call("space_delete", serde_json::json!({"space_id": sid}));
        }
    }
    if leave {
        if let Some(sid) = ss.space_id.clone() {
            state.share_space_call("space_leave", serde_json::json!({"space_id": sid}));
        }
    }
}

fn section_frame(pal: &DrivePal) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.surface_subtle)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(11)
        .inner_margin(Margin::same(12))
}

fn files_section(ui: &mut Ui, pal: &DrivePal, ss: &ShareSpaceUi, width: f32) {
    section_frame(pal).show(ui, |ui| {
        ui.set_width(width - 24.0);
        ui.spacing_mut().item_spacing = vec2(0.0, 7.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("空间文件（{}）", ss.space_files.len()))
                    .size(12.5)
                    .strong()
                    .color(pal.text),
            );
            ui.label(RichText::new("只读浏览").size(10.5).color(pal.muted));
        });
        if ss.space_files.is_empty() {
            ui.label(
                RichText::new("空间里还没有文件")
                    .size(11.5)
                    .color(pal.muted),
            );
            return;
        }
        for f in &ss.space_files {
            let name = jstr(f, "name");
            let rel = jstr(f, "rel_path");
            let is_dir = jstr(f, "is_dir") == "true";
            let size = f.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
            let (row, row_resp) =
                ui.allocate_exact_size(vec2(width - 24.0, 34.0), Sense::hover());
            if !rel.is_empty() {
                row_resp.on_hover_text(&rel);
            }
            let p = ui.painter().clone();
            p.rect_filled(row, CornerRadius::same(8), pal.surface);
            p.rect_stroke(
                row,
                CornerRadius::same(8),
                Stroke::new(1.0, pal.border),
                StrokeKind::Inside,
            );
            let icon_rect = Rect::from_center_size(pos2(row.left() + 18.0, row.center().y), vec2(16.0, 16.0));
            if is_dir {
                paint_dicon(&p, icon_rect, DIcon::Folder, pal.primary, 1.8);
            } else {
                paint_file_glyph(&p, icon_rect, pal.muted);
            }
            let right_w = if is_dir { 42.0 } else { 66.0 };
            let text_w = (row.width() - 36.0 - right_w - 10.0).max(40.0);
            let ng = ellipsis_galley(ui, &name, 12.0, pal.text, text_w);
            p.galley(
                pos2(row.left() + 32.0, row.center().y - ng.size().y * 0.5),
                ng,
                pal.text,
            );
            if !is_dir {
                p.text(
                    pos2(row.right() - 10.0, row.center().y),
                    Align2::RIGHT_CENTER,
                    &human_size(size.max(0) as u64),
                    FontId::proportional(10.5),
                    pal.muted,
                );
            }
        }
    });
}

fn paint_file_glyph(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let body = Rect::from_min_size(pos2(c.x - 5.0, c.y - 6.5), vec2(10.0, 13.0));
    let st = Stroke::new(1.3, color);
    painter.rect_stroke(body, CornerRadius::same(2), st, StrokeKind::Inside);
    painter.line_segment(
        [pos2(body.left() + 2.5, body.top() + 5.0), pos2(body.right() - 2.5, body.top() + 5.0)],
        Stroke::new(1.1, color),
    );
    painter.line_segment(
        [pos2(body.left() + 2.5, body.top() + 8.0), pos2(body.right() - 3.5, body.top() + 8.0)],
        Stroke::new(1.1, color),
    );
}

fn members_section(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    ss: &ShareSpaceUi,
    width: f32,
) {
    let mut pending: Option<(&'static str, serde_json::Value)> = None;
    section_frame(pal).show(ui, |ui| {
        ui.set_width(width - 24.0);
        ui.spacing_mut().item_spacing = vec2(0.0, 7.0);
        ui.label(
            RichText::new(format!("成员（{}）", ss.members.len()))
                .size(12.5)
                .strong()
                .color(pal.text),
        );
        if ss.members.is_empty() {
            ui.label(RichText::new("暂无成员").size(11.5).color(pal.muted));
            return;
        }
        for m in &ss.members {
            let uid = m.get("user_id").and_then(|v| v.as_i64()).unwrap_or(0);
            let role = jstr(m, "role");
            let nickname = {
                let n = jstr(m, "nickname");
                if n.is_empty() { jstr(m, "username") } else { n }
            };
            let email = jstr(m, "email");
            let (row, _) = ui.allocate_exact_size(vec2(width - 24.0, 42.0), Sense::hover());
            let p = ui.painter().clone();
            p.rect_filled(row, CornerRadius::same(9), pal.surface);
            p.rect_stroke(
                row,
                CornerRadius::same(9),
                Stroke::new(1.0, pal.border),
                StrokeKind::Inside,
            );
            // 头像
            let avatar = Rect::from_center_size(pos2(row.left() + 21.0, row.center().y), vec2(26.0, 26.0));
            p.circle_filled(avatar.center(), 13.0, pal.primary_soft);
            let initial = nickname.chars().next().unwrap_or('?').to_string();
            p.text(
                avatar.center(),
                Align2::CENTER_CENTER,
                &initial,
                FontId::proportional(11.5),
                pal.primary,
            );
            let display = if email.is_empty() {
                format!("#{uid} {nickname}")
            } else {
                format!("#{uid} {nickname} · {email}")
            };
            let right_btn_w = 76.0 + 74.0;
            let text_w = (row.width() - 46.0 - right_btn_w - 70.0).max(40.0);
            let ng = ellipsis_galley(ui, &display, 12.0, pal.text, text_w);
            p.galley(
                pos2(row.left() + 42.0, row.center().y - ng.size().y * 0.5),
                ng,
                pal.text,
            );
            // 角色标签
            p.text(
                pos2(row.right() - right_btn_w - 12.0, row.center().y),
                Align2::RIGHT_CENTER,
                role_label(&role),
                FontId::proportional(10.5),
                role_color(&role, pal),
            );
            // 行内按钮区
            let btn_rect = Rect::from_min_max(
                pos2(row.right() - right_btn_w, row.top() + 6.0),
                pos2(row.right() - 8.0, row.bottom() - 6.0),
            );
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(btn_rect)
                    .layout(Layout::right_to_left(Align::Center)),
            );
            child.spacing_mut().item_spacing.x = 6.0;
            if role != "owner"
                && drive_button(&mut child, pal, "移除", None, DBtnKind::SmDanger, None).clicked()
            {
                pending = Some((
                    "space_member_remove",
                    serde_json::json!({"space_id": ss.space_id, "user_id": uid}),
                ));
            }
            let next = match role.as_str() {
                "viewer" => "editor",
                "editor" => "admin",
                "admin" => "viewer",
                _ => "",
            };
            if !next.is_empty() {
                let label = format!("改为{}", role_label(next));
                if drive_button(&mut child, pal, &label, None, DBtnKind::SmOutline, None).clicked() {
                    pending = Some((
                        "space_member_role",
                        serde_json::json!({"space_id": ss.space_id, "user_id": uid, "role": next}),
                    ));
                }
            }
        }
    });
    if let Some((op, params)) = pending {
        state.share_space_call(op, params);
    }
}

fn invites_section(
    ui: &mut Ui,
    pal: &DrivePal,
    state: &mut CloudUiState,
    ss: &ShareSpaceUi,
    width: f32,
) {
    let mut pending: Option<(&'static str, serde_json::Value)> = None;
    section_frame(pal).show(ui, |ui| {
        ui.set_width(width - 24.0);
        ui.spacing_mut().item_spacing = vec2(0.0, 7.0);
        ui.label(
            RichText::new("邀请链接")
                .size(12.5)
                .strong()
                .color(pal.text),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.label(RichText::new("角色").size(11.0).color(pal.muted));
            for r in ["viewer", "editor", "admin"] {
                let active = ss.invite_role.as_str() == r
                    || (ss.invite_role.is_empty() && r == "viewer");
                let kind = if active { DBtnKind::SmPrimary } else { DBtnKind::SmOutline };
                if drive_button(ui, pal, role_label(r), None, kind, None).clicked() {
                    state.share_space.invite_role = r.into();
                }
            }
            ui.label(RichText::new("次数上限").size(11.0).color(pal.muted));
            let mut maxu = ss.invite_max_uses.clone();
            if team_input(ui, pal, &mut maxu, "不限", 72.0).changed() {
                state.share_space.invite_max_uses = maxu;
            }
            if drive_button(ui, pal, "生成邀请链接", Some(DIcon::Plus), DBtnKind::SmPrimary, None)
                .clicked()
            {
                state.submit_invite_create();
            }
        });
        if let Some(link) = ss.invite_link.clone() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("链接").size(11.0).color(pal.muted));
                ui.add(
                    egui::Label::new(RichText::new(link.clone()).size(11.5).color(pal.primary))
                        .wrap(),
                );
                if drive_button(ui, pal, "复制", None, DBtnKind::SmOutline, None).clicked() {
                    ui.ctx().copy_text(link);
                    state.last_notice = Some("邀请链接已复制".into());
                }
            });
        }
        if ss.invites.is_empty() {
            ui.label(RichText::new("还没有邀请链接").size(11.5).color(pal.muted));
        }
        for inv in &ss.invites {
            let iid = jstr(inv, "invite_id");
            let role = jstr(inv, "role");
            let expires = inv.get("expires_at_ms").and_then(|v| v.as_i64());
            let max_uses = jopt(inv, "max_uses");
            let used = jstr(inv, "used_count");
            let revoked = inv.get("revoked_at_ms").map(|v| !v.is_null()).unwrap_or(false);
            let expired = expires.is_some_and(|t| t < now_millis_local());
            let full = max_uses
                .as_deref()
                .and_then(|m| m.parse::<i32>().ok())
                .is_some_and(|m| used.parse::<i32>().unwrap_or(0) >= m);
            let (label, color) = if revoked {
                ("已撤销", pal.muted)
            } else if expired || full {
                ("已过期", pal.amber)
            } else {
                ("可用", pal.success)
            };
            let (row, _) = ui.allocate_exact_size(vec2(width - 24.0, 36.0), Sense::hover());
            let p = ui.painter().clone();
            p.rect_filled(row, CornerRadius::same(8), pal.surface);
            p.rect_stroke(
                row,
                CornerRadius::same(8),
                Stroke::new(1.0, pal.border),
                StrokeKind::Inside,
            );
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_max(
                        pos2(row.left() + 10.0, row.top()),
                        pos2(row.right() - 8.0, row.bottom()),
                    ))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            child.spacing_mut().item_spacing.x = 8.0;
            child.label(
                RichText::new(format!("{} · {}", role_label(&role), label))
                    .size(11.5)
                    .color(color),
            );
            child.label(
                RichText::new(format!("到期 {}", fmt_ms(expires)))
                    .size(10.5)
                    .color(pal.muted),
            );
            let use_text = match max_uses {
                Some(m) => format!("已用 {used}/{m}"),
                None => format!("已用 {used}"),
            };
            child.label(RichText::new(use_text).size(10.5).color(pal.muted));
            child.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !revoked
                    && drive_button(ui, pal, "撤销", None, DBtnKind::SmDanger, None).clicked()
                {
                    pending = Some((
                        "space_invite_revoke",
                        serde_json::json!({"space_id": ss.space_id, "invite_id": iid}),
                    ));
                }
            });
        }
    });
    if let Some((op, params)) = pending {
        state.share_space_call(op, params);
    }
}
