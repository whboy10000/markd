//! 「备份中心」窗口：按参考原型 `backup-center.html` 1:1 还原的本地备份列表窗口。
//!
//! 左栏展示全部备份文档与可折叠的历史版本，右上角「本地备份设置」接入原有设置弹窗；
//! 右栏上下两块暂不实现业务，只保留与原型一致的卡片占位。

use super::*;
use crate::app::dialogs::backup::{BackupCenterState, RestoreRequest};
use crate::icons::IconCache;
use egui::{CornerRadius, FontId, Margin, Stroke};
use markd_core::backup::doc_key_for_path;

#[derive(Default)]
struct BackupCenterAction {
    close: bool,
    toggle_theme: bool,
    open_settings: bool,
    restore: Option<(String, u32, Option<PathBuf>)>,
}

struct CenterPalette {
    dark: bool,
    bg_shell: Color32,
    bg_topbar: Color32,
    bg_card: Color32,
    card_border: Color32,
    bg_input: Color32,
    input_border: Color32,
    line: Color32,
    text_main: Color32,
    text_title: Color32,
    text_file: Color32,
    text_head: Color32,
    text_sub: Color32,
    text_time: Color32,
    text_placeholder: Color32,
    text_topbar: Color32,
    text_vip: Color32,
    text_menu: Color32,
    v_divider: Color32,
    blue: Color32,
    blue_solid: Color32,
    check_border: Color32,
    check_border_hover: Color32,
    caret: Color32,
    scrollbar: Color32,
    row_hover: Color32,
    toggle_hover: Color32,
    toggle_border: Color32,
    toggle_color: Color32,
    empty_tip: Color32,
    shadow: Color32,
}

impl CenterPalette {
    fn from_theme(theme: &Theme) -> Self {
        if theme.kind.is_dark() {
            Self {
                dark: true,
                bg_shell: rgb(0x141414),
                bg_topbar: rgb(0x202020),
                bg_card: rgb(0x1b1b1b),
                card_border: rgb(0x242424),
                bg_input: rgb(0x2b2b2b),
                input_border: rgb(0x3a3a3a),
                line: rgb(0x2a2a2a),
                text_main: rgb(0xe8e8e8),
                text_title: rgb(0xf2f2f2),
                text_file: rgb(0xdcdcdc),
                text_head: rgb(0xd4d4d4),
                text_sub: rgb(0x8b8b8b),
                text_time: rgb(0xb5b5b5),
                text_placeholder: rgb(0x7c7c7c),
                text_topbar: rgb(0xededed),
                text_vip: rgb(0xf0b46c),
                text_menu: rgb(0xc5c5c5),
                v_divider: rgb(0x454545),
                blue: rgb(0x4b9bff),
                blue_solid: rgb(0x2c62e8),
                check_border: rgb(0x666666),
                check_border_hover: rgb(0x999999),
                caret: rgb(0x6f6f6f),
                scrollbar: rgb(0x383838),
                row_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 7),
                toggle_hover: rgb(0x2b2b2b),
                toggle_border: rgb(0x3a3a3a),
                toggle_color: rgb(0xc9c9c9),
                empty_tip: rgb(0x777777),
                shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
            }
        } else {
            Self {
                dark: false,
                bg_shell: rgb(0xf1f2f5),
                bg_topbar: rgb(0xffffff),
                bg_card: rgb(0xffffff),
                card_border: rgb(0xe7eaef),
                bg_input: rgb(0xf5f6f8),
                input_border: rgb(0xdfe2e8),
                line: rgb(0xedf0f3),
                text_main: rgb(0x1f2329),
                text_title: rgb(0x1f2329),
                text_file: rgb(0x252a31),
                text_head: rgb(0x262b33),
                text_sub: rgb(0x8a919c),
                text_time: rgb(0x646a73),
                text_placeholder: rgb(0x9aa1ac),
                text_topbar: rgb(0x1f2329),
                text_vip: rgb(0xd9822b),
                text_menu: rgb(0x5c626c),
                v_divider: rgb(0xe1e4e8),
                blue: rgb(0x2b6ce6),
                blue_solid: rgb(0x2b6ce6),
                check_border: rgb(0xb5bcc6),
                check_border_hover: rgb(0x7d8694),
                caret: rgb(0x9aa1ac),
                scrollbar: rgb(0xd5dae0),
                row_hover: Color32::from_rgba_unmultiplied(0, 0, 0, 8),
                toggle_hover: rgb(0xeef0f4),
                toggle_border: rgb(0xe3e6eb),
                toggle_color: rgb(0x4e5969),
                empty_tip: rgb(0x9aa1ac),
                shadow: Color32::from_rgba_unmultiplied(25, 35, 80, 65),
            }
        }
    }
}

fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

#[derive(Clone, Copy)]
struct VisibleRow {
    doc_idx: usize,
    version_idx: Option<usize>,
}

