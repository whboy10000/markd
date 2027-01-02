//! P2-C：导出前本地检查、AI 发布前检查面板与翻译草稿入口。
//!
//! 本地检查完全离线（不调用网络、不耗 token），结果只作为提示；AI 修复仍通过
//! `markd_apply_changeset(mode=propose)` 回到用户确认的提案流程，绝不直接覆盖源文档。

use super::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExportPrecheckKind {
    Pdf,
    Pandoc,
    Html,
    /// 命令面板 / 工作流入口：只检查，不绑定某个导出对话框。
    None,
}

impl ExportPrecheckKind {
    pub(super) fn label(self) -> &'static str {
        match self {
            ExportPrecheckKind::Pdf => "PDF 导出",
            ExportPrecheckKind::Pandoc => "Pandoc 导出",
            ExportPrecheckKind::Html => "HTML 导出",
            ExportPrecheckKind::None => "发布前检查",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrecheckSeverity {
    Error,
    Warning,
    Info,
}

impl PrecheckSeverity {
    pub(super) fn label(self) -> &'static str {
        match self {
            PrecheckSeverity::Error => "错误",
            PrecheckSeverity::Warning => "警告",
            PrecheckSeverity::Info => "建议",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PrecheckIssue {
    pub severity: PrecheckSeverity,
    pub title: String,
    pub detail: String,
    /// 1-based 行号（0 表示文档级问题）。
    pub line: usize,
    /// 0-based 块下标，用于定位。
    pub block: usize,
    pub anchor: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct PrecheckReport {
    pub issues: Vec<PrecheckIssue>,
}

impl PrecheckReport {
    pub(super) fn errors(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == PrecheckSeverity::Error)
            .count()
    }
    pub(super) fn warnings(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == PrecheckSeverity::Warning)
            .count()
    }
    pub(super) fn infos(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == PrecheckSeverity::Info)
            .count()
    }
}

/// 常用产品名/术语的推荐写法（命中时给出建议，不阻断导出）。
const TERM_GLOSSARY: &[(&str, &str)] = &[
    ("Github", "GitHub"),
    ("Gitlab", "GitLab"),
    ("Javascript", "JavaScript"),
    ("Typescript", "TypeScript"),
    ("MacOS", "macOS"),
    ("Wifi", "Wi‑Fi"),
];

fn line_to_block_map(doc: &crate::document::Document) -> Vec<usize> {
    // 返回每个（1-based）行号对应的块下标；Document::source() 用 '\n' 拼接块源码。
    let mut map = Vec::new();
    for (bi, block) in doc.blocks.iter().enumerate() {
        let src = block.source();
        let count = src.split('\n').count().max(1);
        for _ in 0..count {
            map.push(bi);
        }
    }
    map
}

fn block_for_line(map: &[usize], line: usize) -> usize {
    if map.is_empty() || line == 0 {
        return 0;
    }
    map.get(line - 1).copied().unwrap_or(map.len() - 1)
}

fn strip_inline_code(line: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    for ch in line.chars() {
        if ch == '`' {
            in_code = !in_code;
            out.push(' ');
        } else if in_code {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out
}

fn percent_decode_simple(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn normalize_link_target(raw: &str) -> String {
    let mut t = raw.trim();
    if t.starts_with('<') {
        if let Some(end) = t.find('>') {
            t = &t[1..end];
        }
    } else {
        // 去掉链接标题：[x](path "title")
        if let Some(ws) = t.find(char::is_whitespace) {
            t = &t[..ws];
        }
    }
    t.trim().to_string()
}

/// 从一行 Markdown 里提取 `![alt](target)` / `[text](target)`。
fn extract_links(line: &str) -> Vec<(bool, String, String)> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let is_image = chars[i] == '!' && i + 1 < chars.len() && chars[i + 1] == '[';
        let bracket_start = if is_image {
            if i + 1 < chars.len() && chars[i + 1] == '[' {
                i + 1
            } else {
                i += 1;
                continue;
            }
        } else if chars[i] == '[' {
            i
        } else {
            i += 1;
            continue;
        };
        // 找 ]
        let mut j = bracket_start + 1;
        let mut depth = 1;
        while j < chars.len() && depth > 0 {
            match chars[j] {
                '[' => depth += 1,
                ']' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            j += 1;
        }
        if j >= chars.len() || chars.get(j) != Some(&']') {
            i += 1;
            continue;
        }
        let text: String = chars[bracket_start + 1..j].iter().collect();
        if chars.get(j + 1) != Some(&'(') {
            i += 1;
            continue;
        }
        let mut k = j + 2;
        let mut pdepth = 1;
        while k < chars.len() && pdepth > 0 {
            match chars[k] {
                '(' => pdepth += 1,
                ')' => pdepth -= 1,
                _ => {}
            }
            if pdepth == 0 {
                break;
            }
            k += 1;
        }
        if k >= chars.len() || chars.get(k) != Some(&')') {
            i += 1;
            continue;
        }
        let raw: String = chars[j + 2..k].iter().collect();
        out.push((is_image, text, raw));
        i = k + 1;
    }
    out
}

/// 离线发布前检查：Front Matter 必填项、标题跳级/重复锚点、断链/断图/空链接、
/// 代码围栏未闭合、术语表命中。不访问网络、不访问索引、不修改文档。
pub(super) fn run_local_precheck(doc: &crate::document::Document) -> PrecheckReport {
    let source = doc.source();
    let lines: Vec<&str> = source.lines().collect();
    let block_map = line_to_block_map(doc);
    let base_dir: Option<PathBuf> = doc
        .path
        .as_ref()
        .and_then(|p| p.parent())
        .map(PathBuf::from);
    let mut issues = Vec::new();
    let push = |issues: &mut Vec<PrecheckIssue>,
                severity: PrecheckSeverity,
                title: &str,
                detail: String,
                line: usize,
                anchor: Option<String>| {
        let block = block_for_line(&block_map, line);
        issues.push(PrecheckIssue {
            severity,
            title: title.to_string(),
            detail,
            line,
            block,
            anchor,
        });
    };

    // ---- Front Matter ----
    let mut fm_end = 0usize;
    if lines.first().map(|l| l.trim() == "---").unwrap_or(false) {
        if let Some(close) = lines
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, l)| l.trim() == "---")
            .map(|(i, _)| i)
        {
            fm_end = close + 1;
            let mut keys = HashSet::new();
            for l in &lines[1..close] {
                if let Some((key, _)) = l.split_once(':') {
                    keys.insert(key.trim().to_string());
                }
            }
            for required in ["title", "date"] {
                if !keys.contains(required) {
                    push(
                        &mut issues,
                        PrecheckSeverity::Warning,
                        "Front Matter 缺少必填项",
                        format!("建议补充 `{required}` 字段"),
                        1,
                        None,
                    );
                }
            }
        } else {
            push(
                &mut issues,
                PrecheckSeverity::Error,
                "Front Matter 未闭合",
                "起始 --- 没有对应的结束 ---".to_string(),
                1,
                None,
            );
        }
    } else if !source.trim().is_empty() {
        push(
            &mut issues,
            PrecheckSeverity::Info,
            "缺少 Front Matter",
            "发布前建议在文档顶部添加 front matter（至少包含 title、date）".to_string(),
            0,
            None,
        );
    }

    // ---- 逐行检查 ----
    let mut fence: Option<(char, usize, usize)> = None; // (marker, count, opening line)
    let mut prev_heading: usize = 0;
    let mut seen_anchors: HashSet<String> = HashSet::new();
    for (idx, raw_line) in lines.iter().enumerate() {
        let line_no = idx + 1;
        if line_no <= fm_end {
            continue;
        }
        let trimmed = raw_line.trim_start();
        // 代码围栏
        let mut fence_char = '\0';
        let mut fence_count = 0usize;
        for ch in ['`', '~'] {
            if trimmed.starts_with(&ch.to_string().repeat(3)) {
                fence_char = ch;
                fence_count = trimmed.chars().take_while(|c| *c == ch).count();
                break;
            }
        }
        if let Some((marker, count, _open_line)) = fence {
            if fence_char == marker
                && fence_count >= count
                && trimmed[fence_count..].trim().is_empty()
            {
                fence = None;
            }
            continue;
        }
        if fence_char != '\0' {
            fence = Some((fence_char, fence_count, line_no));
            continue;
        }

        // 标题层级与重复锚点
        if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|c| *c == '#').count();
            let rest = trimmed[level..].trim_start();
            if (1..=6).contains(&level)
                && trimmed
                    .chars()
                    .nth(level)
                    .map(|c| c.is_whitespace())
                    .unwrap_or(false)
            {
                if prev_heading > 0 && level > prev_heading + 1 {
                    push(
                        &mut issues,
                        PrecheckSeverity::Warning,
                        "标题层级跳级",
                        format!("H{prev_heading} 直接跳到 H{level}，建议补齐中间层级"),
                        line_no,
                        None,
                    );
                }
                prev_heading = level;
                let slug = crate::anchor::slugify(rest);
                if !slug.is_empty() && !seen_anchors.insert(slug.clone()) {
                    push(
                        &mut issues,
                        PrecheckSeverity::Warning,
                        "重复标题锚点",
                        format!(
                            "标题 `{rest}` 的锚点 `#{slug}` 与前面的标题重复，站内跳转会落到第一个标题"
                        ),
                        line_no,
                        Some(slug),
                    );
                }
            }
        }

        // 链接与图片（跳过行内代码）
        let link_line = strip_inline_code(raw_line);
        for (is_image, text, raw_target) in extract_links(&link_line) {
            let target = normalize_link_target(&raw_target);
            if target.is_empty() {
                push(
                    &mut issues,
                    PrecheckSeverity::Error,
                    if is_image {
                        "空图片地址"
                    } else {
                        "空链接"
                    },
                    format!(
                        "`{}` 的地址为空",
                        if text.trim().is_empty() {
                            "链接"
                        } else {
                            text.trim()
                        }
                    ),
                    line_no,
                    None,
                );
                continue;
            }
            let lower = target.to_ascii_lowercase();
            if target.starts_with('#')
                || lower.starts_with("http://")
                || lower.starts_with("https://")
                || lower.starts_with("mailto:")
                || lower.starts_with("data:")
                || lower.starts_with("tel:")
            {
                continue;
            }
            let path_part = target
                .split('#')
                .next()
                .unwrap_or("")
                .split('?')
                .next()
                .unwrap_or("");
            if path_part.is_empty() {
                continue;
            }
            let decoded = percent_decode_simple(path_part);
            let target_path = Path::new(&decoded);
            let resolved = if target_path.is_absolute() {
                target_path.to_path_buf()
            } else if let Some(base) = &base_dir {
                base.join(target_path)
            } else {
                continue;
            };
            if !resolved.exists() {
                if is_image {
                    push(
                        &mut issues,
                        PrecheckSeverity::Error,
                        "断图",
                        format!("找不到图片 `{target}`"),
                        line_no,
                        None,
                    );
                } else {
                    push(
                        &mut issues,
                        PrecheckSeverity::Warning,
                        "断链",
                        format!("找不到链接目标 `{target}`"),
                        line_no,
                        None,
                    );
                }
            }
        }

        // 术语表命中（大小写敏感，避免误报普通词）
        for (wrong, right) in TERM_GLOSSARY {
            if raw_line.contains(wrong) && !raw_line.contains(right) {
                push(
                    &mut issues,
                    PrecheckSeverity::Info,
                    "术语一致性",
                    format!("建议将「{wrong}」统一写作「{right}」"),
                    line_no,
                    None,
                );
            }
        }
    }
    // AST 解析器会为未闭合围栏补一行合成闭合围栏，`doc.source()` 中看不到未闭合状态；
    // 优先使用 `Document` 在解析前扫描原始源码记录的行号。
    let unclosed_open_line = doc
        .unclosed_fence_line()
        .or_else(|| fence.map(|(_, _, open_line)| open_line));
    if let Some(open_line) = unclosed_open_line {
        issues.retain(|i| i.title != "代码围栏未闭合");
        push(
            &mut issues,
            PrecheckSeverity::Error,
            "代码围栏未闭合",
            format!("第 {open_line} 行开始的代码围栏直到文档末尾都没有闭合"),
            open_line,
            None,
        );
    }
    PrecheckReport { issues }
}

