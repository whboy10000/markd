//! 本地补全模型（Ollama HTTP 接口）探测与流式生成。
//!
//! 与云端 ACP 通道解耦：只走 `127.0.0.1` 的 Ollama REST API，不走 ACP，
//! 因而不需要启动 CLI 进程或经过智能体协议栈；用于给编辑器提供毫秒级首字续写。

use std::io::{BufRead, BufReader};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::json;

/// Ollama 默认监听地址。
pub const DEFAULT_LOCAL_BASE_URL: &str = "http://127.0.0.1:11434";
/// 默认本地补全模型：1.5B 级，优先保证首字响应速度。
pub const DEFAULT_LOCAL_MODEL: &str = "qwen2.5:1.5b";

/// 设置页引导安装的推荐本地模型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecommendedLocalModel {
    pub id: &'static str,
    pub label: &'static str,
    pub size: &'static str,
}

pub const RECOMMENDED_LOCAL_MODELS: &[RecommendedLocalModel] = &[
    RecommendedLocalModel {
        id: "qwen2.5:0.5b",
        label: "极速瞬时预览，占用最低（质量一般）",
        size: "约 400 MB",
    },
    RecommendedLocalModel {
        id: "qwen2.5:1.5b",
        label: "超快、占用低，适合低配机器（推荐）",
        size: "约 1 GB",
    },
    RecommendedLocalModel {
        id: "qwen2.5:3b",
        label: "中文文章续写，速度与质量较平衡（推荐）",
        size: "约 2 GB",
    },
    RecommendedLocalModel {
        id: "qwen2.5-coder:3b",
        label: "代码、技术文档续写",
        size: "约 2 GB",
    },
    RecommendedLocalModel {
        id: "qwen3:4b",
        label: "中文质量更好，内存占用更高",
        size: "约 2.6 GB",
    },
];

/// Ollama `/api/tags` 返回的本机已安装模型。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalModelInfo {
    pub name: String,
    #[serde(default)]
    pub size: Option<u64>,
}

/// 本地模型流式生成事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalStreamEvent {
    Chunk(String),
    Done,
    Error(String),
}

#[derive(Debug, Deserialize)]
struct TagsResponse {
    #[serde(default)]
    models: Vec<TagModel>,
}

#[derive(Debug, Deserialize)]
struct TagModel {
    #[serde(default)]
    name: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct GenerateLine {
    #[serde(default)]
    response: String,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    error: Option<String>,
}

fn normalize_base(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        DEFAULT_LOCAL_BASE_URL.to_string()
    } else {
        trimmed.to_string()
    }
}

fn local_agent(timeout: Duration) -> ureq::Agent {
    // 本地服务必须绕过系统代理，否则开了 HTTP_PROXY 时 127.0.0.1 会被转给代理。
    markd_core_net::dual_stack_builder!()
        .proxy(None)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build()
        .into()
}

fn describe_transport_error(base: &str, err: impl std::fmt::Display) -> String {
    format!("无法连接本地 Ollama（{base}）：{err}。请确认已安装并启动 Ollama")
}

/// 探测本机 Ollama 是否运行，并返回已安装模型列表。
pub fn probe_ollama(base_url: &str) -> Result<Vec<LocalModelInfo>, String> {
    let base = normalize_base(base_url);
    let url = format!("{base}/api/tags");
    let agent = local_agent(Duration::from_millis(1600));
    let mut resp = agent
        .get(&url)
        .header("User-Agent", "markd-local-completion")
        .call()
        .map_err(|e| describe_transport_error(&base, e))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        let detail = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(format!("Ollama 返回错误：{detail}"));
    }
    let parsed: TagsResponse =
        serde_json::from_str(&text).map_err(|e| format!("无法解析 Ollama 模型列表：{e}"))?;
    let mut models: Vec<LocalModelInfo> = parsed
        .models
        .into_iter()
        .filter_map(|m| {
            let name = if m.name.trim().is_empty() {
                m.model.trim().to_string()
            } else {
                m.name.trim().to_string()
            };
            if name.is_empty() {
                None
            } else {
                Some(LocalModelInfo { name, size: m.size })
            }
        })
        .collect();
    models.sort_by(|a, b| a.name.cmp(&b.name));
    models.dedup_by(|a, b| a.name == b.name);
    Ok(models)
}

