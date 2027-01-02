//! 只读「Agent 终端」：展示 ACP 工具事件里的 Shell 调用（命令、工作目录、输出、退出码、耗时）。
//!
//! 只读模型不持有 PTY，也不接收键盘输入；长输出按 2000 行 / 100 KB 截断（保留尾部），
//! 完整日志另存一份供「查看完整日志」复制，不重新喂回模型。

use crate::theme::Theme;
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, RichText, ScrollArea, Stroke, Ui, pos2, vec2,
};
use std::collections::VecDeque;
use std::time::Instant;

pub const MAX_AGENT_OUTPUT_LINES: usize = 2000;
pub const MAX_AGENT_OUTPUT_BYTES: usize = 100 * 1024;
const MAX_FULL_LOG_BYTES: usize = 4 * 1024 * 1024;
const MAX_AGENT_RECORDS: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentCommandStatus {
    Running,
    Exited(i32),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct AgentShellRecord {
    pub id: String,
    pub source_agent: String,
    pub document: String,
    pub cwd: String,
    pub command: String,
    /// 完整输出（受 4 MB 防护上限约束，仅供查看/复制，不喂回模型）。
    pub full_output: String,
    /// 截断后的展示文本（尾部最多 2000 行 / 100 KB）。
    pub shown_output: String,
    pub truncated: bool,
    pub status: AgentCommandStatus,
    pub started_at: Instant,
    pub duration_ms: Option<u64>,
}

impl AgentShellRecord {
    pub fn is_running(&self) -> bool {
        matches!(self.status, AgentCommandStatus::Running)
    }
}

/// 纯函数：按行数与字节数截断输出（保留尾部，适合命令输出末尾的结论）。
pub fn truncate_agent_output(full: &str) -> (String, bool) {
    let mut truncated = false;
    let mut text = full.to_string();
    if text.len() > MAX_AGENT_OUTPUT_BYTES {
        // 从字符边界切片，保留尾部。
        let mut start = text.len() - MAX_AGENT_OUTPUT_BYTES;
        while start < text.len() && !text.is_char_boundary(start) {
            start += 1;
        }
        text = text[start..].to_string();
        truncated = true;
    }
    let line_count = text.lines().count();
    if line_count > MAX_AGENT_OUTPUT_LINES {
        let skip = line_count - MAX_AGENT_OUTPUT_LINES;
        let cut = text
            .char_indices()
            .filter(|(_, c)| *c == '\n')
            .nth(skip - 1)
            .map(|(i, _)| i + 1)
            .unwrap_or(0);
        text = text[cut..].to_string();
        truncated = true;
    }
    (text, truncated)
}

fn cap_full_log(mut s: String) -> String {
    if s.len() > MAX_FULL_LOG_BYTES {
        let mut start = s.len() - MAX_FULL_LOG_BYTES;
        while start < s.len() && !s.is_char_boundary(start) {
            start += 1;
        }
        s = s[start..].to_string();
    }
    s
}

#[derive(Default)]
pub struct AgentTerminal {
    records: VecDeque<AgentShellRecord>,
    unseen: usize,
    view_log_id: Option<String>,
}

impl AgentTerminal {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn records(&self) -> &VecDeque<AgentShellRecord> {
        &self.records
    }

    pub fn has_records(&self) -> bool {
        !self.records.is_empty()
    }

    pub fn unseen_count(&self) -> usize {
        self.unseen
    }

    pub fn mark_seen(&mut self) {
        self.unseen = 0;
    }

    pub fn has_running(&self) -> bool {
        self.records.iter().any(|r| r.is_running())
    }

    pub fn clear(&mut self) {
        self.records.clear();
        self.unseen = 0;
        self.view_log_id = None;
    }

    /// 记录或更新一条 Shell 命令（按 id 去重更新，保持首次出现顺序）。
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_command(
        &mut self,
        id: &str,
        source_agent: &str,
        document: &str,
        cwd: &str,
        command: &str,
        output: &str,
        status: AgentCommandStatus,
        duration_ms: Option<u64>,
    ) {
        let full = cap_full_log(output.to_string());
        let (shown, truncated) = truncate_agent_output(&full);
        if let Some(rec) = self.records.iter_mut().find(|r| r.id == id) {
            if !source_agent.is_empty() {
                rec.source_agent = source_agent.to_string();
            }
            if !document.is_empty() {
                rec.document = document.to_string();
            }
            if !cwd.is_empty() {
                rec.cwd = cwd.to_string();
            }
            if !command.is_empty() {
                rec.command = command.to_string();
            }
            rec.full_output = full;
            rec.shown_output = shown;
            rec.truncated = truncated;
            let was_running = rec.is_running();
            rec.status = status;
            if duration_ms.is_some() {
                rec.duration_ms = duration_ms;
            }
            if was_running && !rec.is_running() && rec.duration_ms.is_none() {
                rec.duration_ms = Some(rec.started_at.elapsed().as_millis() as u64);
            }
            return;
        }
        self.records.push_back(AgentShellRecord {
            id: id.to_string(),
            source_agent: if source_agent.is_empty() {
                "Agent".to_string()
            } else {
                source_agent.to_string()
            },
            document: document.to_string(),
            cwd: cwd.to_string(),
            command: command.to_string(),
            full_output: full,
            shown_output: shown,
            truncated,
            status,
            started_at: Instant::now(),
            duration_ms,
        });
        while self.records.len() > MAX_AGENT_RECORDS {
            self.records.pop_front();
        }
        self.unseen = self.unseen.saturating_add(1).min(99);
    }

    /// 渲染只读 Agent 终端主体（不能输入、不共享用户 PTY）。
    pub fn paint_body(&mut self, ui: &mut Ui, body_rect: egui::Rect, theme: &Theme) {
        let dark = theme.kind.is_dark();
        let bg = if dark {
            Color32::from_rgb(24, 26, 31)
        } else {
            Color32::from_rgb(248, 249, 251)
        };
        let border = if dark {
            Color32::from_rgb(52, 56, 66)
        } else {
            Color32::from_rgb(224, 228, 236)
        };
        let text = theme.text;
        let dim = theme.dim;
        let accent = theme.accent;
        let mut copy_text: Option<String> = None;
        let mut open_log: Option<String> = None;
        let mut close_log = false;
        if let Some(id) = self.view_log_id.clone() {
            if let Some(rec) = self.records.iter().find(|r| r.id == id) {
                let mut open = true;
                let title = format!("完整日志 · {}", rec.command.lines().next().unwrap_or(""));
                egui::Window::new(title)
                    .id(egui::Id::unique("agent_terminal_full_log"))
                    .open(&mut open)
                    .default_width(720.0)
                    .default_height(460.0)
                    .collapsible(false)
                    .show(ui.ctx(), |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("复制完整日志").clicked() {
                                copy_text = Some(rec.full_output.clone());
                            }
                            if ui.button("关闭").clicked() {
                                close_log = true;
                            }
                        });
                        ui.separator();
                        ScrollArea::both()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&rec.full_output)
                                            .monospace()
                                            .size(12.0)
                                            .color(text),
                                    )
                                    .selectable(true)
                                    .wrap(),
                                );
                            });
                    });
                if !open {
                    close_log = true;
                }
            } else {
                close_log = true;
            }
        }
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(body_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                egui::Frame::NONE
                    .fill(bg)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_min_size(body_rect.size() - vec2(2.0, 2.0));
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Agent 终端 · 只读")
                                    .size(12.5)
                                    .strong()
                                    .color(text),
                            );
                            ui.label(
                                RichText::new("来自 ACP 工具事件的 Shell 调用；不能在此输入命令，也不会影响你的终端会话")
                                    .size(11.0)
                                    .color(dim),
                            );
                        });
                        ui.add_space(4.0);
                        ui.separator();
                        if self.records.is_empty() {
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new("还没有 Agent 命令记录。智能体通过 Shell 执行命令后会自动出现在这里。")
                                    .size(12.0)
                                    .color(dim),
                            );
                            return;
                        }
                        ScrollArea::vertical()
                            .id_salt("agent_terminal_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for rec in self.records.iter().rev() {
                                    egui::Frame::NONE
                                        .fill(if dark {
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 5)
                                        } else {
                                            Color32::from_rgba_unmultiplied(0, 0, 0, 4)
                                        })
                                        .stroke(Stroke::new(1.0, border))
                                        .corner_radius(CornerRadius::same(7))
                                        .inner_margin(egui::Margin::same(8))
                                        .show(ui, |ui| {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(
                                                    RichText::new("Agent")
                                                        .size(11.0)
                                                        .strong()
                                                        .color(accent),
                                                );
                                                ui.label(
                                                    RichText::new(format!("· {}", rec.source_agent))
                                                        .size(11.0)
                                                        .color(dim),
                                                );
                                                if !rec.document.is_empty() {
                                                    ui.label(
                                                        RichText::new(format!("· {}", rec.document))
                                                            .size(11.0)
                                                            .color(dim),
                                                    );
                                                }
                                            });
                                            if !rec.cwd.is_empty() {
                                                ui.label(
                                                    RichText::new(format!("cwd: {}", rec.cwd))
                                                        .size(10.5)
                                                        .color(dim),
                                                );
                                            }
                                            ui.label(
                                                RichText::new(format!(
                                                    "$ {}",
                                                    rec.command.trim()
                                                ))
                                                .monospace()
                                                .size(12.0)
                                                .color(text),
                                            );
                                            if !rec.shown_output.trim().is_empty() {
                                                egui::Frame::NONE
                                                    .fill(if dark {
                                                        Color32::from_rgb(17, 19, 23)
                                                    } else {
                                                        Color32::from_rgb(255, 255, 255)
                                                    })
                                                    .corner_radius(CornerRadius::same(4))
                                                    .inner_margin(egui::Margin::same(6))
                                                    .show(ui, |ui| {
                                                        ui.set_width((ui.available_width()).max(120.0));
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&rec.shown_output)
                                                                    .monospace()
                                                                    .size(11.5)
                                                                    .color(text),
                                                            )
                                                            .selectable(true)
                                                            .wrap(),
                                                        );
                                                    });
                                            }
                                            if rec.truncated {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "输出已截断（仅显示末尾 {MAX_AGENT_OUTPUT_LINES} 行 / {} KB）",
                                                        MAX_AGENT_OUTPUT_BYTES / 1024
                                                    ))
                                                    .size(10.5)
                                                    .color(Color32::from_rgb(217, 119, 6)),
                                                );
                                            }
                                            ui.horizontal_wrapped(|ui| {
                                                let (status_text, status_color) = match &rec.status {
                                                    AgentCommandStatus::Running => (
                                                        "● 运行中…".to_string(),
                                                        Color32::from_rgb(37, 99, 235),
                                                    ),
                                                    AgentCommandStatus::Exited(0) => (
                                                        "✓ 退出码 0".to_string(),
                                                        Color32::from_rgb(22, 163, 74),
                                                    ),
                                                    AgentCommandStatus::Exited(code) => (
                                                        format!("✗ 退出码 {code}"),
                                                        Color32::from_rgb(220, 38, 38),
                                                    ),
                                                    AgentCommandStatus::Failed(msg) => (
                                                        format!("✗ 失败：{msg}"),
                                                        Color32::from_rgb(220, 38, 38),
                                                    ),
                                                };
                                                ui.label(
                                                    RichText::new(status_text)
                                                        .size(11.0)
                                                        .color(status_color),
                                                );
                                                if let Some(ms) = rec.duration_ms {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "· {:.2}s",
                                                            ms as f64 / 1000.0
                                                        ))
                                                        .size(11.0)
                                                        .color(dim),
                                                    );
                                                }
                                                if !rec.shown_output.is_empty()
                                                    && ui.small_button("复制输出").clicked()
                                                {
                                                    copy_text = Some(rec.shown_output.clone());
                                                }
                                                if rec.truncated
                                                    && ui.small_button("查看完整日志").clicked()
                                                {
                                                    open_log = Some(rec.id.clone());
                                                }
                                            });
                                        });
                                    ui.add_space(6.0);
                                }
                            });
                    });
            },
        );
        if let Some(t) = copy_text {
            ui.ctx().copy_text(t);
        }
        if let Some(id) = open_log {
            self.view_log_id = Some(id);
        }
        if close_log {
            self.view_log_id = None;
        }
    }
}

