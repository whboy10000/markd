//! S3 兼容对象存储提供方（阿里 OSS / 火山 TOS / 腾讯 COS / MinIO / Cloudflare R2…）。
//!
//! 用 S3 协议 + SigV4 签名（HMAC-SHA256 链），最小依赖：`ureq` 长驻连接 + `hmac`/`sha2`。
//! 默认 path-style 寻址（`{endpoint}/{bucket}/{key}`），MinIO 与自建 Ceph 都适用；
//! 对象存储的「目录」用 `key/` 结尾的零字节对象或按前缀推导。

use std::time::Duration;

use hmac::{Hmac, Mac};
use sha2::Sha256;

use super::webdav::{elements, percent_encode_seg};
use super::{Caps, RemoteEntry, RemoteStat, StorageProvider, WriteCond, parse_http_date_ms};
use crate::error::{CloudError, Result};
use crate::model::normalize_rel;
use crate::paths::sha256_hex;

type HmacSha256 = Hmac<Sha256>;
type Agent = ureq::Agent;

const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

#[derive(Clone)]
pub struct S3Provider {
    agent: Agent,
    endpoint: String,
    bucket: String,
    region: String,
    access_key_id: String,
    secret_access_key: String,
    path_style: bool,
    /// 用户云目录对应的 key 前缀（无首尾 `/`），如 `Markd/users/u_1`。
    base_prefix: String,
    caps: Caps,
}

impl std::fmt::Debug for S3Provider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3Provider")
            .field("endpoint", &self.endpoint)
            .field("bucket", &self.bucket)
            .field("region", &self.region)
            .field("base_prefix", &self.base_prefix)
            .finish()
    }
}

