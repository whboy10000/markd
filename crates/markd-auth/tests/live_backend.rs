//! 对接真实 markd-backend 的联调测试（默认忽略，需要本机后端已启动）。
//!
//! 运行方式：
//! `cargo test -p markd-auth --test live_backend -- --ignored --nocapture`
//!
//! 可用 `MARKD_BACKEND_URL` 指向其它后端地址（默认 http://127.0.0.1:8080）。

use markd_auth::{
    AccountClient, AuthError, DEFAULT_BASE_URL, ENV_BASE_URL, LoginRequest, RegisterRequest,
};

fn client() -> AccountClient {
    let url = std::env::var(ENV_BASE_URL)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
    AccountClient::new(url)
}

fn unique_suffix() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("{:x}", nanos % 0xFFFF_FFFF_FFFF)
}

#[test]
#[ignore = "需要本机 markd-backend 正在运行（127.0.0.1:8080）"]
fn live_health_and_register_login_refresh_logout_chain() {
    let c = client();
    let h = c.health().expect("health 应成功");
    assert_eq!(h.status, "ok");
    assert_eq!(h.database, "ok");

    // 1) 注册：成功返回用户 + 令牌
    let sfx = unique_suffix();
    let username = format!("it_{sfx}");
    let email = format!("it_{sfx}@example.com");
    let password = "It#Pass2026";
    let reg = c
        .register(&RegisterRequest {
            username: username.clone(),
            password: password.to_string(),
            email: Some(email.clone()),
            phone: None,
            device_name: Some("cargo live test".into()),
            platform: Some(std::env::consts::OS.into()),
        })
        .expect("注册应成功");
    assert_eq!(reg.user.username, username);
    assert_eq!(reg.user.email.as_deref(), Some(email.as_str()));
    assert_eq!(reg.user.status, "active");
    assert_eq!(reg.tokens.token_type, "Bearer");
    assert!(!reg.tokens.access_token.is_empty());
    assert!(!reg.tokens.refresh_token.is_empty());
    assert!(!reg.tokens.access_expired());
    assert!(!reg.tokens.refresh_expired());

    // 2) 重复用户名 / 邮箱（大小写不敏感）→ 409
    let dup = c
        .register(&RegisterRequest {
            username: username.clone(),
            password: password.to_string(),
            ..Default::default()
        })
        .unwrap_err();
    assert!(
        matches!(&dup, AuthError::Api { status: 409, code, .. } if code == "USERNAME_TAKEN"),
        "重复用户名应返回 409 USERNAME_TAKEN，实际 {dup:?}"
    );
    let dup_email = c
        .register(&RegisterRequest {
            username: format!("{username}_2"),
            password: password.to_string(),
            email: Some(email.to_uppercase()),
            ..Default::default()
        })
        .unwrap_err();
    assert!(
        matches!(&dup_email, AuthError::Api { status: 409, code, .. } if code == "EMAIL_TAKEN"),
        "重复邮箱应返回 409 EMAIL_TAKEN，实际 {dup_email:?}"
    );

    // 3) 资料 / 会话列表
    let me = c.me(&reg.tokens.access_token).expect("me 应成功");
    assert_eq!(me.id, reg.user.id);
    let sessions = c
        .sessions(&reg.tokens.access_token)
        .expect("sessions 应成功");
    assert!(sessions.iter().any(|s| s.current), "会话列表应包含当前会话");

    // 4) 刷新：轮换出新令牌，refresh 绝对过期时间不变
    let refreshed = c.refresh(&reg.tokens.refresh_token).expect("刷新应成功");
    assert_ne!(refreshed.access_token, reg.tokens.access_token);
    assert_ne!(refreshed.refresh_token, reg.tokens.refresh_token);
    assert_eq!(refreshed.refresh_expires_at, reg.tokens.refresh_expires_at);

    // 5) 旧 refresh 重放 → 401 TOKEN_REUSED，且整条 family 被吊销
    let reused = c.refresh(&reg.tokens.refresh_token).unwrap_err();
    assert!(
        matches!(&reused, AuthError::Api { status: 401, code, .. } if code == "TOKEN_REUSED"),
        "旧 refresh 重放应返回 401 TOKEN_REUSED，实际 {reused:?}"
    );
    let after = c.me(&refreshed.access_token).unwrap_err();
    assert!(
        after.is_unauthorized(),
        "重放后新 access 也应失效，实际 {after:?}"
    );

    // 6) 账号密码登录（用邮箱登录）
    let login = c
        .login(&LoginRequest {
            identifier: email.clone(),
            password: password.to_string(),
            remember_me: Some(true),
            device_name: Some("cargo live test".into()),
            platform: Some(std::env::consts::OS.into()),
        })
        .expect("登录应成功");
    assert_eq!(login.user.id, reg.user.id);
    assert!(!login.tokens.access_expired());

    // 7) 错误密码 → 401 INVALID_CREDENTIALS
    let wrong = c
        .login(&LoginRequest {
            identifier: username.clone(),
            password: "Wrong#Pass123".into(),
            ..Default::default()
        })
        .unwrap_err();
    assert!(
        wrong.is_invalid_credentials(),
        "错误密码应返回 INVALID_CREDENTIALS，实际 {wrong:?}"
    );

    // 8) 退出登录：当前 access 立即失效
    c.logout(&login.tokens.access_token).expect("logout 应成功");
    let after_logout = c.me(&login.tokens.access_token).unwrap_err();
    assert!(
        after_logout.is_unauthorized(),
        "退出后 access 应失效，实际 {after_logout:?}"
    );

    // 9) 重新登录并退出全部设备
    let login2 = c
        .login(&LoginRequest {
            identifier: username.clone(),
            password: password.to_string(),
            ..Default::default()
        })
        .expect("二次登录应成功");
    let all = c
        .logout_all(&login2.tokens.access_token)
        .expect("logout_all 应成功");
    assert!(all.ok);
    assert!(all.revoked_sessions >= 1);
    assert!(
        c.me(&login2.tokens.access_token)
            .unwrap_err()
            .is_unauthorized()
    );
}

