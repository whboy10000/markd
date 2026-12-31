//! WebDAV 提供方（群晖 / 威联通 / TrueNAS / Nextcloud / Alist / 坚果云…）。
//!
//! 只实现云盘需要的 6 个动作：`PROPFIND` 列目录、`GET`（含 Range）、`PUT`（含 If-Match /
//! If-None-Match）、`MOVE`、`DELETE`、`MKCOL`。请求走长驻 `ureq::Agent`（keep-alive +
//! 双栈），支持同时配置公网地址与局域网地址（`lan_endpoint`），连接时并行探测选更快的。

use std::time::Duration;

use base64::Engine;

use super::{Caps, RemoteEntry, RemoteStat, StorageProvider, WriteCond, parse_http_date_ms};
use crate::error::{CloudError, Result};
use crate::model::normalize_rel;

type Agent = ureq::Agent;

#[derive(Clone, Debug)]
pub struct WebDavProvider {
    agent: Agent,
    /// 选中的端点（不含末尾 `/`）。
    endpoint: String,
    /// 用户云目录的 URL 路径（以 `/` 开头，无末尾 `/`）。
    base_path: String,
    auth: Option<String>,
    caps: Caps,
}

impl WebDavProvider {
    pub fn new(
        endpoint: &str,
        lan_endpoint: Option<&str>,
        base_path: &str,
        username: &str,
        password: &str,
    ) -> Result<Self> {
        let agent: Agent = markd_core_net::dual_stack_builder!()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(30)))
            .allow_non_standard_methods(true)
            .max_idle_connections_per_host(4)
            .build()
            .into();

        // 公网 / 局域网双端点：UNAVAILABLE 或探测超时就换另一个。
        let primary = endpoint.trim().trim_end_matches('/').to_string();
        let lan = lan_endpoint
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());
        let mut chosen = primary.clone();
        if let Some(lan) = lan {
            let t0 = std::time::Instant::now();
            let ok_primary = probe_endpoint(&agent, &primary);
            let primary_ms = t0.elapsed().as_millis();
            let t1 = std::time::Instant::now();
            let ok_lan = probe_endpoint(&agent, &lan);
            let lan_ms = t1.elapsed().as_millis();
            if ok_lan && (!ok_primary || lan_ms <= primary_ms) {
                chosen = lan;
            }
        }

        let auth = if username.trim().is_empty() && password.is_empty() {
            None
        } else {
            let raw = format!("{}:{}", username.trim(), password);
            Some(format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(raw)
            ))
        };

        Ok(Self {
            agent,
            endpoint: chosen,
            base_path: normalize_base_path(base_path),
            auth,
            caps: Caps {
                range_read: true,
                conditional_write: true,
                server_move: true,
                presign: false,
                cdn: false,
                listing_etag: true,
                zstd: false,
            },
        })
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    fn url_of(&self, rel: &str) -> Result<String> {
        let rel = normalize_rel(rel)?;
        let mut url = format!("{}{}", self.endpoint, self.base_path);
        if rel.is_empty() {
            if !url.ends_with('/') {
                url.push('/');
            }
            return Ok(url);
        }
        for seg in rel.split('/') {
            url.push('/');
            url.push_str(&percent_encode_seg(seg));
        }
        Ok(url)
    }

    fn request(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> Result<ureq::http::Response<ureq::Body>> {
        let mut builder = ureq::http::Request::builder().method(method).uri(url);
        if let Some(auth) = &self.auth {
            builder = builder.header("Authorization", auth.as_str());
        }
        for (k, v) in headers {
            builder = builder.header(*k, *v);
        }
        let req = builder
            .body(body.map(|b| b.to_vec()).unwrap_or_default())
            .map_err(|e| CloudError::Provider(format!("构造 WebDAV 请求失败：{e}")))?;
        self.agent
            .run(req)
            .map_err(|e| CloudError::Transport(format!("WebDAV {method} 失败：{e}")))
    }

    fn ensure_dir(&self, rel_dir: &str) -> Result<()> {
        let rel_dir = normalize_rel(rel_dir)?;
        if rel_dir.is_empty() {
            // 确保 base 路径存在（逐级 MKCOL）
            return self.ensure_base();
        }
        let mut acc = String::new();
        for seg in rel_dir.split('/') {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            let url = self.url_of(&acc)?;
            let url = if url.ends_with('/') { url } else { format!("{url}/") };
            let resp = self.request("MKCOL", &url, &[], None)?;
            let status = resp.status().as_u16();
            if !(status == 201 || status == 405 || status == 301 || status == 200 || status == 409) {
                return Err(CloudError::Http {
                    status,
                    message: format!("MKCOL {acc} 失败"),
                });
            }
        }
        Ok(())
    }

    fn ensure_base(&self) -> Result<()> {
        // base_path 形如 /share/Notes/Markd/users/u_1：从已有的前缀开始逐级 MKCOL，
        // 已存在的（405/301）继续往下。
        let mut acc = String::new();
        let mut first = true;
        for seg in self.base_path.split('/').filter(|s| !s.is_empty()) {
            acc.push('/');
            acc.push_str(&percent_encode_seg(seg));
            let url = format!("{}{}{}", self.endpoint, acc, "/");
            if let Ok(resp) = self.request("MKCOL", &url, &[], None) {
                let status = resp.status().as_u16();
                // 405 = 已存在；403/409 等交给后续实际写入报错
                let _ = (status, first);
            }
            first = false;
        }
        Ok(())
    }
}

