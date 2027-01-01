//! 「MarkdAI」页：主界面「位置」分组里的 MarkdAI 入口打开的内置标签页。
//!
//! 当前只提供页面骨架（顶部标题栏 + 居中占位空态），后续我们自己的智能体
//! 功能界面在 `markd_ai_view` 里实现；页面生命周期（打开 / 切换 / 关闭）与
//! 「个人中心」页一致：同一时刻最多一个 MarkdAI 标签页，不挂文档、不可保存。

use super::*;
use egui::{Align2, Color32, Pos2, Rect};
use markd_acp::markd_ai::{self, MarkdAiSettings};

/// 品牌图标渐变配色（沿用主界面 / 工具条的靛蓝 → 紫）。
fn brand_gradient(dark: bool) -> (Color32, Color32) {
    if dark {
        (
            Color32::from_rgb(129, 140, 248),
            Color32::from_rgb(167, 139, 250),
        )
    } else {
        (
            Color32::from_rgb(79, 70, 229),
            Color32::from_rgb(124, 58, 237),
        )
    }
}

/// MarkdAI 页底色：与 WorkBuddy 风格整页的主区底色一致（浅色纯白、深色 #1e1e20），
/// 切页时不会出现突兀的色块。
pub(super) fn markd_ai_page_color(theme: &Theme) -> Color32 {
    if theme.kind.is_dark() {
        Color32::from_rgb(30, 30, 32)
    } else {
        Color32::WHITE
    }
}

