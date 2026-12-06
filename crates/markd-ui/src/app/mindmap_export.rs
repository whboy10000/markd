//! 思维导图的文件导出：大纲、Excel(CSV)、FreeMind、Markdown、OPML、本地文件、PPT 大纲。
//!
//! 导出只读取当前弹窗里的大纲与样式，不改文档；图片/PDF 仍走原来的导出链路。

use super::*;

/// 导出选项卡里的非图片格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MindExportKind {
    Outline,
    Excel,
    FreeMind,
    MarkdownStandard,
    MarkdownExtended,
    Opml,
    Pos,
    Posm,
    PptOutline,
}

impl MindExportKind {
    fn ext(self) -> &'static str {
        match self {
            Self::Outline => "txt",
            Self::Excel => "csv",
            Self::FreeMind => "mm",
            Self::MarkdownStandard | Self::MarkdownExtended => "md",
            Self::Opml => "opml",
            Self::Pos => "pos",
            Self::Posm => "posm",
            Self::PptOutline => "txt",
        }
    }

    fn filter(self) -> &'static str {
        match self {
            Self::Outline => "文本大纲",
            Self::Excel => "Excel 表格",
            Self::FreeMind => "FreeMind 思维导图",
            Self::MarkdownStandard | Self::MarkdownExtended => "Markdown",
            Self::Opml => "OPML 大纲",
            Self::Pos => "本地画布",
            Self::Posm => "全部画布",
            Self::PptOutline => "PPT 大纲",
        }
    }
}

impl MarkdApp {
    /// 导出当前导图到用户选择的文件；返回是否真的写盘。
    pub(super) fn mindmap_export_file(&mut self, kind: MindExportKind) {
        if self.mindmap_dialog.editing_line.is_some() {
            self.mindmap_commit_edit();
        }
        let mut body = self.mindmap_dialog.text.trim().to_string();
        if body
            .lines()
            .next()
            .is_some_and(|l| l.trim().eq_ignore_ascii_case("mindmap"))
        {
            body = body
                .lines()
                .skip(1)
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_string();
        }
        if body.is_empty() {
            self.status = "请先写思维导图大纲".to_string();
            return;
        }
        let root = crate::render::parse_mindmap(&body)
            .first()
            .map(|n| n.label.clone())
            .unwrap_or_else(|| "思维导图".to_string());
        let style = self.mindmap_dialog.style.clone();
        let content = if kind == MindExportKind::Posm {
            self.mindmap_posm_content(&body, &style)
        } else {
            export_content(kind, &body, &style)
        };
        let ext = kind.ext();
        let file_name = format!("{}.{ext}", safe_file_stem(&root));
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(file_name)
            .add_filter(kind.filter(), &[ext])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, content) {
            Ok(()) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                self.status = format!("已导出 {name}");
            }
            Err(err) => self.status = format!("导出失败：{err}"),
        }
    }

    /// 「全部画布」：文档里所有思维导图，当前编辑中的画布用弹窗里的最新内容。
    fn mindmap_posm_content(&self, body: &str, style: &MindStyle) -> String {
        let mut canvases: Vec<(String, String)> = Vec::new();
        for (idx, block) in self.doc.blocks.iter().enumerate() {
            let crate::ast::Block::Diagram {
                kind: crate::ast::DiagramKind::MindMap,
                code,
                ..
            } = block
            else {
                continue;
            };
            let code = if Some(idx) == self.mindmap_dialog.target_block {
                crate::render::with_mind_style(body, style)
            } else {
                code.clone()
            };
            let title = crate::render::parse_mindmap(&code)
                .first()
                .map(|n| n.label.clone())
                .unwrap_or_default();
            canvases.push((title, code));
        }
        if self.mindmap_dialog.target_block.is_none() {
            let title = crate::render::parse_mindmap(body)
                .first()
                .map(|n| n.label.clone())
                .unwrap_or_default();
            canvases.insert(0, (title, crate::render::with_mind_style(body, style)));
        }
        let mut out = String::from("{\"format\":\"markd-mindmap-set\",\"version\":1,\"canvases\":[");
        for (i, (title, code)) in canvases.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"title\":\"");
            out.push_str(&json_escape(title));
            out.push_str("\",\"code\":\"");
            out.push_str(&json_escape(code));
            out.push_str("\"}");
        }
        out.push_str("]}");
        out
    }
}

