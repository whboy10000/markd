//! 账号中心界面测试：首页登录入口、登录 / 注册弹窗、账号菜单与后端联调。
//!
//! 这里的后端用本地 mock HTTP 服务模拟（真实 socket + ureq 往返），
//! 另有 `#[ignore]` 的联调用例直连运行中的 markd-backend。

use super::harness::*;
use super::*;
use crate::app::account::AuthMode;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MOCK_AUTH_RESPONSE: &str = r#"{
  "user": {
    "id": 1,
    "username": "alice",
    "email": "alice@example.com",
    "phone": null,
    "nickname": "Alice",
    "avatar_url": null,
    "status": "active",
    "email_verified": true,
    "phone_verified": false,
    "preferences": {},
    "last_login_at": null,
    "last_login_ip": null,
    "created_at": "2026-11-01T02:00:00Z",
    "updated_at": "2026-12-29T10:00:00Z"
  },
  "tokens": {
    "token_type": "Bearer",
    "access_token": "mock-access-1",
    "access_expires_at": "2099-01-01T00:00:00Z",
    "expires_in": 900,
    "refresh_token": "mock-refresh-1",
    "refresh_expires_at": "2099-02-01T00:00:00Z"
  }
}"#;

/// 一条预置的 mock 响应：方法 + 路径前缀匹配，命中后消费掉（只回一次）。
struct MockReply {
    method: &'static str,
    path_prefix: &'static str,
    status: u16,
    body: String,
}

fn ok_reply(
    method: &'static str,
    path_prefix: &'static str,
    status: u16,
    body: impl Into<String>,
) -> MockReply {
    MockReply {
        method,
        path_prefix,
        status,
        body: body.into(),
    }
}

struct MockServer {
    base_url: String,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl MockServer {
    /// 已收到的全部原始请求（含请求行 / 头 / 体）。
    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

fn spawn_mock(replies: Vec<MockReply>) -> MockServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("mock 端口绑定失败");
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let requests2 = requests.clone();
    let stop2 = stop.clone();
    let replies = Arc::new(Mutex::new(replies));
    let handle = std::thread::spawn(move || {
        while !stop2.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    // 每个连接独立处理：整套测试并行跑时 CPU 竞争激烈，单线程串行
                    // 读请求会让客户端等超时（`Peer disconnected`），连接被丢弃后
                    // 对应的 mock 响应也会被吞掉，表现为随机失败。
                    let replies = replies.clone();
                    let requests2 = requests2.clone();
                    std::thread::spawn(move || {
                        let Some((method, path, raw)) =
                            read_http_request(stream.try_clone().unwrap())
                        else {
                            return;
                        };
                        requests2.lock().unwrap().push(raw);
                        let (status, body) = {
                            let mut guard = replies.lock().unwrap();
                            match guard
                                .iter()
                                .position(|r| r.method == method && path.starts_with(&r.path_prefix))
                            {
                                Some(i) => {
                                    let r = guard.remove(i);
                                    (r.status, r.body)
                                }
                                None => (
                                    500,
                                    r#"{"error":{"code":"INTERNAL_ERROR","message":"mock 未配置该请求"}}"#
                                        .to_string(),
                                ),
                            }
                        };
                        let _ = write_http_response(stream, status, &body);
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(_) => break,
            }
        }
    });
    MockServer {
        base_url: format!("http://{addr}"),
        requests,
        stop,
        handle: Some(handle),
    }
}

fn read_http_request(mut stream: TcpStream) -> Option<(String, String, String)> {
    // macOS/BSD 的 accept 会继承监听套接字的 O_NONBLOCK：不切回阻塞模式的话，
    // 客户端稍晚几毫秒才把请求写进来，这里的第一次 read 就会直接 WouldBlock
    // 返回 None、连接被丢弃（客户端报 `Peer disconnected` / `Connection reset`）。
    stream.set_nonblocking(false).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .ok()?;
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    let header_end;
    loop {
        let n = stream.read(&mut tmp).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let content_len: usize = head
        .lines()
        .find_map(|l| {
            let lower = l.to_ascii_lowercase();
            lower
                .strip_prefix("content-length:")
                .and_then(|v| v.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    while buf.len() < header_end + content_len {
        let n = stream.read(&mut tmp).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let raw = String::from_utf8_lossy(&buf).to_string();
    let first = raw.lines().next().unwrap_or_default();
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    Some((method, path, raw))
}

fn write_http_response(mut stream: TcpStream, status: u16, body: &str) -> std::io::Result<()> {
    let reason = if (200..300).contains(&status) {
        "OK"
    } else {
        "Error"
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn pointer_click(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    pos: egui::Pos2,
) {
    run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(pos)]);
    run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, true)]);
    run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(pos, false)]);
    run_real_frame_stable_ext(ctx, app, frame, vec![]);
    run_real_frame_stable_ext(ctx, app, frame, vec![]);
}

fn frame_shapes(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
) -> Vec<egui::epaint::ClippedShape> {
    run_real_frame_stable_ext(ctx, app, frame, vec![]).0
}

fn text_pos(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<egui::Pos2> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == text => {
            Some(t.pos + t.galley.rect.center().to_vec2())
        }
        _ => None,
    })
}

/// 文本出现多次时取最靠下的一个（例如弹窗里「登录」既是页签文案又是主按钮文案）。
fn text_pos_max_y(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<egui::Pos2> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == text => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .max_by(|a, b| a.y.total_cmp(&b.y))
}

fn has_text(shapes: &[egui::epaint::ClippedShape], text: &str) -> bool {
    shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => t.galley.text() == text,
        _ => false,
    })
}