impl MarkdApp {
    /// 每帧绘制备份中心窗口，并处理关闭、主题切换、设置入口与历史版本恢复。
    pub(super) fn show_backup_center(&mut self, ctx: &egui::Context) {
        if !self.backup.open {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !self.local_backup_settings.open {
            self.backup.close_center();
            return;
        }
        let mut known = Vec::new();
        if let Some(p) = &self.doc.path {
            known.push(p.clone());
        }
        for tab in &self.tabs {
            if let Some(p) = &tab.path {
                known.push(p.clone());
            }
        }
        for p in &self.config.recent {
            known.push(PathBuf::from(p));
        }
        if let Some(p) = &self.config.last_file {
            known.push(PathBuf::from(p));
        }
        self.backup.refresh_center_docs(&known);
        let action = draw_backup_center(ctx, &self.theme, &mut self.icons, &mut self.backup.center);
        if action.toggle_theme {
            let next = if self.theme.kind.is_dark() {
                ThemeKind::Light
            } else {
                ThemeKind::Dark
            };
            self.config.set_theme(next);
            self.rebuild_theme();
            #[cfg(not(test))]
            self.config.save();
        }
        if action.open_settings {
            self.local_backup_settings.open_with(&self.config);
        }
        if let Some((doc_key, version_no, path)) = action.restore {
            self.restore_from_backup_center(ctx, &doc_key, version_no, path);
        }
        if action.close {
            self.backup.close_center();
        }
    }

    fn restore_from_backup_center(
        &mut self,
        ctx: &egui::Context,
        doc_key: &str,
        version_no: u32,
        path: Option<PathBuf>,
    ) {
        let content = match self.backup.restore_version_text(doc_key, version_no) {
            Ok(text) => text,
            Err(msg) => {
                self.notify(ctx, msg);
                return;
            }
        };
        let current_key = self.doc.path.as_deref().map(doc_key_for_path);
        if current_key.as_deref() != Some(doc_key) {
            let Some(path) = path else {
                self.notify(ctx, "找不到该备份对应的原文档路径，无法恢复".to_string());
                return;
            };
            if !path.exists() {
                self.notify(
                    ctx,
                    format!("原文档已不存在：{}", path.display()),
                );
                return;
            }
            self.open_file(path);
            if self.doc.path.as_deref().map(doc_key_for_path).as_deref() != Some(doc_key) {
                self.notify(ctx, "文档正在加载，请稍后再点击历史记录恢复".to_string());
                return;
            }
        }
        self.backup.close_center();
        self.apply_backup_restore(ctx, RestoreRequest { version_no, content });
    }
}

fn draw_backup_center(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut BackupCenterState,
) -> BackupCenterAction {
    let pal = CenterPalette::from_theme(theme);
    let screen = ctx.content_rect();
    let w = (screen.width() - 96.0).clamp(640.0, 1180.0).min(screen.width() - 24.0);
    let h = (screen.height() - 88.0).clamp(460.0, 700.0).min(screen.height() - 24.0);
    let default_pos = egui::pos2(
        screen.center().x - w * 0.5,
        screen.center().y - h * 0.5,
    );
    let mut pos = state.pos.unwrap_or(default_pos);
    let min_x = screen.left() + 8.0;
    let max_x = (screen.right() - 8.0 - w).max(min_x);
    let min_y = screen.top() + 8.0;
    let max_y = (screen.bottom() - 8.0 - h).max(min_y);
    pos.x = pos.x.clamp(min_x, max_x);
    pos.y = pos.y.clamp(min_y, max_y);
    state.pos = Some(pos);

    let mut action = BackupCenterAction::default();
    egui::Area::new(egui::Id::unique("markd_backup_center"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .interactable(true)
        .show(ctx, |ui| {
            let (window_rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
            // 整窗点击拦截，避免点穿到主界面。
            let _ = ui.interact(
                window_rect,
                ui.scope_id().with("backup_center_block"),
                egui::Sense::click(),
            );
            let p = ui.painter().clone();

            let shadow = egui::epaint::Shadow {
                offset: [0, 18],
                blur: 48,
                spread: 0,
                color: pal.shadow,
            };
            p.add(shadow.as_shape(window_rect, CornerRadius::same(12)));
            p.rect_filled(window_rect, 12.0, pal.bg_shell);
            p.rect_stroke(
                window_rect,
                CornerRadius::same(12),
                Stroke::new(1.0, pal.card_border),
                egui::StrokeKind::Inside,
            );

            // ---------- 顶部栏 ----------
            let topbar = egui::Rect::from_min_size(window_rect.min, egui::vec2(w, 44.0));
            p.rect_filled(
                topbar,
                CornerRadius {
                    nw: 12,
                    ne: 12,
                    sw: 0,
                    se: 0,
                },
                pal.bg_topbar,
            );
            let drag = ui.interact(
                topbar,
                ui.scope_id().with("backup_center_drag"),
                egui::Sense::click_and_drag(),
            );
            if drag.dragged() {
                let delta = ctx.input(|i| i.pointer.delta());
                let mut next = pos + delta;
                next.x = next.x.clamp(min_x, max_x);
                next.y = next.y.clamp(min_y, max_y);
                state.pos = Some(next);
                ctx.request_repaint();
            }

            // 红黄绿三颗交通灯：红点可点击关闭窗口。
            let cy = topbar.center().y;
            let red_center = egui::pos2(topbar.left() + 22.0, cy);
            let red_rect = egui::Rect::from_center_size(red_center, egui::vec2(18.0, 18.0));
            let red_resp = ui.interact(
                red_rect,
                ui.scope_id().with("backup_center_close"),
                egui::Sense::click(),
            );
            if red_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                p.circle_filled(
                    red_center,
                    7.0,
                    Color32::from_rgba_unmultiplied(255, 95, 87, 60),
                );
            }
            p.circle_filled(red_center, 6.0, rgb(0xff5f57));
            p.circle_filled(egui::pos2(topbar.left() + 42.0, cy), 6.0, rgb(0xfebc2e));
            p.circle_filled(egui::pos2(topbar.left() + 62.0, cy), 6.0, rgb(0x28c840));
            if red_resp.clicked() {
                action.close = true;
            }

            // 标题
            let title_font = FontId::proportional(14.0);
            let title_galley = p.layout_no_wrap("备份中心".to_string(), title_font.clone(), pal.text_topbar);
            p.galley(
                egui::pos2(topbar.left() + 86.0, cy - title_galley.size().y * 0.5),
                title_galley,
                pal.text_topbar,
            );

            // 右侧：头像、开通会员、分隔线、主题切换、菜单按钮
            let action_font = FontId::proportional(13.0);
            let vip_w = p
                .layout_no_wrap("开通会员".to_string(), action_font.clone(), pal.text_vip)
                .size()
                .x;
            let theme_label = if pal.dark { "深色" } else { "浅色" };
            let theme_label_w = p
                .layout_no_wrap(
                    theme_label.to_string(),
                    FontId::proportional(12.0),
                    pal.toggle_color,
                )
                .size()
                .x;
            let theme_w = 9.0 + 13.0 + 5.0 + theme_label_w + 9.0;
            let mut cursor_right = topbar.right() - 16.0;

            // 三横线菜单按钮
            let menu_rect = egui::Rect::from_min_max(
                egui::pos2(cursor_right - 22.0, cy - 11.0),
                egui::pos2(cursor_right, cy + 11.0),
            );
            let menu_resp = ui.interact(
                menu_rect,
                ui.scope_id().with("backup_center_menu"),
                egui::Sense::click(),
            );
            if menu_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            for i in 0..3 {
                let ly = cy - 5.0 + i as f32 * 5.0;
                p.line_segment(
                    [
                        egui::pos2(menu_rect.left() + 2.0, ly),
                        egui::pos2(menu_rect.right() - 2.0, ly),
                    ],
                    Stroke::new(1.5, pal.text_menu),
                );
            }
            cursor_right -= 22.0 + 12.0;

            // 主题切换按钮
            let theme_rect = egui::Rect::from_min_size(
                egui::pos2(cursor_right - theme_w, cy - 13.0),
                egui::vec2(theme_w, 26.0),
            );
            let theme_resp = ui.interact(
                theme_rect,
                ui.scope_id().with("backup_center_theme"),
                egui::Sense::click(),
            );
            if theme_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let theme_fill = if theme_resp.hovered() {
                pal.toggle_hover
            } else {
                pal.bg_input
            };
            p.rect_filled(theme_rect, 6.0, theme_fill);
            p.rect_stroke(
                theme_rect,
                CornerRadius::same(6),
                Stroke::new(1.0, pal.toggle_border),
                egui::StrokeKind::Inside,
            );
            let theme_icon_center = egui::pos2(theme_rect.left() + 9.0 + 6.5, cy);
            let icon_color = if theme_resp.hovered() {
                pal.text_main
            } else {
                pal.toggle_color
            };
            if pal.dark {
                paint_moon(&p, theme_icon_center, 6.5, icon_color, theme_fill);
            } else {
                paint_sun(&p, theme_icon_center, 6.5, icon_color);
            }
            p.text(
                egui::pos2(
                    theme_rect.left() + 9.0 + 13.0 + 5.0,
                    cy,
                ),
                egui::Align2::LEFT_CENTER,
                theme_label,
                FontId::proportional(12.0),
                icon_color,
            );
            if theme_resp.clicked() {
                action.toggle_theme = true;
            }
            cursor_right -= theme_w + 12.0;

            // 竖线
            p.line_segment(
                [
                    egui::pos2(cursor_right - 0.5, cy - 7.0),
                    egui::pos2(cursor_right - 0.5, cy + 7.0),
                ],
                Stroke::new(1.0, pal.v_divider),
            );
            cursor_right -= 1.0 + 12.0;

            // 开通会员
            let vip_rect = egui::Rect::from_min_max(
                egui::pos2(cursor_right - vip_w, cy - 10.0),
                egui::pos2(cursor_right, cy + 10.0),
            );
            let vip_resp = ui.interact(
                vip_rect,
                ui.scope_id().with("backup_center_vip"),
                egui::Sense::click(),
            );
            if vip_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                p.line_segment(
                    [
                        egui::pos2(vip_rect.left(), cy + 8.0),
                        egui::pos2(vip_rect.right(), cy + 8.0),
                    ],
                    Stroke::new(1.0, pal.text_vip),
                );
            }
            let vip_galley = p.layout_no_wrap("开通会员".to_string(), action_font.clone(), pal.text_vip);
            p.galley(
                egui::pos2(vip_rect.left(), cy - vip_galley.size().y * 0.5),
                vip_galley,
                pal.text_vip,
            );
            cursor_right -= vip_w + 12.0;

            // 头像
            let avatar_center = egui::pos2(cursor_right - 10.0, cy);
            p.circle_filled(avatar_center, 10.0, rgb(0xd97a2b));
            p.circle_filled(
                egui::pos2(avatar_center.x - 2.0, avatar_center.y - 2.5),
                6.2,
                Color32::from_rgba_unmultiplied(255, 196, 110, 190),
            );
            p.circle_stroke(
                avatar_center,
                10.0,
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 38)),
            );
            p.text(
                avatar_center,
                egui::Align2::CENTER_CENTER,
                "▲",
                FontId::proportional(9.0),
                Color32::WHITE,
            );

            // ---------- 主体布局 ----------
            let main = egui::Rect::from_min_max(
                egui::pos2(window_rect.left() + 12.0, topbar.bottom() + 12.0),
                egui::pos2(window_rect.right() - 12.0, window_rect.bottom() - 12.0),
            );
            let right_w = 254.0;
            let left_rect = egui::Rect::from_min_max(
                main.left_top(),
                egui::pos2((main.right() - right_w - 10.0).max(main.left() + 260.0), main.bottom()),
            );
            let right_rect = egui::Rect::from_min_max(
                egui::pos2(left_rect.right() + 10.0, main.top()),
                main.right_bottom(),
            );

            // 左栏卡片
            p.rect_filled(left_rect, 10.0, pal.bg_card);
            p.rect_stroke(
                left_rect,
                CornerRadius::same(10),
                Stroke::new(1.0, pal.card_border),
                egui::StrokeKind::Inside,
            );

            // 右栏占位卡片（上下两块，业务暂不实现）
            let right_h = right_rect.height();
            let top_card_h = 239.0f32.min((right_h - 10.0).max(0.0));
            let top_card = egui::Rect::from_min_size(right_rect.min, egui::vec2(right_w, top_card_h));
            p.rect_filled(top_card, 10.0, pal.bg_card);
            p.rect_stroke(
                top_card,
                CornerRadius::same(10),
                Stroke::new(1.0, pal.card_border),
                egui::StrokeKind::Inside,
            );
            if right_h > top_card_h + 10.0 {
                let bottom_card = egui::Rect::from_min_max(
                    egui::pos2(right_rect.left(), top_card.bottom() + 10.0),
                    right_rect.right_bottom(),
                );
                p.rect_filled(bottom_card, 10.0, pal.bg_card);
                p.rect_stroke(
                    bottom_card,
                    CornerRadius::same(10),
                    Stroke::new(1.0, pal.card_border),
                    egui::StrokeKind::Inside,
                );
            }

            let inner_left = left_rect.left() + 24.0;
            let inner_right = left_rect.right() - 24.0;
            let inner_w = (inner_right - inner_left).max(0.0);
            let head_top = left_rect.top() + 22.0;
            let head_h = 32.0;
            let head_cy = head_top + head_h * 0.5;

            // 左栏标题
            let panel_title_font = FontId::proportional(16.0);
            let panel_title_galley = p.layout_no_wrap(
                "本地备份".to_string(),
                panel_title_font.clone(),
                pal.text_title,
            );
            paint_semibold_text(
                &p,
                egui::pos2(
                    inner_left,
                    head_cy - panel_title_galley.size().y * 0.5,
                ),
                "本地备份",
                panel_title_font,
                pal.text_title,
            );
            let title_right = inner_left + panel_title_galley.size().x;

            // 右上角：本地备份设置链接
            let link_font = FontId::proportional(13.0);
            let link_text_w = p
                .layout_no_wrap("本地备份设置".to_string(), link_font.clone(), pal.blue)
                .size()
                .x;
            let link_w = 14.0 + 5.0 + link_text_w;
            let link_rect = egui::Rect::from_min_max(
                egui::pos2(inner_right - link_w, head_cy - 11.0),
                egui::pos2(inner_right, head_cy + 11.0),
            );
            let link_resp = ui.interact(
                link_rect,
                ui.scope_id().with("backup_center_settings_link"),
                egui::Sense::click(),
            );
            if link_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                p.line_segment(
                    [
                        egui::pos2(link_rect.left() + 19.0, head_cy + 8.0),
                        egui::pos2(link_rect.right(), head_cy + 8.0),
                    ],
                    Stroke::new(1.0, pal.blue),
                );
            }
            paint_gear(
                &p,
                egui::pos2(link_rect.left() + 7.0, head_cy),
                6.5,
                pal.blue,
            );
            p.text(
                egui::pos2(link_rect.left() + 19.0, head_cy),
                egui::Align2::LEFT_CENTER,
                "本地备份设置",
                link_font,
                pal.blue,
            );
            if link_resp.clicked() {
                action.open_settings = true;
            }

            // 居中搜索框
            let desired_search_w = 238.0f32;
            let available_between = (link_rect.left() - 18.0 - (title_right + 18.0)).max(120.0);
            let search_w = desired_search_w.min(available_between);
            let center_x = (inner_left + inner_right) * 0.5 - search_w * 0.5;
            let min_search_x = title_right + 18.0;
            let max_search_x = link_rect.left() - 18.0 - search_w;
            let search_x = center_x.clamp(min_search_x, max_search_x.max(min_search_x));
            let search_rect = egui::Rect::from_min_size(
                egui::pos2(search_x, head_cy - 16.0),
                egui::vec2(search_w, 32.0),
            );
            p.rect_filled(search_rect, 8.0, pal.bg_input);
            p.rect_stroke(
                search_rect,
                CornerRadius::same(8),
                Stroke::new(1.0, pal.input_border),
                egui::StrokeKind::Inside,
            );
            paint_magnifier(
                &p,
                egui::pos2(search_rect.left() + 11.0 + 7.0, head_cy),
                6.2,
                pal.text_placeholder,
            );
            let edit_rect = egui::Rect::from_min_max(
                egui::pos2(search_rect.left() + 33.0, search_rect.top() + 4.0),
                egui::pos2(search_rect.right() - 11.0, search_rect.bottom() - 4.0),
            );
            let old_weak = ui.visuals().weak_text_color;
            ui.visuals_mut().weak_text_color = Some(pal.text_placeholder);
            ui.visuals_mut().selection.bg_fill =
                Color32::from_rgba_unmultiplied(pal.blue_solid.r(), pal.blue_solid.g(), pal.blue_solid.b(), 90);
            ui.visuals_mut().selection.stroke = Stroke::new(1.0, pal.blue_solid);
            let search_resp = ui.put(
                edit_rect,
                egui::TextEdit::singleline(&mut state.search)
                    .id(ui.scope_id().with("backup_center_search"))
                    .hint_text("搜索")
                    .font(FontId::proportional(13.0))
                    .text_color(pal.text_main)
                    .margin(Margin::symmetric(0, 0))
                    .align(egui::Align2::LEFT_CENTER)
                    .frame(egui::Frame::NONE),
            );
            ui.visuals_mut().weak_text_color = old_weak;
            if search_resp.has_focus() {
                p.rect_stroke(
                    search_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0, pal.blue_solid.gamma_multiply(0.6)),
                    egui::StrokeKind::Inside,
                );
            }
            if search_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::Text);
            }

            // 表头
            let table_top = head_top + head_h + 20.0;
            let table_rect = egui::Rect::from_min_size(
                egui::pos2(inner_left, table_top),
                egui::vec2(inner_w, 34.0),
            );
            let table_cy = table_rect.center().y;
            let head_check_center = egui::pos2(inner_left + 4.0 + 22.0, table_cy);

            let total_docs = state.docs.len();
            let checked_count = state
                .docs
                .iter()
                .filter(|d| state.checked.contains(&d.doc_key))
                .count();
            let all_checked = total_docs > 0 && checked_count == total_docs;
            let partial_checked = checked_count > 0 && checked_count < total_docs;
            let check_all_resp = ui.interact(
                egui::Rect::from_center_size(head_check_center, egui::vec2(26.0, 26.0)),
                ui.scope_id().with("backup_center_check_all"),
                egui::Sense::click(),
            );
            if check_all_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_checkbox(
                &p,
                head_check_center,
                all_checked,
                partial_checked,
                check_all_resp.hovered(),
                &pal,
            );
            let head_font = FontId::proportional(13.0);
            p.text(
                egui::pos2(inner_left + 48.0, table_cy),
                egui::Align2::LEFT_CENTER,
                "全选",
                head_font.clone(),
                pal.text_head,
            );
            let size_x = inner_left + inner_w - 204.0;
            let time_x = inner_left + inner_w - 108.0;
            p.text(
                egui::pos2(size_x, table_cy),
                egui::Align2::LEFT_CENTER,
                "大小",
                head_font.clone(),
                pal.text_head,
            );
            p.text(
                egui::pos2(time_x, table_cy),
                egui::Align2::LEFT_CENTER,
                "备份时间",
                head_font,
                pal.text_head,
            );
            p.line_segment(
                [
                    egui::pos2(inner_left, table_rect.bottom() - 0.5),
                    egui::pos2(inner_right, table_rect.bottom() - 0.5),
                ],
                Stroke::new(1.0, pal.line),
            );
            if check_all_resp.clicked() && total_docs > 0 {
                if all_checked {
                    state.checked.clear();
                } else {
                    state.checked = state.docs.iter().map(|d| d.doc_key.clone()).collect();
                }
            }

            // ---------- 文件列表（滚动区域） ----------
            let list_rect = egui::Rect::from_min_max(
                egui::pos2(left_rect.left(), table_rect.bottom()),
                egui::pos2(left_rect.right(), left_rect.bottom()),
            );
            let query = state.search.trim().to_lowercase();
            let visible_docs: Vec<usize> = state
                .docs
                .iter()
                .enumerate()
                .filter(|(_, d)| {
                    query.is_empty() || d.name.to_lowercase().contains(&query)
                })
                .map(|(i, _)| i)
                .collect();
            let mut rows: Vec<VisibleRow> = Vec::new();
            for doc_idx in visible_docs {
                rows.push(VisibleRow {
                    doc_idx,
                    version_idx: None,
                });
                let doc = &state.docs[doc_idx];
                if !state.collapsed.contains(&doc.doc_key) {
                    for version_idx in 0..doc.versions.len() {
                        rows.push(VisibleRow {
                            doc_idx,
                            version_idx: Some(version_idx),
                        });
                    }
                }
            }
            let mut toggle_collapse: Option<String> = None;
            let mut toggle_check: Option<String> = None;
            let mut restore: Option<(String, u32, Option<PathBuf>)> = None;

            let scroll_area_rect = egui::Rect::from_min_max(
                egui::pos2(left_rect.left(), list_rect.top()),
                egui::pos2(left_rect.right(), left_rect.bottom()),
            );
            let mut list_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(scroll_area_rect)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            list_ui.set_clip_rect(scroll_area_rect.intersect(ui.clip_rect()));
            let scroll_output = egui::ScrollArea::vertical()
                .id_salt("backup_center_list")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .vertical_scroll_offset(state.scroll_y)
                .auto_shrink([false, false])
                .show(&mut list_ui, |ui| {
                    let rp = ui.painter().clone();
                    ui.set_width(list_rect.width());
                    if rows.is_empty() {
                        let tip = state
                            .error
                            .clone()
                            .unwrap_or_else(|| "没有符合条件的备份文档".to_string());
                        rp.text(
                            egui::pos2(
                                list_rect.center().x,
                                list_rect.top() + 48.0,
                            ),
                            egui::Align2::CENTER_TOP,
                            tip,
                            FontId::proportional(13.0),
                            pal.empty_tip,
                        );
                        return;
                    }
                    for row in rows {
                        let doc = &state.docs[row.doc_idx];
                        let is_sub = row.version_idx.is_some();
                        let version = row.version_idx.map(|vi| &doc.versions[vi]);
                        let version_no = version.map(|v| v.version_no).unwrap_or(0);
                        let (row_rect, row_resp) = ui.allocate_exact_size(
                            egui::vec2(list_rect.width(), 59.0),
                            if is_sub {
                                egui::Sense::click()
                            } else {
                                egui::Sense::hover()
                            },
                        );
                        if row_rect.bottom() < list_rect.top() - 10.0
                            || row_rect.top() > list_rect.bottom() + 10.0
                        {
                            continue;
                        }
                        let inner_row = egui::Rect::from_min_max(
                            egui::pos2(row_rect.left() + 24.0, row_rect.top()),
                            egui::pos2(row_rect.right() - 24.0, row_rect.bottom()),
                        );
                        let row_cy = inner_row.center().y;
                        let hovered = ui.rect_contains_pointer(row_rect)
                            && inner_row.contains(
                                ctx.input(|i| i.pointer.hover_pos()).unwrap_or(egui::Pos2::ZERO),
                            );
                        if hovered {
                            rp.rect_filled(inner_row, 0.0, pal.row_hover);
                        }
                        rp.line_segment(
                            [
                                egui::pos2(inner_row.left(), inner_row.bottom() - 0.5),
                                egui::pos2(inner_row.right(), inner_row.bottom() - 0.5),
                            ],
                            Stroke::new(1.0, pal.line),
                        );

                        // 折叠箭头
                        if !is_sub && !doc.versions.is_empty() {
                            let collapsed = state.collapsed.contains(&doc.doc_key);
                            let caret_rect = egui::Rect::from_center_size(
                                egui::pos2(inner_row.left(), row_cy),
                                egui::vec2(24.0, 30.0),
                            );
                            let caret_resp = ui.interact(
                                caret_rect,
                                egui::Id::unique(("backup_center_caret", &doc.doc_key)),
                                egui::Sense::click(),
                            );
                            if caret_resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let cx = inner_row.left();
                            let pts = if collapsed {
                                vec![
                                    egui::pos2(cx - 2.5, row_cy - 4.0),
                                    egui::pos2(cx - 2.5, row_cy + 4.0),
                                    egui::pos2(cx + 2.5, row_cy),
                                ]
                            } else {
                                vec![
                                    egui::pos2(cx - 4.0, row_cy - 2.5),
                                    egui::pos2(cx + 4.0, row_cy - 2.5),
                                    egui::pos2(cx, row_cy + 2.5),
                                ]
                            };
                            rp.add(egui::Shape::convex_polygon(
                                pts,
                                pal.caret,
                                Stroke::NONE,
                            ));
                            if caret_resp.clicked() {
                                toggle_collapse = Some(doc.doc_key.clone());
                            }
                        }

                        // 复选框（子行隐藏）
                        if !is_sub {
                            let cb_center = egui::pos2(inner_row.left() + 32.0, row_cy);
                            let cb_resp = ui.interact(
                                egui::Rect::from_center_size(cb_center, egui::vec2(26.0, 26.0)),
                                egui::Id::unique(("backup_center_check", &doc.doc_key)),
                                egui::Sense::click(),
                            );
                            if cb_resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            paint_checkbox(
                                &rp,
                                cb_center,
                                state.checked.contains(&doc.doc_key),
                                false,
                                cb_resp.hovered(),
                                &pal,
                            );
                            if cb_resp.clicked() {
                                toggle_check = Some(doc.doc_key.clone());
                            }
                        }

                        // Markdown 文件图标
                        let icon_rect = egui::Rect::from_min_size(
                            egui::pos2(inner_row.left() + 52.0, row_cy - 10.0),
                            egui::vec2(20.0, 20.0),
                        );
                        icons.paint_color_icon(ui, icon_rect, "arch:markdown");

                        // 文件名（超长省略）
                        let name_x = inner_row.left() + 82.0;
                        let name_max_w = ((inner_row.right() - 204.0 - 4.0) - name_x).max(24.0);
                        let name_font = FontId::proportional(13.0);
                        let name_galley = layout_ellipsis(
                            &rp,
                            &doc.name,
                            name_font,
                            pal.text_file,
                            name_max_w,
                        );
                        rp.galley(
                            egui::pos2(name_x, row_cy - name_galley.size().y * 0.5),
                            name_galley,
                            pal.text_file,
                        );

                        // 大小与时间列
                        if let Some(v) = version {
                            rp.text(
                                egui::pos2(size_x, row_cy),
                                egui::Align2::LEFT_CENTER,
                                format_size_short(v.raw_size),
                                FontId::proportional(13.0),
                                pal.text_sub,
                            );
                            rp.text(
                                egui::pos2(time_x, row_cy),
                                egui::Align2::LEFT_CENTER,
                                format_clock(v.timestamp),
                                FontId::proportional(13.0),
                                pal.text_time,
                            );
                        } else if let Some(latest) = doc.versions.first() {
                            rp.text(
                                egui::pos2(time_x, row_cy),
                                egui::Align2::LEFT_CENTER,
                                format_date(latest.timestamp),
                                FontId::proportional(13.0),
                                pal.text_time,
                            );
                        }

                        // 点击子行历史记录：恢复该版本
                        if is_sub && row_resp.clicked() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            if let Some(v) = version {
                                restore = Some((
                                    doc.doc_key.clone(),
                                    v.version_no,
                                    doc.path.clone(),
                                ));
                            }
                        } else if is_sub && row_resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let _ = version_no;
                    }
                    ui.add_space(14.0);
                });
            state.scroll_y = scroll_output.state.clamped_offset().y;
            let viewport_h = scroll_output.inner_rect.height();
            let content_h = scroll_output.content_size.y;
            let max_scroll = (content_h - viewport_h).max(0.0);
            if max_scroll > 0.5 && viewport_h > 1.0 {
                let track_rect = egui::Rect::from_min_max(
                    egui::pos2(left_rect.right() - 8.0, list_rect.top() + 4.0),
                    egui::pos2(left_rect.right() - 2.0, left_rect.bottom() - 4.0),
                );
                let track_h = track_rect.height();
                let thumb_h = (track_h * viewport_h / content_h)
                    .clamp(24.0, track_h);
                let travel = (track_h - thumb_h).max(1.0);
                let frac = (state.scroll_y / max_scroll).clamp(0.0, 1.0);
                let thumb_top = track_rect.top() + travel * frac;
                let thumb_rect = egui::Rect::from_min_max(
                    egui::pos2(track_rect.left(), thumb_top),
                    egui::pos2(track_rect.right(), thumb_top + thumb_h),
                );
                let scroll_resp = ui.interact(
                    track_rect,
                    ui.scope_id().with("backup_center_scrollbar"),
                    egui::Sense::click_and_drag(),
                );
                if scroll_resp.dragged() {
                    let delta = ctx.input(|i| i.pointer.delta());
                    state.scroll_y = (state.scroll_y + delta.y / travel * max_scroll)
                        .clamp(0.0, max_scroll);
                    ctx.request_repaint();
                } else if scroll_resp.clicked()
                    && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
                {
                    let click_y = (pos.y - track_rect.top() - thumb_h * 0.5)
                        .clamp(0.0, travel);
                    state.scroll_y = (click_y / travel * max_scroll).clamp(0.0, max_scroll);
                    ctx.request_repaint();
                }
                p.rect_filled(thumb_rect, 3.0, pal.scrollbar);
            }
            if let Some(key) = toggle_collapse {
                if !state.collapsed.remove(&key) {
                    state.collapsed.insert(key);
                }
                state.scroll_y = state.scroll_y.min(max_scroll.max(0.0));
            }
            if let Some(key) = toggle_check {
                if !state.checked.remove(&key) {
                    state.checked.insert(key);
                }
            }
            if let Some((key, version_no, path)) = restore {
                action.restore = Some((key, version_no, path));
            }
        });
    action
}

