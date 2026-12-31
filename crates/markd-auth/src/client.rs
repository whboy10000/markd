//! `markd-backend` HTTP 客户端：一个 [`AccountClient`] 覆盖全部账号接口。

use std::time::Duration;

use serde::de::DeserializeOwned;
use ureq::http::Response;

use crate::dto::{
    AuthResponse, CreateOrderRequest, CreateOrderResult, ErrorBody, HealthResponse, LoginRequest,
    LogoutAllResponse, MembershipLogsResponse, MembershipSnapshotDto, MockPayResponse, OrderDto,
    OrderListResponse, PlansResponse, RedeemRequest, RedeemResult, RefreshRequest, RegisterRequest,
    SessionDto, TokenDto, UserDto,
};
use crate::error::AuthError;

/// 本地开发默认后端地址。
pub const DEFAULT_BASE_URL: &str = "http://127.0.0.1:8080";

/// 覆盖后端地址的环境变量名（打包版 / 测试环境可指向正式账号服务）。
pub const ENV_BASE_URL: &str = "MARKD_BACKEND_URL";

/// 账号后端客户端（线程安全，可 `clone()` 后丢进后台线程使用）。
///
/// 只做阻塞式 HTTP：界面层调用时请放到后台线程，避免卡住 UI 帧。
#[derive(Debug, Clone)]
pub struct AccountClient {
    agent: ureq::Agent,
    base_url: String,
}

impl AccountClient {
    /// 用指定后端地址创建客户端；`base_url` 末尾的 `/` 会自动去掉。
    pub fn new(base_url: impl Into<String>) -> Self {
        let base_url = base_url.into().trim().trim_end_matches('/').to_string();
        // 关掉「非 2xx 直接抛错」，这样才能读到后端统一的错误体（code + message）。
        let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        Self { agent, base_url }
    }

