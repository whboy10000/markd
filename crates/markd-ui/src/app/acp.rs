//! ACP 面板的宿主适配：把编辑器文档、真实文件与工作目录能力暴露给 `markd-ui-acp`。

use crate::document::{OutlineItem, Stats};
use crate::editor::EditorState;
use markd_ui_acp::{
    DocumentSnapshot, EditorContext, HeadingInfo, HostAccess, SelectionInfo, WriteTarget,
};
use std::path::{Path, PathBuf};

pub(super) struct MarkdHost<'a> {
    pub doc: &'a mut crate::document::Document,
    pub editor: &'a mut EditorState,
    pub outline: &'a mut Vec<OutlineItem>,
    pub stats: &'a mut Stats,
    pub fallback_dir: PathBuf,
    pub wrote_current: bool,
}

fn same_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

impl MarkdHost<'_> {
    /// 写入后统一刷新大纲、统计与活动块下标；清掉可能过期的表格草稿。
    fn after_write(&mut self) {
        *self.outline = self.doc.outline();
        *self.stats = self.doc.stats();
        if self.editor.active >= self.doc.blocks.len() {
            self.editor.active = self.doc.blocks.len().saturating_sub(1);
        }
        self.editor.table_draft = None;
        self.editor.table_sel = None;
        self.editor.table_cell = None;
        self.wrote_current = true;
    }

    /// 与源码字节区间 `start..end` 有交集的块下标列表。
    fn blocks_in_byte_range(&self, start: usize, end: usize) -> Vec<usize> {
        let mut out = Vec::new();
        if self.doc.blocks.is_empty() {
            return out;
        }
        let end = if end > start { end - 1 } else { start };
        let mut pos = 0usize;
        for (i, block) in self.doc.blocks.iter().enumerate() {
            let bs = pos;
            let be = bs + block.source().len();
            if be >= start && bs <= end {
                out.push(i);
            }
            pos = be + 1;
        }
        out
    }

    /// 找到字节偏移所在（或最靠近）的块下标，用于流式写入时自动滚动跟随。
    fn block_index_at_byte(&self, offset: usize) -> Option<usize> {
        if self.doc.blocks.is_empty() {
            return None;
        }
        let mut pos = 0usize;
        let mut last = 0usize;
        for (i, block) in self.doc.blocks.iter().enumerate() {
            let bs = pos;
            let be = bs + block.source().len();
            if offset <= be {
                return Some(i);
            }
            last = i;
            pos = be + 1;
        }
        Some(last)
    }
}

