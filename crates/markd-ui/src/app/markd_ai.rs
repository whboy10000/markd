//! 「MarkdAI」页：主界面「位置」分组里的 MarkdAI 入口打开的内置标签页。
//!
//! 当前只提供页面骨架（顶部标题栏 + 居中占位空态），后续我们自己的智能体
//! 功能界面在 `markd_ai_view` 里实现；页面生命周期（打开 / 切换 / 关闭）与
//! 「个人中心」页一致：同一时刻最多一个 MarkdAI 标签页，不挂文档、不可保存。

use super::*;
use egui::{Align2, Color32, Pos2, Rect};
use markd_acp::markd_ai::{self, MarkdAiSettings};
use markd_ui_acp::HostAccess as _;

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

fn audit_kind_label(kind: &str) -> &'static str {
    match kind {
        "export" => "导出",
        "cloud" => "云盘",
        "tool_call" => "工具调用",
        "permission" => "权限",
        "proposal" => "提案",
        "write" => "写入",
        "shell" => "Shell",
        "mcp" => "MCP",
        "memory" => "记忆",
        "index" => "索引",
        _ => "事件",
    }
}

fn audit_result_label(result: &str) -> String {
    match result {
        "ok" => "成功".to_string(),
        "error" => "失败".to_string(),
        "conflict" => "冲突".to_string(),
        "partial" => "部分成功".to_string(),
        "denied" => "已拒绝".to_string(),
        "cancelled" => "已取消".to_string(),
        other => other.to_string(),
    }
}

fn audit_detail_ui(ui: &mut egui::Ui, ev: &markd_acp::audit::AuditEvent, label_color: Color32) {
    let mut rows: Vec<(&str, String)> = Vec::new();
    rows.push(("时间", ev.ts.clone()));
    rows.push(("类型", audit_kind_label(&ev.kind).to_string()));
    rows.push(("结果", audit_result_label(&ev.result).to_string()));
    if let Some(v) = &ev.tool {
        rows.push(("工具", v.clone()));
    }
    if let Some(v) = &ev.action {
        rows.push(("动作", v.clone()));
    }
    if let Some(v) = &ev.target {
        rows.push(("目标", v.clone()));
    }
    if let Some(v) = &ev.group_id {
        rows.push(("提案组", v.clone()));
    }
    if let Some(v) = &ev.session_id {
        rows.push(("会话", v.clone()));
    }
    if let Some(v) = &ev.agent {
        rows.push(("智能体", v.clone()));
    }
    if let Some(v) = &ev.source {
        rows.push(("来源", v.clone()));
    }
    if let Some(v) = &ev.decision {
        rows.push(("决定", v.clone()));
    }
    if let Some(v) = ev.added_chars {
        rows.push(("新增", format!("{v} 字")));
    }
    if let Some(v) = ev.deleted_chars {
        rows.push(("删除", format!("{v} 字")));
    }
    if let Some(v) = &ev.backup_id {
        rows.push(("备份", v.clone()));
    }
    if let Some(v) = ev.duration_ms {
        rows.push(("耗时", format!("{v} ms")));
    }
    if let Some(v) = &ev.command {
        rows.push(("命令", v.clone()));
    }
    if let Some(v) = &ev.cwd {
        rows.push(("工作目录", v.clone()));
    }
    if let Some(v) = ev.exit_code {
        rows.push(("退出码", v.to_string()));
    }
    if let Some(v) = &ev.connector {
        rows.push(("连接器", v.clone()));
    }
    if let Some(v) = &ev.scope {
        rows.push(("作用域", v.clone()));
    }
    if let Some(v) = &ev.error {
        rows.push(("错误", v.clone()));
    }
    egui::Frame::NONE
        .stroke(egui::Stroke::new(1.0, label_color.gamma_multiply(0.35)))
        .corner_radius(6)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new("事件详情")
                    .size(11.5)
                    .strong()
                    .color(label_color),
            );
            egui::Grid::new("markd-ai-audit-detail-grid")
                .num_columns(2)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    for (k, v) in rows {
                        ui.label(egui::RichText::new(k).size(11.0).color(label_color));
                        ui.add(
                            egui::Label::new(egui::RichText::new(v).size(11.0))
                                .selectable(true)
                                .wrap_mode(egui::TextWrapMode::Wrap),
                        );
                        ui.end_row();
                    }
                });
        });
}

impl MarkdApp {
    /// 打开 MarkdAI 模型配置弹窗：从磁盘加载已保存设置与 API Key 作为草稿。
    fn open_markd_ai_settings(&mut self) {
        self.markd_ai_settings_draft = Some((MarkdAiSettings::load(), markd_ai::load_api_key()));
        self.markd_ai_settings_error = None;
        self.markd_ai_mcp_probe = None;
        self.markd_ai_mcp_probe_notice = None;
    }

    /// MarkdAI 能力中心弹窗：模型与连接 / 写作与审阅 / 技能 / 终端与 Shell / MCP /
    /// 记忆 / 自动化 / 权限与隐私。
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
        let mut ws_rebuild = false;
        let mut ws_clear = false;
        let mut audit_export_clicked = false;
        let mut audit_clear_clicked = false;
        let ws_root = self.workspace_root();
        if let Some(rx) = &self.markd_ai_mcp_probe {
            match rx.try_recv() {
                Ok(res) => {
                    self.markd_ai_mcp_probe_notice = Some((res.ok, res.message));
                    self.markd_ai_mcp_probe = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.markd_ai_mcp_probe = None;
                }
            }
        }

        egui::Window::new("MarkdAI 能力中心")
            .collapsible(false)
            .resizable(true)
            .default_width(780.0)
            .default_height(660.0)
            .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(760.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                egui::ScrollArea::vertical()
                    .max_height(500.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // ================= 模型与连接 =================
                        egui::CollapsingHeader::new(
                            egui::RichText::new("模型与连接").size(13.0).strong(),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("服务商预设").size(12.0).color(label_color));
                            let current_name = markd_ai::provider_presets()
                                .into_iter()
                                .find(|(id, _, _)| *id == draft.preset)
                                .map(|(_, name, _)| name)
                                .unwrap_or("自定义");
                            egui::ComboBox::from_id_salt("markd-ai-preset")
                                .selected_text(current_name)
                                .width(420.0)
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
                                .spacing([12.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label("协议");
                                    let proto_name = markd_ai::PROTOCOLS
                                        .iter()
                                        .find(|(id, _)| *id == draft.protocol)
                                        .map(|(_, name)| *name)
                                        .unwrap_or(draft.protocol.as_str());
                                    egui::ComboBox::from_id_salt("markd-ai-protocol")
                                        .selected_text(proto_name)
                                        .width(360.0)
                                        .show_ui(ui, |ui| {
                                            for (id, name) in markd_ai::PROTOCOLS {
                                                ui.selectable_value(
                                                    &mut draft.protocol,
                                                    id.to_string(),
                                                    *name,
                                                );
                                            }
                                        });
                                    ui.end_row();

                                    ui.label("API 地址");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut draft.base_url)
                                            .hint_text("https://api.moonshot.cn/v1")
                                            .desired_width(360.0),
                                    );
                                    ui.end_row();

                                    ui.label("模型");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut draft.model)
                                            .hint_text("kimi-k3.2-flash")
                                            .desired_width(360.0),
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
                                            .desired_width(360.0),
                                    );
                                    ui.end_row();

