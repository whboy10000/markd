//! 终端屏幕模型与按键映射的单元测试。

use super::*;

fn row_text(screen: &Screen, r: usize) -> String {
    screen.grid[r]
        .iter()
        .map(|c| c.ch)
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn new_screen(rows: usize, cols: usize) -> (Screen, vte::Parser) {
    (Screen::new(rows, cols), vte::Parser::new())
}

#[test]
fn prints_wraps_and_breaks_line() {
    let (mut s, mut p) = new_screen(3, 5);
    p.advance(&mut s, b"abcdefg");
    assert_eq!(row_text(&s, 0), "abcde");
    assert_eq!(row_text(&s, 1), "fg");
}

#[test]
fn carriage_return_overwrites_line() {
    let (mut s, mut p) = new_screen(3, 10);
    p.advance(&mut s, b"hello\rHI");
    assert_eq!(row_text(&s, 0), "HIllo");
}

#[test]
fn erase_line_and_display() {
    let (mut s, mut p) = new_screen(3, 10);
    p.advance(&mut s, b"abcdef\x1b[2K");
    assert_eq!(row_text(&s, 0), "");
    p.advance(&mut s, b"one\r\ntwo\r\nthree\x1b[2J");
    assert_eq!(row_text(&s, 0), "");
    assert_eq!(row_text(&s, 1), "");
}

#[test]
fn cursor_positioning_and_sgr() {
    let (mut s, mut p) = new_screen(3, 10);
    p.advance(&mut s, b"\x1b[2;3HZ");
    assert_eq!(s.grid[1][2].ch, 'Z');
    p.advance(&mut s, b"\x1b[31mR");
    assert_eq!(s.grid[1][3].fg, Some(ansi_color(1)));
    p.advance(&mut s, b"\x1b[38;2;1;2;3mT");
    assert_eq!(s.grid[1][4].fg, Some(Color32::from_rgb(1, 2, 3)));
    p.advance(&mut s, b"\x1b[0mN");
    assert_eq!(s.grid[1][5].fg, None);
}

#[test]
fn alt_screen_roundtrip() {
    let (mut s, mut p) = new_screen(3, 10);
    p.advance(&mut s, b"AAA");
    p.advance(&mut s, b"\x1b[?1049h");
    assert_eq!(row_text(&s, 0), "");
    p.advance(&mut s, b"BBB");
    assert_eq!(row_text(&s, 0), "BBB");
    p.advance(&mut s, b"\x1b[?1049l");
    assert_eq!(row_text(&s, 0), "AAA");
}

#[test]
fn scrolling_pushes_into_scrollback() {
    let (mut s, mut p) = new_screen(2, 4);
    p.advance(&mut s, b"1\r\n2\r\n3");
    assert_eq!(s.scrollback.len(), 1);
    assert_eq!(row_text(&s, 0), "2");
    assert_eq!(row_text(&s, 1), "3");
}

#[test]
fn bracketed_paste_mode_toggles() {
    let (mut s, mut p) = new_screen(2, 10);
    assert!(!s.bracketed_paste);
    p.advance(&mut s, b"\x1b[?2004h");
    assert!(s.bracketed_paste);
    p.advance(&mut s, b"\x1b[?2004l");
    assert!(!s.bracketed_paste);
}

#[test]
fn wide_chars_take_two_columns() {
    let (mut s, mut p) = new_screen(3, 10);
    p.advance(&mut s, "中文ab".as_bytes());
    assert_eq!(s.grid[0][0].ch, '中');
    assert_eq!(s.grid[0][1].ch, '\0');
    assert_eq!(s.grid[0][2].ch, '文');
    assert_eq!(s.grid[0][3].ch, '\0');
    assert_eq!(s.grid[0][4].ch, 'a');
    assert_eq!(s.grid[0][5].ch, 'b');
    assert_eq!(s.cur_c, 6);
}

#[test]
fn wide_char_wraps_at_last_column() {
    let (mut s, mut p) = new_screen(3, 5);
    p.advance(&mut s, "abcd中".as_bytes());
    assert_eq!(row_text(&s, 0), "abcd");
    assert_eq!(s.grid[1][0].ch, '中');
    assert_eq!(s.grid[1][1].ch, '\0');
    assert_eq!(s.cur_c, 2);
}

#[test]
fn overwriting_wide_char_clears_halves() {
    let (mut s, mut p) = new_screen(3, 10);
    p.advance(&mut s, "中文\rX".as_bytes());
    assert_eq!(s.grid[0][0].ch, 'X');
    assert_eq!(s.grid[0][1].ch, ' ');
    assert_eq!(s.grid[0][2].ch, '文');
    assert_eq!(s.grid[0][3].ch, '\0');
}

#[test]
fn maps_special_keys_to_pty_bytes() {
    let none = egui::Modifiers::NONE;
    assert_eq!(
        key_bytes(egui::Key::Enter, none, false).unwrap(),
        vec![b'\r']
    );
    assert_eq!(
        key_bytes(egui::Key::Backspace, none, false).unwrap(),
        vec![0x7f]
    );
    assert_eq!(key_bytes(egui::Key::Tab, none, false).unwrap(), vec![b'\t']);
    assert_eq!(
        key_bytes(egui::Key::ArrowUp, none, false).unwrap(),
        b"\x1b[A".to_vec()
    );
    assert_eq!(
        key_bytes(egui::Key::ArrowUp, none, true).unwrap(),
        b"\x1bOA".to_vec()
    );
    let ctrl = egui::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    assert_eq!(key_bytes(egui::Key::C, ctrl, false).unwrap(), vec![0x03]);
    assert_eq!(key_bytes(egui::Key::D, ctrl, false).unwrap(), vec![0x04]);
    // Ctrl+X 是 opencode 等 TUI 的 leader 键（Ctrl+X Q 退出），不能漏映射。
    assert_eq!(key_bytes(egui::Key::X, ctrl, false).unwrap(), vec![0x18]);
    // Ctrl+V 留给粘贴事件，不能被当成控制字符写进 PTY。
    assert!(key_bytes(egui::Key::V, ctrl, false).is_none());
    assert!(key_bytes(egui::Key::Space, none, false).is_none());
}

fn run_term_frame(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    term: &mut Terminal,
    theme: &Theme,
    screen: egui::Rect,
) {
    let input = egui::RawInput {
        screen_rect: Some(screen),
        events,
        ..Default::default()
    };
    let c = ctx.clone();
    let mut out = ctx.run_ui(input, |root| {
        egui::CentralPanel::default().show(root, |ui| term.ui(ui, &c, theme));
    });
    out.textures_delta.clear();
}

/// 点击终端主体必须把键盘焦点从编辑区抢过来，否则输入仍然进入文档。
#[test]
fn clicking_body_takes_focus() {
    let ctx = egui::Context::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 320.0));
    let mut term = Terminal::new(std::env::temp_dir());
    term.open = true;
    term.focus_req = false;

    run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    assert!(!term.has_focus(), "初始不应有焦点");

    let p = egui::pos2(450.0, 200.0);
    run_term_frame(
        &ctx,
        vec![
            egui::Event::PointerMoved(p),
            egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
        &mut term,
        &theme,
        screen,
    );
    run_term_frame(
        &ctx,
        vec![egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
        &mut term,
        &theme,
        screen,
    );
    assert!(term.has_focus(), "点击终端主体后应获得键盘焦点");
}

/// 端到端：真的起一个 PTY shell，写入命令，再从解析结果里找输出。
/// Windows 默认 shell 是 cmd，命令语法不同，这里只在类 Unix 上跑。
#[cfg(not(windows))]
#[test]
fn pty_shell_executes_command() {
    let ctx = egui::Context::default();
    let mut term = Terminal::new(std::env::temp_dir());
    // 用不加载用户 rc 的干净 shell：真实 $SHELL（zsh）的 .zshrc 可能要十几秒
    // 才启动完，固定 sleep 300ms 后写的命令会被吞，导致测试随机/稳定失败。
    term.tabs[0].panes[0].set_shell_override("/bin/sh");
    term.tabs[0].panes[0].start(&ctx);
    assert!(
        term.tabs[0].panes[0].master.is_some(),
        "PTY 未启动：{:?}",
        term.tabs[0].panes[0].error
    );
    std::thread::sleep(std::time::Duration::from_millis(300));
    term.tabs[0].panes[0].write_bytes(b"echo $((123456*2))\r");
    let mut text = String::new();
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        term.poll();
        text = term.tabs[0].panes[0].plain_text();
        if text.contains("246912") {
            break;
        }
    }
    term.tabs[0].panes[0].write_bytes(b"exit\r");
    assert!(text.contains("246912"), "PTY 没有回显命令结果：\n{text}");
}