/// 供顶部切换页签绘制使用的辅助（不对应终端 PTY 页签）。
pub fn paint_agent_switch(
    ui: &Ui,
    rect: egui::Rect,
    show_agent: bool,
    unseen: usize,
    running: bool,
    text: Color32,
    dim: Color32,
    active_bg: Color32,
) {
    let w = rect.width() / 2.0;
    let left = egui::Rect::from_min_size(rect.min, vec2(w, rect.height()));
    let right = egui::Rect::from_min_size(pos2(rect.min.x + w, rect.min.y), vec2(w, rect.height()));
    let p = ui.painter();
    for (r, active) in [(left, !show_agent), (right, show_agent)] {
        if active {
            p.rect_filled(r.shrink2(vec2(2.0, 2.0)), CornerRadius::same(5), active_bg);
        }
    }
    p.text(
        left.center(),
        Align2::CENTER_CENTER,
        "我的终端",
        FontId::new(11.5, FontFamily::Proportional),
        if !show_agent { text } else { dim },
    );
    let agent_label = if unseen > 0 {
        format!("Agent 终端 ●{unseen}")
    } else if running {
        "Agent 终端 ●".to_string()
    } else {
        "Agent 终端".to_string()
    };
    p.text(
        right.center(),
        Align2::CENTER_CENTER,
        agent_label,
        FontId::new(11.5, FontFamily::Proportional),
        if show_agent { text } else { dim },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_long_output_by_lines_and_bytes_keeping_tail() {
        let many: String = (0..2500).map(|i| format!("line-{i}\n")).collect();
        let (shown, truncated) = truncate_agent_output(&many);
        assert!(truncated);
        assert_eq!(shown.lines().count(), MAX_AGENT_OUTPUT_LINES);
        assert!(shown.ends_with("line-2499\n"));
        assert!(!shown.contains("line-0\n"));

        let big = "x".repeat(MAX_AGENT_OUTPUT_BYTES + 1234) + "TAIL";
        let (shown, truncated) = truncate_agent_output(&big);
        assert!(truncated);
        assert!(shown.len() <= MAX_AGENT_OUTPUT_BYTES);
        assert!(shown.ends_with("TAIL"));
    }

    #[test]
    fn upsert_updates_running_to_exited_and_tracks_unseen() {
        let mut term = AgentTerminal::new();
        term.upsert_command(
            "t1",
            "markd-agent",
            "docs/算法/冒泡排序.md",
            "/workspace",
            "python3 /tmp/bubble_check.py",
            "running…",
            AgentCommandStatus::Running,
            None,
        );
        assert_eq!(term.records().len(), 1);
        assert_eq!(term.unseen_count(), 1);
        assert!(term.has_running());
        assert!(term.records()[0].is_running());

        term.upsert_command(
            "t1",
            "markd-agent",
            "docs/算法/冒泡排序.md",
            "/workspace",
            "python3 /tmp/bubble_check.py",
            "[3, 1, 2] -> [1, 2, 3]\n",
            AgentCommandStatus::Exited(0),
            Some(420),
        );
        assert_eq!(term.records().len(), 1, "同一 tool id 更新而不是追加");
        let rec = &term.records()[0];
        assert_eq!(rec.status, AgentCommandStatus::Exited(0));
        assert_eq!(rec.duration_ms, Some(420));
        assert!(rec.shown_output.contains("[3, 1, 2] -> [1, 2, 3]"));
        assert!(!term.has_running());
        assert_eq!(term.unseen_count(), 1);
        term.mark_seen();
        assert_eq!(term.unseen_count(), 0);
    }

    #[test]
    fn max_records_bounded_and_clear_resets() {
        let mut term = AgentTerminal::new();
        for i in 0..(MAX_AGENT_RECORDS + 5) {
            term.upsert_command(
                &format!("t{i}"),
                "agent",
                "",
                "",
                "echo hi",
                "hi",
                AgentCommandStatus::Exited(0),
                Some(1),
            );
        }
        assert_eq!(term.records().len(), MAX_AGENT_RECORDS);
        assert_eq!(
            term.records().back().unwrap().id,
            format!("t{}", MAX_AGENT_RECORDS + 4)
        );
        term.clear();
        assert!(!term.has_records());
        assert_eq!(term.unseen_count(), 0);
    }
}