/// 画一颗四角星（双星光标识的单个星形），`r` 为外尖半径。
///
/// 参考页 `I.ai` 的 sparkle 是固定 20pt 画框的矢量图标，放进 16pt 的标签图标
/// 或大号品牌图块里大小不跟手；这里按任意尺寸自绘，同款「尖角 + 内凹弧腰」造型。
fn paint_sparkle(painter: &egui::Painter, center: Pos2, r: f32, color: Color32) {
    let k = 0.26 * r;
    let ring = [
        Pos2::new(center.x, center.y - r),
        Pos2::new(center.x + k, center.y - k),
        Pos2::new(center.x + r, center.y),
        Pos2::new(center.x + k, center.y + k),
        Pos2::new(center.x, center.y + r),
        Pos2::new(center.x - k, center.y + k),
        Pos2::new(center.x - r, center.y),
        Pos2::new(center.x - k, center.y - k),
    ];
    let mut mesh = egui::Mesh::default();
    mesh.vertices
        .push(egui::epaint::Vertex::untextured(center, color));
    for p in ring {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(p, color));
    }
    for i in 0..8u32 {
        let a = 1 + i;
        let b = 1 + (i + 1) % 8;
        mesh.indices.extend_from_slice(&[0, a, b]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// 渐变圆角方块 + 白色双星光（MarkdAI 的品牌标识），尺寸随 `rect` 缩放。
pub(super) fn paint_markd_ai_logo(painter: &egui::Painter, rect: Rect, radius: u8, dark: bool) {
    let (c0, c1) = brand_gradient(dark);
    paint_gradient_rounded(painter, rect, radius, c0, c1);
    let s = rect.width().min(rect.height());
    let c = rect.center();
    // 主星偏左上、副星在右下角，对应参考页双星光图标的构图。
    paint_sparkle(
        painter,
        Pos2::new(c.x - s * 0.08, c.y - s * 0.06),
        s * 0.30,
        Color32::WHITE,
    );
    paint_sparkle(
        painter,
        Pos2::new(c.x + s * 0.24, c.y + s * 0.22),
        s * 0.13,
        Color32::from_rgba_unmultiplied(255, 255, 255, 235),
    );
}

/// 构造 MarkdAI 标签页专用的 ACP 面板：只读取 `~/.markd/agent/acp/config.json`，
/// 仅包含内置的 `markd-ai` 智能体，并使用嵌入模式让页面绘制自己的 MarkdAI 标题栏。
pub(super) fn new_markd_ai_panel() -> markd_ui_acp::AcpPanel {
    let mut panel = markd_ui_acp::AcpPanel::with_paths(
        markd_ai::acp_config_path(),
        markd_ai::acp_sessions_dir(),
    );
    panel.set_embedded_header(true);
    panel
}

impl MarkdApp {
    /// 打开 MarkdAI 模型配置弹窗：从磁盘加载已保存设置与 API Key 作为草稿。
    fn open_markd_ai_settings(&mut self) {
        self.markd_ai_settings_draft = Some((MarkdAiSettings::load(), markd_ai::load_api_key()));
        self.markd_ai_settings_error = None;
    }

    /// MarkdAI 模型配置弹窗：预设 / 协议 / 地址 / 模型 / 上下文 / 输出上限 / 原生联网搜索 / API Key。
    fn markd_ai_settings_window(&mut self, ctx: &egui::Context) {
        let Some((mut draft, mut key)) = self.markd_ai_settings_draft.take() else {
            return;
        };
        let theme = self.theme.clone();
        let dark = theme.kind.is_dark();
        let label_color = theme.dim;
        let mut open = true;
        let mut save_clicked = false;
        let mut cancel_clicked = false;

        egui::Window::new("MarkdAI 模型配置")
            .collapsible(false)
            .resizable(false)
            .default_width(470.0)
            .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(470.0);
                ui.spacing_mut().item_spacing.y = 10.0;

                ui.label(egui::RichText::new("服务商预设").size(12.0).color(label_color));
                let current_name = markd_ai::provider_presets()
                    .into_iter()
                    .find(|(id, _, _)| *id == draft.preset)
                    .map(|(_, name, _)| name)
                    .unwrap_or("自定义");
                egui::ComboBox::from_id_salt("markd-ai-preset")
                    .selected_text(current_name)
                    .width(430.0)
                    .show_ui(ui, |ui| {
                        for (id, name, _) in markd_ai::provider_presets() {
                            if ui
                                .selectable_label(draft.preset == id, name)
                                .clicked()
                                && draft.preset != id
                            {
                                markd_ai::apply_preset(&mut draft, id);
                            }
                        }
                    });

                egui::Grid::new("markd-ai-settings-grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("协议");
                        let proto_name = markd_ai::PROTOCOLS
                            .iter()
                            .find(|(id, _)| *id == draft.protocol)
                            .map(|(_, name)| *name)
                            .unwrap_or(draft.protocol.as_str());
                        egui::ComboBox::from_id_salt("markd-ai-protocol")
                            .selected_text(proto_name)
                            .width(340.0)
                            .show_ui(ui, |ui| {
                                for (id, name) in markd_ai::PROTOCOLS {
                                    ui.selectable_value(&mut draft.protocol, id.to_string(), *name);
                                }
                            });
                        ui.end_row();

                        ui.label("API 地址");
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.base_url)
                                .hint_text("https://api.moonshot.cn/v1")
                                .desired_width(340.0),
                        );
                        ui.end_row();

                        ui.label("模型");
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.model)
                                .hint_text("kimi-k3.2-flash")
                                .desired_width(340.0),
                        );
                        ui.end_row();

                        ui.label("上下文窗口");
                        ui.add(
                            egui::DragValue::new(&mut draft.context_window)
                                .range(1_024..=4_000_000)
                                .speed(1024.0),
                        );
                        ui.end_row();

                        ui.label("最大输出 Token");
                        ui.add(
                            egui::DragValue::new(&mut draft.max_completion_tokens)
                                .range(1..=1_000_000)
                                .speed(128.0),
                        );
                        ui.end_row();

                        ui.label("API Key");
                        ui.add(
                            egui::TextEdit::singleline(&mut key)
                                .password(true)
                                .hint_text("sk-...")
                                .desired_width(340.0),
                        );
                        ui.end_row();

                        ui.label("Key 环境变量");
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.env_key)
                                .hint_text("KIMI_API_KEY")
                                .desired_width(340.0),
                        );
                        ui.end_row();
                    });

                ui.checkbox(&mut draft.web_search, "启用 Provider 原生联网搜索（hosted web_search）");
                let ws_hint = if draft.protocol == "openai-responses" {
                    "按当前协议随请求下发 hosted web_search 工具，模型可自行决定是否搜索。"
                } else {
                    "当前构建仅在 OpenAI Responses 协议下下发 hosted web_search；其它协议暂以本地工具/后续接入为准。"
                };
                ui.label(egui::RichText::new(ws_hint).size(11.5).color(label_color));
                if draft.protocol == "anthropic-messages" {
                    ui.label(
                        egui::RichText::new("Anthropic Messages 的 API 地址会自动补全 /v1。")
                            .size(11.5)
                            .color(label_color),
                    );
                }

                if let Some(err) = &self.markd_ai_settings_error {
                    ui.label(egui::RichText::new(err).size(12.0).color(Color32::from_rgb(220, 38, 38)));
                }

                ui.separator();
                ui.horizontal(|ui| {
                    let save = egui::Button::new(
                        egui::RichText::new("保存并重连").color(Color32::WHITE).size(13.0),
                    )
                    .fill(if dark {
                        Color32::from_rgb(99, 102, 241)
                    } else {
                        Color32::from_rgb(79, 70, 229)
                    })
                    .corner_radius(8);
                    if ui.add(save).clicked() {
                        save_clicked = true;
                    }
                    if ui.button("取消").clicked() {
                        cancel_clicked = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("Key 保存在本机加密文件，不写入 config.toml")
                                .size(11.0)
                                .color(label_color),
                        );
                    });
                });
            });

        if save_clicked {
            let mut errors = Vec::new();
            if draft.base_url.trim().is_empty() && draft.preset != "custom" {
                errors.push("API 地址不能为空".to_string());
            }
            if draft.model.trim().is_empty() {
                errors.push("模型名不能为空".to_string());
            }
            if let Err(e) = draft.save_files() {
                errors.push(e);
            }
            if let Err(e) = markd_ai::save_api_key(&key) {
                errors.push(e);
            }
            if errors.is_empty() {
                self.markd_ai_settings_draft = None;
                self.markd_ai_settings_error = None;
                self.markd_ai_reconnect = true;
            } else {
                self.markd_ai_settings_error = Some(errors.join("；"));
                self.markd_ai_settings_draft = Some((draft, key));
            }
        } else if open && !cancel_clicked {
            self.markd_ai_settings_draft = Some((draft, key));
        }
    }

    /// MarkdAI 页绑定的目标文档标签 uid：
    /// 1. 用户/智能体显式选定的目标（`markd_ai_target_uid`）；
    /// 2. 否则跟随最近一次活动的文档标签；
    /// 3. 目标已被关闭时退回最后一个文档标签，没有文档标签时返回 None。
    pub(super) fn markd_ai_target_tab_uid(&self) -> Option<u64> {
        let is_doc_tab = |uid: u64| {
            self.tabs
                .iter()
                .any(|t| t.uid == uid && t.kind == TabKind::Document)
        };
        if let Some(uid) = self.markd_ai_target_uid
            && is_doc_tab(uid)
        {
            return Some(uid);
        }
        if let Some(uid) = self.last_doc_tab_uid
            && is_doc_tab(uid)
        {
            return Some(uid);
        }
        self.tabs
            .iter()
            .rev()
            .find(|t| t.kind == TabKind::Document)
            .map(|t| t.uid)
    }

    /// 取出 MarkdAI 目标文档的完整状态，供构建 [`acp::MarkdHost`]。
    ///
    /// 目标文档可能正暂存在它的标签页里（MarkdAI 页活跃时），也可能是当前
    /// 活动文档（离开 MarkdAI 页后取消流式写入时）；两种来源统一取成独立的
    /// `TabState`，用 `put_markd_ai_target_state` 写回。没有目标文档时返回一份
    /// 空占位状态（`doc.path == None`，写入仍会给出「尚未保存」提示）。
    pub(super) fn take_markd_ai_target_state(&mut self) -> (Option<u64>, TabState, bool) {
        let Some(uid) = self.markd_ai_target_tab_uid() else {
            return (None, Self::empty_markd_ai_target_state(), false);
        };
        let Some(idx) = self
            .tabs
            .iter()
            .position(|t| t.uid == uid && t.kind == TabKind::Document)
        else {
            return (None, Self::empty_markd_ai_target_state(), false);
        };
        // 目标标签正是当前活动文档：状态还在 self.doc / editor / outline / stats 字段里。
        if idx == self.active && self.tabs[idx].state.is_none() {
            let state = TabState {
                doc: std::mem::replace(&mut self.doc, Document::new("", None)),
                editor: std::mem::take(&mut self.editor),
                outline: std::mem::take(&mut self.outline),
                stats: std::mem::take(&mut self.stats_cache),
            };
            return (Some(uid), state, true);
        }
        if let Some(state) = self.tabs[idx].state.take() {
            return (Some(uid), state, false);
        }
        (None, Self::empty_markd_ai_target_state(), false)
    }

    /// 把 `take_markd_ai_target_state` 取出的状态写回原处（标签页暂存槽或活动字段）。
    pub(super) fn put_markd_ai_target_state(
        &mut self,
        uid: Option<u64>,
        state: TabState,
        was_active: bool,
    ) {
        let Some(uid) = uid else {
            return;
        };
        if was_active {
            self.doc = state.doc;
            self.editor = state.editor;
            self.outline = state.outline;
            self.stats_cache = state.stats;
            return;
        }
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|t| t.uid == uid && t.kind == TabKind::Document)
        {
            tab.path = state.doc.path.clone();
            tab.state = Some(state);
        }
    }

    fn empty_markd_ai_target_state() -> TabState {
        TabState {
            doc: Document::new("", None),
            editor: EditorState::default(),
            outline: Vec::new(),
            stats: Default::default(),
        }
    }

    /// MarkdAI 页：WorkBuddy 风格整页（左侧会话栏 + 主区顶栏 + 聊天气泡 + 输入卡），
    /// 复用内置 `markd-agent` 的 ACP 会话与时间线。
    pub(super) fn markd_ai_view(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
    ) -> Option<HomeAction> {
        let theme = self.theme.clone();
        let avail = ui.available_rect_before_wrap();
        ui.allocate_space(avail.size());

        let fallback_dir = self
            .doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
            .map(PathBuf::from)
            .or_else(|| {
                self.config
                    .workspace
                    .as_ref()
                    .map(PathBuf::from)
                    .filter(|p| p.is_dir())
            })
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));

        // MarkdAI 页没有挂在当前活动标签上的文档（此时 self.doc 是空占位）。
        // 把全部打开的文档标签状态取出来交给多文档宿主：智能体既可以操作当前
        // 写入目标，也可以在多个文档之间按标题/文件名/路径智能选择目标。
        let target_uid = self.markd_ai_target_tab_uid();
        let mut docs: Vec<acp::MarkdAiDocument> = Vec::new();
        let mut detached_active_uid: Option<u64> = None;
        for i in 0..self.tabs.len() {
            if self.tabs[i].kind != TabKind::Document {
                continue;
            }
            let uid = self.tabs[i].uid;
            let title = self.tab_display_label(i);
            let last_active = self.last_doc_tab_uid == Some(uid);
            let state = if i == self.active && self.tabs[i].state.is_none() {
                detached_active_uid = Some(uid);
                Some(TabState {
                    doc: std::mem::replace(&mut self.doc, Document::new("", None)),
                    editor: std::mem::take(&mut self.editor),
                    outline: std::mem::take(&mut self.outline),
                    stats: std::mem::take(&mut self.stats_cache),
                })
            } else {
                self.tabs[i].state.take()
            };
            if let Some(st) = state {
                docs.push(acp::MarkdAiDocument {
                    uid,
                    title,
                    doc: st.doc,
                    editor: st.editor,
                    outline: st.outline,
                    stats: st.stats,
                    last_active,
                });
            }
        }
        let current = target_uid
            .and_then(|uid| docs.iter().position(|d| d.uid == uid))
            .or_else(|| {
                docs.iter()
                    .position(|d| d.last_active)
                    .or_else(|| (!docs.is_empty()).then(|| docs.len() - 1))
            });
        let initial_target_title = current.and_then(|i| docs.get(i)).map(|d| d.title.clone());
        let mut selected_override = self.markd_ai_target_uid;
        let mut host = acp::MarkdAiHost {
            docs: &mut docs,
            current,
            selected_override: &mut selected_override,
            fallback_dir,
            wrote_current: false,
            wrote_title: None,
            backup: Some(&mut self.backup),
        };

        // 首次进入页面：写默认配置并自动连接内置 markd-agent；保存配置后重连。
        // 单元测试下跳过，避免测试进程写真实用户目录。
        if !cfg!(test) {
            if !self.markd_ai_started {
                self.markd_ai_started = true;
                markd_ai::ensure_initialized();
                self.markd_ai_acp.reconnect_from_disk(&mut host);
            } else if self.markd_ai_reconnect {
                self.markd_ai_reconnect = false;
                self.markd_ai_acp.reconnect_from_disk(&mut host);
            }
        }

        let show_theme = theme.clone();
        let mut outcome = None;
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(avail)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                outcome = Some(self.markd_ai_acp.show_markd_ai_page(
                    ui,
                    ctx,
                    &mut host,
                    &mut self.markd_ai_input,
                    &mut self.markd_ai_focus,
                    &show_theme,
                ));
            },
        );
        let wrote_current = host.wrote_current;
        let wrote_title = host.wrote_title.clone();
        drop(host);
        self.markd_ai_target_uid = selected_override;
        for d in docs {
            let acp::MarkdAiDocument {
                uid,
                title: _,
                doc,
                editor,
                outline,
                stats,
                last_active: _,
            } = d;
            if detached_active_uid == Some(uid) {
                self.doc = doc;
                self.editor = editor;
                self.outline = outline;
                self.stats_cache = stats;
                if let Some(tab) = self
                    .tabs
                    .iter_mut()
                    .find(|t| t.uid == uid && t.kind == TabKind::Document)
                {
                    tab.path = self.doc.path.clone();
                }
            } else if let Some(tab) = self
                .tabs
                .iter_mut()
                .find(|t| t.uid == uid && t.kind == TabKind::Document)
            {
                tab.path = doc.path.clone();
                tab.state = Some(TabState {
                    doc,
                    editor,
                    outline,
                    stats,
                });
            }
        }
        if wrote_current {
            let label = wrote_title
                .or(initial_target_title)
                .unwrap_or_else(|| "当前文档".to_string());
            self.status = format!("MarkdAI 已更新 {label}");
        }

        if outcome.as_ref().is_some_and(|o| o.open_settings) {
            self.open_markd_ai_settings();
        }
        self.markd_ai_settings_window(ctx);
        None
    }
}
