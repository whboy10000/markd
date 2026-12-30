//! 账号服务错误类型。

use std::fmt;

/// 调用账号后端可能出现的错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// 后端返回的业务错误：统一错误体 `{"error":{"code","message"}}`。
    Api {
        /// HTTP 状态码（400 / 401 / 403 / 404 / 409 / 500 …）。
        status: u16,
        /// 业务错误码，如 `INVALID_CREDENTIALS` / `USERNAME_TAKEN`。
        code: String,
        /// 后端给用户看的中文说明。
        message: String,
    },
    /// 网络层失败：服务未启动、连接被拒绝、超时、DNS 解析失败等。
    Network(String),
    /// 后端响应不是预期的 JSON（地址填错、返回了网页等）。
    Decode(String),
}

impl AuthError {
    /// 稳定的错误码（业务错误用后端 code，其它用本地占位）。
    pub fn code(&self) -> &str {
        match self {
            AuthError::Api { code, .. } => code,
            AuthError::Network(_) => "NETWORK_ERROR",
            AuthError::Decode(_) => "DECODE_ERROR",
        }
    }

    /// 是否是「未认证 / 凭证失效」类错误（HTTP 401）。
    pub fn is_unauthorized(&self) -> bool {
        matches!(self, AuthError::Api { status: 401, .. })
    }

    /// 是否是「账号或密码错误」。
    pub fn is_invalid_credentials(&self) -> bool {
        matches!(
            self,
            AuthError::Api { code, .. } if code == "INVALID_CREDENTIALS"
        )
    }

    /// 是否是网络层错误（例如后端没启动）。
    pub fn is_network(&self) -> bool {
        matches!(self, AuthError::Network(_))
    }

    pub fn status(&self) -> Option<u16> {
        match self {
            AuthError::Api { status, .. } => Some(*status),
            _ => None,
        }
    }
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AuthError::Api { message, code, .. } => {
                if message.trim().is_empty() {
                    write!(f, "账号服务返回错误（{code}）")
                } else {
                    f.write_str(message)
                }
            }
            AuthError::Network(detail) => {
                write!(f, "无法连接到账号服务：{detail}")
            }
            AuthError::Decode(detail) => write!(f, "账号服务返回了无法解析的数据：{detail}"),
        }
    }
}

impl std::error::Error for AuthError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_prefers_backend_message() {
        let e = AuthError::Api {
            status: 401,
            code: "INVALID_CREDENTIALS".into(),
            message: "账号或密码错误".into(),
        };
        assert_eq!(e.to_string(), "账号或密码错误");
        assert_eq!(e.code(), "INVALID_CREDENTIALS");
        assert!(e.is_unauthorized());
        assert!(e.is_invalid_credentials());
        assert_eq!(e.status(), Some(401));
    }

    #[test]
    fn network_error_is_descriptive() {
        let e = AuthError::Network("connection refused".into());
        assert!(e.to_string().contains("无法连接到账号服务"));
        assert!(e.is_network());
        assert!(!e.is_unauthorized());
    }
}
