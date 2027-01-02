//! Author: aurelianus <aurelianus@126.com>

//! 集成终端：基于 PTY 的交互式 shell。
//!
//! 界面按参考设计重构为「终端面板」：
//! - 顶部页签栏（或右侧竖向标签栏）+ 右上角工具条（拆分 / 最大化 / 更多菜单 / 收起）；
//! - 每页签最多左右两个窗格，中间分隔条可拖动、双击均分；
//! - 更多菜单：选择 Shell、停靠到底部/右侧、标签在顶部/右侧、最大化/还原、
//!   移到编辑区/移回工具窗口、重命名、清除终端、查找；
//! - 终端内查找（高亮命中 / 计数 / 上一下一个 / 滚到当前命中）、重命名弹窗、
//!   底部轻提示、命令块左侧竖条、可折叠面板。
//!
//! 子模块分工：
//! - `screen` 维护字符网格与 ANSI 解析；
//! - `session` 是一个独立 shell（一个 PTY + 一块网格）的渲染与输入；
//! - `layout` 是页签 / 停靠 / 查找 / 菜单等状态模型；
//! - `keys` 把按键映射成写入 PTY 的字节序列；
//! - `paint` 是自绘图标与小部件；
//! - 本文件里的 `Terminal` 是管理器：持有所有页签、面板布局与各种浮层。

use crate::theme::Theme;
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Key, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, pos2, vec2,
};
use portable_pty::{Child, CommandBuilder, MasterPty, PtyPair, PtySize, native_pty_system};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

mod agent_terminal;
mod keys;
mod layout;
mod paint;
mod screen;
mod session;
#[cfg(test)]
mod tests;

pub use self::agent_terminal::{AgentCommandStatus, AgentShellRecord, AgentTerminal};
use self::keys::*;
use self::layout::*;
use self::paint::*;
use self::screen::*;
pub use self::session::TermPalette;
use self::session::*;

const MAX_SCROLLBACK: usize = 400;
const TOPBAR_H: f32 = 35.0;
const RAIL_W: f32 = 190.0;

/// 页签栏位置需要的状态快照（在绘制页签前采集，避免和交互借用冲突）。
struct TabVis {
    id: u64,
    index: usize,
    label: String,
    split: bool,
    editor_icon: bool,
    active: bool,
    left: f32,
    width: f32,
    pad_l: f32,
    pad_r: f32,
    gap: f32,
    icon_w: f32,
}

#[derive(Clone, Copy)]
enum TabAction {
    None,
    Activate(usize),
    Close(usize),
    Rename(usize),
    Add,
}

#[derive(Clone, Copy, Debug)]
enum MenuChoice {
    ShellRow,
    DockBottom,
    DockRight,
    TabsTop,
    TabsRight,
    Maximize,
    ToEditor,
    Rename,
    Clear,
    Find,
    Shell(ShellKind),
}

#[derive(Clone)]
struct MenuRow {
    act: MenuChoice,
    rect: Rect,
    label: String,
    shortcut: Option<String>,
    check: Option<bool>,
    height: f32,
}

/// 终端管理器：面板开关、所有页签 / 会话、停靠方式与浮层。
pub struct Terminal {
    pub open: bool,
    pub collapsed: bool,
    pub maximized: bool,
    pub in_editor: bool,
    pub height: f32,
    pub width: f32,
    dock: Dock,
    tabs_pos: TabsPos,
    tabs: Vec<Tab>,
    active_tab: usize,
    next_tab_id: u64,
    next_session_id: u64,
    shell: ShellKind,
    cwd: PathBuf,
    focus_req: bool,
    find: FindState,
    find_sig: Option<(u64, usize, u64, String)>,
    menu: MenuState,
    rename: Option<RenameState>,
    toast: Option<Toast>,
    /// P2-C 只读 Agent 终端（展示 ACP Shell 工具事件）。
    agent: AgentTerminal,
    /// 顶栏当前是否切到 Agent 终端视图（false = 我的终端）。
    show_agent: bool,
}

impl Terminal {
    pub fn new(cwd: PathBuf) -> Self {
        let shell = ShellKind::default_shell();
        let first = Tab::new(1, cwd.clone(), shell, 0);
        Self {
            open: false,
            collapsed: false,
            maximized: false,
            in_editor: false,
            height: 260.0,
            width: 860.0,
            dock: Dock::Bottom,
            tabs_pos: TabsPos::Top,
            tabs: vec![first],
            active_tab: 0,
            next_tab_id: 2,
            next_session_id: 1,
            shell,
            cwd,
            focus_req: false,
            find: FindState::default(),
            find_sig: None,
            menu: MenuState::default(),
            rename: None,
            toast: None,
            agent: AgentTerminal::new(),
            show_agent: false,
        }
    }

    pub fn toggle(&mut self) {
        if !self.open {
            self.open = true;
            self.collapsed = false;
            self.focus_active();
        } else if self.collapsed {
            self.collapsed = false;
            self.focus_active();
        } else {
            self.open = false;
            self.collapsed = false;
            self.menu.open = false;
            self.menu.submenu_open = false;
            self.find.open = false;
            self.rename = None;
            self.focus_req = false;
            for tab in &mut self.tabs {
                for s in &mut tab.panes {
                    s.focused = false;
                }
            }
        }
    }

    /// 当前面板是否占满主编辑区（最大化 / 移到编辑区）。
    pub fn fills_editor(&self) -> bool {
        self.open && (self.maximized || self.in_editor)
    }

    /// 当前面板是否停靠在右侧（且没有被最大化/编辑区模式接管）。
    pub fn is_right_docked(&self) -> bool {
        self.open && !self.fills_editor() && matches!(self.dock, Dock::Right)
    }

    /// 只读 Agent 终端模型（主应用把 ACP Shell 事件写入这里）。
    pub fn agent_terminal_mut(&mut self) -> &mut AgentTerminal {
        &mut self.agent
    }

    pub fn agent_terminal(&self) -> &AgentTerminal {
        &self.agent
    }

    /// 切换到/离开只读 Agent 终端视图（只影响展示，不影响用户自己的 PTY 会话）。
    pub fn show_agent_terminal(&mut self, on: bool) {
        self.show_agent = on;
        if on {
            self.open = true;
            self.collapsed = false;
            self.agent.mark_seen();
            self.focus_req = false;
        }
    }