fn probe_endpoint(agent: &Agent, endpoint: &str) -> bool {
    // 只要 TCP/TLS 建连成功即可（OPTIONS 很多服务器不开放，用根路径 HEAD 也可被拒，
    // 这里仅以「拿到了 HTTP 响应」为准）。
    let url = format!("{endpoint}/");
    let req = match ureq::http::Request::builder().method("OPTIONS").uri(&url).body(()) {
        Ok(r) => r,
        Err(_) => return false,
    };
    agent.run(req).is_ok()
}

fn normalize_base_path(p: &str) -> String {
    let trimmed = p.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        String::new()
    } else if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    }
}

/// URL 路径段百分号编码（保留 unreserved）。
pub fn percent_encode_seg(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.as_bytes() {
        let c = *b;
        if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.' | b'~') {
            out.push(c as char);
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    out
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// 把一个 XML 片段里 `local` 名字的元素内部文本全部找出来（容忍命名空间前缀、大小写前缀）。
pub(crate) fn elements<'a>(xml: &'a str, local: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let bytes = xml.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let Some(lt) = xml[i..].find('<') else { break };
        let start = i + lt;
        let after = start + 1;
        // 跳过注释 / 声明 / 关闭标签
        if after >= bytes.len() {
            break;
        }
        let c = bytes[after] as char;
        if c == '?' || c == '!' || c == '/' {
            i = after;
            continue;
        }
        // 读标签名
        let mut n = after;
        while n < bytes.len() {
            let ch = bytes[n] as char;
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == ':' || ch == '.' {
                n += 1;
            } else {
                break;
            }
        }
        let qname = &xml[after..n];
        let name_local = qname.rsplit(':').next().unwrap_or(qname);
        // 找到开标签结束 '>'
        let Some(gt_rel) = xml[n..].find('>') else { break };
        let gt = n + gt_rel;
        let self_closing = gt > after && bytes[gt - 1] == b'/';
        if name_local.eq_ignore_ascii_case(local) {
            if self_closing {
                out.push("");
                i = gt + 1;
                continue;
            }
            // 找对应闭标签 </...:local>
            let close_marker = format!(":{local}>");
            let close_plain = format!("</{local}>");
            let inner_start = gt + 1;
            let mut search = inner_start;
            let mut found_end: Option<(usize, usize)> = None;
            while let Some(rel) = xml[search..].find("</") {
                let cs = search + rel;
                let ce = match xml[cs..].find('>') {
                    Some(x) => cs + x + 1,
                    None => break,
                };
                let closing = &xml[cs..ce];
                let lc = closing.to_ascii_lowercase();
                if lc.ends_with(&close_marker) || lc == close_plain {
                    found_end = Some((cs, ce));
                    break;
                }
                search = ce;
            }
            if let Some((cs, ce)) = found_end {
                out.push(&xml[inner_start..cs]);
                i = ce;
            } else {
                i = gt + 1;
            }
        } else {
            i = gt + 1;
        }
    }
    out
}

pub(crate) fn text_of(xml: &str, local: &str) -> Option<String> {
    elements(xml, local).into_iter().next().map(|s| s.trim().to_string())
}

