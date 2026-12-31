//! 官方云盘连接与同步探针：连通 → 鉴权/云目录 → 配额 → 列目录 → 上传测试文档 →
//! 读回校验 → 删除清理。用于设置页「测试连接与同步」，不会留下测试文件。

use std::time::Instant;

use crate::backend::UploadRequest;
use crate::client::CloudClient;
use crate::provider::{Caps, ProbeReport, ProbeStep};

/// 对官方云盘执行一次非破坏性的连通性与数据同步测试。
///
/// 探针会在用户云目录根上传一个临时 Markdown 文件、读回校验后立即删除；
/// 任一步骤失败都会如实记录在 [`ProbeReport`] 中。
pub fn probe_official(client: &CloudClient, device_id: &str) -> ProbeReport {
    let mut report = ProbeReport {
        steps: Vec::new(),
        caps: Caps {
            range_read: true,
            conditional_write: true,
            server_move: true,
            presign: true,
            cdn: true,
            listing_etag: true,
            zstd: true,
        },
        rtt_ms: None,
        throughput_bps: None,
    };
    let mut step = |name: &str, ok: bool, detail: String| {
        report.steps.push(ProbeStep {
            name: name.to_string(),
            ok,
            detail,
        });
    };

    // 1) 连通性
    let t0 = Instant::now();
    match client.ping() {
        Ok(_) => step(
            "连接云盘服务器",
            true,
            format!("服务可达，握手 {} ms", t0.elapsed().as_millis().max(1)),
        ),
        Err(e) => {
            step("连接云盘服务器", false, e.to_string());
            return report;
        }
    }

    // 2) 鉴权 + 用户云目录
    match client.get_workspace() {
        Ok(Some(info)) => step(
            "读取用户云目录",
            true,
            format!("已登录且云目录已就绪（layout {}）", info.layout),
        ),
        Ok(None) => {
            step(
                "读取用户云目录",
                false,
                "登录正常，但尚未初始化用户云目录，请先在云盘页完成初始化".to_string(),
            );
            return report;
        }
        Err(e) => {
            step("读取用户云目录", false, e.to_string());
            return report;
        }
    }

    // 3) 配额（同时验证账号权益/云空间接口可达）
    match client.usage() {
        Ok(q) => {
            if q.quota_bytes.is_some_and(|limit| limit > 0 && q.bytes_used >= limit) {
                step(
                    "检查云空间配额",
                    false,
                    "云空间已用尽，暂时无法上传新文档".to_string(),
                );
                return report;
            }
            let desc = match q.quota_bytes {
                Some(limit) if limit > 0 => format!(
                    "已用 {} / {}，共 {} 个文件",
                    human_bytes(q.bytes_used),
                    human_bytes(limit),
                    q.file_count
                ),
                _ => format!("已用 {}，共 {} 个文件", human_bytes(q.bytes_used), q.file_count),
            };
            step("检查云空间配额", true, desc);
        }
        Err(e) => {
            step("检查云空间配额", false, e.to_string());
        }
    }

    // 4) 列目录
    match client.list_files("", false) {
        Ok(files) => step(
            "列出云端文件",
            true,
            format!("根目录 {} 项", files.iter().filter(|f| !f.deleted).count()),
        ),
        Err(e) => {
            step("列出云端文件", false, e.to_string());
            return report;
        }
    }

    // 5) 上传测试文档（真实走一遍同步写入链路）
    let short = uuid::Uuid::new_v4().simple().to_string();
    let probe_name = format!(".markd-sync-probe-{}.md", &short[..8]);
    let payload = "# Markd 云盘同步测试\n\n这是一份由 Markd 自动写入并立即删除的测试文档。\n".as_bytes().to_vec();
    let tw = Instant::now();
    let uploaded = match client.upload(&UploadRequest::new_file(
        "",
        &probe_name,
        payload.clone(),
        device_id,
    )) {
        Ok(out) if out.meta.file_id.is_empty() => {
            step(
                "上传测试文档",
                false,
                "服务端未返回文件 ID".to_string(),
            );
            return report;
        }
        Ok(out) => {
            step(
                "上传测试文档",
                true,
                format!(
                    "已写入云端（rev {}，{} 字节，{} ms）",
                    out.meta.rev,
                    payload.len(),
                    tw.elapsed().as_millis().max(1)
                ),
            );
            Some(out.meta.file_id)
        }
        Err(e) => {
            step("上传测试文档", false, e.to_string());
            None
        }
    };
    let Some(file_id) = uploaded else {
        return report;
    };

    // 6) 读回并校验（验证云端数据可被重新拉取）
    let tr = Instant::now();
    match client.read_range(&file_id, 0, None) {
        Ok((data, _total)) if data == payload => {
            let read_us = tr.elapsed().as_micros().max(1) as u64;
            step(
                "读回并校验数据",
                true,
                format!(
                    "{} 字节完全一致，用时 {:.1} ms",
                    data.len(),
                    read_us as f64 / 1000.0
                ),
            );
            report.rtt_ms = Some(t0.elapsed().as_millis().max(1) as u64);
            report.throughput_bps = Some(payload.len() as u64 * 1_000_000 / read_us);
        }
        Ok((data, _)) => step(
            "读回并校验数据",
            false,
            format!("内容不一致（期望 {} 字节，实际 {} 字节）", payload.len(), data.len()),
        ),
        Err(e) => step("读回并校验数据", false, e.to_string()),
    }

    // 7) 清理测试文档，确保云端恢复原状
    match client.delete_file(&file_id) {
        Ok(()) => {
            let removed = match client.stat_file(&file_id) {
                Ok(None) => true,
                Ok(Some(meta)) => meta.deleted,
                Err(_) => true,
            };
            if removed {
                step("清理测试文档", true, "已删除测试文件，云端恢复原状".to_string());
            } else {
                step(
                    "清理测试文档",
                    false,
                    format!("删除后文件仍然存在，可手动删除 {probe_name}"),
                );
            }
        }
        Err(e) => step(
            "清理测试文档",
            false,
            format!("{e}（测试文件 {probe_name} 可能残留，可手动删除）"),
        ),
    }

    report
}