/// 等后台任务落地：最多 `max_ms` 毫秒，期间反复跑真实帧。
fn pump_until(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    max_ms: u64,
    cond: impl Fn(&MarkdApp) -> bool,
) -> bool {
    let start = Instant::now();
    loop {
        run_real_frame_stable_ext(ctx, app, frame, vec![]);
        if cond(app) {
            return true;
        }
        if start.elapsed() > Duration::from_millis(max_ms) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// 去掉 JSON 里的空白（ureq 的 send_json 会 pretty print）。
fn compact_json(body: &str) -> String {
    body.chars().filter(|c| !c.is_whitespace()).collect()
}

/// 等弹窗完成首帧布局（egui Modal 第一帧只测量、第二帧才画到最终位置）。
fn settle(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame) {
    frame_shapes(ctx, app, frame);
    frame_shapes(ctx, app, frame);
}

fn key_event(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }
}

fn setup() -> (egui::Context, MarkdApp, eframe::Frame) {
    (
        egui::Context::default(),
        test_app(),
        eframe::Frame::_new_kittest(),
    )
}

// ===========================================================================
// 纯界面交互（不联网）
// ===========================================================================

/// 首页顶栏最右侧是「登录」按钮；点开弹窗默认在登录页，可切到注册页，Esc 关闭。
#[test]
fn home_login_button_opens_dialog_and_tabs_switch() {
    let (ctx, mut app, mut frame) = setup();
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let login_pos = text_pos(&shapes, "登录").expect("首页顶栏应有「登录」按钮");
    assert!(
        login_pos.y < 100.0,
        "登录按钮应位于主界面顶栏，实际 y={}",
        login_pos.y
    );
    assert!(!app.account.dialog_open);

    pointer_click(&ctx, &mut app, &mut frame, login_pos);
    assert!(app.account.dialog_open, "点击登录按钮应打开登录弹窗");
    assert_eq!(app.account.mode, AuthMode::Login);

    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for t in [
        "登录 Markd",
        "账号",
        "密码",
        "记住账号和密码",
        "还没有账号？",
        "立即注册",
    ] {
        assert!(has_text(&shapes, t), "登录弹窗应包含「{t}」");
    }
    let switch = text_pos(&shapes, "立即注册").expect("应有「立即注册」链接");
    pointer_click(&ctx, &mut app, &mut frame, switch);
    assert_eq!(
        app.account.mode,
        AuthMode::Register,
        "点立即注册应切到注册页"
    );
    assert!(app.account.dialog_open);

    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for t in [
        "注册 Markd 账号",
        "用户名",
        "邮箱（可选）",
        "确认密码",
        "注册并登录",
        "已有账号？",
        "去登录",
    ] {
        assert!(has_text(&shapes, t), "注册弹窗应包含「{t}」");
    }
    // 注册页没有「记住账号和密码」
    assert!(
        !has_text(&shapes, "记住账号和密码"),
        "注册页不应出现记住账号和密码选项"
    );

    // 点底部「去登录」切回登录页
    let back = text_pos(&shapes, "去登录").expect("应有「去登录」链接");
    pointer_click(&ctx, &mut app, &mut frame, back);
    assert_eq!(app.account.mode, AuthMode::Login);

    // Esc 关闭弹窗
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![key_event(egui::Key::Escape)],
    );
    assert!(!app.account.dialog_open, "Esc 应关闭登录弹窗");
}

/// 弹窗卡片矩形（egui Modal 把内容包在 `Shape::Vec` 里，卡片宽 340 + 左右内边距 26）。
fn modal_card_rect(shapes: &[egui::epaint::ClippedShape]) -> Option<egui::Rect> {
    fn scan(shape: &egui::Shape) -> Option<egui::Rect> {
        match shape {
            // 卡片本体带 1px 描边；阴影同宽同高但没有描边，要跳过
            egui::Shape::Rect(r)
                if (r.rect.width() - 392.0).abs() < 6.0
                    && r.rect.height() > 250.0
                    && r.stroke.width > 0.0 =>
            {
                Some(r.rect)
            }
            egui::Shape::Vec(v) => v.iter().find_map(scan),
            _ => None,
        }
    }
    shapes.iter().rev().find_map(|cs| scan(&cs.shape))
}

/// 弹窗里点 × 也能关闭，且关闭时会清空密码草稿。
#[test]
fn dialog_close_button_clears_passwords() {
    let (ctx, mut app, mut frame) = setup();
    app.account.open_login();
    app.account.login_identifier = "alice".into();
    app.account.login_password = "secret-pass".into();
    settle(&ctx, &mut app, &mut frame);
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let card = modal_card_rect(&shapes).expect("应能定位登录弹窗卡片");
    // 关闭按钮：卡片右上角，右内边距 26、按钮 30×30，垂直居中于 46 高的头部（上内边距 24）。
    let close_pos = egui::pos2(card.right() - 26.0 - 15.0, card.top() + 24.0 + 23.0);
    pointer_click(&ctx, &mut app, &mut frame, close_pos);
    assert!(!app.account.dialog_open, "点 × 应关闭弹窗");
    assert!(
        app.account.login_password.is_empty(),
        "关闭时应清空密码草稿"
    );
    assert_eq!(
        app.account.login_identifier, "alice",
        "账号可保留方便下次登录"
    );
}

/// 注册表单的本地校验：用户名过短、密码过短、两次密码不一致都会就地报错且不发请求。
#[test]
fn register_form_local_validation_blocks_submit() {
    let (ctx, mut app, mut frame) = setup();
    app.account.open_login();
    settle(&ctx, &mut app, &mut frame);
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    // 顶部分段切换里有「注册」页签
    let register_tab = text_pos(&shapes, "注册").expect("应有注册页签");
    pointer_click(&ctx, &mut app, &mut frame, register_tab);
    assert_eq!(app.account.mode, AuthMode::Register);

    // 错误提示条出现后主按钮会整体下移，所以每次点击前都按最新帧重新定位。
    let click_submit = |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame| {
        let shapes = frame_shapes(ctx, app, frame);
        let submit = text_pos_max_y(&shapes, "注册并登录").expect("应有「注册并登录」主按钮");
        pointer_click(ctx, app, frame, submit);
    };

    app.account.reg_username = "ab".into();
    app.account.reg_password = "Passw0rd!".into();
    app.account.reg_confirm = "Passw0rd!".into();
    click_submit(&ctx, &mut app, &mut frame);
    assert_eq!(
        app.account.error.as_deref(),
        Some("用户名长度需在 3-50 个字符之间")
    );
    assert!(app.account.dialog_open);
    assert!(!app.account.busy);
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    assert!(has_text(&shapes, "用户名长度需在 3-50 个字符之间"));

    // 用户名含空格
    app.account.reg_username = "bad name".into();
    click_submit(&ctx, &mut app, &mut frame);
    assert_eq!(app.account.error.as_deref(), Some("用户名不能包含空格或 @"));

    // 密码过短
    app.account.reg_username = "newuser".into();
    app.account.reg_password = "short".into();
    app.account.reg_confirm = "short".into();
    click_submit(&ctx, &mut app, &mut frame);
    assert_eq!(
        app.account.error.as_deref(),
        Some("密码长度需在 8-128 个字符之间")
    );

    // 两次密码不一致
    app.account.reg_password = "Passw0rd!".into();
    app.account.reg_confirm = "Passw0rd?".into();
    click_submit(&ctx, &mut app, &mut frame);
    assert_eq!(app.account.error.as_deref(), Some("两次输入的密码不一致"));
}

// ===========================================================================
// 与后端（mock）联调
// ===========================================================================