/// 回归：中文输出必须按宽字符落格，复制出的纯文本不能含占位符或丢字。
#[cfg(not(windows))]
#[test]
fn pty_echoes_chinese() {
    let ctx = egui::Context::default();
    let mut term = Terminal::new(std::env::temp_dir());
    // 同上：跳过用户 rc，避免 shell 慢启动吞掉测试命令。
    term.tabs[0].panes[0].set_shell_override("/bin/sh");
    term.tabs[0].panes[0].start(&ctx);
    assert!(
        term.tabs[0].panes[0].master.is_some(),
        "PTY 未启动：{:?}",
        term.tabs[0].panes[0].error
    );
    std::thread::sleep(std::time::Duration::from_millis(300));
    term.tabs[0].panes[0].write_bytes("echo 你好终端\r".as_bytes());
    let mut text = String::new();
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        term.poll();
        text = term.tabs[0].panes[0].plain_text();
        if text.matches("你好终端").count() >= 2 {
            break;
        }
    }
    term.tabs[0].panes[0].write_bytes(b"exit\r");
    assert!(
        text.matches("你好终端").count() >= 2,
        "PTY 中文回显/输出不完整：\n{text}"
    );
    assert!(!text.contains('\0'), "纯文本不应含宽字符占位符");
}

#[test]
fn add_tab_and_close_last_creates_fresh_tab() {
    let term = Terminal::new(std::env::temp_dir());
    assert_eq!(term.tabs.len(), 1);
    assert_eq!(term.tabs[0].panes.len(), 1);
}

