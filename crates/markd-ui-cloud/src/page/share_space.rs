//! 第三轮云盘：「分享与团队空间」面板（`CLOUD_DRIVE_P3.md` 第 5 章）。
//!
//! 与云功能设置、传输队列共用同一套视觉语言：无系统标题栏、圆角卡片、主题色徽标。
//! 所有网络请求都经 `CloudUiState::share_space_call` 交给后台 worker，结果由
//! `CloudEvent::ApiResult / ApiError` 回写 `ShareSpaceUi`。

use super::settings_controls::{CsBtnKind, CsPal, cs_button, cs_icon_button, cs_label};
use super::style::*;
use super::*;

const WIN_W: f32 = 760.0;

fn jstr(v: &serde_json::Value, key: &str) -> String {
    match v.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn jopt(v: &serde_json::Value, key: &str) -> Option<String> {
    let s = jstr(v, key);
    if s.is_empty() { None } else { Some(s) }
}

fn fmt_ms(ms: Option<i64>) -> String {
    let Some(ms) = ms else { return "永久".into() };
    let secs = ms / 1000;
    // 轻量时间格式：YYYY-MM-DD HH:MM（UTC 偏移估算不做时区库依赖，仅展示日期）
    let days = secs.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn role_label(role: &str) -> &'static str {
    match role {
        "owner" => "所有者",
        "admin" => "管理员",
        "editor" => "编辑者",
        _ => "查看者",
    }
}

fn share_status(v: &serde_json::Value) -> (&'static str, Color32) {
    match jstr(v, "status").as_str() {
        "revoked" => ("已撤销", Color32::from_rgb(148, 163, 184)),
        "expired" => ("已过期", Color32::from_rgb(217, 119, 6)),
        _ => ("生效中", Color32::from_rgb(22, 163, 74)),
    }
}

fn pill(ui: &mut Ui, text: &str, color: Color32) {
    let g = egui::text::LayoutJob::simple_singleline(
        text.to_string(),
        FontId::proportional(10.5),
        color,
    );
    let galley = ui.painter().layout_job(g);
    let sz = galley.size();
    let (rect, _) = ui.allocate_exact_size(vec2(sz.x + 14.0, sz.y + 4.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), color.gamma_multiply(0.16));
    ui.painter().galley(
        pos2(rect.center().x - sz.x * 0.5, rect.center().y - sz.y * 0.5),
        galley,
        color,
    );
}

fn card_frame(pal: &CsPal) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(12.0)
        .inner_margin(Margin::same(14))
}

fn text_input(ui: &mut Ui, value: &mut String, hint: &str, width: f32, password: bool) {
    let mut ed = egui::TextEdit::singleline(value)
        .hint_text(RichText::new(hint).size(12.0))
        .desired_width(width)
        .font(FontId::proportional(12.0));
    if password {
        ed = ed.password(true);
    }
    ui.add(ed);
}

