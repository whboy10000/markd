use crate::agent::config::{Config as AgentConfig, ModelEntry};
use crate::agent::init::exit_on_config_error;
use crate::agent::internal_method::InternalMethod;
use crate::agent::mvp_agent::MvpAgent;
use crate::util::grok_home;
use agent_client_protocol as acp;
use std::rc::Rc;
use std::sync::Arc;
use tokio::io::{AsyncWriteExt as _, simplex};
use tokio::sync::Mutex as TokioMutex;
use tokio::time::Duration;
use tokio_util::compat::{TokioAsyncReadCompatExt as _, TokioAsyncWriteCompatExt as _};
use tracing::{info, warn};
use indexmap::IndexMap;
use markd_ai_acp_lib::{
    AcpAgentGatewayReceiver as GatewayReceiver, AcpAgentGatewaySender as GatewaySender,
    LineBufferedRead,
};
const MAX_BUFFER_SIZE: usize = 8 * 1024 * 1024;
const PERSISTENT_EXIT_DRAIN: Duration = Duration::from_secs(1);
/// Holds the agent past `drop(local_set)`; see `LocalRef`. Declared before the `LocalSet` so an unwind keeps that order.
type AgentKeepalive = Rc<std::cell::RefCell<Option<Rc<MvpAgent>>>>;
/// Spawn the agent inside a LocalSet and return a handle to the I/O future.
fn spawn_agent_local(
    agent_config: AgentConfig,
    prefetched_models: Option<IndexMap<String, ModelEntry>>,
    boot: Option<crate::agent::init::BootstrapPrefetch>,
    memory_config: Option<crate::config::MemoryConfig>,
    outgoing: impl futures::AsyncWrite + Unpin + 'static,
    incoming: impl futures::AsyncRead + Unpin + 'static,
    keepalive: &AgentKeepalive,
) -> impl std::future::Future<Output = Result<(), acp::Error>> {
    let (gw_tx, gw_rx) = tokio::sync::mpsc::unbounded_channel();
    let gateway = GatewaySender::new(gw_tx);
    let mut agent = MvpAgent::new(gateway, &agent_config, prefetched_models, boot)
        .unwrap_or_else(exit_on_config_error);
    agent.models_manager.spawn_background_refresh();
    if let Some(mc) = memory_config {
        agent.set_memory_config(mc);
    }
    let agent = Rc::new(agent);
    *keepalive.borrow_mut() = Some(Rc::clone(&agent));
    let incoming = LineBufferedRead::spawn_local(incoming);
    let (conn, handle_io) = acp::AgentSideConnection::new(agent, outgoing, incoming, |fut| {
        tokio::task::spawn_local(fut);
    });
    tokio::task::spawn_local(
        GatewayReceiver::new(gw_rx, conn)
            .with_on_meta(markd_ai_otel::span_from_meta_traceparent)
            .run(),
    );
    handle_io
}
fn internal_reload_request_line(
    id: &str,
    method: InternalMethod,
    params: serde_json::Value,
) -> String {
    crate::agent::internal_method::internal_request_line(id, method, params)
}
/// Start a skills file watcher and wire it to inject `x.ai/internal/reload_skills` messages into the shared ACP incoming stream.
/// The messages fire when SKILL.md files change on disk.
/// Returns the watcher task, or `None` if no directories could be watched.
fn spawn_skills_file_watcher<W>(
    acp_incoming_tx: &Arc<TokioMutex<W>>,
    skills_paths: &[String],
) -> Option<tokio::task::JoinHandle<()>>
where
    W: tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let cwd = std::env::current_dir().unwrap_or_default();
    let workspace_user_dir = markd_ai_agent::prompt::workspace_user::optional_workspace_user_dir();
    let (mut watcher, mut skills_rx) = crate::config::watcher::SkillsFileWatcher::start(
        Some(cwd.as_path()),
        workspace_user_dir.as_deref(),
        skills_paths,
    )?;
    let skills_tx = acp_incoming_tx.clone();
    let task = tokio::spawn(async move {
        while let Some(change) = skills_rx.recv().await {
            let created_discovery_dir = watcher.refresh_new_discovery_dirs();
            let (id, method) = match change {
                crate::config::watcher::DiscoveryChange::Skills if !created_discovery_dir => {
                    info!("Skill directory changed on disk, reloading skills for all sessions");
                    ("skills-reload", InternalMethod::ReloadSkills)
                }
                crate::config::watcher::DiscoveryChange::Skills => {
                    info!("Discovery directory created on disk, reloading skills and workflows");
                    ("skills-reload", InternalMethod::ReloadSkills)
                }
                crate::config::watcher::DiscoveryChange::Workflows => {
                    info!(
                        "Workflow directory changed on disk, re-advertising commands for all sessions"
                    );
                    ("workflows-reload", InternalMethod::ReloadWorkflows)
                }
            };
            let line = internal_reload_request_line(id, method, serde_json::json!({}));
            let mut tx = skills_tx.lock().await;
            if let Err(e) = tx.write_all(line.as_bytes()).await {
                warn!(
                    error = %e,
                    "failed to inject skills reload into ACP stream"
                );
            }
        }
    });
    Some(task)
}
/// Register the process-lifetime runtime for shared filesystem watchers ([`markd_ai_fsnotify::shared`]).
/// Their event loops then run on a runtime that outlives individual sessions (each session builds its own short-lived runtime).
/// Idempotent; safe to call from every agent entrypoint.
fn register_fs_watch_runtime() {
    markd_ai_fsnotify::set_runtime_handle(tokio::runtime::Handle::current());
}
#[tracing::instrument(level = "debug", skip_all)]
pub async fn run_stdio_agent(
    agent_config: &AgentConfig,
    prefetched_models: Option<IndexMap<String, ModelEntry>>,
    memory_config: Option<crate::config::MemoryConfig>,
) -> anyhow::Result<()> {
    register_fs_watch_runtime();
    if let Err(error) = markd_ai_tty_utils::kill_current_process_on_parent_death() {
        tracing::warn!(
            %error,
            "failed to bind to parent death; agent will not die with its \
             parent — stdin EOF remains the only cleanup"
        );
    }
    markd_ai_telemetry::unified_log::set_version(markd_ai_version::VERSION);
    markd_ai_file_utils::queue::cleanup_orphaned_uploads(
        &grok_home::grok_home(),
        markd_ai_file_utils::queue::DEFAULT_MAX_AGE,
    );
    if let Ok(version) = std::env::var("GROK_CLIENT_VERSION") {
        crate::unified_log::info(
            "GROK_CLIENT_VERSION",
            None,
            Some(serde_json::json!({ "version": version })),
        );
    }
    let _total_timer = crate::instrumentation_timer!("startup.stdio_agent_total");
    let outgoing = tokio::io::stdout().compat_write();
    let mut agent_config = agent_config.clone();
    let (acp_incoming_rx, acp_incoming_tx) = simplex(MAX_BUFFER_SIZE);
    let incoming = acp_incoming_rx.compat();
    let acp_incoming_tx = Arc::new(TokioMutex::new(acp_incoming_tx));
    let stdin_tx = acp_incoming_tx.clone();
    let (stdin_closed_tx, stdin_closed_rx) = tokio::sync::oneshot::channel();
    let mut stdin_lines = markd_ai_acp_lib::spawn_stdin_line_reader();
    tokio::spawn(async move {
        while let Some(line) = stdin_lines.recv().await {
            let mut tx = stdin_tx.lock().await;
            if tx.write_all(&line).await.is_err() {
                break;
            }
        }
        let _ = stdin_closed_tx.send(());
    });
    let _skills_watcher = spawn_skills_file_watcher(&acp_incoming_tx, &agent_config.skills.paths);
    let agent_keepalive = AgentKeepalive::default();
    let local_set = tokio::task::LocalSet::new();
    let agent_cancel = tokio_util::sync::CancellationToken::new();
    let _cancel_on_exit = agent_cancel.clone().drop_guard();
    let cancel_for_agent = agent_cancel.clone();
    let keepalive_for_spawn = Rc::clone(&agent_keepalive);
    let result = local_set
        .run_until(async move {
            let simplex_tx = acp_incoming_tx;
            tokio::task::spawn_local(async move {
                let _ = stdin_closed_rx.await;
                tokio::time::sleep(Duration::from_millis(100)).await;
                let mut tx = simplex_tx.lock().await;
                let _ = tx.shutdown().await;
            });
            let boot = crate::agent::init::resolve_boot_startup_settings(
                &mut agent_config,
                &cancel_for_agent,
                false,
            )
            .await?;
            suppress_otel();
            let handle_io = spawn_agent_local(
                agent_config,
                prefetched_models,
                Some(boot),
                memory_config,
                outgoing,
                incoming,
                &keepalive_for_spawn,
            );
            handle_io.await?;
            Ok::<(), anyhow::Error>(())
        })
        .await;
    agent_cancel.cancel();
    crate::terminal::pty_session::close_all().await;
    markd_ai_telemetry::session_ctx::drain_at_process_exit().await;
    tokio::time::sleep(PERSISTENT_EXIT_DRAIN).await;
    result
}
/// Close the external-OTEL gate before telemetry init; see [`crate::agent::otel_gate`].
pub fn suppress_otel() {
    crate::agent::otel_gate::suppress();
}
