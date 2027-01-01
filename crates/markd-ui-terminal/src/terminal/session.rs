//! 单个 PTY 会话：屏幕模型渲染、键盘输入与 PTY 读写。
//!
//! 一个 `Session` 就是一个独立的 shell（一个 PTY + 一块字符网格）。
//! 新设计里每个页签最多并排两个 Session，由上层 `Terminal` 负责组织页签、
//! 分屏比例、查找高亮与菜单动作。

use super::*;
use std::ffi::CStr;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthChar;

/// 终端配色（对齐参考网页的浅色设计，并为深色主题提供一套对应色）。
#[derive(Clone, Copy)]
pub struct TermPalette {
    pub bg: Color32,
    pub border: Color32,
    pub tab_active: Color32,
    pub tab_hover: Color32,
    pub ink: Color32,
    pub icon: Color32,
    pub icon_muted: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub arrow: Color32,
    pub cmd: Color32,
    pub gutter: Color32,
    pub gutter_error: Color32,
    pub pane_divider: Color32,
    pub divider_active: Color32,
    pub menu_bg: Color32,
    pub menu_border: Color32,
    pub menu_divider: Color32,
    pub menu_hover: Color32,
    pub menu_shortcut: Color32,
    pub rail_bg: Color32,
    pub rail_border: Color32,
    pub rail_title: Color32,
    pub tab_ink: Color32,
    pub tab_close: Color32,
    pub close_hover: Color32,
    pub hover_bg: Color32,
    pub menu_active: Color32,
    pub find_bg: Color32,
    pub find_border: Color32,
    pub find_placeholder: Color32,
    pub find_count: Color32,
    pub error: Color32,
    pub accent: Color32,
    pub split_icon_dim: Color32,
    pub split_icon_accent: Color32,
    pub editor_tab_bg: Color32,
    pub editor_tab_text: Color32,
    pub mark_bg: Color32,
    pub mark_current: Color32,
    pub mark_text: Color32,
    pub cursor: Color32,
    pub cursor_outline: Color32,
    pub toast_bg: Color32,
    pub toast_text: Color32,
    pub overlay: Color32,
    pub dialog_bg: Color32,
    pub dialog_border: Color32,
    pub input_bg: Color32,
    pub input_border: Color32,
    pub btn_secondary: Color32,
    pub btn_secondary_hover: Color32,
    pub btn_primary: Color32,
    pub btn_primary_hover: Color32,
    pub btn_text: Color32,
    pub mono: f32,
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

impl TermPalette {
    pub fn new(theme: &Theme) -> Self {
        if theme.kind.is_dark() {
            Self {
                bg: Color32::from_rgb(27, 29, 35),
                border: Color32::from_rgb(45, 48, 57),
                tab_active: Color32::from_rgb(38, 50, 74),
                tab_hover: Color32::from_rgb(35, 38, 49),
                ink: Color32::from_rgb(228, 231, 238),
                icon: Color32::from_rgb(170, 177, 191),
                icon_muted: Color32::from_rgb(124, 132, 148),
                text: Color32::from_rgb(127, 212, 216),
                dim: Color32::from_rgb(139, 149, 164),
                arrow: Color32::from_rgb(124, 196, 124),
                cmd: Color32::from_rgb(138, 208, 138),
                gutter: Color32::from_rgb(77, 143, 125),
                gutter_error: Color32::from_rgb(224, 122, 112),
                pane_divider: Color32::from_rgb(45, 48, 57),
                divider_active: Color32::from_rgb(86, 116, 180),
                menu_bg: Color32::from_rgb(36, 39, 48),
                menu_border: Color32::from_rgb(63, 68, 82),
                menu_divider: Color32::from_rgb(52, 56, 68),
                menu_hover: Color32::from_rgb(47, 66, 104),
                menu_shortcut: Color32::from_rgb(125, 132, 148),
                rail_bg: Color32::from_rgb(31, 34, 41),
                rail_border: Color32::from_rgb(43, 46, 55),
                rail_title: Color32::from_rgb(124, 132, 146),
                tab_ink: Color32::from_rgb(216, 220, 228),
                tab_close: Color32::from_rgb(148, 155, 168),
                close_hover: rgba(255, 255, 255, 18),
                hover_bg: Color32::from_rgb(42, 46, 57),
                menu_active: Color32::from_rgb(52, 58, 71),
                find_bg: Color32::from_rgb(36, 39, 48),
                find_border: Color32::from_rgb(58, 63, 76),
                find_placeholder: Color32::from_rgb(122, 129, 143),
                find_count: Color32::from_rgb(150, 157, 170),
                error: Color32::from_rgb(226, 112, 104),
                accent: Color32::from_rgb(79, 139, 245),
                split_icon_dim: Color32::from_rgb(137, 143, 154),
                split_icon_accent: Color32::from_rgb(99, 143, 240),
                editor_tab_bg: Color32::from_rgb(35, 38, 49),
                editor_tab_text: Color32::from_rgb(170, 177, 191),
                mark_bg: Color32::from_rgb(122, 100, 32),
                mark_current: Color32::from_rgb(197, 143, 28),
                mark_text: Color32::from_rgb(255, 248, 220),
                cursor: Color32::from_rgb(232, 236, 242),
                cursor_outline: Color32::from_rgb(232, 236, 242),
                toast_bg: rgba(12, 14, 18, 235),
                toast_text: Color32::from_rgb(255, 255, 255),
                overlay: rgba(0, 0, 0, 110),
                dialog_bg: Color32::from_rgb(35, 38, 47),
                dialog_border: Color32::from_rgb(58, 62, 74),
                input_bg: Color32::from_rgb(27, 29, 35),
                input_border: Color32::from_rgb(76, 82, 96),
                btn_secondary: Color32::from_rgb(52, 56, 68),
                btn_secondary_hover: Color32::from_rgb(62, 67, 81),
                btn_primary: Color32::from_rgb(47, 111, 237),
                btn_primary_hover: Color32::from_rgb(40, 100, 222),
                btn_text: Color32::from_rgb(255, 255, 255),
                mono: 12.0,
            }
        } else {
            Self {
                bg: Color32::from_rgb(250, 249, 251),
                border: Color32::from_rgb(228, 230, 235),
                tab_active: Color32::from_rgb(224, 231, 246),
                tab_hover: Color32::from_rgb(238, 240, 244),
                ink: Color32::from_rgb(27, 29, 34),
                icon: Color32::from_rgb(74, 80, 93),
                icon_muted: Color32::from_rgb(126, 132, 145),
                text: Color32::from_rgb(19, 97, 108),
                dim: Color32::from_rgb(123, 129, 140),
                arrow: Color32::from_rgb(37, 109, 37),
                cmd: Color32::from_rgb(46, 117, 48),
                gutter: Color32::from_rgb(132, 185, 166),
                gutter_error: Color32::from_rgb(208, 107, 98),
                pane_divider: Color32::from_rgb(221, 221, 224),
                divider_active: Color32::from_rgb(159, 180, 232),
                menu_bg: Color32::from_rgb(244, 245, 246),
                menu_border: Color32::from_rgb(185, 186, 188),
                menu_divider: Color32::from_rgb(217, 218, 218),
                menu_hover: Color32::from_rgb(216, 227, 248),
                menu_shortcut: Color32::from_rgb(157, 162, 171),
                rail_bg: Color32::from_rgb(248, 248, 250),
                rail_border: Color32::from_rgb(225, 227, 232),
                rail_title: Color32::from_rgb(138, 143, 154),
                tab_ink: Color32::from_rgb(38, 41, 47),
                tab_close: Color32::from_rgb(127, 132, 145),
                close_hover: rgba(38, 44, 58, 23),
                hover_bg: Color32::from_rgb(236, 238, 242),
                menu_active: Color32::from_rgb(213, 214, 217),
                find_bg: Color32::from_rgb(248, 248, 249),
                find_border: Color32::from_rgb(212, 214, 220),
                find_placeholder: Color32::from_rgb(150, 155, 165),
                find_count: Color32::from_rgb(124, 129, 140),
                error: Color32::from_rgb(181, 65, 57),
                accent: Color32::from_rgb(47, 111, 237),
                split_icon_dim: Color32::from_rgb(137, 142, 154),
                split_icon_accent: Color32::from_rgb(33, 78, 199),
                editor_tab_bg: Color32::from_rgb(238, 240, 244),
                editor_tab_text: Color32::from_rgb(91, 98, 112),
                mark_bg: Color32::from_rgb(255, 227, 138),
                mark_current: Color32::from_rgb(255, 176, 46),
                mark_text: Color32::from_rgb(26, 28, 32),
                cursor: Color32::from_rgb(0, 0, 0),
                cursor_outline: Color32::from_rgb(20, 22, 26),
                toast_bg: rgba(27, 31, 39, 235),
                toast_text: Color32::from_rgb(255, 255, 255),
                overlay: rgba(30, 35, 46, 38),
                dialog_bg: Color32::from_rgb(251, 251, 252),
                dialog_border: Color32::from_rgb(210, 212, 218),
                input_bg: Color32::from_rgb(255, 255, 255),
                input_border: Color32::from_rgb(199, 202, 210),
                btn_secondary: Color32::from_rgb(235, 237, 241),
                btn_secondary_hover: Color32::from_rgb(225, 228, 233),
                btn_primary: Color32::from_rgb(47, 111, 237),
                btn_primary_hover: Color32::from_rgb(40, 100, 222),
                btn_text: Color32::from_rgb(255, 255, 255),
                mono: 12.0,
            }
        }
    }
}

fn identity() -> &'static (String, String, PathBuf) {
    static ID: OnceLock<(String, String, PathBuf)> = OnceLock::new();
    ID.get_or_init(|| {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_else(|_| "user".to_string());
        let host = std::env::var("HOSTNAME")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(query_hostname)
            .unwrap_or_else(|| "macbook".to_string());
        (user, host, home)
    })
}