#[test]
#[ignore = "需要本机 markd-backend 正在运行（127.0.0.1:8080）"]
fn live_seed_account_alice_can_login_and_see_sessions() {
    let c = client();
    let resp = c
        .login(&LoginRequest {
            identifier: "alice".into(),
            password: "Test@1234".into(),
            ..Default::default()
        })
        .expect("种子账号 alice 应能登录");
    assert_eq!(resp.user.username, "alice");
    let sessions = c
        .sessions(&resp.tokens.access_token)
        .expect("sessions 应成功");
    assert!(!sessions.is_empty());
    // 清理本次登录产生的会话
    c.logout(&resp.tokens.access_token).expect("logout 应成功");
}

#[test]
#[ignore = "需要本机 markd-backend 正在运行（127.0.0.1:8080）"]
fn live_network_error_when_backend_unreachable() {
    // 指向一个肯定没有服务在监听的本地端口，验证错误类型是 Network 而不是 panic
    let c = AccountClient::new("http://127.0.0.1:1");
    let err = c
        .login(&LoginRequest {
            identifier: "alice".into(),
            password: "Test@1234".into(),
            ..Default::default()
        })
        .unwrap_err();
    assert!(
        err.is_network(),
        "连不上后端应是 Network 错误，实际 {err:?}"
    );
    assert!(err.to_string().contains("无法连接到账号服务"));
}

/// 会员体系联调：套餐 → 会员快照 → 下单（mock 渠道）→ 取消订单 → 订单列表。
/// 只创建并关闭一笔待支付订单，不修改 alice 的会员状态。
#[test]
#[ignore = "需要本机 markd-backend 正在运行（127.0.0.1:8080）"]
fn live_membership_plans_snapshot_order_and_cancel() {
    use markd_auth::{CreateOrderRequest, EntitlementCache};
    let c = client();
    let login = c
        .login(&LoginRequest {
            identifier: "alice".into(),
            password: "Test@1234".into(),
            ..Default::default()
        })
        .expect("种子账号 alice 应能登录");
    let token = login.tokens.access_token.clone();

    // 1) 套餐 + 支付渠道
    let plans = c.plans().expect("plans 应成功");
    let codes: Vec<&str> = plans.plans.iter().map(|p| p.code.as_str()).collect();
    for want in [
        "free",
        "pro_monthly",
        "pro_quarterly",
        "pro_yearly",
        "pro_lifetime",
    ] {
        assert!(codes.contains(&want), "套餐应包含 {want}，实际 {codes:?}");
    }
    assert!(!plans.channels.is_empty(), "应至少有一个可用支付渠道");
    let pro = plans
        .plans
        .iter()
        .find(|p| p.code == "pro_monthly")
        .unwrap();
    assert_eq!(pro.price_cents, 2900);
    assert!(pro.is_paid());
    assert!(
        pro.features
            .iter()
            .any(|f| f.feature_key == "export.pdf" && f.enabled)
    );

    // 2) 会员快照：alice 在演示数据里是有效 pro 会员
    let snap = c.me_membership(&token).expect("me_membership 应成功");
    assert_eq!(snap.user_id, login.user.id);
    assert_eq!(snap.tier, "pro");
    assert!(snap.is_member(), "alice 应为有效会员：{snap:?}");
    assert_eq!(snap.plan_code.as_deref(), Some("pro_monthly"));
    let cache = EntitlementCache::from_snapshot(c.base_url(), snap.clone(), &plans);
    assert!(cache.has("export.pdf"));
    assert!(cache.has("ai.assistant"));
    assert!(cache.has("export.image.no_watermark"));

    // 3) 下单（mock 渠道）→ 待支付 → 取消 → 已关闭
    let channel = if plans.channels.iter().any(|ch| ch == "mock") {
        "mock".to_string()
    } else {
        plans.channels[0].clone()
    };
    let created = c
        .create_order(
            &token,
            &CreateOrderRequest {
                plan_code: "pro_monthly".into(),
                channel,
                client_request_id: Some(format!("it-{}", unique_suffix())),
            },
        )
        .expect("下单应成功");
    let no = created.order.out_trade_no.clone();
    assert_eq!(created.order.status, "pending");
    assert_eq!(created.order.amount_cents, 2900);
    let fetched = c.get_order(&token, &no).expect("查单应成功");
    assert_eq!(fetched.out_trade_no, no);
    assert_eq!(fetched.status, "pending");

    let cancelled = c.cancel_order(&token, &no).expect("取消订单应成功");
    assert_eq!(cancelled.status, "closed");

    // 订单列表能查到（列表接口返回 OrderListResponse）
    let list = c.orders(&token, 20, 0).expect("订单列表应成功");
    assert!(list.total >= 1);
    assert!(list.items.iter().any(|o| o.out_trade_no == no));

    // 4) 会员流水
    let logs = c.membership_logs(&token, 10).expect("流水应成功");
    assert!(!logs.items.is_empty(), "alice 应有会员变更流水");

    c.logout(&token).expect("logout 应成功");
}