/// 生成某个格式的文本内容。
fn export_content(kind: MindExportKind, code: &str, style: &MindStyle) -> String {
    let nodes = crate::render::parse_mindmap(code);
    match kind {
        MindExportKind::Outline => outline_text(&nodes, "    "),
        MindExportKind::PptOutline => outline_text(&nodes, "\t"),
        MindExportKind::Excel => excel_csv(&nodes),
        MindExportKind::FreeMind => freemind_xml(&nodes),
        MindExportKind::Opml => opml_xml(&nodes),
        MindExportKind::MarkdownStandard => markdown_standard(&nodes),
        MindExportKind::MarkdownExtended => markdown_extended(&nodes, code, style),
        MindExportKind::Pos => {
            let styled = crate::render::with_mind_style(code, style);
            format!(
                "{{\"format\":\"markd-mindmap\",\"version\":1,\"code\":\"{}\"}}",
                json_escape(&styled)
            )
        }
        // Posm 需要整篇文档，由 MarkdApp 单独处理。
        MindExportKind::Posm => String::new(),
    }
}

/// 缩进大纲：`indent` 决定一级缩进是四个空格还是制表符。
fn outline_text(nodes: &[crate::render::MindNode], indent: &str) -> String {
    let mut out = String::new();
    for node in nodes {
        for _ in 0..node.depth {
            out.push_str(indent);
        }
        out.push_str(&node.label);
        out.push('\n');
    }
    out
}

/// 标准 Markdown：每个节点一行无序列表，按层级缩进。
fn markdown_standard(nodes: &[crate::render::MindNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        for _ in 0..node.depth {
            out.push_str("  ");
        }
        out.push_str("- ");
        out.push_str(&node.label);
        out.push('\n');
    }
    out
}

/// 含扩展信息的 Markdown：保留标注、摘要、关联线，末尾附样式指令。
fn markdown_extended(
    nodes: &[crate::render::MindNode],
    code: &str,
    style: &MindStyle,
) -> String {
    let mut out = String::new();
    for (idx, node) in nodes.iter().enumerate() {
        for _ in 0..node.depth {
            out.push_str("  ");
        }
        out.push_str("- ");
        out.push_str(&node.label);
        out.push('\n');
        let pad = "  ".repeat(node.depth + 1);
        if let Some((_, text)) = style.annotations.iter().find(|(i, _)| *i == idx) {
            out.push_str(&pad);
            out.push_str("> 标注：");
            out.push_str(text);
            out.push('\n');
        }
        if let Some((_, text)) = style.summaries.iter().find(|(i, _)| *i == idx) {
            out.push_str(&pad);
            out.push_str("> 摘要：");
            out.push_str(text);
            out.push('\n');
        }
    }
    if !style.relations.is_empty() {
        out.push_str("\n## 关联线\n\n");
        for rel in &style.relations {
            let from = nodes
                .get(rel.from)
                .map(|n| n.label.as_str())
                .unwrap_or("?");
            let to = nodes
                .get(rel.to)
                .map(|n| n.label.as_str())
                .unwrap_or("?");
            out.push_str(&format!("- {from} → {to}"));
            if !rel.label.trim().is_empty() {
                out.push_str("：");
                out.push_str(rel.label.trim());
            }
            out.push('\n');
        }
    }
    // 样式与单节点覆盖以 HTML 注释保存，渲染 Markdown 时不可见。
    let styled = crate::render::with_mind_style(code, style);
    let meta: Vec<&str> = styled
        .lines()
        .filter(|line| line.trim_start().starts_with('@'))
        .collect();
    if !meta.is_empty() {
        out.push_str("\n<!--\n");
        for line in meta {
            out.push_str(line);
            out.push('\n');
        }
        out.push_str("-->\n");
    }
    out
}

/// Excel 表格：层级、序号、主题、父主题；UTF-8 BOM 让中文在 Excel 里不乱码。
fn excel_csv(nodes: &[crate::render::MindNode]) -> String {
    let mut out = String::from("\u{feff}层级,序号,主题,父主题\n");
    for (idx, node) in nodes.iter().enumerate() {
        let parent = node
            .parent
            .and_then(|p| nodes.get(p))
            .map(|n| n.label.as_str())
            .unwrap_or("");
        out.push_str(&format!(
            "{},{},{},{}\n",
            node.depth + 1,
            idx + 1,
            csv_field(&node.label),
            csv_field(parent)
        ));
    }
    out
}

/// FreeMind 的 .mm 格式：一层 `<node TEXT>` 套一层。
fn freemind_xml(nodes: &[crate::render::MindNode]) -> String {
    let children = children_of(nodes);
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<map version=\"1.0.1\">\n");
    for (idx, node) in nodes.iter().enumerate() {
        if node.parent.is_none() {
            write_freemind(&mut out, nodes, &children, idx, 1);
        }
    }
    out.push_str("</map>\n");
    out
}

