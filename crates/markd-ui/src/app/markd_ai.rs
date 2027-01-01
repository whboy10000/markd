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
                let mut test_notice: Option<String> = None;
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
                                                    test_notice = Some("MCP 连接器名称不能为空".into());
                                                } else if !server.url.trim().is_empty() {
                                                    if server.url.starts_with("http://")
                                                        || server.url.starts_with("https://")
                                                    {
                                                        test_notice = Some(format!(
                                                            "配置校验通过：将以 HTTP 连接 {}",
                                                            server.url.trim()
                                                        ));
                                                    } else {
                                                        test_notice = Some(
                                                            "HTTP URL 需以 http:// 或 https:// 开头".into(),
                                                        );
                                                    }
                                                } else if !server.command.trim().is_empty() {
                                                    test_notice = Some(format!(
                                                        "配置校验通过：将启动命令 {} {}",
                                                        server.command.trim(),
                                                        server.args.join(" ")
                                                    ));
                                                } else {
                                                    test_notice = Some(
                                                        "请填写 stdio 启动命令或 HTTP URL".into(),
                                                    );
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
                            if let Some(notice) = &test_notice {
                                ui.label(
                                    egui::RichText::new(notice)
                                        .size(11.5)
                                        .color(Color32::from_rgb(37, 99, 235)),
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
                self.markd_ai_acp
                    .set_capabilities(markd_ui_acp::capabilities::CapabilityRuntime {
                        skills,
                        memories,
                        workflows: markd_ui_acp::capabilities::builtin_workflows(),
                    });
                self.markd_ai_acp
                    .set_memory_prefs(draft.memory.enabled, draft.memory.max_entries);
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
        let workspace_root = fallback_dir.clone();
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

        // P1：导出前检查等工作流发出的待发送 prompt：连接就绪后自动提交一次。
        if let Some(prompt) = self.markd_ai_auto_prompt.clone() {
            if self.markd_ai_acp.current_session_id().is_some() {
                self.markd_ai_auto_prompt = None;
                match self.markd_ai_acp.submit_prompt(&mut host, prompt) {
                    Ok(()) => {
                        self.markd_ai_input.clear();
                        if !cfg!(test) {
                            let mut s = MarkdAiSettings::load();
                            s.workflows.last_run = Some(format!(
                                "发布前检查 · {}",
                                std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_secs())
                                    .unwrap_or(0)
                            ));
                            let _ = s.save_files();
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
        self.markd_ai_acp
            .set_capabilities(markd_ui_acp::capabilities::CapabilityRuntime {
                skills,
                memories,
                workflows: markd_ui_acp::capabilities::builtin_workflows(),
            });
        self.markd_ai_acp
            .set_memory_prefs(ai_settings.memory.enabled, ai_settings.memory.max_entries);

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