fn normalize_model_key(name: &str) -> &str {
    let trimmed = name.trim();
    trimmed.strip_suffix(":latest").unwrap_or(trimmed)
}

/// 判断配置的模型名是否在本机已安装列表里（兼容省略 `:latest` 后缀）。
pub fn model_installed(models: &[LocalModelInfo], wanted: &str) -> bool {
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return false;
    }
    let wanted_key = normalize_model_key(wanted);
    models.iter().any(|m| {
        m.name == wanted
            || m.name.eq_ignore_ascii_case(wanted)
            || normalize_model_key(&m.name) == wanted_key
    })
}

/// 本地模型连通性测试结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalTestReport {
    pub first_chunk_ms: u128,
    pub total_ms: u128,
    pub preview: String,
}

/// 用一次极短的生成请求测试 Ollama 与所选本地模型是否可用。
/// 首次加载模型可能较慢，超时放宽到 30 秒。
pub fn test_model(base_url: &str, model: &str) -> Result<LocalTestReport, String> {
    if model.trim().is_empty() {
        return Err("请先选择本地模型".to_string());
    }
    let start = Instant::now();
    let cancel = Arc::new(AtomicBool::new(false));
    let rx = spawn_generate(
        base_url.to_string(),
        model.to_string(),
        "请只回复：OK".to_string(),
        cancel.clone(),
    );
    let mut first_chunk_ms = None;
    let mut reply = String::new();
    loop {
        match rx.recv_timeout(Duration::from_secs(30)) {
            Ok(LocalStreamEvent::Chunk(chunk)) => {
                if first_chunk_ms.is_none() {
                    first_chunk_ms = Some(start.elapsed().as_millis());
                }
                reply.push_str(&chunk);
                if reply.chars().count() >= 24 {
                    cancel.store(true, Ordering::Relaxed);
                    break;
                }
            }
            Ok(LocalStreamEvent::Done) => break,
            Ok(LocalStreamEvent::Error(err)) => return Err(err),
            Err(RecvTimeoutError::Timeout) => {
                cancel.store(true, Ordering::Relaxed);
                return Err("本地模型测试超时（30 秒），模型可能仍在加载或机器资源不足".to_string());
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let total_ms = start.elapsed().as_millis();
    let preview: String = reply
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect();
    if preview.is_empty() {
        return Err("本地模型返回成功但内容为空".to_string());
    }
    Ok(LocalTestReport {
        first_chunk_ms: first_chunk_ms.unwrap_or(total_ms),
        total_ms,
        preview,
    })
}

/// 通过 Ollama `/api/generate` 流式生成续写。返回事件通道；取消时置位 `cancel` 即可。
pub fn spawn_generate(
    base_url: String,
    model: String,
    prompt: String,
    cancel: Arc<AtomicBool>,
) -> Receiver<LocalStreamEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let base = normalize_base(&base_url);
        let url = format!("{base}/api/generate");
        let agent = local_agent(Duration::from_secs(15));
        let body = json!({
            "model": model,
            "prompt": prompt,
            "stream": true,
            // 续写请求不需要思考过程：thinking 模型直接作答，避免首字被推理阶段拖慢。
            "think": false,
            // 保持模型常驻内存，避免下一次续写又冷启动加载。
            "keep_alive": "30m",
            "options": {
                "temperature": 0.35,
                "top_p": 0.9,
                "num_predict": 32,
                "num_ctx": 2048,
            }
        });
        let mut resp = match agent
            .post(&url)
            .header("User-Agent", "markd-local-completion")
            .send_json(&body)
        {
            Ok(resp) => resp,
            Err(e) => {
                if !cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(LocalStreamEvent::Error(describe_transport_error(&base, e)));
                }
                return;
            }
        };
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let text = resp.body_mut().read_to_string().unwrap_or_default();
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let detail = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
                .unwrap_or_else(|| format!("HTTP {status}"));
            let _ = tx.send(LocalStreamEvent::Error(format!(
                "本地模型调用失败：{detail}（模型 {model} 是否已通过 ollama pull 安装？）"
            )));
            return;
        }
        let mut reader = BufReader::new(resp.body_mut().as_reader());
        let mut line = String::new();
        loop {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) => {
                    if !cancel.load(Ordering::Relaxed) {
                        let _ = tx.send(LocalStreamEvent::Error(format!(
                            "读取本地模型输出失败：{e}"
                        )));
                    }
                    return;
                }
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let parsed: GenerateLine = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(_) => continue,
            };
            if let Some(err) = parsed.error {
                if !cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(LocalStreamEvent::Error(format!("本地模型返回错误：{err}")));
                }
                return;
            }
            if !parsed.response.is_empty() {
                if tx.send(LocalStreamEvent::Chunk(parsed.response)).is_err() {
                    return;
                }
            }
            if parsed.done {
                break;
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let _ = tx.send(LocalStreamEvent::Done);
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    fn read_request(stream: &mut TcpStream) -> String {
        let mut buf = [0u8; 4096];
        let mut out = Vec::new();
        let mut content_length = 0usize;
        loop {
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
            if let Some(pos) = out.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&out[..pos]).to_string();
                for line in head.lines() {
                    if let Some(rest) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        content_length = rest.trim().parse().unwrap_or(0);
                    }
                }
                let body_start = pos + 4;
                if out.len() >= body_start + content_length {
                    return String::from_utf8_lossy(&out[body_start..]).to_string();
                }
            }
        }
        String::new()
    }

    #[test]
    fn test_model_reports_preview_and_latency() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let req_body = read_request(&mut stream);
            assert!(req_body.contains("qwen2.5:1.5b"));
            let body = "{\"response\":\"OK\",\"done\":true}\n";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });
        let report = test_model(&base, "qwen2.5:1.5b").expect("本地模型测试应成功");
        assert_eq!(report.preview, "OK");
        assert!(report.total_ms >= report.first_chunk_ms);
        handle.join().unwrap();
    }

    #[test]
    fn probe_parses_installed_models_and_generate_streams_chunks() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let base2 = base.clone();
        let handle = std::thread::spawn(move || {
            // /api/tags
            let (mut stream, _) = listener.accept().unwrap();
            let _ = read_request(&mut stream);
            let body =
                r#"{"models":[{"name":"qwen2.5:3b","size":1900000000},{"name":"qwen2.5:1.5b"}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();

            // /api/generate
            let (mut stream, _) = listener.accept().unwrap();
            let req_body = read_request(&mut stream);
            assert!(
                req_body.contains("qwen2.5:3b"),
                "请求应携带模型名：{req_body}"
            );
            assert!(
                req_body.contains("\"think\":false") || req_body.contains("\"think\": false"),
                "续写请求应关闭思考过程：{req_body}"
            );
            let body = "{\"response\":\" 你好\",\"done\":false}\n{\"response\":\"，世界\",\"done\":true}\n";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });

        let models = probe_ollama(&base).expect("探测应成功");
        assert_eq!(models.len(), 2);
        assert!(model_installed(&models, "qwen2.5:3b"));
        assert!(model_installed(&models, "qwen2.5:1.5b:latest"));
        assert!(!model_installed(&models, "qwen3:4b"));

        let cancel = Arc::new(AtomicBool::new(false));
        let rx = spawn_generate(base2, "qwen2.5:3b".into(), "续写".into(), cancel);
        let mut text = String::new();
        let mut done = false;
        while let Ok(ev) = rx.recv_timeout(Duration::from_secs(3)) {
            match ev {
                LocalStreamEvent::Chunk(s) => text.push_str(&s),
                LocalStreamEvent::Done => {
                    done = true;
                    break;
                }
                LocalStreamEvent::Error(e) => panic!("不应出错：{e}"),
            }
        }
        assert!(done);
        assert_eq!(text, " 你好，世界");
        handle.join().unwrap();
    }
}
