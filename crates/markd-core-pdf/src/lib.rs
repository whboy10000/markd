//! Markd 自研 PDF 导出引擎。
//!
//! 五层单向管线：
//! 解析层（已有 `markd-core-ast`）→ 样式层（`style`）→ 排版层（`text` + `layout` + `assets` + `raster`）
//! → 分页与 LayoutTree（`paginate` + `tree`）→ 渲染层（`render`，只使用 printpdf）。
//!
//! 自研 PDF 与浏览器打印 / Pandoc 两条导出实现完全隔离，不依赖外部浏览器。

pub mod assets;
pub mod config;
pub mod extensions;
pub mod font;
pub mod layout;
pub mod paginate;
pub mod raster;
pub mod render;
pub mod style;
pub mod text;
pub mod tree;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use markd_core::workspace::Config;
use markd_core_ast::ast::{Block, DiagramKind};

use crate::assets::AssetStore;
use crate::config::{ExportProgress, ExportReport, ExportWarning, SelfPdfOptions};
use crate::extensions::ExtensionRegistry;
use crate::font::{FontTable, build_font_table};
use crate::layout::LayoutEngine;
use crate::paginate::paginate;
use crate::render::render_pdf;
use crate::style::StyleResolver;
use crate::tree::LayoutTree;

/// 导出请求：后台线程只拿不可变快照（Arc<[Block]> + Config 克隆 + options），不碰 UI 状态。
pub struct ExportRequest {
    pub blocks: Arc<Vec<Block>>,
    pub config: Config,
    pub options: SelfPdfOptions,
    pub title: String,
    pub base_dir: Option<PathBuf>,
    pub registry: Arc<ExtensionRegistry>,
    /// 测试/调试：返回 LayoutTree（纯数据契约）。
    pub return_tree: bool,
}

impl ExportRequest {
    /// 从 Markdown 源码构造（解析层复用已有 AST；UI 层可直接传 Document::source()）。
    pub fn from_markdown(
        source: &str,
        config: Config,
        options: SelfPdfOptions,
        title: impl Into<String>,
        base_dir: Option<&Path>,
    ) -> Self {
        let blocks = markd_core_ast::ast::parse(source);
        let mut title = title.into();
        let options = apply_frontmatter_options(options, &blocks, &mut title);
        Self {
            blocks: Arc::new(blocks),
            config,
            options,
            title,
            base_dir: base_dir.map(|p| p.to_path_buf()),
            registry: Arc::new(ExtensionRegistry::with_defaults()),
            return_tree: false,
        }
    }

    pub fn from_blocks(
        blocks: Vec<Block>,
        config: Config,
        options: SelfPdfOptions,
        title: impl Into<String>,
        base_dir: Option<&Path>,
    ) -> Self {
        Self {
            blocks: Arc::new(blocks),
            config,
            options,
            title: title.into(),
            base_dir: base_dir.map(|p| p.to_path_buf()),
            registry: Arc::new(ExtensionRegistry::with_defaults()),
            return_tree: false,
        }
    }
}

#[derive(Debug)]
pub struct ExportResult {
    pub bytes: Vec<u8>,
    pub report: ExportReport,
    pub tree: Option<LayoutTree>,
}

