//! 首页「Markd 云盘」整页（设计文档 7.1）。
//!
//! 视觉语言向首页其它云文件页看齐：顶部工具条 + 路径栏 + 列表；
//! 单击文件 = 秒开（走 `CloudUiState::open_file`），不弹下载框。

use egui::{Align, Color32, Layout, RichText, Ui};
use markd_core_cloud::model::{CloudFileMeta, OFFICIAL_PROVIDER_ID};
use markd_core_cloud::WorkspaceState;
use markd_core_theme::theme::Theme;

use crate::state::CloudUiState;

/// 页面里产生、需要主应用处理的动作。
#[derive(Clone, Debug)]
pub enum CloudPageAction {
    /// 打开设置窗口的「云盘」页（管理云盘提供方）。
    ManageProviders,
    /// 官方云盘「去登录」（主应用打开账号登录弹窗）。
    LoginOfficial,
    /// 云盘页打开了某个文件（主应用切换首页为编辑器）。
    None,
}

fn cloud_accent(theme: &Theme) -> Color32 {
    theme.accent
}

fn subtle_bg(theme: &Theme) -> Color32 {
    if theme.kind.is_dark() {
        Color32::from_rgb(32, 36, 48)
    } else {
        Color32::from_rgb(246, 247, 251)
    }
}

fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.1} MB", b / KB / KB)
    } else {
        format!("{:.2} GB", b / KB / KB / KB)
    }
}

/// 首页右侧的 Markd 云盘整页。
pub fn cloud_page(ui: &mut Ui, theme: &Theme, state: &mut CloudUiState) -> Vec<CloudPageAction> {
    let mut actions = Vec::new();
    // 惰性注入官方云盘登录态由主应用完成；这里只按已注入的状态渲染
    header_bar(ui, theme, state, &mut actions);
    ui.add_space(6.0);
    if let Some(err) = state.last_error.clone() {
        banner(ui, theme, Color32::from_rgb(209, 73, 73), &err, Some(&mut || {}));
        if ui.small_button("知道了").clicked() {
            state.last_error = None;
        }
        ui.add_space(4.0);
    }
    if let Some(notice) = state.last_notice.clone() {
        if !notice.is_empty() {
            ui.horizontal(|ui| {
                ui.label(RichText::new("✓").color(Color32::from_rgb(16, 174, 96)).strong());
                ui.label(RichText::new(&notice).color(theme.dim).small());
            });
            ui.add_space(4.0);
        }
    }

    // 未登录（官方云盘）
    if state.is_official_active() && state.official.is_none() {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Markd 云盘").size(20.0).strong().color(theme.text));
            ui.add_space(6.0);
            ui.label(
                RichText::new("登录账号后，文档可同步到云端并在多台设备间秒开。\n也可以先添加自己的云盘（NAS / 云服务器 / S3 兼容存储）。")
                    .color(theme.dim),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 220.0).max(0.0) / 2.0);
                if ui.button(RichText::new("登录 Markd 账号").color(Color32::WHITE)).clicked() {
                    actions.push(CloudPageAction::LoginOfficial);
                }
                if ui.button("管理云盘提供方…").clicked() {
                    actions.push(CloudPageAction::ManageProviders);
                }
            });
        });
        return actions;
    }

    // 用户云目录尚未初始化 → 引导
    let ws = state.workspace.get(state.active_id()).cloned();
    let not_ready = matches!(ws, None | Some(WorkspaceState::NotInitialized))
        || (state.is_official_active() && ws.is_none());
    if not_ready && !state.is_official_active() {
        ui.add_space(20.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(format!("「{}」还没有初始化用户云目录", state.active_name()))
                    .size(16.0)
                    .strong()
                    .color(theme.text),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("初始化后会在你的云盘存储里创建专属目录（notes / assets / .markd），之后所有上传下载都在这里进行。")
                    .color(theme.dim),
            );
            ui.add_space(10.0);
            if ui
                .add_enabled(!state.initializing, egui::Button::new(if state.initializing { "正在初始化…" } else { "初始化用户云目录" }))
                .clicked()
            {
                state.init_workspace();
            }
            ui.add_space(6.0);
            ui.label(RichText::new(format!("位置：{}", cloud_dir_hint(state))).small().color(theme.dim));
        });
        return actions;
    }
    if let Some(WorkspaceState::OccupiedByOther { existing_account }) = &ws {
        banner(
            ui,
            theme,
            Color32::from_rgb(209, 73, 73),
            &format!("这个云目录已被账号 {existing_account} 占用，请更换用户目录名后重新初始化。"),
            None,
        );
        return actions;
    }

    path_bar(ui, theme, state);
    ui.add_space(6.0);
    list_area(ui, theme, state);
    actions
}

