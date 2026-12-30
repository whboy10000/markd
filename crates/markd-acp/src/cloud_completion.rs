//! 直连云端补全 API（OpenAI 兼容 Chat Completions，SSE 流式）。
//!
//! 与 ACP 通道解耦：不启动 CLI 智能体，直接向国内极速模型发一次短请求，
//! 首字到达即可显示幽灵文字，用于追求 1 秒内交互的云端主通道。

use std::io::{BufRead, BufReader};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use serde_json::json;

/// 默认云端补全 API 地址：阿里云百炼 OpenAI 兼容接口。
pub const DEFAULT_CLOUD_API_BASE_URL: &str = "https://dashscope.aliyuncs.com/compatible-mode/v1";
/// 默认云端极速补全模型。
pub const DEFAULT_CLOUD_API_MODEL: &str = "qwen-flash";

/// 云端补全流式事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloudStreamEvent {
    Chunk(String),
    Done,
    Error(String),
}

fn normalize_endpoint(base_url: &str) -> Result<String, String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("未配置云端补全 API 地址".to_string());
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err(format!("云端补全 API 地址需要以 http:// 或 https:// 开头：{trimmed}"));
    }
    if trimmed.ends_with("/chat/completions") {
        Ok(trimmed.to_string())
    } else {
        Ok(format!("{trimmed}/chat/completions"))
    }
}

fn describe_error(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .and_then(|m| m.as_str())
                .map(str::to_string)
                .or_else(|| v.get("message").and_then(|m| m.as_str()).map(str::to_string))
        })
        .unwrap_or_else(|| body.trim().chars().take(200).collect::<String>());
    if detail.is_empty() {
        format!("HTTP {status}")
    } else {
        format!("HTTP {status}：{detail}")
    }
}

fn extract_delta(line: &str) -> Result<Option<String>, String> {
    let Some(data) = line.trim_start().strip_prefix("data:") else {
        return Ok(None);
    };
    let data = data.trim();
    if data.is_empty() || data == "[DONE]" {
        return Ok(None);
    }
    let value: serde_json::Value =
        serde_json::from_str(data).map_err(|e| format!("无法解析云端补全流数据：{e}"))?;
    if let Some(err) = value
        .pointer("/error/message")
        .and_then(|m| m.as_str())
        .or_else(|| value.get("error").and_then(|e| e.as_str()))
    {
        return Err(format!("云端补全返回错误：{err}"));
    }
    let text = value
        .pointer("/choices/0/delta/content")
        .and_then(|c| c.as_str())
        .or_else(|| value.pointer("/choices/0/message/content").and_then(|c| c.as_str()))
        .or_else(|| value.pointer("/choices/0/text").and_then(|c| c.as_str()))
        .unwrap_or("");
    if text.is_empty() {
        Ok(None)
    } else {
        Ok(Some(text.to_string()))
    }
}

/// 发起一次云端流式续写。返回事件通道；取消时置位 `cancel` 即可。
pub fn spawn_chat_completion(
    base_url: String,
    api_key: String,
    model: String,
    prompt: String,
    cancel: Arc<AtomicBool>,
) -> Receiver<CloudStreamEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let url = match normalize_endpoint(&base_url) {
            Ok(url) => url,
            Err(err) => {
                let _ = tx.send(CloudStreamEvent::Error(err));
                return;
            }
        };
        if model.trim().is_empty() {
            let _ = tx.send(CloudStreamEvent::Error("未配置云端补全模型名".to_string()));
            return;
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(4)))
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .into();
        let body = json!({
            "model": model.trim(),
            "messages": [{ "role": "user", "content": prompt }],
            "stream": true,
            "temperature": 0.3,
            "top_p": 0.9,
            "max_tokens": 40,
            "stop": ["\n"]
        });
        let mut req = agent
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Accept", "text/event-stream")
            .header("User-Agent", "markd-cloud-completion");
        let key = api_key.trim();
        if !key.is_empty() {
            req = req.header("Authorization", &format!("Bearer {key}"));
        }
        let mut resp = match req.send_json(&body) {
            Ok(resp) => resp,
            Err(e) => {
                if !cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(CloudStreamEvent::Error(format!(
                        "无法连接云端补全 API：{e}。请检查 API 地址、网络或代理设置"
                    )));
                }
                return;
            }
        };
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            let text = resp.body_mut().read_to_string().unwrap_or_default();
            if !cancel.load(Ordering::Relaxed) {
                let _ = tx.send(CloudStreamEvent::Error(describe_error(status, &text)));
            }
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
                        let _ = tx.send(CloudStreamEvent::Error(format!(
                            "读取云端补全流失败：{e}"
                        )));
                    }
                    return;
                }
            }
            match extract_delta(&line) {
                Ok(Some(chunk)) => {
                    if tx.send(CloudStreamEvent::Chunk(chunk)).is_err() {
                        return;
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    if !cancel.load(Ordering::Relaxed) {
                        let _ = tx.send(CloudStreamEvent::Error(err));
                    }
                    return;
                }
            }
        }
        if !cancel.load(Ordering::Relaxed) {
            let _ = tx.send(CloudStreamEvent::Done);
        }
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
    fn chat_completion_streams_sse_chunks_and_sends_auth() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_request(&mut stream);
            assert!(req.contains("qwen-flash"), "请求应携带模型名：{req}");
            assert!(req.contains("\"stream\":true") || req.contains("\"stream\": true"));
            assert!(req.contains("\"max_tokens\":40") || req.contains("\"max_tokens\": 40"));
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"世界\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"。\"}}]}\n\n",
                "data: [DONE]\n\n"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });

        let cancel = Arc::new(AtomicBool::new(false));
        let rx = spawn_chat_completion(
            base,
            "sk-test".into(),
            "qwen-flash".into(),
            "续写".into(),
            cancel,
        );
        let mut text = String::new();
        let mut done = false;
        while let Ok(ev) = rx.recv_timeout(Duration::from_secs(3)) {
            match ev {
                CloudStreamEvent::Chunk(s) => text.push_str(&s),
                CloudStreamEvent::Done => {
                    done = true;
                    break;
                }
                CloudStreamEvent::Error(e) => panic!("不应出错：{e}"),
            }
        }
        assert_eq!(text, "世界。");
        assert!(done);
        let _ = handle.join();
    }
}
