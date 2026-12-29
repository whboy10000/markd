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

    /// 把 Markdown 写入当前编辑器文档；所有写入都应进入文档撤销栈。
    /// 未保存的新文档必须返回可读错误提示，由面板提示用户先保存。
    fn write_markdown(&mut self, _target: WriteTarget, _content: &str) -> Result<(), String> {
        Err("当前宿主不支持写入编辑器".to_string())
    }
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