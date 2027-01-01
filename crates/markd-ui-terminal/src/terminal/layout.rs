//! 终端状态模型：页签、停靠位置、查找与菜单状态。
//!
//! 旧版的多层分屏树 / 窗格内页签已移除，页面参照新设计收敛为：
//! - 顶层页签 `Vec<Tab>`，每个页签最多左右两个窗格；
//! - 全局 Shell 选择、停靠位置（底部 / 右侧）、标签位置（顶部 / 右侧）；
//! - 查找状态、重命名弹窗状态、菜单状态与轻提示。

use super::Session;
use std::path::PathBuf;

/// 终端面板的停靠位置。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dock {
    Bottom,
    Right,
}

/// 终端标签栏的位置。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabsPos {
    Top,
    Right,
}

/// 菜单里可选的 Shell。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShellKind {
    Zsh,
    Bash,
    Sh,
}

impl ShellKind {
    pub const ALL: [ShellKind; 3] = [ShellKind::Zsh, ShellKind::Bash, ShellKind::Sh];

    pub fn label(self) -> &'static str {
        match self {
            ShellKind::Zsh => "zsh",
            ShellKind::Bash => "bash",
            ShellKind::Sh => "sh",
        }
    }

    pub fn path(self) -> &'static str {
        match self {
            ShellKind::Zsh => "/bin/zsh",
            ShellKind::Bash => "/bin/bash",
            ShellKind::Sh => "/bin/sh",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "zsh" => Some(ShellKind::Zsh),
            "bash" => Some(ShellKind::Bash),
            "sh" => Some(ShellKind::Sh),
            _ => None,
        }
    }

    /// 平台默认 Shell：优先跟随 `$SHELL`，否则在 macOS / Linux 上回落 zsh / bash。
    pub fn default_shell() -> Self {
        if let Ok(shell) = std::env::var("SHELL") {
            if let Some(name) = std::path::Path::new(&shell)
                .file_name()
                .and_then(|s| s.to_str())
            {
                if let Some(kind) = Self::from_name(name) {
                    return kind;
                }
            }
        }
        if cfg!(windows) {
            ShellKind::Bash
        } else if std::path::Path::new("/bin/zsh").exists() {
            ShellKind::Zsh
        } else {
            ShellKind::Bash
        }
    }

    /// 实际要启动的程序路径。macOS / Linux 优先用绝对 `/bin/<shell>`，不存在再交给 PATH。
    pub fn program(self) -> String {
        let fixed = self.path();
        if std::path::Path::new(fixed).exists() {
            fixed.to_string()
        } else {
            self.label().to_string()
        }
    }
}

/// 页签：最多左右两个窗格。单窗格时 `panes.len() == 1`。
pub(super) struct Tab {
    pub(super) id: u64,
    pub(super) custom_name: Option<String>,
    pub(super) panes: Vec<Session>,
    pub(super) active_pane: usize,
    /// 左右分屏时左窗格占的比例。
    pub(super) split_ratio: f32,
}

impl Tab {
    pub(super) fn new(id: u64, cwd: PathBuf, shell: ShellKind, session_id: u64) -> Self {
        Self {
            id,
            custom_name: None,
            panes: vec![Session::new(session_id, cwd, shell)],
            active_pane: 0,
            split_ratio: 0.5,
        }
    }

    pub(super) fn active_session(&self) -> &Session {
        self.panes
            .get(self.active_pane)
            .or_else(|| self.panes.first())
            .expect("页签至少有一个窗格")
    }
}

/// 一次查找命中：绝对行号 + 列区间（`end_col` 为开区间，包含宽字符占用的第二列）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FindMatch {
    pub(super) line: usize,
    pub(super) start_col: usize,
    pub(super) end_col: usize,
}

/// 终端内查找状态。
#[derive(Default)]
pub(super) struct FindState {
    pub(super) open: bool,
    pub(super) query: String,
    pub(super) matches: Vec<FindMatch>,
    /// 当前选中的命中序号，`matches` 为空时为 0。
    pub(super) index: usize,
    pub(super) focus_req: bool,
    pub(super) dirty: bool,
    /// 输入查询后是否已经把当前命中滚到视野里。
    pub(super) scroll_req: bool,
}

/// 右上角弹出菜单状态。
#[derive(Default)]
pub(super) struct MenuState {
    pub(super) open: bool,
    pub(super) submenu_open: bool,
}

/// 重命名标签页弹窗状态。
pub(super) struct RenameState {
    pub(super) tab_index: usize,
    pub(super) text: String,
    pub(super) focus_req: bool,
}

/// 底部居中轻提示。
pub(super) struct Toast {
    pub(super) text: String,
    pub(super) until: f64,
}