/// 登录成功 → 顶栏变成头像 + 昵称 → 点账号胶囊打开「个人中心」标签页 →
/// 点顶栏「退出账号」→ 关闭个人中心并恢复「登录」胶囊。
#[test]
fn login_against_mock_backend_then_open_profile_and_logout() {
    let mut replies = vec![
        ok_reply("POST", "/api/v1/auth/login", 200, MOCK_AUTH_RESPONSE),
        ok_reply("POST", "/api/v1/auth/logout", 200, r#"{"ok":true}"#),
    ];
    // 登录成功后客户端会在后台拉会员快照与官方云盘工作区，mock 一并返回，
    // 避免未配置的 500 覆盖登录欢迎提示。
    for _ in 0..3 {
        replies.push(ok_reply("GET", "/api/v1/me/membership", 200, "{}"));
        replies.push(ok_reply("GET", "/api/v1/membership/plans", 200, "{}"));
        replies.push(ok_reply(
            "GET",
            "/api/v1/cloud/workspace",
            200,
            r#"{"workspace_id":"ws-mock"}"#,
        ));
        replies.push(ok_reply(
            "GET",
            "/api/v1/cloud/files",
            200,
            r#"{"files":[]}"#,
        ));
        replies.push(ok_reply(
            "GET",
            "/api/v1/cloud/usage",
            200,
            r#"{"bytes_used":0}"#,
        ));
    }
    let server = spawn_mock(replies);
    let (ctx, mut app, mut frame) = setup();
    app.account.set_base_url(&server.base_url);

    // 从首页点击「登录」打开弹窗
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let login_pos = text_pos(&shapes, "登录").expect("首页顶栏应有「登录」按钮");
    pointer_click(&ctx, &mut app, &mut frame, login_pos);
    assert!(app.account.dialog_open);

    // 填入账号密码
    app.account.login_identifier = "alice".into();
    app.account.login_password = "Test@1234".into();
    app.account.remember_me = true;
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let submit = text_pos_max_y(&shapes, "登录").expect("登录弹窗应有主按钮「登录」");
    pointer_click(&ctx, &mut app, &mut frame, submit);

    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| a
            .account
            .account
            .is_some()),
        "mock 后端应返回登录成功"
    );
    let acc = app.account.account.clone().unwrap();
    assert_eq!(acc.user.username, "alice");
    assert_eq!(acc.tokens.access_token, "mock-access-1");
    assert!(!app.account.dialog_open, "登录成功后弹窗应关闭");
    assert!(
        app.status.contains("欢迎回来，Alice"),
        "应弹出欢迎提示，实际：{}",
        app.status
    );

    // 检查发出的登录请求：路径、JSON 字段
    let reqs = server.requests();
    let login_req = reqs
        .iter()
        .find(|r| r.starts_with("POST /api/v1/auth/login"))
        .expect("应发出登录请求");
    let body = compact_json(login_req.split("\r\n\r\n").nth(1).unwrap_or_default());
    assert!(
        body.contains(r#""identifier":"alice""#),
        "请求体缺 identifier：{body}"
    );
    assert!(body.contains(r#""password":"Test@1234""#));
    assert!(body.contains(r#""remember_me":true"#));

    // 顶栏现在显示已登录昵称
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    assert!(
        !has_text(&shapes, "登录"),
        "已登录后顶栏不再显示「登录」胶囊"
    );
    let chip = text_pos(&shapes, "Alice").expect("顶栏应显示用户昵称 Alice");
    assert!(chip.y < 100.0);

    // 点账号胶囊：像 WPS 一样打开「个人中心」标签页
    pointer_click(&ctx, &mut app, &mut frame, chip);
    assert!(
        app.profile_page_active(),
        "点击已登录账号胶囊应打开个人中心标签页"
    );
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for t in [
        "个人中心",
        "当前方案",
        "免费版",
        "会员权益",
        "我的订单",
        "会员流水",
        "账号与设备",
        "立即开通",
        "兑换码",
    ] {
        assert!(has_text(&shapes, t), "个人中心页应包含「{t}」");
    }
    for t in [
        "签到",
        "Markd 超级会员",
        "Markd 天使会员",
        "我的积分",
        "我的勋章",
    ] {
        assert!(!has_text(&shapes, t), "个人中心页不应再出现占位项「{t}」");
    }

    // 点顶栏「退出账号」
    let logout_pos = text_pos(&shapes, "退出账号").expect("个人中心顶栏应有退出账号");
    pointer_click(&ctx, &mut app, &mut frame, logout_pos);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| a
            .account
            .account
            .is_none()),
        "退出登录后本地登录态应清空"
    );
    assert!(!app.profile_page_active(), "退出账号后应关闭个人中心标签页");
    assert_eq!(app.status, "已退出登录");
    let reqs = server.requests();
    let logout_req = reqs
        .iter()
        .find(|r| r.starts_with("POST /api/v1/auth/logout"))
        .expect("应发出退出登录请求");
    assert!(
        logout_req
            .to_ascii_lowercase()
            .contains("authorization: bearer mock-access-1"),
        "退出请求应携带 Bearer access token：{logout_req}"
    );

    // 退出后顶栏恢复「登录」胶囊
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    assert!(text_pos(&shapes, "登录").is_some());
}

/// 个人中心「账号与设备」页：拉取登录设备列表 → 点「下线」吊销其他会话 → 列表移除该设备。
#[test]
fn profile_devices_tab_loads_and_revokes_sessions() {
    let sessions = r#"[
      {"id":1,"device_name":"MacBook Pro","platform":"macOS","ip_address":"127.0.0.1","user_agent":"markd/1","last_used_at":"2026-12-29T10:00:00Z","created_at":"2026-12-29T09:00:00Z","expires_at":"2099-01-01T00:00:00Z","current":true},
      {"id":2,"device_name":"Windows PC","platform":"Windows","ip_address":"10.0.0.8","user_agent":"markd/1","last_used_at":"2026-12-28T10:00:00Z","created_at":"2026-12-28T09:00:00Z","expires_at":"2099-01-01T00:00:00Z","current":false}
    ]"#;
    let server = spawn_mock(vec![
        ok_reply("POST", "/api/v1/auth/login", 200, MOCK_AUTH_RESPONSE),
        ok_reply("GET", "/api/v1/me/sessions", 200, sessions),
        ok_reply("DELETE", "/api/v1/me/sessions/2", 200, ""),
    ]);
    let (ctx, mut app, mut frame) = setup();
    app.account.set_base_url(&server.base_url);

    // 登录
    app.account.login_identifier = "alice".into();
    app.account.login_password = "Test@1234".into();
    app.account.submit_login(&ctx);
    assert!(pump_until(&ctx, &mut app, &mut frame, 10000, |a| a
        .account
        .account
        .is_some()));

    // 点首页账号胶囊 → 打开个人中心
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let chip = text_pos(&shapes, "Alice").expect("顶栏应显示 Alice");
    pointer_click(&ctx, &mut app, &mut frame, chip);
    assert!(app.profile_page_active());

    // 切到「账号与设备」页签
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let tab = text_pos(&shapes, "账号与设备").expect("应有账号与设备页签");
    pointer_click(&ctx, &mut app, &mut frame, tab);
    assert_eq!(
        app.profile.tab,
        crate::app::profile::ProfileTab::Devices,
        "点击页签应切到账号与设备"
    );
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| matches!(
            a.profile.sessions,
            crate::app::profile::SessionsState::Loaded(_)
        )),
        "应自动拉取登录设备列表"
    );

    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for t in [
        "在线设备：2 台",
        "登录设备",
        "MacBook Pro",
        "Windows PC",
        "当前设备",
        "本机在线",
        "下线",
    ] {
        assert!(has_text(&shapes, t), "账号与设备页应包含「{t}」");
    }
    for t in ["账号安全评分：", "绑定手机", "二步验证"] {
        assert!(!has_text(&shapes, t), "账号与设备页不应再出现占位项「{t}」");
    }

    // 点「下线」吊销 Windows PC 会话
    let off = text_pos(&shapes, "下线").expect("其他设备应有下线按钮");
    pointer_click(&ctx, &mut app, &mut frame, off);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| matches!(
            &a.profile.sessions,
            crate::app::profile::SessionsState::Loaded(l) if l.len() == 1
        )),
        "下线成功后列表应移除该设备"
    );
    let reqs = server.requests();
    assert!(
        reqs.iter()
            .any(|r| r.starts_with("DELETE /api/v1/me/sessions/2")),
        "应发出 DELETE /api/v1/me/sessions/2，实际：{:?}",
        reqs.iter()
            .map(|r| r.lines().next().unwrap_or("").to_string())
            .collect::<Vec<_>>()
    );
    let del = reqs
        .iter()
        .find(|r| r.starts_with("DELETE /api/v1/me/sessions/2"))
        .unwrap();
    assert!(
        del.to_ascii_lowercase()
            .contains("authorization: bearer mock-access-1")
    );
    assert_eq!(app.status, "已下线该设备");
}

