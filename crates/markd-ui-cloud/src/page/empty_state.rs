//! 云盘卡片内的加载 / 空态 / 搜索无结果占位。

use super::style::*;
use super::*;

/// 卡片内空态 / 加载态（列表 / 网格共用）。
pub(super) fn drive_empty_state(
    ui: &mut Ui,
    pal: &DrivePal,
    loading: bool,
    folder_empty: bool,
    search_active: bool,
    body_h: f32,
    in_list: bool,
    state: &mut CloudUiState,
    can_operate: bool,
    blank_menu_at: &mut Option<Pos2>,
) {
    let w = ui.available_width();
    let h = if in_list {
        (body_h - 4.0).max(200.0)
    } else {
        (body_h - 4.0).max(200.0)
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let painter = ui.painter().clone();
    let cy = rect.top() + (h * 0.36).min(150.0);
    if loading {
        let sc = pos2(rect.center().x, cy);
        painter.circle_stroke(sc, 11.0, Stroke::new(2.0, pal.border_strong));
        let t = ui.input(|i| i.time) as f32;
        let start = t * 3.2;
        let mut pts = Vec::new();
        for i in 0..=18 {
            let a = start + std::f32::consts::TAU * 0.72 * i as f32 / 18.0;
            pts.push(pos2(sc.x + a.cos() * 11.0, sc.y + a.sin() * 11.0));
        }
        painter.add(egui::Shape::line(pts, Stroke::new(2.0, pal.primary)));
        paint_dtext(
            &painter,
            pos2(rect.center().x, cy + 38.0),
            Align2::CENTER_CENTER,
            "正在加载…",
            13.0,
            pal.muted,
            false,
        );
        return;
    }
    if folder_empty && !search_active {
        let ir = Rect::from_center_size(pos2(rect.center().x, cy), vec2(54.0, 54.0));
        let chip = ir.expand(12.0);
        painter.rect_filled(chip, CornerRadius::same(16), pal.primary_soft);
        paint_dicon(&painter, ir, DIcon::Folder, pal.primary, 1.6);
        paint_dtext(
            &painter,
            pos2(rect.center().x, cy + 58.0),
            Align2::CENTER_CENTER,
            "这个文件夹还是空的",
            15.0,
            pal.text,
            true,
        );
        paint_dtext(
            &painter,
            pos2(rect.center().x, cy + 82.0),
            Align2::CENTER_CENTER,
            "把本地 Markdown 上传到云盘，或点击上方按钮开始",
            12.5,
            pal.muted,
            false,
        );
        let _ = can_operate;
        let _ = state;
    } else {
        let ir = Rect::from_center_size(pos2(rect.center().x, cy), vec2(28.0, 28.0));
        paint_dicon(&painter, ir, DIcon::Search, alpha(pal.muted, 128), 2.0);
        paint_dtext(
            &painter,
            pos2(rect.center().x, cy + 30.0),
            Align2::CENTER_CENTER,
            "没有找到匹配的文件",
            12.5,
            pal.muted,
            false,
        );
    }
    if resp.secondary_clicked() {
        *blank_menu_at = resp
            .interact_pointer_pos()
            .or_else(|| ui.ctx().pointer_latest_pos());
    }
}

pub(super) fn cloud_dir_hint(state: &CloudUiState) -> String {
    if state.is_official_active() {
        format!("官方云盘 · 账号独立目录 · 设备 {}", state.device_id())
    } else {
        match state
            .providers
            .iter()
            .find(|(c, _)| c.id == state.active_id())
        {
            Some((cfg, _)) => {
                let (prefix, user_dir) = cfg.prefix_parts();
                match &cfg.kind {
                    markd_core_cloud::ProviderKind::LocalDir { root, .. } => {
                        format!(
                            "{}/{}/users/{}/notes",
                            root.trim_end_matches('/'),
                            prefix,
                            user_dir
                        )
                    }
                    markd_core_cloud::ProviderKind::WebDav { endpoint, root, .. } => {
                        format!(
                            "{}/{}/{}/users/{}/notes",
                            endpoint.trim_end_matches('/'),
                            root.trim_matches('/'),
                            prefix,
                            user_dir
                        )
                    }
                    markd_core_cloud::ProviderKind::S3 {
                        endpoint, bucket, ..
                    } => {
                        format!("s3://{bucket}/{prefix}/users/{user_dir}/notes  ({endpoint})")
                    }
                    markd_core_cloud::ProviderKind::Sftp { endpoint, root, .. } => {
                        format!(
                            "{}/{}/{}/users/{}/notes",
                            endpoint,
                            root.trim_matches('/'),
                            prefix,
                            user_dir
                        )
                    }
                    markd_core_cloud::ProviderKind::Official { .. } => String::new(),
                }
            }
            None => String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// 云功能设置弹窗（文档云同步 / 同步文件夹）
// 视觉按设计稿 cloud-settings.html 1:1 还原：浅色主题取设计稿色值，深色主题沿用同结构暗色映射。
// ---------------------------------------------------------------------------
