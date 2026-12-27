//! 块引用（Block Embed）模型：`![[文档名#^块ID]]` / `![[文档名#标题]]`。
//!
//! 与参考页 `markd-block` 对齐：每个可引用块带一个隐藏 ID（`Document.block_ids`），
//! 标题按标题文字引用整节内容，非标题块按 `^blk-…` 引用单块或连续列表。
//! 这里只做纯数据解析 / 索引 / 反链统计，不依赖 egui，渲染与弹窗共用。

use crate::document::Document;
use markd_core_ast::ast::{self, Block};
use std::collections::HashMap;
use std::path::PathBuf;

/// 写入 egui 临时数据时使用的键；渲染层按它读取 `Arc<EmbedIndex>`。
pub const INDEX_CACHE_KEY: &str = "markd_embed_index";

/// 块引用卡片的类型（决定徽标与配色）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmbedKind {
    Heading,
    Paragraph,
    List,
    Code,
    Table,
}

impl EmbedKind {
    /// 弹窗类型筛选里的名称（表格只在「全部」里出现，不额外加筛选按钮，对齐参考页 5 项）。
    pub fn key(self) -> &'static str {
        match self {
            EmbedKind::Heading => "heading",
            EmbedKind::Paragraph => "paragraph",
            EmbedKind::List => "list",
            EmbedKind::Code => "code",
            EmbedKind::Table => "table",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            EmbedKind::Heading => "标题",
            EmbedKind::Paragraph => "段落",
            EmbedKind::List => "列表",
            EmbedKind::Code => "代码",
            EmbedKind::Table => "表格",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            EmbedKind::Heading => "标题",
            EmbedKind::Paragraph => "段落",
            EmbedKind::List => "列表",
            EmbedKind::Code => "代码",
            EmbedKind::Table => "表格",
        }
    }
}

/// 解析后的块引用地址：`doc` 文档名，`target` 为标题原文或 `^blk-…`。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EmbedRef {
    pub doc: String,
    pub target: String,
}

impl EmbedRef {
    pub fn is_block_id(&self) -> bool {
        self.target.starts_with('^')
    }
    pub fn block_id(&self) -> Option<&str> {
        self.target.strip_prefix('^').filter(|s| !s.is_empty())
    }
    /// 规范化后的完整 Markdown 语法。
    pub fn syntax(&self) -> String {
        format!("![[{}#{}]]", self.doc, self.target)
    }
    /// 目标键（文档 + 目标），用于反链统计。
    pub fn target_key(&self) -> String {
        format!("{}#{}", self.doc, self.target)
    }
}

/// 严格识别整段就是一条块引用的源码：`trim()` 后必须是 `![[doc#target]]`。
pub fn parse_embed_syntax(source: &str) -> Option<EmbedRef> {
    let text = source.trim();
    let inner = text.strip_prefix("![[")?.strip_suffix("]]")?;
    let (doc, target) = inner.split_once('#')?;
    let doc = doc.trim();
    let target = target.trim();
    if doc.is_empty() || target.is_empty() {
        return None;
    }
    if doc.contains(['[', ']', '\n', '\r', '#']) || target.contains(['[', ']', '\n', '\r', '#']) {
        return None;
    }
    Some(EmbedRef {
        doc: doc.to_string(),
        target: target.to_string(),
    })
}

pub fn is_embed_source(source: &str) -> bool {
    parse_embed_syntax(source).is_some()
}

/// 解析结果：可直接渲染的嵌入数据。
#[derive(Clone, Debug)]
pub struct EmbedBlockEntry {
    /// 目标 id：标题为标题原文；其它块为 `^blk-…`。
    pub id: String,
    pub kind: EmbedKind,
    /// 列表/块里展示的名称（标题原文 / 段落首句 / 列表首项 / 代码语言）。
    pub name: String,
    /// 副标题：类型 + 摘要（对齐参考页 `标题章节 · 架构可视化语言规范` 这种格式）。
    pub desc: String,
    /// 纯文本预览（搜索用）。
    pub preview: String,
    /// 可复制 / 可插入的完整语法。
    pub syntax: String,
    /// 渲染卡片正文所需的块（标题章节包含整节）。
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, Default)]
pub struct EmbedDocEntry {
    pub name: String,
    pub path: Option<PathBuf>,
    pub glyph: String,
    pub updated: String,
    /// 源文档全部块（供「查看来源」定位与跳转）。
    pub blocks: Vec<Block>,
    pub block_ids: Vec<String>,
    pub items: Vec<EmbedBlockEntry>,
}