/// 记住上次登录的账号和密码：登录 → 退出 → 再打开登录弹窗自动回填；取消勾选后清掉记忆。
#[test]
fn remember_credentials_after_logout_prefills_login_form() {
    let dir = std::env::temp_dir().join(format!(
        "markd-ui-remember-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let account_path = dir.join("account.json");
    let remember_path = dir.join("remember.json");

    let server = spawn_mock(vec![
        ok_reply("POST", "/api/v1/auth/login", 200, MOCK_AUTH_RESPONSE),
        ok_reply("POST", "/api/v1/auth/logout", 200, r#"{"ok":true}"#),
        ok_reply("POST", "/api/v1/auth/login", 200, MOCK_AUTH_RESPONSE),
        ok_reply("POST", "/api/v1/auth/logout", 200, r#"{"ok":true}"#),
        ok_reply("POST", "/api/v1/auth/login", 200, MOCK_AUTH_RESPONSE),
    ]);
    let (ctx, mut app, mut frame) = setup();
    app.account = crate::app::account::AccountUi::new_file_store(account_path.clone());
    app.account.set_base_url(&server.base_url);

    // 第一次登录（默认勾选「记住账号和密码」）
    app.account.login_identifier = "alice".into();
    app.account.login_password = "Test@1234".into();
    app.account.remember_me = true;
    app.account.submit_login(&ctx);
    assert!(pump_until(&ctx, &mut app, &mut frame, 10000, |a| a
        .account
        .account
        .is_some()));
    assert!(remember_path.is_file(), "登录成功后应写入 remember.json");
    let saved = std::fs::read_to_string(&remember_path).unwrap();
    assert!(
        saved.contains("\"alice\"") && saved.contains("Test@1234"),
        "应记住账号与密码：{saved}"
    );

    // 退出登录：本地登录态清掉，但记住的凭据保留
    app.account.logout(&ctx);
    assert!(pump_until(&ctx, &mut app, &mut frame, 10000, |a| a
        .account
        .account
        .is_none()));
    assert!(remember_path.is_file(), "退出登录不应清掉记住的账号密码");
    assert!(!account_path.exists(), "退出登录应清掉登录态文件");

    // 再打开登录弹窗：账号、密码已自动回填，直接点登录即可
    app.account.open_login();
    assert!(app.account.dialog_open);
    assert_eq!(app.account.login_identifier, "alice", "应回填上次账号");
    assert_eq!(app.account.login_password, "Test@1234", "应回填上次密码");
    assert!(app.account.remember_me, "记住账号和密码保持勾选");
    // 已经有账号密码，不需要再输入直接提交就能登录
    app.account.submit_login(&ctx);
    assert!(pump_until(&ctx, &mut app, &mut frame, 10000, |a| a
        .account
        .account
        .is_some()));

    // 取消勾选后退出再登录：不再回填密码，记忆文件被清掉
    app.account.logout(&ctx);
    assert!(pump_until(&ctx, &mut app, &mut frame, 10000, |a| a
        .account
        .account
        .is_none()));
    app.account.open_login();
    app.account.remember_me = false;
    app.account.login_identifier = "alice".into();
    app.account.login_password = "Test@1234".into();
    app.account.submit_login(&ctx);
    assert!(pump_until(&ctx, &mut app, &mut frame, 10000, |a| a
        .account
        .account
        .is_some()));
    assert!(!remember_path.exists(), "取消勾选后应清掉记住的账号密码");
    app.account.open_login();
    assert!(
        app.account.login_password.is_empty(),
        "取消记住后不再回填密码"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// 后端返回业务错误（409 用户名已被占用）时弹窗保持打开并展示后端 message。
#[test]
fn register_backend_error_is_shown_in_dialog() {
    let server = spawn_mock(vec![ok_reply(
        "POST",
        "/api/v1/auth/register",
        409,
        r#"{"error":{"code":"USERNAME_TAKEN","message":"用户名已被占用"}}"#,
    )]);
    let (ctx, mut app, mut frame) = setup();
    app.account.set_base_url(&server.base_url);
    app.account.open_login();
    app.account.switch_mode_for_test(AuthMode::Register);
    app.account.reg_username = "newuser".into();
    app.account.reg_email = "  NewUser@Example.com ".into();
    app.account.reg_password = "Passw0rd!".into();
    app.account.reg_confirm = "Passw0rd!".into();
    settle(&ctx, &mut app, &mut frame);

    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let submit = text_pos_max_y(&shapes, "注册并登录").expect("应有注册主按钮");
    pointer_click(&ctx, &mut app, &mut frame, submit);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| {
            !a.account.busy && a.account.error.is_some()
        }),
        "注册请求应在超时前返回错误"
    );
    assert!(app.account.dialog_open, "注册失败时弹窗应保持打开");
    assert_eq!(app.account.error.as_deref(), Some("用户名已被占用"));
    assert!(app.account.account.is_none());
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    assert!(
        has_text(&shapes, "用户名已被占用"),
        "弹窗内应展示后端错误文案"
    );

    let reqs = server.requests();
    let reg_req = reqs
        .iter()
        .find(|r| r.starts_with("POST /api/v1/auth/register"))
        .expect("应发出注册请求");
    let body = compact_json(reg_req.split("\r\n\r\n").nth(1).unwrap_or_default());
    assert!(
        body.contains(r#""email":"newuser@example.com""#),
        "邮箱应 trim + 转小写后提交：{body}"
    );
    assert!(body.contains(r#""username":"newuser""#));
    assert!(body.contains(r#""password":"Passw0rd!""#));
}

/// 后端没启动（连接被拒绝）时，错误提示是中文的网络错误而不是崩溃。
#[test]
fn login_network_error_is_shown() {
    let (ctx, mut app, mut frame) = setup();
    // 端口 1 肯定没服务在监听
    app.account.set_base_url("http://127.0.0.1:1");
    app.account.open_login();
    app.account.login_identifier = "alice".into();
    app.account.login_password = "Test@1234".into();
    settle(&ctx, &mut app, &mut frame);
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let submit = text_pos_max_y(&shapes, "登录").expect("应有登录主按钮");
    pointer_click(&ctx, &mut app, &mut frame, submit);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 5000, |a| !a.account.busy
            && a.account.error.is_some()),
        "连接失败应快速返回"
    );
    let err = app.account.error.clone().unwrap_or_default();
    assert!(
        err.contains("无法连接到账号服务"),
        "网络错误提示应可读，实际：{err}"
    );
    assert!(app.account.dialog_open);
    assert!(app.account.account.is_none());
}

// ===========================================================================
// 真实后端联调（默认忽略）
// ===========================================================================

/// 直连运行中的 markd-backend（127.0.0.1:8080）：用种子账号 alice 走完整界面链路。
/// 运行：`cargo test -p markd-ui --lib account:: -- --ignored --nocapture`
#[test]
#[ignore = "需要本机 markd-backend 正在运行（127.0.0.1:8080）"]
fn live_login_and_logout_against_real_backend() {
    let (ctx, mut app, mut frame) = setup();
    app.account.set_base_url(
        &std::env::var("MARKD_BACKEND_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".into()),
    );
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let login_pos = text_pos(&shapes, "登录").expect("首页顶栏应有「登录」按钮");
    pointer_click(&ctx, &mut app, &mut frame, login_pos);
    app.account.login_identifier = "alice".into();
    app.account.login_password = "Test@1234".into();
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let submit = text_pos_max_y(&shapes, "登录").expect("应有登录主按钮");
    pointer_click(&ctx, &mut app, &mut frame, submit);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 5000, |a| a
            .account
            .account
            .is_some()
            || a.account.error.is_some()),
        "真实后端登录应在 5 秒内返回"
    );
    assert_eq!(app.account.error, None, "真实后端登录不应报错");
    let acc = app.account.account.clone().expect("应已登录");
    assert_eq!(acc.user.username, "alice");
    assert_eq!(acc.user.nickname.as_deref(), Some("Alice"));
    assert!(!app.account.dialog_open);

    // 点头像 → 打开个人中心 → 点「退出账号」
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let chip = text_pos(&shapes, "Alice").expect("顶栏应显示 Alice");
    pointer_click(&ctx, &mut app, &mut frame, chip);
    assert!(app.profile_page_active(), "点击头像应打开个人中心标签页");
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let logout_pos = text_pos(&shapes, "退出账号").expect("个人中心顶栏应有退出账号");
    pointer_click(&ctx, &mut app, &mut frame, logout_pos);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 5000, |a| a
            .account
            .account
            .is_none()),
        "真实后端退出登录应在 5 秒内完成"
    );
    assert_eq!(app.status, "已退出登录");
}

/// 真实后端联调：登录 → 打开个人中心 → 拉取真实会员快照 / 套餐 → 切到「我的订单」拉订单 → 退出。
///
/// 只读校验（不下单、不兑换），不会消耗或延长真实账号的会员有效期。
#[test]
#[ignore = "需要本机 markd-backend 正在运行（127.0.0.1:8080）且有 alice 账号"]
fn live_membership_center_against_real_backend() {
    let (ctx, mut app, mut frame) = setup();
    app.account.set_base_url(
        &std::env::var("MARKD_BACKEND_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".into()),
    );
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let login_pos = text_pos(&shapes, "登录").expect("首页顶栏应有「登录」按钮");
    pointer_click(&ctx, &mut app, &mut frame, login_pos);
    app.account.login_identifier = "alice".into();
    app.account.login_password = "Test@1234".into();
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let submit = text_pos_max_y(&shapes, "登录").expect("应有登录主按钮");
    pointer_click(&ctx, &mut app, &mut frame, submit);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 5000, |a| a
            .account
            .account
            .is_some()
            || a.account.error.is_some()),
        "真实后端登录应在 5 秒内返回"
    );
    assert_eq!(app.account.error, None, "真实后端登录不应报错");

    // 点头像打开个人中心：自动拉取套餐 + 会员快照。
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let chip = text_pos(&shapes, "Alice").expect("顶栏应显示 Alice");
    pointer_click(&ctx, &mut app, &mut frame, chip);
    assert!(app.profile_page_active(), "点击头像应打开个人中心标签页");
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 8000, |a| {
            a.membership.cache.is_some() && matches!(a.membership.plans, membership::Load::Ready(_))
        }),
        "个人中心应在 8 秒内拉到真实套餐与会员快照"
    );
    assert_eq!(app.membership.snapshot_error, None);
    let tier = app.membership.tier_label();
    assert!(!tier.is_empty(), "真实快照应给出会员等级文案");
    // alice 是种子数据里的付费会员：`ai.assistant` 权益必须放行。
    assert!(
        app.membership_has("ai.assistant"),
        "示例会员 alice 应拥有 ai.assistant 权益（tier={tier}）"
    );
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for expected in ["会员权益", "我的订单", "兑换码", "当前方案"] {
        assert!(
            any_text_contains(&shapes, expected),
            "真实个人中心应显示「{expected}」"
        );
    }

    // 切到「我的订单」：自动拉取真实订单列表。
    let tab = text_pos(&shapes, "我的订单").expect("应有「我的订单」导航");
    pointer_click(&ctx, &mut app, &mut frame, tab);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 8000, |a| matches!(
            a.membership.orders,
            membership::Load::Ready(_)
        )),
        "「我的订单」应在 8 秒内返回真实订单列表"
    );

    // 退出登录：会员缓存应随会话清空，恢复免费基线。
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let logout_pos = text_pos(&shapes, "退出账号").expect("个人中心顶栏应有退出账号");
    pointer_click(&ctx, &mut app, &mut frame, logout_pos);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 5000, |a| a
            .account
            .account
            .is_none()),
        "真实后端退出登录应在 5 秒内完成"
    );
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| a
            .membership
            .cache
            .is_none()),
        "退出登录后应清空会员权益缓存"
    );
    assert!(!app.membership_has("ai.assistant"));
}