/// 同步导出入口（后台线程/单测/CLI 调用）。
pub fn export_pdf(
    req: &ExportRequest,
    cancel: &AtomicBool,
    progress: &dyn Fn(ExportProgress),
) -> Result<ExportResult, String> {
    let started = Instant::now();
    let deadline = Duration::from_secs(req.options.timeout_secs.max(1));
    let is_cancelled = || cancel.load(Ordering::Relaxed) || started.elapsed() > deadline;

    progress(ExportProgress {
        stage: "准备样式与字体".into(),
        done: 2,
        total: 100,
    });
    if is_cancelled() {
        return Err("已取消导出".into());
    }

    let mut warnings: Vec<ExportWarning> = Vec::new();
    let theme = StyleResolver::build_theme(&req.config);
    let style = StyleResolver::new(theme, req.config.clone());
    let (font_table, mut fcx) = build_font_table();
    for w in &font_table.warnings {
        warnings.push(ExportWarning {
            code: "font".into(),
            message: w.clone(),
            block: None,
        });
    }
    let mut lcx: parley::LayoutContext<()> = parley::LayoutContext::new();
    let mut assets = AssetStore::default();
    let opts = &req.options;
    let (page_w, page_h) = opts.page_size_pt();
    let content_w = (page_w - opts.margins.left - opts.margins.right).max(40.0);
    let content_h = (page_h - opts.margins.top - opts.margins.bottom).max(40.0);
    let title = opts.resolved_title(&req.title);

    progress(ExportProgress {
        stage: "排版".into(),
        done: 10,
        total: 100,
    });
    let blocks = req.blocks.clone();
    let mut flow_blocks = {
        let mut engine = LayoutEngine {
            style: &style,
            fonts: &font_table,
            fcx: &mut fcx,
            lcx: &mut lcx,
            assets: &mut assets,
            opts,
            base_dir: req.base_dir.as_deref(),
            registry: &req.registry,
            warnings: &mut warnings,
            content_width: content_w,
            content_height: content_h,
            toc: Vec::new(),
            emoji_cache: Default::default(),
            keep_math_formula: true,
        };
        engine.layout_document(&blocks)
    };
    if is_cancelled() {
        return Err("已取消导出".into());
    }

    progress(ExportProgress {
        stage: "分页".into(),
        done: 55,
        total: 100,
    });
    let paginated = paginate(
        &flow_blocks,
        &style,
        &font_table,
        opts,
        &title,
        &is_cancelled,
        progress,
    )?;
    let tree = paginated.tree;

    progress(ExportProgress {
        stage: "生成 PDF".into(),
        done: 92,
        total: 100,
    });
    // 释放排版缓存（大文档导出时减少峰值内存）。
    flow_blocks.clear();
    drop(lcx);
    drop(fcx);

    let out = render_pdf(&tree, &font_table, &assets, opts, &title, warnings)?;
    let mut report = out.report;
    let extra: Vec<_> = assets
        .warnings
        .iter()
        .filter(|w| {
            !report
                .warnings
                .iter()
                .any(|r| r.code == w.code && r.message == w.message)
        })
        .cloned()
        .collect();
    report.warnings.extend(extra);
    progress(ExportProgress {
        stage: "完成".into(),
        done: 100,
        total: 100,
    });
    Ok(ExportResult {
        bytes: out.bytes,
        report,
        tree: if req.return_tree { Some(tree) } else { None },
    })
}

/// 后台线程导出：进度通过 mpsc 回传，主线程只负责选路径/显示弹窗与写文件。
pub fn spawn_export(
    req: ExportRequest,
    cancel: Arc<AtomicBool>,
) -> (
    std::thread::JoinHandle<Result<ExportResult, String>>,
    mpsc::Receiver<ExportProgress>,
) {
    let (tx, rx) = mpsc::channel::<ExportProgress>();
    let handle = std::thread::Builder::new()
        .name("markd-self-pdf".into())
        .spawn(move || {
            let tx2 = tx.clone();
            let result = export_pdf(&req, &cancel, &|p| {
                let _ = tx2.send(p);
            });
            result
        })
        .expect("spawn markd-self-pdf thread");
    (handle, rx)
}

/// 把结果写入磁盘（后台线程里也可以调用，rfd 选路径在主线程做）。
pub fn write_result(path: &Path, result: &ExportResult) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("无法创建目录：{e}"))?;
        }
    }
    std::fs::write(path, &result.bytes).map_err(|e| format!("写入 PDF 失败：{e}"))
}