impl S3Provider {
    pub fn new(
        endpoint: &str,
        bucket: &str,
        region: &str,
        path_style: bool,
        access_key_id: &str,
        secret_access_key: &str,
        base_prefix: &str,
    ) -> Result<Self> {
        let agent: Agent = markd_core_net::dual_stack_builder!()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(60)))
            .max_idle_connections_per_host(4)
            .build()
            .into();
        let endpoint = endpoint.trim().trim_end_matches('/').to_string();
        if endpoint.is_empty() {
            return Err(CloudError::Config("S3 endpoint 不能为空".into()));
        }
        if !endpoint.starts_with("http://") && !endpoint.starts_with("https://") {
            return Err(CloudError::Config(
                "S3 endpoint 需要以 http:// 或 https:// 开头".into(),
            ));
        }
        if bucket.trim().is_empty() {
            return Err(CloudError::Config("S3 bucket 不能为空".into()));
        }
        Ok(Self {
            agent,
            endpoint,
            bucket: bucket.trim().to_string(),
            region: if region.trim().is_empty() {
                "us-east-1".to_string()
            } else {
                region.trim().to_string()
            },
            access_key_id: access_key_id.trim().to_string(),
            secret_access_key: secret_access_key.to_string(),
            path_style,
            base_prefix: base_prefix.trim().trim_matches('/').to_string(),
            caps: Caps {
                range_read: true,
                conditional_write: true, // probe 会实测是否真的生效
                server_move: true,       // copy + delete
                presign: false,
                cdn: false,
                listing_etag: true,
                zstd: false,
            },
        })
    }

    /// 相对路径 → 对象 key（含用户云目录前缀）。
    pub fn key_of(&self, rel: &str) -> Result<String> {
        let rel = normalize_rel(rel)?;
        if self.base_prefix.is_empty() {
            Ok(rel)
        } else if rel.is_empty() {
            Ok(format!("{}/", self.base_prefix))
        } else {
            Ok(format!("{}/{}", self.base_prefix, rel))
        }
    }

    fn host_of_endpoint(&self) -> String {
        let rest = self
            .endpoint
            .strip_prefix("https://")
            .or_else(|| self.endpoint.strip_prefix("http://"))
            .unwrap_or(&self.endpoint);
        rest.split('/').next().unwrap_or(rest).to_string()
    }

    fn build_url_and_canonical(&self, key: &str) -> (String, String, String) {
        let host = self.host_of_endpoint();
        let encoded_key = uri_encode_path(key);
        if self.path_style {
            let canonical = if key.is_empty() {
                format!("/{}/", self.bucket)
            } else {
                format!("/{}/{}", self.bucket, encoded_key)
            };
            let url = format!("{}{}", self.endpoint, canonical);
            (url, canonical, host)
        } else {
            let canonical = if key.is_empty() {
                "/".to_string()
            } else {
                format!("/{}", encoded_key)
            };
            let url = format!("{}://{}{}", self.scheme(), self.bucket_host(&host), canonical);
            (url, canonical, self.bucket_host(&host))
        }
    }

    fn scheme(&self) -> &'static str {
        if self.endpoint.starts_with("http://") {
            "http"
        } else {
            "https"
        }
    }

    fn bucket_host(&self, host: &str) -> String {
        format!("{}.{}", self.bucket, host)
    }

    /// 发送已签名的 S3 请求。`extra_headers` 会参与签名（全部小写 key）。
    fn signed(
        &self,
        method: &str,
        key: &str,
        query: &[(String, String)],
        extra_headers: &[(&str, String)],
        body: &[u8],
    ) -> Result<ureq::http::Response<ureq::Body>> {
        use chrono::Utc;
        let now = Utc::now();
        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date_stamp = now.format("%Y%m%d").to_string();
        let payload_hash = if body.is_empty() {
            EMPTY_SHA256.to_string()
        } else {
            sha256_hex(body)
        };

        let (base_url, canonical_uri, host) = self.build_url_and_canonical(key);

        // canonical query：按 key 升序
        let mut q: Vec<(String, String)> = query
            .iter()
            .map(|(k, v)| (uri_encode_component(k), uri_encode_component(v)))
            .collect();
        q.sort();
        let canonical_query = q
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        let full_url = if canonical_query.is_empty() {
            base_url
        } else {
            format!("{base_url}?{canonical_query}")
        };

        // 参与签名的 headers
        let mut hdr_map: Vec<(String, String)> = vec![
            ("host".to_string(), host.clone()),
            ("x-amz-content-sha256".to_string(), payload_hash.clone()),
            ("x-amz-date".to_string(), amz_date.clone()),
        ];
        for (k, v) in extra_headers {
            hdr_map.push((k.to_ascii_lowercase(), v.clone()));
        }
        hdr_map.sort_by(|a, b| a.0.cmp(&b.0));
        hdr_map.dedup_by(|a, b| a.0 == b.0);
        let canonical_headers: String = hdr_map
            .iter()
            .map(|(k, v)| format!("{k}:{}\n", v.trim()))
            .collect();
        let signed_headers = hdr_map
            .iter()
            .map(|(k, _)| k.as_str())
            .collect::<Vec<_>>()
            .join(";");

        let canonical_request = format!(
            "{method}\n{canonical_uri}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
        );
        let scope = format!("{date_stamp}/{}/s3/aws4_request", self.region);
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
            sha256_hex(canonical_request.as_bytes())
        );
        let k_date = hmac_sha256(format!("AWS4{}", self.secret_access_key).as_bytes(), date_stamp.as_bytes());
        let k_region = hmac_sha256(&k_date, self.region.as_bytes());
        let k_service = hmac_sha256(&k_region, b"s3");
        let k_signing = hmac_sha256(&k_service, b"aws4_request");
        let signature = hex(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));
        let authorization = format!(
            "AWS4-HMAC-SHA256 Credential={}/{}, SignedHeaders={}, Signature={}",
            self.access_key_id, scope, signed_headers, signature
        );

        let mut builder = ureq::http::Request::builder().method(method).uri(&full_url);
        for (k, v) in extra_headers {
            builder = builder.header(*k, v.as_str());
        }
        builder = builder
            .header("x-amz-content-sha256", payload_hash.as_str())
            .header("x-amz-date", amz_date.as_str())
            .header("Authorization", authorization.as_str());
        let req = builder
            .body(body.to_vec())
            .map_err(|e| CloudError::Provider(format!("构造 S3 请求失败：{e}")))?;
        self.agent
            .run(req)
            .map_err(|e| CloudError::Transport(format!("S3 {method} 失败：{e}")))
    }

    /// 列出所有对象（自动翻页）。
    fn list_objects(&self, prefix: &str, delimiter: Option<&str>) -> Result<Vec<(String, u64, Option<String>, Option<i64>)>> {
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let mut query: Vec<(String, String)> = vec![
                ("list-type".into(), "2".into()),
                ("prefix".into(), prefix.to_string()),
                ("max-keys".into(), "1000".into()),
            ];
            if let Some(d) = delimiter {
                query.push(("delimiter".into(), d.to_string()));
            }
            if let Some(t) = &token {
                query.push(("continuation-token".into(), t.clone()));
            }
            let mut resp = self.signed("GET", "", &query, &[], &[])?;
            let status = resp.status().as_u16();
            let body = read_body(&mut resp)?;
            if !(200..300).contains(&status) {
                return Err(s3_status_err(status, "ListObjectsV2", &String::from_utf8_lossy(&body)));
            }
            let text = String::from_utf8_lossy(&body).to_string();
            for c in elements(&text, "Contents") {
                let key = elements(c, "Key").into_iter().next().unwrap_or("").to_string();
                let size = elements(c, "Size")
                    .into_iter()
                    .next()
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .unwrap_or(0);
                let etag = elements(c, "ETag").into_iter().next().map(|s| s.trim().to_string());
                let modified = elements(c, "LastModified")
                    .into_iter()
                    .next()
                    .and_then(|s| chrono::DateTime::parse_from_rfc3339(s.trim()).ok())
                    .map(|d| d.timestamp_millis());
                if !key.is_empty() {
                    out.push((key, size, etag, modified));
                }
            }
            let truncated = elements(&text, "IsTruncated")
                .into_iter()
                .next()
                .map(|s| s.trim().eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            if !truncated {
                break;
            }
            token = elements(&text, "NextContinuationToken")
                .into_iter()
                .next()
                .map(|s| s.trim().to_string());
            if token.is_none() {
                break;
            }
        }
        Ok(out)
    }

    fn strip_base(&self, key: &str) -> Option<String> {
        let base = self.base_prefix.trim_matches('/');
        if base.is_empty() {
            return Some(key.trim_start_matches('/').to_string());
        }
        if key == base || key == format!("{base}/") {
            return Some(String::new());
        }
        let p = format!("{base}/");
        key.strip_prefix(&p).map(|s| s.to_string())
    }
}