fn cloud_dir_hint(state: &CloudUiState) -> String {
    if state.is_official_active() {
        format!("官方云盘 · 账号独立目录 · 设备 {}", state.device_id())
    } else {
        match state.providers.iter().find(|(c, _)| c.id == state.active_id()) {
            Some((cfg, _)) => {
                let (prefix, user_dir) = cfg.prefix_parts();
                match &cfg.kind {
                    markd_core_cloud::ProviderKind::LocalDir { root, .. } => {
                        format!("{}/{}/users/{}/notes", root.trim_end_matches('/'), prefix, user_dir)
                    }
                    markd_core_cloud::ProviderKind::WebDav { endpoint, root, .. } => {
                        format!("{}/{}/{}/users/{}/notes", endpoint.trim_end_matches('/'), root.trim_matches('/'), prefix, user_dir)
                    }
                    markd_core_cloud::ProviderKind::S3 { endpoint, bucket, .. } => {
                        format!("s3://{bucket}/{prefix}/users/{user_dir}/notes  ({endpoint})")
                    }
                    markd_core_cloud::ProviderKind::Sftp { endpoint, root, .. } => {
                        format!("{}/{}/{}/users/{}/notes", endpoint, root.trim_matches('/'), prefix, user_dir)
                    }
                    markd_core_cloud::ProviderKind::Official { .. } => String::new(),
                }
            }
            None => String::new(),
        }
    }
}

fn header_bar(ui: &mut Ui, theme: &Theme, state: &mut CloudUiState, actions: &mut Vec<CloudPageAction>) {
    ui.horizontal(|ui| {
        // 当前云盘下拉
        let mut options: Vec<(String, String)> = vec![(OFFICIAL_PROVIDER_ID.to_string(), "Markd 官方云盘".to_string())];
        for (c, _) in &state.providers {
            options.push((c.id.clone(), c.name.clone()));
        }
        let cur = state.active_id().to_string();
        let cur_name = state.active_name();
        egui::ComboBox::from_id_salt("cloud_active_provider")
            .selected_text(RichText::new(cur_name).strong().color(theme.text))
            .width(170.0)
            .show_ui(ui, |ui| {
                for (id, name) in &options {
                    if ui.selectable_label(*id == cur, name).clicked() {
                        // 切换走 cfg 由调用方同步；这里用文案变量暂存，主应用会读 cloud_active_pending
                        state.active_pending = Some(id.clone());
                    }
                }
                ui.separator();
                if ui.button("管理云盘提供方…").clicked() {
                    actions.push(CloudPageAction::ManageProviders);
                }
            });

        if state.is_official_active() {
            if let Some(q) = &state.quota {
                ui.label(
                    RichText::new(format!(
                        "{} / {}",
                        human_size(q.bytes_used),
                        q.quota_bytes.map(human_size).unwrap_or_else(|| "不限量".to_string())
                    ))
                        .small()
                        .color(theme.dim),
                );
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // 同步状态胶囊
            let (text, color) = if state.syncing || state.uploading > 0 {
                ("⟳ 同步中".to_string(), cloud_accent(theme))
            } else if state.sync_state.pending_uploads + state.sync_state.pending_downloads > 0 {
                (
                    format!(
                        "⟳ 待同步 {}",
                        state.sync_state.pending_uploads + state.sync_state.pending_downloads
                    ),
                    cloud_accent(theme),
                )
            } else if state.sync_state.offline {
                ("离线".to_string(), theme.dim)
            } else {
                ("✓ 已同步".to_string(), Color32::from_rgb(16, 174, 96))
            };
            ui.label(RichText::new(text).small().color(color));
            if ui.button("立即同步").clicked() {
                state.sync_now();
            }
            if ui.button("刷新").clicked() {
                state.refresh();
            }
        });
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("＋ 新建文件夹").clicked() {
            state.inline.new_folder = Some(String::new());
        }
        if ui.button("上传文件").clicked() {
            if let Some(files) = rfd::FileDialog::new()
                .add_filter("Markdown", &["md", "markdown"])
                .pick_files()
            {
                for f in files {
                    state.upload_file(f);
                }
            }
        }
        if ui.button("上传文件夹").clicked() {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                state.upload_dir(dir);
            }
        }
        if state.uploading > 0 {
            ui.label(RichText::new(format!("上传中 ×{}", state.uploading)).small().color(cloud_accent(theme)));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let hint = "搜索当前目录";
            let resp = ui.add(
                egui::TextEdit::singleline(&mut state.inline.search)
                    .hint_text(hint)
                    .desired_width(160.0),
            );
            let _ = resp;
        });
    });
    // 新建文件夹输入行
    if let Some(name) = state.inline.new_folder.clone() {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("文件夹名：");
            let mut buf = name;
            let resp = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(200.0));
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            state.inline.new_folder = Some(buf.clone());
            if ui.button("创建").clicked() || enter {
                let trimmed = buf.trim().to_string();
                if !trimmed.is_empty() {
                    state.create_folder(trimmed);
                } else {
                    state.inline.new_folder = None;
                }
            }
            if ui.button("取消").clicked() {
                state.inline.new_folder = None;
            }
        });
    }
}

