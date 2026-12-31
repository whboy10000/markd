//! 与 `markd-backend` 的 JSON 字段一一对应的数据结构（全部 snake_case）。

use serde::{Deserialize, Serialize};

/// `POST /api/v1/auth/register` 请求体。
#[derive(Debug, Clone, Serialize, Default)]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
    /// 可选：留空走 `skip_serializing_if`，后端把缺失与空串都视作未绑定。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
}

/// `POST /api/v1/auth/login` 请求体。
#[derive(Debug, Clone, Serialize, Default)]
pub struct LoginRequest {
    /// 用户名 / 邮箱 / E.164 手机号。
    pub identifier: String,
    pub password: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remember_me: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
}

/// `POST /api/v1/auth/refresh` 请求体。
#[derive(Debug, Clone, Serialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

/// 用户资料（`GET /api/v1/me`、注册 / 登录响应里的 `user`）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct UserDto {
    pub id: i64,
    pub username: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub nickname: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    pub status: String,
    #[serde(default)]
    pub email_verified: bool,
    #[serde(default)]
    pub phone_verified: bool,
    #[serde(default)]
    pub preferences: serde_json::Value,
    #[serde(default)]
    pub last_login_at: Option<String>,
    #[serde(default)]
    pub last_login_ip: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

impl UserDto {
    /// 界面上展示的名字：优先昵称，其次用户名。
    pub fn display_name(&self) -> &str {
        match self.nickname.as_deref().map(str::trim) {
            Some(n) if !n.is_empty() => n,
            _ => &self.username,
        }
    }

    /// 头像占位字：展示名的第一个字符（大写）。
    pub fn initial(&self) -> String {
        self.display_name()
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_else(|| "M".to_string())
    }

    /// 账号状态的中文描述（后端枚举：active / inactive / banned / locked）。
    pub fn status_label(&self) -> &'static str {
        match self.status.as_str() {
            "active" => "正常",
            "inactive" => "已停用",
            "banned" => "已封禁",
            "locked" => "已锁定",
            _ => "未知",
        }
    }

    /// 账号下已绑定的联系信息：优先邮箱，其次手机号。
    pub fn contact(&self) -> Option<&str> {
        self.email
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| self.phone.as_deref().filter(|s| !s.is_empty()))
    }
}

/// 一对令牌（注册 / 登录里的 `tokens`，刷新接口直接返回它）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct TokenDto {
    pub token_type: String,
    pub access_token: String,
    pub access_expires_at: String,
    /// access_token 剩余有效秒数（后端计算时的快照）。
    #[serde(default)]
    pub expires_in: i64,
    pub refresh_token: String,
    pub refresh_expires_at: String,
}

impl TokenDto {
    /// access token 是否已过期（提前 30 秒视为过期，避免请求途中失效）。
    pub fn access_expired(&self) -> bool {
        expired_at_or_before(&self.access_expires_at, 30)
    }

    /// refresh token 是否已过期。
    pub fn refresh_expired(&self) -> bool {
        expired_at_or_before(&self.refresh_expires_at, 0)
    }
}

/// 时间字符串（RFC 3339）是否已到/已过期；解析失败按「已过期」处理，交给后端判定。
fn expired_at_or_before(rfc3339: &str, leeway_secs: i64) -> bool {
    match chrono::DateTime::parse_from_rfc3339(rfc3339) {
        Ok(t) => {
            let t = t.with_timezone(&chrono::Utc);
            t <= chrono::Utc::now() + chrono::Duration::seconds(leeway_secs)
        }
        Err(_) => true,
    }
}

/// 注册 / 登录成功响应：用户资料 + 令牌对。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuthResponse {
    pub user: UserDto,
    pub tokens: TokenDto,
}

/// 设备会话（`GET /api/v1/me/sessions` 列表项；不包含任何哈希字段）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SessionDto {
    pub id: i64,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub ip_address: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub last_used_at: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub expires_at: String,
    #[serde(default)]
    pub current: bool,
}

/// `POST /api/v1/auth/logout_all` 响应。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct LogoutAllResponse {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub revoked_sessions: i64,
}

/// `GET /health` 响应。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct HealthResponse {
    pub status: String,
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub version: String,
}