fn query_hostname() -> Option<String> {
    #[cfg(unix)]
    {
        // c_char 在不同平台不同（Linux aarch64 为 u8，x86_64 / macOS 为 i8），
        // 统一用字节缓冲再转换成 c_char 指针，避免按架构编译失败。
        let mut buf = [0u8; 256];
        let rc = unsafe {
            libc::gethostname(buf.as_mut_ptr().cast::<libc::c_char>(), buf.len())
        };
        if rc == 0 {
            // gethostname 不保证以 NUL 结尾，按第一个 NUL 截断。
            let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            let name = String::from_utf8_lossy(&buf[..len]).to_string();
            // 去掉 `.local` 之类后缀，保持标签简短。
            if let Some((head, _)) = name.split_once('.') {
                if !head.is_empty() {
                    return Some(head.to_string());
                }
            }
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    None
}

fn display_path(cwd: &std::path::Path, home: &std::path::Path) -> String {
    if cwd.as_os_str().is_empty() {
        return "~".to_string();
    }
    if cwd == home {
        return "~".to_string();
    }
    if let Ok(rest) = cwd.strip_prefix(home) {
        let rest = rest.to_string_lossy().replace('\\', "/");
        if rest.is_empty() {
            "~".to_string()
        } else {
            format!("~/{rest}")
        }
    } else {
        cwd.to_string_lossy().replace('\\', "/")
    }
}

/// 读取子进程当前工作目录。Linux 走 `/proc`，macOS 走 `proc_pidinfo`。
fn read_process_cwd(pid: u32) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        return std::fs::read_link(format!("/proc/{pid}/cwd")).ok();
    }
    #[cfg(target_os = "macos")]
    {
        let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as i32;
        let rc = unsafe {
            libc::proc_pidinfo(
                pid as i32,
                libc::PROC_PIDVNODEPATHINFO,
                0,
                &mut info as *mut _ as *mut libc::c_void,
                size,
            )
        };
        if rc <= 0 {
            return None;
        }
        let ptr = info.pvi_cdir.vip_path.as_ptr() as *const libc::c_char;
        if ptr.is_null() {
            return None;
        }
        let cstr = unsafe { CStr::from_ptr(ptr) };
        let path = cstr.to_string_lossy();
        if path.is_empty() {
            None
        } else {
            Some(PathBuf::from(path.as_ref()))
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = pid;
        None
    }
}

/// 一次查找命中（列区间为绝对行号内的列号）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BlockMark {
    /// 命令所在绝对行号。
    pub(super) start: usize,
    /// 结束绝对行号；`None` 表示该命令块仍在进行中。
    pub(super) end: Option<usize>,
}

