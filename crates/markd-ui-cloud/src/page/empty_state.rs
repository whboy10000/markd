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
    let _ = in_list;
    let h = body_h.max(200.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let painter = ui.painter().clone();
    let cx = rect.center().x;
    let cy = rect.top() + h * 0.5 - 20.0;
    if loading {
        let sc = pos2(cx, cy);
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
            pos2(cx, cy + 32.0),
            Align2::CENTER_CENTER,
            "正在加载云端文件…",
            12.0,
            pal.muted,
            false,
        );
        ui.ctx().request_repaint();
        return;
    }
    let _ = folder_empty;
    let _ = can_operate;
    let search_like = search_active && !state.inline.search.trim().is_empty();
    let (title, sub, icon_kind) = if search_like {
        ("没有找到相关文件", "试试更换关键词或清空筛选条件", DIcon::Search)
    } else {
        match state.cloud_scope {
            CloudScope::Trash => ("回收站是空的", "删除的文件会先放在这里，可随时恢复", DIcon::Delete),
            CloudScope::Favorites => ("还没有收藏的文件", "点击文件右侧的星标即可收藏", DIcon::Star),
            _ => ("这里还没有文件", "点击「上传文件」或「新建文件夹」开始", DIcon::Folder),
        }
    };
    let icon_col = if pal.dark() {
        alpha(pal.muted, 150)
    } else {
        Color32::from_rgb(199, 209, 230)
    };
    let ir = Rect::from_center_size(pos2(cx, cy - 4.0), vec2(40.0, 40.0));
    paint_dicon(&painter, ir, icon_kind, icon_col, 1.7);
    paint_dtext(
        &painter,
        pos2(cx, cy + 32.0),
        Align2::CENTER_CENTER,
        title,
        13.0,
        pal.secondary,
        true,
    );
    paint_dtext(
        &painter,
        pos2(cx, cy + 51.0),
        Align2::CENTER_CENTER,
        sub,
        11.5,
        pal.muted,
        false,
    );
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