    fn focus_active(&mut self) {
        if self.show_agent {
            self.focus_req = false;
            return;
        }
        self.focus_req = true;
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            let idx = tab.active_pane.min(tab.panes.len().saturating_sub(1));
            for (i, s) in tab.panes.iter_mut().enumerate() {
                s.focus_req = i == idx;
            }
        }
    }

    /// shell 启动后自己维护工作目录，只在新建会话时接受外部 cwd。
    pub fn set_cwd(&mut self, path: PathBuf) {
        self.cwd = path.clone();
        for tab in &mut self.tabs {
            for s in &mut tab.panes {
                s.set_cwd(path.clone());
            }
        }
    }

    pub fn has_focus(&self) -> bool {
        if !self.open || self.collapsed {
            return false;
        }
        if self.show_agent {
            return false;
        }
        if self.find.open || self.rename.is_some() || self.menu.open {
            return true;
        }
        self.tabs
            .iter()
            .any(|tab| tab.panes.iter().any(|s| s.has_focus()))
    }

    /// 主动让出键盘焦点（点回编辑区时调用）。
    pub fn blur(&mut self, ctx: &egui::Context) {
        for tab in &mut self.tabs {
            for s in &mut tab.panes {
                s.blur(ctx);
            }
        }
    }

    /// 每帧让所有会话消化各自 PTY 线程收到的字节。
    pub fn poll(&mut self) {
        for tab in &mut self.tabs {
            for s in &mut tab.panes {
                s.poll();
            }
        }
    }

    fn active_tab_idx(&self) -> usize {
        self.active_tab.min(self.tabs.len().saturating_sub(1))
    }

    fn active_session(&self) -> Option<&Session> {
        self.tabs
            .get(self.active_tab_idx())
            .map(|t| t.active_session())
    }

    fn tab_base_title(&self, tab: &Tab) -> String {
        if let Some(name) = &tab.custom_name {
            if !name.is_empty() {
                return name.clone();
            }
        }
        if self.in_editor {
            return "Terminal".to_string();
        }
        tab.active_session().default_title()
    }

    fn tab_label(&self, tab: &Tab) -> String {
        let base = self.tab_base_title(tab);
        if tab.panes.len() > 1 {
            format!("{base} ({})", tab.panes.len())
        } else {
            base
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context, text: impl Into<String>) {
        let now = ctx.input(|i| i.time);
        self.toast = Some(Toast {
            text: text.into(),
            until: now + 1.9,
        });
        ctx.request_repaint();
    }

    /* ----------------------------- actions ------------------------- */

    fn add_tab(&mut self, ctx: &egui::Context) {
        let cwd = self
            .active_session()
            .map(|s| s.cwd().to_path_buf())
            .unwrap_or_else(|| self.cwd.clone());
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let sid = self.next_session_id;
        self.next_session_id += 1;
        self.tabs.push(Tab::new(id, cwd, self.shell, sid));
        self.active_tab = self.tabs.len() - 1;
        self.collapsed = false;
        self.focus_active();
        self.find.dirty = true;
        self.find_sig = None;
        ctx.request_repaint();
    }

    fn close_tab(&mut self, index: usize, ctx: &egui::Context) {
        if index >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            let cwd = self.tabs[0].active_session().cwd().to_path_buf();
            let id = self.next_tab_id;
            self.next_tab_id += 1;
            let sid = self.next_session_id;
            self.next_session_id += 1;
            self.tabs = vec![Tab::new(id, cwd, self.shell, sid)];
            self.active_tab = 0;
        } else {
            self.tabs.remove(index);
            if self.active_tab > index || self.active_tab >= self.tabs.len() {
                self.active_tab = self.active_tab.saturating_sub(1);
            }
            if self.active_tab >= self.tabs.len() {
                self.active_tab = self.tabs.len() - 1;
            }
            if self.active_tab == index {
                self.active_tab = index.min(self.tabs.len() - 1);
            }
        }
        self.collapsed = false;
        self.focus_active();
        self.find.dirty = true;
        self.find_sig = None;
        ctx.request_repaint();
    }

    fn activate_tab(&mut self, index: usize, ctx: &egui::Context) {
        if index >= self.tabs.len() {
            return;
        }
        self.active_tab = index;
        self.collapsed = false;
        self.focus_active();
        self.find.dirty = true;
        self.find_sig = None;
        ctx.request_repaint();
    }

    fn toggle_split(&mut self, ctx: &egui::Context) {
        let ti = self.active_tab_idx();
        if self.collapsed {
            self.collapsed = false;
        }
        if self.tabs[ti].panes.len() == 1 {
            let cwd = self.tabs[ti].active_session().cwd().to_path_buf();
            let sid = self.next_session_id;
            self.next_session_id += 1;
            let mut s = Session::new(sid, cwd, self.shell);
            s.focus_req = true;
            self.tabs[ti].panes.push(s);
            self.tabs[ti].active_pane = 1;
            self.tabs[ti].split_ratio = 0.5;
            self.focus_req = true;
            self.show_toast(ctx, "已拆分终端，新窗格在右侧");
        } else {
            self.tabs[ti].panes.truncate(1);
            self.tabs[ti].active_pane = 0;
            self.tabs[ti].split_ratio = 0.5;
            self.focus_active();
            self.show_toast(ctx, "已取消拆分");
        }
        self.find.dirty = true;
        self.find_sig = None;
        ctx.request_repaint();
    }

    fn toggle_maximize(&mut self, ctx: &egui::Context) {
        if self.collapsed {
            self.collapsed = false;
        }
        self.maximized = !self.maximized;
        if self.maximized {
            self.in_editor = false;
        }
        let msg = if self.maximized {
            "已最大化终端面板"
        } else {
            "已还原面板大小"
        };
        self.focus_active();
        self.show_toast(ctx, msg);
    }

    fn toggle_editor_mode(&mut self, ctx: &egui::Context) {
        if self.collapsed {
            self.collapsed = false;
        }
        self.in_editor = !self.in_editor;
        if self.in_editor {
            self.maximized = false;
        }
        let msg = if self.in_editor {
            "终端已移到编辑区"
        } else {
            "终端已移回工具窗口"
        };
        self.focus_active();
        self.show_toast(ctx, msg);
    }

    fn set_dock(&mut self, dock: Dock, ctx: &egui::Context) {
        self.maximized = false;
        self.in_editor = false;
        self.dock = dock;
        let msg = match dock {
            Dock::Bottom => "终端已停靠到底部",
            Dock::Right => "终端已停靠到右侧",
        };
        if !self.collapsed {
            self.focus_active();
        }
        self.show_toast(ctx, msg);
    }

    fn set_tabs_pos(&mut self, pos: TabsPos, ctx: &egui::Context) {
        self.tabs_pos = pos;
        let msg = match pos {
            TabsPos::Top => "标签已移到顶部",
            TabsPos::Right => "标签已移到右侧",
        };
        if !self.collapsed {
            self.focus_active();
        }
        self.show_toast(ctx, msg);
    }

    fn set_shell(&mut self, shell: ShellKind, ctx: &egui::Context) {
        self.shell = shell;
        let ti = self.active_tab_idx();
        let pi = self.tabs[ti]
            .active_pane
            .min(self.tabs[ti].panes.len().saturating_sub(1));
        if let Some(s) = self.tabs[ti].panes.get_mut(pi) {
            s.restart_with_shell(shell, ctx);
        }
        self.find.dirty = true;
        self.find_sig = None;
        self.focus_req = true;
        self.show_toast(ctx, format!("已切换 Shell：{}", shell.label()));
    }

    fn toggle_collapsed(&mut self, ctx: &egui::Context) {
        self.menu.open = false;
        self.menu.submenu_open = false;
        if self.collapsed {
            self.collapsed = false;
            self.focus_active();
            ctx.request_repaint();
        } else {
            self.collapsed = true;
            self.find.open = false;
            let ti = self.active_tab_idx();
            if let Some(tab) = self.tabs.get_mut(ti) {
                for s in &mut tab.panes {
                    s.blur(ctx);
                }
            }
            self.show_toast(ctx, "已收起终端面板，点击右上角按钮可展开");
        }
    }

    fn clear_active(&mut self, ctx: &egui::Context) {
        let ti = self.active_tab_idx();
        let pi = self.tabs[ti]
            .active_pane
            .min(self.tabs[ti].panes.len().saturating_sub(1));
        if let Some(s) = self.tabs[ti].panes.get_mut(pi) {
            s.clear_terminal();
        }
        self.find.dirty = true;
        self.find_sig = None;
        ctx.request_repaint();
    }

    fn open_find(&mut self, ctx: &egui::Context) {
        if self.collapsed {
            self.collapsed = false;
        }
        self.menu.open = false;
        self.menu.submenu_open = false;
        self.find.open = true;
        self.find.focus_req = true;
        self.find.dirty = true;
        self.find.scroll_req = true;
        self.find.index = 0;
        self.find_sig = None;
        ctx.request_repaint();
    }

    fn close_find(&mut self, ctx: &egui::Context) {
        self.find.open = false;
        self.find.matches.clear();
        self.find.index = 0;
        self.find.dirty = false;
        self.find.scroll_req = false;
        if !self.collapsed {
            self.focus_active();
        }
        ctx.request_repaint();
    }

    fn refresh_find_matches(&mut self) {
        let query = self.find.query.clone();
        let sig = self.tabs.get(self.active_tab_idx()).map(|t| {
            (
                t.id,
                t.active_pane,
                t.active_session().output_seq,
                query.clone(),
            )
        });
        let matches = if self.find.open && !query.is_empty() {
            self.tabs
                .get(self.active_tab_idx())
                .map(|t| t.active_session().find_matches(&query))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        self.find.matches = matches;
        if self.find.matches.is_empty() {
            self.find.index = 0;
            self.find.dirty = false;
            self.find.scroll_req = false;
            self.find_sig = sig;
            return;
        }
        if self.find.index >= self.find.matches.len() {
            self.find.index = self.find.matches.len() - 1;
        }
        if self.find.scroll_req {
            self.find.scroll_req = false;
            if let Some(m) = self.find.matches.get(self.find.index).copied() {
                let ti = self.active_tab_idx();
                if let Some(tab) = self.tabs.get_mut(ti) {
                    let pi = tab.active_pane.min(tab.panes.len().saturating_sub(1));
                    if let Some(s) = tab.panes.get_mut(pi) {
                        s.scroll_to_line = Some(m.line);
                        s.follow_bottom = false;
                    }
                }
            }
        }
        self.find.dirty = false;
        self.find_sig = sig;
    }

    fn step_find(&mut self, ctx: &egui::Context, direction: i32) {
        if !self.find.open {
            return;
        }
        if self.find.dirty {
            self.refresh_find_matches();
        }
        if self.find.matches.is_empty() {
            self.find.dirty = true;
            self.find.scroll_req = true;
            ctx.request_repaint();
            return;
        }
        let len = self.find.matches.len() as i32;
        let next = (self.find.index as i32 + direction).rem_euclid(len) as usize;
        self.find.index = next;
        if let Some(m) = self.find.matches.get(next).copied() {
            let ti = self.active_tab_idx();
            if let Some(tab) = self.tabs.get_mut(ti) {
                let pi = tab.active_pane.min(tab.panes.len().saturating_sub(1));
                if let Some(s) = tab.panes.get_mut(pi) {
                    s.scroll_to_line = Some(m.line);
                    s.follow_bottom = false;
                }
            }
        }
        ctx.request_repaint();
    }

    fn open_rename(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        self.menu.open = false;
        self.menu.submenu_open = false;
        let text = self.tab_base_title(tab);
        self.rename = Some(RenameState {
            tab_index: index,
            text,
            focus_req: true,
        });
    }

    fn confirm_rename(&mut self, ctx: &egui::Context) {
        let Some(st) = self.rename.take() else {
            return;
        };
        let value = st.text.trim().to_string();
        let empty = value.is_empty();
        if let Some(tab) = self.tabs.get_mut(st.tab_index) {
            tab.custom_name = if empty { None } else { Some(value) };
        }
        let label = self
            .tabs
            .get(st.tab_index)
            .map(|t| self.tab_label(t))
            .unwrap_or_default();
        let msg = if empty {
            "已恢复自动命名".to_string()
        } else {
            format!("标签页已重命名为「{label}」")
        };
        self.focus_req = true;
        self.show_toast(ctx, msg);
    }

    fn cancel_rename(&mut self, ctx: &egui::Context) {
        self.rename = None;
        self.focus_req = true;
        ctx.request_repaint();
    }

    fn run_menu_choice(&mut self, choice: MenuChoice, ctx: &egui::Context) {
        match choice {
            MenuChoice::ShellRow => {}
            MenuChoice::DockBottom => self.set_dock(Dock::Bottom, ctx),
            MenuChoice::DockRight => self.set_dock(Dock::Right, ctx),
            MenuChoice::TabsTop => self.set_tabs_pos(TabsPos::Top, ctx),
            MenuChoice::TabsRight => self.set_tabs_pos(TabsPos::Right, ctx),
            MenuChoice::Maximize => self.toggle_maximize(ctx),
            MenuChoice::ToEditor => self.toggle_editor_mode(ctx),
            MenuChoice::Rename => {
                let i = self.active_tab_idx();
                self.open_rename(i);
            }
            MenuChoice::Clear => self.clear_active(ctx),
            MenuChoice::Find => self.open_find(ctx),
            MenuChoice::Shell(kind) => self.set_shell(kind, ctx),
        }
    }

    /* ----------------------------- painting ------------------------ */

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, theme: &Theme) {
        let pal = TermPalette::new(theme);
        ui.style_mut().interaction.selectable_labels = false;
        ui.style_mut().spacing.item_spacing = vec2(0.0, 0.0);
        let panel_rect = ui.max_rect();
        // 内缩 1px 铺底：外框的 1px 描边仍由宿主面板/卡片绘制，不会被内容盖掉。
        ui.painter()
            .rect_filled(panel_rect.shrink(1.0), CornerRadius::same(7), pal.bg);

        let topbar_rect = Rect::from_min_size(panel_rect.min, vec2(panel_rect.width(), TOPBAR_H));
        let body_rect = Rect::from_min_max(
            pos2(panel_rect.min.x, panel_rect.min.y + TOPBAR_H),
            panel_rect.max,
        );

        // 菜单打开时，参考网页的应用级快捷键（Cmd/Ctrl+K、F、⇧⌘'、F3）仍然可用：
        // 命中后先关菜单再执行动作。
        if self.menu.open && self.rename.is_none() {
            let (cmd_k, cmd_f, cmd_quote, f3, shift) = ctx.input(|i| {
                let cmd = i.modifiers.command && !i.modifiers.alt;
                (
                    cmd && !i.modifiers.shift && i.key_pressed(Key::K),
                    cmd && !i.modifiers.shift && i.key_pressed(Key::F),
                    cmd && i.modifiers.shift && i.key_pressed(Key::Quote),
                    i.key_pressed(Key::F3),
                    i.modifiers.shift,
                )
            });
            if cmd_k || cmd_f || cmd_quote || f3 {
                self.menu.open = false;
                self.menu.submenu_open = false;
                if cmd_k {
                    if !self.collapsed {
                        self.clear_active(ctx);
                    }
                } else if cmd_f {
                    self.open_find(ctx);
                } else if cmd_quote {
                    self.toggle_maximize(ctx);
                } else if f3 {
                    if self.find.open {
                        self.step_find(ctx, if shift { -1 } else { 1 });
                    } else {
                        self.open_find(ctx);
                    }
                }
            }
        }

        let menu_btn_rect = self.paint_topbar(ui, ctx, &pal, panel_rect, topbar_rect);
        if !self.collapsed {
            if self.show_agent {
                if self.agent.has_records() || self.show_agent {
                    self.agent.paint_body(ui, body_rect, theme);
                }
            } else {
                self.paint_body(ui, ctx, &pal, body_rect);
            }
        }
        self.paint_findbar(ctx, &pal, panel_rect);
        self.paint_menu(ctx, &pal, panel_rect, menu_btn_rect);
        self.paint_toast(ui, ctx, &pal, panel_rect);
        self.paint_rename_modal(ctx, &pal);
    }

    fn toolbar_rects(panel_rect: Rect) -> (Rect, Rect, Rect, Rect, Rect, Rect) {
        // 参考 .toolbar height 28 在 35px 顶栏（底部 2px 留白）里居中：top = 2.5。
        let y = panel_rect.min.y + 2.5;
        let make = |x: f32| Rect::from_min_size(pos2(x, y), vec2(28.0, 28.0));
        let hide = make(panel_rect.right() - 8.0 - 28.0);
        let menu = make(hide.min.x - 4.0 - 28.0);
        let maximize = make(menu.min.x - 4.0 - 28.0);
        // .tool-sep：1×14，margin 7.5px 4px 0 7px，align-self: flex-start
        let sep_x = maximize.min.x - 4.0 - 1.0;
        let sep = Rect::from_min_size(pos2(sep_x, panel_rect.min.y + 2.5 + 7.5), vec2(1.0, 14.0));
        let split = make(sep_x - 7.0 - 28.0);
        (split, sep, maximize, menu, hide, split)
    }

    /// 画顶部栏，返回更多菜单按钮的矩形（供菜单点外关闭使用）。
    fn paint_topbar(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &TermPalette,
        panel_rect: Rect,
        topbar_rect: Rect,
    ) -> Rect {
        let (split_rect, sep_rect, max_rect, menu_rect, hide_rect, _) =
            Self::toolbar_rects(panel_rect);
        let editor_style = self.in_editor;
        let mut strip_left = panel_rect.min.x + 4.0;
        let strip_right = split_rect.min.x - 8.0;
        let mut agent_tab_clicked: Option<bool> = None;
        if self.agent.has_records() {
            let sw =
                Rect::from_min_size(pos2(strip_left, topbar_rect.min.y + 3.0), vec2(150.0, 27.0));
            agent_terminal::paint_agent_switch(
                ui,
                sw,
                self.show_agent,
                self.agent.unseen_count(),
                self.agent.has_running(),
                pal.text,
                pal.dim,
                pal.tab_active,
            );
            let left = Rect::from_min_size(sw.min, vec2(sw.width() / 2.0, sw.height()));
            let right = Rect::from_min_size(
                pos2(sw.min.x + sw.width() / 2.0, sw.min.y),
                vec2(sw.width() / 2.0, sw.height()),
            );
            let lr = ui.interact(
                left,
                egui::Id::unique(("terminal_agent_switch", "mine")),
                Sense::click(),
            );
            let rr = ui.interact(
                right,
                egui::Id::unique(("terminal_agent_switch", "agent")),
                Sense::click(),
            );
            if lr.hovered() || rr.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if lr.clicked() {
                agent_tab_clicked = Some(false);
            }
            if rr.clicked() {
                agent_tab_clicked = Some(true);
            }
            strip_left += 156.0;
        }

        // 右侧标签栏模式下，左上角显示「终端」lead。
        if matches!(self.tabs_pos, TabsPos::Right) {
            ui.painter().text(
                pos2(strip_left + 6.0, topbar_rect.center().y - 1.0),
                Align2::LEFT_CENTER,
                if self.show_agent {
                    "Agent 终端"
                } else {
                    "终端"
                },
                FontId::new(12.0, FontFamily::Proportional),
                Color32::from_rgb(114, 120, 132),
            );
        } else {
            self.paint_top_tabs(
                ui,
                ctx,
                pal,
                topbar_rect,
                strip_left,
                strip_right,
                editor_style,
            );
        }

        // 工具条分隔线
        ui.painter().rect_filled(sep_rect, 0.0, pal.pane_divider);

        let split_on = self
            .tabs
            .get(self.active_tab_idx())
            .is_some_and(|t| t.panes.len() > 1);
        let split_resp = ui.interact(
            split_rect,
            egui::Id::unique(("terminal_toolbar", "split")),
            Sense::click(),
        );
        let max_resp = ui.interact(
            max_rect,
            egui::Id::unique(("terminal_toolbar", "maximize")),
            Sense::click(),
        );
        let menu_resp = ui.interact(
            menu_rect,
            egui::Id::unique(("terminal_toolbar", "menu")),
            Sense::click(),
        );
        let hide_resp = ui.interact(
            hide_rect,
            egui::Id::unique(("terminal_toolbar", "hide")),
            Sense::click(),
        );

        if let Some(on) = agent_tab_clicked {
            self.show_agent = on;
            if on {
                self.open = true;
                self.collapsed = false;
                self.agent.mark_seen();
                self.focus_req = false;
            }
            ctx.request_repaint();
        }
        let hover_hand = |ui: &egui::Ui, r: &egui::Response| {
            if r.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        };
        hover_hand(ui, &split_resp);
        hover_hand(ui, &max_resp);
        hover_hand(ui, &menu_resp);
        hover_hand(ui, &hide_resp);

        {
            let style = paint_icon_button(
                ui.painter(),
                split_rect,
                split_resp.hovered(),
                false,
                pal,
                None,
            );
            draw_split_button(
                ui.painter(),
                split_rect.center(),
                if split_on { pal.icon } else { style.fg },
            );
            paint_icon_button(ui.painter(), max_rect, max_resp.hovered(), false, pal, None);
            draw_maximize_button(ui.painter(), max_rect.center(), pal.icon);
            paint_icon_button(
                ui.painter(),
                menu_rect,
                menu_resp.hovered(),
                self.menu.open,
                pal,
                None,
            );
            draw_more_button(ui.painter(), menu_rect.center(), pal.icon);
            paint_icon_button(
                ui.painter(),
                hide_rect,
                hide_resp.hovered(),
                false,
                pal,
                None,
            );
            draw_hide_button(ui.painter(), hide_rect.center(), pal.icon, self.collapsed);
        }

        let split_resp = split_resp.on_hover_text(if split_on {
            "取消拆分终端"
        } else {
            "拆分终端"
        });
        let max_resp = max_resp.on_hover_text(if self.maximized {
            "还原面板大小 (⇧⌘')"
        } else {
            "最大化面板 (⇧⌘')"
        });
        let menu_resp = menu_resp.on_hover_text("更多终端选项");
        let hide_resp = hide_resp.on_hover_text(if self.collapsed {
            "展开终端面板"
        } else {
            "收起终端面板"
        });

        if split_resp.clicked() && !self.show_agent {
            self.menu.open = false;
            self.menu.submenu_open = false;
            self.toggle_split(ctx);
        }
        if max_resp.clicked() {
            self.menu.open = false;
            self.menu.submenu_open = false;
            self.toggle_maximize(ctx);
        }
        if menu_resp.clicked() {
            if self.menu.open {
                self.menu.open = false;
                self.menu.submenu_open = false;
            } else {
                self.menu.open = true;
                self.menu.submenu_open = false;
            }
            ctx.request_repaint();
        }
        if hide_resp.clicked() {
            self.toggle_collapsed(ctx);
        }
        menu_rect
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_top_tabs(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &TermPalette,
        topbar_rect: Rect,
        strip_left: f32,
        strip_right: f32,
        editor_style: bool,
    ) {
        if strip_right <= strip_left {
            return;
        }
        let tab_h = if editor_style { 35.0 } else { 27.0 };
        let tab_y = if editor_style {
            topbar_rect.min.y
        } else {
            topbar_rect.min.y + 3.0
        };
        let font = FontId::new(
            if editor_style { 12.0 } else { 13.0 },
            FontFamily::Proportional,
        );
        let active_idx = self.active_tab_idx();
        let painter = ui.painter().clone();
        let mut vis: Vec<TabVis> = Vec::with_capacity(self.tabs.len());
        let mut x = 0.0f32;
        for (i, tab) in self.tabs.iter().enumerate() {
            let full_label = self.tab_label(tab);
            let split = tab.panes.len() > 1;
            let editor_icon = self.in_editor && tab.custom_name.is_none() && !split;
            let (pad_l, pad_r, gap, icon_w) = if editor_style {
                let pad_l = if split {
                    12.0
                } else if editor_icon {
                    13.0
                } else {
                    14.0
                };
                let icon_w = if split {
                    8.0
                } else if editor_icon {
                    15.0
                } else {
                    0.0
                };
                (pad_l, 12.0, 7.0, icon_w)
            } else {
                let pad_l = if split { 13.0 } else { 23.0 };
                let icon_w = if split { 8.0 } else { 0.0 };
                let gap = if split { 5.0 } else { 7.0 };
                (pad_l, 5.5, gap, icon_w)
            };
            let label = truncate_text(&painter, &full_label, font.clone(), 300.0);
            let title_w = text_width(&painter, &label, font.clone());
            let mut w = pad_l + pad_r + title_w + gap + 16.0;
            if icon_w > 0.0 {
                w += icon_w + gap;
                if split {
                    w += 1.0;
                }
            }
            vis.push(TabVis {
                id: tab.id,
                index: i,
                label,
                split,
                editor_icon,
                active: i == active_idx,
                left: x,
                width: w,
                pad_l,
                pad_r,
                gap,
                icon_w,
            });
            x += w;
        }
        let tabs_total = x;
        let add_w = 26.0;
        let total_w = tabs_total + 4.0 + add_w;
        let avail = strip_right - strip_left;
        let mut offset = 0.0f32;
        if total_w > avail {
            if let Some(a) = vis.iter().find(|v| v.active) {
                let end = a.left + a.width;
                if end > avail {
                    offset = end - avail;
                }
                if a.left - offset < 0.0 {
                    offset = a.left;
                }
                offset = offset.clamp(0.0, (total_w - avail).max(0.0));
            }
        }
        let strip_rect = Rect::from_min_max(
            pos2(strip_left - 2.0, topbar_rect.min.y + 1.0),
            pos2(strip_right + 2.0, topbar_rect.max.y),
        );
        let mut action = TabAction::None;

        for v in &vis {
            let r = Rect::from_min_size(
                pos2(strip_left + v.left - offset, tab_y),
                vec2(v.width, tab_h),
            );
            let clipped = r.intersect(strip_rect);
            if clipped.width() <= 0.5 {
                continue;
            }
            let tab_resp = ui.interact(
                clipped,
                egui::Id::unique(("terminal_tab", v.id)),
                Sense::click(),
            );
            let hovered = tab_resp.hovered();
            let close_w = 16.0;
            let close_rect = Rect::from_min_size(
                pos2(r.right() - v.pad_r - close_w, r.center().y - close_w / 2.0),
                vec2(close_w, close_w),
            );
            let close_hit = close_rect.intersect(strip_rect);
            let close_resp = if close_hit.width() > 0.5 {
                Some(ui.interact(
                    close_hit,
                    egui::Id::unique(("terminal_tab_close", v.id)),
                    Sense::click(),
                ))
            } else {
                None
            };
            let close_hovered = close_resp.as_ref().is_some_and(|r| r.hovered());
            if hovered || close_hovered {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let p = ui.painter().with_clip_rect(strip_rect);
            if editor_style {
                if v.active {
                    p.rect_filled(r, 0.0, pal.bg);
                } else if hovered {
                    p.rect_filled(r, 0.0, pal.tab_hover);
                } else {
                    p.rect_filled(r, 0.0, pal.editor_tab_bg);
                }
                if v.active {
                    let line_rect =
                        Rect::from_min_max(pos2(r.min.x, r.max.y - 2.0), pos2(r.max.x, r.max.y));
                    p.rect_filled(line_rect, 0.0, pal.accent);
                }
            } else {
                let fill = if v.active {
                    pal.tab_active
                } else if hovered {
                    pal.tab_hover
                } else {
                    Color32::TRANSPARENT
                };
                if fill != Color32::TRANSPARENT {
                    p.rect_filled(r, 8.0, fill);
                }
            }
            let mut tx = r.min.x + v.pad_l;
            if v.split {
                let icon_rect = Rect::from_min_size(pos2(tx, r.center().y - 5.5), vec2(8.0, 11.0));
                draw_tab_split(&p, icon_rect, pal);
                tx += v.icon_w + v.gap;
            } else if v.editor_icon {
                let icon_rect =
                    Rect::from_center_size(pos2(tx + 7.5, r.center().y), vec2(15.0, 15.0));
                draw_editor_icon(&p, icon_rect, pal);
                tx += v.icon_w + v.gap;
            }
            let text_color = if v.active {
                pal.ink
            } else if editor_style {
                pal.editor_tab_text
            } else {
                pal.tab_ink
            };
            p.text(
                pos2(tx, r.center().y),
                Align2::LEFT_CENTER,
                &v.label,
                font.clone(),
                text_color,
            );
            if close_hovered {
                p.rect_filled(close_rect, 4.0, pal.close_hover);
            }
            draw_close(
                &p,
                close_rect.center(),
                10.0,
                if close_hovered {
                    pal.ink
                } else {
                    pal.tab_close
                },
                1.25,
            );
            if let Some(cr) = &close_resp {
                if cr.clicked() {
                    action = TabAction::Close(v.index);
                }
            }
            if matches!(action, TabAction::None) {
                if tab_resp.double_clicked() {
                    action = TabAction::Rename(v.index);
                } else if tab_resp.clicked() {
                    action = TabAction::Activate(v.index);
                }
            }
            let _ = tab_resp.on_hover_text(v.label.clone());
        }

        // 新建标签页的 + 号
        let add_x = strip_left + tabs_total + 4.0 - offset;
        let add_y = if editor_style {
            topbar_rect.min.y + 4.5
        } else {
            topbar_rect.min.y + 3.5
        };
        let add_rect = Rect::from_min_size(pos2(add_x, add_y), vec2(add_w, 26.0));
        let add_hit = add_rect.intersect(strip_rect);
        if add_hit.width() > 1.0 {
            let add_resp = ui.interact(
                add_hit,
                egui::Id::unique(("terminal_tab", "add")),
                Sense::click(),
            );
            if add_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let p = ui.painter().with_clip_rect(strip_rect);
            if add_resp.hovered() {
                p.rect_filled(add_rect, 6.0, pal.hover_bg);
            }
            draw_plus(&p, add_rect.center(), 9.6, pal.icon);
            let add_resp = add_resp.on_hover_text("新建终端标签页");
            if add_resp.clicked() && matches!(action, TabAction::None) {
                action = TabAction::Add;
            }
        }

        match action {
            TabAction::None => {}
            TabAction::Activate(i) => self.activate_tab(i, ctx),
            TabAction::Close(i) => self.close_tab(i, ctx),
            TabAction::Rename(i) => self.open_rename(i),
            TabAction::Add => self.add_tab(ctx),
        }
    }

    fn paint_body(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &TermPalette,
        body_rect: Rect,
    ) {
        if body_rect.height() <= 1.0 {
            return;
        }
        let mut panes_rect = body_rect;
        let rail_rect = if matches!(self.tabs_pos, TabsPos::Right) {
            let w = RAIL_W.min((body_rect.width() * 0.55).max(150.0));
            let r = Rect::from_min_max(pos2(body_rect.right() - w, body_rect.min.y), body_rect.max);
            panes_rect =
                Rect::from_min_max(body_rect.min, pos2(body_rect.right() - w, body_rect.max.y));
            ui.painter().rect_filled(r, 0.0, pal.rail_bg);
            ui.painter().rect_filled(
                Rect::from_min_size(r.min, vec2(1.0, r.height())),
                0.0,
                pal.rail_border,
            );
            Some(r)
        } else {
            None
        };
        self.paint_panes(ui, ctx, pal, panes_rect);
        if let Some(r) = rail_rect {
            self.paint_rail(ui, ctx, pal, r);
        }
    }

    fn paint_panes(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &TermPalette,
        rect: Rect,
    ) {
        if rect.width() <= 1.0 || rect.height() <= 1.0 || self.tabs.is_empty() {
            return;
        }
        let ti = self.active_tab_idx();
        if std::mem::take(&mut self.focus_req) {
            let tab = &mut self.tabs[ti];
            let pi = tab.active_pane.min(tab.panes.len().saturating_sub(1));
            for (i, s) in tab.panes.iter_mut().enumerate() {
                s.focus_req = i == pi;
            }
        }
        if self.find.open {
            let sig = self.tabs.get(ti).map(|t| {
                (
                    t.id,
                    t.active_pane,
                    t.active_session().output_seq,
                    self.find.query.clone(),
                )
            });
            if self.find.dirty || sig != self.find_sig {
                self.refresh_find_matches();
            }
        }
        let find_open = self.find.open;
        let find_matches = if find_open {
            self.find.matches.clone()
        } else {
            Vec::new()
        };
        let current = if find_open && !find_matches.is_empty() {
            Some(self.find.index.min(find_matches.len() - 1))
        } else {
            None
        };
        let input_allowed = !self.menu.open && self.rename.is_none();
        let pane_count = self.tabs[ti].panes.len();
        let split_ratio = self.tabs[ti].split_ratio.clamp(0.15, 0.85);
        let active_pane = self.tabs[ti].active_pane;
        let mut actions: Vec<(usize, SessionAction)> = Vec::new();

        let (left_rect, right_rect, divider_x, handle_rect) = if pane_count >= 2 {
            let dx = rect.min.x + rect.width() * split_ratio;
            let left = Rect::from_min_max(rect.min, pos2(dx - 2.0, rect.max.y));
            let right = Rect::from_min_max(pos2(dx + 2.0, rect.min.y), rect.max);
            let handle = Rect::from_min_max(pos2(dx - 5.0, rect.min.y), pos2(dx + 5.0, rect.max.y));
            (left, Some(right), Some(dx), Some(handle))
        } else {
            (rect, None, None, None)
        };

        {
            let tab = &mut self.tabs[ti];
            if let Some(s) = tab.panes.get_mut(0) {
                let active = active_pane == 0;
                let act = run_session_ui(
                    ui,
                    left_rect,
                    s,
                    ctx,
                    pal,
                    active,
                    input_allowed,
                    find_open,
                    &find_matches,
                    current,
                );
                actions.push((0, act));
            }
            if let (Some(s), Some(rr)) = (tab.panes.get_mut(1), right_rect) {
                let active = active_pane == 1;
                let act = run_session_ui(
                    ui,
                    rr,
                    s,
                    ctx,
                    pal,
                    active,
                    input_allowed,
                    find_open,
                    &find_matches,
                    current,
                );
                actions.push((1, act));
            }
        }

        if let (Some(dx), Some(handle)) = (divider_x, handle_rect) {
            let drag = ui.interact(
                handle,
                egui::Id::unique(("terminal_split_drag", self.tabs[ti].id)),
                Sense::click_and_drag(),
            );
            if drag.hovered() || drag.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if drag.dragged() {
                let delta = drag.drag_delta().x;
                let ratio =
                    (self.tabs[ti].split_ratio + delta / rect.width().max(1.0)).clamp(0.15, 0.85);
                self.tabs[ti].split_ratio = ratio;
            }
            if drag.double_clicked() {
                self.tabs[ti].split_ratio = 0.5;
                self.show_toast(ctx, "窗格已分匀");
            }
            let color = if drag.hovered() || drag.dragged() {
                pal.divider_active
            } else {
                pal.pane_divider
            };
            let line_rect =
                Rect::from_min_size(pos2(dx - 0.5, rect.min.y), vec2(1.0, rect.height()));
            ui.painter().rect_filled(line_rect, 0.0, color);
        }

        for (idx, act) in actions {
            match act {
                SessionAction::None => {}
                SessionAction::Activate => {
                    let tab = &mut self.tabs[ti];
                    if tab.active_pane != idx {
                        tab.active_pane = idx;
                        self.find.dirty = true;
                        self.find_sig = None;
                    }
                    ctx.request_repaint();
                }
                SessionAction::OpenFind => self.open_find(ctx),
                SessionAction::CloseFind => self.close_find(ctx),
                SessionAction::Clear => self.clear_active(ctx),
                SessionAction::ToggleMaximize => self.toggle_maximize(ctx),
                SessionAction::FindStep(dir) => self.step_find(ctx, dir),
            }
        }
    }

    fn paint_rail(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &TermPalette,
        rail_rect: Rect,
    ) {
        let painter = ui.painter().clone();
        painter.text(
            pos2(rail_rect.min.x + 14.0, rail_rect.min.y + 5.0),
            Align2::LEFT_TOP,
            "终端",
            FontId::new(10.5, FontFamily::Proportional),
            pal.rail_title,
        );
        let add_h = 28.0;
        let add_rect = Rect::from_min_max(
            pos2(rail_rect.min.x + 6.0, rail_rect.max.y - 8.0 - add_h),
            pos2(rail_rect.max.x - 6.0, rail_rect.max.y - 8.0),
        );
        let list_top = rail_rect.min.y + 32.0;
        let list_bottom = add_rect.min.y - 4.0;
        let list_rect = Rect::from_min_max(
            pos2(rail_rect.min.x, list_top),
            pos2(rail_rect.max.x, list_bottom.max(list_top)),
        );
        let tab_h = 29.0;
        let gap = 3.0;
        let tab_w = rail_rect.width() - 12.0;
        let tab_x = rail_rect.min.x + 6.0;
        let total_h = self.tabs.len() as f32 * (tab_h + gap);
        let avail_h = (list_rect.height()).max(0.0);
        let active_idx = self.active_tab_idx();
        let mut offset = 0.0f32;
        if total_h > avail_h {
            let active_top = active_idx as f32 * (tab_h + gap);
            let active_bottom = active_top + tab_h;
            if active_bottom > avail_h {
                offset = active_bottom - avail_h;
            }
            if active_top - offset < 0.0 {
                offset = active_top;
            }
            offset = offset.clamp(0.0, (total_h - avail_h).max(0.0));
        }
        let font = FontId::new(12.5, FontFamily::Proportional);
        let mut action = TabAction::None;
        for (i, tab) in self.tabs.iter().enumerate() {
            let y = list_top + i as f32 * (tab_h + gap) - offset;
            let r = Rect::from_min_size(pos2(tab_x, y), vec2(tab_w, tab_h));
            let clipped = r.intersect(list_rect);
            if clipped.height() <= 0.5 {
                continue;
            }
            let full_label = self.tab_label(tab);
            let split = tab.panes.len() > 1;
            let editor_icon = self.in_editor && tab.custom_name.is_none() && !split;
            let label = truncate_text(
                &painter,
                &full_label,
                font.clone(),
                (tab_w - 70.0).max(20.0),
            );
            let resp = ui.interact(
                clipped,
                egui::Id::unique(("terminal_rail_tab", tab.id)),
                Sense::click(),
            );
            let close_rect = Rect::from_min_size(
                pos2(r.right() - 6.0 - 18.0, r.center().y - 9.0),
                vec2(18.0, 18.0),
            );
            let close_hit = close_rect.intersect(list_rect);
            let close_resp = if close_hit.height() > 0.5 {
                Some(ui.interact(
                    close_hit,
                    egui::Id::unique(("terminal_rail_close", tab.id)),
                    Sense::click(),
                ))
            } else {
                None
            };
            let close_hovered = close_resp.as_ref().is_some_and(|c| c.hovered());
            if resp.hovered() || close_hovered {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let p = ui.painter().with_clip_rect(list_rect);
            if i == active_idx {
                p.rect_filled(r, 6.0, pal.tab_active);
            } else if resp.hovered() {
                p.rect_filled(r, 6.0, pal.tab_hover);
            }
            let (pad_l, gap_i, icon_w) = if split {
                (8.0, 6.0, 8.0)
            } else {
                (10.0, 8.0, 0.0)
            };
            let mut tx = r.min.x + pad_l;
            if split {
                let icon_rect = Rect::from_min_size(pos2(tx, r.center().y - 5.5), vec2(8.0, 11.0));
                draw_tab_split(&p, icon_rect, pal);
                tx += icon_w + gap_i;
            } else if editor_icon {
                let icon_rect =
                    Rect::from_center_size(pos2(tx + 7.5, r.center().y), vec2(15.0, 15.0));
                draw_editor_icon(&p, icon_rect, pal);
                tx += 15.0 + gap_i;
            }
            p.text(
                pos2(tx, r.center().y),
                Align2::LEFT_CENTER,
                &label,
                font.clone(),
                pal.tab_ink,
            );
            if close_hovered {
                p.rect_filled(close_rect, 4.0, pal.close_hover);
            }
            draw_close(
                &p,
                close_rect.center(),
                10.0,
                if close_hovered {
                    pal.ink
                } else {
                    pal.tab_close
                },
                1.25,
            );
            if let Some(cr) = &close_resp {
                if cr.clicked() {
                    action = TabAction::Close(i);
                }
            }
            if matches!(action, TabAction::None) {
                if resp.double_clicked() {
                    action = TabAction::Rename(i);
                } else if resp.clicked() {
                    action = TabAction::Activate(i);
                }
            }
            let _ = resp.on_hover_text(label);
        }

        // 底部「+ 新建终端」
        let add_resp = ui.interact(
            add_rect,
            egui::Id::unique(("terminal_rail", "add")),
            Sense::click(),
        );
        if add_resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let p = ui.painter();
        if add_resp.hovered() {
            p.rect_filled(add_rect, 6.0, pal.hover_bg);
        }
        draw_plus(
            &p,
            pos2(add_rect.min.x + 14.5, add_rect.center().y),
            9.0,
            pal.icon,
        );
        p.text(
            pos2(add_rect.min.x + 27.0, add_rect.center().y),
            Align2::LEFT_CENTER,
            "新建终端",
            FontId::new(12.0, FontFamily::Proportional),
            pal.icon,
        );
        if add_resp.clicked() && matches!(action, TabAction::None) {
            action = TabAction::Add;
        }

        match action {
            TabAction::None => {}
            TabAction::Activate(i) => self.activate_tab(i, ctx),
            TabAction::Close(i) => self.close_tab(i, ctx),
            TabAction::Rename(i) => self.open_rename(i),
            TabAction::Add => self.add_tab(ctx),
        }
    }

    fn paint_toast(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &TermPalette,
        panel_rect: Rect,
    ) {
        let Some(toast) = self.toast.as_ref() else {
            return;
        };
        let now = ctx.input(|i| i.time);
        if now >= toast.until {
            self.toast = None;
            return;
        }
        let text = toast.text.clone();
        let remaining = toast.until - now;
        let font = FontId::new(12.5, FontFamily::Proportional);
        let tw = text_width(ui.painter(), &text, font.clone());
        let w = (tw + 26.0).min(panel_rect.width() - 16.0);
        let h = 32.0;
        let x = (panel_rect.center().x - w / 2.0).clamp(
            panel_rect.min.x + 8.0,
            (panel_rect.max.x - w - 8.0).max(panel_rect.min.x + 8.0),
        );
        let y = (panel_rect.max.y - 22.0 - h).max(panel_rect.min.y + 4.0);
        let rect = Rect::from_min_size(pos2(x, y), vec2(w, h));
        let p = ui.painter();
        p.rect_filled(rect, 8.0, pal.toast_bg);
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            font,
            pal.toast_text,
        );
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(
            remaining.clamp(0.05, 0.25) as f32,
        ));
    }

    fn paint_findbar(&mut self, ctx: &egui::Context, pal: &TermPalette, panel_rect: Rect) {
        if !self.find.open || self.collapsed {
            return;
        }
        // 标签在右侧时，查找栏要避开右侧标签栏（参考 .app[data-tabs="right"] .findbar right:202px）。
        let right_off = if matches!(self.tabs_pos, TabsPos::Right) {
            RAIL_W + 12.0
        } else {
            18.0
        };
        let max_w = (panel_rect.width() - right_off - 10.0).max(180.0);
        let width = 294.0f32.min(max_w);
        let height = 34.0;
        let pos = pos2(
            (panel_rect.right() - right_off - width).max(panel_rect.min.x + 8.0),
            panel_rect.min.y + 44.0,
        );
        let mut close = false;
        let mut step = 0i32;
        let mut changed = false;
        let mut refocus = false;
        let total = self.find.matches.len();
        let index = self.find.index;
        let query_empty = self.find.query.is_empty();

        egui::Area::new(egui::Id::unique("terminal_findbar"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let (bar, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                let painter = ui.painter().clone();
                paint_shadow(&painter, bar, 8, 6.0, 70);
                painter.rect_filled(bar, 8.0, pal.find_bg);
                painter.rect_stroke(
                    bar,
                    8.0,
                    Stroke::new(1.0, pal.find_border),
                    StrokeKind::Inside,
                );

                // 从右往左排：关闭 → 分隔 → 下一个 → 上一个 → 计数 → 输入框
                let close_rect = Rect::from_min_size(
                    pos2(bar.right() - 5.0 - 24.0, bar.center().y - 12.0),
                    vec2(24.0, 24.0),
                );
                let sep_x = close_rect.min.x - 3.0 - 1.0;
                let next_rect = Rect::from_min_size(
                    pos2(sep_x - 3.0 - 24.0, bar.center().y - 12.0),
                    vec2(24.0, 24.0),
                );
                let prev_rect = Rect::from_min_size(
                    pos2(next_rect.min.x - 2.0 - 24.0, bar.center().y - 12.0),
                    vec2(24.0, 24.0),
                );
                let count_rect = Rect::from_min_size(
                    pos2(prev_rect.min.x - 2.0 - 44.0, bar.min.y),
                    vec2(44.0, height),
                );
                let input_rect = Rect::from_min_max(
                    pos2(bar.min.x + 10.0, bar.min.y + 2.0),
                    pos2(count_rect.min.x - 2.0, bar.max.y - 2.0),
                );

                // 输入框：无边框，聚焦跟随查找栏
                let te = egui::TextEdit::singleline(&mut self.find.query)
                    .frame(egui::Frame::NONE)
                    .desired_width(input_rect.width())
                    .font(FontId::new(13.0, FontFamily::Proportional))
                    .text_color(pal.ink)
                    .align(egui::Align2::LEFT_CENTER)
                    .hint_text(RichText::new("查找").color(pal.find_placeholder));
                let resp = ui.put(input_rect, te);
                if self.find.focus_req {
                    resp.request_focus();
                    self.find.focus_req = false;
                }
                if resp.changed() {
                    changed = true;
                }
                let focused = resp.has_focus() || resp.lost_focus();
                if focused {
                    let (enter, esc, f3, shift) = ui.input(|i| {
                        (
                            i.key_pressed(Key::Enter),
                            i.key_pressed(Key::Escape),
                            i.key_pressed(Key::F3),
                            i.modifiers.shift,
                        )
                    });
                    if esc {
                        close = true;
                    } else if enter {
                        step = if shift { -1 } else { 1 };
                    } else if f3 {
                        step = if shift { -1 } else { 1 };
                    }
                    if enter && resp.lost_focus() {
                        refocus = true;
                    }
                }

                // 计数
                let count_text = if query_empty {
                    String::new()
                } else if total == 0 {
                    "无结果".to_string()
                } else {
                    format!("{}/{}", index.min(total - 1) + 1, total)
                };
                if !count_text.is_empty() {
                    let color = if total == 0 {
                        pal.error
                    } else {
                        pal.find_count
                    };
                    painter.text(
                        pos2(count_rect.right() - 2.0, count_rect.center().y),
                        Align2::RIGHT_CENTER,
                        count_text,
                        FontId::new(11.5, FontFamily::Proportional),
                        color,
                    );
                }

                // 分隔线
                painter.rect_filled(
                    Rect::from_min_size(pos2(sep_x, bar.center().y - 8.0), vec2(1.0, 16.0)),
                    0.0,
                    pal.find_border,
                );

                let draw_btn = |ui: &mut egui::Ui,
                                rect: Rect,
                                id: (&'static str, u8),
                                enabled: bool,
                                kind: u8|
                 -> bool {
                    let r = ui.interact(
                        rect,
                        egui::Id::unique(("terminal_findbar", id.0, id.1)),
                        Sense::click(),
                    );
                    if enabled && r.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let p = ui.painter();
                    if enabled && r.hovered() {
                        p.rect_filled(rect, 5.0, pal.hover_bg);
                    }
                    let c = if enabled {
                        pal.icon
                    } else {
                        Color32::from_rgba_unmultiplied(
                            pal.icon_muted.r(),
                            pal.icon_muted.g(),
                            pal.icon_muted.b(),
                            120,
                        )
                    };
                    match kind {
                        0 => draw_chevron_up(&p, rect.center(), c, c, enabled),
                        1 => draw_chevron_down(&p, rect.center(), c, c, enabled),
                        _ => draw_close(&p, rect.center(), 10.0, c, 1.4),
                    }
                    r.clicked() && enabled
                };
                let enabled = total > 0;
                if draw_btn(ui, prev_rect, ("prev", 0), enabled, 0) {
                    step = -1;
                }
                if draw_btn(ui, next_rect, ("next", 0), enabled, 1) {
                    step = 1;
                }
                if draw_btn(ui, close_rect, ("close", 0), true, 2) {
                    close = true;
                }
            });

        if changed {
            self.find.index = 0;
            self.find.dirty = true;
            self.find.scroll_req = true;
            ctx.request_repaint();
        }
        if refocus {
            self.find.focus_req = true;
        }
        if step != 0 {
            self.step_find(ctx, step);
        }
        if close {
            self.close_find(ctx);
        }
    }

    fn menu_rows(&self) -> Vec<MenuRow> {
        let menu_y = 0.0f32; // 行矩形由上方平移，这里只给相对高度
        let _ = menu_y;
        let mut rows = Vec::new();
        let mut y = 0.0f32;
        let push = |rows: &mut Vec<MenuRow>,
                    act: MenuChoice,
                    label: String,
                    shortcut: Option<String>,
                    check: Option<bool>,
                    height: f32,
                    y: &mut f32| {
            let rect = Rect::from_min_size(pos2(0.0, *y), vec2(0.0, height));
            rows.push(MenuRow {
                act,
                rect,
                label,
                shortcut,
                check,
                height,
            });
            *y += height;
        };
        // 最新参考：所有菜单项统一 24px 高，分组上下各留 5px 内边距。
        push(
            &mut rows,
            MenuChoice::ShellRow,
            "选择 Shell".into(),
            None,
            None,
            24.0,
            &mut y,
        );
        push(
            &mut rows,
            MenuChoice::DockBottom,
            "停靠到底部".into(),
            None,
            Some(matches!(self.dock, Dock::Bottom)),
            24.0,
            &mut y,
        );
        push(
            &mut rows,
            MenuChoice::DockRight,
            "停靠到右侧".into(),
            None,
            Some(matches!(self.dock, Dock::Right)),
            24.0,
            &mut y,
        );
        push(
            &mut rows,
            MenuChoice::TabsTop,
            "标签在顶部".into(),
            None,
            Some(matches!(self.tabs_pos, TabsPos::Top)),
            24.0,
            &mut y,
        );
        push(
            &mut rows,
            MenuChoice::TabsRight,
            "标签在右侧".into(),
            None,
            Some(matches!(self.tabs_pos, TabsPos::Right)),
            24.0,
            &mut y,
        );
        let mac = cfg!(target_os = "macos");
        let max_label = if self.maximized {
            "还原面板大小"
        } else {
            "最大化面板"
        };
        let editor_label = if self.in_editor {
            "将终端移回工具窗口"
        } else {
            "将终端移到编辑区"
        };
        push(
            &mut rows,
            MenuChoice::Maximize,
            max_label.into(),
            Some(if mac {
                "⇧⌘'".into()
            } else {
                "Ctrl+Shift+'".into()
            }),
            None,
            24.0,
            &mut y,
        );
        push(
            &mut rows,
            MenuChoice::ToEditor,
            editor_label.into(),
            None,
            None,
            24.0,
            &mut y,
        );
        push(
            &mut rows,
            MenuChoice::Rename,
            "重命名...".into(),
            None,
            None,
            24.0,
            &mut y,
        );
        push(
            &mut rows,
            MenuChoice::Clear,
            "清除终端".into(),
            Some(if mac { "⌘ K".into() } else { "Ctrl+K".into() }),
            None,
            24.0,
            &mut y,
        );
        push(
            &mut rows,
            MenuChoice::Find,
            "查找".into(),
            Some(if mac { "⌘ F".into() } else { "Ctrl+F".into() }),
            None,
            24.0,
            &mut y,
        );
        rows
    }

    fn paint_menu(
        &mut self,
        ctx: &egui::Context,
        pal: &TermPalette,
        panel_rect: Rect,
        menu_btn_rect: Rect,
    ) {
        if !self.menu.open {
            return;
        }
        let screen = ctx.content_rect();
        let rows_template = self.menu_rows();
        let menu_w = 199.0f32;
        // 4 个分组各有 5px 上下内边距 + 3 条 1px 分隔线。
        let menu_h: f32 = rows_template.iter().map(|r| r.height).sum::<f32>() + 8.0 * 5.0 + 3.0;
        let wanted_x = panel_rect.right() - 40.0 - menu_w;
        let wanted_y = panel_rect.min.y + 33.0;
        let max_x = (screen.right() - 8.0 - menu_w).max(8.0);
        let max_y = (screen.bottom() - 8.0 - menu_h).max(8.0);
        let menu_x = wanted_x.clamp(8.0, max_x);
        let menu_y = wanted_y.clamp(8.0, max_y);
        let menu_rect = Rect::from_min_size(pos2(menu_x, menu_y), vec2(menu_w, menu_h));

        // 把行矩形绝对定位：分组 [1, 2, 2, 5]，组内上下各 5px，组间一条 1px 分隔线。
        let groups = [1usize, 2, 2, 5];
        let mut rows: Vec<MenuRow> = Vec::new();
        let mut sep_ys: Vec<f32> = Vec::new();
        let mut y = menu_rect.min.y;
        let mut idx = 0usize;
        let mut template_iter = rows_template.into_iter();
        for (gi, count) in groups.iter().enumerate() {
            y += 5.0;
            for _ in 0..*count {
                let mut row = template_iter.next().expect("菜单项数量匹配");
                row.rect = Rect::from_min_size(
                    pos2(menu_rect.min.x + 6.0, y),
                    vec2(menu_w - 12.0, row.height),
                );
                y += row.height;
                rows.push(row);
                idx += 1;
            }
            let _ = idx;
            y += 5.0;
            if gi < groups.len() - 1 {
                sep_ys.push(y + 0.5);
                y += 1.0;
            }
        }

        let mut chosen: Option<MenuChoice> = None;
        let mut shell_hovered = false;
        let mut shell_clicked = false;
        let mut submenu_rect: Option<Rect> = None;
        let mut main_hovered = false;

        egui::Area::new(egui::Id::unique("terminal_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(menu_rect.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(menu_rect.size(), Sense::hover());
                let painter = ui.painter().clone();
                paint_shadow(&painter, rect, 11, 10.0, 110);
                painter.rect_filled(rect, 11.0, pal.menu_bg);
                painter.rect_stroke(
                    rect,
                    11.0,
                    Stroke::new(1.0, pal.menu_border),
                    StrokeKind::Inside,
                );
                // 分隔线
                for sep_y in &sep_ys {
                    painter.rect_filled(
                        Rect::from_min_size(
                            pos2(rect.min.x + 16.0, *sep_y - 0.5),
                            vec2(rect.width() - 32.0, 1.0),
                        ),
                        0.0,
                        pal.menu_divider,
                    );
                }
                for (i, row) in rows.iter().enumerate() {
                    let resp = ui.interact(
                        row.rect,
                        egui::Id::unique(("terminal_menu_item", i)),
                        Sense::click(),
                    );
                    if resp.hovered() {
                        main_hovered = true;
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.hovered()
                        || (matches!(row.act, MenuChoice::ShellRow) && self.menu.submenu_open)
                    {
                        // submenu open only highlights shell row when hovered
                        if resp.hovered() {
                            painter.rect_filled(row.rect, 5.0, pal.menu_hover);
                        }
                    }
                    let label_x = if matches!(row.act, MenuChoice::ShellRow) {
                        row.rect.min.x + 17.0
                    } else {
                        row.rect.min.x + 17.0
                    };
                    painter.text(
                        pos2(label_x, row.rect.center().y),
                        Align2::LEFT_CENTER,
                        &row.label,
                        FontId::new(13.0, FontFamily::Proportional),
                        pal.ink,
                    );
                    if let Some(checked) = row.check {
                        if checked {
                            draw_check(
                                &painter,
                                pos2(row.rect.min.x + 7.0, row.rect.center().y),
                                pal.ink,
                                1.0,
                            );
                        }
                    }
                    if let Some(sc) = &row.shortcut {
                        // ⇧⌘' 这类带引号的快捷键在参考里额外右移 6px（.mi-shortcut-quote）。
                        let extra = if matches!(row.act, MenuChoice::Maximize) {
                            6.0
                        } else {
                            0.0
                        };
                        painter.text(
                            pos2(row.rect.right() - 9.0 - extra, row.rect.center().y),
                            Align2::RIGHT_CENTER,
                            sc,
                            FontId::new(12.5, FontFamily::Proportional),
                            pal.menu_shortcut,
                        );
                    }
                    if matches!(row.act, MenuChoice::ShellRow) {
                        draw_chevron_right(
                            &painter,
                            pos2(row.rect.right() - 14.5, row.rect.center().y),
                            pal.ink,
                        );
                        if resp.hovered() {
                            shell_hovered = true;
                        }
                        if resp.clicked() {
                            shell_clicked = true;
                        }
                    } else if resp.clicked() {
                        chosen = Some(row.act);
                    }
                }
            });

        if shell_clicked || shell_hovered {
            self.menu.submenu_open = true;
        }

        if self.menu.submenu_open {
            let sub_w = 158.0f32;
            let sub_h = 3.0 * 24.0; // 子菜单项同为 24px 高、无内边距
            let sub_pos = pos2(
                (menu_rect.min.x - 5.0 - sub_w).max(8.0),
                menu_rect.min.y + 2.0,
            );
            let sub_rect = Rect::from_min_size(sub_pos, vec2(sub_w, sub_h));
            submenu_rect = Some(sub_rect);
            let shells = ShellKind::ALL;
            let active_shell = self.shell;
            egui::Area::new(egui::Id::unique("terminal_submenu"))
                .order(egui::Order::Foreground)
                .fixed_pos(sub_rect.min)
                .show(ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(sub_rect.size(), Sense::hover());
                    let painter = ui.painter().clone();
                    paint_shadow(&painter, rect, 11, 10.0, 110);
                    painter.rect_filled(rect, 11.0, pal.menu_bg);
                    painter.rect_stroke(
                        rect,
                        11.0,
                        Stroke::new(1.0, pal.menu_border),
                        StrokeKind::Inside,
                    );
                    for (i, kind) in shells.iter().enumerate() {
                        let r = Rect::from_min_size(
                            pos2(rect.min.x + 6.0, rect.min.y + i as f32 * 24.0),
                            vec2(sub_w - 12.0, 24.0),
                        );
                        let resp = ui.interact(
                            r,
                            egui::Id::unique(("terminal_submenu_item", i)),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            painter.rect_filled(r, 5.0, pal.menu_hover);
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let selected = *kind == active_shell;
                        if selected {
                            draw_check(&painter, pos2(r.min.x + 14.0, r.center().y), pal.ink, 1.0);
                        }
                        painter.text(
                            pos2(r.min.x + 28.0, r.center().y),
                            Align2::LEFT_CENTER,
                            kind.label(),
                            FontId::new(13.0, FontFamily::Proportional),
                            pal.ink,
                        );
                        painter.text(
                            pos2(r.right() - 9.0, r.center().y),
                            Align2::RIGHT_CENTER,
                            kind.path(),
                            FontId::new(11.5, FontFamily::Proportional),
                            pal.menu_shortcut,
                        );
                        if resp.clicked() {
                            chosen = Some(MenuChoice::Shell(*kind));
                        }
                    }
                });
        }

        // 鼠标离开主菜单与子菜单时收起子菜单；子菜单右侧 7px 过渡桥算作「在内」。
        if let Some(pos) = ctx.pointer_hover_pos() {
            let inside_main = menu_rect.contains(pos);
            let inside_sub = submenu_rect.is_some_and(|r| r.contains(pos));
            let inside_bridge = submenu_rect.is_some_and(|r| {
                Rect::from_min_max(
                    pos2(r.right(), r.top()),
                    pos2(menu_rect.min.x + 1.0, r.bottom()),
                )
                .contains(pos)
            });
            if self.menu.submenu_open && !inside_main && !inside_sub && !inside_bridge {
                self.menu.submenu_open = false;
            } else if self.menu.submenu_open && inside_main && !inside_sub && !inside_bridge {
                let shell_row = rows.first().map(|r| r.rect);
                if !shell_row.is_some_and(|r| r.contains(pos)) {
                    // 指针移到其它菜单项时收起子菜单
                    self.menu.submenu_open = false;
                }
            }
        }
        let _ = main_hovered;

        // 点击菜单之外关闭
        if ctx.input(|i| i.pointer.any_pressed()) {
            if let Some(pos) = ctx.pointer_interact_pos() {
                let in_menu = menu_rect.contains(pos)
                    || submenu_rect.is_some_and(|r| r.contains(pos))
                    || menu_btn_rect.contains(pos);
                if !in_menu {
                    self.menu.open = false;
                    self.menu.submenu_open = false;
                }
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.menu.submenu_open {
                self.menu.submenu_open = false;
            } else {
                self.menu.open = false;
            }
        }

        if let Some(choice) = chosen {
            self.menu.open = false;
            self.menu.submenu_open = false;
            self.run_menu_choice(choice, ctx);
        }
    }

    fn paint_rename_modal(&mut self, ctx: &egui::Context, pal: &TermPalette) {
        let Some(mut st) = self.rename.take() else {
            return;
        };
        let screen = ctx.content_rect();
        let mut confirm = false;
        let mut cancel = false;
        egui::Area::new(egui::Id::unique("terminal_rename_modal"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (full, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                let painter = ui.painter().clone();
                painter.rect_filled(full, 0.0, pal.overlay);
                let dialog = Rect::from_center_size(screen.center(), vec2(356.0, 165.0));
                paint_shadow(&painter, dialog, 13, 14.0, 150);
                painter.rect_filled(dialog, 13.0, pal.dialog_bg);
                painter.rect_stroke(
                    dialog,
                    13.0,
                    Stroke::new(1.0, pal.dialog_border),
                    StrokeKind::Inside,
                );
                painter.text(
                    pos2(dialog.min.x + 20.0, dialog.min.y + 19.0),
                    Align2::LEFT_TOP,
                    "重命名标签页",
                    FontId::new(14.0, FontFamily::Proportional),
                    pal.ink,
                );
                painter.text(
                    pos2(dialog.min.x + 20.0, dialog.min.y + 44.0),
                    Align2::LEFT_TOP,
                    "输入新的终端标签名称，留空可恢复自动命名。",
                    FontId::new(12.0, FontFamily::Proportional),
                    pal.dim,
                );
                let input_rect = Rect::from_min_size(
                    pos2(dialog.min.x + 20.0, dialog.min.y + 73.0),
                    vec2(dialog.width() - 40.0, 32.0),
                );
                painter.rect_filled(input_rect, 7.0, pal.input_bg);
                let inner = Rect::from_min_max(
                    pos2(input_rect.min.x + 10.0, input_rect.min.y),
                    pos2(input_rect.max.x - 10.0, input_rect.max.y),
                );
                let te = egui::TextEdit::singleline(&mut st.text)
                    .frame(egui::Frame::NONE)
                    .desired_width(inner.width())
                    .font(FontId::new(13.0, FontFamily::Proportional))
                    .text_color(pal.ink)
                    .align(egui::Align2::LEFT_CENTER);
                let resp = ui.put(inner, te);
                if st.focus_req {
                    resp.request_focus();
                    st.focus_req = false;
                }
                let focused = resp.has_focus();
                if focused {
                    let ring = Color32::from_rgba_unmultiplied(
                        pal.accent.r(),
                        pal.accent.g(),
                        pal.accent.b(),
                        42,
                    );
                    painter.rect_stroke(
                        input_rect.expand(3.0),
                        10.0,
                        Stroke::new(3.0, ring),
                        StrokeKind::Outside,
                    );
                    painter.rect_stroke(
                        input_rect,
                        7.0,
                        Stroke::new(1.0, pal.accent),
                        StrokeKind::Inside,
                    );
                } else {
                    painter.rect_stroke(
                        input_rect,
                        7.0,
                        Stroke::new(1.0, pal.input_border),
                        StrokeKind::Inside,
                    );
                }
                let (enter, esc) =
                    ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
                if esc {
                    cancel = true;
                } else if enter && (focused || resp.lost_focus()) {
                    confirm = true;
                }

                // 操作按钮
                let confirm_label = "确定";
                let cancel_label = "取消";
                let btn_font = FontId::new(13.0, FontFamily::Proportional);
                let confirm_w =
                    (text_width(&painter, confirm_label, btn_font.clone()) + 28.0).max(54.0);
                let cancel_w =
                    (text_width(&painter, cancel_label, btn_font.clone()) + 28.0).max(54.0);
                let btn_h = 28.0;
                let btn_y = dialog.max.y - 16.0 - btn_h;
                let confirm_rect = Rect::from_min_size(
                    pos2(dialog.max.x - 20.0 - confirm_w, btn_y),
                    vec2(confirm_w, btn_h),
                );
                let cancel_rect = Rect::from_min_size(
                    pos2(confirm_rect.min.x - 8.0 - cancel_w, btn_y),
                    vec2(cancel_w, btn_h),
                );
                let cancel_resp = ui.interact(
                    cancel_rect,
                    egui::Id::unique(("terminal_rename", "cancel")),
                    Sense::click(),
                );
                let confirm_resp = ui.interact(
                    confirm_rect,
                    egui::Id::unique(("terminal_rename", "confirm")),
                    Sense::click(),
                );
                if cancel_resp.hovered() || confirm_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let cancel_bg = if cancel_resp.hovered() {
                    pal.btn_secondary_hover
                } else {
                    pal.btn_secondary
                };
                painter.rect_filled(cancel_rect, 6.0, cancel_bg);
                painter.text(
                    cancel_rect.center(),
                    Align2::CENTER_CENTER,
                    cancel_label,
                    btn_font.clone(),
                    pal.ink,
                );
                let confirm_bg = if confirm_resp.hovered() {
                    pal.btn_primary_hover
                } else {
                    pal.btn_primary
                };
                painter.rect_filled(confirm_rect, 6.0, confirm_bg);
                painter.text(
                    confirm_rect.center(),
                    Align2::CENTER_CENTER,
                    confirm_label,
                    btn_font,
                    pal.btn_text,
                );
                if cancel_resp.clicked() {
                    cancel = true;
                }
                if confirm_resp.clicked() {
                    confirm = true;
                }
                if bg_resp.clicked() {
                    if let Some(pos) = ctx.pointer_interact_pos() {
                        if !dialog.contains(pos) {
                            cancel = true;
                        }
                    }
                }
            });
        if confirm {
            self.rename = Some(st);
            self.confirm_rename(ctx);
        } else if cancel {
            self.cancel_rename(ctx);
        } else {
            self.rename = Some(st);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_session_ui(
    ui: &mut egui::Ui,
    rect: Rect,
    session: &mut Session,
    ctx: &egui::Context,
    pal: &TermPalette,
    active: bool,
    input_allowed: bool,
    find_open: bool,
    matches: &[FindMatch],
    current: Option<usize>,
) -> SessionAction {
    let mut action = SessionAction::None;
    let overlay = if find_open && active {
        Some(FindOverlay { matches, current })
    } else {
        None
    };
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
        |ui| {
            ui.set_clip_rect(rect);
            action = session.ui(ui, ctx, pal, active, input_allowed, find_open, overlay);
        },
    );
    action
}
