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
    let handle = std::thread::spawn(move || {
        let mut replies = replies;
        while !stop2.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let Some((method, path, raw)) = read_http_request(stream.try_clone().unwrap())
                    else {
                        continue;
                    };
                    requests2.lock().unwrap().push(raw);
                    let idx = replies
                        .iter()
                        .position(|r| r.method == method && path.starts_with(r.path_prefix));
                    let (status, body) = match idx {
                        Some(i) => {
                            let r = replies.remove(i);
                            (r.status, r.body)
                        }
                        None => (
                            500,
                            r#"{"error":{"code":"INTERNAL_ERROR","message":"mock 未配置该请求"}}"#
                                .to_string(),
                        ),
                    };
                    let _ = write_http_response(stream, status, &body);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(3));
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
    stream
        .set_read_timeout(Some(Duration::from_millis(1500)))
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
    let server = spawn_mock(vec![
        ok_reply("POST", "/api/v1/auth/login", 200, MOCK_AUTH_RESPONSE),
        ok_reply("POST", "/api/v1/auth/logout", 200, r#"{"ok":true}"#),
    ]);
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
        pump_until(&ctx, &mut app, &mut frame, 3000, |a| a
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
        "Markd 超级会员",
        "会员权益",
        "账号与设备",
        "Markd 天使会员",
        "Markd 终身会员",
        "会员服务",
    ] {
        assert!(has_text(&shapes, t), "个人中心页应包含「{t}」");
    }

    // 点顶栏「退出账号」
    let logout_pos = text_pos(&shapes, "退出账号").expect("个人中心顶栏应有退出账号");
    pointer_click(&ctx, &mut app, &mut frame, logout_pos);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 3000, |a| a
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
    assert!(pump_until(&ctx, &mut app, &mut frame, 3000, |a| a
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
        pump_until(&ctx, &mut app, &mut frame, 3000, |a| matches!(
            a.profile.sessions,
            crate::app::profile::SessionsState::Loaded(_)
        )),
        "应自动拉取登录设备列表"
    );

    let shapes = frame_shapes(&ctx, &mut app, &mut frame);
    for t in [
        "账号安全评分：",
        "在线设备：",
        "2 台",
        "登录设备",
        "MacBook Pro",
        "Windows PC",
        "当前",
        "本机在线",
        "下线",
    ] {
        assert!(has_text(&shapes, t), "账号与设备页应包含「{t}」");
    }

    // 点「下线」吊销 Windows PC 会话
    let off = text_pos(&shapes, "下线").expect("其他设备应有下线按钮");
    pointer_click(&ctx, &mut app, &mut frame, off);
    assert!(
        pump_until(&ctx, &mut app, &mut frame, 3000, |a| matches!(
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
    assert!(pump_until(&ctx, &mut app, &mut frame, 3000, |a| a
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
    assert!(pump_until(&ctx, &mut app, &mut frame, 3000, |a| a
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
    assert!(pump_until(&ctx, &mut app, &mut frame, 3000, |a| a
        .account
        .account
        .is_some()));

    // 取消勾选后退出再登录：不再回填密码，记忆文件被清掉
    app.account.logout(&ctx);
    assert!(pump_until(&ctx, &mut app, &mut frame, 3000, |a| a
        .account
        .account
        .is_none()));
    app.account.open_login();
    app.account.remember_me = false;
    app.account.login_identifier = "alice".into();
    app.account.login_password = "Test@1234".into();
    app.account.submit_login(&ctx);
    assert!(pump_until(&ctx, &mut app, &mut frame, 3000, |a| a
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
        pump_until(&ctx, &mut app, &mut frame, 3000, |a| {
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
