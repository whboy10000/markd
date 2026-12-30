//! ACP 智能体连通性测试：用一次真实的新会话 + 极短提示验证是否可用。

use std::time::{Duration, Instant};

use crate::runtime::AcpRuntime;
use crate::types::{AcpEvent, AcpUpdate, AgentConfig, HostReply, HostRequest};

/// ACP 智能体测试结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentTestReport {
    pub agent_name: String,
    pub first_message_ms: u128,
    pub total_ms: u128,
    pub preview: String,
}

/// 启动指定 ACP 智能体，创建一个临时会话并发送一条极短提示，等待回复后断开。
/// 供设置页后台线程调用，不会改动文档。
pub fn test_agent(agent: AgentConfig) -> Result<AgentTestReport, String> {
    let display_name = agent.name.clone();
    let runtime = AcpRuntime::spawn();
    let handle = runtime.handle().clone();
    if !handle.connect(agent) {
        return Err("无法启动 ACP 后台运行时".to_string());
    }
    let timeout = Duration::from_secs(25);
    let started = Instant::now();
    let deadline = started + timeout;
    let mut session_id: Option<String> = None;
    let mut prompt_started: Option<Instant> = None;
    let mut first_message_ms: Option<u128> = None;
    let mut reply = String::new();

    loop {
        if Instant::now() >= deadline {
            handle.disconnect();
            return Err(format!(
                "ACP 测试超时（{} 秒），请检查智能体是否已安装、已登录且可启动",
                timeout.as_secs()
            ));
        }
        let mut got_event = false;
        while let Some(event) = runtime.try_recv() {
            got_event = true;
            match event {
                AcpEvent::Connection { state, message } => {
                    let _ = (state, message);
                }
                AcpEvent::Ready { .. } => {
                    if session_id.is_none() && prompt_started.is_none() {
                        let cwd = std::env::temp_dir();
                        if !handle.new_session(cwd) {
                            handle.disconnect();
                            return Err("无法向 ACP 智能体创建测试会话".to_string());
                        }
                    }
                }
                AcpEvent::AuthRequired { .. } => {
                    handle.disconnect();
                    return Err("ACP 智能体需要登录认证，请先在右侧 ACP 面板完成登录".to_string());
                }
                AcpEvent::SessionCreated { session_id: id, .. } => {
                    session_id = Some(id.clone());
                    prompt_started = Some(Instant::now());
                    if !handle.prompt(
                        id,
                        "请只回复：OK（不要使用任何工具）".to_string(),
                        Vec::new(),
                    ) {
                        handle.disconnect();
                        return Err("无法向 ACP 智能体发送测试提示".to_string());
                    }
                }
                AcpEvent::Update {
                    session_id: id,
                    update,
                } => {
                    if session_id.as_deref() != Some(id.as_str()) {
                        continue;
                    }
                    if let AcpUpdate::AgentMessage(text) = update {
                        if first_message_ms.is_none() {
                            first_message_ms = prompt_started.map(|t| t.elapsed().as_millis());
                        }
                        reply.push_str(&text);
                        if reply.chars().count() >= 120 {
                            // 已拿到足够内容，直接结束等待。
                            let elapsed =
                                prompt_started.map(|t| t.elapsed().as_millis()).unwrap_or(0);
                            handle.disconnect();
                            return finish_report(display_name, first_message_ms, elapsed, reply);
                        }
                    }
                }
                AcpEvent::HostRequest {
                    request_id,
                    request,
                } => {
                    let reply = match request {
                        HostRequest::Permission { options, .. } => {
                            let option = options
                                .iter()
                                .find(|o| o.kind == "allow_once" || o.kind == "allow_always")
                                .or_else(|| options.first())
                                .map(|o| o.option_id.clone());
                            HostReply::Permission(option)
                        }
                        HostRequest::ReadTextFile { .. } => {
                            HostReply::ReadFile(Err("测试模式不读取文件".to_string()))
                        }
                        HostRequest::WriteTextFile { .. } => {
                            HostReply::WriteFile(Err("测试模式不写入文件".to_string()))
                        }
                    };
                    handle.reply_host(request_id, reply);
                }
                AcpEvent::TurnFinished { session_id: id, .. } => {
                    if session_id.as_deref() != Some(id.as_str()) {
                        continue;
                    }
                    let elapsed = prompt_started
                        .map(|t| t.elapsed().as_millis())
                        .unwrap_or_else(|| started.elapsed().as_millis());
                    handle.disconnect();
                    return finish_report(display_name, first_message_ms, elapsed, reply);
                }
                AcpEvent::Error { message, .. } => {
                    handle.disconnect();
                    return Err(message);
                }
            }
        }
        if !got_event {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn finish_report(
    agent_name: String,
    first_message_ms: Option<u128>,
    total_ms: u128,
    reply: String,
) -> Result<AgentTestReport, String> {
    let preview: String = reply
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect();
    if preview.is_empty() {
        return Err("ACP 智能体已结束回复，但返回内容为空".to_string());
    }
    Ok(AgentTestReport {
        agent_name,
        first_message_ms: first_message_ms.unwrap_or(total_ms),
        total_ms,
        preview,
    })
}