fn write_freemind(
    out: &mut String,
    nodes: &[crate::render::MindNode],
    children: &[Vec<usize>],
    idx: usize,
    depth: usize,
) {
    let pad = "  ".repeat(depth);
    let label = xml_escape(&nodes[idx].label);
    if children[idx].is_empty() {
        out.push_str(&format!("{pad}<node TEXT=\"{label}\"/>\n"));
        return;
    }
    out.push_str(&format!("{pad}<node TEXT=\"{label}\">\n"));
    for &child in &children[idx] {
        write_freemind(out, nodes, children, child, depth + 1);
    }
    out.push_str(&format!("{pad}</node>\n"));
}

/// OPML 2.0：`<outline text="...">` 递归嵌套。
fn opml_xml(nodes: &[crate::render::MindNode]) -> String {
    let children = children_of(nodes);
    let title = nodes
        .first()
        .map(|n| n.label.as_str())
        .unwrap_or("思维导图");
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n  <head>\n",
    );
    out.push_str(&format!("    <title>{}</title>\n", xml_escape(title)));
    out.push_str("  </head>\n  <body>\n");
    for (idx, node) in nodes.iter().enumerate() {
        if node.parent.is_none() {
            write_opml(&mut out, nodes, &children, idx, 2);
        }
    }
    out.push_str("  </body>\n</opml>\n");
    out
}

fn write_opml(
    out: &mut String,
    nodes: &[crate::render::MindNode],
    children: &[Vec<usize>],
    idx: usize,
    depth: usize,
) {
    let pad = "  ".repeat(depth);
    let label = xml_escape(&nodes[idx].label);
    if children[idx].is_empty() {
        out.push_str(&format!("{pad}<outline text=\"{label}\"/>\n"));
        return;
    }
    out.push_str(&format!("{pad}<outline text=\"{label}\">\n"));
    for &child in &children[idx] {
        write_opml(out, nodes, children, child, depth + 1);
    }
    out.push_str(&format!("{pad}</outline>\n"));
}

fn children_of(nodes: &[crate::render::MindNode]) -> Vec<Vec<usize>> {
    let mut children = vec![Vec::new(); nodes.len()];
    for (idx, node) in nodes.iter().enumerate() {
        if let Some(parent) = node.parent
            && parent < children.len()
        {
            children[parent].push(idx);
        }
    }
    children
}

/// 文件名去掉路径分隔符等非法字符，并限制长度。
fn safe_file_stem(label: &str) -> String {
    let cleaned: String = label
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.');
    if cleaned.is_empty() {
        "思维导图".to_string()
    } else {
        cleaned.chars().take(40).collect()
    }
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn csv_field(text: &str) -> String {
    if text.contains(',')
        || text.contains('"')
        || text.contains('\n')
        || text.contains('\r')
    {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTLINE: &str = "中心主题\n    采集\n        网页剪藏\n    输出\n        文章";

    fn nodes() -> Vec<crate::render::MindNode> {
        crate::render::parse_mindmap(OUTLINE)
    }

    #[test]
    fn outline_and_markdown_keep_hierarchy() {
        assert_eq!(
            outline_text(&nodes(), "    "),
            "中心主题\n    采集\n        网页剪藏\n    输出\n        文章\n"
        );
        assert!(
            markdown_standard(&nodes()).contains("  - 采集\n    - 网页剪藏\n"),
            "{}",
            markdown_standard(&nodes())
        );
    }

    #[test]
    fn freemind_and_opml_are_nested() {
        let mm = freemind_xml(&nodes());
        assert!(mm.contains("<node TEXT=\"中心主题\">"));
        assert!(mm.contains("<node TEXT=\"网页剪藏\"/>"));
        let opml = opml_xml(&nodes());
        assert!(opml.contains("<outline text=\"中心主题\">"));
        assert!(opml.contains("<outline text=\"文章\"/>"));
    }

    #[test]
    fn excel_has_bom_and_rows() {
        let csv = excel_csv(&nodes());
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains("1,1,中心主题,"));
        assert!(csv.contains("3,3,网页剪藏,采集"));
    }

    #[test]
    fn pos_is_valid_json_shape() {
        let text = export_content(
            MindExportKind::Pos,
            OUTLINE,
            &crate::render::MindStyle::default(),
        );
        assert!(text.starts_with("{\"format\":\"markd-mindmap\""));
        assert!(text.contains("\\n"));
    }
}