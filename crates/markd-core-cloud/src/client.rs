//! Markd 官方云盘 HTTP 客户端（`/api/v1/cloud/*`）。
//!
//! 认证：`Authorization: Bearer <token>`（token 由调用方通过 [`TokenSource`] 提供，来自
//! `markd-auth` 的登录态）。所有请求走双栈长连接 `ureq::Agent`，支持 Range 区间读。

use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;

use crate::backend::{ChangesPage, UploadRequest};
use crate::error::{CloudError, Result};
use crate::model::{CloudChange, CloudFileMeta, DeviceInfo, Quota, WorkspaceInfo};
use crate::backend::UploadOutcome;

/// 访问令牌来源。`StaticToken` 适合测试/命令行；正式环境由 `markd-auth` 实现（带刷新）。
pub trait TokenSource: Send + Sync {
    fn token(&self) -> Result<Option<String>>;
    /// 401 时调用；返回新的 token（默认不支持刷新）。
    fn refresh(&self) -> Result<Option<String>> {
        Ok(None)
    }
}

/// 固定 token（测试 / 调试）。
pub struct StaticToken(pub String);

impl TokenSource for StaticToken {
    fn token(&self) -> Result<Option<String>> {
        Ok(Some(self.0.clone()))
    }
}

#[derive(Clone)]
pub struct CloudClient {
    agent: ureq::Agent,
    base_url: String,
    token: Arc<dyn TokenSource>,
    device_id: String,
}

#[derive(Deserialize)]
struct ApiErrorBody {
    #[serde(default)]
    error: Option<ApiErrorInner>,
    #[serde(default)]
    head: Option<CloudFileMeta>,
}

#[derive(Deserialize)]
struct ApiErrorInner {
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct UploadResp {
    #[serde(flatten)]
    meta: CloudFileMeta,
    #[serde(default)]
    deduplicated: bool,
}

#[derive(Deserialize)]
struct WorkspaceResp {
    workspace_id: String,
    #[serde(default)]
    account_id: String,
    #[serde(default)]
    device_name: String,
    #[serde(default)]
    created_at_ms: i64,
    #[serde(default = "default_layout")]
    layout: u32,
}

fn default_layout() -> u32 {
    1
}

#[derive(Deserialize)]
struct FilesResp {
    files: Vec<CloudFileMeta>,
}

impl CloudClient {
    pub fn new(base_url: &str, token: Arc<dyn TokenSource>, device_id: &str) -> Self {
        let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(60)))
            .allow_non_standard_methods(true)
            .max_idle_connections_per_host(4)
            .build()
            .into();
        Self {
            agent,
            base_url: base_url.trim().trim_end_matches('/').to_string(),
            token,
            device_id: device_id.to_string(),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    fn url(&self, path: &str, query: &[(&str, String)]) -> String {
        let mut u = format!("{}/api/v1/cloud{}", self.base_url, path);
        if !query.is_empty() {
            let qs: Vec<String> = query
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| format!("{}={}", k, crate::provider::webdav::percent_encode_seg(v)))
                .collect();
            if !qs.is_empty() {
                u.push('?');
                u.push_str(&qs.join("&"));
            }
        }
        u
    }

