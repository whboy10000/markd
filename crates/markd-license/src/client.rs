//! 许可心跳 HTTP 客户端（对接 `markd-backend` 的 `POST /api/v1/license/heartbeat`）。
//!
//! 只做阻塞式 HTTP：界面层请放到后台线程调用，不要在 UI 线程里直接请求。

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::LicenseError;
use crate::build_info::{BUILD_ID, arch, os, version};

/// 心跳请求体（与后端 `HeartbeatRequest` 字段一一对应）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct HeartbeatRequest {
    /// 安装标识（32 位十六进制随机串）。
    pub install_id: String,
    /// 构建标识（`版本+提交` 或 `版本+目标三元组+git 短哈希`）。
    pub build_id: String,
    /// 客户端版本。
    pub version: String,
    /// 操作系统（`macos` / `windows` / `linux`）。
    pub os: String,
    /// CPU 架构（`aarch64` / `x86_64`）。
    pub arch: String,
    /// 商业授权主体名称（仅用户主动填写时携带）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub org: Option<String>,
    /// 商业授权码（仅用户主动填写时携带；服务端只存哈希）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license_key: Option<String>,
}

impl HeartbeatRequest {
    /// 以当前二进制的构建信息构造心跳请求。
    pub fn for_this_install(install_id: impl Into<String>) -> Self {
        Self {
            install_id: install_id.into(),
            build_id: BUILD_ID.to_string(),
            version: version().to_string(),
            os: os().to_string(),
            arch: arch().to_string(),
            org: None,
            license_key: None,
        }
    }
}

/// 心跳响应（服务端签发的短期安装许可凭证）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct HeartbeatResponse {
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub kid: String,
    #[serde(default)]
    pub issued_at: String,
    #[serde(default)]
    pub expires_at: String,
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub server_time: String,
}

/// 许可服务 HTTP 客户端（线程安全，可 `clone()` 后丢进后台线程）。
#[derive(Debug, Clone)]
pub struct LicenseClient {
    agent: ureq::Agent,
    base_url: String,
}

/// 本地开发默认后端地址（与 `markd-auth` 保持一致）。
pub const DEFAULT_BASE_URL: &str = "http://127.0.0.1:8080";
/// 覆盖后端地址的环境变量名。
pub const ENV_BASE_URL: &str = "MARKD_BACKEND_URL";

impl LicenseClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        let base_url = base_url.into().trim().trim_end_matches('/').to_string();
        let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        Self { agent, base_url }
    }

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
        format!("markd-license/{}", version())
    }

    /// `POST /api/v1/license/heartbeat`：上报许可心跳并取回签名凭证。
    pub fn heartbeat(&self, req: &HeartbeatRequest) -> Result<HeartbeatResponse, LicenseError> {
        let resp = self
            .agent
            .post(&self.url("/api/v1/license/heartbeat"))
            .header("User-Agent", Self::user_agent())
            .send_json(req)
            .map_err(|e| LicenseError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        let mut resp = resp;
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| LicenseError::Network(format!("读取响应失败：{e}")))?;
        if (200..300).contains(&status) {
            serde_json::from_str(&text).map_err(|e| {
                LicenseError::Decode(format!("{e}（{}）", brief(&text)))
            })
        } else {
            Err(api_error(status, &text))
        }
    }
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

#[derive(Debug, Deserialize)]
struct ErrorBody {
    error: ErrorInfo,
}

#[derive(Debug, Deserialize)]
struct ErrorInfo {
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
}

fn api_error(status: u16, text: &str) -> LicenseError {
    if let Ok(body) = serde_json::from_str::<ErrorBody>(text) {
        return LicenseError::Api {
            status,
            code: if body.error.code.is_empty() {
                "HTTP_ERROR".to_string()
            } else {
                body.error.code
            },
            message: body.error.message,
        };
    }
    let snippet = brief(text);
    let message = if snippet.is_empty() {
        format!("许可服务返回 HTTP {status}")
    } else {
        format!("许可服务返回 HTTP {status}：{snippet}")
    };
    LicenseError::Api {
        status,
        code: "HTTP_ERROR".to_string(),
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn request_for_this_install_carries_build_info() {
        let req = HeartbeatRequest::for_this_install("a".repeat(32));
        assert_eq!(req.build_id, BUILD_ID);
        assert_eq!(req.version, version());
        assert_eq!(req.os, os());
        assert_eq!(req.arch, arch());
        assert!(!req.build_id.is_empty());
    }

    /// 起一个只应答一次请求的本地 HTTP 服务，返回 (base_url, 请求体)。
    fn one_shot_server(
        status_line: &'static str,
        body: &'static str,
    ) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                let mut raw = String::new();
                let mut buf = [0u8; 4096];
                loop {
                    match stream.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            raw.push_str(&String::from_utf8_lossy(&buf[..n]));
                            if let Some((head, body_part)) = raw.split_once("\r\n\r\n") {
                                let content_len = head
                                    .lines()
                                    .find_map(|l| {
                                        l.to_ascii_lowercase()
                                            .strip_prefix("content-length:")
                                            .and_then(|v| v.trim().parse::<usize>().ok())
                                    })
                                    .unwrap_or(0);
                                if body_part.len() >= content_len {
                                    break;
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
                let body_part = raw.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
                let _ = tx.send(body_part);
                let resp = format!(
                    "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}"), rx)
    }

    #[test]
    fn heartbeat_roundtrips_json_and_parses_errors() {
        let (base, rx) = one_shot_server(
            "200 OK",
            r#"{"token":"h.p.s","kid":"test-k1","issued_at":"2026-12-31T00:00:00Z","expires_at":"2027-01-07T00:00:00Z","tier":"community","server_time":"2026-12-31T00:00:00Z"}"#,
        );
        let client = LicenseClient::new(base);
        let req = HeartbeatRequest::for_this_install("b".repeat(32));
        let resp = client.heartbeat(&req).unwrap();
        assert_eq!(resp.token, "h.p.s");
        assert_eq!(resp.kid, "test-k1");
        let sent: serde_json::Value = serde_json::from_str(&rx.recv().unwrap()).unwrap();
        assert_eq!(sent["install_id"], "b".repeat(32));
        assert_eq!(sent["build_id"], BUILD_ID);
        assert!(sent.get("license_key").is_none(), "未填写授权码时不应发送该字段");

        let (base, rx) = one_shot_server(
            "503 Service Unavailable",
            r#"{"error":{"code":"LICENSE_UNAVAILABLE","message":"许可服务未配置签名密钥"}}"#,
        );
        let client = LicenseClient::new(base);
        let err = client.heartbeat(&req).unwrap_err();
        assert_eq!(err.code(), "LICENSE_UNAVAILABLE");
        assert!(err.to_string().contains("许可服务未配置签名密钥"));
        let _ = rx.recv();
    }

    #[test]
    fn base_url_trailing_slash_is_trimmed() {
        let c = LicenseClient::new("http://127.0.0.1:8080/");
        assert_eq!(c.base_url(), "http://127.0.0.1:8080");
        assert_eq!(c.url("/api/v1/license/heartbeat"), "http://127.0.0.1:8080/api/v1/license/heartbeat");
    }
}