/// 工作流模板「发布前检查」复用同一套离线检查器：把本地问题清单附加到模板 prompt。
pub(super) fn builtin_workflows_with_precheck(
    doc: &crate::document::Document,
) -> Vec<markd_ui_acp::capabilities::WorkflowTemplate> {
    let mut workflows = markd_ui_acp::capabilities::builtin_workflows();
    let report = run_local_precheck(doc);
    if report.issues.is_empty() {
        return workflows;
    }
    let mut local = String::from("本地离线检查发现问题：\n");
    for issue in &report.issues {
        let sev = match issue.severity {
            PrecheckSeverity::Error => "错误",
            PrecheckSeverity::Warning => "警告",
            PrecheckSeverity::Info => "建议",
        };
        if issue.line > 0 {
            local.push_str(&format!(
                "- [{sev}] {}（第 {} 行）：{}\n",
                issue.title, issue.line, issue.detail
            ));
        } else {
            local.push_str(&format!("- [{sev}] {}：{}\n", issue.title, issue.detail));
        }
    }
    if let Some(wf) = workflows.iter_mut().find(|w| w.id == "prepublish") {
        wf.prompt = format!("{}\n\n{}", wf.prompt, local);
    }
    workflows
}

/// 根据本地检查结果生成「让 AI 修复」提示词：只允许 propose 变更征集，不静默覆盖。
pub(super) fn build_fix_prompt(doc_title: &str, report: &PrecheckReport) -> String {
    let mut prompt = String::new();
    prompt.push_str(&format!(
        "请对当前文档《{doc_title}》执行「发布前检查」修复。先重新读取当前文档；本地离线检查发现以下问题：\n"
    ));
    for (i, issue) in report.issues.iter().enumerate() {
        prompt.push_str(&format!(
            "{}. [{}] {}{}：{}（第 {} 行）\n",
            i + 1,
            issue.severity.label(),
            issue.title,
            issue
                .anchor
                .as_ref()
                .map(|a| format!(" #{a}"))
                .unwrap_or_default(),
            issue.detail,
            issue.line
        ));
    }
    prompt.push_str(
        "请只修复能确定的问题（如 Front Matter 必填项、标题层级跳级、重复标题锚点、可确定的失效链接），不要删除正文，不要臆造不存在的图片或文件；无法确定的断图/断链保留原样并在回复中说明。\n\
         必须使用 markd_apply_changeset（mode=propose）提交变更提案，让用户在 diff 卡片中逐项确认；不要直接覆盖全文，不要使用 append/replace 类写入工具。\n\
         提交提案后简要列出修复项与仍需人工处理的问题。",
    );
    prompt
}