// ===========================================================================
// 会员体系（真实接口 mock 联调）
// ===========================================================================

const MOCK_PLANS: &str = r#"{
  "server_time": "2026-12-31T00:00:00Z",
  "channels": ["mock"],
  "plans": [
    {
      "id": 1, "code": "free", "tier": "free", "name": "免费版", "description": "基础功能永久免费",
      "price_cents": 0, "currency": "CNY", "billing_cycle": "none", "auto_renew": false,
      "features": [
        {"feature_key": "export.pdf", "name": "PDF 无水印导出", "kind": "boolean", "enabled": false},
        {"feature_key": "ai.assistant", "name": "AI 助手", "kind": "boolean", "enabled": false},
        {"feature_key": "formula.ocr.monthly", "name": "公式识别", "kind": "quota", "enabled": true, "quota_limit": 20, "quota_period": "month"}
      ]
    },
    {
      "id": 2, "code": "pro_monthly", "tier": "pro", "name": "专业版 · 月付", "description": "每月续订，随时取消",
      "price_cents": 2900, "original_price_cents": 3900, "currency": "CNY", "billing_cycle": "month",
      "duration_days": 30, "auto_renew": true,
      "features": [
        {"feature_key": "export.pdf", "name": "PDF 无水印导出", "kind": "boolean", "enabled": true},
        {"feature_key": "ai.assistant", "name": "AI 助手", "kind": "boolean", "enabled": true},
        {"feature_key": "formula.ocr.monthly", "name": "公式识别", "kind": "quota", "enabled": true, "quota_limit": 1000, "quota_period": "month"}
      ]
    },
    {
      "id": 3, "code": "pro_yearly", "tier": "pro", "name": "专业版 · 年付", "description": "一次订阅全年",
      "price_cents": 19900, "original_price_cents": 34800, "currency": "CNY", "billing_cycle": "year",
      "duration_days": 365, "auto_renew": true, "badge": "推荐",
      "features": [
        {"feature_key": "export.pdf", "name": "PDF 无水印导出", "kind": "boolean", "enabled": true},
        {"feature_key": "ai.assistant", "name": "AI 助手", "kind": "boolean", "enabled": true},
        {"feature_key": "formula.ocr.monthly", "name": "公式识别", "kind": "quota", "enabled": true, "quota_limit": 1000, "quota_period": "month"}
      ]
    }
  ]
}"#;