                                    ui.label("Key 环境变量");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut draft.env_key)
                                            .hint_text("KIMI_API_KEY")
                                            .desired_width(360.0),
                                    );
                                    ui.end_row();
                                });

                            ui.checkbox(
                                &mut draft.web_search,
                                "启用 Provider 原生联网搜索（hosted web_search）",
                            );
                            if draft.protocol == "anthropic-messages" {
                                ui.label(
                                    egui::RichText::new("Anthropic Messages 的 API 地址会自动补全 /v1。")
                                        .size(11.5)
                                        .color(label_color),
                                );
                            }
                        });

                        // ================= 写作与审阅 =================
                        egui::CollapsingHeader::new(
                            egui::RichText::new("写作与审阅").size(13.0).strong(),
                        )
                        .show(ui, |ui| {
                            ui.checkbox(
                                &mut draft.review.auto_apply_small,
                                "小改动自动应用（不弹确认卡；超过阈值仍转为提案）",
                            );
                            ui.horizontal(|ui| {
                                ui.label("自动应用字数阈值");
                                ui.add(
                                    egui::DragValue::new(&mut draft.review.max_auto_changed_chars)
                                        .range(0..=200_000)
                                        .speed(50.0),
                                );
                            });
                            ui.checkbox(
                                &mut draft.review.propose_destructive,
                                "删除 / 整篇覆盖类破坏性修改一律先提案",
                            );
                            ui.checkbox(
                                &mut draft.review.locate_after_apply,
                                "应用变更后自动定位到修改位置",
                            );
                        });

                        // ================= 技能 Skills =================
                        egui::CollapsingHeader::new(
                            egui::RichText::new("技能 Skills").size(13.0).strong(),
                        )
                        .show(ui, |ui| {
                            ui.checkbox(
                                &mut draft.skills.workspace_dir,
                                "加载工作区技能包（.markd/skills）",
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "全局技能目录：{}",
                                    markd_ai::skills_store_dir().display()
                                ))
                                .size(11.5)
                                .color(label_color),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("内置文档技能（取消勾选即停用）")
                                    .size(12.0)
                                    .color(label_color),
                            );
                            for skill in markd_ui_acp::capabilities::builtin_skills() {
                                let mut enabled =
                                    !draft.skills.disabled.contains(&skill.id);
                                let label = format!("{} · {}", skill.name, skill.description);
                                if ui.checkbox(&mut enabled, label).changed() {
                                    if enabled {
                                        draft.skills.disabled.retain(|id| id != &skill.id);
                                    } else if !draft.skills.disabled.contains(&skill.id) {
                                        draft.skills.disabled.push(skill.id.clone());
                                    }
                                }
                            }
                            let local = markd_ui_acp::capabilities::load_all_skills(
                                Some(&markd_ai::skills_store_dir()),
                                None,
                                &[],
                            );
                            let local: Vec<_> = local.into_iter().filter(|s| !s.builtin).collect();
                            if local.is_empty() {
                                ui.label(
                                    egui::RichText::new(
                                        "尚无本地技能：在全局技能目录或工作区 .markd/skills 放入 markdown 技能文件即可自动发现。",
                                    )
                                    .size(11.5)
                                    .color(label_color),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "本地技能包（{} 个）",
                                        local.len()
                                    ))
                                    .size(12.0)
                                    .color(label_color),
                                );
                                for skill in local {
                                    ui.label(format!("· {} · {}", skill.name, skill.description));
                                }
                            }
                        });

                        // ================= 终端与 Shell =================
                        egui::CollapsingHeader::new(
                            egui::RichText::new("终端与 Shell").size(13.0).strong(),
                        )
                        .show(ui, |ui| {
                            ui.label("执行策略");
                            egui::ComboBox::from_id_salt("markd-ai-shell-policy")
                                .selected_text(match draft.shell.policy.as_str() {
                                    "session" => "会话内允许",
                                    "workspace" => "仅工作区",
                                    "full" => "完全允许",
                                    _ => "每次询问",
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut draft.shell.policy,
                                        "ask".to_string(),
                                        "每次询问",
                                    );
                                    ui.selectable_value(
                                        &mut draft.shell.policy,
                                        "session".to_string(),
                                        "会话内允许",
                                    );
                                    ui.selectable_value(
                                        &mut draft.shell.policy,
                                        "workspace".to_string(),
                                        "仅工作区",
                                    );
                                    ui.selectable_value(
                                        &mut draft.shell.policy,
                                        "full".to_string(),
                                        "完全允许",
                                    );
                                });
                            ui.checkbox(
                                &mut draft.shell.allow_in_session,
                                "允许在会话内复用已批准的命令",
                            );
                            ui.checkbox(
                                &mut draft.shell.block_dangerous,
                                "拦截危险命令（rm -rf /、格式化、提权等）",
                            );
                            ui.label(
                                egui::RichText::new("所有 Shell 调用都会记录在 MarkdAI 的 Agent 终端记录中，可随时查看与取消。")
                                    .size(11.5)
                                    .color(label_color),
                            );
                        });

                        // ================= MCP 连接器 =================
                        egui::CollapsingHeader::new(
                            egui::RichText::new("MCP 连接器").size(13.0).strong(),
                        )
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(
                                    "连接外部 MCP Server（stdio 命令或 Streamable HTTP URL）。启用后写入智能体配置，只读连接器不会写入外部。",
                                )
                                .size(11.5)
                                .color(label_color),
                            );
                            let mut remove_idx: Option<usize> = None;
                            for i in 0..draft.mcp.servers.len() {
                                ui.push_id(("mcp-server", i), |ui| {
                                    let server = &mut draft.mcp.servers[i];
                                    egui::Frame::group(ui.style()).show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(egui::RichText::new("名称").size(12.0));
                                            ui.add(
                                                egui::TextEdit::singleline(&mut server.name)
                                                    .hint_text("team-docs")
                                                    .desired_width(180.0),
                                            );
                                            ui.checkbox(&mut server.enabled, "启用");
                                            ui.checkbox(&mut server.readonly, "只读");
                                            if ui.button("测试连接").clicked() {
                                                if server.name.trim().is_empty() {
                                                    self.markd_ai_mcp_probe_notice = Some((
                                                        false,
                                                        "MCP 连接器名称不能为空".into(),
                                                    ));
                                                } else {
                                                    let probe = server.clone();
                                                    let (tx, rx) = std::sync::mpsc::channel();
                                                    let ctx2 = ctx.clone();
                                                    std::thread::spawn(move || {
                                                        let res =
                                                            markd_acp::mcp_probe::probe_mcp_server(
                                                                &probe,
                                                            );
                                                        let _ = tx.send(res);
                                                        ctx2.request_repaint();
                                                    });
                                                    self.markd_ai_mcp_probe = Some(rx);
                                                    self.markd_ai_mcp_probe_notice = Some((
                                                        true,
                                                        format!(
                                                            "正在连接 {} …",
                                                            server.name.trim()
                                                        ),
                                                    ));
                                                }
                                            }
                                            if ui.button("删除").clicked() {
                                                remove_idx = Some(i);
                                            }
                                        });
                                        egui::Grid::new(("mcp-grid", i))
                                            .num_columns(2)
                                            .spacing([10.0, 5.0])
                                            .show(ui, |ui| {
                                                ui.label("HTTP URL");
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut server.url)
                                                        .hint_text("https://example.com/mcp")
                                                        .desired_width(420.0),
                                                );
                                                ui.end_row();
                                                ui.label("stdio 命令");
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut server.command)
                                                        .hint_text("npx")
                                                        .desired_width(420.0),
                                                );
                                                ui.end_row();
                                                ui.label("参数（每行一个）");
                                                let mut args_text = server.args.join("\n");
                                                if ui
                                                    .add(
                                                        egui::TextEdit::multiline(&mut args_text)
                                                            .desired_rows(2)
                                                            .desired_width(420.0),
                                                    )
                                                    .changed()
                                                {
                                                    server.args = args_text
                                                        .lines()
                                                        .map(str::trim)
                                                        .filter(|s| !s.is_empty())
                                                        .map(str::to_string)
                                                        .collect();
                                                }
                                                ui.end_row();
                                                ui.label("环境变量（KEY=VALUE）");
                                                let mut env_text = server
                                                    .env
                                                    .iter()
                                                    .map(|(k, v)| format!("{k}={v}"))
                                                    .collect::<Vec<_>>()
                                                    .join("\n");
                                                if ui
                                                    .add(
                                                        egui::TextEdit::multiline(&mut env_text)
                                                            .desired_rows(2)
                                                            .desired_width(420.0),
                                                    )
                                                    .changed()
                                                {
                                                    server.env.clear();
                                                    for line in env_text.lines() {
                                                        if let Some((k, v)) = line.split_once('=') {
                                                            let k = k.trim();
                                                            if !k.is_empty() {
                                                                server.env.insert(
                                                                    k.to_string(),
                                                                    v.trim().to_string(),
                                                                );
                                                            }
                                                        }
                                                    }
                                                }
                                                ui.end_row();
                                            });
                                    });
                                });
                            }
                            if let Some(i) = remove_idx {
                                draft.mcp.servers.remove(i);
                            }
                            if ui.button("＋ 添加 MCP 连接器").clicked() {
                                let n = draft.mcp.servers.len() + 1;
                                draft.mcp.servers.push(
                                    markd_acp::markd_ai::McpServerSettings {
                                        name: format!("server-{n}"),
                                        ..Default::default()
                                    },
                                );
                            }
                            if self.markd_ai_mcp_probe.is_some()
                                && self.markd_ai_mcp_probe_notice.is_none()
                            {
                                ui.label("正在连接…");
                            }
                            if let Some((ok, notice)) = &self.markd_ai_mcp_probe_notice {
                                ui.label(
                                    egui::RichText::new(notice).size(11.5).color(if *ok {
                                        Color32::from_rgb(34, 150, 94)
                                    } else {
                                        Color32::from_rgb(200, 60, 60)
                                    }),
                                );
                            }
                        });

                        // ================= 记忆 Memory =================
                        egui::CollapsingHeader::new(
                            egui::RichText::new("记忆 Memory").size(13.0).strong(),
                        )
                        .show(ui, |ui| {
                            ui.checkbox(&mut draft.memory.enabled, "启用显式记忆注入");
                            ui.checkbox(
                                &mut false,
                                "自动长期记忆（P1 不启用，只支持手动保存）",
                            );
                            ui.horizontal(|ui| {
                                ui.label("每次注入上限");
                                ui.add(
                                    egui::DragValue::new(&mut draft.memory.max_entries)
                                        .range(0..=64),
                                );
                                ui.label("条");
                            });
                            ui.label(
                                egui::RichText::new(format!(
                                    "隔离存储位置：{}",
                                    markd_ai::memory_store_path().display()
                                ))
                                .size(11.5)
                                .color(label_color),
                            );
                            let memory_path = markd_ai::memory_store_path();
                            let mut store = if cfg!(test) {
                                markd_ui_acp::capabilities::MemoryStore::from_entries(vec![])
                            } else {
                                markd_ui_acp::capabilities::MemoryStore::load(&memory_path)
                            };
                            if store.entries.is_empty() {
                                ui.label(
                                    egui::RichText::new(
                                        "还没有显式记忆：可在 MarkdAI 对话里点「记住这条回复」或在输入区点「记住」添加。",
                                    )
                                    .size(11.5)
                                    .color(label_color),
                                );
                            } else {
                                let mut remove_id: Option<String> = None;
                                for entry in &store.entries {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "[{}] {}",
                                                entry.scope.label(),
                                                entry.text
                                            ))
                                            .size(12.0),
                                        );
                                        if ui.small_button("删除").clicked() {
                                            remove_id = Some(entry.id.clone());
                                        }
                                    });
                                }
                                if let Some(id) = remove_id {
                                    store.remove(&id);
                                    let _ = store.save(&memory_path);
                                }
                                if ui.button("清空全部记忆").clicked() {
                                    store.entries.clear();
                                    let _ = store.save(&memory_path);
                                }
                            }
                        });

                        // ================= 自动化 =================
                        egui::CollapsingHeader::new(
                            egui::RichText::new("自动化").size(13.0).strong(),
                        )
                        .show(ui, |ui| {
                            ui.checkbox(
                                &mut draft.workflows.run_before_export,
                                "导出前运行文档检查工作流",
                            );
                            if let Some(last) = &draft.workflows.last_run {
                                ui.label(format!("最近运行：{last}"));
                            }
                            ui.label(
                                egui::RichText::new(
                                    "文档工作流模板（在 MarkdAI 侧栏「文档工作流」中手动触发）：",
                                )
                                .size(11.5)
                                .color(label_color),
                            );
                            for wf in markd_ui_acp::capabilities::builtin_workflows() {
                                ui.label(format!("· {} — {}", wf.name, wf.description));
                            }
                            if !draft.workflows.history.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new("最近运行记录（保留最近 20 条）：")
                                        .size(11.5)
                                        .color(label_color),
                                );
                                for rec in draft.workflows.history.iter().rev().take(8) {
                                    let status = match rec.status.as_str() {
                                        "running" => "运行中",
                                        "completed" => "已完成",
                                        _ => "已停止",
                                    };
                                    let proposals = if rec.proposal_ids.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" · {} 个提案", rec.proposal_ids.len())
                                    };
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "· [{}] {} → {} · {}{} — {}",
                                            status,
                                            rec.workflow_name,
                                            rec.document_title,
                                            rec.started_at,
                                            proposals,
                                            rec.summary
                                        ))
                                        .size(12.0),
                                    );
                                }
                            }
                        });

                        // ================= 工作区索引（P2-A） =================
                        egui::CollapsingHeader::new(
                            egui::RichText::new("工作区索引（本地检索）").size(13.0).strong(),
                        )
                        .show(ui, |ui| {
                            let mut enabled = draft.workspace_index.is_enabled_for(&ws_root);
                            if ui
                                .checkbox(
                                    &mut enabled,
                                    "为当前工作区启用本地索引（默认关闭，仅检索已索引的 Markdown 笔记）",
                                )
                                .changed()
                            {
                                draft.workspace_index.set_enabled_for(&ws_root, enabled);
                            }
                            ui.label(
                                egui::RichText::new(format!(
                                    "当前工作区：{}",
                                    ws_root.display()
                                ))
                                .size(11.5)
                                .color(label_color),
                            );
                            let (_, docs, size, last_at) =
                                Self::workspace_index_settings_summary(
                                    &ws_root,
                                    &draft.workspace_index,
                                );
                            ui.label(
                                egui::RichText::new(format!(
                                    "已索引 {docs} 篇 · 占用 {:.1} KB{}",
                                    size as f64 / 1024.0,
                                    last_at
                                        .as_ref()
                                        .map(|t| format!(" · 最近索引 {t}"))
                                        .unwrap_or_default()
                                ))
                                .size(11.5)
                                .color(label_color),
                            );
                            ui.label(
                                egui::RichText::new("排除规则（每行一个 gitignore 风格 glob，例如 私密/**）")
                                    .size(11.5)
                                    .color(label_color),
                            );
                            let mut excluded_text =
                                draft.workspace_index.excluded.join("
");
                            if ui
                                .add(
                                    egui::TextEdit::multiline(&mut excluded_text)
                                        .desired_rows(2)
                                        .desired_width(420.0)
                                        .hint_text("私密/**"),
                                )
                                .changed()
                            {
                                draft.workspace_index.excluded = excluded_text
                                    .lines()
                                    .map(str::trim)
                                    .filter(|l| !l.is_empty())
                                    .map(str::to_string)
                                    .collect();
                            }
                            ui.horizontal(|ui| {
                                if ui.button("重建索引").clicked() {
                                    ws_rebuild = true;
                                }
                                if ui.button("清除索引").clicked() {
                                    ws_clear = true;
                                }
                            });
                            ui.label(
                                egui::RichText::new(
                                    "索引只保存在 ~/.markd/agent/workspace-index，不会写入工作区，也不会上传；保存文档后自动增量更新。",
                                )
                                .size(11.5)
                                .color(label_color),
                            );
                        });

                        // ================= 权限与隐私 =================
                        egui::CollapsingHeader::new(
                            egui::RichText::new("权限与隐私").size(13.0).strong(),
                        )
                        .show(ui, |ui| {
                            ui.label("· API Key 保存在本机加密文件，不写入 config.toml。");
                            ui.label("· 所有文档写入先生成备份，单步可撤销；破坏性修改走变更提案卡片。");
                            ui.label("· Shell 危险命令默认拦截；MCP 连接器可设为只读。");
                            ui.label("· 显式记忆保存在独立目录 ~/.markd/agent/memory，不进入项目仓库。");
                            ui.add_space(6.0);

                            // ---- 智能体 · 审计与隐私 ----
                            ui.label(
                                egui::RichText::new("智能体 · 审计与隐私")
                                    .size(12.5)
                                    .strong(),
                            );
                            let index_enabled =
                                draft.workspace_index.is_enabled_for(&ws_root);
                            let (_, idx_docs, idx_size, _) =
                                Self::workspace_index_settings_summary(
                                    &ws_root,
                                    &draft.workspace_index,
                                );
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "工作区索引：{} · 已索引 {} 篇 · {:.1} KB",
                                        if index_enabled { "已开启" } else { "未开启" },
                                        idx_docs,
                                        idx_size as f64 / 1024.0
                                    ))
                                    .size(11.5)
                                    .color(label_color),
                                );
                                if index_enabled
                                    && ui.small_button("关闭索引").clicked()
                                {
                                    draft
                                        .workspace_index
                                        .set_enabled_for(&ws_root, false);
                                }
                                if ui.small_button("清除索引").clicked() {
                                    ws_clear = true;
                                }
                            });
                            let mem_count = self.markd_ai_acp.memory_count();
                            ui.label(
                                egui::RichText::new(format!(
                                    "显式记忆：{mem_count} 条（在上方「记忆 Memory」中管理；仅本机 ~/.markd/agent/memory）"
                                ))
                                .size(11.5)
                                .color(label_color),
                            );
                            let cred_path = markd_acp::markd_ai::mcp_credentials_file();
                            ui.label(
                                egui::RichText::new(format!(
                                    "MCP 凭据：{}（{}）",
                                    if cred_path.is_file() {
                                        "已加密保存于本机文件"
                                    } else {
                                        "尚未保存"
                                    },
                                    cred_path.display()
                                ))
                                .size(11.5)
                                .color(label_color),
                            );
                            let audit_path = self.markd_ai_acp.audit_path().to_path_buf();
                            let audit_size = self.markd_ai_acp.audit_log_size();
                            ui.label(
                                egui::RichText::new(format!(
                                    "审计日志：{}（{:.1} KB；单文件 2 MB 自动轮转，保留 3 个历史文件）",
                                    audit_path.display(),
                                    audit_size as f64 / 1024.0
                                ))
                                .size(11.5)
                                .color(label_color),
                            );
                            ui.label(
                                egui::RichText::new(
                                    "只记录元数据（工具、动作、目标相对路径、结果、耗时、错误码），不记录 API Key、MCP Token、环境变量值、系统提示词、用户完整请求、文档全文或 MCP 返回正文。",
                                )
                                .size(11.0)
                                .color(label_color),
                            );
                            ui.horizontal(|ui| {
                                if ui.small_button("导出 JSONL").clicked() {
                                    audit_export_clicked = true;
                                }
                                if ui.small_button("清空审计日志").clicked() {
                                    let cid =
                                        egui::Id::unique("markd-ai-audit-confirm-clear");
                                    ui.data_mut(|d| d.insert_temp(cid, true));
                                }
                            });
                            let confirm_id = egui::Id::unique("markd-ai-audit-confirm-clear");
                            let confirm_clear: bool = ui
                                .data(|d| d.get_temp(confirm_id))
                                .unwrap_or(false);
                            if confirm_clear {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(
                                            "确认清空全部审计日志与轮转历史？此操作不可撤销。",
                                        )
                                        .size(11.5)
                                        .color(Color32::from_rgb(220, 38, 38)),
                                    );
                                    if ui.small_button("确认清空").clicked() {
                                        audit_clear_clicked = true;
                                        ui.data_mut(|d| d.insert_temp(confirm_id, false));
                                    }
                                    if ui.small_button("取消").clicked() {
                                        ui.data_mut(|d| d.insert_temp(confirm_id, false));
                                    }
                                });
                            }
                            ui.add_space(4.0);

                            // ---- 最近 200 条审计事件 ----
                            let filter_id = egui::Id::unique("markd-ai-audit-filter");
                            let mut filter: String = ui
                                .data(|d| d.get_temp(filter_id))
                                .unwrap_or_else(|| "all".to_string());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new("最近记录")
                                        .size(11.5)
                                        .color(label_color),
                                );
                                let mut filter_changed = false;
                                for (key, label) in [
                                    ("all", "全部"),
                                    ("write", "写入"),
                                    ("proposal", "提案"),
                                    ("shell", "Shell"),
                                    ("mcp", "MCP"),
                                    ("permission", "权限"),
                                ] {
                                    if ui
                                        .selectable_label(filter == key, label)
                                        .clicked()
                                    {
                                        filter = key.to_string();
                                        filter_changed = true;
                                    }
                                }
                                if filter_changed {
                                    let sid = egui::Id::unique("markd-ai-audit-selected");
                                    ui.data_mut(|d| d.insert_temp(sid, None::<usize>));
                                }
                            });
                            let events = self.markd_ai_acp.audit_events(200);
                            let filtered: Vec<&markd_acp::audit::AuditEvent> = events
                                .iter()
                                .filter(|e| filter == "all" || e.kind == filter)
                                .collect();
                            if filtered.is_empty() {
                                ui.label(
                                    egui::RichText::new("暂无审计记录")
                                        .size(11.5)
                                        .color(label_color),
                                );
                            } else {
                                let selected_id =
                                    egui::Id::unique("markd-ai-audit-selected");
                                let mut selected: Option<usize> = ui
                                    .data(|d| d.get_temp(selected_id))
                                    .unwrap_or(None);
                                egui::Frame::NONE
                                    .fill(if dark {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 6)
                                    } else {
                                        Color32::from_rgba_unmultiplied(0, 0, 0, 5)
                                    })
                                    .corner_radius(6)
                                    .inner_margin(6.0)
                                    .show(ui, |ui| {
                                        ui.set_max_height(200.0);
                                        egui::ScrollArea::vertical()
                                            .id_salt("markd-ai-audit-list")
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                for (i, ev) in
                                                    filtered.iter().enumerate()
                                                {
                                                    let summary = format!(
                                                        "{} · {} · {} · {} · {}",
                                                        ev.ts,
                                                        audit_kind_label(&ev.kind),
                                                        ev.action
                                                            .as_deref()
                                                            .unwrap_or("-"),
                                                        ev.target.as_deref().unwrap_or("-"),
                                                        audit_result_label(&ev.result),
                                                    );
                                                    if ui
                                                        .selectable_label(
                                                            selected == Some(i),
                                                            summary,
                                                        )
                                                        .clicked()
                                                    {
                                                        selected = if selected
                                                            == Some(i)
                                                        {
                                                            None
                                                        } else {
                                                            Some(i)
                                                        };
                                                    }
                                                }
                                            });
                                    });
                                if let Some(i) = selected {
                                    if let Some(ev) = filtered.get(i) {
                                        audit_detail_ui(ui, ev, label_color);
                                    } else {
                                        selected = None;
                                    }
                                }
                                ui.data_mut(|d| {
                                    d.insert_temp(selected_id, selected);
                                    d.insert_temp(filter_id, filter.clone());
                                });
                            }
                            if filter.is_empty() {
                                filter = "all".to_string();
                            }
                            ui.data_mut(|d| d.insert_temp(filter_id, filter));
                        });
                    });

                if let Some(err) = &self.markd_ai_settings_error {
                    ui.label(
                        egui::RichText::new(err)
                            .size(12.0)
                            .color(Color32::from_rgb(220, 38, 38)),
                    );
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

        if ws_rebuild {
            match self.rebuild_workspace_index_with(&ws_root, &draft.workspace_index.excluded) {
                Ok(stats) => {
                    self.markd_ai_settings_error = None;
                    self.status =
                        format!("工作区索引已重建：共 {} 篇笔记", stats.indexed_documents);
                }
                Err(err) => {
                    self.markd_ai_settings_error = Some(format!("重建索引失败：{err}"));
                }
            }
        }
        if ws_clear {
            match self.clear_workspace_index_with(&ws_root) {
                Ok(()) => {
                    self.markd_ai_settings_error = None;
                    self.status = "已清除当前工作区的本地索引文件".into();
                    self.markd_ai_acp
                        .record_audit(&markd_acp::audit::event("index", "ok").action("cleared"));
                }
                Err(err) => {
                    self.markd_ai_settings_error = Some(format!("清除索引失败：{err}"));
                    self.markd_ai_acp.record_audit(
                        &markd_acp::audit::event("index", "error")
                            .action("cleared")
                            .error(err.clone()),
                    );
                }
            }
        }
        if audit_clear_clicked {
            match self.markd_ai_acp.clear_audit_log() {
                Ok(()) => {
                    self.status = "已清空智能体审计日志".into();
                }
                Err(err) => {
                    self.status = format!("清空审计日志失败：{err}");
                }
            }
        }
        if audit_export_clicked {
            let source = self.markd_ai_acp.audit_path().to_path_buf();
            if let Some(dest) = rfd::FileDialog::new()
                .add_filter("JSON Lines", &["jsonl"])
                .set_file_name("markd-agent-audit.jsonl")
                .save_file()
            {
                match markd_acp::audit::export_audit_jsonl(&source, &dest) {
                    Ok(count) => {
                        self.status = format!("已导出 {count} 条审计记录到 {}", dest.display());
                    }
                    Err(err) => {
                        self.status = format!("导出审计日志失败：{err}");
                    }
                }
            }
        }

        if save_clicked {
            let mut errors = Vec::new();
            if draft.base_url.trim().is_empty() && draft.preset != "custom" {
                errors.push("API 地址不能为空".to_string());
            }
            if draft.model.trim().is_empty() {
                errors.push("模型名不能为空".to_string());
            }
            // 工作流运行记录由面板实时落盘，保存设置时不要把对话框打开后新增的记录覆盖掉。
            let disk = MarkdAiSettings::load();
            if disk.workflows.history.len() >= draft.workflows.history.len()
                && disk.workflows.history != draft.workflows.history
            {
                draft.workflows.history = disk.workflows.history;
                draft.workflows.last_run = disk.workflows.last_run;
            }
            if let Err(e) = draft.save_files() {
                errors.push(e);
            }
            if let Err(e) = markd_ai::save_api_key(&key) {
                errors.push(e);
            }
            if errors.is_empty() {
                // 启用后若索引文件尚不存在，立即完成首次构建（仅当前工作区）。
                if draft.workspace_index.is_enabled_for(&ws_root) {
                    if let Some(index) = self.workspace_index_for(&ws_root, &draft) {
                        if !index.exists() {
                            if let Err(err) = index.rebuild() {
                                self.status = format!("工作区索引构建失败：{err}");
                            }
                        }
                    }
                }
                self.markd_ai_settings_draft = None;
                self.markd_ai_settings_error = None;
                self.markd_ai_reconnect = true;
                // 立即把新的技能 / 记忆 / 工作流设置同步到面板，无需等待重连。
                let workspace_root = self
                    .doc
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(std::path::PathBuf::from)
                    .or_else(|| self.config.workspace.as_ref().map(PathBuf::from));
                let workspace_skills = workspace_root
                    .as_ref()
                    .map(|r| r.join(".markd").join("skills"));
                let skills = markd_ui_acp::capabilities::load_all_skills(
                    Some(&markd_ai::skills_store_dir()),
                    if draft.skills.workspace_dir {
                        workspace_skills.as_deref()
                    } else {
                        None
                    },
                    &draft.skills.disabled,
                );
                let memories = if cfg!(test) {
                    Vec::new()
                } else {
                    markd_ui_acp::capabilities::MemoryStore::load(&markd_ai::memory_store_path())
                        .entries
                };
                let workflows = crate::app::export_ai::builtin_workflows_with_precheck(&self.doc);
                self.markd_ai_acp
                    .set_capabilities(markd_ui_acp::capabilities::CapabilityRuntime {
                        skills,
                        memories,
                        workflows,
                    });
                self.markd_ai_acp
                    .set_memory_prefs(draft.memory.enabled, draft.memory.max_entries);
                self.markd_ai_acp
                    .set_workflow_history(draft.workflows.history.clone());
                self.sync_copilot_from_markd_ai();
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
        if !cfg!(test) && !self.markd_ai_started {
            self.sync_copilot_from_markd_ai();
        }
        let workspace_root = self.root.clone().unwrap_or_else(|| fallback_dir.clone());
        let ai_settings = MarkdAiSettings::load();
        let workspace_index = self.workspace_index_for(&workspace_root, &ai_settings);
        let mut selected_override = self.markd_ai_target_uid;
        let mut host = acp::MarkdAiHost {
            docs: &mut docs,
            current,
            selected_override: &mut selected_override,
            fallback_dir,
            workspace_root: workspace_root.clone(),
            workspace_index,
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

        // P1：导出前检查等工作流发出的待发送 prompt：连接就绪后自动提交一次。
        if let Some(prompt) = self.markd_ai_auto_prompt.clone() {
            if self.markd_ai_acp.current_session_id().is_some() {
                self.markd_ai_auto_prompt = None;
                let run_session = self.markd_ai_acp.current_session_id().map(str::to_string);
                let run_doc_title = host
                    .current_document()
                    .map(|d| d.title)
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| "当前文档".to_string());
                match self.markd_ai_acp.submit_prompt(&mut host, prompt) {
                    Ok(()) => {
                        self.markd_ai_input.clear();
                        if !cfg!(test) {
                            let mut s = MarkdAiSettings::load();
                            let started_at =
                                chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                            let record = markd_ai::WorkflowRunRecord {
                                id: format!("wf-{}-auto", chrono::Local::now().timestamp_millis()),
                                workflow_id: "prepublish".to_string(),
                                workflow_name: "发布前检查".to_string(),
                                document_title: run_doc_title,
                                document_path: host
                                    .editor_context()
                                    .saved_path
                                    .map(|p| p.to_string_lossy().into_owned()),
                                session_id: run_session,
                                started_at,
                                status: "running".to_string(),
                                summary: "导出前自动提交，等待本轮完成".to_string(),
                                proposal_ids: Vec::new(),
                            };
                            markd_ai::push_workflow_run(&mut s, record.clone());
                            let _ = s.save_files();
                            self.markd_ai_acp.set_workflow_history(s.workflows.history);
                        }
                    }
                    Err(err) => {
                        self.status = format!("自动提交工作流失败：{err}");
                    }
                }
            }
        }

        // P1：把真实技能（内置 + 本地技能包）、显式记忆与工作流模板注入面板。
        let ai_settings = MarkdAiSettings::load();
        let workspace_skills = workspace_root.join(".markd").join("skills");
        let skills = markd_ui_acp::capabilities::load_all_skills(
            Some(&markd_ai::skills_store_dir()),
            Some(&workspace_skills),
            &ai_settings.skills.disabled,
        );
        let memories = if cfg!(test) {
            Vec::new()
        } else {
            markd_ui_acp::capabilities::MemoryStore::load(&markd_ai::memory_store_path()).entries
        };
        let workflows = crate::app::export_ai::builtin_workflows_with_precheck(&self.doc);
        self.markd_ai_acp
            .set_capabilities(markd_ui_acp::capabilities::CapabilityRuntime {
                skills,
                memories,
                workflows,
            });
        self.markd_ai_acp
            .set_memory_prefs(ai_settings.memory.enabled, ai_settings.memory.max_entries);
        self.markd_ai_acp
            .set_workflow_history(ai_settings.workflows.history.clone());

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
                // P2-B：跨文档提案审阅窗口（全局浮层，宿主仍可用时绘制并处理逐篇动作）。
                self.markd_ai_acp
                    .show_workspace_review_window(ctx, &mut host, &show_theme);
                // 审阅窗口里点「重新生成这一篇」时，下一帧由 MarkdAI 连接就绪后自动提交。
                if let Some(prompt) = self.markd_ai_acp.take_workspace_regenerate_prompt() {
                    self.markd_ai_auto_prompt = Some(prompt);
                }
            },
        );
        let wrote_current = host.wrote_current;
        let wrote_title = host.wrote_title.clone();
        drop(host);
        // P2-C：把 ACP Shell 工具事件送入只读 Agent 终端（不共享 PTY、不允许输入）。
        let shell_events = self.markd_ai_acp.drain_agent_shell_events();
        if !shell_events.is_empty() {
            let terminal = self.terminal.agent_terminal_mut();
            for ev in shell_events {
                let status = match ev.exit_code {
                    Some(code) => crate::terminal::AgentCommandStatus::Exited(code),
                    None => crate::terminal::AgentCommandStatus::Running,
                };
                terminal.upsert_command(
                    &ev.tool_id,
                    &ev.source_agent,
                    &ev.document,
                    &ev.cwd,
                    &ev.command,
                    &ev.output,
                    status,
                    ev.duration_ms,
                );
            }
        }
        let mut uid_remap: Vec<(u64, u64)> = Vec::new();
        for d in docs {
            let acp::MarkdAiDocument {
                uid,
                title,
                doc,
                editor,
                outline,
                stats,
                last_active: _,
            } = d;
            if uid >= acp::SYNTHETIC_DOC_UID_BASE {
                // Agent 新建 / 打开的新文档：落成真实标签页（MarkdAI 页保持活动，标签暂存在 tabs 里）。
                let real_uid = self.next_tab_uid();
                let seq = if doc.path.is_none() {
                    let s = self.untitled_seq;
                    self.untitled_seq += 1;
                    s
                } else {
                    0
                };
                self.tabs.push(Tab {
                    uid: real_uid,
                    kind: TabKind::Document,
                    path: doc.path.clone(),
                    seq,
                    state: Some(TabState {
                        doc,
                        editor,
                        outline,
                        stats,
                    }),
                });
                let _ = title;
                uid_remap.push((uid, real_uid));
                continue;
            }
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
        for (old, new) in &uid_remap {
            if selected_override == Some(*old) {
                selected_override = Some(*new);
            }
            if self.markd_ai_target_uid == Some(*old) {
                self.markd_ai_target_uid = Some(*new);
            }
        }
        self.markd_ai_target_uid = selected_override;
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

/// 大纲右键菜单里的 AI 动作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OutlineAiAction {
    SummarizeDocument,
    ContinueSection,
    PolishSection,
}

impl MarkdApp {
    /// 打开 MarkdAI 并把一条指令预填到输入框（命令面板 / 大纲 AI 入口共用）。
    pub(super) fn launch_markd_ai_prompt(&mut self, prompt: String) {
        if !prompt.trim().is_empty() {
            self.markd_ai_input = prompt;
        }
        self.markd_ai_focus = true;
        self.open_markd_ai_tab();
    }

    /// 命令面板的 AI 快捷动作：续写优先走内联写作副驾驶，其余构造指令并打开 MarkdAI。
    pub(super) fn execute_palette_ai(
        &mut self,
        action: crate::features::PaletteAiAction,
        ctx: &egui::Context,
    ) {
        use crate::features::PaletteAiAction as A;
        if matches!(action, A::OpenAssistant) {
            self.launch_markd_ai_prompt(String::new());
            self.status = "已打开 MarkdAI 助手".to_string();
            return;
        }
        if matches!(action, A::WorkspaceSearch) {
            self.open_workspace_search_palette();
            return;
        }
        if matches!(action, A::PublishCheck) {
            self.open_export_precheck_for(crate::app::export_ai::ExportPrecheckKind::Html);
            self.status = "已打开发布前检查（本地离线检查）".to_string();
            return;
        }
        if matches!(action, A::ContinueWriting) && self.trigger_copilot_continue(ctx) {
            return;
        }
        let selection = self.current_ai_context_text().unwrap_or_default();
        let prompt = palette_ai_prompt(action, &selection);
        self.launch_markd_ai_prompt(prompt);
        self.status = format!("已将「{}」指令填入 MarkdAI", action.label());
    }

    /// 写作副驾驶：在当前段落末尾发起一次内联续写（幽灵文字，Tab 接受 / Esc 取消）。
    /// 没有可用续写通道、光标不在可续写段落、或文档只读时返回 false，由调用方回退到 MarkdAI 对话。
    pub(super) fn trigger_copilot_continue(&mut self, ctx: &egui::Context) -> bool {
        if self.home || self.profile_page_active() || self.markd_ai_page_active() {
            return false;
        }
        if self.editor.read_only || !self.completion.has_continuation_channel() {
            return false;
        }
        let Some(block) = self.doc.blocks.get(self.editor.active) else {
            return false;
        };
        let buffer = editor::active_block_buffer(block, &self.editor, self.editor.active);
        if buffer.trim().is_empty() {
            self.status = "写作副驾驶：请先在要续写的段落里写一点内容".to_string();
            return false;
        }
        let len = buffer.chars().count();
        // 手动续写统一从当前块末尾接续：把选区收拢并把光标放到末尾。
        self.editor.sel = None;
        self.editor.cross_sel = None;
        self.editor.table_sel = None;
        self.editor.last_cursor = len;
        self.editor.caret_req = Some((self.editor.active, len));
        self.editor.focus_req = Some(self.editor.active);
        if !self
            .completion
            .request_manual_continue(ctx, &self.doc, &mut self.editor)
        {
            return false;
        }
        self.status = "写作副驾驶正在续写当前段落…（Tab 接受 / Esc 取消）".to_string();
        true
    }

    /// 把 MarkdAI 设置里的模型配置（OpenAI 兼容协议 + 已保存的 API Key）同步为续写兜底。
    pub(super) fn sync_copilot_from_markd_ai(&mut self) {
        let settings = MarkdAiSettings::load();
        let protocol = settings.protocol.trim();
        let cfg = if protocol.is_empty() || protocol == "openai-chat" {
            let key = markd_ai::load_api_key();
            if settings.base_url.trim().is_empty()
                || settings.model.trim().is_empty()
                || key.trim().is_empty()
            {
                None
            } else {
                Some(completion::CompletionApiConfig {
                    base_url: settings.base_url.trim().to_string(),
                    api_key: key.trim().to_string(),
                    model: settings.model.trim().to_string(),
                })
            }
        } else {
            None
        };
        self.completion.set_markd_ai_api_fallback(cfg);
    }

    /// 当前可用于 AI 指令的上下文：优先 Markdown 选区，其次光标所在块，再次整篇文档前段。
    fn current_ai_context_text(&self) -> Option<String> {
        if self.home || self.markd_ai_page_active() {
            return None;
        }
        let selected = editor::copy_selection_markdown(&self.doc, &self.editor)
            .unwrap_or_default()
            .trim()
            .to_string();
        if !selected.is_empty() {
            return Some(selected);
        }
        if let Some(block) = self.doc.blocks.get(self.editor.active) {
            let src = block.source().trim();
            if !src.is_empty() {
                return Some(src.to_string());
            }
        }
        let doc = self.doc.source();
        let doc = doc.trim();
        (!doc.is_empty()).then(|| doc.to_string())
    }

    /// 大纲右键菜单的 AI 动作：总结全文或针对某个标题所在小节续写 / 润色。
    pub(super) fn execute_outline_ai(&mut self, block: Option<usize>, action: OutlineAiAction) {
        let prompt = match action {
            OutlineAiAction::SummarizeDocument => {
                palette_ai_prompt(crate::features::PaletteAiAction::SummarizeDocument, "")
            }
            OutlineAiAction::ContinueSection | OutlineAiAction::PolishSection => {
                let Some(block) = block else {
                    self.status = "请右键具体的标题行来使用小节 AI 动作".to_string();
                    return;
                };
                let Some((title, section)) = self.outline_section_markdown(block) else {
                    self.status = "未找到对应的小节".to_string();
                    return;
                };
                let quoted = quote_for_ai_prompt(&section, 3000);
                if action == OutlineAiAction::ContinueSection {
                    format!(
                        "请续写当前文档中小节「{title}」的内容，从该小节末尾自然接续，保持原有风格、术语与 Markdown 结构；使用 propose 模式生成变更提案，不要改动该小节之外的内容。\n\n小节当前内容：\n\n{quoted}\n\n"
                    )
                } else {
                    format!(
                        "请润色当前文档中小节「{title}」的正文，改进表达与逻辑但不改变原意；使用 propose 模式生成变更提案，只修改这一小节。\n\n小节当前内容：\n\n{quoted}\n\n"
                    )
                }
            }
        };
        self.launch_markd_ai_prompt(prompt);
        self.status = "已将大纲 AI 指令填入 MarkdAI".to_string();
    }

    /// 取某个标题块对应小节的 Markdown（到下一个同级或更高级标题为止）。
    fn outline_section_markdown(&self, block: usize) -> Option<(String, String)> {
        let item = self.outline.iter().find(|it| it.block == block)?;
        let end = self
            .outline
            .iter()
            .filter(|it| it.block > block && it.level <= item.level)
            .map(|it| it.block)
            .min()
            .unwrap_or(self.doc.blocks.len());
        let mut parts = Vec::new();
        for b in block..end.min(self.doc.blocks.len()) {
            if let Some(blk) = self.doc.blocks.get(b) {
                parts.push(blk.source());
            }
        }
        Some((item.title.clone(), parts.join("\n\n")))
    }
}

/// 把一段文本转成 Markdown 引用并截断到上限字数（超出补「已截断」提示）。
fn quote_for_ai_prompt(text: &str, max_chars: usize) -> String {
    let total = text.chars().count();
    let body: String = text.chars().take(max_chars).collect();
    text_to_quote(&body, total > max_chars)
}

fn text_to_quote(body: &str, truncated: bool) -> String {
    let mut out = body
        .lines()
        .map(|l| format!("> {l}"))
        .collect::<Vec<_>>()
        .join("\n");
    if truncated {
        out.push_str("\n> …（已截断）");
    }
    out
}

/// 命令面板 AI 动作的指令文本（纯函数，便于单测）。
pub(super) fn palette_ai_prompt(action: crate::features::PaletteAiAction, context: &str) -> String {
    use crate::features::PaletteAiAction as A;
    let quoted = quote_for_ai_prompt(context, 2000);
    match action {
        A::OpenAssistant => String::new(),
        A::SummarizeDocument => {
            "请总结当前文档的核心要点，按 3–6 条列出；如果要写入文档，请使用 propose 模式在文末追加摘要。".to_string()
        }
        A::ProofreadDocument => {
            "请检查当前文档的错别字、语病、标点与表达问题，先列出发现的问题，再用 propose 模式给出修正后的变更提案。".to_string()
        }
        A::ContinueWriting => {
            "请续写当前文档中光标所在段落，从光标位置自然接下去，保持原有风格与 Markdown 结构；使用 propose 模式生成变更提案，不要改动无关段落。".to_string()
        }
        A::PolishSelection => {
            if context.trim().is_empty() {
                "请润色当前文档中光标所在的段落，改进表达与逻辑但不改变原意；需要写回文档时使用 propose 模式生成变更提案。".to_string()
            } else {
                format!("以下是用户选中或光标所在的内容：\n\n{quoted}\n\n请润色这段内容，改进表达与逻辑但不改变原意；需要写回文档时使用 propose 模式生成变更提案。\n\n")
            }
        }
        A::ExplainSelection => {
            if context.trim().is_empty() {
                "请解释当前文档中光标所在段落的内容，说明含义、关键概念及其在文档中的作用，不要直接改写原文。".to_string()
            } else {
                format!("请解释下面这段选中的内容，说明含义、关键概念及其在文档中的作用，不要直接改写原文：\n\n{quoted}\n\n")
            }
        }
        A::WorkspaceSearch => "请使用 markd_workspace_search 在当前工作区中查找相关笔记。".to_string(),
        A::PublishCheck => "请对当前文档执行「发布前检查」，先用 markd_apply_changeset（mode=propose）提交修复提案，不要直接覆盖全文。".to_string(),
    }
}