/// 后端统一错误体。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ErrorDetail {
    pub code: String,
    #[serde(default)]
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_display_name_prefers_nickname() {
        let mut u = UserDto {
            username: "alice".into(),
            ..Default::default()
        };
        assert_eq!(u.display_name(), "alice");
        assert_eq!(u.initial(), "A");
        u.nickname = Some("  ".into());
        assert_eq!(u.display_name(), "alice");
        u.nickname = Some("阿丽".into());
        assert_eq!(u.display_name(), "阿丽");
        assert_eq!(u.initial(), "阿");
    }

    #[test]
    fn token_expiry_compares_against_rfc3339() {
        let past = chrono::Utc::now() - chrono::Duration::hours(1);
        let future = chrono::Utc::now() + chrono::Duration::hours(1);
        let mut t = TokenDto {
            access_expires_at: future.to_rfc3339(),
            refresh_expires_at: past.to_rfc3339(),
            ..Default::default()
        };
        assert!(!t.access_expired());
        assert!(t.refresh_expired());
        // 解析不了按已过期处理，触发服务端重新判定
        t.access_expires_at = "not-a-time".into();
        assert!(t.access_expired());
    }

    #[test]
    fn register_request_skips_empty_optionals() {
        let req = RegisterRequest {
            username: "u".into(),
            password: "p".into(),
            ..Default::default()
        };
        let s = serde_json::to_string(&req).unwrap();
        assert_eq!(s, r#"{"username":"u","password":"p"}"#);
    }
}

// ===========================================================================
// 会员体系 DTO（与 markd-backend `/api/v1/membership/*`、`/api/v1/me/membership` 字段一一对应）
// ===========================================================================

/// `GET /api/v1/membership/plans` 响应（无需登录）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct PlansResponse {
    #[serde(default)]
    pub server_time: String,
    /// 当前可下单的支付渠道（如 `["mock"]` / `["alipay", "wechat"]`）。
    #[serde(default)]
    pub channels: Vec<String>,
    #[serde(default)]
    pub plans: Vec<PlanDto>,
}

/// 套餐里的单项权益配置（`plans[].features[]`）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct PlanFeatureDto {
    pub feature_key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub quota_limit: Option<i64>,
    #[serde(default)]
    pub quota_period: Option<String>,
}

/// 可展示的套餐（`free` / `pro_monthly` / …）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct PlanDto {
    #[serde(default)]
    pub id: i64,
    pub code: String,
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub price_cents: i64,
    #[serde(default)]
    pub original_price_cents: Option<i64>,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub billing_cycle: String,
    #[serde(default)]
    pub duration_days: Option<i32>,
    #[serde(default)]
    pub auto_renew: bool,
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub features: Vec<PlanFeatureDto>,
}

impl PlanDto {
    /// 是否付费套餐（`tier != free`）。
    pub fn is_paid(&self) -> bool {
        self.tier != "free"
    }

    /// 均价（分/天）：月/季/年套餐才有意义；永久/免费返回 `None`。
    pub fn per_day_cents(&self) -> Option<i64> {
        let days = self.duration_days?;
        if days <= 0 || self.price_cents <= 0 || self.billing_cycle == "lifetime" {
            return None;
        }
        Some((self.price_cents + days as i64 / 2) / days as i64)
    }
}

/// 快照里的一项生效权益（`features[]`）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct FeatureStateDto {
    pub feature_key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub quota_limit: Option<i64>,
    #[serde(default)]
    pub quota_period: Option<String>,
    #[serde(default)]
    pub used: Option<i64>,
    #[serde(default)]
    pub remaining: Option<i64>,
    #[serde(default)]
    pub period_key: Option<String>,
    #[serde(default)]
    pub period_end: Option<String>,
}

/// License 授权令牌（后端未配置签名私钥时为 `null`）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct LicenseDto {
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub kid: String,
    #[serde(default)]
    pub issued_at: String,
    #[serde(default)]
    pub expires_at: String,
}

/// `GET /api/v1/me/membership`：登录用户的会员快照（生效权益 + 额度用量 + License）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct MembershipSnapshotDto {
    #[serde(default)]
    pub server_time: String,
    #[serde(default)]
    pub user_id: i64,
    /// 生效档位：`free` / `pro` / `max`（过期即 `free`）。
    #[serde(default)]
    pub tier: String,
    /// 派生展示态：`free` / `active` / `canceled` / `expired` / `revoked`。
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub plan_code: Option<String>,
    #[serde(default)]
    pub plan_name: Option<String>,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub is_lifetime: bool,
    #[serde(default)]
    pub auto_renew: bool,
    #[serde(default)]
    pub features: Vec<FeatureStateDto>,
    #[serde(default)]
    pub license: Option<LicenseDto>,
}