fn parse_multistatus(xml: &str, base_path: &str) -> Vec<(String, RemoteEntry)> {
    let mut out = Vec::new();
    for resp in elements(xml, "response") {
        let Some(href_raw) = text_of(resp, "href") else { continue };
        // href 可能是绝对 URL、绝对路径或相对路径：统一取路径部分再百分号解码
        let path_part = if let Some(rest) = href_raw
            .strip_prefix("http://")
            .or_else(|| href_raw.strip_prefix("https://"))
        {
            match rest.find('/') {
                Some(idx) => &rest[idx..],
                None => "/",
            }
        } else {
            href_raw.as_str()
        };
        let decoded = percent_decode(path_part);
        let is_collection = resp.to_ascii_lowercase().contains("collection");
        let rel = rel_from_path(&decoded, base_path);
        let Some(rel) = rel else { continue };
        let size = text_of(resp, "getcontentlength")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let etag = text_of(resp, "getetag");
        let modified_ms = text_of(resp, "getlastmodified").and_then(|s| parse_http_date_ms(&s));
        let rel_clean = rel.trim_end_matches('/').to_string();
        out.push((
            rel_clean.clone(),
            RemoteEntry {
                rel: rel_clean,
                size,
                etag,
                modified_ms,
                is_dir: is_collection || rel.ends_with('/'),
            },
        ));
    }
    out
}

/// 把 href 解码后的绝对路径转成相对用户云目录的 `rel`。
/// 不属于 base_path 之下的返回 None。
fn rel_from_path(path: &str, base_path: &str) -> Option<String> {
    let path = path.trim_end_matches('/');
    let base = base_path.trim_end_matches('/');
    if base.is_empty() {
        return Some(path.trim_start_matches('/').to_string());
    }
    if path == base {
        return Some(String::new());
    }
    let prefix = format!("{base}/");
    if let Some(rest) = path.strip_prefix(&prefix) {
        return Some(rest.to_string());
    }
    // 某些服务器（如 Alist）返回的 href 会带完整前缀或额外编码，这里做一次「后缀匹配」兜底：
    // 只要路径以 base 的最后一段之后结尾就不可靠，直接放弃，避免把别人的文件列进来。
    None
}

fn status_err(status: u16, what: &str, body: &str) -> CloudError {
    let msg = body.trim();
    let msg = if msg.len() > 200 { &msg[..200] } else { msg };
    match status {
        401 | 403 => CloudError::Auth(format!("WebDAV {what}：{status} {msg}")),
        404 => CloudError::NotFound(format!("WebDAV {what}：{msg}")),
        412 => CloudError::PreconditionFailed,
        _ => CloudError::Http {
            status,
            message: format!("WebDAV {what}：{msg}"),
        },
    }
}

fn read_body(resp: &mut ureq::http::Response<ureq::Body>) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    use std::io::Read;
    resp.body_mut()
        .as_reader()
        .read_to_end(&mut out)
        .map_err(|e| CloudError::Transport(e.to_string()))?;
    Ok(out)
}

