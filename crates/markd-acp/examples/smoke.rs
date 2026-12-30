//! 开发用冒烟脚本：`cargo run -p markd-acp --example smoke -- <cwd> [prompt]`
//! 直接连接默认 Agent（OpenCode），自动处理文件读写与权限（选第一个 allow 选项）。

use markd_acp::{
    AcpEvent, AcpRuntime, AcpUpdate, AgentConfig, HostReply, HostRequest, SessionConfigKindInfo,
    SessionConfigValue,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let cwd = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap());
    let prompt = args
        .next()
        .unwrap_or_else(|| "请用一句话介绍你自己，不要调用任何工具。".to_string());
    let cwd = std::fs::canonicalize(&cwd).expect("cwd 不存在");
    let runtime = AcpRuntime::spawn();
    let handle = runtime.handle().clone();
    let agent = match std::env::var("MARKD_ACP_AGENT").as_deref() {
        Ok("copilot") => AgentConfig::copilot(),
        Ok("codebuddy") => AgentConfig::codebuddy(),
        Ok("qoder") => AgentConfig::qoder(),
        _ => AgentConfig::opencode(),
    };
    assert!(handle.connect(agent));
    let deadline = Instant::now() + Duration::from_secs(180);
    let mut session_id: Option<String> = None;
    let wanted_model = std::env::var("MARKD_ACP_MODEL").ok();
    let mut prompted = false;
    let mut finished = false;
    while Instant::now() < deadline && !finished {
        for event in runtime.drain_events() {
            match event {
                AcpEvent::Connection { state, message } => {
                    println!("[conn] {state:?} {}", message.unwrap_or_default());
                }
                AcpEvent::Ready {
                    agent_name,
                    agent_version,
                    load_session,
                    auth_methods,
                } => {
                    println!(
                        "[ready] {agent_name} {agent_version} load_session={load_session} auth={}",
                        auth_methods.len()
                    );
                    assert!(handle.new_session(cwd.clone()));
                }
                AcpEvent::AuthRequired { methods } => {
                    println!(
                        "[auth-required] {:?}",
                        methods.iter().map(|m| &m.name).collect::<Vec<_>>()
                    );
                }
                AcpEvent::SessionCreated {
                    session_id: id,
                    cwd,
                    config_options,
                } => {
                    println!("[session] {id} @ {}", cwd.display());
                    session_id = Some(id.clone());
                    if let Some(model) = wanted_model.as_deref() {
                        let opt = config_options
                            .iter()
                            .find(|o| o.category.as_deref() == Some("model") || o.id == "model");
                        if let Some(opt) = opt {
                            if let SessionConfigKindInfo::Select {
                                current_value,
                                options,
                            } = &opt.kind
                            {
                                println!(
                                    "[model] current={current_value} options={} wanted={model}",
                                    options.len()
                                );
                                if options.iter().any(|o| o.value == model) {
                                    assert!(handle.set_config_option(
                                        id.clone(),
                                        opt.id.clone(),
                                        SessionConfigValue::ValueId(model.to_string()),
                                    ));
                                } else {
                                    eprintln!("[model] 未找到模型 {model}");
                                }
                            }
                        }
                        // 等配置项更新事件回来后再 prompt
                    } else {
                        assert!(handle.prompt(id, prompt.clone(), vec![]));
                        prompted = true;
                    }
                }
                AcpEvent::Update { update, .. } => match update {
                    AcpUpdate::AgentMessage(t) => print!("{t}"),
                    AcpUpdate::AgentThought(t) => eprintln!("<thought> {t}"),
                    AcpUpdate::ToolCall(info) => {
                        println!("\n[tool] {} {} {}", info.title, info.kind, info.status)
                    }
                    AcpUpdate::ToolCallUpdate {
                        id, status, title, ..
                    } => println!("[tool-update] {id} {:?} {:?}", title, status),
                    AcpUpdate::Plan(items) => println!("[plan] {}", items.len()),
                    AcpUpdate::ConfigOptionsUpdated(options) => {
                        let current = options.iter().find_map(|o| match (&o.category, &o.kind) {
                            (Some(c), SessionConfigKindInfo::Select { current_value, .. })
                                if c == "model" || o.id == "model" =>
                            {
                                Some(current_value.clone())
                            }
                            _ => None,
                        });
                        println!("[config] model={current:?}");
                        if !prompted {
                            if let (Some(id), Some(model)) =
                                (session_id.clone(), wanted_model.as_deref())
                            {
                                if current.as_deref() == Some(model) {
                                    assert!(handle.prompt(id, prompt.clone(), vec![]));
                                    prompted = true;
                                }
                            }
                        }
                    }
                    other => println!("\n[update] {other:?}"),
                },
                AcpEvent::HostRequest {
                    request_id,
                    request,
                } => match request {
                    HostRequest::Permission {
                        tool_call, options, ..
                    } => {
                        println!(
                            "\n[permission] {} options={:?}",
                            tool_call.title,
                            options
                                .iter()
                                .map(|o| (&o.name, &o.kind))
                                .collect::<Vec<_>>()
                        );
                        let chosen = options
                            .iter()
                            .find(|o| o.kind.starts_with("allow"))
                            .or_else(|| options.first())
                            .map(|o| o.option_id.clone());
                        handle.reply_host(request_id, HostReply::Permission(chosen));
                    }
                    HostRequest::ReadTextFile { path, .. } => {
                        println!("\n[fs-read] {}", path.display());
                        let reply = std::fs::read_to_string(&path).map_err(|e| e.to_string());
                        handle.reply_host(request_id, HostReply::ReadFile(reply));
                    }
                    HostRequest::WriteTextFile { path, content, .. } => {
                        println!("\n[fs-write] {} ({} bytes)", path.display(), content.len());
                        let reply = std::fs::write(&path, content).map_err(|e| e.to_string());
                        handle.reply_host(request_id, HostReply::WriteFile(reply));
                    }
                },
                AcpEvent::TurnFinished { stop_reason, .. } => {
                    println!("\n[finished] {stop_reason}");
                    finished = true;
                    break;
                }
                AcpEvent::Error { message, fatal } => {
                    eprintln!("\n[error fatal={fatal}] {message}");
                    if fatal {
                        finished = true;
                        break;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(prompted, "没有进入 prompt 阶段");
    assert!(finished, "超时");
    let _ = session_id;
    handle.disconnect();
    std::thread::sleep(Duration::from_millis(300));
}