/// 下单请求体（`POST /api/v1/membership/orders`）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct CreateOrderRequest {
    pub plan_code: String,
    pub channel: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_request_id: Option<String>,
}

/// 订单（`OrderView`）：下单 / 查单 / 列表项统一结构。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct OrderDto {
    pub out_trade_no: String,
    #[serde(default)]
    pub plan_id: i64,
    #[serde(default)]
    pub plan_code: Option<String>,
    #[serde(default)]
    pub plan_name: Option<String>,
    #[serde(default)]
    pub amount_cents: i64,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub channel: String,
    /// `pending` / `paid` / `closed` / `failed` / `refunded`
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub pay_expires_at: String,
    #[serde(default)]
    pub paid_at: Option<String>,
    #[serde(default)]
    pub closed_at: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub pay_url: Option<String>,
    #[serde(default)]
    pub qr_code: Option<String>,
    #[serde(default)]
    pub server_time: String,
}

impl OrderDto {
    pub fn is_pending(&self) -> bool {
        self.status == "pending"
    }

    pub fn is_paid(&self) -> bool {
        self.status == "paid"
    }

    /// 订单状态的中文文案。
    pub fn status_label(&self) -> &'static str {
        match self.status.as_str() {
            "pending" => "待支付",
            "paid" => "已支付",
            "closed" => "已关闭",
            "failed" => "支付失败",
            "refunded" => "已退款",
            _ => "未知状态",
        }
    }

    /// 支付渠道的中文文案。
    pub fn channel_label(&self) -> &'static str {
        channel_label(&self.channel)
    }
}

/// 支付渠道中文名。
pub fn channel_label(channel: &str) -> &'static str {
    match channel {
        "alipay" => "支付宝",
        "wechat" => "微信支付",
        "mock" => "模拟支付",
        "redeem" => "兑换码",
        "manual" => "人工开通",
        _ => "其他渠道",
    }
}

/// `POST /api/v1/membership/orders` 响应：`reused = true` 表示命中幂等键返回已有订单。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct CreateOrderResult {
    pub order: OrderDto,
    #[serde(default)]
    pub reused: bool,
}

/// 我的订单列表（`GET /api/v1/membership/orders`）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct OrderListResponse {
    #[serde(default)]
    pub items: Vec<OrderDto>,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub limit: i64,
    #[serde(default)]
    pub offset: i64,
}

/// `POST /api/v1/payments/mock/pay` 响应（仅 mock 渠道开启时可用）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct MockPayResponse {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub already_paid: bool,
    #[serde(default)]
    pub granted: bool,
    #[serde(default)]
    pub order: Option<OrderDto>,
}

/// 开通结果（`GrantOutcome`）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct GrantOutcomeDto {
    #[serde(default)]
    pub before_tier: Option<String>,
    #[serde(default)]
    pub before_expires_at: Option<String>,
    #[serde(default)]
    pub after_tier: Option<String>,
    #[serde(default)]
    pub after_expires_at: Option<String>,
    #[serde(default)]
    pub delta_days: Option<i32>,
    #[serde(default)]
    pub is_lifetime: bool,
}

/// `POST /api/v1/membership/redeem` 请求体。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct RedeemRequest {
    pub code: String,
}

/// `POST /api/v1/membership/redeem` 响应。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct RedeemResult {
    #[serde(default)]
    pub out_trade_no: String,
    #[serde(default)]
    pub plan_code: String,
    #[serde(default)]
    pub plan_name: String,
    #[serde(default)]
    pub duration_days: Option<i32>,
    #[serde(default)]
    pub code_mask: String,
    #[serde(default)]
    pub grant: GrantOutcomeDto,
}

/// 会员变更流水（`GET /api/v1/me/membership/logs` 列表项）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct MembershipLogDto {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub event_type: String,
    #[serde(default)]
    pub plan_id: Option<i64>,
    #[serde(default)]
    pub order_id: Option<i64>,
    #[serde(default)]
    pub delta_days: Option<i32>,
    #[serde(default)]
    pub before_tier: Option<String>,
    #[serde(default)]
    pub after_tier: Option<String>,
    #[serde(default)]
    pub before_expires_at: Option<String>,
    #[serde(default)]
    pub after_expires_at: Option<String>,
    #[serde(default)]
    pub operator: String,
    #[serde(default)]
    pub remark: String,
    #[serde(default)]
    pub created_at: String,
}