/// 生成「AI 翻译为…（新标签页草稿）」提示词：只新建草稿，不修改/覆盖原文档。
pub(super) fn build_translate_prompt(doc_title: &str, target_language: &str) -> String {
    format!(
        "请将当前文档《{doc_title}》完整翻译为{target_language}。\n\
         要求：\n\
         1. 先读取当前文档全文；\n\
         2. 使用 markd_create_document 新建一个未命名文档标签页（标题写明「{doc_title}（{target_language} 译文）」）；\n\
         3. 把译文完整写入这个新文档（保留原有标题层级、列表、表格、代码块与 Front Matter 结构），不要修改或覆盖原文档；\n\
         4. 新文档保持未保存草稿状态，由用户决定是否保存或导出；\n\
         5. 完成后说明新建的草稿标签页名称，不要对原文档调用任何写入/替换工具。"
    )
}

#[derive(Default)]
pub(super) struct ExportPrecheckUi {
    pub open: bool,
    pub kind: Option<ExportPrecheckKind>,
    pub report: Option<PrecheckReport>,
    /// 报告对应的 Document.rev；文档变化后自动重算。
    pub report_rev: u64,
    /// 「让 AI 修复 / 翻译」后提示用户回到本窗口继续导出。
    pub ai_requested: bool,
}