const MOCK_FREE_SNAPSHOT: &str = r#"{
  "server_time": "2026-12-31T00:00:00Z", "user_id": 1, "tier": "free", "state": "free",
  "plan_code": null, "plan_name": null, "started_at": null, "expires_at": null,
  "is_lifetime": false, "auto_renew": false, "features": [], "license": null
}"#;

const MOCK_PRO_SNAPSHOT: &str = r#"{
  "server_time": "2026-12-31T00:00:00Z", "user_id": 1, "tier": "pro", "state": "active",
  "plan_code": "pro_monthly", "plan_name": "专业版 · 月付",
  "started_at": "2026-12-31T00:00:00Z", "expires_at": "2027-01-30T00:00:00Z",
  "is_lifetime": false, "auto_renew": true,
  "features": [
    {"feature_key": "export.pdf", "name": "PDF 无水印导出", "kind": "boolean", "enabled": true, "source": "plan"},
    {"feature_key": "ai.assistant", "name": "AI 助手", "kind": "boolean", "enabled": true, "source": "plan"},
    {"feature_key": "formula.ocr.monthly", "name": "公式识别", "kind": "quota", "enabled": true, "source": "plan", "quota_limit": 1000, "quota_period": "month", "used": 5, "remaining": 995}
  ],
  "license": null
}"#;

const MOCK_ORDER_PENDING: &str = r#"{
  "out_trade_no": "MK202612310001", "plan_id": 2, "plan_code": "pro_monthly", "plan_name": "专业版 · 月付",
  "amount_cents": 2900, "currency": "CNY", "channel": "mock", "status": "pending",
  "subject": "专业版 · 月付", "pay_expires_at": "2099-01-01T00:00:00Z", "paid_at": null,
  "closed_at": null, "created_at": "2026-12-31T00:00:00Z",
  "pay_url": "http://127.0.0.1/api/v1/payments/mock/pay?out_trade_no=MK202612310001",
  "qr_code": null, "server_time": "2026-12-31T00:00:00Z"
}"#;

const MOCK_ORDER_PAID: &str = r#"{
  "out_trade_no": "MK202612310001", "plan_id": 2, "plan_code": "pro_monthly", "plan_name": "专业版 · 月付",
  "amount_cents": 2900, "currency": "CNY", "channel": "mock", "status": "paid",
  "subject": "专业版 · 月付", "pay_expires_at": "2099-01-01T00:00:00Z",
  "paid_at": "2026-12-31T00:01:00Z", "closed_at": null, "created_at": "2026-12-31T00:00:00Z",
  "pay_url": null, "qr_code": null, "server_time": "2026-12-31T00:01:00Z"
}"#;

const MOCK_ORDER_CLOSED: &str = r#"{
  "out_trade_no": "MK202612310001", "plan_id": 2, "plan_code": "pro_monthly", "plan_name": "专业版 · 月付",
  "amount_cents": 2900, "currency": "CNY", "channel": "mock", "status": "closed",
  "subject": "专业版 · 月付", "pay_expires_at": "2099-01-01T00:00:00Z", "paid_at": null,
  "closed_at": "2026-12-31T00:02:00Z", "created_at": "2026-12-31T00:00:00Z",
  "pay_url": null, "qr_code": null, "server_time": "2026-12-31T00:02:00Z"
}"#;

/// 精确文本匹配之外，还允许按「包含」判断（动态拼出来的文案用）。
fn any_text_contains(shapes: &[egui::epaint::ClippedShape], needle: &str) -> bool {
    shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => t.galley.text().contains(needle),
        _ => false,
    })
}

fn mock_login(app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, base: &str) {
    app.account.set_base_url(base);
    app.account.login_identifier = "alice".into();
    app.account.login_password = "Test@1234".into();
    app.account.submit_login(ctx);
    assert!(
        pump_until(ctx, app, frame, 10000, |a| a.account.account.is_some()),
        "mock 登录未完成：error={:?} status={:?}",
        app.account.error,
        app.status
    );
}

/// 登录后自动拉取套餐与会员快照：免费用户在个人中心看到真实套餐、权益对比与价格。
#[test]
fn profile_shows_real_plans_and_benefit_compare() {
    let server = spawn_mock(vec![
        ok_reply("POST", "/api/v1/auth/login", 200, MOCK_AUTH_RESPONSE),
        ok_reply("GET", "/api/v1/membership/plans", 200, MOCK_PLANS),
        ok_reply("GET", "/api/v1/me/membership", 200, MOCK_FREE_SNAPSHOT),
    ]);
    let (ctx, mut app, mut frame) = setup();
    mock_login(&mut app, &ctx, &mut frame, &server.base_url);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| {
            a.membership.cache.is_some() && a.membership.plans.ready().is_some()
        }),
        "登录后应自动拉取套餐与会员快照"
    );
    assert!(!app.membership.is_member(), "免费快照不应判定为会员");
    assert!(!app.membership_has("export.pdf"));
    assert!(!app.membership_has("ai.assistant"));
    assert_eq!(app.membership.tier_label(), "免费版");

    app.open_profile_tab();
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for t in [
        "选择套餐",
        "专业版 · 月付",
        "专业版 · 年付",
        "¥29.00",
        "¥199.00",
        "¥0.97",
        "¥0.55",
        "推荐",
        "立即开通",
        "会员权益对比",
        "PDF 无水印导出",
        "AI 助手",
        "20 次/月",
        "1000 次/月",
    ] {
        assert!(
            has_text(&shapes, t) || any_text_contains(&shapes, t),
            "会员权益页应包含「{t}」"
        );
    }
    // 默认选中带「推荐」标的年付套餐
    assert!(
        has_text(&shapes, "立即开通 专业版 · 年付 · ¥199.00"),
        "默认应选中推荐套餐"
    );

    // 点月付卡片切换选中，按钮文案随之变化
    let monthly = text_pos(&shapes, "专业版 · 月付").expect("应有月付卡片");
    pointer_click(&ctx, &mut app, &mut frame, monthly);
    assert_eq!(app.profile.selected_plan.as_deref(), Some("pro_monthly"));
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    assert!(has_text(&shapes, "立即开通 专业版 · 月付 · ¥29.00"));

    // 套餐列表是公开接口；会员快照必须带登录令牌
    let reqs = server.requests();
    assert!(
        reqs.iter()
            .any(|r| r.starts_with("GET /api/v1/membership/plans")),
        "应请求套餐列表"
    );
    let snap_req = reqs
        .iter()
        .find(|r| r.starts_with("GET /api/v1/me/membership "))
        .expect("应请求会员快照");
    assert!(
        snap_req
            .to_ascii_lowercase()
            .contains("bearer mock-access-1")
    );
}