impl StorageProvider for WebDavProvider {
    fn kind_tag(&self) -> &'static str {
        "webdav"
    }

    fn caps(&self) -> Caps {
        self.caps
    }

    fn stat(&self, rel: &str) -> Result<Option<RemoteStat>> {
        let rel_norm = normalize_rel(rel)?;
        let url = self.url_of(&rel_norm)?;
        let resp = self.request("HEAD", &url, &[], None)?;
        let status = resp.status().as_u16();
        match status {
            200 => {
                let headers = resp.headers();
                let size = headers
                    .get("content-length")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let etag = headers.get("etag").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
                let modified_ms = headers
                    .get("last-modified")
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_http_date_ms);
                Ok(Some(RemoteStat {
                    size,
                    etag,
                    modified_ms,
                }))
            }
            404 | 409 => Ok(None),
            401 | 403 => Err(CloudError::Auth(format!("WebDAV HEAD：{status}"))),
            // 很多 WebDAV 实现不支持 HEAD（405/501）：退回 PROPFIND Depth:0
            405 | 501 | 400 => {
                let body = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:allprop/></d:propfind>"#;
                let mut resp = self.request(
                    "PROPFIND",
                    &url,
                    &[("Depth", "0"), ("Content-Type", "application/xml; charset=utf-8")],
                    Some(body.as_bytes()),
                )?;
                let st = resp.status().as_u16();
                if st == 404 {
                    return Ok(None);
                }
                if !(200..300).contains(&st) {
                    let b = read_body(&mut resp).unwrap_or_default();
                    return Err(status_err(st, "PROPFIND", &String::from_utf8_lossy(&b)));
                }
                let text = String::from_utf8_lossy(&read_body(&mut resp)?).to_string();
                let mut items = parse_multistatus(&text, &self.base_path);
                // 自身之外的不算；找不到就当作不存在
                let self_rel = rel_norm.clone();
                if let Some(pos) = items.iter().position(|(r, _)| *r == self_rel) {
                    let e = items.remove(pos).1;
                    Ok(Some(RemoteStat {
                        size: e.size,
                        etag: e.etag,
                        modified_ms: e.modified_ms,
                    }))
                } else {
                    Ok(None)
                }
            }
            _ => Err(CloudError::Http {
                status,
                message: "WebDAV HEAD 异常".into(),
            }),
        }
    }

    fn list(&self, prefix: &str, recursive: bool) -> Result<Vec<RemoteEntry>> {
        let prefix = normalize_rel(prefix)?;
        let mut out = Vec::new();
        self.list_into(&prefix, recursive, &mut out)?;
        Ok(out)
    }

    fn get_range(&self, rel: &str, start: u64, end_inclusive: Option<u64>) -> Result<(Vec<u8>, Option<u64>)> {
        let rel_norm = normalize_rel(rel)?;
        let url = self.url_of(&rel_norm)?;
        let mut headers: Vec<(&str, &str)> = Vec::new();
        let range_val;
        if start > 0 || end_inclusive.is_some() {
            range_val = match end_inclusive {
                Some(end) => format!("bytes={start}-{end}"),
                None => format!("bytes={start}-"),
            };
            headers.push(("Range", range_val.as_str()));
        }
        let mut resp = self.request("GET", &url, &headers, None)?;
        let status = resp.status().as_u16();
        if status == 404 {
            return Err(CloudError::NotFound(rel_norm));
        }
        if status == 416 {
            return Ok((Vec::new(), None));
        }
        if !(status == 200 || status == 206) {
            let b = read_body(&mut resp).unwrap_or_default();
            return Err(status_err(status, "GET", &String::from_utf8_lossy(&b)));
        }
        // Content-Range: bytes 0-9/1234
        let total = resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.rsplit('/').next())
            .and_then(|s| s.trim().parse::<u64>().ok());
        let data = read_body(&mut resp)?;
        Ok((data, total))
    }

    fn put(&self, rel: &str, data: &[u8], cond: WriteCond) -> Result<RemoteStat> {
        let rel_norm = normalize_rel(rel)?;
        if rel_norm.is_empty() {
            return Err(CloudError::InvalidPath("不能写入根目录".into()));
        }
        if let Some((parent, _)) = rel_norm.rsplit_once('/') {
            self.ensure_dir(parent)?;
        }
        let url = self.url_of(&rel_norm)?;
        let mut headers: Vec<(&str, &str)> = vec![("Content-Type", "application/octet-stream")];
        match &cond {
            WriteCond::None => {}
            WriteCond::IfMatch(tag) => headers.push(("If-Match", tag.as_str())),
            WriteCond::IfAbsent => headers.push(("If-None-Match", "*")),
        }
        let mut resp = self.request("PUT", &url, &headers, Some(data))?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let b = read_body(&mut resp).unwrap_or_default();
            return Err(status_err(status, "PUT", &String::from_utf8_lossy(&b)));
        }
        let etag = resp.headers().get("etag").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
        // 服务器若不返回 ETag 头，回读一次 stat 拿
        if etag.is_some() {
            Ok(RemoteStat {
                size: data.len() as u64,
                etag,
                modified_ms: None,
            })
        } else {
            self.stat(&rel_norm)?.ok_or_else(|| CloudError::Provider("PUT 后读不到对象".into()))
        }
    }

    fn delete(&self, rel: &str) -> Result<()> {
        let rel_norm = normalize_rel(rel)?;
        let url = self.url_of(&rel_norm)?;
        let mut resp = self.request("DELETE", &url, &[], None)?;
        let status = resp.status().as_u16();
        if status == 404 || (200..300).contains(&status) {
            return Ok(());
        }
        let b = read_body(&mut resp).unwrap_or_default();
        Err(status_err(status, "DELETE", &String::from_utf8_lossy(&b)))
    }

    fn rename(&self, from: &str, to: &str) -> Result<()> {
        let from = normalize_rel(from)?;
        let to = normalize_rel(to)?;
        if let Some((parent, _)) = to.rsplit_once('/') {
            self.ensure_dir(parent)?;
        }
        let src = self.url_of(&from)?;
        let dst = self.url_of(&to)?;
        let mut resp = self.request("MOVE", &src, &[("Destination", &dst), ("Overwrite", "T")], None)?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(());
        }
        let b = read_body(&mut resp).unwrap_or_default();
        Err(status_err(status, "MOVE", &String::from_utf8_lossy(&b)))
    }

    fn mkdir(&self, rel: &str) -> Result<()> {
        let rel = normalize_rel(rel)?;
        if rel.is_empty() {
            self.ensure_base()
        } else {
            self.ensure_base()?;
            self.ensure_dir(&rel)
        }
    }
}