fn path_bar(ui: &mut Ui, theme: &Theme, state: &mut CloudUiState) {
    ui.horizontal(|ui| {
        let root_label = format!("{} / 笔记", state.active_name());
        let mut target: Option<String> = None;
        if ui.selectable_label(state.cwd.is_empty(), RichText::new(root_label).strong().color(theme.text)).clicked() && !state.cwd.is_empty() {
            target = Some(String::new());
        }
        let cwd = state.cwd.clone();
        let mut acc = String::new();
        for seg in cwd.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            ui.label(RichText::new("/").color(theme.dim));
            let is_last = acc.len() == cwd.len();
            if ui
                .selectable_label(is_last, RichText::new(seg).color(if is_last { theme.text } else { theme.accent }))
                .clicked()
                && !is_last
            {
                target = Some(acc.clone());
            }
        }
        if let Some(t) = target {
            state.enter_dir(t);
        }
    });
}

fn list_area(ui: &mut Ui, theme: &Theme, state: &mut CloudUiState) {
    if state.listing && state.files.is_empty() {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("正在加载云盘文件…").color(theme.dim));
        });
        return;
    }
    let filter = state.inline.search.trim().to_lowercase();
    let files: Vec<CloudFileMeta> = state
        .files
        .iter()
        .filter(|f| filter.is_empty() || f.name.to_lowercase().contains(&filter))
        .cloned()
        .collect();

    // 返回上一级
    if !state.cwd.is_empty() {
        ui.horizontal(|ui| {
            if ui.button("⬆ 返回上一级").clicked() {
                state.go_up();
            }
        });
        ui.add_space(2.0);
    }

    if files.is_empty() {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("这个文件夹还是空的").size(15.0).color(theme.text));
            ui.add_space(4.0);
            ui.label(RichText::new("点击上方「上传文件」把本地 Markdown 同步到云盘，或直接把文件拖进来。").small().color(theme.dim));
        });
        return;
    }

    let mut open_id: Option<String> = None;
    let mut enter_id: Option<String> = None;
    let mut delete_id: Option<String> = None;
    let mut version_req: Option<(String, i64)> = None;
    let header_bg = subtle_bg(theme);
    // 列表头
    egui::Frame::new().fill(header_bg).inner_margin(egui::Margin::symmetric(10, 5)).corner_radius(6.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add_sized([ui.available_width() * 0.44, 18.0], egui::Label::new(RichText::new("名称").small().color(theme.dim)));
            ui.add_sized([90.0, 18.0], egui::Label::new(RichText::new("大小").small().color(theme.dim)));
            ui.add_sized([150.0, 18.0], egui::Label::new(RichText::new("修改时间").small().color(theme.dim)));
            ui.label(RichText::new("状态 / 操作").small().color(theme.dim));
        });
    });
    ui.add_space(2.0);

    egui::ScrollArea::vertical().id_salt("cloud_page_list").auto_shrink([false, false]).show(ui, |ui| {
        for f in &files {
            let is_dir = f.is_dir();
            ui.horizontal(|ui| {
                let icon = if is_dir { "📁" } else { "📄" };
                let name_w = (ui.available_width() * 0.44).max(160.0);
                // 名称（点击：目录进入 / 文件秒开）
                let renamed = state.inline.rename.clone().filter(|(id, _)| *id == f.file_id);
                if let Some((_, cur)) = renamed {
                    let mut buf = cur;
                    let resp = ui.add(egui::TextEdit::singleline(&mut buf).desired_width(name_w - 80.0));
                    resp.request_focus();
                    state.inline.rename = Some((f.file_id.clone(), buf.clone()));
                    if ui.small_button("确定").clicked() {
                        let t = buf.trim().to_string();
                        if !t.is_empty() {
                            state.rename_entry(&f.file_id, t);
                        } else {
                            state.inline.rename = None;
                        }
                    }
                    if ui.small_button("取消").clicked() {
                        state.inline.rename = None;
                    }
                } else {
                    let progress = state.progress.get(&f.file_id).copied();
                    let pending = state.pending_open.contains_key(&f.file_id);
                    let label = if is_dir {
                        format!("{icon} {}", f.name)
                    } else if let Some((done, total)) = progress {
                        let pct = total.filter(|t| *t > 0).map(|t| done as f64 / t as f64 * 100.0).unwrap_or(0.0);
                        format!("{icon} {}   ↓ {:.0}%", f.name, pct)
                    } else if pending {
                        format!("{icon} {}   ☁ 正在打开…", f.name)
                    } else {
                        format!("{icon} {}", f.name)
                    };
                    let resp = ui.add_sized(
                        [name_w, 24.0],
                        egui::Label::new(RichText::new(label).color(theme.text)).sense(egui::Sense::click()),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        if is_dir {
                            enter_id = Some(f.file_id.clone());
                        } else {
                            open_id = Some(f.file_id.clone());
                        }
                    }
                    resp.on_hover_text(if is_dir { "点击进入文件夹" } else { "点击直接打开（已缓存秒开，未缓存首段优先下载）" });
                }
                // 大小
                let size_text = if is_dir { "—".to_string() } else { human_size(f.size) };
                ui.add_sized([90.0, 20.0], egui::Label::new(RichText::new(size_text).small().color(theme.dim)));
                // 修改时间
                ui.add_sized([150.0, 20.0], egui::Label::new(RichText::new(fmt_time(f.updated_at_ms)).small().color(theme.dim)));
                // 状态
                if !is_dir {
                    if state.cached_ids.contains(&f.file_id) {
                        ui.label(RichText::new("⬇ 已缓存").small().color(Color32::from_rgb(16, 174, 96)));
                    } else {
                        ui.label(RichText::new("☁ 仅云端").small().color(theme.dim));
                    }
                }
                // 操作
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let confirm = state.inline.delete_confirm.as_deref() == Some(f.file_id.as_str());
                    if confirm {
                        if ui.small_button(RichText::new("确认删除").color(Color32::from_rgb(209, 73, 73))).clicked() {
                            delete_id = Some(f.file_id.clone());
                        }
                        if ui.small_button("取消").clicked() {
                            state.inline.delete_confirm = None;
                        }
                    } else {
                        if ui.small_button("删除").clicked() {
                            state.inline.delete_confirm = Some(f.file_id.clone());
                        }
                        if ui.small_button("重命名").clicked() {
                            state.inline.rename = Some((f.file_id.clone(), f.name.clone()));
                        }
                        if !is_dir && ui.small_button("下载到…").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                state.download_to(&f.file_id, dir);
                            }
                        }
                        if !is_dir && f.rev > 1 && ui.small_button("历史版本").clicked() {
                            let prev = f.rev - 1;
                            version_req = Some((f.file_id.clone(), prev));
                        }
                    }
                });
            });
            ui.separator();
        }
    });

    if let Some(id) = enter_id {
        if let Some(f) = files.iter().find(|f| f.file_id == id) {
            let rel = if state.cwd.is_empty() {
                f.name.clone()
            } else {
                format!("{}/{}", state.cwd, f.name)
            };
            state.enter_dir(rel);
        }
    }
    if let Some(id) = open_id {
        state.open_file(&id);
    }
    if let Some(id) = delete_id {
        state.delete_entry(&id);
    }
    if let Some((id, rev)) = version_req {
        state.read_version(&id, rev);
    }

    // 版本预览浮层
    if let Some((fid, rev, text)) = state.version_preview.clone() {
        let mut open = true;
        egui::Window::new(format!("历史版本 r{rev}"))
            .id(egui::Id::new("cloud_version_preview"))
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
        }
        let _ = fid;
    }
}

fn banner(ui: &mut Ui, theme: &Theme, color: Color32, text: &str, _cb: Option<&mut dyn FnMut()>) {
    egui::Frame::new()
        .fill(color.gamma_multiply(if theme.kind.is_dark() { 0.25 } else { 0.12 }))
        .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.5)))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .corner_radius(6.0)
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(if theme.kind.is_dark() { Color32::from_rgb(255, 200, 200) } else { color }));
        });
}

fn fmt_time(ms: i64) -> String {
    use chrono::TimeZone;
    if ms <= 0 {
        return "—".to_string();
    }
    let dt = chrono::Local.timestamp_millis_opt(ms).single();
    match dt {
        Some(d) => d.format("%Y-%m-%d %H:%M").to_string(),
        None => "—".to_string(),
    }
}