pub(super) fn paint_semibold_text(
    p: &egui::Painter,
    pos_top_left: egui::Pos2,
    text: &str,
    font: FontId,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    // 仿 CSS font-weight:600：同位置叠一层轻微偏移的字形，避免依赖额外字重。
    let galley = p.layout_no_wrap(text.to_string(), font.clone(), color);
    p.galley(pos_top_left, galley.clone(), color);
    p.galley(pos_top_left + egui::vec2(0.35, 0.0), galley.clone(), color);
    galley
}

fn paint_checkbox(
    p: &egui::Painter,
    center: egui::Pos2,
    checked: bool,
    partial: bool,
    hovered: bool,
    pal: &CenterPalette,
) {
    let rect = egui::Rect::from_center_size(center, egui::vec2(15.0, 15.0));
    if checked || partial {
        p.rect_filled(rect, 3.0, pal.blue_solid);
        p.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0, pal.blue_solid),
            egui::StrokeKind::Inside,
        );
        if partial {
            p.line_segment(
                [
                    egui::pos2(center.x - 3.5, center.y),
                    egui::pos2(center.x + 3.5, center.y),
                ],
                Stroke::new(1.7, Color32::WHITE),
            );
        } else {
            p.line_segment(
                [
                    egui::pos2(center.x - 4.0, center.y + 0.2),
                    egui::pos2(center.x - 1.2, center.y + 3.0),
                ],
                Stroke::new(1.7, Color32::WHITE),
            );
            p.line_segment(
                [
                    egui::pos2(center.x - 1.2, center.y + 3.0),
                    egui::pos2(center.x + 4.2, center.y - 2.8),
                ],
                Stroke::new(1.7, Color32::WHITE),
            );
        }
    } else {
        p.rect_filled(rect, 3.0, Color32::TRANSPARENT);
        p.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(
                1.0,
                if hovered {
                    pal.check_border_hover
                } else {
                    pal.check_border
                },
            ),
            egui::StrokeKind::Inside,
        );
    }
}