impl MarkdApp {
    pub(super) fn open_export_precheck_for(&mut self, kind: ExportPrecheckKind) {
        let report = run_local_precheck(&self.doc);
        self.export_precheck.open = true;
        self.export_precheck.kind = Some(kind);
        self.export_precheck.report_rev = self.doc.rev;
        self.export_precheck.ai_requested = false;
        self.export_precheck.report = Some(report);
        let mut event = markd_acp::audit::event("export", "ok")
            .action("precheck")
            .target(
                self.doc
                    .path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
            );
        event.source = Some("local_precheck".to_string());
        self.markd_ai_acp.record_audit(&event);
    }

    pub(super) fn export_precheck_locate(&mut self, issue: &PrecheckIssue) {
        let max_block = self.doc.blocks.len().saturating_sub(1);
        let block = issue.block.min(max_block);
        self.editor.active = block;
        self.editor.scroll_req = Some(block);
        self.editor.caret_req = Some((block, 0));
        self.editor.focus_req = Some(block);
    }

    pub(super) fn show_export_precheck_window(&mut self, ctx: &egui::Context) {
        if !self.export_precheck.open {
            return;
        }
        if self.export_precheck.report_rev != self.doc.rev {
            let report = run_local_precheck(&self.doc);
            self.export_precheck.report = Some(report);
            self.export_precheck.report_rev = self.doc.rev;
        }
        let theme = self.theme.clone();
        let dark = theme.kind.is_dark();
        let label_color = theme.dim;
        let kind = self
            .export_precheck
            .kind
            .unwrap_or(ExportPrecheckKind::None);
        let doc_title = self.doc.title();
        let mut action_locate: Option<usize> = None;
        let mut action_ai_fix = false;
        let mut action_ai_translate = false;
        let mut action_recheck = false;
        let mut action_continue = false;
        let mut action_cancel = false;
        let mut open = true;
        let report = self.export_precheck.report.clone().unwrap_or_default();
        egui::Window::new("AI 发布前检查")
            .collapsible(false)
            .resizable(true)
            .default_width(620.0)
            .default_height(420.0)
            .default_pos(egui::pos2(360.0, 140.0))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!("《{doc_title}》 · {}", kind.label()))
                            .size(13.5)
                            .strong()
                            .color(theme.text),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "错误 {} · 警告 {} · 建议 {}",
                            report.errors(),
                            report.warnings(),
                            report.infos()
                        ))
                        .size(11.5)
                        .color(label_color),
                    );
                });
                ui.label(
                    egui::RichText::new("本地检查完全离线运行，不调用网络、不消耗 token；结果仅作提示，不会自动修改文档。")
                        .size(11.0)
                        .color(label_color),
                );
                if self.export_precheck.ai_requested {
                    ui.label(
                        egui::RichText::new(
                            "已把请求发给 MarkdAI：请在 MarkdAI 标签页审阅并接受提案（或等待翻译草稿生成），再回到本窗口点「继续导出」。",
                        )
                        .size(11.5)
                        .color(theme.accent),
                    );
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if report.issues.is_empty() {
                            ui.label(
                                egui::RichText::new("未发现明显的发布前问题，可以继续导出。")
                                    .size(12.0)
                                    .color(label_color),
                            );
                        }
                        for (i, issue) in report.issues.iter().enumerate() {
                            let color = match issue.severity {
                                PrecheckSeverity::Error => Color32::from_rgb(220, 38, 38),
                                PrecheckSeverity::Warning => Color32::from_rgb(217, 119, 6),
                                PrecheckSeverity::Info => theme.accent,
                            };
                            egui::Frame::NONE
                                .fill(if dark {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 6)
                                } else {
                                    Color32::from_rgba_unmultiplied(0, 0, 0, 5)
                                })
                                .corner_radius(6)
                                .inner_margin(6.0)
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "[{}] {}",
                                                issue.severity.label(),
                                                issue.title
                                            ))
                                            .size(11.8)
                                            .strong()
                                            .color(color),
                                        );
                                        if issue.line > 0 {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "第 {} 行",
                                                    issue.line
                                                ))
                                                .size(11.0)
                                                .color(label_color),
                                            );
                                        }
                                        if ui.small_button("定位").clicked() {
                                            action_locate = Some(i);
                                        }
                                    });
                                    ui.label(
                                        egui::RichText::new(&issue.detail)
                                            .size(11.5)
                                            .color(theme.text),
                                    );
                                });
                        }
                    });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui.button("重新检查").clicked() {
                        action_recheck = true;
                    }
                    if ui.button("✦ 让 AI 修复").clicked() {
                        action_ai_fix = true;
                    }
                    if ui.button("AI 翻译为英文（新标签草稿）").clicked() {
                        action_ai_translate = true;
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if matches!(kind, ExportPrecheckKind::None) {
                        if ui.button("关闭").clicked() {
                            action_cancel = true;
                        }
                    } else {
                        if ui.button("取消").clicked() {
                            action_cancel = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("继续导出").clicked() {
                                action_continue = true;
                            }
                        });
                    }
                });
            });
        if !open {
            action_cancel = true;
        }
        if let Some(i) = action_locate {
            if let Some(issue) = report.issues.get(i) {
                self.export_precheck_locate(issue);
            }
        }
        if action_recheck {
            self.export_precheck.report = Some(run_local_precheck(&self.doc));
            self.export_precheck.report_rev = self.doc.rev;
        }
        if action_ai_fix {
            let prompt = build_fix_prompt(&doc_title, &report);
            self.export_precheck.ai_requested = true;
            self.markd_ai_auto_prompt = Some(prompt.clone());
            self.markd_ai_input = prompt;
            self.markd_ai_focus = true;
            self.open_markd_ai_tab();
            let mut event = markd_acp::audit::event("export", "ok")
                .action("precheck_ai_fix")
                .target(doc_title.clone());
            event.source = Some("local_precheck".to_string());
            self.markd_ai_acp.record_audit(&event);
        }
        if action_ai_translate {
            let prompt = build_translate_prompt(&doc_title, "英文");
            self.export_precheck.ai_requested = true;
            self.markd_ai_auto_prompt = Some(prompt.clone());
            self.markd_ai_input = prompt;
            self.markd_ai_focus = true;
            self.open_markd_ai_tab();
            let event = markd_acp::audit::event("export", "ok")
                .action("translate_draft")
                .target(doc_title.clone());
            self.markd_ai_acp.record_audit(&event);
        }
        if action_continue {
            self.export_precheck.open = false;
            match kind {
                ExportPrecheckKind::Pdf => {
                    self.pdf_export_dialog.open = true;
                    self.pdf_export_dialog.confirm_on_next_frame = true;
                }
                ExportPrecheckKind::Pandoc => {
                    self.pandoc_dialog.open = true;
                    self.pandoc_dialog.confirm_on_next_frame = true;
                }
                ExportPrecheckKind::Html => {
                    self.export_html();
                }
                ExportPrecheckKind::None => {}
            }
            let mut event = markd_acp::audit::event("export", "ok")
                .action("continue_after_precheck")
                .target(
                    self.doc
                        .path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default(),
                );
            event.source = Some("local_precheck".to_string());
            self.markd_ai_acp.record_audit(&event);
        }
        if action_cancel {
            self.export_precheck.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;

    fn temp_doc_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "markd-export-ai-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn local_precheck_finds_frontmatter_heading_jump_broken_image_and_empty_link() {
        let dir = temp_doc_dir("report");
        let path = dir.join("doc.md");
        let source = "---\ntitle: 发布测试\n---\n\n# 一级标题\n\n### 跳过二级\n\n![配图](missing.png)\n\n空链接 [点我]()\n\nGithub 术语\n";
        let doc = Document::new(source, Some(path));
        let report = run_local_precheck(&doc);
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.title == "Front Matter 缺少必填项" && i.detail.contains("date")),
            "{:?}",
            report.issues
        );
        assert!(report.issues.iter().any(|i| i.title == "标题层级跳级"));
        let img = report
            .issues
            .iter()
            .find(|i| i.title == "断图")
            .expect("应提示断图");
        assert_eq!(img.severity, PrecheckSeverity::Error);
        assert!(img.line > 0 && img.block < doc.blocks.len());
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.title == "空链接" && i.severity == PrecheckSeverity::Error)
        );
        assert!(report.issues.iter().any(|i| i.title == "术语一致性"));
        // 定位到断图所在块应指向文档内真实块下标。
        assert!(doc.blocks.get(img.block).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn local_precheck_checks_existing_links_duplicate_anchors_and_unclosed_fence() {
        let dir = temp_doc_dir("links");
        let good = dir.join("exists.md");
        std::fs::write(&good, "# ok").unwrap();
        let path = dir.join("doc.md");
        let source = "---\ntitle: T\ndate: 2027-01-02\n---\n\n# 标题\n\n# 标题\n\n[好链接](exists.md)\n[坏链接](nope.md)\n\n```rust\nfn main() {}\n";
        let doc = Document::new(source, Some(path));
        let report = run_local_precheck(&doc);
        assert!(
            !report
                .issues
                .iter()
                .any(|i| i.title == "Front Matter 缺少必填项")
        );
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.title == "重复标题锚点" && i.anchor.as_deref() == Some("标题"))
        );
        let broken_links: Vec<_> = report.issues.iter().filter(|i| i.title == "断链").collect();
        assert_eq!(broken_links.len(), 1, "{:?}", report.issues);
        assert!(broken_links[0].detail.contains("nope.md"));
        assert!(!report.issues.iter().any(|i| i.detail.contains("exists.md")));
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.title == "代码围栏未闭合" && i.severity == PrecheckSeverity::Error)
        );
        // 行内代码里的链接不检查。
        let inline = Document::new(
            "---\ntitle: T\ndate: 1\n---\n\n`[x](missing.md)`\n",
            Some(dir.join("i.md")),
        );
        let r2 = run_local_precheck(&inline);
        assert!(!r2.issues.iter().any(|i| i.title == "断链"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fix_and_translate_prompts_forbid_silent_overwrite() {
        let doc = Document::new(
            "---\ntitle: T\n---\n# H\n",
            Some(PathBuf::from("/tmp/x.md")),
        );
        let report = run_local_precheck(&doc);
        let fix = build_fix_prompt("T", &report);
        assert!(fix.contains("markd_apply_changeset"));
        assert!(fix.contains("mode=propose"));
        assert!(fix.contains("不要直接覆盖全文"));
        assert!(fix.contains("Front Matter"));
        let translate = build_translate_prompt("T", "英文");
        assert!(translate.contains("markd_create_document"));
        assert!(translate.contains("不要修改或覆盖原文档"));
        assert!(translate.contains("未保存草稿"));
    }
    #[test]
    fn prepublish_workflow_prompt_reuses_local_precheck_issues() {
        let doc = Document::new(
            "---\ntitle: T\n---\n\n# 一级\n\n### 跳级\n\n![图](missing.png)\n",
            Some(PathBuf::from("/tmp/workflow-precheck.md")),
        );
        let workflows = builtin_workflows_with_precheck(&doc);
        let prepublish = workflows.iter().find(|w| w.id == "prepublish").unwrap();
        assert!(prepublish.prompt.contains("本地离线检查发现问题"));
        assert!(prepublish.prompt.contains("Front Matter"));
        assert!(prepublish.prompt.contains("断图"));
        assert!(prepublish.prompt.contains("mode=propose"));
        let other = workflows.iter().find(|w| w.id != "prepublish").unwrap();
        assert!(!other.prompt.contains("本地离线检查发现问题"));
    }
}