    /// 发请求；401 时尝试刷新 token 重试一次。
    fn send(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, String)],
        headers: &[(&str, String)],
        body: Option<&[u8]>,
    ) -> Result<(u16, ureq::http::HeaderMap, Vec<u8>)> {
        self.send_with_url(method, path, || self.url(path, query), headers, body)
    }

    /// 发出 `/api/v1/...` 级别的请求（分享 / 团队空间等不在 `/api/v1/cloud` 前缀下的接口）。
    fn send_api(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, String)],
        body: Option<&[u8]>,
    ) -> Result<(u16, ureq::http::HeaderMap, Vec<u8>)> {
        self.send_with_url(method, path, || format!("{}/api/v1{path}", self.base_url), headers, body)
    }

    fn send_with_url<F: Fn() -> String>(
        &self,
        method: &str,
        path: &str,
        url_of: F,
        headers: &[(&str, String)],
        body: Option<&[u8]>,
    ) -> Result<(u16, ureq::http::HeaderMap, Vec<u8>)> {
        let mut refreshed = false;
        loop {
            let token = self.token.token()?.unwrap_or_default();
            let url = url_of();
            let mut b = ureq::http::Request::builder().method(method).uri(&url);
            if !token.is_empty() {
                b = b.header("Authorization", format!("Bearer {token}"));
            }
            if !self.device_id.is_empty() {
                b = b.header("x-markd-device", self.device_id.as_str());
            }
            for (k, v) in headers {
                b = b.header(*k, v.as_str());
            }
            let req = b
                .body(body.map(|x| x.to_vec()).unwrap_or_default())
                .map_err(|e| CloudError::Provider(format!("构造云盘请求失败：{e}")))?;
            let mut resp = self
                .agent
                .run(req)
                .map_err(|e| CloudError::Transport(format!("云盘请求失败（{method} {path}）：{e}")))?;
            let status = resp.status().as_u16();
            if status == 401 && !refreshed {
                refreshed = true;
                if let Ok(Some(new)) = self.token.refresh() {
                    if !new.is_empty() {
                        continue;
                    }
                }
            }
            let hdrs = resp.headers().clone();
            let data = read_all(&mut resp)?;
            return Ok((status, hdrs, data));
        }
    }

    fn parse_error(status: u16, body: &[u8]) -> CloudError {
        let parsed: Option<ApiErrorBody> = serde_json::from_slice(body).ok();
        let (code, msg, head) = match parsed {
            Some(p) => (
                p.error.as_ref().map(|e| e.code.clone()).unwrap_or_default(),
                p.error.as_ref().map(|e| e.message.clone()).unwrap_or_default(),
                p.head,
            ),
            None => (String::new(), String::from_utf8_lossy(body).chars().take(200).collect(), None),
        };
        match status {
            401 | 403 => CloudError::Auth(format!("{code} {msg}").trim().to_string()),
            404 => CloudError::NotFound(msg),
            409 => {
                if let Some(h) = head {
                    CloudError::Conflict {
                        head_rev: h.rev,
                        head_hash: h.hash,
                        updated_at_ms: h.updated_at_ms,
                    }
                } else if code == "already_exists" || msg.contains("已存在") {
                    CloudError::AlreadyExists(msg)
                } else {
                    CloudError::Conflict {
                        head_rev: 0,
                        head_hash: String::new(),
                        updated_at_ms: 0,
                    }
                }
            }
            412 => CloudError::PreconditionFailed,
            413 => CloudError::Quota(msg),
            _ => CloudError::Http {
                status,
                message: format!("{code} {msg}").trim().to_string(),
            },
        }
    }

    fn expect_ok(&self, status: u16, body: Vec<u8>) -> Result<Vec<u8>> {
        if (200..300).contains(&status) {
            Ok(body)
        } else {
            Err(Self::parse_error(status, &body))
        }
    }

    // ── 基础 ────────────────────────────────────────────────────────────

    pub fn ping(&self) -> Result<i64> {
        let (status, _, body) = self.send("GET", "/ping", &[], &[], None)?;
        let body = self.expect_ok(status, body)?;
        #[derive(Deserialize)]
        struct P {
            #[serde(default)]
            server_time_ms: i64,
        }
        Ok(serde_json::from_slice::<P>(&body).map(|p| p.server_time_ms).unwrap_or(0))
    }

    pub fn register_device(&self, d: &DeviceInfo) -> Result<()> {
        let body = serde_json::to_vec(&serde_json::json!({
            "device_id": d.device_id,
            "name": d.name,
            "platform": d.platform,
        }))?;
        let (status, _, resp) = self.send(
            "POST",
            "/devices",
            &[],
            &[("Content-Type", "application/json".into())],
            Some(&body),
        )?;
        self.expect_ok(status, resp)?;
        Ok(())
    }

    pub fn get_workspace(&self) -> Result<Option<WorkspaceInfo>> {
        let (status, _, body) = self.send("GET", "/workspace", &[], &[], None)?;
        if status == 404 {
            return Ok(None);
        }
        let body = self.expect_ok(status, body)?;
        let w: WorkspaceResp = serde_json::from_slice(&body)?;
        Ok(Some(WorkspaceInfo {
            workspace_id: w.workspace_id,
            account_id: w.account_id,
            device_name: w.device_name,
            created_at_ms: w.created_at_ms,
            layout: w.layout,
        }))
    }

    pub fn init_workspace(&self, account_id: &str, device_name: &str) -> Result<WorkspaceInfo> {
        let body = serde_json::to_vec(&serde_json::json!({
            "account_id": account_id,
            "device_name": device_name,
        }))?;
        let (status, _, resp) = self.send(
            "POST",
            "/workspace",
            &[],
            &[("Content-Type", "application/json".into())],
            Some(&body),
        )?;
        let resp = self.expect_ok(status, resp)?;
        let w: WorkspaceResp = serde_json::from_slice(&resp)?;
        Ok(WorkspaceInfo {
            workspace_id: w.workspace_id,
            account_id: w.account_id,
            device_name: w.device_name,
            created_at_ms: w.created_at_ms,
            layout: w.layout,
        })
    }

    // ── 文件 ────────────────────────────────────────────────────────────

    pub fn list_files(&self, prefix: &str, recursive: bool) -> Result<Vec<CloudFileMeta>> {
        let (status, _, body) = self.send(
            "GET",
            "/files",
            &[
                ("prefix", prefix.to_string()),
                ("recursive", if recursive { "1".into() } else { "0".into() }),
            ],
            &[],
            None,
        )?;
        let body = self.expect_ok(status, body)?;
        let r: FilesResp = serde_json::from_slice(&body)?;
        Ok(r.files)
    }

    pub fn stat_file(&self, file_id: &str) -> Result<Option<CloudFileMeta>> {
        let (status, _, body) = self.send("GET", &format!("/files/{file_id}"), &[], &[], None)?;
        if status == 404 {
            return Ok(None);
        }
        let body = self.expect_ok(status, body)?;
        Ok(Some(serde_json::from_slice(&body)?))
    }

    /// 区间读取文件内容，返回 `(数据, 总大小)`。
    pub fn read_range(&self, file_id: &str, start: u64, end_inclusive: Option<u64>) -> Result<(Vec<u8>, Option<u64>)> {
        let mut headers: Vec<(&str, String)> = Vec::new();
        if start > 0 || end_inclusive.is_some() {
            let range = match end_inclusive {
                Some(e) => format!("bytes={start}-{e}"),
                None => format!("bytes={start}-"),
            };
            headers.push(("Range", range));
        }
        let (status, hdrs, body) = self.send("GET", &format!("/files/{file_id}/content"), &[], &headers, None)?;
        if status == 416 {
            return Ok((Vec::new(), None));
        }
        if status == 404 {
            return Err(CloudError::NotFound(file_id.to_string()));
        }
        if !(status == 200 || status == 206) {
            return Err(Self::parse_error(status, &body));
        }
        let total = hdrs
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.rsplit('/').next())
            .and_then(|s| s.trim().parse::<u64>().ok())
            .or_else(|| {
                hdrs.get("x-markd-total-size")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
            });
        Ok((body, total))
    }

    pub fn upload(&self, req: &UploadRequest) -> Result<UploadOutcome> {
        let hash = req.hash();
        let file_id = req
            .file_id
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let mut headers: Vec<(&str, String)> = vec![
            ("Content-Type", "application/octet-stream".into()),
            ("x-markd-hash", hash.clone()),
        ];
        let mut query: Vec<(&str, String)> = Vec::new();
        if req.file_id.is_some() {
            if let Some(base) = req.base_rev {
                headers.push(("If-Match", format!("rev-{base}")));
            }
        } else {
            query.push(("parent", req.parent.clone()));
            query.push(("name", req.name.clone()));
            query.push(("create", "1".into()));
        }
        let (status, _, body) = self.send(
            "PUT",
            &format!("/files/{file_id}/content"),
            &query,
            &headers,
            Some(&req.data),
        )?;
        if status == 412 {
            return Err(CloudError::PreconditionFailed);
        }
        if status == 409 {
            return Err(Self::parse_error(status, &body));
        }
        let body = self.expect_ok(status, body)?;
        let r: UploadResp = serde_json::from_slice(&body)?;
        Ok(UploadOutcome {
            meta: r.meta,
            deduplicated: r.deduplicated,
        })
    }

    pub fn mkdir(&self, parent: &str, name: &str) -> Result<CloudFileMeta> {
        let body = serde_json::to_vec(&serde_json::json!({ "parent": parent, "name": name }))?;
        let (status, _, resp) = self.send(
            "POST",
            "/folders",
            &[],
            &[("Content-Type", "application/json".into())],
            Some(&body),
        )?;
        let resp = self.expect_ok(status, resp)?;
        Ok(serde_json::from_slice(&resp)?)
    }

    pub fn move_file(&self, file_id: &str, parent: &str, name: &str) -> Result<CloudFileMeta> {
        let body = serde_json::to_vec(&serde_json::json!({ "parent": parent, "name": name }))?;
        let (status, _, resp) = self.send(
            "POST",
            &format!("/files/{file_id}/move"),
            &[],
            &[("Content-Type", "application/json".into())],
            Some(&body),
        )?;
        let resp = self.expect_ok(status, resp)?;
        Ok(serde_json::from_slice(&resp)?)
    }

    pub fn delete_file(&self, file_id: &str) -> Result<()> {
        let (status, _, body) = self.send("DELETE", &format!("/files/{file_id}"), &[], &[], None)?;
        if status == 404 {
            return Ok(());
        }
        self.expect_ok(status, body)?;
        Ok(())
    }

    pub fn changes(&self, since: i64, wait_secs: u64) -> Result<ChangesPage> {
        let (status, _, body) = self.send(
            "GET",
            "/changes",
            &[("since", since.to_string()), ("wait", wait_secs.to_string())],
            &[],
            None,
        )?;
        let body = self.expect_ok(status, body)?;
        #[derive(Deserialize)]
        struct ChangesResp {
            changes: Vec<CloudChange>,
            #[serde(default)]
            cursor: i64,
            #[serde(default)]
            has_more: bool,
        }
        let r: ChangesResp = serde_json::from_slice(&body)?;
        Ok(ChangesPage {
            changes: r.changes,
            cursor: r.cursor,
            has_more: r.has_more,
        })
    }

    pub fn usage(&self) -> Result<Quota> {
        let (status, _, body) = self.send("GET", "/usage", &[], &[], None)?;
        let body = self.expect_ok(status, body)?;
        Ok(serde_json::from_slice(&body)?)
    }

    /// 读取服务端保存的某个历史版本（`rev` 在查询串里）。
    pub fn read_version(&self, file_id: &str, rev: i64) -> Result<Vec<u8>> {
        let (status, _, body) = self.send(
            "GET",
            &format!("/files/{file_id}/content"),
            &[("rev", rev.to_string())],
            &[],
            None,
        )?;
        if status == 404 {
            return Err(CloudError::NotFound(format!("{file_id}@{rev}")));
        }
        self.expect_ok(status, body)
    }

    // ── 云盘第三轮：分享链接 ──────────────────────────────────────────────

    fn api_json(
        &self,
        method: &str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value> {
        let raw = body.map(|v| serde_json::to_vec(v)).transpose()?;
        let headers = if raw.is_some() {
            vec![("Content-Type", "application/json".to_string())]
        } else {
            Vec::new()
        };
        let (status, _, resp) = self.send_api(method, path, &headers, raw.as_deref())?;
        let resp = self.expect_ok(status, resp)?;
        if resp.is_empty() {
            Ok(serde_json::Value::Null)
        } else {
            Ok(serde_json::from_slice(&resp)?)
        }
    }

    pub fn create_share(&self, req: &serde_json::Value) -> Result<serde_json::Value> {
        self.api_json("POST", "/cloud/shares", Some(req))
    }

    pub fn list_shares(&self, file_id: Option<&str>, space_id: Option<&str>) -> Result<serde_json::Value> {
        let mut path = "/cloud/shares".to_string();
        if let Some(fid) = file_id {
            path.push_str(&format!("?file_id={fid}"));
        } else if let Some(sid) = space_id {
            path.push_str(&format!("?space_id={sid}"));
        }
        self.api_json("GET", &path, None)
    }

    pub fn update_share(&self, share_id: &str, req: &serde_json::Value) -> Result<serde_json::Value> {
        self.api_json("PATCH", &format!("/cloud/shares/{share_id}"), Some(req))
    }

    pub fn revoke_share(&self, share_id: &str) -> Result<serde_json::Value> {
        self.api_json("POST", &format!("/cloud/shares/{share_id}/revoke"), Some(&serde_json::json!({})))
    }

    pub fn delete_share(&self, share_id: &str) -> Result<serde_json::Value> {
        self.api_json("DELETE", &format!("/cloud/shares/{share_id}"), None)
    }

    // ── 云盘第三轮：团队空间 ──────────────────────────────────────────────

    pub fn list_spaces(&self) -> Result<serde_json::Value> {
        self.api_json("GET", "/spaces", None)
    }

    pub fn create_space(&self, name: &str, description: &str) -> Result<serde_json::Value> {
        self.api_json("POST", "/spaces", Some(&serde_json::json!({"name": name, "description": description})))
    }

    pub fn update_space(&self, space_id: &str, req: &serde_json::Value) -> Result<serde_json::Value> {
        self.api_json("PATCH", &format!("/spaces/{space_id}"), Some(req))
    }

    pub fn delete_space(&self, space_id: &str) -> Result<serde_json::Value> {
        self.api_json("DELETE", &format!("/spaces/{space_id}"), None)
    }

    pub fn list_space_members(&self, space_id: &str) -> Result<serde_json::Value> {
        self.api_json("GET", &format!("/spaces/{space_id}/members"), None)
    }

    pub fn update_space_member_role(&self, space_id: &str, user_id: i64, role: &str) -> Result<serde_json::Value> {
        self.api_json("PATCH", &format!("/spaces/{space_id}/members/{user_id}"), Some(&serde_json::json!({"role": role})))
    }

    pub fn remove_space_member(&self, space_id: &str, user_id: i64) -> Result<serde_json::Value> {
        self.api_json("DELETE", &format!("/spaces/{space_id}/members/{user_id}"), None)
    }

    pub fn leave_space(&self, space_id: &str) -> Result<serde_json::Value> {
        self.api_json("POST", &format!("/spaces/{space_id}/leave"), Some(&serde_json::json!({})))
    }

    pub fn transfer_space_owner(&self, space_id: &str, user_id: i64) -> Result<serde_json::Value> {
        self.api_json("POST", &format!("/spaces/{space_id}/transfer-owner"), Some(&serde_json::json!({"user_id": user_id})))
    }

    pub fn create_space_invite(&self, space_id: &str, role: &str, expires_in_seconds: Option<i64>, max_uses: Option<i32>) -> Result<serde_json::Value> {
        self.api_json(
            "POST",
            &format!("/spaces/{space_id}/invites"),
            Some(&serde_json::json!({"role": role, "expires_in_seconds": expires_in_seconds, "max_uses": max_uses})),
        )
    }

    pub fn list_space_invites(&self, space_id: &str) -> Result<serde_json::Value> {
        self.api_json("GET", &format!("/spaces/{space_id}/invites"), None)
    }

    pub fn revoke_space_invite(&self, space_id: &str, invite_id: &str) -> Result<serde_json::Value> {
        self.api_json("DELETE", &format!("/spaces/{space_id}/invites/{invite_id}"), None)
    }

    pub fn accept_space_invite(&self, token: &str) -> Result<serde_json::Value> {
        self.api_json("POST", &format!("/invites/{token}/accept"), Some(&serde_json::json!({})))
    }

    /// 列出团队空间文件（`/api/v1/cloud/spaces/{space_id}/files`）。
    pub fn list_space_files(
        &self,
        space_id: &str,
        prefix: &str,
        recursive: bool,
    ) -> Result<serde_json::Value> {
        let mut path = format!(
            "/cloud/spaces/{space_id}/files?prefix={}&recursive={}",
            encode_query(prefix),
            if recursive { "1" } else { "0" }
        );
        if path.ends_with("?prefix=&recursive=0") {
            path = format!("/cloud/spaces/{space_id}/files");
        }
        self.api_json("GET", &path, None)
    }
}