fn paint_magnifier(p: &egui::Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size / 7.0;
    let c = egui::pos2(center.x - 1.5 * s, center.y - 1.5 * s);
    p.circle_stroke(c, 4.6 * s * 0.875, Stroke::new(1.4, color));
    p.line_segment(
        [
            egui::pos2(c.x + 3.3 * s * 0.875, c.y + 3.3 * s * 0.875),
            egui::pos2(c.x + 6.6 * s * 0.875, c.y + 6.6 * s * 0.875),
        ],
        Stroke::new(1.4, color),
    );
}

fn paint_gear(p: &egui::Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size / 8.0;
    p.circle_stroke(center, 2.3 * s, Stroke::new(1.4, color));
    for i in 0..8 {
        let angle = std::f32::consts::FRAC_PI_4 * i as f32;
        let dir = egui::vec2(angle.cos(), angle.sin());
        p.line_segment(
            [
                center + dir * (5.0 * s),
                center + dir * (6.8 * s),
            ],
            Stroke::new(1.4, color),
        );
    }
}

fn paint_sun(p: &egui::Painter, center: egui::Pos2, r: f32, color: Color32) {
    let s = r / 8.0;
    p.circle_stroke(center, 3.0 * s, Stroke::new(1.4, color));
    for i in 0..8 {
        let angle = std::f32::consts::FRAC_PI_4 * i as f32;
        let dir = egui::vec2(angle.cos(), angle.sin());
        p.line_segment(
            [
                center + dir * (5.4 * s),
                center + dir * (6.8 * s),
            ],
            Stroke::new(1.4, color),
        );
    }
}