/// frontmatter 导出预设：仅做保守的 `key: value` 读取，options 里显式设置的值优先。
fn apply_frontmatter_options(
    mut opts: SelfPdfOptions,
    blocks: &[Block],
    title: &mut String,
) -> SelfPdfOptions {
    let Some(Block::FrontMatter { yaml, .. }) = blocks.first() else {
        return opts;
    };
    let mut kv = std::collections::HashMap::new();
    for line in yaml.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let v = v.trim().trim_matches('"').trim_matches('\'').to_string();
            kv.insert(k.trim().to_ascii_lowercase(), v);
        }
    }
    if let Some(t) = kv.get("title").filter(|s| !s.is_empty()) {
        if title.trim().is_empty() {
            *title = t.clone();
        }
        if opts.title.is_none() {
            opts.title = Some(t.clone());
        }
    }
    if opts.author.is_none() {
        opts.author = kv.get("author").cloned().filter(|s| !s.is_empty());
    }
    if let Some(p) = kv.get("paper") {
        match p.to_ascii_lowercase().as_str() {
            "a3" => opts.paper = config::PaperSize::A3,
            "a5" => opts.paper = config::PaperSize::A5,
            "letter" => opts.paper = config::PaperSize::Letter,
            "legal" => opts.paper = config::PaperSize::Legal,
            _ => {}
        }
    }
    if let Some(o) = kv.get("orientation") {
        if o.eq_ignore_ascii_case("landscape") {
            opts.orientation = config::Orientation::Landscape;
        }
    }
    if opts.header.is_none() {
        opts.header = kv.get("header").cloned().filter(|s| !s.is_empty());
    }
    if opts.footer.is_none() {
        opts.footer = kv.get("footer").cloned().filter(|s| !s.is_empty());
    }
    opts
}

/// 测试/调试辅助：只生成 LayoutTree（不做 PDF 渲染）。
pub fn layout_only(req: ExportRequest) -> Result<LayoutTree, String> {
    let mut req = req;
    req.return_tree = true;
    // 仍然跑完整导出以保证 LayoutTree 与最终 PDF 同源，然后只返回 tree。
    let cancel = AtomicBool::new(false);
    let res = export_pdf(&req, &cancel, &|_| {})?;
    res.tree.ok_or_else(|| "未返回 LayoutTree".to_string())
}

/// 文档中各个块类型的中文名（诊断/报告用）。
pub fn block_kind_name(block: &Block) -> &'static str {
    match block {
        Block::Heading { .. } => "heading",
        Block::Paragraph { .. } => "paragraph",
        Block::Div { .. } => "div",
        Block::Quote { .. } => "quote",
        Block::List { .. } => "list",
        Block::Code { .. } => "code",
        Block::CodeGroup { .. } => "code-group",
        Block::Table { .. } | Block::LiveTable { .. } => "table",
        Block::Rule { .. } => "rule",
        Block::Math { .. } => "math",
        Block::Diagram { kind, .. } => match kind {
            DiagramKind::Mermaid => "mermaid",
            DiagramKind::Flow => "flow",
            DiagramKind::Sequence => "sequence",
            DiagramKind::Gantt => "gantt",
            DiagramKind::MindMap => "mindmap",
            DiagramKind::GitGraph => "gitgraph",
            DiagramKind::Architecture => "architecture",
            DiagramKind::LiveTable => "livetable",
        },
        Block::FrontMatter { .. } => "frontmatter",
        Block::Footnote { .. } => "footnote",
        Block::Toc { .. } => "toc",
        Block::Blank { .. } => "blank",
    }
}

/// 对 UI 侧方便的一步式入口：解析 Markdown 并在当前线程导出。
pub fn export_markdown(
    source: &str,
    config: Config,
    options: SelfPdfOptions,
    title: impl Into<String>,
    base_dir: Option<&Path>,
    cancel: &AtomicBool,
    progress: &dyn Fn(ExportProgress),
) -> Result<ExportResult, String> {
    let req = ExportRequest::from_markdown(source, config, options, title, base_dir);
    export_pdf(&req, cancel, progress)
}

/// 供测试使用的轻量快照（不含二进制资源）。
pub fn layout_tree_to_json(tree: &LayoutTree) -> String {
    serde_json::to_string_pretty(tree).unwrap_or_else(|_| "{}".to_string())
}

