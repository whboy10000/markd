//! MCP 连接器探测：真正执行 MCP 握手（initialize → notifications/initialized → tools/list）。
//!
//! 支持两类传输：
//! - **stdio**：启动配置的命令，按行收发 JSON-RPC；
//! - **Streamable HTTP**：POST JSON-RPC，兼容普通 JSON 与 SSE 响应，并透传 `mcp-session-id`。
//!
//! 探测在设置页后台线程里执行，不阻塞 UI；所有失败都转换成可读的中文提示。

use crate::markd_ai::McpServerSettings;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// 一次 MCP 连接探测结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpProbeResult {
    pub ok: bool,
    pub server_name: Option<String>,
    pub protocol_version: Option<String>,
    pub tools: Vec<String>,
    pub message: String,
}

impl McpProbeResult {
    fn fail(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            server_name: None,
            protocol_version: None,
            tools: Vec::new(),
            message: message.into(),
        }
    }
}

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(6);
const PROTOCOL_VERSION: &str = "2025-03-26";

fn initialize_request() -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "markd", "version": env!("CARGO_PKG_VERSION") }
        }
    })
}

fn initialized_notification() -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized",
        "params": {}
    })
}

fn tools_list_request() -> Value {
    json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} })
}

fn summarize(
    init: &Value,
    tools_resp: &Value,
    fallback_name: &str,
) -> Result<McpProbeResult, String> {
    if let Some(err) = init.get("error") {
        return Err(format!("initialize 返回错误：{err}"));
    }
    if let Some(err) = tools_resp.get("error") {
        return Err(format!("tools/list 返回错误：{err}"));
    }
    let result = init.get("result").cloned().unwrap_or(Value::Null);
    let protocol = result
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or(PROTOCOL_VERSION)
        .to_string();
    let name = result
        .get("serverInfo")
        .and_then(|s| s.get("name"))
        .and_then(Value::as_str)
        .unwrap_or(fallback_name)
        .to_string();
    let tools: Vec<String> = tools_resp
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|t| t.get("name").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let preview = if tools.is_empty() {
        "未暴露工具".to_string()
    } else {
        let head: Vec<&str> = tools.iter().take(6).map(String::as_str).collect();
        let more = if tools.len() > head.len() {
            format!(" 等 {} 个工具", tools.len())
        } else {
            String::new()
        };
        format!("{}{}", head.join(", "), more)
    };
    Ok(McpProbeResult {
        ok: true,
        server_name: Some(name.clone()),
        protocol_version: Some(protocol.clone()),
        tools,
        message: format!("连接成功：{name}（MCP {protocol}），发现 {preview}"),
    })
}

fn read_json_line(reader: &mut BufReader<std::process::ChildStdout>) -> Option<Value> {
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {
                let text = line.trim();
                if text.is_empty() {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<Value>(text) {
                    return Some(v);
                }
                // 跳过 MCP Server 打到 stdout 的普通日志行。
            }
        }
    }
}