/// 一条反链：哪篇文档的哪个块引用了这个目标。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbedBacklink {
    pub doc: String,
    pub block_preview: String,
    pub syntax: String,
}

#[derive(Clone, Debug, Default)]
pub struct EmbedIndex {
    /// 全部文档（弹窗左侧列表）。
    pub docs: Vec<EmbedDocEntry>,
    /// `![[doc#target]]` → 条目（渲染卡片与快速解析）。
    pub map: HashMap<String, EmbedBlockEntry>,
    /// `doc#target` → 被谁引用的列表。
    pub backlinks: HashMap<String, Vec<EmbedBacklink>>,
    /// 目标块索引：`doc#^blk-…` 或 `doc#标题` → 源文档中的块下标。
    pub locations: HashMap<String, (usize, usize)>,
}

impl EmbedIndex {
    pub fn lookup(&self, syntax: &str) -> Option<&EmbedBlockEntry> {
        let r = parse_embed_syntax(syntax)?;
        self.map.get(&r.syntax())
    }
    pub fn doc(&self, name: &str) -> Option<&EmbedDocEntry> {
        self.docs.iter().find(|d| d.name == name)
    }
    pub fn backlinks_for(&self, doc: &str, target: &str) -> &[EmbedBacklink] {
        self.backlinks
            .get(&format!("{doc}#{target}"))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    /// 当前文档里所有块引用出现的次数（用于判断是否需要刷新索引）。
    pub fn reference_count(&self) -> usize {
        self.backlinks.values().map(Vec::len).sum()
    }
}

fn clip_chars(s: &str, n: usize) -> String {
    let compact = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.chars().count() <= n {
        compact
    } else {
        let mut out: String = compact.chars().take(n.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn block_kind_and_text(block: &Block) -> Option<(EmbedKind, String, String)> {
    match block {
        Block::Heading { .. } => Some((EmbedKind::Heading, String::new(), String::new())),
        Block::Paragraph { .. }
        | Block::Quote { .. }
        | Block::Div { .. }
        | Block::Footnote { .. } => Some((EmbedKind::Paragraph, String::new(), block.plain())),
        Block::ListItem { .. } => Some((EmbedKind::List, String::new(), block.plain())),
        Block::Code { lang, .. } => Some((EmbedKind::Code, lang.clone(), block.plain())),
        Block::CodeGroup { items, .. } => {
            let lang = items.first().map(|i| i.lang.clone()).unwrap_or_default();
            Some((EmbedKind::Code, lang, block.plain()))
        }
        Block::Diagram { .. } => Some((EmbedKind::Code, "diagram".to_string(), block.plain())),
        Block::Math { .. } => Some((EmbedKind::Code, "math".to_string(), block.plain())),
        Block::Table { rows, .. } => {
            let cols = rows.first().map(Vec::len).unwrap_or(0);
            Some((
                EmbedKind::Table,
                format!("{} 行 × {} 列", rows.len(), cols),
                block.plain(),
            ))
        }
        Block::LiveTable { rows, .. } => {
            let cols = rows.first().map(Vec::len).unwrap_or(0);
            Some((
                EmbedKind::Table,
                format!("{} 行 × {} 列", rows.len(), cols),
                block.plain(),
            ))
        }
        Block::Rule { .. }
        | Block::FrontMatter { .. }
        | Block::Toc { .. }
        | Block::Blank { .. } => None,
    }
}

fn materialize_block(block: &Block) -> Block {
    if block.needs_inline() {
        ast::parse(block.source())
            .into_iter()
            .next()
            .unwrap_or_else(|| block.clone())
    } else {
        block.clone()
    }
}

/// 从一篇文档提取可嵌入块：标题按节、连续列表项合并为一项、其余块按隐藏 ID。
pub fn extract_doc(
    name: &str,
    path: Option<PathBuf>,
    updated: impl Into<String>,
    blocks: &[Block],
    block_ids: &[String],
) -> EmbedDocEntry {
    let glyph = name
        .chars()
        .find(|c| !c.is_whitespace())
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "M".to_string());
    let mut items = Vec::new();
    let mut i = 0;
    while i < blocks.len() {
        let block = &blocks[i];
        // 块引用自身不作为可嵌入内容（避免套娃）。
        if matches!(block, Block::Paragraph { .. }) && is_embed_source(block.source()) {
            i += 1;
            continue;
        }
        if let Block::Heading { level, .. } = block {
            let title = block.plain().trim().to_string();
            if title.is_empty() || title.contains(['[', ']', '#', '\n']) {
                i += 1;
                continue;
            }
            // 标题章节：从当前标题到下一个级别 <= 本级的标题之前。
            let mut end = i + 1;
            while end < blocks.len() {
                if let Block::Heading { level: l, .. } = &blocks[end]
                    && *l <= *level
                {
                    break;
                }
                end += 1;
            }
            // 参考网页标题章节的预览正文只含章节内容，不含标题本身（卡片头已显示目标）。
            let section: Vec<Block> = blocks[i + 1..end]
                .iter()
                .filter(|b| !matches!(b, Block::Blank { .. }))
                .map(materialize_block)
                .collect();
            let body_preview = blocks[i + 1..end]
                .iter()
                .map(|b| b.plain())
                .filter(|s| !s.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let preview = if body_preview.trim().is_empty() {
                title.clone()
            } else {
                body_preview
            };
            let child_blocks = blocks[i + 1..end]
                .iter()
                .filter(|b| !matches!(b, Block::Blank { .. }))
                .count();
            let desc = if child_blocks > 0 {
                format!("标题章节 · {child_blocks} 个内容块")
            } else {
                "标题章节".to_string()
            };
            let name_short = clip_chars(&title, 22);
            items.push(EmbedBlockEntry {
                id: title,
                kind: EmbedKind::Heading,
                name: name_short,
                desc,
                preview: clip_chars(&preview, 120),
                syntax: String::new(),
                blocks: section,
            });
            // 只前进一格：章节内的子标题、段落、列表、代码块仍各自成为可引用块，
            // 这样「标题章节」与「段落 / 列表 / 代码块」能同时出现在弹窗列表里。
            i += 1;
            continue;
        }
        // 连续列表项合并成一个可引用列表（目标是第一项的隐藏 ID）。
        if matches!(block, Block::ListItem { .. }) {
            let start = i;
            let mut end = i + 1;
            while end < blocks.len() && matches!(blocks[end], Block::ListItem { .. }) {
                end += 1;
            }
            let first_text = blocks[start].plain();
            let first_line = first_text.lines().next().unwrap_or("").trim().to_string();
            let id = format!("^{}", block_ids.get(start).cloned().unwrap_or_default());
            // 列表首项在参考页用文字当 id；这里保持隐藏 ID 形式以便实际定位。
            let name = if first_line.is_empty() {
                "列表".to_string()
            } else {
                clip_chars(&first_line, 22)
            };
            let desc = format!(
                "列表 · {} 项 · {}",
                end - start,
                clip_chars(&first_text, 36)
            );
            items.push(EmbedBlockEntry {
                id,
                kind: EmbedKind::List,
                name,
                desc,
                preview: clip_chars(&first_text, 120),
                syntax: String::new(),
                blocks: blocks[start..end].iter().map(materialize_block).collect(),
            });
            i = end;
            continue;
        }
        if let Some((kind, extra, plain)) = block_kind_and_text(block) {
            let bid = block_ids.get(i).cloned().unwrap_or_default();
            if bid.is_empty() {
                i += 1;
                continue;
            }
            let id = format!("^{bid}");
            let compact = clip_chars(&plain, 40);
            let name = match kind {
                EmbedKind::Code => {
                    if extra.trim().is_empty() {
                        "代码块".to_string()
                    } else {
                        format!("{} 代码块", extra.trim())
                    }
                }
                EmbedKind::Table => {
                    if compact.is_empty() {
                        "表格".to_string()
                    } else {
                        clip_chars(&compact, 22)
                    }
                }
                _ => {
                    if compact.is_empty() {
                        "空段落".to_string()
                    } else {
                        clip_chars(&compact, 22)
                    }
                }
            };
            let desc = match kind {
                EmbedKind::Code => format!("代码块 · {}", clip_chars(&plain, 36)),
                EmbedKind::Table => format!("表格 · {extra}"),
                EmbedKind::List => format!("列表 · {}", clip_chars(&plain, 36)),
                _ => format!("正文段落 · {}", clip_chars(&plain, 36)),
            };
            items.push(EmbedBlockEntry {
                id,
                kind,
                name,
                desc,
                preview: clip_chars(&plain, 120),
                syntax: String::new(),
                blocks: vec![materialize_block(block)],
            });
            i += 1;
            continue;
        }
        i += 1;
    }
    EmbedDocEntry {
        name: name.to_string(),
        path,
        glyph,
        updated: updated.into(),
        blocks: blocks.to_vec(),
        block_ids: block_ids.to_vec(),
        items,
    }
}

/// 把各文档的入口拼成索引：补上正确文档名、映射表与反链。
pub fn build_index(mut docs: Vec<EmbedDocEntry>) -> EmbedIndex {
    let mut index = EmbedIndex::default();
    for doc in &mut docs {
        let doc_name = doc.name.clone();
        for item in &mut doc.items {
            item.syntax = format!("![[{}#{}]]", doc_name, item.id);
        }
    }
    // 先收集每篇文档里的引用，统计反链（谁在引用我）。
    let mut backlinks: HashMap<String, Vec<EmbedBacklink>> = HashMap::new();
    for doc in &docs {
        for (idx, block) in doc.blocks.iter().enumerate() {
            let src = block.source();
            if !src.contains("![[") {
                continue;
            }
            if let Some(r) = parse_embed_syntax(src) {
                let preview = clip_chars(
                    &format!("{} · {}", doc.name, block_source_preview(block, idx)),
                    28,
                );
                backlinks
                    .entry(r.target_key())
                    .or_default()
                    .push(EmbedBacklink {
                        doc: doc.name.clone(),
                        block_preview: preview,
                        syntax: r.syntax(),
                    });
            }
        }
    }
    // 记录每个条目的源块下标（标题按文字找；其它块按隐藏 ID 找）。
    // 每篇文档先建一次「隐藏 ID → 下标」「标题文字 → 首个下标」哈希表，
    // 避免逐条目线性扫描 block_ids / blocks 造成 O(n²)。
    for doc in docs {
        let di = index.docs.len();
        let mut id_pos: HashMap<&str, usize> = HashMap::with_capacity(doc.block_ids.len());
        for (i, id) in doc.block_ids.iter().enumerate() {
            id_pos.entry(id.as_str()).or_insert(i);
        }
        let mut heading_pos: HashMap<String, usize> = HashMap::new();
        for (i, b) in doc.blocks.iter().enumerate() {
            if let Block::Heading { .. } = b {
                let title = b.plain();
                let title = title.trim();
                if !title.is_empty() && !heading_pos.contains_key(title) {
                    heading_pos.insert(title.to_string(), i);
                }
            }
        }
        for item in &doc.items {
            let block_idx = if let Some(id) = item.id.strip_prefix('^') {
                id_pos.get(id).copied().unwrap_or(0)
            } else {
                heading_pos.get(item.id.trim()).copied().unwrap_or(0)
            };
            index
                .locations
                .insert(format!("{}#{}", doc.name, item.id), (di, block_idx));
            index.map.insert(item.syntax.clone(), item.clone());
        }
        index.docs.push(doc);
    }
    index.backlinks = backlinks;
    index
}

fn block_source_preview(block: &Block, idx: usize) -> String {
    let p = block.plain();
    if p.trim().is_empty() {
        format!("块 {}", idx + 1)
    } else {
        clip_chars(&p, 24)
    }
}

/// 从当前 Document 提取（活动文档在 `tabs` 里另存时，用这个入口）。
pub fn extract_from_document(
    doc: &Document,
    name: &str,
    updated: impl Into<String>,
) -> EmbedDocEntry {
    extract_doc(name, doc.path.clone(), updated, &doc.blocks, &doc.block_ids)
}

/// 从磁盘上的另一篇 Markdown 文档提取（隐藏 ID 由本次解析临时生成，会话内有效）。
pub fn extract_from_text(
    name: &str,
    path: Option<PathBuf>,
    text: &str,
    updated: impl Into<String>,
) -> EmbedDocEntry {
    let blocks = ast::parse(text);
    let block_ids = Document::open(text.to_string(), path.clone()).block_ids;
    extract_doc(name, path, updated, &blocks, &block_ids)
}