/// 当前窗格里查找高亮信息。
pub(super) struct FindOverlay<'a> {
    pub(super) matches: &'a [FindMatch],
    pub(super) current: Option<usize>,
}

/// 会话向终端上层回报的动作（输入拦截 / 点击切换焦点）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SessionAction {
    None,
    Activate,
    OpenFind,
    CloseFind,
    Clear,
    ToggleMaximize,
    FindStep(i32),
}

pub(super) struct Session {
    /// 稳定唯一 id：既做 egui widget id（焦点），也做页签/窗格的标识。
    pub(super) id: u64,
    cwd: PathBuf,
    home: PathBuf,
    user: String,
    host: String,
    pub(super) shell: ShellKind,
    pub(super) screen: Screen,
    parser: vte::Parser,
    rx: Option<Receiver<TermEvent>>,
    pub(super) master: Option<Box<dyn MasterPty + Send>>,
    writer: Option<Box<dyn Write + Send>>,
    child: Option<Box<dyn Child + Send + Sync>>,
    pid: Option<u32>,
    size: (u16, u16),
    pub(super) exited: bool,
    pub(super) error: Option<String>,
    pub(super) focus_req: bool,
    pub(super) focused: bool,
    body_id: egui::Id,
    /// 测试用：覆盖启动的 shell。正常运行时为 None。
    shell_override: Option<String>,
    /// 当前输出代次：数据到达时递增，供上层判断是否需要重算查找命中。
    pub(super) output_seq: u64,
    /// 是否自动贴底；查找跳转时临时关闭，用户输入回车后恢复。
    pub(super) follow_bottom: bool,
    /// 下一次渲染后滚动到指定绝对行号（查找跳转用）。
    pub(super) scroll_to_line: Option<usize>,
    /// 命令块标记（左侧青绿竖条）。
    blocks: Vec<BlockMark>,
    open_block: Option<usize>,
    last_cwd_check: Instant,
}