fn probe_stdio(server: &McpServerSettings, timeout: Duration) -> Result<McpProbeResult, String> {
    let command = server.command.trim();
    if command.is_empty() {
        return Err("stdio 启动命令为空".to_string());
    }
    let mut cmd = Command::new(command);
    cmd.args(&server.args)
        .envs(&server.env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动 MCP 命令失败（{command}）：{e}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "无法打开 MCP 标准输入".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法打开 MCP 标准输出".to_string())?;
    let fallback_name = server.name.clone();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut send = |value: &Value| -> Result<(), String> {
            let mut text = serde_json::to_string(value).map_err(|e| e.to_string())?;
            text.push('\n');
            stdin
                .write_all(text.as_bytes())
                .and_then(|()| stdin.flush())
                .map_err(|e| format!("写入 MCP 标准输入失败：{e}"))
        };
        if let Err(err) = send(&initialize_request()) {
            let _ = tx.send(Err(err));
            return;
        }
        let init = loop {
            let Some(v) = read_json_line(&mut reader) else {
                let _ = tx.send(Err("MCP Server 未返回 initialize 响应".to_string()));
                return;
            };
            if v.get("id").and_then(Value::as_u64) == Some(1) {
                break v;
            }
        };
        if init.get("error").is_some() {
            let _ = tx.send(summarize(&init, &Value::Null, &fallback_name));
            return;
        }
        if let Err(err) = send(&initialized_notification()) {
            let _ = tx.send(Err(err));
            return;
        }
        if let Err(err) = send(&tools_list_request()) {
            let _ = tx.send(Err(err));
            return;
        }
        let tools = loop {
            let Some(v) = read_json_line(&mut reader) else {
                let _ = tx.send(Err("MCP Server 未返回 tools/list 响应".to_string()));
                return;
            };
            if v.get("id").and_then(Value::as_u64) == Some(2) {
                break v;
            }
        };
        let _ = tx.send(summarize(&init, &tools, &fallback_name));
    });
    let result = match rx.recv_timeout(timeout) {
        Ok(Ok(res)) => Ok(res),
        Ok(Err(err)) => Err(err),
        Err(_) => Err(format!(
            "连接超时（{} 秒）：MCP Server 未完成握手",
            timeout.as_secs()
        )),
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn parse_rpc_body(body: &str, want_id: u64) -> Option<Value> {
    if let Ok(v) = serde_json::from_str::<Value>(body.trim()) {
        if v.get("id").and_then(Value::as_u64) == Some(want_id) {
            return Some(v);
        }
        if let Some(arr) = v.as_array() {
            return arr
                .iter()
                .find(|x| x.get("id").and_then(Value::as_u64) == Some(want_id))
                .cloned();
        }
    }
    // SSE：逐行取 data:，可能包含多条 JSON-RPC 事件。
    for line in body.lines() {
        let Some(data) = line.trim_start().strip_prefix("data:") else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(data.trim()) else {
            continue;
        };
        if v.get("id").and_then(Value::as_u64) == Some(want_id) {
            return Some(v);
        }
    }
    None
}

fn http_post(
    agent: &ureq::Agent,
    url: &str,
    session_id: Option<&str>,
    payload: &Value,
    want_id: Option<u64>,
) -> Result<(Option<String>, Option<Value>, String), String> {
    let mut req = agent
        .post(url)
        .header("Accept", "application/json, text/event-stream")
        .header("Content-Type", "application/json");
    if let Some(sid) = session_id {
        req = req.header("mcp-session-id", sid);
    }
    let mut resp = req
        .send_json(payload)
        .map_err(|e| format!("HTTP 请求失败：{e}"))?;
    let next_session = resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let body = resp.body_mut().read_to_string().unwrap_or_default();
    let parsed = want_id.and_then(|id| parse_rpc_body(&body, id));
    Ok((next_session, parsed, body))
}

fn probe_http(server: &McpServerSettings, timeout: Duration) -> Result<McpProbeResult, String> {
    let url = server.url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("HTTP URL 需以 http:// 或 https:// 开头".to_string());
    }
    let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
        .timeout_global(Some(timeout))
        .build()
        .into();
    let (session, init, raw) = http_post(&agent, url, None, &initialize_request(), Some(1))?;
    let Some(init) = init else {
        return Err(format!(
            "MCP HTTP 端点未返回 initialize JSON-RPC 响应：{}",
            raw.chars().take(120).collect::<String>()
        ));
    };
    let _ = http_post(
        &agent,
        url,
        session.as_deref(),
        &initialized_notification(),
        None,
    );
    let (_, tools, _) = http_post(
        &agent,
        url,
        session.as_deref(),
        &tools_list_request(),
        Some(2),
    )?;
    let Some(tools) = tools else {
        return Err("MCP HTTP 端点未返回 tools/list 响应".to_string());
    };
    summarize(&init, &tools, &server.name)
}

/// 真实测试一个 MCP 连接器：stdio 启动命令握手，或 HTTP 端点握手并拉取工具列表。
pub fn probe_mcp_server(server: &McpServerSettings) -> McpProbeResult {
    probe_mcp_server_with_timeout(server, DEFAULT_TIMEOUT)
}

pub fn probe_mcp_server_with_timeout(
    server: &McpServerSettings,
    timeout: Duration,
) -> McpProbeResult {
    if server.name.trim().is_empty() {
        return McpProbeResult::fail("MCP 连接器名称不能为空");
    }
    let result = if !server.url.trim().is_empty() {
        probe_http(server, timeout)
    } else if !server.command.trim().is_empty() {
        probe_stdio(server, timeout)
    } else {
        Err("请填写 stdio 启动命令或 HTTP URL".to_string())
    };
    match result {
        Ok(res) => res,
        Err(err) => McpProbeResult::fail(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn stdio_probe_performs_initialize_and_tools_list() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("markd-mcp-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("mock-mcp.sh");
        let body = r#"#!/bin/sh
while IFS= read -r line; do
  case "$line" in
    *'"id":1'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","serverInfo":{"name":"mock-mcp"},"capabilities":{"tools":{}}}}'
      ;;
    *'"id":2'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"search"},{"name":"fetch_page"}]}}'
      ;;
  esac
done
"#;
        std::fs::write(&script, body).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let server = McpServerSettings {
            name: "mock".into(),
            command: script.to_string_lossy().into_owned(),
            args: vec![],
            env: Default::default(),
            url: String::new(),
            enabled: true,
            readonly: true,
        };
        let res = probe_mcp_server_with_timeout(&server, Duration::from_secs(4));
        assert!(res.ok, "{}", res.message);
        assert_eq!(res.server_name.as_deref(), Some("mock-mcp"));
        assert_eq!(res.protocol_version.as_deref(), Some("2025-03-26"));
        assert_eq!(res.tools, vec!["search", "fetch_page"]);
        assert!(res.message.contains("search"), "{}", res.message);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn probe_reports_invalid_config_and_missing_command() {
        let empty = McpServerSettings {
            name: "bad".into(),
            ..Default::default()
        };
        let res = probe_mcp_server_with_timeout(&empty, Duration::from_millis(200));
        assert!(!res.ok);
        assert!(
            res.message.contains("启动命令或 HTTP URL"),
            "{}",
            res.message
        );

        let missing = McpServerSettings {
            name: "missing".into(),
            command: "/definitely/not-a-real-mcp-binary".into(),
            ..Default::default()
        };
        let res = probe_mcp_server_with_timeout(&missing, Duration::from_millis(200));
        assert!(!res.ok);
        assert!(res.message.contains("启动 MCP 命令失败"), "{}", res.message);
    }
}