fn human_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.1} MB", b / KB / KB)
    } else {
        format!("{:.2} GB", b / KB / KB / KB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::StaticToken;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    fn spawn_mock_cloud() -> (String, Arc<AtomicBool>, Arc<std::sync::atomic::AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let deleted = Arc::new(AtomicBool::new(false));
        let uploads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let deleted_bg = deleted.clone();
        let uploads_bg = uploads.clone();
        let stored: Arc<std::sync::Mutex<Vec<u8>>> = Arc::new(std::sync::Mutex::new(Vec::new()));
        let stored_bg = stored.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                // 读到请求头结束
                loop {
                    let n = stream.read(&mut tmp).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let head = String::from_utf8_lossy(&buf).to_string();
                let first = head.lines().next().unwrap_or("").to_string();
                let mut parts = first.split_whitespace();
                let method = parts.next().unwrap_or("");
                let target = parts.next().unwrap_or("");
                let path = target.split('?').next().unwrap_or("");
                // 读取请求体（Content-Length）
                let cl = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        if k.eq_ignore_ascii_case("content-length") {
                            v.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                let header_end = buf
                    .windows(4)
                    .position(|w| w == b"\r\n\r\n")
                    .map(|p| p + 4)
                    .unwrap_or(buf.len());
                let mut body = buf[header_end..].to_vec();
                while body.len() < cl {
                    let n = stream.read(&mut tmp).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    body.extend_from_slice(&tmp[..n]);
                }
                let (status, content_type, payload): (u16, &str, Vec<u8>) = match (method, path) {
                    ("GET", "/api/v1/cloud/ping") => {
                        (200, "application/json", br#"{"server_time_ms":123}"#.to_vec())
                    }
                    ("GET", "/api/v1/cloud/workspace") => (
                        200,
                        "application/json",
                        br#"{"workspace_id":"ws1","account_id":"u1","device_name":"dev","created_at_ms":1,"layout":1}"#.to_vec(),
                    ),
                    ("GET", "/api/v1/cloud/usage") => (
                        200,
                        "application/json",
                        br#"{"bytes_used":10,"file_count":1,"quota_bytes":1024000}"#.to_vec(),
                    ),
                    ("GET", "/api/v1/cloud/files") => {
                        if path == "/api/v1/cloud/files" && method == "GET" && target.contains("recursive=0") {
                            (200, "application/json", br#"{"files":[]}"#.to_vec())
                        } else {
                            let fid = path.trim_start_matches("/api/v1/cloud/files/");
                            if deleted_bg.load(Ordering::SeqCst) {
                                (404, "application/json", br#"{"error":{"code":"not_found","message":"gone"}}"#.to_vec())
                            } else {
                                let body_s = format!(
                                    r#"{{"file_id":"{}","parent":"","name":".probe.md","size":1,"rev":1}}"#,
                                    fid
                                );
                                (200, "application/json", body_s.into_bytes())
                            }
                        }
                    }
                    ("PUT", p) if p.starts_with("/api/v1/cloud/files/") => {
                        uploads_bg.fetch_add(1, Ordering::SeqCst);
                        *stored_bg.lock().unwrap() = body.clone();
                        let body_s = format!(
                            r#"{{"file_id":"f-probe","parent":"","name":".markd-sync-probe.md","size":{},"hash":"h","rev":1,"deleted":false,"kind":"file","deduplicated":false}}"#,
                            body.len()
                        );
                        (200, "application/json", body_s.into_bytes())
                    }
                    ("GET", p) if p.ends_with("/content") => {
                        (200, "text/markdown", stored_bg.lock().unwrap().clone())
                    }
                    ("DELETE", p) if p.starts_with("/api/v1/cloud/files/") => {
                        deleted_bg.store(true, Ordering::SeqCst);
                        (200, "application/json", b"{}".to_vec())
                    }
                    _ => (404, "application/json", br#"{"error":{"code":"not_found","message":"no route"}}"#.to_vec()),
                };
                let reason = match status {
                    200 => "OK",
                    404 => "Not Found",
                    _ => "Error",
                };
                let resp = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    status,
                    reason,
                    content_type,
                    payload.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.write_all(&payload);
                let _ = stream.flush();
            }
        });
        (format!("http://{}", addr), deleted, uploads)
    }

    #[test]
    fn probe_official_upload_read_and_cleanup() {
        let (base, deleted, uploads) = spawn_mock_cloud();
        let client = CloudClient::new(&base, Arc::new(StaticToken("tok".into())), "dev");
        let report = probe_official(&client, "dev");
        let failed: Vec<_> = report.steps.iter().filter(|s| !s.ok).collect();
        assert!(failed.is_empty(), "unexpected failures: {:?}", failed);
        assert_eq!(uploads.load(Ordering::SeqCst), 1, "should upload exactly one probe file");
        assert!(deleted.load(Ordering::SeqCst), "probe file should be deleted");
        assert!(report.all_ok());
        assert!(report.rtt_ms.is_some());
        assert!(report.steps.iter().any(|s| s.name == "读回并校验数据"));
        assert!(report.steps.iter().any(|s| s.name == "清理测试文档"));
    }
}
