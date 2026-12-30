//! ACP 面板访问编辑器能力的抽象：UI crate 不直接依赖 `markd-ui`，由外壳注入实现。

use std::path::{Path, PathBuf};

/// 写入 Markdown 的目标位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteTarget {
    /// 追加到文档末尾（默认的自动写入方式）。
    Append,
    /// 作为新块插入到当前活动块之后。
    Cursor,
    /// 替换当前选中的文字。
    Selection,
    /// 覆盖整篇文档（必须经过用户确认）。
    ReplaceAll,
}

impl WriteTarget {
    pub fn action_label(self) -> &'static str {
        match self {
            WriteTarget::Append => "追加到文末",
            WriteTarget::Cursor => "插入到光标处",
            WriteTarget::Selection => "替换选中内容",
            WriteTarget::ReplaceAll => "覆盖全文",
        }
    }
}

/// 当前编辑器的简要上下文，供写入前检查与给 Agent 的提示使用。
#[derive(Clone, Debug, Default)]
pub struct EditorContext {
    /// 已保存文档的绝对路径；未保存的新文档为 `None`。
    pub saved_path: Option<PathBuf>,
    /// 当前是否存在可替换的文本选区。
    pub has_selection: bool,
}

impl EditorContext {
    pub fn is_saved(&self) -> bool {
        self.saved_path.is_some()
    }
}

/// 文档大纲中的一条标题（带行号与全局字符偏移，供 Agent 定位）。
#[derive(Clone, Debug, Default)]
pub struct HeadingInfo {
    pub level: u8,
    pub title: String,
    /// 1 起的行号。
    pub line: usize,
    /// 全局字符偏移（0 起）。
    pub char_offset: usize,
    /// 所在块下标。
    pub block: usize,
}

/// 当前选区信息（块内字符下标为 0 起）。
#[derive(Clone, Debug, Default)]
pub struct SelectionInfo {
    pub block: usize,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// 编辑器当前文档结构快照，随 `markd_get_document` 返回给 Agent。
#[derive(Clone, Debug, Default)]
pub struct DocumentSnapshot {
    pub outline: Vec<HeadingInfo>,
    pub active_block: usize,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub selection: Option<SelectionInfo>,
    pub total_lines: usize,
    pub total_chars: usize,
    pub block_count: usize,
}

/// 宿主（Markd 主应用）提供给 ACP Agent 的能力。
pub trait HostAccess {
    /// 读取文本文件；当前打开的文档应返回编辑器里的实时源码（含未保存修改）。
    fn read_file(&mut self, path: &Path) -> Result<String, String>;

    /// 写入文本文件；目标是当前打开文档时直接更新文档（保留撤销），否则原子写盘。
    fn write_file(&mut self, path: &Path, content: &str) -> Result<(), String>;

    /// 新建会话时的默认工作目录（通常是当前文档所在目录）。
    fn default_cwd(&mut self) -> PathBuf;

    /// 当前打开文档的绝对路径（用于「附上当前文档」上下文）。
    fn current_context_file(&mut self) -> Option<PathBuf> {
        None
    }

    /// 当前编辑器的写入上下文（是否已保存、是否有选区）。
    fn editor_context(&mut self) -> EditorContext {
        EditorContext::default()
    }

    /// 计算某个写入目标对应的源码区间与替换文本，供面板按盒子做流式写入动画。
    /// 返回 `Ok(None)` 时调用方回退到 `write_markdown` 直接写入。
    fn plan_write_target(
        &mut self,
        target: WriteTarget,
        content: &str,
    ) -> Result<Option<(usize, usize, String)>, String> {
        let _ = (target, content);
        Ok(None)
    }

    /// 把 Markdown 写入当前编辑器文档；所有写入都应进入文档撤销栈。
    /// 未保存的新文档必须返回可读错误提示，由面板提示用户先保存。
    fn write_markdown(&mut self, _target: WriteTarget, _content: &str) -> Result<(), String> {
        Err("当前宿主不支持写入编辑器".to_string())
    }

    /// 文档结构快照（大纲、光标、选区、规模）。默认返回空快照。
    fn document_snapshot(&mut self) -> DocumentSnapshot {
        DocumentSnapshot::default()
    }

    /// 对当前编辑器文档做一次局部源码替换（字节区间 `start..end`，`replacement` 为 UTF-8 文本）。
    /// 必须进入文档撤销栈，并刷新大纲/统计。
    fn apply_source_edit(
        &mut self,
        _start: usize,
        _end: usize,
        _replacement: &str,
    ) -> Result<(), String> {
        Err("当前宿主不支持局部编辑".to_string())
    }

    /// 是否支持编辑器内的流式写入动画（逐帧替换、单步撤销、可取消回滚）。
    fn supports_stream_edit(&self) -> bool {
        false
    }

    /// 开始一段流式写入事务：闭合此前尚未提交的用户编辑，后续 `stream_replace`
    /// 累积在同一撤销组里，直到 `commit_stream_edit` 提交或 `rollback_stream_edit` 回滚。
    fn begin_stream_edit(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// 流式事务中的一个局部替换：不单独闭合撤销组，动画期间累计为一步撤销。
    fn stream_replace(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
    ) -> Result<(), String> {
        self.apply_source_edit(start, end, replacement)
    }

    /// 提交流式事务：把动画期间的编辑收拢为一步撤销。
    fn commit_stream_edit(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// 取消流式事务：回滚到事务开始前，且不留下撤销记录。
    fn rollback_stream_edit(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// 给刚写入的字节区间加一层短暂的主题色高亮（几秒内淡出）。
    fn highlight_written_range(&mut self, _start: usize, _end: usize) {}
}

/// 测试或独立使用时什么都不做的宿主：只允许在指定目录内读写真实文件。
pub struct FsHost {
    pub cwd: PathBuf,
}

impl FsHost {
    pub fn new(cwd: PathBuf) -> Self {
        Self { cwd }
    }
}

impl HostAccess for FsHost {
    fn read_file(&mut self, path: &Path) -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| format!("读取失败 {}：{e}", path.display()))
    }

    fn write_file(&mut self, path: &Path, content: &str) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
        }
        let tmp = path.with_extension("md.acp-tmp");
        std::fs::write(&tmp, content)
            .map_err(|e| format!("写入失败 {}：{e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("写入失败 {}：{e}", path.display())
        })
    }

    fn default_cwd(&mut self) -> PathBuf {
        self.cwd.clone()
    }
}