impl MembershipLogDto {
    /// 事件类型的中文文案。
    pub fn event_label(&self) -> &'static str {
        match self.event_type.as_str() {
            "order.paid" => "订单支付",
            "redeem" => "兑换码兑换",
            "manual.grant" => "人工开通",
            "manual.revoke" => "人工撤销",
            "refund" => "退款",
            "override.grant" => "权益加赠",
            "override.revoke" => "权益撤回",
            "expire" => "会员到期",
            _ => "会员变更",
        }
    }
}

/// `GET /api/v1/me/membership/logs` 响应。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct MembershipLogsResponse {
    #[serde(default)]
    pub items: Vec<MembershipLogDto>,
}

/// 把「分」格式化成人民币文案：`2900` → `¥29.00`，`0` → `¥0.00`。
pub fn format_cents(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.abs();
    format!("{sign}¥{}.{:02}", abs / 100, abs % 100)
}

impl MembershipSnapshotDto {
    /// 是否是当前有效的付费会员（`tier != free` 且未过期）。
    pub fn is_member(&self) -> bool {
        if self.tier == "free" || self.tier.is_empty() {
            return false;
        }
        if self.state == "revoked" || self.state == "expired" || self.state == "free" {
            return false;
        }
        if self.is_lifetime {
            return true;
        }
        match self.expires_at.as_deref() {
            Some(s) if !s.is_empty() => chrono::DateTime::parse_from_rfc3339(s)
                .map(|t| t.with_timezone(&chrono::Utc) > chrono::Utc::now())
                .unwrap_or(false),
            _ => true,
        }
    }

    /// 当前生效档位的展示名：会员取套餐名，免费取「免费版」。
    pub fn tier_label(&self) -> String {
        if self.is_member() {
            self.plan_name
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "专业版".to_string())
        } else {
            "免费版".to_string()
        }
    }

    /// 某项权益当前是否可用（只在有效会员快照里查；免费基线另由 `EntitlementCache` 合并）。
    pub fn feature(&self, key: &str) -> Option<&FeatureStateDto> {
        self.features.iter().find(|f| f.feature_key == key)
    }
}

#[cfg(test)]
mod membership_tests {
    use super::*;

    #[test]
    fn format_cents_shows_two_decimals() {
        assert_eq!(format_cents(2900), "¥29.00");
        assert_eq!(format_cents(19900), "¥199.00");
        assert_eq!(format_cents(0), "¥0.00");
        assert_eq!(format_cents(5), "¥0.05");
        assert_eq!(format_cents(-120), "-¥1.20");
    }

    #[test]
    fn plan_helpers_detect_paid_and_per_day() {
        let mut p = PlanDto {
            code: "pro_yearly".into(),
            tier: "pro".into(),
            price_cents: 19900,
            billing_cycle: "year".into(),
            duration_days: Some(365),
            ..Default::default()
        };
        assert!(p.is_paid());
        assert_eq!(p.per_day_cents(), Some(55));
        p.billing_cycle = "lifetime".into();
        p.duration_days = None;
        assert_eq!(p.per_day_cents(), None);
        let free = PlanDto {
            tier: "free".into(),
            ..Default::default()
        };
        assert!(!free.is_paid());
    }

    #[test]
    fn snapshot_member_state_follows_tier_and_expiry() {
        let future = (chrono::Utc::now() + chrono::Duration::days(10)).to_rfc3339();
        let past = (chrono::Utc::now() - chrono::Duration::days(1)).to_rfc3339();
        let mut s = MembershipSnapshotDto {
            tier: "pro".into(),
            state: "active".into(),
            plan_name: Some("专业版 · 月付".into()),
            expires_at: Some(future),
            ..Default::default()
        };
        assert!(s.is_member());
        assert_eq!(s.tier_label(), "专业版 · 月付");
        s.expires_at = Some(past);
        assert!(!s.is_member());
        assert_eq!(s.tier_label(), "免费版");
        s.is_lifetime = true;
        s.expires_at = None;
        assert!(s.is_member());
        s.state = "revoked".into();
        assert!(!s.is_member());
        let free = MembershipSnapshotDto {
            tier: "free".into(),
            state: "free".into(),
            ..Default::default()
        };
        assert!(!free.is_member());
    }
}
