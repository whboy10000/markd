//! 直连云端补全 API（OpenAI 兼容 Chat Completions，SSE 流式）。
//!
//! 与 ACP 通道解耦：不启动 CLI 智能体，直接向国内极速模型发一次短请求，
//! 首字到达即可显示幽灵文字，用于追求 1 秒内交互的云端主通道。

use std::io::{BufRead, BufReader};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde_json::json;

/// 默认云端补全 API 地址：阿里云百炼 OpenAI 兼容接口。
pub const DEFAULT_CLOUD_API_BASE_URL: &str = "https://dashscope.aliyuncs.com/compatible-mode/v1";
/// 默认云端极速补全模型。
pub const DEFAULT_CLOUD_API_MODEL: &str = "qwen-flash";

/// 国内主流 OpenAI 兼容大模型平台预设。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloudProviderPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
    /// 选中该平台时自动填入的推荐极速模型。
    pub default_model: &'static str,
    /// 该平台常用的模型名，设置页用于提示和下拉选择。
    pub models: &'static [&'static str],
}

/// 主流国内平台：API 地址与推荐极速模型均取自各平台 OpenAI 兼容接口文档。
pub const CLOUD_PROVIDERS: &[CloudProviderPreset] = &[
    CloudProviderPreset {
        id: "dashscope",
        name: "阿里云百炼（通义千问）",
        base_url: DEFAULT_CLOUD_API_BASE_URL,
        default_model: DEFAULT_CLOUD_API_MODEL,
        models: &["qwen-flash", "qwen-plus", "qwen3.7-flash", "qwen3.8-flash"],
    },
    CloudProviderPreset {
        id: "volcengine",
        name: "火山引擎方舟（豆包）",
        base_url: "https://ark.cn-beijing.volces.com/api/v3",
        default_model: "doubao-seed-2-2-turbo-261215",
        models: &["doubao-seed-2-2-turbo-261215", "doubao-seed-2-1-pro-260628"],
    },
    CloudProviderPreset {
        id: "zhipu",
        name: "智谱 BigModel（GLM）",
        base_url: "https://open.bigmodel.cn/api/paas/v4",
        default_model: "glm-5.3-flash",
        models: &["glm-5.3-flash", "glm-5.3-flashx", "glm-5.4"],
    },
    CloudProviderPreset {
        id: "deepseek",
        name: "DeepSeek 官方",
        base_url: "https://api.deepseek.com",
        default_model: "deepseek-flash",
        models: &["deepseek-flash", "deepseek-v4-pro"],
    },
    CloudProviderPreset {
        id: "kimi",
        name: "月之暗面 Kimi",
        base_url: "https://api.moonshot.cn/v1",
        default_model: "kimi-k3.2-flash",
        models: &[
            "kimi-k3.2-flash",
            "kimi-k3.1-pro-highspeed",
            "kimi-k3.1-pro",
        ],
    },
    CloudProviderPreset {
        id: "qianfan",
        name: "百度智能云千帆（文心）",
        base_url: "https://qianfan.baidubce.com/v2",
        default_model: "ernie-5.5-flash-preview",
        models: &["ernie-5.5-flash-preview", "ernie-4.5-turbo-128k"],
    },
    CloudProviderPreset {
        id: "hunyuan",
        name: "腾讯云 TokenHub（混元）",
        base_url: "https://tokenhub.tencentmaas.com/v1",
        default_model: "hy4-flash",
        models: &["hy4-flash", "hy4"],
    },
    CloudProviderPreset {
        id: "minimax",
        name: "MiniMax",
        base_url: "https://api.minimax.cn/v1",
        default_model: "MiniMax-M2.7-highspeed",
        models: &["MiniMax-M2.7-highspeed", "MiniMax-M3"],
    },
];

