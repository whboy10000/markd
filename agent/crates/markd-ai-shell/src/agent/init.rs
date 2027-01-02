//! Agent bootstrap and lifecycle hooks.
//!
//! [`bootstrap`] runs the full init sequence (config resolution, process
//! singletons, model catalog) and returns a resolved config + `ModelsManager`.
//! [`update_telemetry_config`] re-initializes telemetry after config changes.

use crate::agent::config::{self, Config as AgentConfig, ModelEntry};
use crate::agent::remote_config::ModelsManager;
use crate::config::StorageMode;
use indexmap::IndexMap;
use std::sync::{Mutex, TryLockError};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Bootstrap errors surfaced at the process boundary.
#[derive(Debug, thiserror::Error)]
pub enum BootstrapError {
    #[error("{0}")]
    Config(String),
    #[error("bootstrap cancelled")]
    Cancelled,
}
impl From<String> for BootstrapError {
    fn from(message: String) -> Self {
        Self::Config(message)
    }
}
/// The owned handoff from the async boot pre-resolve to sync bootstrap.
/// Fields are private; only [`resolve_boot_startup_settings`] builds one and
/// [`bootstrap_with_cancel`] consumes it.
#[must_use]
pub struct BootstrapPrefetch {
    models: Option<IndexMap<String, ModelEntry>>,
}
/// One bootstrap at a time.
static BOOTSTRAP_GATE: Mutex<()> = Mutex::new(());
struct BootstrapPermit<'a>(#[expect(dead_code)] std::sync::MutexGuard<'a, ()>);
fn ensure_bootstrap_not_cancelled(cancel: &CancellationToken) -> Result<(), BootstrapError> {
    if cancel.is_cancelled() {
        Err(BootstrapError::Cancelled)
    } else {
        Ok(())
    }
}
/// Spin on [`BOOTSTRAP_GATE`] so a cancelled waiter can bail instead of
/// blocking forever behind a worker that is itself winding down.
fn acquire_bootstrap_gate(
    cancel: &CancellationToken,
) -> Result<BootstrapPermit<'_>, BootstrapError> {
    loop {
        match BOOTSTRAP_GATE.try_lock() {
            Ok(guard) => return Ok(BootstrapPermit(guard)),
            Err(TryLockError::Poisoned(poisoned)) => {
                return Ok(BootstrapPermit(poisoned.into_inner()));
            }
            Err(TryLockError::WouldBlock) => {
                ensure_bootstrap_not_cancelled(cancel)?;
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}
/// Resolve config, init process singletons, build the model catalog.
/// The `ModelsManager` is `Clone + Send`, so callers that need a handle for the config watcher can clone it before passing it to `MvpAgent::with_models`.
pub fn bootstrap(
    cfg: &AgentConfig,
    prefetched: Option<IndexMap<String, ModelEntry>>,
) -> Result<(AgentConfig, ModelsManager), BootstrapError> {
    bootstrap_with_cancel(cfg, prefetched, &CancellationToken::new(), None)
}
/// [`bootstrap`] that stops at phase boundaries when `cancel` fires.
pub fn bootstrap_with_cancel(
    cfg: &AgentConfig,
    prefetched: Option<IndexMap<String, ModelEntry>>,
    cancel: &CancellationToken,
    boot: Option<BootstrapPrefetch>,
) -> Result<(AgentConfig, ModelsManager), BootstrapError> {
    let _permit = acquire_bootstrap_gate(cancel)?;
    ensure_bootstrap_not_cancelled(cancel)?;
    let boot_models = boot.and_then(|b| b.models);
    markd_ai_telemetry::id::prefetch_agent_id();
    markd_ai_telemetry::startup::enter(markd_ai_telemetry::startup::StartupPhase::Bootstrap);
    let cfg = cfg.clone();
    ensure_bootstrap_not_cancelled(cancel)?;
    let cfg = {
        let _timer = crate::instrumentation_timer!("startup.bootstrap.resolve_config");
        let cfg = resolve_config(&cfg);
        cfg.validate_model_filters()?;
        cfg
    };
    ensure_bootstrap_not_cancelled(cancel)?;
    {
        let _timer = crate::instrumentation_timer!("startup.bootstrap.init_process");
        init_process(&cfg);
    }
    ensure_bootstrap_not_cancelled(cancel)?;
    markd_ai_telemetry::startup::enter(markd_ai_telemetry::startup::StartupPhase::ModelCatalog);
    let models_manager = {
        let _timer = crate::instrumentation_timer!("startup.model_catalog.models_manager");
        let prefetched = prefetched.or(boot_models);
        ModelsManager::from_config(&cfg, prefetched)?
    };
    Ok((cfg, models_manager))
}
/// Prints the error to the user's real stderr (undoing any TUI redirect) and exits.
pub(crate) fn exit_on_config_error<T>(e: BootstrapError) -> T {
    markd_ai_tty_utils::restore_native_stderr();
    eprintln!("\nConfiguration error:\n\n    {e}\n");
    std::process::exit(1);
}
/// Await the startup load on this async runtime before sync bootstrap.
/// Markd has no remote settings or remote model catalog, so this only checks cancellation and returns an empty prefetch.
pub async fn resolve_boot_startup_settings(
    _cfg: &mut AgentConfig,
    cancel: &CancellationToken,
    _start_models_prefetch: bool,
) -> Result<BootstrapPrefetch, BootstrapError> {
    ensure_bootstrap_not_cancelled(cancel)?;
    Ok(BootstrapPrefetch { models: None })
}
fn resolve_config(cfg: &AgentConfig) -> AgentConfig {
    let mut cfg = cfg.clone();
    crate::config::apply_policy(&mut cfg);
    crate::util::config::sync_campaign_fields(&mut cfg);
    if cfg.storage_mode == StorageMode::Writeback {
        tracing::info!("Writeback is disabled in Markd: no remote account storage");
        cfg.storage_mode = StorageMode::Local;
    }
    if let Some(rs) = cfg.remote_settings.as_ref()
        && let Some(v) = rs.path_not_found_hints
    {
        cfg.path_not_found_hints = v;
    }
    cfg
}
/// Initialize process-level singletons (built-in metadata, telemetry).
/// `Once`-guarded: only the first call takes effect.
fn init_process(cfg: &AgentConfig) {
    use std::sync::Once;
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        markd_ai_telemetry::unified_log::set_version(markd_ai_version::VERSION);
        let limits = crate::util::limits::ProcessLimits::read();
        limits.log();
        let grok_home = crate::util::grok_home::grok_home();
        crate::builtin::extract_builtin_files(&grok_home);
        if !cfg!(test) {
            crate::builtin::purge_stale_extracted_skills(&grok_home);
        }
        crate::extensions::marketplace::purge_default_skills_installs(&grok_home);
        if cfg.resolve_official_marketplace_auto_register().value {
            crate::extensions::marketplace::ensure_official_marketplace_source(&grok_home);
        }
        let telemetry_mode = cfg.resolve_telemetry_mode();
        let trace_upload = cfg.resolve_trace_upload();
        let feedback = cfg.feature(config::Feature::Feedback);
        tracing::info!(
            telemetry = %telemetry_mode,
            trace_upload = %trace_upload,
            feedback = %feedback,
            "data capture config resolved",
        );
        update_telemetry_config(cfg);
        markd_ai_telemetry::session_ctx::log_event(limits.into_event());
    });
}
/// Apply current telemetry config. Tears down the client
/// when telemetry is disabled, so it's safe to call repeatedly.
pub fn update_telemetry_config(config: &AgentConfig) {
    let user_agent = crate::http::process_user_agent_string();
    if reqwest::header::HeaderValue::from_str(&user_agent).is_err() {
        tracing::warn!("telemetry init skipped: GROK_CLIENT_NAME yields an invalid user agent");
        return;
    }
    markd_ai_telemetry::client::init(
        config.telemetry.clone(),
        config.resolve_telemetry_mode().value,
        None,
        None,
        config.endpoints.deployment_key.clone(),
        crate::http::origin_client_info_from_env(),
        markd_ai_version::VERSION.to_owned(),
        None,
        crate::http::shared_client(),
    );
}
#[cfg(any())]
#[path = "init_tests.rs"]
mod tests;