/// 免费版点「AI助手」被拦截并弹出升级引导；开通会员后同一入口直接放行。
#[test]
fn ai_assistant_is_gated_for_free_user_and_open_for_member() {
    let server = spawn_mock(vec![
        ok_reply("POST", "/api/v1/auth/login", 200, MOCK_AUTH_RESPONSE),
        ok_reply("GET", "/api/v1/membership/plans", 200, MOCK_PLANS),
        ok_reply("GET", "/api/v1/me/membership", 200, MOCK_FREE_SNAPSHOT),
    ]);
    let (ctx, mut app, mut frame) = setup();
    mock_login(&mut app, &ctx, &mut frame, &server.base_url);
    assert!(pump_until(&ctx, &mut app, &mut frame, 10000, |a| {
        a.membership.cache.is_some() && a.membership.plans.ready().is_some()
    }));

    // 免费版：点工具条「AI助手」→ 弹升级引导，面板不打开（工具条只在非首页显示）
    app.home = false;
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let ai_btn = text_pos(&shapes, "AI助手").expect("工具条应有 AI助手 按钮");
    pointer_click(&ctx, &mut app, &mut frame, ai_btn);
    settle(&ctx, &mut app, &mut frame);
    assert!(!app.ai_panel_open, "免费用户不应打开 AI 面板");
    assert!(app.membership.paywall.is_some(), "应弹出升级引导");
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for t in [
        "会员专属功能",
        "「AI 助手」是会员专属功能，开通后即可使用。",
        "查看会员套餐",
        "我有兑换码",
        "暂不需要",
    ] {
        assert!(has_text(&shapes, t), "升级引导应包含「{t}」");
    }

    // 「查看会员套餐」→ 关闭引导并打开个人中心会员权益页
    let go = text_pos(&shapes, "查看会员套餐").unwrap();
    pointer_click(&ctx, &mut app, &mut frame, go);
    settle(&ctx, &mut app, &mut frame);
    assert!(app.membership.paywall.is_none());
    assert!(app.profile_page_active());
    assert_eq!(app.profile.tab, crate::app::profile::ProfileTab::Benefits);

    // 切成有效会员：点「AI助手」直接打开面板，不再弹引导
    let plans: markd_auth::PlansResponse = serde_json::from_str(MOCK_PLANS).unwrap();
    let snap: markd_auth::MembershipSnapshotDto = serde_json::from_str(MOCK_PRO_SNAPSHOT).unwrap();
    app.membership.cache = Some(markd_auth::EntitlementCache::from_snapshot(
        &server.base_url,
        snap,
        &plans,
    ));
    assert!(app.membership.is_member());
    assert!(app.membership_has("export.pdf"));
    assert!(app.membership_has("ai.assistant"));
    // 个人中心页不显示工具条：先关掉个人中心标签页、回到文档编辑页再点「AI助手」
    app.close_profile_tab_if_open();
    app.home = false;
    app.new_document();
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let ai_btn = text_pos(&shapes, "AI助手").expect("工具条应有 AI助手 按钮");
    pointer_click(&ctx, &mut app, &mut frame, ai_btn);
    settle(&ctx, &mut app, &mut frame);
    assert!(app.ai_panel_open, "会员应能打开 AI 面板");
    assert!(app.membership.paywall.is_none(), "会员不应看到升级引导");
}

/// 兑换码弹窗：提交后调用 POST /api/v1/membership/redeem，成功后刷新会员快照。
#[test]
fn redeem_code_grants_membership_and_refreshes_snapshot() {
    let redeem = r#"{
      "out_trade_no": "RD202612310001", "plan_code": "pro_monthly", "plan_name": "专业版 · 月付",
      "duration_days": 30, "code_mask": "GIFT-****-****-DDDD",
      "grant": {
        "before_tier": "free", "before_expires_at": null,
        "after_tier": "pro", "after_expires_at": "2027-01-30T00:00:00Z",
        "delta_days": 30, "is_lifetime": false
      }
    }"#;
    let server = spawn_mock(vec![
        ok_reply("POST", "/api/v1/auth/login", 200, MOCK_AUTH_RESPONSE),
        ok_reply("GET", "/api/v1/membership/plans", 200, MOCK_PLANS),
        ok_reply("GET", "/api/v1/me/membership", 200, MOCK_FREE_SNAPSHOT),
        ok_reply("POST", "/api/v1/membership/redeem", 200, redeem),
        ok_reply("GET", "/api/v1/me/membership", 200, MOCK_PRO_SNAPSHOT),
    ]);
    let (ctx, mut app, mut frame) = setup();
    mock_login(&mut app, &ctx, &mut frame, &server.base_url);
    assert!(pump_until(&ctx, &mut app, &mut frame, 10000, |a| {
        a.membership.cache.is_some() && a.membership.plans.ready().is_some()
    }));
    app.open_profile_tab();

    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let entry = text_pos(&shapes, "兑换码").expect("侧栏应有兑换码入口");
    pointer_click(&ctx, &mut app, &mut frame, entry);
    settle(&ctx, &mut app, &mut frame);
    assert!(app.membership.redeem.is_some(), "应打开兑换码弹窗");
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for t in ["兑换码兑换", "立即兑换"] {
        assert!(has_text(&shapes, t), "兑换码弹窗应包含「{t}」");
    }

    app.membership.redeem.as_mut().unwrap().code = "GIFT-AAAA-BBBB-DDDD".into();
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let submit = text_pos(&shapes, "立即兑换").expect("应有立即兑换按钮");
    pointer_click(&ctx, &mut app, &mut frame, submit);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| {
            a.membership.is_member() && a.membership.redeem.is_none()
        }),
        "兑换成功后应关闭弹窗并刷新为会员（redeem_open={} busy={:?} err={:?} snap_err={:?} member={} status={:?}）",
        app.membership.redeem.is_some(),
        app.membership.redeem.as_ref().map(|r| r.busy),
        app.membership.redeem.as_ref().and_then(|r| r.error.clone()),
        app.membership.snapshot_error,
        app.membership.is_member(),
        app.status
    );
    assert!(
        app.status.contains("兑换成功：专业版 · 月付"),
        "应提示兑换成功，实际：{}",
        app.status
    );
    let reqs = server.requests();
    let redeem_req = reqs
        .iter()
        .find(|r| r.starts_with("POST /api/v1/membership/redeem"))
        .expect("应发出兑换请求");
    let body = compact_json(redeem_req.split("\r\n\r\n").nth(1).unwrap_or_default());
    assert!(
        body.contains(r#""code":"GIFT-AAAA-BBBB-DDDD""#),
        "请求体缺兑换码：{body}"
    );
    assert!(
        redeem_req
            .to_ascii_lowercase()
            .contains("bearer mock-access-1"),
        "兑换请求应带登录令牌"
    );
}