/// 根据当前 API 地址反查所属平台预设（忽略末尾斜杠与大小写）。
pub fn provider_for_base_url(base_url: &str) -> Option<&'static CloudProviderPreset> {
    let trimmed = base_url.trim().trim_end_matches('/');
    CLOUD_PROVIDERS.iter().find(|p| {
        p.base_url
            .trim_end_matches('/')
            .eq_ignore_ascii_case(trimmed)
    })
}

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
        return Err(format!(
            "云端补全 API 地址需要以 http:// 或 https:// 开头：{trimmed}"
        ));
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
                .or_else(|| {
                    v.get("message")
                        .and_then(|m| m.as_str())
                        .map(str::to_string)
                })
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
        .or_else(|| {
            value
                .pointer("/choices/0/message/content")
                .and_then(|c| c.as_str())
        })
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
        let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
            .http_status_as_error(false)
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
                        let _ =
                            tx.send(CloudStreamEvent::Error(format!("读取云端补全流失败：{e}")));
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

/// API 连通性测试结果：首字延迟、总耗时与回复预览。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudApiTestReport {
    pub first_chunk_ms: u128,
    pub total_ms: u128,
    pub preview: String,
}

/// 用一次极短的真实请求测试云端补全 API 是否可用。
/// 在后台线程中调用，返回首字延迟与回复预览；超时、鉴权失败或空回复均返回错误。
pub fn test_connection(
    base_url: &str,
    api_key: &str,
    model: &str,
) -> Result<CloudApiTestReport, String> {
    let start = Instant::now();
    let cancel = Arc::new(AtomicBool::new(false));
    let rx = spawn_chat_completion(
        base_url.to_string(),
        api_key.to_string(),
        model.to_string(),
        "请只回复：OK".to_string(),
        cancel.clone(),
    );
    let mut first_chunk_ms = None;
    let mut reply = String::new();
    loop {
        match rx.recv_timeout(Duration::from_secs(12)) {
            Ok(CloudStreamEvent::Chunk(chunk)) => {
                if first_chunk_ms.is_none() {
                    first_chunk_ms = Some(start.elapsed().as_millis());
                }
                reply.push_str(&chunk);
                if reply.chars().count() >= 24 {
                    cancel.store(true, Ordering::Relaxed);
                    break;
                }
            }
            Ok(CloudStreamEvent::Done) => break,
            Ok(CloudStreamEvent::Error(err)) => return Err(err),
            Err(RecvTimeoutError::Timeout) => {
                cancel.store(true, Ordering::Relaxed);
                return Err("连接测试超时（12 秒），请检查 API 地址、网络或模型名".to_string());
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
        return Err("API 返回成功但内容为空，请检查模型是否可用或是否开启了思考模式".to_string());
    }
    Ok(CloudApiTestReport {
        first_chunk_ms: first_chunk_ms.unwrap_or(total_ms),
        total_ms,
        preview,
    })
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
    #[test]
    fn cloud_provider_presets_cover_mainstream_platforms_and_are_well_formed() {
        assert!(CLOUD_PROVIDERS.len() >= 8);
        for id in [
            "dashscope",
            "volcengine",
            "zhipu",
            "deepseek",
            "kimi",
            "qianfan",
            "hunyuan",
            "minimax",
        ] {
            assert!(
                CLOUD_PROVIDERS.iter().any(|p| p.id == id),
                "缺少国内主流平台预设：{id}"
            );
        }
        for p in CLOUD_PROVIDERS {
            assert!(
                p.base_url.starts_with("https://"),
                "{} 地址应为 https",
                p.name
            );
            assert!(!p.default_model.is_empty(), "{} 应提供推荐模型", p.name);
            assert!(
                p.models.contains(&p.default_model),
                "{} 的默认模型应出现在常用模型列表里",
                p.name
            );
            assert_eq!(
                provider_for_base_url(&format!("{}/", p.base_url)).map(|x| x.id),
                Some(p.id),
                "带末尾斜杠的地址也应识别为 {}",
                p.name
            );
        }
        assert!(provider_for_base_url("https://example.com/v1").is_none());
    }

    #[test]
    fn test_connection_reports_latency_and_preview() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_request(&mut stream);
            assert!(req.contains("qwen-flash"));
            let body = concat!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"OK\"}}]}\n\n",
                "data: [DONE]\n\n"
            );
            stream.write_all(body.as_bytes()).unwrap();
        });
        let report = test_connection(&base, "sk-test", "qwen-flash").expect("测试应成功");
        assert_eq!(report.preview, "OK");
        assert!(report.total_ms >= report.first_chunk_ms);
        handle.join().unwrap();
    }
}