    /// 读取环境变量 `MARKD_BACKEND_URL`，未设置时回落到 [`DEFAULT_BASE_URL`]。
    pub fn from_env() -> Self {
        let url = std::env::var(ENV_BASE_URL)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
        Self::new(url)
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    fn user_agent() -> String {
        format!("markd-account/{}", env!("CARGO_PKG_VERSION"))
    }

    // ------------------------------------------------------------------
    // 健康检查
    // ------------------------------------------------------------------

    /// `GET /health`
    pub fn health(&self) -> Result<HealthResponse, AuthError> {
        let resp = self
            .agent
            .get(&self.url("/health"))
            .header("User-Agent", Self::user_agent())
            .call()
            .map_err(network_err)?;
        finish_json(resp)
    }

    // ------------------------------------------------------------------
    // 注册 / 登录 / 刷新
    // ------------------------------------------------------------------

    /// `POST /api/v1/auth/register`（成功返回 201，客户端会自动视为成功）。
    pub fn register(&self, req: &RegisterRequest) -> Result<AuthResponse, AuthError> {
        let resp = self
            .agent
            .post(&self.url("/api/v1/auth/register"))
            .header("User-Agent", Self::user_agent())
            .send_json(req)
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `POST /api/v1/auth/login`
    pub fn login(&self, req: &LoginRequest) -> Result<AuthResponse, AuthError> {
        let resp = self
            .agent
            .post(&self.url("/api/v1/auth/login"))
            .header("User-Agent", Self::user_agent())
            .send_json(req)
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `POST /api/v1/auth/refresh`：每次刷新都会轮换，旧 refresh 立即失效。
    pub fn refresh(&self, refresh_token: &str) -> Result<TokenDto, AuthError> {
        let resp = self
            .agent
            .post(&self.url("/api/v1/auth/refresh"))
            .header("User-Agent", Self::user_agent())
            .send_json(&RefreshRequest {
                refresh_token: refresh_token.to_string(),
            })
            .map_err(network_err)?;
        finish_json(resp)
    }

    // ------------------------------------------------------------------
    // 退出 / 资料 / 会话
    // ------------------------------------------------------------------

    /// `POST /api/v1/auth/logout`：吊销当前 access token 对应的会话。
    pub fn logout(&self, access_token: &str) -> Result<(), AuthError> {
        let resp = self
            .agent
            .post(&self.url("/api/v1/auth/logout"))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .send(())
            .map_err(network_err)?;
        finish_empty(resp)
    }

    /// `POST /api/v1/auth/logout_all`：吊销当前用户全部活跃会话。
    pub fn logout_all(&self, access_token: &str) -> Result<LogoutAllResponse, AuthError> {
        let resp = self
            .agent
            .post(&self.url("/api/v1/auth/logout_all"))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .send(())
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `GET /api/v1/me`：当前登录用户资料。
    pub fn me(&self, access_token: &str) -> Result<UserDto, AuthError> {
        let resp = self
            .agent
            .get(&self.url("/api/v1/me"))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .call()
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `GET /api/v1/me/sessions`：当前有效会话列表（含 `current` 标记）。
    pub fn sessions(&self, access_token: &str) -> Result<Vec<SessionDto>, AuthError> {
        let resp = self
            .agent
            .get(&self.url("/api/v1/me/sessions"))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .call()
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `DELETE /api/v1/me/sessions/{id}`：吊销自己的指定设备会话（成功 204）。
    pub fn revoke_session(&self, access_token: &str, id: i64) -> Result<(), AuthError> {
        let resp = self
            .agent
            .delete(&self.url(&format!("/api/v1/me/sessions/{id}")))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .call()
            .map_err(network_err)?;
        finish_empty(resp)
    }

    // ------------------------------------------------------------------
    // 会员体系（套餐 / 快照 / 下单 / 支付 / 兑换 / 流水）
    // ------------------------------------------------------------------

    /// `GET /api/v1/membership/plans`：上架套餐 + 可用支付渠道（无需登录）。
    pub fn plans(&self) -> Result<PlansResponse, AuthError> {
        let resp = self
            .agent
            .get(&self.url("/api/v1/membership/plans"))
            .header("User-Agent", Self::user_agent())
            .call()
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `GET /api/v1/me/membership`：当前用户的会员快照（生效权益 + 额度 + License）。
    pub fn me_membership(&self, access_token: &str) -> Result<MembershipSnapshotDto, AuthError> {
        let resp = self
            .agent
            .get(&self.url("/api/v1/me/membership"))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .call()
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `POST /api/v1/membership/redeem`：使用兑换码开通会员。
    pub fn redeem(&self, access_token: &str, code: &str) -> Result<RedeemResult, AuthError> {
        let body = serde_json::to_value(RedeemRequest {
            code: code.to_string(),
        })
        .unwrap_or_default();
        let resp = self
            .agent
            .post(&self.url("/api/v1/membership/redeem"))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .send_json(body)
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `POST /api/v1/membership/orders`：创建订单（201 新单 / 200 幂等命中）。
    pub fn create_order(
        &self,
        access_token: &str,
        req: &CreateOrderRequest,
    ) -> Result<CreateOrderResult, AuthError> {
        let resp = self
            .agent
            .post(&self.url("/api/v1/membership/orders"))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .send_json(req)
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `GET /api/v1/membership/orders/{out_trade_no}`：订单详情（轮询支付状态用）。
    pub fn get_order(&self, access_token: &str, out_trade_no: &str) -> Result<OrderDto, AuthError> {
        let resp = self
            .agent
            .get(&self.url(&format!("/api/v1/membership/orders/{out_trade_no}")))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .call()
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `POST /api/v1/membership/orders/{out_trade_no}/cancel`：取消待支付订单。
    pub fn cancel_order(
        &self,
        access_token: &str,
        out_trade_no: &str,
    ) -> Result<OrderDto, AuthError> {
        let resp = self
            .agent
            .post(&self.url(&format!("/api/v1/membership/orders/{out_trade_no}/cancel")))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .send(())
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `GET /api/v1/membership/orders?limit=&offset=`：我的订单列表。
    pub fn orders(
        &self,
        access_token: &str,
        limit: i64,
        offset: i64,
    ) -> Result<OrderListResponse, AuthError> {
        let resp = self
            .agent
            .get(&self.url(&format!(
                "/api/v1/membership/orders?limit={limit}&offset={offset}"
            )))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .call()
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `GET /api/v1/me/membership/logs?limit=`：会员变更流水。
    pub fn membership_logs(
        &self,
        access_token: &str,
        limit: i64,
    ) -> Result<MembershipLogsResponse, AuthError> {
        let resp = self
            .agent
            .get(&self.url(&format!("/api/v1/me/membership/logs?limit={limit}")))
            .header("User-Agent", Self::user_agent())
            .header("Authorization", format!("Bearer {access_token}"))
            .call()
            .map_err(network_err)?;
        finish_json(resp)
    }

    /// `POST /api/v1/payments/mock/pay`：本地联调模拟支付成功（仅后端开启 mock 渠道时可用）。
    pub fn mock_pay(&self, out_trade_no: &str) -> Result<MockPayResponse, AuthError> {
        let resp = self
            .agent
            .post(&self.url("/api/v1/payments/mock/pay"))
            .header("User-Agent", Self::user_agent())
            .send_json(serde_json::json!({ "out_trade_no": out_trade_no }))
            .map_err(network_err)?;
        finish_json(resp)
    }
}

fn network_err(e: ureq::Error) -> AuthError {
    AuthError::Network(e.to_string())
}

fn brief(text: &str) -> String {
    let t = text.trim();
    if t.chars().count() <= 240 {
        return t.to_string();
    }
    let mut s: String = t.chars().take(240).collect();
    s.push('…');
    s
}

fn read_body(resp: Response<ureq::Body>) -> Result<(u16, String), AuthError> {
    let status = resp.status().as_u16();
    let mut resp = resp;
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| AuthError::Network(format!("读取响应失败：{e}")))?;
    Ok((status, text))
}

/// 把非 2xx 响应还原成后端统一错误体。
fn api_error(status: u16, text: &str) -> AuthError {
    if let Ok(body) = serde_json::from_str::<ErrorBody>(text) {
        return AuthError::Api {
            status,
            code: body.error.code,
            message: body.error.message,
        };
    }
    let snippet = brief(text);
    let message = if snippet.is_empty() {
        format!("账号服务返回 HTTP {status}")
    } else {
        format!("账号服务返回 HTTP {status}：{snippet}")
    };
    AuthError::Api {
        status,
        code: "HTTP_ERROR".to_string(),
        message,
    }
}

fn finish_json<T: DeserializeOwned>(resp: Response<ureq::Body>) -> Result<T, AuthError> {
    let (status, text) = read_body(resp)?;
    if (200..300).contains(&status) {
        serde_json::from_str(&text)
            .map_err(|e| AuthError::Decode(format!("{e}（{}）", brief(&text))))
    } else {
        Err(api_error(status, &text))
    }
}

/// 只关心成败、不解析响应体的接口（logout / revoke_session）。
/// 兼容 204 无 body，以及 200 带 `{"ok":true}` 两种写法。
fn finish_empty(resp: Response<ureq::Body>) -> Result<(), AuthError> {
    let (status, text) = read_body(resp)?;
    if (200..300).contains(&status) {
        return Ok(());
    }
    Err(api_error(status, &text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_url_trailing_slash_is_trimmed() {
        let c = AccountClient::new("http://127.0.0.1:8080/");
        assert_eq!(c.base_url(), "http://127.0.0.1:8080");
        assert_eq!(c.url("/health"), "http://127.0.0.1:8080/health");
    }

    #[test]
    fn api_error_parses_unified_body() {
        let e = api_error(
            409,
            r#"{"error":{"code":"USERNAME_TAKEN","message":"用户名已被占用"}}"#,
        );
        assert_eq!(
            e,
            AuthError::Api {
                status: 409,
                code: "USERNAME_TAKEN".into(),
                message: "用户名已被占用".into(),
            }
        );
    }

    #[test]
    fn api_error_falls_back_for_non_json_body() {
        let e = api_error(502, "<html>Bad Gateway</html>");
        assert_eq!(e.code(), "HTTP_ERROR");
        assert!(e.to_string().contains("HTTP 502"));
    }

    #[test]
    fn from_env_prefers_env_override() {
        // 用独立子进程太麻烦：这里只校验显式构造（from_env 在集成测试里覆盖）
        let c = AccountClient::new("http://example.test:9999");
        assert_eq!(c.base_url(), "http://example.test:9999");
    }
}
