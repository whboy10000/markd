//! Author: aurelianus <aurelianus@126.com>

//! 特色功能：命令面板与快速打开、全文搜索、
//! 双向链接关系图、写作统计。

use crate::theme::Theme;
use crate::workspace;
use egui::{self, Align2, Color32, FontFamily, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
// ---------------------------------------------------------------- 命令

// Command 定义在 markd-core，供 UI 与 macOS 原生菜单共用；此处重导出保持
// `crate::features::Command` 这一历史路径继续可用。
pub use markd_core::command::Command;

// ---------------------------------------------------------------- 命令面板

#[derive(Clone, Copy, PartialEq)]
pub enum PaletteMode {
    Commands,
    Files,
}

/// 命令面板里的 AI 快捷动作（真实打开 MarkdAI 并把指令填入输入框）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteAiAction {
    OpenAssistant,
    SummarizeDocument,
    ProofreadDocument,
    ContinueWriting,
    PolishSelection,
    ExplainSelection,
    WorkspaceSearch,
    PublishCheck,
}

impl PaletteAiAction {
    pub fn all() -> [Self; 8] {
        [
            Self::OpenAssistant,
            Self::SummarizeDocument,
            Self::ProofreadDocument,
            Self::ContinueWriting,
            Self::PolishSelection,
            Self::ExplainSelection,
            Self::WorkspaceSearch,
            Self::PublishCheck,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::OpenAssistant => "AI：打开 MarkdAI 助手",
            Self::SummarizeDocument => "AI：总结当前文档",
            Self::ProofreadDocument => "AI：检查全文写作问题",
            Self::ContinueWriting => "AI：续写当前段落",
            Self::PolishSelection => "AI：润色选中内容",
            Self::ExplainSelection => "AI：解释选中内容",
            Self::WorkspaceSearch => "AI：在工作区中查找相关笔记",
            Self::PublishCheck => "AI：发布前检查",
        }
    }
}

/// 命令面板返回的选中项：普通命令或 AI 快捷动作。
#[derive(Clone, Debug, PartialEq)]
pub enum PalettePick {
    Command(Command),
    Ai(PaletteAiAction),
}

pub struct Palette {
    pub open: bool,
    pub query: String,
    pub mode: PaletteMode,
    pub cursor: usize,
    /// 快速打开时指定的扫描目录（空串表示使用工作区）。
    pub dir: String,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            mode: PaletteMode::Commands,
            cursor: 0,
            dir: String::new(),
        }
    }
}

impl Palette {
    pub fn open_with(&mut self, mode: PaletteMode) {
        self.open = true;
        self.mode = mode;
        self.query.clear();
        self.cursor = 0;
    }

    pub fn show(&mut self, ctx: &egui::Context, files: &[PathBuf]) -> Option<PalettePick> {
        if !self.open {
            return None;
        }
        let mut command_pick: Option<Command> = None;
        let mut ai_pick: Option<PaletteAiAction> = None;
        let mut close = false;
        egui::Window::new("命令面板")
            .open(&mut self.open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(440.0);
                let out = egui::TextEdit::singleline(&mut self.query)
                    .hint_text("输入命令、AI 动作或文件名，↑↓ 选择，Enter 执行…")
                    .desired_width(f32::INFINITY)
                    .show(ui);
                if out.response.changed() {
                    self.cursor = 0;
                }
                out.response.request_focus();

                if self.mode == PaletteMode::Files {
                    ui.horizontal(|ui| {
                        ui.label("路径");
                        ui.text_edit_singleline(&mut self.dir);
                        if ui
                            .button("选择 MD 文件…")
                            .on_hover_cursor(egui::CursorIcon::Default)
                            .clicked()
                        {
                            command_pick = Some(Command::OpenFileDialog);
                            close = true;
                        }
                    });
                }

                let q = self.query.trim().to_lowercase();
                let mut items: Vec<(String, PalettePick)> = match self.mode {
                    PaletteMode::Commands => Command::all()
                        .into_iter()
                        .map(|c| (c.label(), PalettePick::Command(c)))
                        .chain(
                            PaletteAiAction::all()
                                .into_iter()
                                .map(|a| (a.label().to_string(), PalettePick::Ai(a))),
                        )
                        .collect(),
                    PaletteMode::Files => files
                        .iter()
                        .map(|p| {
                            (
                                p.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_string(),
                                PalettePick::Command(Command::OpenFile(p.clone())),
                            )
                        })
                        .collect(),
                };
                items.retain(|(name, _)| q.is_empty() || name.to_lowercase().contains(&q));
                if items.is_empty() {
                    ui.label(RichText::new("无匹配项").color(Color32::GRAY));
                    return;
                }
                let (up, down, enter) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::ArrowUp),
                        i.key_pressed(egui::Key::ArrowDown),
                        i.key_pressed(egui::Key::Enter),
                    )
                });
                if up {
                    self.cursor = self.cursor.saturating_sub(1);
                }
                if down {
                    self.cursor = (self.cursor + 1).min(items.len() - 1);
                }
                self.cursor = self.cursor.min(items.len() - 1);
                if enter {
                    match &items[self.cursor].1 {
                        PalettePick::Command(c) => command_pick = Some(c.clone()),
                        PalettePick::Ai(a) => ai_pick = Some(*a),
                    }
                    close = true;
                }
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for (i, (name, cmd)) in items.iter().enumerate() {
                            let r = ui.selectable_label(i == self.cursor, name);
                            if r.clicked() {
                                match cmd {
                                    PalettePick::Command(c) => command_pick = Some(c.clone()),
                                    PalettePick::Ai(a) => ai_pick = Some(*a),
                                }
                                close = true;
                            }
                        }
                    });
            });
        if close {
            self.open = false;
        }
        command_pick
            .map(PalettePick::Command)
            .or(ai_pick.map(PalettePick::Ai))
    }
}