fn paint_moon(p: &egui::Painter, center: egui::Pos2, r: f32, color: Color32, bg: Color32) {
    // 月牙：实心圆挖掉右上偏移的背景圆，与原型 SVG path 视觉一致。
    let s = r / 6.5;
    p.circle_filled(
        egui::pos2(center.x - 0.8 * s, center.y + 0.4 * s),
        5.7 * s,
        color,
    );
    p.circle_filled(
        egui::pos2(center.x + 2.0 * s, center.y - 1.6 * s),
        5.5 * s,
        bg,
    );
}

fn layout_ellipsis(
    p: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let full = p.layout_no_wrap(text.to_string(), font.clone(), color);
    if full.size().x <= max_w || text.chars().count() <= 1 {
        return full;
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.len() > 1 {
        chars.pop();
        let mut candidate: String = chars.iter().collect();
        candidate.push('…');
        let g = p.layout_no_wrap(candidate, font.clone(), color);
        if g.size().x <= max_w {
            return g;
        }
    }
    p.layout_no_wrap("…".to_string(), font, color)
}

fn format_size_short(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        let kb = (bytes as f64 / 1024.0).round().max(1.0) as u64;
        format!("{kb} KB")
    } else {
        format!("{bytes} B")
    }
}

fn local_dt(timestamp: i64) -> Option<chrono::DateTime<chrono::Local>> {
    chrono::DateTime::from_timestamp(timestamp, 0).map(|dt| dt.with_timezone(&chrono::Local))
}

fn format_date(timestamp: i64) -> String {
    local_dt(timestamp)
        .map(|dt| dt.format("%Y/%m/%d").to_string())
        .unwrap_or_default()
}

fn format_clock(timestamp: i64) -> String {
    local_dt(timestamp)
        .map(|dt| dt.format("%H:%M").to_string())
        .unwrap_or_default()
}