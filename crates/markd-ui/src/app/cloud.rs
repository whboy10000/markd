//! Markd 云盘在 MarkdApp 里的宿主适配：登录态注入、事件轮询、页面跳转与命令。

use super::*;
use markd_ui_cloud::{CloudAiFileAction, CloudUiEvent, OfficialAuth};

fn cloud_device_name() -> String {
    std::env::var("HOSTNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| std::env::consts::OS.to_string())
}

impl MarkdApp {
    /// 官方云盘服务地址：配置里填了用配置，否则跟当前登录账号的后端地址一致。
    fn official_base_url(&self) -> String {
        let from_cfg = self
            .config
            .cloud_official_base_url
            .trim()
            .trim_end_matches('/')
            .to_string();
        if !from_cfg.is_empty() {
            return from_cfg;
        }
        self.account
            .account
            .as_ref()
            .map(|a| a.base_url.trim_end_matches('/').to_string())
            .unwrap_or_default()
    }

    /// 每帧调用：注入登录态、对齐配置、消化后台事件。
    pub(super) fn cloud_poll(&mut self, ctx: &egui::Context) {
        // 1) 官方云盘登录态：access token 快过期时先静默续期，避免带着过期凭证请求报 401。
        let refreshed = self.account.take_cloud_token_refreshed();
        let token_ready = self.account.ensure_cloud_token(ctx);
        let base = self.official_base_url();
        // 把最新登录态同步给设置页的「官方云盘测试连接与同步」按钮。
        self.settings.cloud_panel.set_official_context(
            base.clone(),
            self.account
                .account
                .as_ref()
                .map(|a| a.tokens.access_token.clone()),
            self.cloud.device_id().to_string(),
        );
        let has_account = self.account.account.is_some();
        if token_ready || !has_account || base.is_empty() {
            let auth = match (&self.account.account, base.is_empty()) {
                (Some(a), false) => Some(OfficialAuth {
                    base_url: base,
                    token: a.tokens.access_token.clone(),
                    account_id: format!("user:{}", a.user.id),
                    device_name: cloud_device_name(),
                }),
                _ => None,
            };
            self.cloud.set_official_auth(auth);
        }
        if refreshed {
            if self.cloud.is_official_primary() || self.cloud.is_official_active() {
                self.cloud.clear_auth_error();
                if self.cloud.official.is_some() {
                    // token 已轮换：重新注册后立即拉一次状态与文件列表，衔接刚才中断的操作。
                    self.cloud.refresh();
                }
            }
            ctx.request_repaint();
        }
        // 1.5) 首页「云功能设置」里切换了文档云同步 / 同步间隔：写回配置并持久化
        if let Some((enabled, auto, interval_secs, sync_folder)) = self.cloud.take_doc_sync_prefs()
        {
            self.config.cloud_sync_enabled = enabled;
            self.config.cloud_auto_sync = auto;
            self.config.cloud_doc_sync_interval_secs = interval_secs;
            self.config.cloud_doc_sync_folder = sync_folder;
            self.config.save();
            ctx.request_repaint();
        }
        // 2) 首页下拉里切换了云盘
        if let Some(id) = self.cloud.take_active_pending() {
            // 云盘页下拉只切换「查看哪个云盘」，不改变主云盘与自动同步目标。
            self.cloud.set_active(&id, &mut self.config);
            ctx.request_repaint();
        }
        // 3) 设置页里改了「当前云盘」
        self.cloud.sync_from_config(&mut self.config);
        // 4) 后台事件
        let events = self.cloud.poll(ctx);
        // 4.5) 本地文档周期自动云同步：到点检查打开 / 保存过的本地文档，有改动就静默上传。
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        if let Some(wait) = self.cloud.tick_local_doc_auto_sync(now_ms) {
            ctx.request_repaint_after(wait);
        }
        for ev in events {
            match ev {
                CloudUiEvent::AiFile {
                    path,
                    name,
                    file_id,
                    action,
                } => {
                    // 云盘右键 AI 只作用于本地已校验的副本：打开本地文档后再发指令。
                    self.open_file(path.clone());
                    let prompt = match action {
                        CloudAiFileAction::Summarize => format!(
                            "请总结本地文档《{name}》的核心要点，按 3–6 条列出，并说明文档结构；只做回答，不要修改文档或自动写回云盘。"
                        ),
                        CloudAiFileAction::OrganizeTitleAndTags => format!(
                            "请整理本地文档《{name}》的标题与标签：优化标题层级与措辞，并在 Front Matter 中补充/规范 `tags` 字段（保留已有有效标签，使用简洁的短标签）。必须通过 markd_apply_changeset（mode=propose）提交变更提案，由用户接受并保存后走现有云同步；不要直接覆盖全文，不要直接上传或修改云端。"
                        ),
                    };
                    self.launch_markd_ai_prompt(prompt);
                    let event = markd_acp::audit::event("cloud", "ok")
                        .action(action.action_key())
                        .target(format!("{file_id} {name}"));
                    self.markd_ai_acp.record_audit(&event);
                }
                CloudUiEvent::OpenRequested {
                    path, from_cache, ..
                } => {
                    self.open_file(path);
                    if !from_cache {
                        self.pending_notice = Some("已从云端打开（首段优先加载）".into());
                    }
                }
                CloudUiEvent::Downloaded { path, .. } => {
                    self.pending_notice = Some(format!("已下载到 {}", path.display()));
                }
                CloudUiEvent::Synced {
                    uploaded,
                    conflicts,
                    errors,
                    ..
                } => {
                    if !conflicts.is_empty() {
                        self.pending_notice = Some(format!(
                            "云端有并发修改：已生成 {} 份冲突副本",
                            conflicts.len()
                        ));
                    } else if uploaded > 0 && errors.is_empty() {
                        // 云盘工作副本保存后自动推送成功：同步更新对应标签页的绿色对齐态。
                        let aligned: Vec<(u64, u64)> = (0..self.tabs.len())
                            .filter(|&i| {
                                if self.tabs[i].kind != TabKind::Document || self.tab_dirty(i) {
                                    return false;
                                }
                                self.tabs[i]
                                    .path
                                    .as_ref()
                                    .is_some_and(|p| self.cloud.cloud_file_of_path(p).is_some())
                            })
                            .map(|i| (self.tabs[i].uid, self.tab_doc_rev(i)))
                            .collect();
                        for (uid, rev) in aligned {
                            self.cloud.mark_tab_aligned(uid, rev, true);
                        }
                    }
                }
                CloudUiEvent::DocUploaded {
                    name, ok, message, ..
                } => {
                    if ok {
                        if let Some(m) = message {
                            self.pending_notice = Some(format!("「{name}」已上传到主云盘，{m}"));
                        } else {
                            self.pending_notice = Some(format!("已上传到云端：{name}"));
                        }
                    } else {
                        self.pending_notice = Some(format!(
                            "上传到云端失败：{}",
                            message.unwrap_or_else(|| name.clone())
                        ));
                    }
                    ctx.request_repaint();
                }
                CloudUiEvent::AutoSyncPartial {
                    local_path,
                    hash,
                    message,
                } => {
                    let target = std::path::Path::new(&local_path);
                    if let Some(i) = self.tabs.iter().position(|t| {
                        t.kind == TabKind::Document
                            && t.path.as_ref().is_some_and(|p| {
                                p == target
                                    || p.to_string_lossy() == local_path
                                    || p.canonicalize()
                                        .ok()
                                        .zip(target.canonicalize().ok())
                                        .is_some_and(|(a, b)| a == b)
                            })
                    }) {
                        let uid = self.tabs[i].uid;
                        let rev = self.tab_doc_rev(i);
                        let dirty = self.tab_dirty(i);
                        let content = self.tab_doc_source(i);
                        let matched = self.cloud.mark_tab_partial_if_hash(
                            uid,
                            rev,
                            content.as_bytes(),
                            &hash,
                            &message,
                        );
                        if !matched && !dirty {
                            if let Some(path) = self.tabs[i].path.clone() {
                                self.cloud.mark_tab_partial_if_file_hash(
                                    uid, rev, &path, &hash, &message,
                                );
                            }
                        }
                    }
                    self.pending_notice = Some(message);
                    ctx.request_repaint();
                }
                CloudUiEvent::BackupPartial { name, message } => {
                    self.pending_notice = Some(format!("「{name}」{message}"));
                    ctx.request_repaint();
                }
                CloudUiEvent::AutoSynced { local_path, hash } => {
                    // 本地文档自动同步成功：对应标签页仍开着且内容就是刚上传的版本时，
                    // 云朵转为持续绿色；若期间又改过（哈希不一致），保持默认色。
                    let target = std::path::Path::new(&local_path);
                    if let Some(i) = self.tabs.iter().position(|t| {
                        t.kind == TabKind::Document
                            && t.path.as_ref().is_some_and(|p| {
                                p == target
                                    || p.to_string_lossy() == local_path
                                    || p.canonicalize()
                                        .ok()
                                        .zip(target.canonicalize().ok())
                                        .is_some_and(|(a, b)| a == b)
                            })
                    }) {
                        let uid = self.tabs[i].uid;
                        let rev = self.tab_doc_rev(i);
                        let dirty = self.tab_dirty(i);
                        let content = self.tab_doc_source(i);
                        let matched = self.cloud.mark_tab_aligned_if_hash(
                            uid,
                            rev,
                            content.as_bytes(),
                            &hash,
                            true,
                        );
                        if !matched && !dirty {
                            if let Some(path) = self.tabs[i].path.clone() {
                                self.cloud
                                    .mark_tab_aligned_if_file_hash(uid, rev, &path, &hash, true);
                            }
                        }
                    }
                    ctx.request_repaint();
                }
                CloudUiEvent::WorkspaceInit {
                    provider_id,
                    ok,
                    message,
                } => {
                    self.settings.cloud_panel.on_workspace_init(
                        &provider_id,
                        ok,
                        message.as_deref(),
                    );
                    ctx.request_repaint();
                }
                CloudUiEvent::AuthExpired { .. } => {
                    // 官方云盘凭证过期：静默换新 token，不弹红色错误条 / 通知。
                    self.account.force_refresh_cloud_token(ctx);
                    self.cloud.clear_auth_error();
                    ctx.request_repaint();
                }
                CloudUiEvent::Error { op, message } => {
                    if op != "list" && op != "init_workspace" && op != "workspace" {
                        self.pending_notice = Some(format!("云盘：{message}"));
                    }
                }
            }
        }
        self.cloud.prune_tab_uploads();
        markd_ui_cloud::tab_upload_dialog(ctx, &self.theme, &mut self.icons, &mut self.cloud);
        if self.cloud.tab_upload_animating() || self.cloud.refresh_animating() {
            // 标签页云朵的呼吸 / 变绿动画、云盘刷新旋转与列表淡入需要逐帧推进
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        } else if self.cloud.wants_repaint() {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
    }

    /// 云盘页面拖入 Markdown 文件后的三选一弹窗，并按用户选择执行。
    pub(super) fn show_cloud_drop_choice(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.cloud_drop_choice.take() else {
            return;
        };
        let choice = super::dialogs::cloud_drop_choice::show_cloud_drop_choice(
            ctx,
            &self.theme,
            &mut self.icons,
            &dialog,
        );
        use super::dialogs::cloud_drop_choice::CloudDropChoice;
        match choice {
            CloudDropChoice::None => {
                self.cloud_drop_choice = Some(dialog);
            }
            CloudDropChoice::Cancel => {}
            CloudDropChoice::Open => {
                for path in dialog.paths {
                    self.open_dropped_markdown(path);
                }
            }
            CloudDropChoice::UploadOnly => {
                if let Some(reason) = self.cloud.upload_block_reason() {
                    self.notify(ctx, reason.to_string());
                } else {
                    let count = dialog.paths.len();
                    for path in dialog.paths {
                        self.cloud.upload_file(path);
                    }
                    self.status = if count > 1 {
                        format!("正在上传 {count} 个文件到云盘…")
                    } else {
                        "正在上传到云盘…".to_string()
                    };
                }
            }
            CloudDropChoice::UploadAndOpen => {
                for path in dialog.paths {
                    self.upload_and_open_dropped(path);
                }
            }
        }
        ctx.request_repaint();
    }

    /// 上传并打开：打开本地文档后立即用标签页的上传通道传到当前云盘，
    /// 这样能回填本地文档映射、成功后云朵直接显示绿色对齐状态。
    pub(super) fn upload_and_open_dropped(&mut self, path: PathBuf) {
        let block_reason = self.cloud.upload_block_reason();
        self.open_dropped_markdown(path.clone());
        if let Some(reason) = block_reason {
            // 文件照常打开，但云盘未就绪：明确提示为什么没有上传。
            self.pending_notice = Some(reason.to_string());
            return;
        }
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| t.kind == TabKind::Document && t.path.as_deref() == Some(path.as_path()))
        {
            self.upload_tab_to_cloud(i);
        } else if self.loading_doc.as_ref().is_some_and(|j| j.path == path) {
            // 超大文档走后台加载 + 进度条：等标签页挂好后再发起上传。
            self.pending_cloud_upload_after_open = Some(path);
        }
    }

    /// 标签页小云按钮：把当前标签页的文档上传到当前云盘。
    pub(super) fn upload_tab_to_cloud(&mut self, tab_idx: usize) {
        let Some(tab) = self.tabs.get(tab_idx) else {
            return;
        };
        if tab.kind != TabKind::Document {
            return;
        }
        let uid = tab.uid;
        let doc_rev = self.tab_doc_rev(tab_idx);
        if let Some(notice) = self.cloud.is_read_only_notice() {
            self.pending_notice = Some(notice.to_string());
            return;
        }
        if self.cloud.is_official_primary() && self.cloud.official.is_none() {
            self.pending_notice = Some("请先登录 Markd 账号，或切换到自定义云盘后再上传".into());
            return;
        }
        let name = match &tab.path {
            Some(p) => match p.file_name() {
                Some(n) => n.to_string_lossy().to_string(),
                None => format!("{}.md", self.tab_display_label(tab_idx)),
            },
            None => format!("{}.md", self.tab_display_label(tab_idx)),
        };
        let data = self.doc.source().into_bytes();
        // 从云端打开的工作副本：记录 (provider_id, file_id)，上传时更新原文件而不是同名新建
        let source = tab
            .path
            .as_ref()
            .and_then(|p| self.cloud.file_id_for_path(p));
        // 本地文档：带上本机路径，手动上传成功后回填映射，后续自动同步继续更新同一份云端文件
        let local_path = if source.is_none() {
            tab.path.as_ref().map(|p| p.to_string_lossy().to_string())
        } else {
            None
        };
        self.cloud
            .upload_document(uid, name, data, source, local_path, doc_rev);
    }

    /// 打开首页「云文件 → Markd 云盘」。
    pub(super) fn open_cloud_page(&mut self, ctx: &egui::Context) {
        self.home = true;
        self.home_nav = home::HOME_NAV_CLOUD;
        self.home_cloud_expanded = true;
        self.home_cloud_sub = home::HOME_CLOUD_SUB_MARKD;
        if self.cloud.is_official_active() && self.cloud.official.is_some() {
            self.cloud.refresh();
        } else if !self.cloud.is_official_active() {
            self.cloud.refresh();
        }
        ctx.request_repaint();
    }

    /// 设置页里的云盘「初始化用户目录」等请求转发给云盘后台线程。
    pub(super) fn cloud_forward_settings_requests(&mut self, ctx: &egui::Context) {
        let reqs = self.settings.cloud_panel.take_requests();
        let had = !reqs.is_empty();
        for req in reqs {
            self.cloud.send_request(req);
        }
        if had {
            ctx.request_repaint();
        }
    }
}