/// 分享与团队空间弹窗。
pub(super) fn share_space_dialog(ctx: &egui::Context, theme: &Theme, state: &mut CloudUiState) {
    if !state.share_space.open {
        return;
    }
    let pal = CsPal::new(theme);
    let shadow = if is_dark(theme) {
        Color32::from_rgba_unmultiplied(0, 0, 0, 120)
    } else {
        Color32::from_rgba_unmultiplied(37, 99, 235, 36)
    };
    let win_frame = egui::Frame::new()
        .fill(pal.panel)
        .stroke(Stroke::new(
            1.0,
            if is_dark(theme) { pal.border_strong } else { pal.border_strong },
        ))
        .corner_radius(18.0)
        .inner_margin(Margin::same(0))
        .shadow(egui::Shadow {
            offset: [0, 16],
            blur: 44,
            spread: 0,
            color: shadow,
        });

    let mut close = false;
    egui::Window::new("分享与团队空间")
        .id(egui::Id::unique("cloud_share_space_panel"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(win_frame)
        .default_width(WIN_W)
        .show(ctx, |ui| {
            ui.set_width(WIN_W);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // ── 头部 ──
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 20,
                    right: 14,
                    top: 16,
                    bottom: 10,
                })
                .show(ui, |ui| {
                    ui.set_width(WIN_W - 34.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        let (tile, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                        ui.painter()
                            .rect_filled(tile, CornerRadius::same(10), pal.brand_soft);
                        ui.painter().rect_stroke(
                            tile,
                            CornerRadius::same(10),
                            Stroke::new(1.0, pal.brand_border),
                            StrokeKind::Inside,
                        );
                        paint_dicon(ui.painter(), tile.shrink(9.0), DIcon::Share, pal.brand, 2.0);
                        ui.add_space(11.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                            cs_label(ui, "分享与团队空间", 16.0, pal.text, true);
                            cs_label(
                                ui,
                                "创建并管理分享链接，邀请协作者加入团队空间",
                                11.0,
                                pal.muted_text,
                                false,
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if cs_icon_button(ui, &pal, 28.0, true).clicked() {
                                close = true;
                            }
                            if cs_button(ui, &pal, "刷新", CsBtnKind::Text, 28.0).clicked() {
                                state.refresh_share_space();
                            }
                        });
                    });
                    ui.add_space(12.0);
                    // Tabs
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (i, label) in ["分享链接", "团队空间"].iter().enumerate() {
                            let active = state.share_space.tab as usize == i;
                            let text = if active {
                                format!("{label}  ")
                            } else {
                                format!("{label}  ")
                            };
                            let kind = if active {
                                CsBtnKind::Primary
                            } else {
                                CsBtnKind::Text
                            };
                            if cs_button(ui, &pal, &text, kind, 28.0).clicked() {
                                state.share_space.tab = i as u8;
                            }
                        }
                    });
                });

            // 分隔线
            let (line_rect, _) = ui.allocate_exact_size(vec2(WIN_W, 1.0), Sense::hover());
            ui.painter().rect_filled(line_rect, 0.0, pal.border);

            // 提示条
            let (error, notice) = (
                state.share_space.error.clone(),
                state.share_space.notice.clone(),
            );
            if error.is_some() || notice.is_some() {
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(20, 10))
                    .show(ui, |ui| {
                        ui.set_width(WIN_W - 40.0);
                        if let Some(e) = error {
                            let bg = Color32::from_rgba_unmultiplied(239, 68, 68, 22);
                            egui::Frame::new()
                                .fill(bg)
                                .corner_radius(9.0)
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width(WIN_W - 60.0);
                                    ui.label(RichText::new(e).size(11.5).color(Color32::from_rgb(220, 60, 60)));
                                });
                            ui.add_space(5.0);
                        }
                        if let Some(n) = notice {
                            let bg = pal.brand_soft;
                            egui::Frame::new()
                                .fill(bg)
                                .corner_radius(9.0)
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width(WIN_W - 60.0);
                                    ui.label(RichText::new(n).size(11.5).color(pal.brand));
                                });
                        }
                    });
            }

            egui::ScrollArea::vertical()
                .id_salt("cloud_share_space_scroll")
                .max_height(500.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(Margin {
                            left: 20,
                            right: 20,
                            top: 14,
                            bottom: 18,
                        })
                        .show(ui, |ui| {
                            ui.set_width(WIN_W - 40.0);
                            ui.spacing_mut().item_spacing = vec2(0.0, 9.0);
                            if state.share_space.tab == 0 {
                                share_tab(ui, theme, &pal, state);
                            } else {
                                space_tab(ui, theme, &pal, state);
                            }
                        });
                });
        });
    if close {
        state.share_space_close();
    }
}

