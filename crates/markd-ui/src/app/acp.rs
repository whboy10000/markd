//! ACP 面板的宿主适配：把编辑器文档、真实文件与工作目录能力暴露给 `markd-ui-acp`。

use crate::document::{OutlineItem, Stats};
use crate::editor::EditorState;
use markd_ui_acp::{EditorContext, HostAccess, WriteTarget};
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
        let mut doc = Document::new("旧标题\n\n旧正文", Some(PathBuf::from("/tmp/markd-acp-test.md")));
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
        let mut doc = Document::new("第一段\n\n第二段", Some(PathBuf::from("/tmp/markd-acp-test.md")));
        let mut editor = EditorState::default();
        editor.active = 0;
        let mut outline = Vec::new();
        let mut stats = Stats::default();
        {
            let mut host = host_for(&mut doc, &mut editor, &mut outline, &mut stats);
            host.write_markdown(WriteTarget::Cursor, "# 插入的新块").unwrap();
        }
        assert!(doc.blocks.iter().any(|b| b.source().contains("# 插入的新块")));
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
            host.write_markdown(WriteTarget::Selection, "Markdown").unwrap();
        }
        assert_eq!(doc2.source(), "你好Markdown");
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
}