// ---------------------------------------------------------------- 全文搜索

#[derive(Clone)]
pub struct SearchHit {
    pub path: PathBuf,
    pub line: usize,
    pub text: String,
}

pub struct SearchPanel {
    pub open: bool,
    pub query: String,
    pub hits: Vec<SearchHit>,
}

impl Default for SearchPanel {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            hits: Vec::new(),
        }
    }
}

impl SearchPanel {
    pub fn run(&mut self, root: Option<&Path>) {
        self.hits.clear();
        let q = self.query.trim().to_lowercase();
        if q.is_empty() {
            return;
        }
        if let Some(root) = root {
            for p in workspace::collect_markdown(root) {
                if let Ok(s) = workspace::read(&p) {
                    for (i, line) in s.lines().enumerate() {
                        if line.to_lowercase().contains(&q) && self.hits.len() < 500 {
                            self.hits.push(SearchHit {
                                path: p.clone(),
                                line: i + 1,
                                text: line.trim().to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, root: Option<&Path>) -> Option<(PathBuf, usize)> {
        if !self.open {
            return None;
        }
        let mut jump: Option<(PathBuf, usize)> = None;
        let mut run = false;
        egui::Window::new("工作区全文搜索")
            .open(&mut self.open)
            .resizable(true)
            .default_width(620.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let out = egui::TextEdit::singleline(&mut self.query)
                        .hint_text("搜索所有 Markdown 文件…")
                        .desired_width(420.0)
                        .show(ui);
                    out.response.request_focus();
                    if ui.button("搜索").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        run = true;
                    }
                });
                ui.label(
                    RichText::new(format!("命中 {} 条", self.hits.len()))
                        .small()
                        .color(Color32::GRAY),
                );
                egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .show(ui, |ui| {
                        for h in &self.hits {
                            let name = h.path.file_name().unwrap_or_default().to_string_lossy();
                            let r = ui.selectable_label(
                                false,
                                format!("{}:{}  {}", name, h.line, h.text),
                            );
                            if r.clicked() {
                                jump = Some((h.path.clone(), h.line.saturating_sub(1)));
                            }
                        }
                    });
            });
        if run {
            self.run(root);
        }
        jump
    }
}

// ---------------------------------------------------------------- 双向链接

pub struct GraphPanel {
    pub open: bool,
}

impl Default for GraphPanel {
    fn default() -> Self {
        Self { open: false }
    }
}

impl GraphPanel {
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        links: &HashMap<String, Vec<String>>,
        theme: &Theme,
    ) -> Option<String> {
        if !self.open {
            return None;
        }
        let mut open_file: Option<String> = None;
        egui::Window::new("双向链接关系图")
            .open(&mut self.open)
            .resizable(true)
            .default_size([560.0, 460.0])
            .show(ctx, |ui| {
                let mut names: Vec<String> = links.keys().cloned().collect();
                for v in links.values() {
                    for n in v {
                        if !names.contains(n) {
                            names.push(n.clone());
                        }
                    }
                }
                names.sort();
                names.dedup();
                if names.is_empty() {
                    ui.label("在文档里用 #标签 建立关联后，这里会显示关系图。");
                    return;
                }
                let n = names.len();
                let radius = 160.0_f32.max(n as f32 * 12.0);
                let size = radius * 2.0 + 120.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(size, size), Sense::hover());
                let center = rect.center();
                let mut pos: HashMap<String, Pos2> = HashMap::new();
                for (i, name) in names.iter().enumerate() {
                    let a = std::f32::consts::TAU * (i as f32) / (n as f32);
                    pos.insert(
                        name.clone(),
                        Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin()),
                    );
                }
                // 先收集每个节点的交互响应（画线之前）：悬停哪个节点决定连线高亮，
                // 点击哪个节点决定打开哪个文档。
                let node_r = 26.0_f32;
                let mut hits: Vec<(usize, egui::Response)> = Vec::new();
                for (i, name) in names.iter().enumerate() {
                    if let Some(c) = pos.get(name) {
                        let r = Rect::from_center_size(*c, Vec2::splat(node_r * 2.0));
                        let resp = ui.interact(r, ui.scope_id().with(name), Sense::click());
                        hits.push((i, resp));
                    }
                }
                let hovered_name: Option<&str> = hits
                    .iter()
                    .find(|(_, r)| r.hovered())
                    .map(|(i, _)| names[*i].as_str());
                let p = ui.painter();
                // 连线：默认用主题色画粗一些（浅色主题下硬编码的灰蓝细线看不清）。
                // 悬停节点时，与它相连的线（出边+入边）用强调色加粗高亮，
                // 无关的线淡出——线条之间的关系一眼可辨。
                let idle_stroke = Stroke::new(1.8, theme.dim.gamma_multiply(0.7));
                let hot_stroke = Stroke::new(2.6, theme.accent);
                let faded_stroke = Stroke::new(1.2, theme.dim.gamma_multiply(0.22));
                let mut edges: Vec<(&String, &String)> = Vec::new();
                for (src, targets) in links {
                    for t in targets {
                        edges.push((src, t));
                    }
                }
                for (src, t) in &edges {
                    if let (Some(a), Some(b)) = (pos.get(*src), pos.get(*t)) {
                        let stroke = if let Some(h) = hovered_name {
                            if src.as_str() == h || t.as_str() == h {
                                hot_stroke
                            } else {
                                faded_stroke
                            }
                        } else {
                            idle_stroke
                        };
                        p.line_segment([*a, *b], stroke);
                        // 方向箭头：在线的目标端画一个小三角，双向链接两端各有一个。
                        let dir = (*b - *a).normalized();
                        if dir.is_finite() {
                            let tip = *b - dir * (node_r + 3.0);
                            let back = tip - dir * 8.0;
                            let perp = Vec2::new(-dir.y, dir.x) * 3.5;
                            p.add(egui::Shape::convex_polygon(
                                vec![tip, back + perp, back - perp],
                                stroke.color,
                                egui::Stroke::NONE,
                            ));
                        }
                    }
                }
                // 节点：面板色填充 + 强调色描边，悬停时填充淡强调色并显示完整文件名。
                for (i, resp) in hits {
                    let name = &names[i];
                    if let Some(c) = pos.get(name) {
                        if resp.hovered() {
                            p.circle_filled(*c, node_r, theme.accent.gamma_multiply(0.15));
                        } else {
                            p.circle_filled(*c, node_r, theme.panel);
                        }
                        let stroke = if resp.hovered() {
                            Stroke::new(2.5, theme.link)
                        } else {
                            Stroke::new(2.0, theme.accent)
                        };
                        p.circle_stroke(*c, node_r, stroke);
                        let short: String = name.chars().take(4).collect();
                        p.text(
                            *c,
                            Align2::CENTER_CENTER,
                            short,
                            FontId::new(11.0, FontFamily::Proportional),
                            theme.text,
                        );
                        let resp = resp.on_hover_text(name.clone());
                        if resp.clicked() {
                            open_file = Some(name.clone());
                        }
                    }
                }
            });
        open_file
    }
}

// ---------------------------------------------------------------- 写作统计

pub use crate::writing_stats::WritingStats;