fn read_body(resp: &mut ureq::http::Response<ureq::Body>) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    resp.body_mut()
        .as_reader()
        .read_to_end(&mut out)
        .map_err(|e| CloudError::Transport(e.to_string()))?;
    Ok(out)
}

fn s3_status_err(status: u16, what: &str, body: &str) -> CloudError {
    // S3 错误体：<Error><Code>NoSuchKey</Code><Message>...</Message></Error>
    let code = elements(body, "Code").into_iter().next().unwrap_or("").trim().to_string();
    let msg = elements(body, "Message").into_iter().next().unwrap_or("").trim().to_string();
    let detail = format!("S3 {what}：{status} {code} {msg}");
    match status {
        401 | 403 => CloudError::Auth(detail),
        404 => CloudError::NotFound(detail),
        412 => CloudError::PreconditionFailed,
        409 if code == "ConditionalRequestConflict" => CloudError::PreconditionFailed,
        _ => CloudError::Http {
            status,
            message: detail,
        },
    }
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC 接受任意长度密钥");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn hex(bytes: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(H[(b >> 4) as usize] as char);
        s.push(H[(b & 0xf) as usize] as char);
    }
    s
}

/// AWS SigV4 的 URI 编码：非 unreserved 字符百分号编码（大写十六进制），`/` 保留。
fn uri_encode_path(path: &str) -> String {
    path.split('/')
        .map(percent_encode_seg)
        .collect::<Vec<_>>()
        .join("/")
}