impl Session {
    pub(super) fn new(id: u64, cwd: PathBuf, shell: ShellKind) -> Self {
        let (user, host, home) = identity().clone();
        Self {
            id,
            cwd,
            home,
            user,
            host,
            shell,
            screen: Screen::new(24, 80),
            parser: vte::Parser::new(),
            rx: None,
            master: None,
            writer: None,
            child: None,
            pid: None,
            size: (24, 80),
            exited: false,
            error: None,
            focus_req: false,
            focused: false,
            body_id: egui::Id::unique(("markd_terminal_body", id)),
            shell_override: None,
            output_seq: 0,
            follow_bottom: true,
            scroll_to_line: None,
            blocks: Vec::new(),
            open_block: None,
            last_cwd_check: Instant::now() - Duration::from_secs(2),
        }
    }

    /// 仅供测试：指定启动的 shell（如 `/bin/sh` 跳过用户 rc）。
    #[cfg(test)]
    pub(super) fn set_shell_override(&mut self, shell: &str) {
        self.shell_override = Some(shell.to_string());
    }

    pub(super) fn cwd(&self) -> &std::path::Path {
        &self.cwd
    }

    /// 标签默认标题：`user@host:cwd`（家目录显示为 `~`）。
    pub(super) fn default_title(&self) -> String {
        format!(
            "{}@{}:{}",
            self.user,
            self.host,
            display_path(&self.cwd, &self.home)
        )
    }

    /// shell 启动后自己维护工作目录，只在启动前接受外部 cwd。
    pub(super) fn set_cwd(&mut self, path: PathBuf) {
        if self.master.is_none() {
            self.cwd = path;
        }
    }

    pub(super) fn write_bytes(&mut self, data: &[u8]) {
        if let Some(w) = self.writer.as_mut() {
            let _ = w.write_all(data);
            let _ = w.flush();
        }
    }

    pub(super) fn has_focus(&self) -> bool {
        self.focused
    }

    /// 主动让出键盘焦点（点回编辑区时调用）。
    pub(super) fn blur(&mut self, ctx: &egui::Context) {
        ctx.memory_mut(|m| m.surrender_focus(self.body_id));
        self.focused = false;
    }