/// 字体表检查辅助（测试断言嵌入字体数量/族链）。
pub fn probe_font_table() -> (FontTable, usize) {
    let (t, _fcx) = build_font_table();
    let count = t.entries.len();
    (t, count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{DrawPrim, FillRect, TextRun};

    fn test_config() -> Config {
        Config::default()
    }

    fn sample_markdown() -> &'static str {
        r#"# Markd 自研 PDF

这是**加粗**、*斜体*、<u>下划线</u>、~~删除线~~、==高亮==、`inline code` 与 [链接](https://example.com) 的中文段落。

> 引用块：所见即所得。

> [!TIP]
> **自定义提示**
> 内容提示盒样式保留。

- 列表一
  - 嵌套列表
- [x] 已完成任务

```rust
// 中文注释：验证代码块字体回退
fn main() {
    let 变量 = "你好，PDF";
    println!("hello pdf");
}
```

| 列 A | 列 B |
| --- | --- |
| 甲 | 乙 |

行内公式 $E = mc^2$，块级公式：

$$
\frac{a}{b} + \sqrt{x^2 + y^2}
$$

$$
\ce{2H2 + O2 -> 2H2O}
$$

<div class="note-card" data-title="扩展卡片">自定义扩展块渲染为 FramedBlock 模板。</div>
"#
    }

    #[test]
    fn layout_tree_is_serializable_and_has_text_runs() {
        let mut opts = SelfPdfOptions::default();
        opts.fixed_date = Some("2026-01-01T00:00:00Z".into());
        let mut req = ExportRequest::from_markdown(
            sample_markdown(),
            test_config(),
            opts,
            "自研 PDF 测试",
            None,
        );
        req.return_tree = true;
        let cancel = AtomicBool::new(false);
        let res = export_pdf(&req, &cancel, &|_| {}).expect("export should succeed");
        assert!(res.bytes.starts_with(b"%PDF"));
        let tree = res.tree.expect("return tree");
        let json = serde_json::to_string(&tree).expect("tree serializable");
        assert!(json.contains("text_run"));
        let has_text = tree.pages.iter().any(|p| {
            p.bands
                .all_prims()
                .any(|p| matches!(p, crate::tree::DrawPrim::TextRun(_)))
        });
        assert!(has_text, "导出必须有可提取文本 TextRun");
        assert!(res.report.fonts_embedded > 0, "必须嵌入至少一种字体");
        assert!(res.report.pages >= 1);
    }

    #[test]
    fn layout_golden_matches_frozen_schema_fields() {
        let mut req = ExportRequest::from_markdown(
            "# 标题\n\n段落。\n",
            test_config(),
            SelfPdfOptions::default(),
            "Golden",
            None,
        );
        req.return_tree = true;
        let cancel = AtomicBool::new(false);
        let res = export_pdf(&req, &cancel, &|_| {}).unwrap();
        let tree = res.tree.unwrap();
        let v = serde_json::to_value(&tree).unwrap();
        assert!(v.get("pages").is_some());
        assert!(v.get("outline").is_some());
        let page = &v["pages"][0];
        assert!(page.get("width").is_some());
        assert!(page.get("height").is_some());
        assert!(page.get("bands").is_some());
    }

    #[test]
    fn cancel_flag_stops_export() {
        let req = ExportRequest::from_markdown(
            sample_markdown(),
            test_config(),
            SelfPdfOptions::default(),
            "Cancel",
            None,
        );
        let cancel = AtomicBool::new(true);
        let err = export_pdf(&req, &cancel, &|_| {}).unwrap_err();
        assert!(err.contains("取消"), "{err}");
    }

    #[test]
    #[ignore]
    fn sample_pdf_for_manual_inspection() {
        let md = r#"---
title: 自研 PDF 样本
---

# 一级标题 Heading

正文段落含 **加粗**、*斜体*、<u>下划线</u>、~~删除线~~、==高亮==、`inline code`、[链接](https://example.com) 与中文排版。长段落测试自动换行：这是一段足够长的中文文字，用来验证断行、行距与页面宽度计算是否符合预期，不应该溢出页面边界。

> 引用块：所见即所得。

> [!TIP]
> **自定义提示**
> 内容提示盒样式保留。

- 列表一
  - 嵌套列表
- [x] 已完成任务

1. 有序一
2. 有序二

```rust
// 中文注释：验证代码块字体回退
fn main() {
    let 变量 = "你好，PDF";
    println!("hello pdf");
}
```

| 列 A | 列 B |
| --- | --- |
| 甲 | 乙 |

行内公式 $E = mc^2$，块级公式：

$$
\frac{a}{b} + \sqrt{x^2 + y^2}
$$

$$
\ce{2H2 + O2 -> 2H2O}
$$

```mermaid
graph LR
  A[写 Markdown] --> B[AST 解析]
  B --> C[PDF 输出]
```

<div class="note-card" data-title="扩展卡片">自定义扩展块渲染为 FramedBlock 模板。</div>

[年度报告 2026.pdf](files/年度报告%202026.pdf)

表情：😀 🚀 👍
"#;
        let cancel = AtomicBool::new(false);
        let res = export_markdown(
            md,
            test_config(),
            SelfPdfOptions::default(),
            "自研 PDF 样本",
            None,
            &cancel,
            &|_| {},
        )
        .expect("sample export");
        let path = std::env::temp_dir().join("markd_self_pdf_sample.pdf");
        std::fs::write(&path, &res.bytes).expect("write sample");
        eprintln!(
            "sample written to {} ({} bytes, {} pages, {} fonts)",
            path.display(),
            res.bytes.len(),
            res.report.pages,
            res.report.fonts_embedded
        );
    }

    #[test]
    fn headings_populate_outline() {
        let mut req = ExportRequest::from_markdown(
            "# 一级标题\n\n正文\n\n## 二级标题\n\n正文2\n",
            test_config(),
            SelfPdfOptions::default(),
            "Outline",
            None,
        );
        req.return_tree = true;
        let cancel = AtomicBool::new(false);
        let res = export_pdf(&req, &cancel, &|_| {}).unwrap();
        let tree = res.tree.unwrap();
        assert_eq!(tree.outline.len(), 2);
        assert_eq!(tree.outline[0].title, "一级标题");
        assert_eq!(tree.outline[1].level, 1);
    }
    fn export_tree(md: &str, config: Config) -> (ExportResult, LayoutTree) {
        let mut req =
            ExportRequest::from_markdown(md, config, SelfPdfOptions::default(), "Test", None);
        req.return_tree = true;
        let cancel = AtomicBool::new(false);
        let res = export_pdf(&req, &cancel, &|_| {}).expect("export should succeed");
        let tree = res.tree.clone().expect("return tree");
        (res, tree)
    }

    fn run_text(t: &crate::tree::TextRun) -> String {
        match &t.content {
            crate::tree::TextContent::Literal(s) | crate::tree::TextContent::Deferred(s) => {
                s.clone()
            }
            crate::tree::TextContent::Glyphs(g) => g.iter().map(|x| x.cid.clone()).collect(),
        }
    }

    fn prims(tree: &LayoutTree) -> Vec<&DrawPrim> {
        tree.pages
            .iter()
            .flat_map(|p| p.bands.prims.iter())
            .collect()
    }

    #[test]
    fn multiline_paragraph_baselines_are_line_local() {
        let md = "这是一段用来测试多行基线对齐的中文段落，确保第二行和第三行的文本不会被累计基线压到后续块下面，也不会遮挡后面的内容，继续写一些文字让它超过三行并且自然换行。再多写一段用于确认第三行与第四行同样保持正确的行间距与位置。";
        let (_res, tree) = export_tree(md, test_config());
        let mut ys: Vec<f32> = prims(&tree)
            .into_iter()
            .filter_map(|p| match p {
                DrawPrim::TextRun(t) if !run_text(t).is_empty() => Some(t.origin.y),
                _ => None,
            })
            .collect();
        ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
        ys.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        assert!(ys.len() >= 3, "应至少换行成 3 行，实际基线: {ys:?}");
        let spread = ys.last().unwrap() - ys.first().unwrap();
        assert!(
            spread < 70.0,
            "多行基线不应逐行累计下移，实际 spread={spread}"
        );
    }

    #[test]
    fn inline_styles_do_not_leak_across_adjacent_text() {
        let md = "正文 [链接](https://example.com) 后面继续 ==高亮== 结束";
        let (_res, tree) = export_tree(md, test_config());
        let ps = prims(&tree);
        let link_runs: Vec<&TextRun> = ps
            .iter()
            .filter_map(|p| match p {
                DrawPrim::TextRun(t) if t.link.is_some() => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(link_runs.len(), 1, "只应有一个链接文本段");
        assert_eq!(run_text(link_runs[0]), "链接");
        assert!(!run_text(link_runs[0]).contains("后面"));
        let fills: Vec<&FillRect> = ps
            .iter()
            .filter_map(|p| match p {
                DrawPrim::FillRect(r) => Some(r),
                _ => None,
            })
            .collect();
        assert!(!fills.is_empty(), "高亮应生成底色矩形");
        for f in fills {
            assert!(
                f.rect.w < 40.0,
                "高亮底色不应扩散到后面整段文字: {:?}",
                f.rect
            );
        }
    }

    #[test]
    fn callout_uses_custom_title_once_without_duplicating_body() {
        let md = "> [!TIP]\n> **自定义提示**\n> 正文内容\n";
        let (_res, tree) = export_tree(md, test_config());
        let text: String = prims(&tree)
            .into_iter()
            .filter_map(|p| match p {
                DrawPrim::TextRun(t) => Some(run_text(t)),
                _ => None,
            })
            .collect();
        assert_eq!(
            text.matches("自定义提示").count(),
            1,
            "自定义标题只能出现一次: {text}"
        );
        assert!(text.contains("正文内容"));
    }

    #[test]
    fn list_markers_use_configured_scale_and_only_tasks_get_checkboxes() {
        let md = "- 一\n  - 嵌套\n- [x] 已勾选\n\n1. 甲\n2. 乙\n";
        let (_res, tree) = export_tree(md, test_config());
        let ps = prims(&tree);
        let numbered: Vec<&TextRun> = ps
            .iter()
            .filter_map(|p| match p {
                DrawPrim::TextRun(t) if run_text(t) == "1." => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(numbered.len(), 1);
        assert!(
            numbered[0].size <= 13.5,
            "有序列表标记不应被放大: {}",
            numbered[0].size
        );
        let bullets = ps
            .iter()
            .filter(|p| matches!(p, DrawPrim::VectorPath(v) if v.fill.is_some() || (v.closed && v.stroke.is_some())))
            .count();
        assert!(bullets >= 2, "无序列表标记应为矢量圆点/方块（含嵌套）");
        let boxes = ps
            .iter()
            .filter(|p| matches!(p, DrawPrim::FillRect(r) if (r.radius - 2.5).abs() < 0.01))
            .count();
        assert_eq!(boxes, 1, "只有真实任务项绘制复选框");
    }

    #[test]
    fn standalone_attachment_link_renders_file_card() {
        let md = "[季度报告.pdf](files/季度报告.pdf)\n";
        let (_res, tree) = export_tree(md, test_config());
        let text: String = prims(&tree)
            .into_iter()
            .filter_map(|p| match p {
                DrawPrim::TextRun(t) => Some(run_text(t)),
                _ => None,
            })
            .collect();
        assert!(text.contains("附件 · PDF"), "应显示附件类型徽标: {text}");
        assert!(text.contains("季度报告.pdf"), "应显示真实文件名: {text}");
        assert!(text.contains("PDF 文档"), "应显示文件类型说明: {text}");
        assert!(
            prims(&tree)
                .iter()
                .any(|p| matches!(p, DrawPrim::LinkAnnot(l) if l.url.contains("季度报告.pdf"))),
            "文件卡片整块应可点击跳转"
        );
    }

    #[test]
    fn code_block_keeps_native_editor_style_and_cjk_fallback() {
        let md = "```rust\n// 中文注释\nfn 主函数() {\n    let 变量 = \"你好\";\n}\n```\n";
        let (_res, tree) = export_tree(md, test_config());
        let ps = prims(&tree);
        let text: String = ps
            .iter()
            .filter_map(|p| match p {
                DrawPrim::TextRun(t) => Some(run_text(t)),
                _ => None,
            })
            .collect();
        assert!(text.contains("中文注释"), "代码块中文应保留原文: {text}");
        assert!(text.contains("变量"), "代码块中文标识符应保留原文: {text}");

        // 原生双层卡片：外壳与内卡统一 #F6F7FF（圆角、内缩），而不是简化顶栏与异色内卡。
        let fills: Vec<&FillRect> = ps
            .iter()
            .filter_map(|p| match p {
                DrawPrim::FillRect(r) => Some(r),
                _ => None,
            })
            .collect();
        let shell = fills
            .iter()
            .find(|f| (f.radius - 13.5).abs() < 0.05)
            .expect("应绘制外层代码壳圆角");
        assert_eq!(
            (shell.color.r, shell.color.g, shell.color.b),
            (246, 247, 255),
            "外盒应为编辑器浅色代码壳底色"
        );
        let inner = fills
            .iter()
            .find(|f| (f.radius - 9.0).abs() < 0.05)
            .expect("应绘制内层代码卡片圆角");
        assert_eq!(
            (inner.color.r, inner.color.g, inner.color.b),
            (246, 247, 255),
            "内盒应与外壳统一为编辑器代码盒底色 #F6F7FF"
        );
        assert!(inner.rect.x > shell.rect.x + 3.0, "内卡应相对外盒内缩");
        assert!(inner.rect.w < shell.rect.w - 6.0);

        // 代码字号应跟随编辑器 13/16 正文（默认 16px → 9.75pt），不能再是旧的 12pt。
        let code_runs: Vec<&TextRun> = ps
            .iter()
            .filter_map(|p| match p {
                DrawPrim::TextRun(t)
                    if run_text(t).contains("中文注释") || run_text(t).contains("fn") =>
                {
                    Some(t)
                }
                _ => None,
            })
            .collect();
        assert!(!code_runs.is_empty());
        for run in &code_runs {
            assert!(
                run.size <= 10.0,
                "代码字号应贴近编辑区 9.75pt: {}",
                run.size
            );
        }

        // 中文必须切到 CJK 兜底字体，不能继续用 JetBrains Mono 出方框。
        let (fonts, _fcx) = crate::font::build_font_table();
        let cjk_run = ps
            .iter()
            .find_map(|p| match p {
                DrawPrim::TextRun(t) if run_text(t).contains("中文注释") => Some(t),
                _ => None,
            })
            .expect("中文代码注释 text run");
        let ascii_run = ps
            .iter()
            .find_map(|p| match p {
                DrawPrim::TextRun(t) if run_text(t).contains("fn") => Some(t),
                _ => None,
            })
            .expect("ASCII code run");
        let cjk_family = fonts
            .entry(cjk_run.font)
            .map(|e| e.family.clone())
            .unwrap_or_default();
        let ascii_family = fonts
            .entry(ascii_run.font)
            .map(|e| e.family.clone())
            .unwrap_or_default();
        assert_ne!(
            cjk_family, ascii_family,
            "中文应回退到 CJK 字体（cjk={cjk_family}, ascii={ascii_family}）"
        );
    }

    #[test]
    fn watermark_option_emits_rotated_watermark_on_every_page() {
        let mut opts = SelfPdfOptions::default();
        opts.watermark.enabled = true;
        opts.watermark.text = "内部资料".to_string();
        opts.watermark.opacity = 0.12;
        opts.watermark.angle_deg = -30.0;
        let mut req = ExportRequest::from_markdown(
            "# 标题\n\n正文\n\n<div style=\"page-break-after: always\"></div>\n\n第二页",
            test_config(),
            opts,
            "Watermark",
            None,
        );
        req.return_tree = true;
        let cancel = AtomicBool::new(false);
        let res = export_pdf(&req, &cancel, &|_| {}).expect("watermark export should succeed");
        assert!(res.bytes.starts_with(b"%PDF"), "应生成 PDF 字节");
        let tree = res.tree.expect("return tree");
        assert!(!tree.pages.is_empty());
        for page in &tree.pages {
            let first = page.bands.prims.first().expect("page should have prims");
            match first {
                DrawPrim::Watermark(w) => {
                    assert_eq!(w.text, "内部资料");
                    assert!((w.angle_deg + 30.0).abs() < 0.01);
                    assert!((w.center_x - page.width * 0.5).abs() < 1.0);
                }
                other => panic!("watermark should be bottom-most prim, got {other:?}"),
            }
        }
    }

    #[test]
    fn chemistry_formula_embeds_rendered_image() {
        let md = "$$\n\\ce{2H2 + O2 -> 2H2O}\n$$\n";
        let (res, tree) = export_tree(md, test_config());
        let has_image = prims(&tree).iter().any(|p| matches!(p, DrawPrim::Image(_)));
        assert!(has_image, "化学公式应作为自绘位图嵌入，而不是退回代码块");
        assert!(res.report.images_embedded >= 1);
    }
}