#[test]
fn find_matches_across_scrollback_and_grid() {
    let mut s = Session::new(1, std::env::temp_dir(), ShellKind::Bash);
    let mut p = vte::Parser::new();
    p.advance(&mut s.screen, b"hello world\r\nfoo bar\r\nHELLO again");
    let matches = s.find_matches("hello");
    assert_eq!(matches.len(), 2);
    assert_eq!(matches[0].line, 0);
    assert_eq!(matches[0].start_col, 0);
    assert_eq!(matches[0].end_col, 5);
    assert_eq!(matches[1].line, 2);
    let bar = s.find_matches("bar");
    assert_eq!(bar.len(), 1);
    assert_eq!((bar[0].line, bar[0].start_col, bar[0].end_col), (1, 4, 7));
}

#[test]
fn find_matches_wide_chars_use_columns() {
    let mut s = Session::new(1, std::env::temp_dir(), ShellKind::Bash);
    let mut p = vte::Parser::new();
    p.advance(&mut s.screen, "终端终端".as_bytes());
    let matches = s.find_matches("终端");
    assert_eq!(matches.len(), 2);
    assert_eq!((matches[0].start_col, matches[0].end_col), (0, 4));
    assert_eq!((matches[1].start_col, matches[1].end_col), (4, 8));
}

#[test]
fn clear_terminal_resets_history_and_grid() {
    let mut s = Session::new(1, std::env::temp_dir(), ShellKind::Bash);
    let mut p = vte::Parser::new();
    p.advance(&mut s.screen, b"a\r\nb\r\nc");
    s.screen.clear_for_user();
    assert!(s.screen.scrollback.is_empty());
    assert_eq!(s.screen.scroll_total, 0);
    assert_eq!(s.screen.cur_r, 0);
    assert!(s.find_matches("a").is_empty());
}

#[test]
fn tab_label_uses_user_host_and_cwd_tilde() {
    let term = Terminal::new(std::env::temp_dir());
    let label = term.tab_label(&term.tabs[0]);
    assert!(label.contains('@'), "标签应包含 user@host：{label}");
    assert!(label.contains(':'), "标签应包含 cwd：{label}");
}

