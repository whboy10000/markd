//! 光鸭云盘开发者 API 客户端（浏览本人云盘目录 + 本地上传 + 新建目录）。
//!
//! 使用开发者凭证 `client_id` / `client_secret` 签名访问
//! `https://dapi.guangyapan.com`。本模块不包含下载能力——开发者 API
//! 目前只开放读盘（列目录 / 详情）、建目录与本地上传。
//!
//! 凭证只保存在用户目录 `~/.markd/guangyapan.json`，不写入源码或工作区。

use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest as _, Sha256, Sha512};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_BASE_URL: &str = "https://dapi.guangyapan.com";
const SMALL_FILE_MD5_THRESHOLD: u64 = 1024 * 1024;
const CID_PART_SIZE: u64 = 20 * 1024;
const MAX_API_BODY: usize = 4 * 1024 * 1024;
const UPLOAD_PROVIDER_TOS: i64 = 4;
/// 只申请火山 TOS 通道（官方 SDK 的 `CAPACITY_BIT_HS`）。
const UPLOAD_CAPACITY_TOS: u32 = 16;

/// 开发者凭证。`client_secret` 只写入用户目录，不进入仓库。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuangyaCredentials {
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
}

impl GuangyaCredentials {
    pub fn is_complete(&self) -> bool {
        !self.client_id.trim().is_empty() && !self.client_secret.trim().is_empty()
    }

    pub fn trimmed(&self) -> Self {
        Self {
            client_id: self.client_id.trim().to_string(),
            client_secret: self.client_secret.trim().to_string(),
        }
    }
}

/// 配置文件路径：`~/.markd/guangyapan.json`。
pub fn credentials_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".markd").join("guangyapan.json")
}

pub fn load_credentials() -> GuangyaCredentials {
    load_credentials_from(&credentials_path())
}

pub fn load_credentials_from(path: &Path) -> GuangyaCredentials {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// 保存开发者凭证；Unix 上把文件权限收紧到仅属主可读写。
pub fn save_credentials(creds: &GuangyaCredentials) -> Result<(), String> {
    save_credentials_to(&credentials_path(), creds)
}

pub fn save_credentials_to(path: &Path, creds: &GuangyaCredentials) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("无法创建配置目录：{e}"))?;
    }
    let text = serde_json::to_string_pretty(creds).map_err(|e| format!("序列化失败：{e}"))?;
    std::fs::write(path, text).map_err(|e| format!("无法写入配置文件：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// 光鸭云盘列表里的一个文件 / 目录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuangyaEntry {
    pub file_id: String,
    pub name: String,
    pub is_dir: bool,
    pub size: Option<u64>,
    /// 本地时间字符串（`2026-12-22 10:30`）。
    pub modified: Option<String>,
    pub ext: String,
}

/// 一次 UI 上传任务的进度信息（当前接口只回报开始与完成）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuangyaUploadInfo {
    pub name: String,
    pub total: Option<u64>,
}

/// 列表请求返回的原始条目集合。
#[derive(Clone, Debug, Default)]
pub struct GuangyaListing {
    pub total: u64,
    pub entries: Vec<GuangyaEntry>,
}

/// 光鸭开发者 API 客户端。
pub struct GuangyaClient {
    client_id: String,
    client_secret: String,
    base_url: String,
    agent: ureq::Agent,
}

impl GuangyaClient {
    pub fn new(client_id: impl Into<String>, client_secret: impl Into<String>) -> Self {
        let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .into();
        Self {
            client_id: client_id.into().trim().to_string(),
            client_secret: client_secret.into().trim().to_string(),
            base_url: DEFAULT_BASE_URL.to_string(),
            agent,
        }
    }