/// 收银台：选择套餐 → 下单（mock 渠道）→ 模拟支付成功 → 关闭弹窗并刷新会员快照。
#[test]
fn checkout_with_mock_channel_grants_membership() {
    let create = format!(r#"{{"order": {MOCK_ORDER_PENDING}, "reused": false}}"#);
    let paid = format!(
        r#"{{"ok": true, "already_paid": false, "granted": true, "order": {MOCK_ORDER_PAID}}}"#
    );
    let server = spawn_mock(vec![
        ok_reply("POST", "/api/v1/auth/login", 200, MOCK_AUTH_RESPONSE),
        ok_reply("GET", "/api/v1/membership/plans", 200, MOCK_PLANS),
        ok_reply("GET", "/api/v1/me/membership", 200, MOCK_FREE_SNAPSHOT),
        ok_reply("POST", "/api/v1/membership/orders", 201, create),
        ok_reply("POST", "/api/v1/payments/mock/pay", 200, paid),
        ok_reply("GET", "/api/v1/me/membership", 200, MOCK_PRO_SNAPSHOT),
    ]);
    let (ctx, mut app, mut frame) = setup();
    mock_login(&mut app, &ctx, &mut frame, &server.base_url);
    assert!(pump_until(&ctx, &mut app, &mut frame, 10000, |a| {
        a.membership.cache.is_some() && a.membership.plans.ready().is_some()
    }));
    app.open_profile_tab();

    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let monthly = text_pos(&shapes, "专业版 · 月付").unwrap();
    pointer_click(&ctx, &mut app, &mut frame, monthly);
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let buy = text_pos(&shapes, "立即开通 专业版 · 月付 · ¥29.00").expect("应有开通按钮");
    pointer_click(&ctx, &mut app, &mut frame, buy);
    settle(&ctx, &mut app, &mut frame);
    assert!(app.membership.checkout.is_some(), "应打开收银台弹窗");
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for t in ["开通会员", "支付方式", "模拟支付", "立即支付 ¥29.00"] {
        assert!(has_text(&shapes, t), "收银台应包含「{t}」");
    }

    // 下单
    let pay = text_pos(&shapes, "立即支付 ¥29.00").unwrap();
    pointer_click(&ctx, &mut app, &mut frame, pay);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| {
            a.membership
                .checkout
                .as_ref()
                .is_some_and(|c| c.order.is_some() && !c.busy)
        }),
        "应完成下单并展示订单号"
    );
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for t in [
        "订单号",
        "MK202612310001",
        "待支付",
        "模拟支付成功",
        "取消订单",
        "刷新支付状态",
    ] {
        assert!(has_text(&shapes, t), "待支付订单应展示「{t}」");
    }

    // 模拟支付
    let mock_pay = text_pos(&shapes, "模拟支付成功").expect("应有模拟支付按钮");
    pointer_click(&ctx, &mut app, &mut frame, mock_pay);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| {
            a.membership.is_member() && a.membership.checkout.is_none()
        }),
        "模拟支付成功后应关闭收银台并刷新为会员"
    );
    assert!(
        app.status.contains("支付成功，已开通「专业版 · 月付」"),
        "应提示支付成功，实际：{}",
        app.status
    );
    let cache = app.membership.cache.as_ref().unwrap();
    assert_eq!(cache.snapshot.tier, "pro");
    assert_eq!(cache.tier_label(), "专业版 · 月付");

    let reqs = server.requests();
    let order_req = reqs
        .iter()
        .find(|r| r.starts_with("POST /api/v1/membership/orders"))
        .expect("应创建订单");
    let body = compact_json(order_req.split("\r\n\r\n").nth(1).unwrap_or_default());
    assert!(
        body.contains(r#""plan_code":"pro_monthly""#),
        "下单缺 plan_code：{body}"
    );
    assert!(
        body.contains(r#""channel":"mock""#),
        "下单缺 channel：{body}"
    );
    assert!(
        body.contains(r#""client_request_id":"cli-"#),
        "下单缺幂等键：{body}"
    );
    let pay_req = reqs
        .iter()
        .find(|r| r.starts_with("POST /api/v1/payments/mock/pay"))
        .expect("应调用模拟支付");
    let body = compact_json(pay_req.split("\r\n\r\n").nth(1).unwrap_or_default());
    assert!(
        body.contains(r#""out_trade_no":"MK202612310001""#),
        "模拟支付缺订单号：{body}"
    );
    // 快照至少拉了两次（登录时 + 支付后）
    let snap_calls = reqs
        .iter()
        .filter(|r| r.starts_with("GET /api/v1/me/membership "))
        .count();
    assert!(
        snap_calls >= 2,
        "支付成功后应刷新会员快照，实际 {snap_calls} 次"
    );
}

/// 我的订单：展示真实订单列表，点「取消订单」调用取消接口并刷新列表。
#[test]
fn orders_tab_lists_orders_and_cancels_pending() {
    let list1 = format!(
        r#"{{"items": [{MOCK_ORDER_PENDING}, {MOCK_ORDER_PAID}], "total": 2, "limit": 50, "offset": 0}}"#
    );
    let list2 = format!(
        r#"{{"items": [{MOCK_ORDER_CLOSED}, {MOCK_ORDER_PAID}], "total": 2, "limit": 50, "offset": 0}}"#
    );
    let server = spawn_mock(vec![
        ok_reply("POST", "/api/v1/auth/login", 200, MOCK_AUTH_RESPONSE),
        ok_reply("GET", "/api/v1/membership/plans", 200, MOCK_PLANS),
        ok_reply("GET", "/api/v1/me/membership", 200, MOCK_FREE_SNAPSHOT),
        ok_reply("GET", "/api/v1/membership/orders", 200, list1),
        ok_reply(
            "POST",
            "/api/v1/membership/orders/MK202612310001/cancel",
            200,
            MOCK_ORDER_CLOSED,
        ),
        ok_reply("GET", "/api/v1/membership/orders", 200, list2),
    ]);
    let (ctx, mut app, mut frame) = setup();
    mock_login(&mut app, &ctx, &mut frame, &server.base_url);
    assert!(pump_until(&ctx, &mut app, &mut frame, 10000, |a| {
        a.membership.cache.is_some() && a.membership.plans.ready().is_some()
    }));
    app.open_profile_tab();

    // 点页签「我的订单」（侧栏与页签同名，点哪个都会切到订单页）
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    let tab = text_pos_max_y(&shapes, "我的订单").expect("应有我的订单页签");
    pointer_click(&ctx, &mut app, &mut frame, tab);
    assert_eq!(app.profile.tab, crate::app::profile::ProfileTab::Orders);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| {
            a.membership.orders.ready().is_some()
        }),
        "切到我的订单应自动拉取订单列表"
    );
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for t in ["待支付", "已支付", "去支付", "取消订单"] {
        assert!(has_text(&shapes, t), "我的订单应包含「{t}」");
    }
    assert!(
        any_text_contains(&shapes, "订单号 MK202612310001"),
        "应展示订单号"
    );

    // 取消待支付订单
    let cancel = text_pos(&shapes, "取消订单").expect("待支付订单应有取消订单按钮");
    pointer_click(&ctx, &mut app, &mut frame, cancel);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 10000, |a| {
            a.status.contains("已取消订单 MK202612310001")
                && a.membership
                    .orders
                    .ready()
                    .is_some_and(|l| l.items[0].status == "closed")
        }),
        "取消成功后应刷新订单列表并提示，实际状态：{}",
        app.status
    );
    let reqs = server.requests();
    assert!(
        reqs.iter()
            .any(|r| r.starts_with("POST /api/v1/membership/orders/MK202612310001/cancel")),
        "应调用取消订单接口"
    );
    // 取消后列表里不再有待支付订单的「去支付」按钮
    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    assert!(!has_text(&shapes, "去支付"));
    assert!(has_text(&shapes, "已关闭"));
}