fn share_tab(ui: &mut Ui, theme: &Theme, pal: &CsPal, state: &mut CloudUiState) {
    let ss = state.share_space.clone();
    // ── 创建分享 ──
    card_frame(pal).show(ui, |ui| {
        ui.set_width(ui.available_width());
        cs_label(ui, "创建分享链接", 13.0, pal.text, true);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            cs_label(ui, "文件", 11.5, pal.muted_text, false);
            if ss.share_file_name.is_empty() {
                let file_id = ss.share_file_id.clone();
                let mut buf = file_id.clone();
                text_input(ui, &mut buf, "file_id（可从文件右键「分享」进入）", 280.0, false);
                if buf != file_id {
                    state.share_space.share_file_id = buf;
                }
            } else {
                pill(ui, &ss.share_file_name, pal.brand);
            }
            let scope_text = if ss.share_scope_kind == "space" {
                "范围：团队空间"
            } else {
                "范围：个人云盘"
            };
            if cs_button(ui, pal, scope_text, CsBtnKind::Outline, 26.0).clicked() {
                state.share_space.share_scope_kind = if ss.share_scope_kind == "space" {
                    "personal".into()
                } else {
                    "space".into()
                };
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            cs_label(ui, "访问密码", 11.5, pal.muted_text, false);
            let mut pwd = ss.share_password.clone();
            text_input(ui, &mut pwd, "留空表示公开访问", 160.0, true);
            if pwd != ss.share_password {
                state.share_space.share_password = pwd;
            }
            cs_label(ui, "有效小时", 11.5, pal.muted_text, false);
            let mut hrs = ss.share_expires_hours.clone();
            text_input(ui, &mut hrs, "默认 168", 80.0, false);
            if hrs != ss.share_expires_hours {
                state.share_space.share_expires_hours = hrs;
            }
            cs_label(ui, "下载上限", 11.5, pal.muted_text, false);
            let mut maxd = ss.share_max_downloads.clone();
            text_input(ui, &mut maxd, "不限", 70.0, false);
            if maxd != ss.share_max_downloads {
                state.share_space.share_max_downloads = maxd;
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let mut allow = ss.share_allow_download;
            if ui.checkbox(&mut allow, RichText::new("允许下载").size(11.5)).changed() {
                state.share_space.share_allow_download = allow;
            }
            if cs_button(ui, pal, "创建分享", CsBtnKind::Primary, 28.0).clicked() {
                state.submit_share_create();
            }
        });
        if let Some(url) = ss.created_url {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                cs_label(ui, "链接", 11.5, pal.muted_text, false);
                ui.add(
                    egui::Label::new(RichText::new(url.clone()).size(11.5).color(pal.brand))
                        .wrap(),
                );
                if cs_button(ui, pal, "复制", CsBtnKind::Outline, 24.0).clicked() {
                    ui.ctx().copy_text(url.clone());
                    state.last_notice = Some("分享链接已复制".into());
                }
            });
        }
    });

    // ── 分享列表 ──
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        cs_label(ui, "我的分享", 13.0, pal.text, true);
        ui.add_space(6.0);
        cs_label(ui, &format!("共 {} 条", ss.shares.len()), 11.0, pal.muted_text, false);
        if ss.loading {
            ui.add_space(6.0);
            ui.add(egui::Spinner::new().size(12.0).color(pal.brand));
        }
    });
    if ss.shares.is_empty() {
        egui::Frame::new()
            .fill(pal.surface_soft)
            .corner_radius(12.0)
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                cs_label(ui, "还没有分享链接", 12.0, pal.muted_text, false);
            });
    }
    for sv in &ss.shares {
        let share_id = jstr(sv, "share_id");
        let file_id = jstr(sv, "file_id");
        let perm = jstr(sv, "permission");
        let has_pwd = jstr(sv, "has_password") == "true";
        let max_dl = jopt(sv, "max_downloads");
        let dl_count = jstr(sv, "download_count");
        let views = jstr(sv, "view_count");
        let status = jstr(sv, "status");
        let (slabel, scol) = share_status(sv);
        let expires = sv.get("expires_at_ms").and_then(|v| v.as_i64());
        let scope_kind = jstr(sv, "scope_kind");
        let url = jstr(sv, "url");
        card_frame(pal).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let name = if scope_kind == "space" { "团队空间文件" } else { "个人文件" };
                cs_label(ui, &format!("{name} · {}", short_id(&file_id)), 12.5, pal.text, true);
                pill(ui, slabel, scol);
                if has_pwd {
                    pill(ui, "密码", Color32::from_rgb(139, 92, 246));
                }
                pill(ui, if perm == "edit" { "可写" } else { "只读" }, Color32::from_rgb(59, 130, 246));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if cs_button(ui, pal, "删除", CsBtnKind::DangerText, 24.0).clicked() {
                        state.share_space_call(
                            "share_delete",
                            serde_json::json!({"share_id": share_id}),
                        );
                    }
                    if status != "revoked" {
                        if cs_button(ui, pal, "撤销", CsBtnKind::DangerSoft, 24.0).clicked() {
                            state.share_space_call(
                                "share_revoke",
                                serde_json::json!({"share_id": share_id}),
                            );
                        }
                    }
                    if cs_button(ui, pal, "更新为永久", CsBtnKind::Outline, 24.0).clicked() {
                        state.share_space_call(
                            "share_update",
                            serde_json::json!({"share_id": share_id, "req": {"permanent": true}}),
                        );
                    }
                });
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                cs_label(ui, &format!("到期：{}", fmt_ms(expires)), 11.0, pal.muted_text, false);
                cs_label(ui, &format!("浏览 {views}"), 11.0, pal.muted_text, false);
                let dl = match max_dl {
                    Some(m) => format!("下载 {dl_count}/{m}"),
                    None => format!("下载 {dl_count}"),
                };
                cs_label(ui, &dl, 11.0, pal.muted_text, false);
                cs_label(ui, &url, 11.0, pal.muted_text, false);
            });
        });
    }
    let _ = theme;
}