/// 极简 query 编码（团队空间路径含中文与 `/`）。
fn encode_query(raw: &str) -> String {
    let mut out = String::new();
    for b in raw.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn read_all(resp: &mut ureq::http::Response<ureq::Body>) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    resp.body_mut()
        .as_reader()
        .read_to_end(&mut out)
        .map_err(|e| CloudError::Transport(e.to_string()))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_building_encodes_query() {
        let c = CloudClient::new("http://127.0.0.1:8080/", Arc::new(StaticToken("t".into())), "dev");
        let u = c.url("/files", &[("prefix", "工作/周报".into()), ("recursive", "1".into())]);
        assert!(u.starts_with("http://127.0.0.1:8080/api/v1/cloud/files?"), "{u}");
        assert!(u.contains("recursive=1"));
        assert!(!u.contains(' '));
        // 去掉空值参数，保留 0
        let u2 = c.url("/changes", &[("since", "3".into()), ("wait", "0".into()), ("x", "".into())]);
        assert_eq!(u2, "http://127.0.0.1:8080/api/v1/cloud/changes?since=3&wait=0");
    }

    #[test]
    fn parse_error_maps_status_codes() {
        let body = br#"{"error":{"code":"conflict","message":"rev mismatch"},"head":{"file_id":"f1","parent":"","name":"a.md","size":1,"hash":"h","rev":4,"updated_at_ms":9,"deleted":false,"kind":"file"}}"#;
        let e = CloudClient::parse_error(409, body);
        assert_eq!(
            e,
            CloudError::Conflict {
                head_rev: 4,
                head_hash: "h".into(),
                updated_at_ms: 9
            }
        );
        let e2 = CloudClient::parse_error(409, r#"{"error":{"code":"already_exists","message":"同名"}}"#.as_bytes());
        assert!(matches!(e2, CloudError::AlreadyExists(_)));
        let e3 = CloudClient::parse_error(401, b"");
        assert!(matches!(e3, CloudError::Auth(_)));
        let e4 = CloudClient::parse_error(500, b"boom");
        assert!(matches!(e4, CloudError::Http { status: 500, .. }));
        assert!(e4.is_retryable());
    }
}
