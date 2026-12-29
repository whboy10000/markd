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