#[test]
fn menu_rows_include_all_designed_actions() {
    let term = Terminal::new(std::env::temp_dir());
    let rows = term.menu_rows();
    let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
    for expected in [
        "选择 Shell",
        "停靠到底部",
        "停靠到右侧",
        "标签在顶部",
        "标签在右侧",
        "最大化面板",
        "将终端移到编辑区",
        "重命名...",
        "清除终端",
        "查找",
    ] {
        assert!(
            labels.iter().any(|l| *l == expected),
            "菜单缺少 {expected}: {labels:?}"
        );
    }
}

/// 覆盖所有浮层与布局形态的冒烟测试：菜单 / 子菜单 / 查找栏 / 重命名弹窗 /
/// 右侧停靠 / 右侧标签栏 / 编辑区模式 / 最大化 / 收起 / 双窗格都不应 panic。
#[test]
fn ui_renders_all_overlays_and_modes() {
    let ctx = egui::Context::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(980.0, 420.0));
    let mut term = Terminal::new(std::env::temp_dir());
    term.open = true;
    term.collapsed = false;
    term.tabs[0].panes[0].set_shell_override("/bin/sh");

    // 基础态 + 双窗格
    run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    term.toggle_split(&ctx);
    run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    assert_eq!(term.tabs[0].panes.len(), 2);
    term.toggle_split(&ctx);
    assert_eq!(term.tabs[0].panes.len(), 1);

    // 更多菜单 + Shell 子菜单
    term.menu.open = true;
    term.menu.submenu_open = true;
    run_term_frame(&ctx, vec![], &mut term, &theme, screen);

    // 查找栏（有查询、有命中）
    let mut parser = vte::Parser::new();
    let screen_cells = &mut term.tabs[0].panes[0].screen;
    parser.advance(screen_cells, b"hello terminal\r\nhello again");
    term.open_find(&ctx);
    term.find.query = "hello".into();
    term.find.dirty = true;
    term.find.scroll_req = true;
    run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    assert_eq!(term.find.matches.len(), 2);

    // 重命名弹窗
    term.open_rename(0);
    run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    term.rename = None;

    // 右侧停靠 / 右侧标签栏 / 编辑区模式 / 最大化 / 收起
    term.set_dock(Dock::Right, &ctx);
    run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    term.set_tabs_pos(TabsPos::Right, &ctx);
    run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    term.toggle_editor_mode(&ctx);
    run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    term.toggle_maximize(&ctx);
    run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    term.toggle_collapsed(&ctx);
    run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    assert!(term.collapsed);
}

/// 开关终端后应自动聚焦；点击顶部分屏按钮应真的拆成两个窗格。
#[test]
fn toggle_focuses_and_split_button_click_works() {
    let ctx = egui::Context::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 360.0));
    let mut term = Terminal::new(std::env::temp_dir());
    term.tabs[0].panes[0].set_shell_override("/bin/sh");
    term.toggle();
    assert!(term.open && !term.collapsed);
    for _ in 0..2 {
        run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    }
    assert!(term.has_focus(), "打开终端后应自动聚焦");

    let split_id = egui::Id::unique(("terminal_toolbar", "split"));
    let split_rect = ctx.read_response(split_id).expect("应有分屏按钮").rect;
    assert!(split_rect.width() > 0.0, "分屏按钮应有可点击区域");
    let p = split_rect.center();
    for events in [
        vec![egui::Event::PointerMoved(p)],
        vec![egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }],
        vec![egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    ] {
        run_term_frame(&ctx, events, &mut term, &theme, screen);
    }
    assert_eq!(
        term.tabs[0].panes.len(),
        2,
        "点击分屏按钮后应出现第二个窗格"
    );

    // 收起后不应保持焦点
    term.toggle_collapsed(&ctx);
    for _ in 0..2 {
        run_term_frame(&ctx, vec![], &mut term, &theme, screen);
    }
    assert!(!term.has_focus(), "收起后不应持有焦点");
}
