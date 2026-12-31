//! 错误类型。

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LicenseError {
    /// 凭证格式错误（不是 `header.payload.signature`）。
    Malformed,
    /// 凭证头部 `kid` 不在内置公钥集里。
    UnknownKid(String),
    /// 签名校验失败（凭证被篡改，或不是官方私钥签发的）。
    BadSignature,
    /// 凭证已过期。
    Expired,
    /// 签发方不匹配。
    IssuerMismatch,
    /// 受众不匹配。
    AudienceMismatch,
    /// 凭证绑定的安装标识与当前安装不一致。
    SubjectMismatch,
    /// 本地配置 / 密钥格式错误。
    InvalidKey(String),
    /// 网络层错误（服务不可达、超时等）。
    Network(String),
    /// 服务端返回的业务错误（统一错误体 `{"error":{"code","message"}}`）。
    Api {
        status: u16,
        code: String,
        message: String,
    },
    /// 服务端响应无法解析。
    Decode(String),
}

impl LicenseError {
    pub fn code(&self) -> &str {
        match self {
            LicenseError::Malformed => "MALFORMED",
            LicenseError::UnknownKid(_) => "UNKNOWN_KID",
            LicenseError::BadSignature => "BAD_SIGNATURE",
            LicenseError::Expired => "EXPIRED",
            LicenseError::IssuerMismatch => "ISSUER_MISMATCH",
            LicenseError::AudienceMismatch => "AUDIENCE_MISMATCH",
            LicenseError::SubjectMismatch => "SUBJECT_MISMATCH",
            LicenseError::InvalidKey(_) => "INVALID_KEY",
            LicenseError::Network(_) => "NETWORK_ERROR",
            LicenseError::Api { code, .. } => code,
            LicenseError::Decode(_) => "DECODE_ERROR",
        }
    }

    pub fn is_network(&self) -> bool {
        matches!(self, LicenseError::Network(_))
    }
}

impl fmt::Display for LicenseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LicenseError::Malformed => f.write_str("许可凭证格式错误"),
            LicenseError::UnknownKid(kid) => write!(f, "未知的许可签名密钥：{kid}"),
            LicenseError::BadSignature => f.write_str("许可凭证签名无效"),
            LicenseError::Expired => f.write_str("许可凭证已过期"),
            LicenseError::IssuerMismatch => f.write_str("许可凭证签发方不匹配"),
            LicenseError::AudienceMismatch => f.write_str("许可凭证受众不匹配"),
            LicenseError::SubjectMismatch => f.write_str("许可凭证与当前安装不匹配"),
            LicenseError::InvalidKey(detail) => write!(f, "许可公钥无效：{detail}"),
            LicenseError::Network(detail) => write!(f, "无法连接许可服务：{detail}"),
            LicenseError::Api { message, code, .. } => {
                if message.trim().is_empty() {
                    write!(f, "许可服务返回错误（{code}）")
                } else {
                    f.write_str(message)
                }
            }
            LicenseError::Decode(detail) => write!(f, "许可服务返回了无法解析的数据：{detail}"),
        }
    }
}

impl std::error::Error for LicenseError {}