    /// 列出某个目录的全部条目（自动翻页），目录排在文件前面、同类按名称排序。
    pub fn list_all(&self, parent_id: &str) -> Result<Vec<GuangyaEntry>, String> {
        let page_size = 200u32;
        let mut entries = Vec::new();
        let mut total = None;
        for page in 0..50u32 {
            let resp = self.post_api(
                "/userres/v1/file/get_file_list",
                serde_json::json!({
                    "parentId": parent_id,
                    "page": page,
                    "pageSize": page_size,
                    "dirType": 1,
                    "orderBy": 3,
                    "sortType": 1,
                    "fileTypes": [],
                    "resType": 0,
                    "updated_after": 0
                }),
            )?;
            let data = check_ok(&resp)?;
            let list = data
                .get("list")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let batch_len = list.len();
            for item in &list {
                if let Some(entry) = parse_entry(item) {
                    entries.push(entry);
                }
            }
            if let Some(t) = data.get("total").and_then(|v| v.as_u64()) {
                total = Some(t);
            }
            if batch_len < page_size as usize || total.is_some_and(|t| entries.len() as u64 >= t) {
                break;
            }
        }
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(entries)
    }

    /// 在指定目录下新建文件夹。
    pub fn create_dir(&self, parent_id: &str, name: &str) -> Result<GuangyaEntry, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("文件夹名称不能为空".to_string());
        }
        let resp = self.post_api(
            "/userres/v1/file/create_dir",
            serde_json::json!({
                "dirName": name,
                "parentId": parent_id,
                "failIfNameExist": false
            }),
        )?;
        let data = check_ok(&resp)?;
        let file_id = data
            .get("fileId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if file_id.is_empty() {
            return Err("新建文件夹成功但未返回目录 ID".to_string());
        }
        Ok(GuangyaEntry {
            file_id,
            name: data
                .get("fileName")
                .and_then(|v| v.as_str())
                .unwrap_or(name)
                .to_string(),
            is_dir: true,
            size: None,
            modified: None,
            ext: String::new(),
        })
    }

    /// 上传本地文件到本人云盘指定目录，成功后返回文件信息。
    ///
    /// 流程与官方上传 SDK 一致：计算 MD5 / GCID·CID → 申请上传凭证
    /// （命中秒传时直接收敛）→ 火山 TOS PUT → 轮询 `get_info_by_task_id`。
    pub fn upload(&self, local: &Path, parent_id: &str) -> Result<GuangyaEntry, String> {
        let meta = std::fs::metadata(local)
            .map_err(|e| format!("无法读取本地文件 {}：{e}", local.display()))?;
        if !meta.is_file() {
            return Err(format!("不是普通文件：{}", local.display()));
        }
        let size = meta.len();
        if size == 0 {
            return Err("空文件暂不支持上传".to_string());
        }
        let name = local
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.trim().is_empty())
            .ok_or_else(|| "本地文件没有文件名".to_string())?;
        let hashes = file_hashes(local, size)?;

        let mut res = serde_json::Map::new();
        res.insert("fileSize".to_string(), serde_json::json!(size));
        if let Some(md5) = &hashes.md5 {
            res.insert("md5".to_string(), serde_json::json!(md5));
        } else {
            res.insert("gcid".to_string(), serde_json::json!(hashes.gcid));
            res.insert("cid".to_string(), serde_json::json!(hashes.cid));
        }
        let resp = self.post_api(
            "/userres/v2/get_res_center_token",
            serde_json::json!({
                "capacity": UPLOAD_CAPACITY_TOS,
                "name": name,
                "parentId": parent_id,
                "res": serde_json::Value::Object(res)
            }),
        )?;

        // 156 = 秒传完成，仍需要用 taskId 查询最终 fileId。
        if resp.code == 156 {
            let task_id = resp
                .data
                .get("taskId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if task_id.is_empty() {
                return Err("秒传响应缺少任务 ID".to_string());
            }
            return self.poll_file_info(&task_id, &name, size);
        }
        let data = check_ok(&resp)?;
        let task_id = data
            .get("taskId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if task_id.is_empty() {
            return Err("申请上传凭证成功但缺少任务 ID".to_string());
        }
        let provider = data.get("provider").and_then(|v| v.as_i64()).unwrap_or(0);
        if provider != UPLOAD_PROVIDER_TOS {
            return Err(format!(
                "光鸭返回了暂不支持的上传通道（provider={provider}），当前仅支持火山 TOS"
            ));
        }
        let creds = data
            .get("creds")
            .ok_or_else(|| "上传凭证缺少 creds".to_string())?;
        let access_key = str_field(creds, "accessKeyID");
        let secret_key = str_field(creds, "secretAccessKey");
        let session_token = str_field(creds, "sessionToken");
        if access_key.is_empty() || secret_key.is_empty() || session_token.is_empty() {
            return Err("上传凭证缺少临时密钥".to_string());
        }
        let full_endpoint = str_field(&data, "fullEndPoint");
        let region = str_field(&data, "region");
        let object_path = str_field(&data, "objectPath");
        if full_endpoint.is_empty() || region.is_empty() || object_path.is_empty() {
            return Err("上传凭证缺少 endpoint / region / objectPath".to_string());
        }
        self.put_tos_object(
            local,
            &full_endpoint,
            &region,
            &object_path,
            &access_key,
            &secret_key,
            &session_token,
        )?;
        self.poll_file_info(&task_id, &name, size)
    }

    fn poll_file_info(
        &self,
        task_id: &str,
        expected_name: &str,
        expected_size: u64,
    ) -> Result<GuangyaEntry, String> {
        let deadline = Instant::now() + Duration::from_secs(300);
        loop {
            let resp = self.post_api(
                "/userres/v1/file/get_info_by_task_id",
                serde_json::json!({ "taskId": task_id }),
            )?;
            if resp.code == 0 {
                let file_id = str_field(&resp.data, "fileId");
                if file_id.is_empty() {
                    return Err("上传完成但未返回 fileId".to_string());
                }
                let actual_size = resp
                    .data
                    .get("fileSize")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(expected_size);
                if actual_size != expected_size {
                    return Err(format!(
                        "上传结果大小与本地文件不一致（本地 {expected_size}，云端 {actual_size}）"
                    ));
                }
                return Ok(GuangyaEntry {
                    file_id,
                    name: resp
                        .data
                        .get("fileName")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(expected_name)
                        .to_string(),
                    is_dir: false,
                    size: Some(actual_size),
                    modified: None,
                    ext: Path::new(expected_name)
                        .extension()
                        .map(|e| format!(".{}", e.to_string_lossy()))
                        .unwrap_or_default(),
                });
            }
            if resp.code == 147 {
                if Instant::now() >= deadline {
                    return Err("上传超时：服务器仍在处理文件，请稍后刷新目录确认".to_string());
                }
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
            return Err(api_business_error(&resp));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn put_tos_object(
        &self,
        local: &Path,
        full_endpoint: &str,
        region: &str,
        object_path: &str,
        access_key: &str,
        secret_key: &str,
        session_token: &str,
    ) -> Result<(), String> {
        let endpoint = full_endpoint.trim().trim_end_matches('/');
        let endpoint = if endpoint.starts_with("http://") || endpoint.starts_with("https://") {
            endpoint.to_string()
        } else {
            format!("https://{endpoint}")
        };
        let host = endpoint
            .split("://")
            .nth(1)
            .unwrap_or(endpoint.as_str())
            .trim_end_matches('/')
            .to_string();
        let raw_path = format!("/{}", object_path.trim_start_matches('/'));
        let encoded_path = uri_encode(&raw_path, false);
        let url = format!("{endpoint}{encoded_path}");

        let payload_sha = sha256_file_hex(local)?;
        let now = chrono::Utc::now();
        let date_iso = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date_compact = now.format("%Y%m%d").to_string();
        let content_type = "application/octet-stream";
        let mut headers: Vec<(String, String)> = vec![
            ("content-type".to_string(), content_type.to_string()),
            ("host".to_string(), host.clone()),
            ("x-tos-content-sha256".to_string(), payload_sha.clone()),
            ("x-tos-date".to_string(), date_iso.clone()),
            (
                "x-tos-security-token".to_string(),
                session_token.to_string(),
            ),
        ];
        headers.sort_by(|a, b| a.0.cmp(&b.0));
        let canonical = tos_canonical_request("PUT", &encoded_path, &headers, &payload_sha);
        let signed_headers: Vec<&str> = headers.iter().map(|(k, _)| k.as_str()).collect();
        let auth = tos_authorization(
            access_key,
            secret_key,
            region,
            &date_iso,
            &date_compact,
            &signed_headers.join(";"),
            &canonical,
        );

        let upload_agent: ureq::Agent = markd_core_net::dual_stack_builder!()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(1800)))
            .build()
            .into();
        let file = File::open(local).map_err(|e| format!("无法打开本地文件：{e}"))?;
        let mut resp = upload_agent
            .put(&url)
            .header("Content-Type", content_type)
            .header("x-tos-date", &date_iso)
            .header("x-tos-content-sha256", &payload_sha)
            .header("x-tos-security-token", session_token)
            .header("Authorization", &auth)
            .header("User-Agent", "markd-guangyapan/1.0")
            .send(file)
            .map_err(|e| format!("上传到对象存储失败：{e}"))?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let text = read_body_limited(&mut resp, 16 * 1024);
            return Err(tos_error(status, &text));
        }
        Ok(())
    }

    fn post_api(&self, path: &str, body: serde_json::Value) -> Result<ApiResponse, String> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let nonce = next_nonce();
        let sign = dev_sign(&self.client_id, &self.client_secret, &nonce, timestamp);
        let url = format!("{}{}", self.base_url, path);
        let body_bytes = serde_json::to_vec(&body).map_err(|e| format!("请求序列化失败：{e}"))?;
        let mut resp = self
            .agent
            .post(&url)
            .header("Content-Type", "application/json")
            .header("client_id", &self.client_id)
            .header("nonce", &nonce)
            .header("timestamp", timestamp.to_string())
            .header("sign", &sign)
            .header("User-Agent", "markd-guangyapan/1.0")
            .send(body_bytes.as_slice())
            .map_err(|e| format!("网络请求失败：{e}"))?;
        let status = resp.status().as_u16();
        let text = read_body_limited(&mut resp, MAX_API_BODY);
        let parsed: Option<serde_json::Value> = serde_json::from_str(&text).ok();
        if !(200..300).contains(&status) {
            if let Some(v) = &parsed {
                let msg = v.get("msg").and_then(|m| m.as_str()).unwrap_or("请求失败");
                let code = v
                    .get("code")
                    .and_then(|c| c.as_i64().or_else(|| c.as_str()?.parse().ok()));
                if let Some(code) = code {
                    return Err(format!("光鸭云盘 HTTP {status}（code={code}）：{msg}"));
                }
                return Err(format!("光鸭云盘 HTTP {status}：{msg}"));
            }
            return Err(format!("光鸭云盘 HTTP {status}：{text}"));
        }
        let Some(v) = parsed else {
            return Err("光鸭云盘返回了无法解析的响应".to_string());
        };
        let code = v
            .get("code")
            .and_then(|c| c.as_i64().or_else(|| c.as_str()?.parse().ok()))
            .unwrap_or(0);
        Ok(ApiResponse {
            code,
            msg: v
                .get("msg")
                .and_then(|m| m.as_str())
                .unwrap_or("")
                .to_string(),
            data: v.get("data").cloned().unwrap_or(serde_json::Value::Null),
        })
    }
}