impl HostAccess for MarkdHost<'_> {
    fn read_file(&mut self, path: &Path) -> Result<String, String> {
        if let Some(current) = &self.doc.path {
            if same_path(current, path) {
                return Ok(self.doc.source());
            }
        }
        std::fs::read_to_string(path).map_err(|e| format!("读取失败 {}：{e}", path.display()))
    }

    fn write_file(&mut self, path: &Path, content: &str) -> Result<(), String> {
        if let Some(current) = &self.doc.path {
            if same_path(current, path) {
                self.doc.set_source(content);
                self.after_write();
                return Ok(());
            }
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
        }
        let tmp = path.with_extension("markd-acp-tmp");
        std::fs::write(&tmp, content).map_err(|e| format!("写入失败 {}：{e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("写入失败 {}：{e}", path.display())
        })
    }

    fn default_cwd(&mut self) -> PathBuf {
        self.doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.fallback_dir.clone())
    }

    fn current_context_file(&mut self) -> Option<PathBuf> {
        self.doc.path.as_ref().map(|p| {
            if p.is_absolute() {
                p.clone()
            } else {
                std::env::current_dir()
                    .map(|cwd| cwd.join(p))
                    .unwrap_or_else(|_| p.clone())
            }
        })
    }

    fn editor_context(&mut self) -> EditorContext {
        let saved_path = self.current_context_file();
        let has_selection = self.editor.cross_sel.is_some()
            || crate::editor::selection_text(self.doc, self.editor).is_some();
        EditorContext {
            saved_path,
            has_selection,
        }
    }

    fn document_snapshot(&mut self) -> DocumentSnapshot {
        let src = self.doc.source();
        let mut block_offsets = Vec::with_capacity(self.doc.blocks.len());
        let mut pos = 0usize;
        for block in &self.doc.blocks {
            block_offsets.push(pos);
            pos += block.source().len() + 1;
        }
        let outline = self
            .doc
            .outline()
            .into_iter()
            .map(|item| {
                let byte = block_offsets
                    .get(item.block)
                    .copied()
                    .unwrap_or(0)
                    .min(src.len());
                let mut line = 1usize;
                let mut chars = 0usize;
                for (byte_idx, ch) in src.char_indices() {
                    if byte_idx >= byte {
                        break;
                    }
                    chars += 1;
                    if ch == '\n' {
                        line += 1;
                    }
                }
                HeadingInfo {
                    level: item.level,
                    title: item.title,
                    line,
                    char_offset: chars,
                    block: item.block,
                }
            })
            .collect();
        let selection = crate::editor::selection_text(self.doc, self.editor).map(
            |(block, start, end, text)| SelectionInfo {
                block,
                start,
                end,
                text: text.chars().take(200).collect(),
            },
        );
        DocumentSnapshot {
            outline,
            active_block: self.editor.active,
            cursor_line: self.editor.cursor_line.max(1),
            cursor_col: self.editor.cursor_col.max(1),
            selection,
            total_lines: src.lines().count().max(1),
            total_chars: src.chars().count(),
            block_count: self.doc.blocks.len(),
        }
    }

    fn apply_source_edit(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
    ) -> Result<(), String> {
        if self.doc.path.is_none() {
            return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
        }
        let src = self.doc.source();
        if start > end
            || end > src.len()
            || !src.is_char_boundary(start)
            || !src.is_char_boundary(end)
        {
            return Err("编辑区间无效（文档可能已变化），请重新读取文档后再试".to_string());
        }
        if !self.doc.replace_source_range(start, end, replacement) {
            let mut next = src;
            next.replace_range(start..end, replacement);
            self.doc.set_source(&next);
        }
        self.after_write();
        Ok(())
    }

    fn supports_stream_edit(&self) -> bool {
        true
    }

    fn begin_stream_edit(&mut self) -> Result<(), String> {
        if self.doc.path.is_none() {
            return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
        }
        // 先把此前用户尚未闭合的编辑收成一组，动画期间的多次 stream_replace
        // 才会独立累计成同一组，提交时记一步撤销、取消时整组回滚。
        self.doc.record();
        self.editor.ai_write_highlight = None;
        Ok(())
    }

    fn stream_replace(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
    ) -> Result<(), String> {
        if self.doc.path.is_none() {
            return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
        }
        let src = self.doc.source();
        if start > end
            || end > src.len()
            || !src.is_char_boundary(start)
            || !src.is_char_boundary(end)
        {
            return Err("编辑区间无效（文档可能已变化），请重新读取文档后再试".to_string());
        }
        if !self.doc.replace_source_range(start, end, replacement) {
            let mut next = src;
            next.replace_range(start..end, replacement);
            self.doc.set_source(&next);
        }
        // 自动滚动跟随写入位置：定位刚写下的这一块（盒子）并请求滚动，
        // 落点靠近视口下缘时编辑器会带着滚动条一起跟到最新写入内容。
        let end = start + replacement.len();
        let touched = self.blocks_in_byte_range(start, end);
        let follow = touched
            .iter()
            .rev()
            .find(|idx| {
                self.doc
                    .blocks
                    .get(**idx)
                    .is_some_and(|b| !b.source().trim().is_empty())
            })
            .copied()
            .or_else(|| touched.last().copied())
            .or_else(|| self.block_index_at_byte(start));
        if let Some(idx) = follow {
            self.editor.active = idx;
            self.editor.scroll_req = Some(idx);
            self.editor.scroll_top = false;
            self.editor.scroll_follow = true;
        }
        self.after_write();
        Ok(())
    }

    fn commit_stream_edit(&mut self) -> Result<(), String> {
        // 动画期间所有编辑都攒在 pending 里，这里一次闭合为一组撤销。
        self.doc.record();
        self.after_write();
        Ok(())
    }

    fn rollback_stream_edit(&mut self) -> Result<(), String> {
        self.doc.rollback_pending();
        *self.outline = self.doc.outline();
        *self.stats = self.doc.stats();
        if self.editor.active >= self.doc.blocks.len() {
            self.editor.active = self.doc.blocks.len().saturating_sub(1);
        }
        self.editor.table_draft = None;
        self.editor.table_sel = None;
        self.editor.table_cell = None;
        self.editor.ai_write_highlight = None;
        self.wrote_current = false;
        Ok(())
    }

    fn highlight_written_range(&mut self, start: usize, end: usize) {
        let mut blocks = self.blocks_in_byte_range(start, end);
        if blocks.is_empty() && !self.doc.blocks.is_empty() {
            blocks.push(self.block_index_at_byte(start).unwrap_or(0));
        }
        if !blocks.is_empty() {
            self.editor.ai_write_highlight = Some(crate::editor::AiWriteHighlight {
                blocks,
                started: std::time::Instant::now(),
                duration: 2.4,
            });
        }
    }

    fn plan_write_target(
        &mut self,
        target: WriteTarget,
        content: &str,
    ) -> Result<Option<(usize, usize, String)>, String> {
        if self.doc.path.is_none() {
            return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
        }
        let content = content.trim_end();
        if content.trim().is_empty() {
            return Err("写入内容为空".to_string());
        }
        let src = self.doc.source();
        match target {
            WriteTarget::Append => {
                let mut insert = String::new();
                if !src.is_empty() {
                    if !src.ends_with('\n') {
                        insert.push('\n');
                    }
                    if !src.ends_with("\n\n") {
                        insert.push('\n');
                    }
                }
                insert.push_str(content);
                insert.push('\n');
                let len = src.len();
                Ok(Some((len, len, insert)))
            }
            WriteTarget::Cursor => {
                if self.doc.blocks.is_empty() {
                    return Ok(Some((0, src.len(), content.to_string())));
                }
                let active = self.editor.active.min(self.doc.blocks.len() - 1);
                let at = active + 1;
                if at < self.doc.blocks.len() {
                    let mut pos = 0usize;
                    for b in &self.doc.blocks[..at] {
                        pos += b.source().len() + 1;
                    }
                    Ok(Some((pos, pos, format!("{content}\n"))))
                } else if src.is_empty() {
                    Ok(Some((0, 0, content.to_string())))
                } else {
                    let len = src.len();
                    Ok(Some((len, len, format!("\n{content}"))))
                }
            }
            WriteTarget::ReplaceAll => Ok(Some((0, src.len(), content.to_string()))),
            WriteTarget::Selection => Ok(None),
        }
    }

    fn write_markdown(&mut self, target: WriteTarget, content: &str) -> Result<(), String> {
        if self.doc.path.is_none() {
            return Err("当前文档尚未保存，请先保存（Cmd/Ctrl+S）后再写入".to_string());
        }
        let content = content.trim_end();
        if content.trim().is_empty() {
            return Err("写入内容为空".to_string());
        }
        match target {
            WriteTarget::Append => {
                let src = self.doc.source();
                let mut insert = String::new();
                if !src.is_empty() {
                    if !src.ends_with('\n') {
                        insert.push('\n');
                    }
                    if !src.ends_with("\n\n") {
                        insert.push('\n');
                    }
                }
                insert.push_str(content);
                insert.push('\n');
                let len = src.len();
                if !self.doc.replace_source_range(len, len, &insert) {
                    let mut next = src;
                    next.push_str(&insert);
                    self.doc.set_source(&next);
                }
            }
            WriteTarget::Cursor => {
                if self.doc.blocks.is_empty() {
                    self.doc.set_source(content);
                    self.editor.active = 0;
                } else {
                    let active = self.editor.active.min(self.doc.blocks.len() - 1);
                    self.doc.insert_block_after(active, content);
                    let inserted = (active + 1).min(self.doc.blocks.len().saturating_sub(1));
                    self.editor.active = inserted;
                    self.editor.scroll_req = Some(inserted);
                    self.editor.scroll_top = false;
                    self.editor.caret_req = Some((inserted, 0));
                    self.editor.sel = None;
                    self.editor.last_sel = None;
                    self.editor.cross_sel = None;
                }
            }
            WriteTarget::Selection => {
                if !self.editor_context().has_selection {
                    return Err("当前没有选中内容，无法替换选区".to_string());
                }
                if !crate::editor::paste_text(self.doc, self.editor, content) {
                    return Err("替换选区失败：请重新选中要替换的文字".to_string());
                }
            }
            WriteTarget::ReplaceAll => {
                self.doc.set_source(content);
            }
        }
        self.after_write();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::editor::EditorState;

    fn host_for<'a>(
        doc: &'a mut Document,
        editor: &'a mut EditorState,
        outline: &'a mut Vec<OutlineItem>,
        stats: &'a mut Stats,
    ) -> MarkdHost<'a> {
        MarkdHost {
            doc,
            editor,
            outline,
            stats,
            fallback_dir: std::env::temp_dir(),
            wrote_current: false,
        }
    }

    #[test]
    fn unsaved_document_refuses_editor_write() {
        let mut doc = Document::new("草稿", None);
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
        let err = host
            .write_markdown(WriteTarget::Append, "# 新文章")
            .unwrap_err();
        assert!(err.contains("尚未保存"), "错误提示应要求先保存：{err}");
        assert_eq!(doc.source(), "草稿");
    }

    #[test]
    fn append_writes_to_current_document_and_can_be_undone() {
        let mut doc = Document::new(
            "旧标题\n\n旧正文",
            Some(PathBuf::from("/tmp/markd-acp-test.md")),
        );
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let wrote = {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            host.write_markdown(WriteTarget::Append, "# 新文章\n\n第一段")
                .unwrap();
            host.wrote_current
        };
        let after = doc.source();
        assert!(after.starts_with("旧标题\n\n旧正文"));
        assert!(after.contains("# 新文章"));
        assert!(after.contains("第一段"));
        assert!(wrote);
        assert!(doc.dirty);
        assert!(doc.undo(), "追加写入应能撤销");
        assert_eq!(doc.source(), "旧标题\n\n旧正文");
    }

    #[test]
    fn cursor_insert_adds_block_after_active_and_selection_replaces_text() {
        let mut doc = Document::new(
            "第一段\n\n第二段",
            Some(PathBuf::from("/tmp/markd-acp-test.md")),
        );
        let mut editor = EditorState::default();
        editor.active = 0;
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            host.write_markdown(WriteTarget::Cursor, "# 插入的新块")
                .unwrap();
        }
        assert!(
            doc.blocks
                .iter()
                .any(|b| b.source().contains("# 插入的新块"))
        );
        assert_eq!(editor.active, 1);

        let mut doc2 = Document::new("你好世界", Some(PathBuf::from("/tmp/markd-acp-test.md")));
        let mut editor2 = EditorState::default();
        editor2.active = 0;
        editor2.sel = Some((2, 4));
        let mut outline2 = Vec::new();
        let mut stats2 = Stats::default();
        {
            let mut host = host_for(&mut doc2, &mut editor2, &mut outline2, &mut stats2);
            assert!(host.editor_context().has_selection);
            host.write_markdown(WriteTarget::Selection, "Markdown")
                .unwrap();
        }
        assert_eq!(doc2.source(), "你好Markdown");
    }

    #[test]
    fn planned_editor_writes_match_direct_write_markdown() {
        for (target, initial, content) in [
            (
                WriteTarget::Append,
                "# 旧标题\n\n旧正文",
                "# 新章\n\n第一段",
            ),
            (WriteTarget::Append, "# 旧标题\n\n", "# 新章"),
            (WriteTarget::Cursor, "第一段\n\n第二段", "# 插入块\n\n正文"),
            (WriteTarget::ReplaceAll, "# 旧\n\n正文", "# 全新\n\n段落"),
        ] {
            let mut doc_a = Document::new(initial, Some(PathBuf::from("/tmp/markd-acp-plan.md")));
            let mut editor_a = EditorState::default();
            editor_a.active = 0;
            let mut outline_a = Vec::new();
            let mut stats_a = Stats::default();
            let planned = {
                let mut host = host_for(&mut doc_a, &mut editor_a, &mut outline_a, &mut stats_a);
                host.plan_write_target(target, content)
                    .unwrap()
                    .expect("应给出源码区间")
            };
            let mut next = doc_a.source();
            next.replace_range(planned.0..planned.1, &planned.2);
            doc_a.set_source(&next);

            let mut doc_b = Document::new(initial, Some(PathBuf::from("/tmp/markd-acp-plan.md")));
            let mut editor_b = EditorState::default();
            editor_b.active = 0;
            let mut outline_b = Vec::new();
            let mut stats_b = Stats::default();
            {
                let mut host = host_for(&mut doc_b, &mut editor_b, &mut outline_b, &mut stats_b);
                host.write_markdown(target, content).unwrap();
            }
            assert_eq!(
                doc_a.source(),
                doc_b.source(),
                "计划区间与直接写入应一致: {target:?}"
            );
        }
    }

    #[test]
    fn replace_all_sets_document_source_and_is_undoable() {
        let mut doc = Document::new("旧内容", Some(PathBuf::from("/tmp/markd-acp-test.md")));
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
        host.write_markdown(WriteTarget::ReplaceAll, "全新内容\n\n第二段")
            .unwrap();
        assert_eq!(doc.source(), "全新内容\n\n第二段");
        assert!(doc.undo());
        assert_eq!(doc.source(), "旧内容");
    }

    #[test]
    fn snapshot_reports_outline_cursor_selection_and_source_edit_is_undoable() {
        let mut doc = Document::new(
            "# 第一章\n\n第一段\n\n## 小节\n\n第二段",
            Some(PathBuf::from("/tmp/markd-acp-snapshot.md")),
        );
        let mut editor = EditorState::default();
        editor.active = 2;
        editor.cursor_line = 3;
        editor.cursor_col = 2;
        editor.sel = Some((0, 2));
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        let original = doc.source();
        let target_start = original.find("第一段").unwrap();
        let target_end = target_start + "第一段".len();
        let block_count = doc.blocks.len();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            let snap = host.document_snapshot();
            assert_eq!(snap.outline.len(), 2, "{:?}", snap.outline);
            assert_eq!(snap.outline[0].title, "第一章");
            assert_eq!(snap.outline[0].level, 1);
            assert_eq!(snap.outline[0].line, 1);
            assert_eq!(snap.outline[1].title, "小节");
            assert_eq!(snap.outline[1].level, 2);
            assert_eq!(snap.outline[1].line, 5);
            assert_eq!(snap.active_block, 2);
            assert_eq!(snap.cursor_line, 3);
            assert_eq!(snap.cursor_col, 2);
            let sel = snap.selection.as_ref().expect("应有选区");
            assert_eq!(sel.text, "第一");
            assert_eq!(sel.start, 0);
            assert_eq!(sel.end, 2);
            assert_eq!(snap.total_chars, original.chars().count());
            assert_eq!(snap.block_count, block_count);

            host.apply_source_edit(target_start, target_end, "改后的段落")
                .unwrap();
        }
        assert!(doc.source().contains("改后的段落"), "{}", doc.source());
        assert!(!doc.source().contains("第一段"));
        assert!(doc.undo(), "局部编辑应可撤销");
        assert_eq!(doc.source(), original);
    }
    #[test]
    fn streaming_host_commits_as_single_undo_and_sets_highlight() {
        let mut doc = Document::new(
            "# 第一章\n\n旧句子。\n\n# 第二章\n\n其他",
            Some(PathBuf::from("/tmp/markd-acp-stream.md")),
        );
        doc.record();
        let depth = doc.undo_depth();
        let original = doc.source();
        let start = original.find("旧句子。").unwrap();
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            host.begin_stream_edit().unwrap();
            host.stream_replace(start, start + "旧句子。".len(), "")
                .unwrap();
            let mut pos = start;
            for ch in "新句子。".chars() {
                let text = ch.to_string();
                host.stream_replace(pos, pos, &text).unwrap();
                pos += text.len();
            }
            host.commit_stream_edit().unwrap();
            host.highlight_written_range(start, start + "新句子。".len());
        }
        let expected = original.replace("旧句子。", "新句子。");
        assert_eq!(doc.source(), expected, "流式写入应只改目标句子");
        assert_eq!(doc.undo_depth(), depth + 1, "整段流式写入只记一步撤销");
        let hl = editor
            .ai_write_highlight
            .as_ref()
            .expect("写入后应有主题色高亮");
        assert!(!hl.blocks.is_empty(), "高亮应覆盖写入所在块");
        assert!(doc.undo());
        assert_eq!(doc.source(), original, "一次撤销回到写入前");
        assert!(doc.redo());
        assert_eq!(doc.source(), expected);
    }

    #[test]
    fn streaming_host_rollback_restores_source_without_undo_entry() {
        let mut doc = Document::new(
            "# 第一章\n\n旧句子。\n\n其他",
            Some(PathBuf::from("/tmp/markd-acp-stream-cancel.md")),
        );
        doc.record();
        let depth = doc.undo_depth();
        let original = doc.source();
        let start = original.find("旧句子。").unwrap();
        let mut editor = EditorState::default();
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            host.begin_stream_edit().unwrap();
            host.stream_replace(start, start + "旧句子。".len(), "")
                .unwrap();
            host.stream_replace(start, start, "新").unwrap();
            host.rollback_stream_edit().unwrap();
        }
        assert_eq!(doc.source(), original, "取消流式写入应恢复原文");
        assert_eq!(doc.undo_depth(), depth, "取消不应留下撤销记录");
        assert!(!doc.undo(), "不应多出可撤销的一步");
        assert!(
            editor.ai_write_highlight.is_none(),
            "回滚后不应保留完成高亮"
        );
    }
}