impl WebDavProvider {
    fn list_into(&self, prefix: &str, recursive: bool, out: &mut Vec<RemoteEntry>) -> Result<()> {
        // 先确保 base 目录存在（首次使用/初始化时）
        if prefix.is_empty() {
            self.ensure_base()?;
        }
        let mut url = self.url_of(prefix)?;
        if !url.ends_with('/') {
            url.push('/');
        }
        let body = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:allprop/></d:propfind>"#;
        let mut resp = self.request(
            "PROPFIND",
            &url,
            &[("Depth", "1"), ("Content-Type", "application/xml; charset=utf-8")],
            Some(body.as_bytes()),
        )?;
        let status = resp.status().as_u16();
        if status == 404 {
            return Ok(());
        }
        if !(200..300).contains(&status) {
            let b = read_body(&mut resp).unwrap_or_default();
            return Err(status_err(status, "PROPFIND", &String::from_utf8_lossy(&b)));
        }
        let text = String::from_utf8_lossy(&read_body(&mut resp)?).to_string();
        let items = parse_multistatus(&text, &self.base_path);
        for (rel, entry) in items {
            if rel.is_empty() || rel == prefix {
                continue; // 自身
            }
            let is_child = if prefix.is_empty() {
                !rel.contains('/')
            } else {
                rel.strip_prefix(&format!("{prefix}/")).is_some_and(|r| !r.contains('/'))
            };
            if !is_child {
                continue;
            }
            let is_dir = entry.is_dir;
            out.push(entry);
            if recursive && is_dir {
                self.list_into(&rel, true, out)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoding_roundtrip_for_cjk() {
        let s = "工作/周报 2026.md";
        let enc = percent_encode_seg(s);
        assert!(!enc.contains('/'));
        assert_eq!(percent_decode(&enc), s);
    }

    #[test]
    fn parse_multistatus_handles_namespaced_xml() {
        let xml = r#"<?xml version="1.0"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>/share/Notes/Markd/users/u_1/notes/</D:href>
    <D:propstat><D:prop>
      <D:resourcetype><D:collection/></D:resourcetype>
    </D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat>
  </D:response>
  <D:response>
    <D:href>/share/Notes/Markd/users/u_1/notes/%E5%91%A8%E6%8A%A5.md</D:href>
    <D:propstat><D:prop>
      <D:getcontentlength>123</D:getcontentlength>
      <D:getetag>"abc-1"</D:getetag>
      <D:getlastmodified>Thu, 31 Dec 2026 06:05:00 GMT</D:getlastmodified>
    </D:prop></D:propstat>
  </D:response>
  <D:response>
    <D:href>/other/place/x.md</D:href>
  </D:response>
</D:multistatus>"#;
        let items = parse_multistatus(xml, "/share/Notes/Markd/users/u_1");
        assert_eq!(items.len(), 2, "{items:?}");
        assert_eq!(items[0].0, "notes");
        assert!(items[0].1.is_dir);
        assert_eq!(items[1].0, "notes/周报.md");
        assert_eq!(items[1].1.size, 123);
        assert_eq!(items[1].1.etag.as_deref(), Some("\"abc-1\""));
        assert!(items[1].1.modified_ms.is_some());
    }

    #[test]
    fn rel_from_path_filters_outside_base() {
        assert_eq!(
            rel_from_path("/share/Notes/Markd/users/u_1/notes/a.md", "/share/Notes/Markd/users/u_1"),
            Some("notes/a.md".into())
        );
        assert_eq!(
            rel_from_path("/share/Notes/Markd/users/u_1", "/share/Notes/Markd/users/u_1"),
            Some("".into())
        );
        assert_eq!(
            rel_from_path("/share/Notes/Markd/users/u_10/notes/a.md", "/share/Notes/Markd/users/u_1"),
            None
        );
    }
}