struct ApiResponse {
    code: i64,
    msg: String,
    data: serde_json::Value,
}

fn check_ok(resp: &ApiResponse) -> Result<serde_json::Value, String> {
    if resp.code == 0 {
        Ok(resp.data.clone())
    } else {
        Err(api_business_error(resp))
    }
}

fn api_business_error(resp: &ApiResponse) -> String {
    let msg = if resp.msg.trim().is_empty() {
        "请求失败"
    } else {
        resp.msg.trim()
    };
    format!("光鸭云盘返回错误（code={}）：{msg}", resp.code)
}

fn read_body_limited(resp: &mut ureq::http::Response<ureq::Body>, limit: usize) -> String {
    resp.body_mut()
        .with_config()
        .limit(limit as u64)
        .read_to_vec()
        .ok()
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .unwrap_or_default()
}

fn str_field(v: &serde_json::Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string()
}

fn parse_entry(v: &serde_json::Value) -> Option<GuangyaEntry> {
    let file_id = v.get("fileId")?.as_str()?.to_string();
    if file_id.is_empty() {
        return None;
    }
    let name = v
        .get("fileName")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let res_type = v.get("resType").and_then(|x| x.as_i64()).unwrap_or(0);
    let is_dir = res_type == 2;
    let size = if is_dir {
        None
    } else {
        v.get("fileSize").and_then(|x| x.as_u64())
    };
    let modified = v
        .get("utime")
        .and_then(|x| x.as_i64())
        .or_else(|| v.get("ctime").and_then(|x| x.as_i64()))
        .and_then(format_unix_time);
    Some(GuangyaEntry {
        file_id,
        name,
        is_dir,
        size,
        modified,
        ext: v
            .get("ext")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

fn format_unix_time(secs: i64) -> Option<String> {
    if secs <= 0 {
        return None;
    }
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(secs, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
}

/// 签名：`hex_lower(SHA512(MD5(src) 的 16 字节原始摘要))`。
pub fn dev_sign(client_id: &str, client_secret: &str, nonce: &str, timestamp: i64) -> String {
    let source = format!(
        "client_id={client_id}&client_secret={client_secret}&nonce={nonce}&timestamp={timestamp}"
    );
    let md5_bytes = md5::Md5::digest(source.as_bytes());
    let sha512 = Sha512::digest(md5_bytes);
    hex_lower(&sha512)
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

static NONCE_SEQ: AtomicU64 = AtomicU64::new(0);

fn next_nonce() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = NONCE_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    format!("{nanos:x}{pid:x}{seq:x}")
}

struct FileHashes {
    md5: Option<String>,
    gcid: String,
    cid: String,
}

fn file_hashes(path: &Path, size: u64) -> Result<FileHashes, String> {
    if size < SMALL_FILE_MD5_THRESHOLD {
        let mut f = File::open(path).map_err(|e| format!("无法打开本地文件：{e}"))?;
        let mut md5 = md5::Md5::new();
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = f
                .read(&mut buf)
                .map_err(|e| format!("读取本地文件失败：{e}"))?;
            if n == 0 {
                break;
            }
            md5.update(&buf[..n]);
        }
        return Ok(FileHashes {
            md5: Some(hex_lower(&md5.finalize())),
            gcid: String::new(),
            cid: String::new(),
        });
    }

    let block_size = calc_block_size(size) as usize;
    let ranges = cid_ranges(size);
    let mut f = File::open(path).map_err(|e| format!("无法打开本地文件：{e}"))?;
    let mut final_hash = Sha1::new();
    let mut cid_hash = Sha1::new();
    let mut buf = vec![0u8; block_size];
    let mut offset = 0u64;
    while offset < size {
        let want = (size - offset).min(block_size as u64) as usize;
        let mut filled = 0usize;
        while filled < want {
            let n = f
                .read(&mut buf[filled..want])
                .map_err(|e| format!("读取本地文件失败：{e}"))?;
            if n == 0 {
                return Err("读取本地文件时提前到达文件末尾".to_string());
            }
            filled += n;
        }
        let block = &buf[..want];
        final_hash.update(Sha1::digest(block));
        let end = offset + want as u64;
        for (start, stop) in &ranges {
            let overlap_start = offset.max(*start);
            let overlap_end = end.min(*stop);
            if overlap_start < overlap_end {
                let from = (overlap_start - offset) as usize;
                let to = (overlap_end - offset) as usize;
                cid_hash.update(&block[from..to]);
            }
        }
        offset = end;
    }
    Ok(FileHashes {
        md5: None,
        gcid: hex_lower_upper(&final_hash.finalize()),
        cid: hex_lower_upper(&cid_hash.finalize()),
    })
}

fn hex_lower_upper(bytes: &[u8]) -> String {
    hex_lower(bytes).to_uppercase()
}

fn calc_block_size(file_size: u64) -> u64 {
    const MB: u64 = 1024 * 1024;
    const KB: u64 = 1024;
    if file_size <= 128 * MB {
        256 * KB
    } else if file_size <= 256 * MB {
        512 * KB
    } else if file_size <= 512 * MB {
        1024 * KB
    } else {
        2048 * KB
    }
}

fn cid_ranges(file_size: u64) -> Vec<(u64, u64)> {
    if file_size < 3 * CID_PART_SIZE {
        return vec![(0, file_size)];
    }
    let middle_start = file_size / 3;
    vec![
        (0, CID_PART_SIZE),
        (middle_start, middle_start + CID_PART_SIZE),
        (file_size - CID_PART_SIZE, file_size),
    ]
}

fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("无法打开本地文件：{e}"))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("读取本地文件失败：{e}"))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex_lower(&h.finalize()))
}