    fn kill_child(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
        }
        self.writer = None;
        self.master = None;
        self.rx = None;
        self.pid = None;
    }

    /// 切换 Shell：结束当前进程并在同一窗格里启动新的 shell（保留当前目录）。
    pub(super) fn restart_with_shell(&mut self, shell: ShellKind, ctx: &egui::Context) {
        if self.shell == shell && self.master.is_some() && !self.exited {
            // 相同 Shell 也重新启动，保证「选择 Shell」动作有明确效果。
        }
        self.refresh_cwd_now();
        self.kill_child();
        self.shell = shell;
        let rows = self.size.0.max(1) as usize;
        let cols = self.size.1.max(1) as usize;
        self.screen = Screen::new(rows, cols);
        self.parser = vte::Parser::new();
        self.exited = false;
        self.error = None;
        self.blocks.clear();
        self.open_block = None;
        self.follow_bottom = true;
        self.scroll_to_line = None;
        self.output_seq += 1;
        self.focus_req = true;
        self.start(ctx);
    }

    pub(super) fn start(&mut self, ctx: &egui::Context) {
        if self.shell_override.is_none() && self.master.is_some() {
            return;
        }
        let (rows, cols) = self.size;
        let system = native_pty_system();
        let PtyPair { slave, master } = match system.openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        }) {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(format!("无法创建 PTY: {e}"));
                return;
            }
        };

        let mut cmd = if let Some(over) = &self.shell_override {
            CommandBuilder::new(over)
        } else if cfg!(windows) {
            CommandBuilder::new_default_prog()
        } else {
            CommandBuilder::new(self.shell.program())
        };
        cmd.cwd(&self.cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        // 从 Dock/Finder 启动的 GUI 进程没有 LANG，shell 会落到 C locale。
        #[cfg(not(windows))]
        if std::env::var_os("LANG").is_none() {
            cmd.env("LANG", "en_US.UTF-8");
        }

        let child = match slave.spawn_command(cmd) {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(format!("无法启动 shell: {e}"));
                return;
            }
        };
        self.pid = child.process_id();
        drop(slave);

        let reader = match master.try_clone_reader() {
            Ok(r) => r,
            Err(e) => {
                self.error = Some(format!("无法读取 PTY: {e}"));
                return;
            }
        };
        let writer = master.take_writer().ok();

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.master = Some(master);
        self.writer = writer;
        self.child = Some(child);

        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let mut reader = reader;
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send(TermEvent::Data(buf[..n].to_vec())).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                }
            }
            let _ = tx.send(TermEvent::Exited);
            ctx.request_repaint();
        });
    }

    fn ensure_started(&mut self, ctx: &egui::Context) {
        if self.master.is_none() && !self.exited && self.error.is_none() {
            self.start(ctx);
        }
    }

    fn refresh_cwd_now(&mut self) {
        if let Some(pid) = self.pid {
            if let Some(cwd) = read_process_cwd(pid) {
                if cwd != self.cwd {
                    self.cwd = cwd;
                }
            }
        }
        self.last_cwd_check = Instant::now();
    }

    /// 每帧把后台线程收到的字节喂给 vte 解析器。
    pub(super) fn poll(&mut self) {
        let mut events = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
        for ev in events {
            match ev {
                TermEvent::Data(bytes) => {
                    self.parser.advance(&mut self.screen, &bytes);
                    self.output_seq = self.output_seq.wrapping_add(1);
                    let replies = std::mem::take(&mut self.screen.replies);
                    for reply in replies {
                        self.write_bytes(&reply);
                    }
                }
                TermEvent::Exited => {
                    self.exited = true;
                    self.rx = None;
                    self.output_seq = self.output_seq.wrapping_add(1);
                }
            }
        }
        if self.pid.is_some() && self.last_cwd_check.elapsed() >= Duration::from_millis(500) {
            self.refresh_cwd_now();
        }
    }

    fn resize_pty(&mut self, rows: u16, cols: u16) {
        if self.size == (rows, cols) {
            return;
        }
        self.size = (rows, cols);
        self.screen.resize(rows as usize, cols as usize);
        if let Some(master) = &self.master {
            let _ = master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    pub(super) fn plain_text(&self) -> String {
        let mut s = String::new();
        for row in self.screen.scrollback.iter().chain(self.screen.grid.iter()) {
            let line: String = row.iter().filter(|c| c.ch != '\0').map(|c| c.ch).collect();
            s.push_str(line.trim_end());
            s.push('\n');
        }
        s
    }

    /// 在历史 + 当前网格里查找 `query`（忽略 ASCII 大小写），返回绝对行号与列区间。
    pub(super) fn find_matches(&self, query: &str) -> Vec<FindMatch> {
        let q: Vec<char> = query
            .chars()
            .map(|c| c.to_lowercase().next().unwrap_or(c))
            .collect();
        if q.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let sb = self.screen.scrollback.len();
        let base_id = self.screen.scroll_total.saturating_sub(sb);
        for (idx, row) in self
            .screen
            .scrollback
            .iter()
            .chain(self.screen.grid.iter())
            .enumerate()
        {
            let mut chars: Vec<(char, usize, usize)> = Vec::new();
            let mut col = 0usize;
            while col < row.len() {
                let cell = &row[col];
                if cell.ch == '\0' {
                    col += 1;
                    continue;
                }
                let wide = col + 1 < row.len() && row[col + 1].ch == '\0';
                let width = if cell.ch.width().unwrap_or(1) == 2 || wide {
                    2
                } else {
                    1
                };
                chars.push((cell.ch.to_lowercase().next().unwrap_or(cell.ch), col, width));
                col += width;
            }
            while chars.last().is_some_and(|(c, _, _)| *c == ' ') {
                chars.pop();
            }
            if chars.len() < q.len() {
                continue;
            }
            let mut i = 0usize;
            while i + q.len() <= chars.len() {
                if chars[i..i + q.len()]
                    .iter()
                    .zip(q.iter())
                    .all(|(a, b)| a.0 == *b)
                {
                    let start_col = chars[i].1;
                    let last = chars[i + q.len() - 1];
                    let end_col = last.1 + last.2;
                    out.push(FindMatch {
                        line: base_id + idx,
                        start_col,
                        end_col,
                    });
                    i += q.len();
                } else {
                    i += 1;
                }
            }
        }
        out
    }

    /// 清空终端（Cmd/Ctrl+K）：清掉滚动历史与网格，并请 shell 重绘提示符。
    pub(super) fn clear_terminal(&mut self) {
        self.screen.clear_for_user();
        self.blocks.clear();
        self.open_block = None;
        self.follow_bottom = true;
        self.scroll_to_line = None;
        self.output_seq = self.output_seq.wrapping_add(1);
        self.write_bytes(b"\x0c");
    }

    fn begin_command_block(&mut self) {
        if self.screen.alt.is_some() {
            return;
        }
        let line = self.screen.scroll_total + self.screen.cur_r;
        if let Some(idx) = self.open_block.take() {
            if let Some(block) = self.blocks.get_mut(idx) {
                block.end = Some(line.saturating_sub(1).max(block.start));
            }
        }
        self.blocks.push(BlockMark {
            start: line,
            end: None,
        });
        self.open_block = Some(self.blocks.len() - 1);
        if self.blocks.len() > 240 {
            let drop = self.blocks.len() - 240;
            self.blocks.drain(..drop);
            self.open_block = self.open_block.and_then(|i| i.checked_sub(drop));
        }
    }

    fn cell_colors(&self, cell: &Cell, colors: &TermPalette) -> (Color32, Color32) {
        let (mut fg, bg) = if cell.inverse {
            (cell.bg.unwrap_or(colors.bg), cell.fg.unwrap_or(colors.text))
        } else {
            (
                cell.fg.unwrap_or(colors.text),
                cell.bg.unwrap_or(Color32::TRANSPARENT),
            )
        };
        if cell.bold {
            fg = Color32::from_rgb(
                fg.r().saturating_add(24),
                fg.g().saturating_add(24),
                fg.b().saturating_add(24),
            );
        }
        (fg, bg)
    }

    /// 在当前 Ui 里绘制这个会话。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ui(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        colors: &TermPalette,
        active: bool,
        input_allowed: bool,
        find_open: bool,
        overlay: Option<FindOverlay<'_>>,
    ) -> SessionAction {
        ui.style_mut().interaction.selectable_labels = false;
        self.ensure_started(ctx);

        let area = ui.available_rect_before_wrap();
        // 参考网页终端用 JetBrains Mono Bold；项目里有 markd-code-bold 具名字族就用它，
        // 独立渲染/测试环境没有注册该字族时回退默认等宽。
        let bold_family = FontFamily::Name("markd-code-bold".into());
        let mono_family = if ctx.fonts_mut(|f| f.families().contains(&bold_family)) {
            bold_family
        } else {
            FontFamily::Monospace
        };
        let font_id = FontId::new(colors.mono, mono_family);
        let (cw, _) = ctx.fonts_mut(|f| {
            let cw = f.glyph_width(&font_id, 'M');
            (cw.max(1.0), f.row_height(&font_id))
        });
        let row_h = 18.0_f32;
        let pad_left = 14.0_f32;
        let pad_right = 10.0_f32;
        let pad_top = 3.0_f32;
        let pad_bottom = 8.0_f32;
        let cols = ((area.width() - pad_left - pad_right) / cw)
            .floor()
            .max(16.0) as u16;
        let rows = ((area.height() - pad_top - pad_bottom) / row_h)
            .floor()
            .max(4.0) as u16;
        self.resize_pty(rows, cols);

        let sb = self.screen.scrollback.len();
        let total = sb + self.screen.grid.len();
        let base_id = self.screen.scroll_total.saturating_sub(sb);
        let total_h = total as f32 * row_h + pad_top + pad_bottom;
        let content_h = total_h.max(area.height());
        let content_w = area.width().max(cols as f32 * cw + pad_left + pad_right);
        let mut action = SessionAction::None;
        let mut clear_scroll_to = false;

        let scroll = ScrollArea::vertical()
            .id_salt(("terminal_output", self.id))
            .auto_shrink([false, false])
            .stick_to_bottom(self.follow_bottom && self.scroll_to_line.is_none())
            .show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(content_w, content_h), Sense::hover());
                let response = ui.interact(rect, self.body_id, Sense::click() | Sense::FOCUSABLE);
                let origin = pos2(rect.min.x + pad_left, rect.min.y + pad_top);
                let clip = ui.clip_rect();
                let painter = ui.painter().with_clip_rect(clip.intersect(rect));

                let first =
                    (((clip.top() - origin.y) / row_h).floor().max(0.0) as usize).min(total);
                let last =
                    (((clip.bottom() - origin.y) / row_h).ceil().max(0.0) as usize).min(total);

                let row_at = |li: usize| -> &Vec<Cell> {
                    if li < sb {
                        &self.screen.scrollback[li]
                    } else {
                        &self.screen.grid[li - sb]
                    }
                };

                // 命令块左侧竖条：先画在文字底下。
                for block in &self.blocks {
                    let end = match block.end {
                        Some(e) => e,
                        None => {
                            let cur_line = self.screen.scroll_total + self.screen.cur_r;
                            cur_line.saturating_sub(1).max(block.start)
                        }
                    };
                    if end < block.start {
                        continue;
                    }
                    let visible_start = block.start.max(base_id);
                    let visible_end = end.min(base_id + total.saturating_sub(1));
                    if visible_start > visible_end {
                        continue;
                    }
                    let li0 = visible_start - base_id;
                    let li1 = visible_end - base_id;
                    let top = origin.y + li0 as f32 * row_h - 1.0;
                    let height = (li1 - li0 + 1) as f32 * row_h - 4.0;
                    let bar = egui::Rect::from_min_size(
                        pos2(origin.x - 9.0, top),
                        vec2(3.0, height.max(2.0)),
                    );
                    painter.rect_filled(bar, 1.5, colors.gutter);
                }

                // 查找命中背景：按行预先筛出该行区间。
                let line_matches: Vec<&FindMatch> = match &overlay {
                    Some(ov) if active => ov.matches.iter().collect(),
                    _ => Vec::new(),
                };
                let current_match = overlay.as_ref().and_then(|ov| ov.current);

                for li in first..last {
                    let row = row_at(li);
                    let line_id = base_id + li;
                    let y = origin.y + li as f32 * row_h;

                    let matches_on_line: Vec<(usize, &FindMatch)> = line_matches
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| m.line == line_id)
                        .map(|(i, m)| (i, *m))
                        .collect();
                    for (mi, m) in &matches_on_line {
                        let is_current = current_match == Some(*mi);
                        let x0 = origin.x + m.start_col as f32 * cw;
                        let x1 = origin.x + m.end_col as f32 * cw;
                        let r =
                            egui::Rect::from_min_max(pos2(x0, y), pos2(x1.max(x0 + cw), y + row_h));
                        painter.rect_filled(
                            r,
                            1.0,
                            if is_current {
                                colors.mark_current
                            } else {
                                colors.mark_bg
                            },
                        );
                    }

                    let hl_for_col = |col: usize| -> Option<bool> {
                        matches_on_line
                            .iter()
                            .find(|(_, m)| col >= m.start_col && col < m.end_col)
                            .map(|(mi, _)| current_match == Some(*mi))
                    };

                    let mut ci = 0usize;
                    while ci < row.len() {
                        let cell = &row[ci];
                        let hl = hl_for_col(ci);
                        let (fg, mut bg) = self.cell_colors(cell, colors);
                        let fg = if hl.is_some() { colors.mark_text } else { fg };
                        if let Some(is_cur) = hl {
                            bg = if is_cur {
                                colors.mark_current
                            } else {
                                colors.mark_bg
                            };
                        }
                        let x = origin.x + ci as f32 * cw;
                        if cell.ch == '\0' {
                            ci += 1;
                            continue;
                        }
                        let wide = ci + 1 < row.len() && row[ci + 1].ch == '\0';
                        if wide || !cell.ch.is_ascii() {
                            let w = if wide { 2 } else { 1 };
                            if bg != Color32::TRANSPARENT {
                                painter.rect_filled(
                                    egui::Rect::from_min_size(
                                        pos2(x, y),
                                        vec2(w as f32 * cw, row_h),
                                    ),
                                    0.0,
                                    bg,
                                );
                            }
                            if cell.ch != ' ' {
                                painter.text(
                                    pos2(x, y),
                                    egui::Align2::LEFT_TOP,
                                    cell.ch.to_string(),
                                    font_id.clone(),
                                    fg,
                                );
                            }
                            ci += w;
                        } else {
                            let start = ci;
                            let mut text = String::new();
                            let mut run_bg = bg;
                            while ci < row.len() {
                                let c2 = &row[ci];
                                if c2.ch == '\0' || !c2.ch.is_ascii() {
                                    break;
                                }
                                let hl2 = hl_for_col(ci);
                                let (fg2, mut bg2) = self.cell_colors(c2, colors);
                                let fg2 = if hl2.is_some() { colors.mark_text } else { fg2 };
                                if let Some(is_cur) = hl2 {
                                    bg2 = if is_cur {
                                        colors.mark_current
                                    } else {
                                        colors.mark_bg
                                    };
                                }
                                if fg2 != fg || bg2 != run_bg {
                                    break;
                                }
                                run_bg = bg2;
                                text.push(c2.ch);
                                ci += 1;
                            }
                            let sx = origin.x + start as f32 * cw;
                            if run_bg != Color32::TRANSPARENT {
                                painter.rect_filled(
                                    egui::Rect::from_min_size(
                                        pos2(sx, y),
                                        vec2((ci - start) as f32 * cw, row_h),
                                    ),
                                    0.0,
                                    run_bg,
                                );
                            }
                            painter.text(
                                pos2(sx, y),
                                egui::Align2::LEFT_TOP,
                                text,
                                font_id.clone(),
                                fg,
                            );
                        }
                    }
                }

                // 光标：活动窗格实心，非活动窗格空心。
                let cursor_li = sb + self.screen.cur_r;
                let show_cursor =
                    self.screen.cursor_visible && cursor_li >= first && cursor_li < last;
                if show_cursor {
                    let x = origin.x + self.screen.cur_c as f32 * cw;
                    let y = origin.y + cursor_li as f32 * row_h;
                    let crect = egui::Rect::from_min_size(pos2(x, y), vec2(cw, 15.0));
                    let solid = active;
                    if solid {
                        painter.rect_filled(crect, 0.0, colors.cursor);
                        let row = row_at(cursor_li);
                        if let Some(cell) = row.get(self.screen.cur_c) {
                            let (gx, ch) = if cell.ch == '\0' && self.screen.cur_c > 0 {
                                (x - cw, row[self.screen.cur_c - 1].ch)
                            } else {
                                (x, cell.ch)
                            };
                            if ch != ' ' && ch != '\0' {
                                painter.with_clip_rect(crect.intersect(clip)).text(
                                    pos2(gx, y),
                                    egui::Align2::LEFT_TOP,
                                    ch.to_string(),
                                    font_id.clone(),
                                    colors.bg,
                                );
                            }
                        }
                    } else {
                        painter.rect_stroke(
                            crect,
                            0.0,
                            egui::Stroke::new(1.0, colors.cursor_outline),
                            egui::StrokeKind::Inside,
                        );
                    }
                }

                // 查找跳转：把目标行滚到视野中间。
                if let Some(line_id) = self.scroll_to_line {
                    if line_id >= base_id && line_id < base_id + total {
                        let li = line_id - base_id;
                        let target = egui::Rect::from_min_size(
                            pos2(rect.min.x, origin.y + li as f32 * row_h),
                            vec2(rect.width(), row_h),
                        );
                        ui.scroll_to_rect(target, Some(egui::Align::Center));
                    }
                    clear_scroll_to = true;
                }

                if response.clicked() {
                    if input_allowed {
                        response.request_focus();
                    }
                    action = SessionAction::Activate;
                }
                if input_allowed && self.focus_req {
                    response.request_focus();
                    self.focus_req = false;
                }
                self.focused = ui.memory(|m| m.has_focus(self.body_id));
                if self.focused && input_allowed {
                    let events: Vec<egui::Event> = ui.input(|i| i.events.clone());
                    // 先扫一遍应用级快捷键：命中后整帧不再把按键文本写给 PTY。
                    let mut shortcut: Option<SessionAction> = None;
                    for ev in &events {
                        if let egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } = ev
                        {
                            let cmd = modifiers.command && !modifiers.alt;
                            if cmd && !modifiers.shift && *key == egui::Key::K {
                                shortcut = Some(SessionAction::Clear);
                                break;
                            }
                            if cmd && !modifiers.shift && *key == egui::Key::F {
                                shortcut = Some(SessionAction::OpenFind);
                                break;
                            }
                            if cmd && modifiers.shift && *key == egui::Key::Quote {
                                shortcut = Some(SessionAction::ToggleMaximize);
                                break;
                            }
                            if *key == egui::Key::F3 {
                                shortcut = Some(SessionAction::FindStep(if modifiers.shift {
                                    -1
                                } else {
                                    1
                                }));
                                break;
                            }
                            if find_open && *key == egui::Key::Escape {
                                shortcut = Some(SessionAction::CloseFind);
                                break;
                            }
                        }
                    }
                    if let Some(act) = shortcut {
                        action = act;
                    } else {
                        let mut out: Vec<u8> = Vec::new();
                        for ev in events {
                            match ev {
                                egui::Event::Text(s) => {
                                    if !s.is_empty() {
                                        out.extend_from_slice(s.as_bytes());
                                    }
                                }
                                egui::Event::Paste(s) => {
                                    let s = s.replace("\r\n", "\n").replace('\r', "\n");
                                    let s = if self.screen.bracketed_paste {
                                        format!("\x1b[200~{s}\x1b[201~")
                                    } else {
                                        s
                                    };
                                    out.extend_from_slice(s.as_bytes());
                                }
                                egui::Event::Key {
                                    key,
                                    pressed: true,
                                    modifiers,
                                    ..
                                } => {
                                    if modifiers.command && !modifiers.ctrl && key == egui::Key::C {
                                        ctx.copy_text(self.plain_text());
                                        continue;
                                    }
                                    if key == egui::Key::Enter
                                        && !modifiers.ctrl
                                        && !modifiers.command
                                    {
                                        self.begin_command_block();
                                        self.follow_bottom = true;
                                        self.scroll_to_line = None;
                                    }
                                    if let Some(bytes) =
                                        key_bytes(key, modifiers, self.screen.app_cursor)
                                    {
                                        out.extend_from_slice(&bytes);
                                    }
                                }
                                _ => {}
                            }
                        }
                        if !out.is_empty() {
                            self.write_bytes(&out);
                        }
                    }
                }
            });
        if clear_scroll_to {
            self.scroll_to_line = None;
        }
        let _ = scroll;
        // 点击不过滤状态：即使被键盘动作覆盖，也把焦点激活交回上层。
        action
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.kill_child();
    }
}
