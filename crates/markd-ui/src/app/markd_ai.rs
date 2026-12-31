//! 「MarkdAI」页：主界面「位置」分组里的 MarkdAI 入口打开的内置标签页。
//!
//! 当前只提供页面骨架（顶部标题栏 + 居中占位空态），后续我们自己的智能体
//! 功能界面在 `markd_ai_view` 里实现；页面生命周期（打开 / 切换 / 关闭）与
//! 「个人中心」页一致：同一时刻最多一个 MarkdAI 标签页，不挂文档、不可保存。

use super::*;
use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke};
use markd_acp::markd_ai::{self, MarkdAiSettings};

const TOPBAR_H: f32 = 48.0;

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

/// MarkdAI 页底色：沿用正文底色，切页时不会出现突兀的色块。
pub(super) fn markd_ai_page_color(theme: &Theme) -> Color32 {
    theme.bg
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
        self.markd_ai_settings_draft =
            Some((MarkdAiSettings::load(), markd_ai::load_api_key()));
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

    /// MarkdAI 页：MarkdAI 品牌标题栏 + 内置 `markd-agent` 的 ACP 面板。
    pub(super) fn markd_ai_view(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
    ) -> Option<HomeAction> {
        let theme = self.theme.clone();
        let dark = theme.kind.is_dark();
        let avail = ui.available_rect_before_wrap();
        ui.allocate_space(avail.size());

        // ---- 顶部标题栏：MarkdAI 标识 + 名称 + 右侧「模型配置」按钮，底边一条细线 ----
        let top = Rect::from_min_size(avail.min, egui::vec2(avail.width(), TOPBAR_H));
        {
            let painter = ui.painter();
            painter.rect_filled(top, 0.0, theme.panel);
            painter.hline(
                top.x_range(),
                top.bottom() - 0.5,
                Stroke::new(1.0, theme.border),
            );
            let logo = Rect::from_center_size(
                Pos2::new(top.left() + 24.0, top.center().y),
                egui::vec2(22.0, 22.0),
            );
            paint_markd_ai_logo(painter, logo, 6, dark);
            painter.text(
                Pos2::new(logo.right() + 8.0, top.center().y),
                Align2::LEFT_CENTER,
                "MarkdAI",
                theme.bold_fmt(15.0, theme.text).font_id,
                theme.text,
            );
            painter.text(
                Pos2::new(logo.right() + 74.0, top.center().y + 1.0),
                Align2::LEFT_CENTER,
                "Markd 自有智能体",
                FontId::proportional(11.5),
                theme.dim,
            );
        }

        let mut open_settings = false;
        let header_ui_rect = Rect::from_min_max(
            Pos2::new(top.left() + 180.0, top.top()),
            Pos2::new(top.right() - 16.0, top.bottom()),
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(header_ui_rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                let btn = egui::Button::new(
                    egui::RichText::new("模型配置").size(12.5).color(theme.text),
                )
                .fill(theme.bg)
                .stroke(Stroke::new(1.0, theme.border))
                .corner_radius(8);
                if ui.add(btn).on_hover_text("服务商 / 协议 / 模型 / API Key / 联网搜索").clicked() {
                    open_settings = true;
                }
            },
        );

        // ---- 主体：MarkdAI 专用的 ACP 面板（只连接内置 markd-ai） ----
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

        let body = Rect::from_min_max(egui::pos2(avail.left(), top.bottom()), avail.max);
        let mut host = acp::MarkdHost {
            doc: &mut self.doc,
            editor: &mut self.editor,
            outline: &mut self.outline,
            stats: &mut self.stats_cache,
            fallback_dir,
            wrote_current: false,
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
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(body)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.set_min_size(egui::vec2(
                            (body.width() - 32.0).max(200.0),
                            (body.height() - 20.0).max(120.0),
                        ));
                        let _outcome = self.markd_ai_acp.show(
                            ui,
                            ctx,
                            &mut host,
                            &mut self.markd_ai_input,
                            &mut self.markd_ai_focus,
                            &show_theme,
                        );
                    });
            },
        );
        if host.wrote_current {
            self.status = "MarkdAI 已更新当前文档".to_string();
        }

        if open_settings {
            self.open_markd_ai_settings();
        }
        self.markd_ai_settings_window(ctx);
        None
    }
}