fn space_tab(ui: &mut Ui, theme: &Theme, pal: &CsPal, state: &mut CloudUiState) {
    let _ = theme;
    let ss = state.share_space.clone();
    // ── 团队空间列表 ──
    ui.horizontal(|ui| {
        cs_label(ui, "我的团队空间", 13.0, pal.text, true);
        ui.add_space(6.0);
        cs_label(ui, &format!("共 {} 个", ss.spaces.len()), 11.0, pal.muted_text, false);
        if ss.loading {
            ui.add_space(6.0);
            ui.add(egui::Spinner::new().size(12.0).color(pal.brand));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ss.space_id.is_some()
                && cs_button(ui, pal, "返回个人", CsBtnKind::Text, 24.0).clicked()
            {
                state.select_space(None);
            }
        });
    });
    if ss.spaces.is_empty() {
        egui::Frame::new()
            .fill(pal.surface_soft)
            .corner_radius(12.0)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                cs_label(ui, "还没有加入任何团队空间，可在下方创建或粘贴邀请链接加入", 12.0, pal.muted_text, false);
            });
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for sp in &ss.spaces {
                let sid = jstr(sp, "space_id");
                let name = jstr(sp, "name");
                let role = jstr(sp, "role");
                let active = ss.space_id.as_deref() == Some(sid.as_str());
                let kind = if active { CsBtnKind::Primary } else { CsBtnKind::Outline };
                if cs_button(ui, pal, &format!("{name} · {}", role_label(&role)), kind, 28.0).clicked() {
                    if active {
                        state.select_space(None);
                    } else {
                        state.select_space(Some(sid));
                    }
                }
            }
        });
    }

    // ── 新建团队空间 ──
    card_frame(pal).show(ui, |ui| {
        ui.set_width(ui.available_width());
        cs_label(ui, "新建团队空间", 12.5, pal.text, true);
        ui.add_space(7.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let mut name = ss.new_space_name.clone();
            text_input(ui, &mut name, "空间名称", 180.0, false);
            if name != ss.new_space_name { state.share_space.new_space_name = name; }
            let mut desc = ss.new_space_desc.clone();
            text_input(ui, &mut desc, "简介（可选）", 260.0, false);
            if desc != ss.new_space_desc { state.share_space.new_space_desc = desc; }
            if cs_button(ui, pal, "创建", CsBtnKind::Primary, 28.0).clicked() {
                state.submit_space_create();
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            cs_label(ui, "加入空间", 11.5, pal.muted_text, false);
            let mut tok = ss.invite_token_input.clone();
            text_input(ui, &mut tok, "粘贴邀请链接或令牌", 240.0, false);
            if tok != ss.invite_token_input { state.share_space.invite_token_input = tok; }
            if cs_button(ui, pal, "接受邀请", CsBtnKind::Outline, 26.0).clicked() {
                state.submit_invite_accept();
            }
        });
    });

    if ss.space_id.is_none() {
        return;
    }
    let current_name = ss
        .spaces
        .iter()
        .find(|sp| jstr(sp, "space_id") == ss.space_id.clone().unwrap_or_default())
        .map(|sp| jstr(sp, "name"))
        .unwrap_or_else(|| "团队空间".into());

    // ── 成员管理 ──
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        cs_label(ui, &format!("{current_name} · 成员（{}）", ss.members.len()), 13.0, pal.text, true);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if cs_button(ui, pal, "删除空间", CsBtnKind::DangerText, 24.0).clicked() {
                if let Some(sid) = ss.space_id.clone() {
                    state.share_space_call("space_delete", serde_json::json!({"space_id": sid}));
                }
            }
            if cs_button(ui, pal, "退出空间", CsBtnKind::DangerSoft, 24.0).clicked() {
                if let Some(sid) = ss.space_id.clone() {
                    state.share_space_call("space_leave", serde_json::json!({"space_id": sid}));
                }
            }
        });
    });
    for m in &ss.members {
        let uid = m.get("user_id").and_then(|v| v.as_i64()).unwrap_or(0);
        let role = jstr(m, "role");
        let nickname = {
            let n = jstr(m, "nickname");
            if n.is_empty() { jstr(m, "username") } else { n }
        };
        let email = jstr(m, "email");
        card_frame(pal).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                cs_label(ui, &format!("#{uid} {nickname}"), 12.0, pal.text, true);
                if !email.is_empty() {
                    cs_label(ui, &email, 11.0, pal.muted_text, false);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if role != "owner" {
                        if cs_button(ui, pal, "移除", CsBtnKind::DangerText, 24.0).clicked() {
                            state.share_space_call(
                                "space_member_remove",
                                serde_json::json!({"space_id": ss.space_id, "user_id": uid}),
                            );
                        }
                    }
                    // 简化角色切换：查看 → 编辑 → 管理 循环
                    let next = match role.as_str() {
                        "viewer" => "editor",
                        "editor" => "admin",
                        "admin" => "viewer",
                        _ => "",
                    };
                    if !next.is_empty() {
                        if cs_button(ui, pal, &format!("{} → {}", role_label(&role), role_label(next)), CsBtnKind::Outline, 24.0).clicked() {
                            state.share_space_call(
                                "space_member_role",
                                serde_json::json!({"space_id": ss.space_id, "user_id": uid, "role": next}),
                            );
                        }
                    }
                    pill(ui, role_label(&role), pal.brand);
                });
            });
        });
    }

    // ── 邀请链接 ──
    ui.add_space(4.0);
    cs_label(ui, "邀请链接", 13.0, pal.text, true);
    card_frame(pal).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            cs_label(ui, "角色", 11.5, pal.muted_text, false);
            for r in ["viewer", "editor", "admin"] {
                let active = ss.invite_role.as_str() == r || (ss.invite_role.is_empty() && r == "viewer");
                let kind = if active { CsBtnKind::Primary } else { CsBtnKind::Outline };
                if cs_button(ui, pal, role_label(r), kind, 26.0).clicked() {
                    state.share_space.invite_role = r.into();
                }
            }
            cs_label(ui, "次数上限", 11.5, pal.muted_text, false);
            let mut maxu = ss.invite_max_uses.clone();
            text_input(ui, &mut maxu, "不限", 70.0, false);
            if maxu != ss.invite_max_uses { state.share_space.invite_max_uses = maxu; }
            if cs_button(ui, pal, "生成邀请链接", CsBtnKind::Primary, 28.0).clicked() {
                state.submit_invite_create();
            }
        });
        if let Some(link) = ss.invite_link {
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                cs_label(ui, "链接", 11.5, pal.muted_text, false);
                ui.add(egui::Label::new(RichText::new(link.clone()).size(11.5).color(pal.brand)).wrap());
                if cs_button(ui, pal, "复制", CsBtnKind::Outline, 24.0).clicked() {
                    ui.ctx().copy_text(link.clone());
                    state.last_notice = Some("邀请链接已复制".into());
                }
            });
        }
    });
    for inv in &ss.invites {
        let iid = jstr(inv, "invite_id");
        let role = jstr(inv, "role");
        let expires = inv.get("expires_at_ms").and_then(|v| v.as_i64());
        let max_uses = jopt(inv, "max_uses");
        let used = jstr(inv, "used_count");
        let revoked = inv.get("revoked_at_ms").map(|v| !v.is_null()).unwrap_or(false);
        let expired = expires.is_some_and(|t| t < now_millis_local());
        let (label, color) = if revoked {
            ("已撤销", Color32::from_rgb(148, 163, 184))
        } else if expired {
            ("已过期", Color32::from_rgb(217, 119, 6))
        } else if max_uses.as_deref().and_then(|m| m.parse::<i32>().ok()).is_some_and(|m| used.parse::<i32>().unwrap_or(0) >= m) {
            ("已满额", Color32::from_rgb(217, 119, 6))
        } else {
            ("可用", Color32::from_rgb(22, 163, 74))
        };
        card_frame(pal).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                pill(ui, &format!("{} · {}", role_label(&role), label), color);
                cs_label(ui, &format!("到期 {}", fmt_ms(expires)), 11.0, pal.muted_text, false);
                let use_text = match max_uses {
                    Some(m) => format!("已用 {used}/{m}"),
                    None => format!("已用 {used}"),
                };
                cs_label(ui, &use_text, 11.0, pal.muted_text, false);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !revoked {
                        if cs_button(ui, pal, "撤销", CsBtnKind::DangerText, 24.0).clicked() {
                            state.share_space_call(
                                "space_invite_revoke",
                                serde_json::json!({"space_id": ss.space_id, "invite_id": iid}),
                            );
                        }
                    }
                });
            });
        });
    }

    // ── 空间文件（只读浏览） ──
    ui.add_space(4.0);
    cs_label(ui, &format!("空间文件（{}）", ss.space_files.len()), 13.0, pal.text, true);
    if ss.space_files.is_empty() {
        egui::Frame::new()
            .fill(pal.surface_soft)
            .corner_radius(12.0)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                cs_label(ui, "空间里还没有文件", 12.0, pal.muted_text, false);
            });
    }
    for f in &ss.space_files {
        let name = jstr(f, "name");
        let rel = jstr(f, "rel_path");
        let is_dir = jstr(f, "is_dir") == "true";
        let size = f.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
        card_frame(pal).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                cs_label(ui, if is_dir { "目录" } else { "文件" }, 10.5, pal.muted_text, false);
                cs_label(ui, &name, 12.0, pal.text, true);
                cs_label(ui, &rel, 11.0, pal.muted_text, false);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !is_dir {
                        cs_label(ui, &format!("{} B", size), 11.0, pal.muted_text, false);
                    }
                });
            });
        });
    }
}

fn short_id(id: &str) -> String {
    if id.len() > 8 { format!("{}…", &id[..8]) } else { id.to_string() }
}

fn now_millis_local() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