/// 查询参数编码：`/` 也要编码。
fn uri_encode_component(s: &str) -> String {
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

fn content_type_for(name: &str) -> &'static str {
    let l = name.to_ascii_lowercase();
    if l.ends_with(".md") || l.ends_with(".markdown") {
        "text/markdown; charset=utf-8"
    } else if l.ends_with(".json") {
        "application/json"
    } else if l.ends_with(".txt") {
        "text/plain; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

impl StorageProvider for S3Provider {
    fn kind_tag(&self) -> &'static str {
        "s3"
    }

    fn caps(&self) -> Caps {
        self.caps
    }

    fn stat(&self, rel: &str) -> Result<Option<RemoteStat>> {
        let rel_norm = normalize_rel(rel)?;
        if rel_norm.is_empty() {
            return Ok(Some(RemoteStat::default()));
        }
        let key = self.key_of(&rel_norm)?;
        let mut resp = self.signed("HEAD", &key, &[], &[], &[])?;
        let status = resp.status().as_u16();
        if status == 404 {
            return Ok(None);
        }
        if !(200..300).contains(&status) {
            let body = read_body(&mut resp).unwrap_or_default();
            return Err(s3_status_err(status, "HeadObject", &String::from_utf8_lossy(&body)));
        }
        let h = resp.headers();
        let size = h
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let etag = h.get("etag").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
        let modified_ms = h
            .get("last-modified")
            .and_then(|v| v.to_str().ok())
            .and_then(parse_http_date_ms);
        Ok(Some(RemoteStat {
            size,
            etag,
            modified_ms,
        }))
    }

    fn list(&self, prefix: &str, recursive: bool) -> Result<Vec<RemoteEntry>> {
        let prefix_norm = normalize_rel(prefix)?;
        let key_prefix = if prefix_norm.is_empty() {
            if self.base_prefix.is_empty() {
                String::new()
            } else {
                format!("{}/", self.base_prefix)
            }
        } else {
            format!("{}/", self.key_of(&prefix_norm)?)
        };
        let delimiter = if recursive { None } else { Some("/") };
        // 为了拿 CommonPrefixes（子目录），非递归时单独再取一次原始 XML 不方便；
        // 这里统一用递归列全部对象，再在本地推导直接子项——对象数在个人云盘规模内足够。
        let _ = delimiter;
        let objects = self.list_objects(&key_prefix, None)?;
        let mut out = Vec::new();
        for (key, size, etag, modified_ms) in objects {
            let Some(rel) = self.strip_base(&key) else { continue };
            let rel = rel.trim_end_matches('/').to_string();
            if rel.is_empty() {
                continue;
            }
            let is_dir_marker = key.ends_with('/');
            let depth_ok = if recursive {
                true
            } else if prefix_norm.is_empty() {
                !rel.contains('/') || is_dir_marker
            } else {
                let rest = rel.strip_prefix(&format!("{prefix_norm}/")).unwrap_or("");
                !rest.is_empty() && !rest.contains('/')
            };
            if !depth_ok {
                continue;
            }
            out.push(RemoteEntry {
                rel,
                size: if is_dir_marker { 0 } else { size },
                etag: if is_dir_marker { None } else { etag },
                modified_ms,
                is_dir: is_dir_marker,
            });
        }
        // 由文件路径推导出缺失的目录项（对象存储里目录可能没有显式零字节对象）
        let mut dirs: std::collections::BTreeSet<String> = out
            .iter()
            .filter(|e| e.is_dir)
            .map(|e| e.rel.clone())
            .collect();
        for e in &out {
            if e.is_dir {
                continue;
            }
            let mut cur = e.rel.as_str();
            while let Some((parent, _)) = cur.rsplit_once('/') {
                if parent.is_empty() {
                    break;
                }
                if !dirs.insert(parent.to_string()) {
                    break;
                }
                cur = parent;
            }
        }
        let existing: std::collections::BTreeSet<String> = out.iter().map(|e| e.rel.clone()).collect();
        for d in dirs {
            if existing.contains(&d) {
                continue;
            }
            let direct = if recursive {
                true
            } else if prefix_norm.is_empty() {
                !d.contains('/')
            } else {
                d.strip_prefix(&format!("{prefix_norm}/"))
                    .is_some_and(|r| !r.is_empty() && !r.contains('/'))
            };
            if direct {
                out.push(RemoteEntry {
                    rel: d,
                    size: 0,
                    etag: None,
                    modified_ms: None,
                    is_dir: true,
                });
            }
        }
        out.sort_by(|a, b| a.rel.cmp(&b.rel));
        Ok(out)
    }

    fn get_range(&self, rel: &str, start: u64, end_inclusive: Option<u64>) -> Result<(Vec<u8>, Option<u64>)> {
        let rel_norm = normalize_rel(rel)?;
        let key = self.key_of(&rel_norm)?;
        let mut headers: Vec<(&str, String)> = Vec::new();
        if start > 0 || end_inclusive.is_some() {
            let range = match end_inclusive {
                Some(end) => format!("bytes={start}-{end}"),
                None => format!("bytes={start}-"),
            };
            headers.push(("range", range));
        }
        let mut resp = self.signed("GET", &key, &[], &headers, &[])?;
        let status = resp.status().as_u16();
        if status == 404 {
            return Err(CloudError::NotFound(rel_norm));
        }
        if status == 416 {
            return Ok((Vec::new(), None));
        }
        if !(status == 200 || status == 206) {
            let body = read_body(&mut resp).unwrap_or_default();
            return Err(s3_status_err(status, "GetObject", &String::from_utf8_lossy(&body)));
        }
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
        let key = self.key_of(&rel_norm)?;
        let mut headers: Vec<(&str, String)> = vec![(
            "content-type",
            content_type_for(&rel_norm).to_string(),
        )];
        match &cond {
            WriteCond::None => {}
            WriteCond::IfMatch(tag) => headers.push(("if-match", tag.clone())),
            WriteCond::IfAbsent => headers.push(("if-none-match", "*".to_string())),
        }
        let mut resp = self.signed("PUT", &key, &[], &headers, data)?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let body = read_body(&mut resp).unwrap_or_default();
            return Err(s3_status_err(status, "PutObject", &String::from_utf8_lossy(&body)));
        }
        let etag = resp.headers().get("etag").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
        Ok(RemoteStat {
            size: data.len() as u64,
            etag,
            modified_ms: Some(crate::paths::now_ms()),
        })
    }

    fn delete(&self, rel: &str) -> Result<()> {
        let rel_norm = normalize_rel(rel)?;
        let key = self.key_of(&rel_norm)?;
        let mut resp = self.signed("DELETE", &key, &[], &[], &[])?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) || status == 404 {
            return Ok(());
        }
        let body = read_body(&mut resp).unwrap_or_default();
        Err(s3_status_err(status, "DeleteObject", &String::from_utf8_lossy(&body)))
    }

    fn rename(&self, from: &str, to: &str) -> Result<()> {
        let from_norm = normalize_rel(from)?;
        let to_norm = normalize_rel(to)?;
        let src = self.key_of(&from_norm)?;
        let dst = self.key_of(&to_norm)?;
        // x-amz-copy-source 里的 key 必须做 URL 编码（保留 `/`）
        let copy_source = if self.path_style {
            format!("/{}/{}", self.bucket, uri_encode_path(&src))
        } else {
            format!("/{}", uri_encode_path(&src))
        };
        let headers = vec![
            ("x-amz-copy-source", copy_source),
            ("content-type", content_type_for(&to_norm).to_string()),
        ];
        let mut resp = self.signed("PUT", &dst, &[], &headers, &[])?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let body = read_body(&mut resp).unwrap_or_default();
            return Err(s3_status_err(status, "CopyObject", &String::from_utf8_lossy(&body)));
        }
        self.delete(&from_norm)
    }

    fn mkdir(&self, rel: &str) -> Result<()> {
        let rel_norm = normalize_rel(rel)?;
        if rel_norm.is_empty() {
            return Ok(());
        }
        let key = format!("{}/", self.key_of(&rel_norm)?);
        let headers = vec![("content-type", "application/x-directory".to_string())];
        let mut resp = self.signed("PUT", &key, &[], &headers, &[])?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(());
        }
        let body = read_body(&mut resp).unwrap_or_default();
        Err(s3_status_err(status, "PutObject(dir)", &String::from_utf8_lossy(&body)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_host_and_path_style_urls() {
        let agent: ureq::Agent = markd_core_net::dual_stack_builder!().build().into();
        let virtual_host = S3Provider {
            agent: agent.clone(),
            endpoint: "https://s3.amazonaws.com".into(),
            bucket: "examplebucket".into(),
            region: "us-east-1".into(),
            access_key_id: "AKIAIOSFODNN7EXAMPLE".into(),
            secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
            path_style: false,
            base_prefix: String::new(),
            caps: Caps::default(),
        };
        let (url, canonical_uri, host) = virtual_host.build_url_and_canonical("test.txt");
        assert_eq!(url, "https://examplebucket.s3.amazonaws.com/test.txt");
        assert_eq!(canonical_uri, "/test.txt");
        assert_eq!(host, "examplebucket.s3.amazonaws.com");

        let path_style = S3Provider::new(
            "http://127.0.0.1:9000",
            "markd",
            "us-east-1",
            true,
            "ak",
            "sk",
            "Markd/users/u_1",
        )
        .unwrap();
        let (url, canonical_uri, host) = path_style.build_url_and_canonical("Markd/users/u_1/notes/周报.md");
        assert_eq!(
            url,
            "http://127.0.0.1:9000/markd/Markd/users/u_1/notes/%E5%91%A8%E6%8A%A5.md"
        );
        assert_eq!(canonical_uri, "/markd/Markd/users/u_1/notes/%E5%91%A8%E6%8A%A5.md");
        assert_eq!(host, "127.0.0.1:9000");

        // HMAC-SHA256 派生链是确定性的 64 位十六进制签名
        let k_date = hmac_sha256(b"AWS4secret", b"20261231");
        let k_region = hmac_sha256(&k_date, b"us-east-1");
        let k_service = hmac_sha256(&k_region, b"s3");
        let k_signing = hmac_sha256(&k_service, b"aws4_request");
        let sig = hex(&hmac_sha256(&k_signing, b"string-to-sign"));
        assert_eq!(sig.len(), 64);
        assert!(sig.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn key_prefix_join_and_strip() {
        let p = S3Provider::new("http://127.0.0.1:9000", "markd", "us-east-1", true, "ak", "sk", "Markd/users/u_1")
            .unwrap();
        assert_eq!(p.key_of("notes/周报.md").unwrap(), "Markd/users/u_1/notes/周报.md");
        assert_eq!(p.key_of("").unwrap(), "Markd/users/u_1/");
        assert_eq!(p.strip_base("Markd/users/u_1/notes/a.md").as_deref(), Some("notes/a.md"));
        assert_eq!(p.strip_base("Markd/users/u_10/notes/a.md"), None);
    }

    #[test]
    fn uri_encoding_matches_sigv4_rules() {
        assert_eq!(uri_encode_component("a b/c~d"), "a%20b%2Fc~d");
        assert_eq!(uri_encode_path("notes/周报 a.md"), "notes/%E5%91%A8%E6%8A%A5%20a.md");
    }
}