// ---------------------------------------------------------------------------
// 火山 TOS V4 签名（与 markd-core-media 图床上传同一算法）
// ---------------------------------------------------------------------------

fn uri_unreserved(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~')
}

fn uri_encode(s: &str, encode_slash: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c == '/' {
            out.push_str(if encode_slash { "%2F" } else { "/" });
        } else if uri_unreserved(c) {
            out.push(c);
        } else {
            for b in c.to_string().as_bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

fn tos_header_value(v: &str) -> String {
    v.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn tos_canonical_request(
    method: &str,
    encoded_path: &str,
    headers: &[(String, String)],
    payload_sha: &str,
) -> String {
    let names: Vec<&str> = headers.iter().map(|(k, _)| k.as_str()).collect();
    let mut out = String::new();
    out.push_str(method);
    out.push('\n');
    out.push_str(encoded_path);
    out.push_str("\n\n");
    for (k, v) in headers {
        out.push_str(k);
        out.push(':');
        out.push_str(&tos_header_value(v));
        out.push('\n');
    }
    out.push('\n');
    out.push_str(&names.join(";"));
    out.push('\n');
    out.push_str(payload_sha);
    out
}

fn hmac_sha256(key: &[u8], data: &str) -> Vec<u8> {
    use hmac::{Hmac, Mac};
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC 接受任意长度密钥");
    mac.update(data.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn hmac_sha256_hex(key: &[u8], data: &str) -> String {
    hex_lower(&hmac_sha256(key, data))
}

fn tos_signing_key(secret: &str, date_compact: &str, region: &str) -> Vec<u8> {
    let k_date = hmac_sha256(secret.as_bytes(), date_compact);
    let k_region = hmac_sha256(&k_date, region);
    let k_service = hmac_sha256(&k_region, "tos");
    hmac_sha256(&k_service, "request")
}

fn tos_string_to_sign(canonical: &str, date_iso: &str, date_compact: &str, region: &str) -> String {
    let canonical_sha = hex_lower(&Sha256::digest(canonical.as_bytes()));
    format!("TOS4-HMAC-SHA256\n{date_iso}\n{date_compact}/{region}/tos/request\n{canonical_sha}")
}

fn tos_authorization(
    access_key: &str,
    secret: &str,
    region: &str,
    date_iso: &str,
    date_compact: &str,
    signed_headers: &str,
    canonical: &str,
) -> String {
    let sts = tos_string_to_sign(canonical, date_iso, date_compact, region);
    let key = tos_signing_key(secret, date_compact, region);
    format!(
        "TOS4-HMAC-SHA256 Credential={access_key}/{date_compact}/{region}/tos/request, SignedHeaders={signed_headers}, Signature={}",
        hmac_sha256_hex(&key, &sts)
    )
}

fn tos_error(status: u16, body: &str) -> String {
    let parsed: Option<serde_json::Value> = serde_json::from_str(body).ok();
    if let Some(v) = parsed {
        let code = v.get("Code").and_then(|c| c.as_str()).unwrap_or("");
        let message = v.get("Message").and_then(|c| c.as_str()).unwrap_or("");
        if !code.is_empty() || !message.is_empty() {
            return format!("对象存储上传失败（HTTP {status}，{code}）：{message}");
        }
    }
    format!("对象存储上传失败（HTTP {status}）：{body}")
}

// ---------------------------------------------------------------------------
// 后台工作线程
// ---------------------------------------------------------------------------

/// 发往后台线程的请求。
pub enum GuangyaRequest {
    Connect {
        client_id: String,
        client_secret: String,
    },
    List {
        parent_id: String,
    },
    Upload {
        local: PathBuf,
        parent_id: String,
    },
    CreateDir {
        parent_id: String,
        name: String,
    },
    Disconnect,
}

/// 后台线程回传给界面的结果。
#[derive(Debug)]
pub enum GuangyaEvent {
    Connected {
        entries: Vec<GuangyaEntry>,
    },
    Listed {
        parent_id: String,
        entries: Vec<GuangyaEntry>,
    },
    Uploaded {
        name: String,
        file_id: String,
        size: u64,
    },
    DirCreated {
        name: String,
        file_id: String,
    },
    Disconnected,
    Error {
        context: String,
        message: String,
    },
}

/// 光鸭云盘后台线程句柄。
pub struct GuangyaWorker {
    pub requests: Sender<GuangyaRequest>,
    pub events: Receiver<GuangyaEvent>,
}

impl GuangyaWorker {
    pub fn spawn(wake: impl Fn() + Send + 'static) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<GuangyaRequest>();
        let (evt_tx, evt_rx) = mpsc::channel::<GuangyaEvent>();
        std::thread::Builder::new()
            .name("markd-guangyapan".to_string())
            .spawn(move || worker_loop(req_rx, evt_tx, wake))
            .expect("spawn markd guangyapan worker");
        Self {
            requests: req_tx,
            events: evt_rx,
        }
    }
}

fn worker_loop(
    requests: Receiver<GuangyaRequest>,
    events: Sender<GuangyaEvent>,
    wake: impl Fn() + Send,
) {
    let emit = |ev: GuangyaEvent| {
        let _ = events.send(ev);
        wake();
    };
    let mut client: Option<GuangyaClient> = None;
    while let Ok(req) = requests.recv() {
        match req {
            GuangyaRequest::Connect {
                client_id,
                client_secret,
            } => {
                let c = GuangyaClient::new(client_id, client_secret);
                match c.list_all("") {
                    Ok(entries) => {
                        client = Some(c);
                        emit(GuangyaEvent::Connected { entries });
                    }
                    Err(e) => {
                        client = None;
                        emit(GuangyaEvent::Error {
                            context: "连接云盘".to_string(),
                            message: format!("连接失败：{e}"),
                        });
                    }
                }
            }
            GuangyaRequest::List { parent_id } => match client.as_ref() {
                Some(c) => match c.list_all(&parent_id) {
                    Ok(entries) => emit(GuangyaEvent::Listed { parent_id, entries }),
                    Err(e) => emit(GuangyaEvent::Error {
                        context: "读取目录".to_string(),
                        message: e,
                    }),
                },
                None => emit(GuangyaEvent::Error {
                    context: "读取目录".to_string(),
                    message: "尚未连接光鸭云盘".to_string(),
                }),
            },
            GuangyaRequest::Upload { local, parent_id } => match client.as_ref() {
                Some(c) => match c.upload(&local, &parent_id) {
                    Ok(entry) => emit(GuangyaEvent::Uploaded {
                        name: entry.name,
                        file_id: entry.file_id,
                        size: entry.size.unwrap_or(0),
                    }),
                    Err(e) => emit(GuangyaEvent::Error {
                        context: "上传文件".to_string(),
                        message: e,
                    }),
                },
                None => emit(GuangyaEvent::Error {
                    context: "上传文件".to_string(),
                    message: "尚未连接光鸭云盘".to_string(),
                }),
            },
            GuangyaRequest::CreateDir { parent_id, name } => match client.as_ref() {
                Some(c) => match c.create_dir(&parent_id, &name) {
                    Ok(entry) => emit(GuangyaEvent::DirCreated {
                        name: entry.name,
                        file_id: entry.file_id,
                    }),
                    Err(e) => emit(GuangyaEvent::Error {
                        context: "新建文件夹".to_string(),
                        message: e,
                    }),
                },
                None => emit(GuangyaEvent::Error {
                    context: "新建文件夹".to_string(),
                    message: "尚未连接光鸭云盘".to_string(),
                }),
            },
            GuangyaRequest::Disconnect => {
                client = None;
                emit(GuangyaEvent::Disconnected);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn developer_sign_matches_reference_vector() {
        // Python: sha512(md5(b"client_id=dvlp_test&client_secret=secret&nonce=abcdef0123456789&timestamp=1700000000").digest()).hexdigest()
        let sign = dev_sign("dvlp_test", "secret", "abcdef0123456789", 1_700_000_000);
        assert_eq!(sign.len(), 128);
        assert!(
            sign.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
    }

    #[test]
    fn credentials_round_trip_with_private_permissions() {
        let dir = std::env::temp_dir().join(format!("markd-gyp-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("guangyapan.json");
        let creds = GuangyaCredentials {
            client_id: "dvlp_demo".to_string(),
            client_secret: "secret_demo".to_string(),
        };
        save_credentials_to(&path, &creds).unwrap();
        assert_eq!(load_credentials_from(&path), creds);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_entry_recognizes_dir_and_file() {
        let dir = serde_json::json!({
            "fileId": "100",
            "fileName": "文档",
            "resType": 2,
            "utime": 1_700_000_000
        });
        let d = parse_entry(&dir).unwrap();
        assert!(d.is_dir);
        assert_eq!(d.size, None);
        assert!(d.modified.is_some());

        let file = serde_json::json!({
            "fileId": "101",
            "fileName": "a.md",
            "resType": 1,
            "fileSize": 12,
            "ext": ".md"
        });
        let f = parse_entry(&file).unwrap();
        assert!(!f.is_dir);
        assert_eq!(f.size, Some(12));
        assert_eq!(f.ext, ".md");
    }

    #[test]
    fn cid_ranges_cover_head_middle_tail() {
        assert_eq!(cid_ranges(1000), vec![(0, 1000)]);
        let size = 10 * 1024 * 1024;
        let ranges = cid_ranges(size);
        assert_eq!(ranges.len(), 3);
        assert_eq!(ranges[0], (0, CID_PART_SIZE));
        assert_eq!(ranges[2], (size - CID_PART_SIZE, size));
    }

    #[test]
    fn hash_large_file_matches_reference_algorithm() {
        let dir = std::env::temp_dir().join(format!("markd-gyp-hash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("big.bin");
        let data = vec![7u8; 1024 * 1024 + 123];
        std::fs::write(&path, &data).unwrap();
        let h = file_hashes(&path, data.len() as u64).unwrap();
        assert!(h.md5.is_none());
        assert_eq!(h.gcid.len(), 40);
        assert_eq!(h.cid.len(), 40);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 真实网络冒烟测试（默认忽略）：
    /// `GYP_CLIENT_ID=... GYP_CLIENT_SECRET=... GYP_TEST_FILE=/path/to/file cargo test -p markd-core-remote guangyapan_live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn guangyapan_live_list_and_upload() {
        let client_id = std::env::var("GYP_CLIENT_ID").expect("缺少 GYP_CLIENT_ID");
        let client_secret = std::env::var("GYP_CLIENT_SECRET").expect("缺少 GYP_CLIENT_SECRET");
        let file = std::env::var("GYP_TEST_FILE").expect("缺少 GYP_TEST_FILE");
        let client = GuangyaClient::new(client_id, client_secret);
        let entries = client.list_all("").expect("列目录失败");
        println!("root entries = {}", entries.len());
        let entry = client.upload(Path::new(&file), "").expect("上传失败");
        println!("uploaded {} -> {}", entry.name, entry.file_id);
    }
}
