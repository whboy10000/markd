//! In-memory model catalog: resolution and selection, built only from local config.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use indexmap::IndexMap;
use parking_lot::RwLock;

use agent_client_protocol as acp;

use super::{
    allowlist_excludes_all_message, allowlist_matches_nothing, available_models,
    fallback_model_id, resolve_catalog_key, resolve_default_model, resolve_model_catalog,
    task_model_error_for_catalog, validate_selectable,
};
use crate::agent::config::{self, ModelEntry, resolve_credentials, sampling_config_for_model};
use crate::agent::remote_config::task_model_policy::{
    CatalogAuthority, EligibleTaskModel, TaskModelCatalogSnapshot,
};
use crate::sampling::SamplerConfig as SamplingConfig;
use markd_ai_sampling_types::{ReasoningEffort, ReasoningEffortOption};

#[derive(Clone)]
pub struct ModelsManager {
    inner: Arc<Inner>,
}

struct Inner {
    models: RwLock<IndexMap<String, ModelEntry>>,
    current_model_id: RwLock<acp::ModelId>,
    current_reasoning_effort: RwLock<Option<ReasoningEffort>>,
    cfg: RwLock<config::Config>,
    gateway: RwLock<Option<markd_ai_acp_lib::AcpAgentGatewaySender>>,
    /// Model-switch signal: a generation counter bumped when the current model id changes.
    model_switch_watch: tokio::sync::watch::Sender<u64>,
    /// Set once the user explicitly picks a model (`/model`); guards the default reselect from clobbering that choice.
    user_selected_model: AtomicBool,
}

impl Default for ModelsManager {
    fn default() -> Self {
        let cfg = config::Config::default();
        let models = resolve_model_catalog(&cfg, None);
        Self::new(None, models, acp::ModelId::new("default"), cfg)
    }
}

impl ModelsManager {
    pub(crate) fn new(
        _prefetched: Option<IndexMap<String, ModelEntry>>,
        models: IndexMap<String, ModelEntry>,
        current_model_id: acp::ModelId,
        cfg: config::Config,
    ) -> Self {
        let current_reasoning_effort = cfg.models.default_reasoning_effort;
        ModelsManager {
            inner: Arc::new(Inner {
                models: RwLock::new(models),
                current_model_id: RwLock::new(current_model_id),
                current_reasoning_effort: RwLock::new(current_reasoning_effort),
                cfg: RwLock::new(cfg),
                gateway: RwLock::new(None),
                model_switch_watch: tokio::sync::watch::channel(0u64).0,
                user_selected_model: AtomicBool::new(false),
            }),
        }
    }

    pub(crate) fn subscribe_model_switch(&self) -> tokio::sync::watch::Receiver<u64> {
        self.inner.model_switch_watch.subscribe()
    }

    /// Cheap snapshot of the current model-switch generation, for the laziness-check poll loop.
    pub(crate) fn model_switch_generation(&self) -> u64 {
        *self.inner.model_switch_watch.borrow()
    }

    /// With no models available, the current model is [`fallback_model_id`].
    pub(crate) fn from_config(
        cfg: &config::Config,
        prefetched_models: Option<IndexMap<String, ModelEntry>>,
    ) -> Result<Self, String> {
        let has_prefetched = prefetched_models.is_some();
        let catalog = resolve_model_catalog(cfg, prefetched_models);

        if has_prefetched {
            validate_selectable(cfg, &catalog)?;
        }

        let (current_model_key, _current_model, model_source) =
            resolve_default_model(cfg, &catalog, false);

        tracing::info!(
            model_id = %current_model_key,
            source = %model_source,
            "default model resolved"
        );

        let current_model_id = acp::ModelId::new(Arc::from(current_model_key));

        Ok(Self::new(
            None,
            catalog,
            current_model_id,
            cfg.clone(),
        ))
    }

    pub(crate) fn set_gateway(&self, gateway: markd_ai_acp_lib::AcpAgentGatewaySender) {
        *self.inner.gateway.write() = Some(gateway);
    }

    /// Swap config, rebuild catalog, and reselect the model.
    pub(crate) fn apply_config(&self, new_config: config::Config) {
        if let Err(e) = new_config.validate_model_filters() {
            tracing::error!(error = %e, "ignoring config reload: invalid model filters");
            return;
        }
        let new_catalog = resolve_model_catalog(&new_config, None);
        let old_preferred = self.inner.cfg.read().models.default.clone();
        let new_preferred = new_config.models.default.clone();
        *self.inner.cfg.write() = new_config.clone();
        *self.inner.models.write() = new_catalog;

        let preferred_changed = new_preferred != old_preferred && new_preferred.is_some();
        if preferred_changed {
            self.reselect_default_model(&new_config);
        } else {
            self.reselect_current_model_if_missing(&new_config);
        }

        self.notify_models_updated();
    }

    /// [`Self::apply_config`] plus an unconditional default re-resolve.
    pub(crate) fn apply_config_reselecting_default(&self, new_config: config::Config) {
        self.apply_config(new_config.clone());
        self.reselect_default_model(&new_config);
        self.notify_models_updated();
    }

    pub fn models(&self) -> IndexMap<String, ModelEntry> {
        self.inner.models.read().clone()
    }

    /// One name without cloning the catalog, for callers on a hot path.
    pub fn display_name(&self, id: &str) -> Option<String> {
        self.inner
            .models
            .read()
            .get(id)
            .and_then(|entry| entry.info.name.clone())
    }

    pub fn endpoints(&self) -> config::EndpointsConfig {
        self.inner.cfg.read().endpoints.clone()
    }

    /// Markd agents never fetch a remote model list; the catalog is local.
    pub(crate) fn is_models_fetch_enabled(&self) -> bool {
        false
    }

    fn is_session_auth(&self) -> bool {
        false
    }

    /// The picker projection of the catalog (`ModelInfo::is_picker_eligible`) in ACP wire form.
    pub fn available(&self) -> IndexMap<acp::ModelId, acp::ModelInfo> {
        available_models(&self.inner.models.read(), false)
    }

    pub(crate) fn task_model_error(&self, requested: &str) -> Option<String> {
        let models = self.inner.models.read();
        task_model_error_for_catalog(requested, &models, false)
    }

    pub(crate) fn task_model_catalog_snapshot(
        &self,
        _remote_fetch_enabled: bool,
    ) -> TaskModelCatalogSnapshot {
        let models = self.inner.models.read();
        TaskModelCatalogSnapshot {
            eligible: models
                .iter()
                .filter(|(_, e)| e.info.is_picker_eligible(false))
                .map(|(id, e)| EligibleTaskModel {
                    id: id.clone(),
                    model_family: e.info.model_family.clone(),
                })
                .collect(),
            authority: CatalogAuthority::Complete,
        }
    }

    pub fn current_model_id(&self) -> acp::ModelId {
        self.inner.current_model_id.read().clone()
    }

    pub(crate) fn set_current_model_id(&self, id: acp::ModelId) {
        self.inner
            .user_selected_model
            .store(true, Ordering::Relaxed);
        self.set_current_model_id_internal(id);
    }

    fn set_current_model_id_internal(&self, id: acp::ModelId) {
        let changed = {
            let mut cur = self.inner.current_model_id.write();
            let changed = *cur != id;
            *cur = id;
            changed
        };
        if changed {
            self.inner
                .model_switch_watch
                .send_modify(|generation| *generation += 1);
        }
    }

    /// Per-model Layer-3 LazinessDetector config for `model_id` (disabled default when absent).
    pub(crate) fn laziness_detector_for(
        &self,
        model_id: &str,
    ) -> config::LazinessDetectorPerModelConfig {
        self.inner
            .models
            .read()
            .get(model_id)
            .map(|e| e.info().laziness_detector.clone())
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn insert_test_entry(&self, id: impl Into<String>, entry: ModelEntry) {
        self.inner.models.write().insert(id.into(), entry);
    }

    #[cfg(test)]
    pub(crate) fn settle_first_catalog_for_tests(&self, _ready: bool) {}

    pub(crate) fn current_reasoning_effort(&self) -> Option<ReasoningEffort> {
        *self.inner.current_reasoning_effort.read()
    }

    pub(crate) fn set_current_reasoning_effort(&self, effort: Option<ReasoningEffort>) {
        *self.inner.current_reasoning_effort.write() = effort;
    }

    /// Run `f` on the [`ModelEntry`] for `model_id` (catalog key or wire name); `None` if absent.
    fn with_catalog_entry<T>(&self, model_id: &str, f: impl FnOnce(&ModelEntry) -> T) -> Option<T> {
        let models = self.inner.models.read();
        let key = resolve_catalog_key(&models, &acp::ModelId::new(model_id))?;
        models.get(key.0.as_ref()).map(f)
    }

    /// Whether `model_id` is served by the same endpoint and backend as a config already built for another model.
    pub(crate) fn model_shares_route(
        &self,
        model_id: &str,
        base_url: &str,
        api_backend: &markd_ai_sampling_types::ApiBackend,
    ) -> bool {
        let base_url = base_url.trim_end_matches('/');
        self.with_catalog_entry(model_id, |e| {
            !e.has_own_credentials()
                && e.info().api_backend == *api_backend
                && (e.info().base_url.trim_end_matches('/') == base_url
                    || e.api_base_url
                        .as_deref()
                        .is_some_and(|u| u.trim_end_matches('/') == base_url))
        })
        .unwrap_or(false)
    }

    pub(crate) fn model_supports_reasoning_effort(&self, model_id: &str) -> bool {
        self.with_catalog_entry(model_id, |e| e.info().supports_reasoning_effort)
            .unwrap_or(false)
    }

    /// Looks `model_id` up in the catalog, then returns the id that model sends at this effort.
    pub(crate) fn model_for_effort(
        &self,
        model_id: &str,
        effort: ReasoningEffort,
    ) -> Option<String> {
        self.with_catalog_entry(model_id, |e| e.info().model_at(effort).to_string())
    }

    pub(crate) fn model_default_reasoning_effort(&self, model_id: &str) -> Option<ReasoningEffort> {
        self.with_catalog_entry(model_id, |e| e.info().reasoning_effort)
            .flatten()
    }

    /// The raw catalog `reasoning_efforts` list for `model_id` with no fallback.
    pub(crate) fn model_reasoning_efforts(&self, model_id: &str) -> Vec<ReasoningEffortOption> {
        self.with_catalog_entry(model_id, |e| e.info().reasoning_efforts.clone())
            .unwrap_or_default()
    }

    pub(crate) fn model_supports_reasoning_effort_value(
        &self,
        model_id: &str,
        effort: ReasoningEffort,
    ) -> bool {
        let options = self.model_reasoning_efforts(model_id);
        if options.is_empty() {
            return self.model_supports_reasoning_effort(model_id)
                && matches!(
                    effort,
                    ReasoningEffort::Low
                        | ReasoningEffort::Medium
                        | ReasoningEffort::High
                        | ReasoningEffort::Xhigh
                );
        }
        options.iter().any(|option| option.value == effort)
    }

    pub(crate) fn model_supports_context_window(
        &self,
        model_id: &str,
        window: std::num::NonZeroU64,
    ) -> bool {
        self.with_catalog_entry(model_id, |e| e.info().supports_context_window(window))
            .unwrap_or(false)
    }

    pub(crate) fn model_supports_backend_search(&self, model_id: &str) -> bool {
        self.inner
            .models
            .read()
            .get(model_id)
            .map(|e| e.info().supports_backend_search)
            .unwrap_or(false)
    }

    pub(crate) fn model_compactions_remaining(
        &self,
        model_id: &str,
    ) -> Option<markd_ai_sampling_types::CompactionsRemaining> {
        self.inner
            .models
            .read()
            .get(model_id)
            .and_then(|e| e.info().compactions_remaining)
    }

    pub(crate) fn model_compaction_at_tokens(
        &self,
        model_id: &str,
    ) -> Option<markd_ai_sampling_types::CompactionAtTokens> {
        self.inner
            .models
            .read()
            .get(model_id)
            .and_then(|e| e.info().compaction_at_tokens)
    }

    /// Catalog opt-in to display the served-checkpoint fingerprint for this model.
    pub(crate) fn model_show_model_fingerprint(&self, model_id: &str) -> bool {
        self.with_catalog_entry(model_id, |e| e.info().show_model_fingerprint)
            .unwrap_or(false)
    }

    pub(crate) fn prompt_suggest_model_pin(&self) -> crate::config::PromptSuggestModelPin {
        self.inner.cfg.read().prompt_suggest_model_pin.clone()
    }

    /// The catalog key `model_id` resolves to, as a config key or a routing slug.
    pub(crate) fn catalog_key(&self, model_id: &str) -> Option<acp::ModelId> {
        resolve_catalog_key(
            &self.inner.models.read(),
            &acp::ModelId::new(model_id),
        )
    }

    /// Whether `model_id` resolves in the current catalog, as a config key or a routing slug.
    pub(crate) fn model_in_catalog(&self, model_id: &str) -> bool {
        self.catalog_key(model_id).is_some()
    }

    /// The catalog is always local and synchronously resolved, so it is instantly ready.
    pub(crate) async fn wait_for_first_catalog(&self, _remote_fetch_enabled: bool) -> bool {
        true
    }

    pub(crate) async fn refresh_if_new_etag(&self, _etag: String) {}

    /// Auth identity no longer changes (no login), so there is nothing to invalidate.
    pub(crate) async fn on_auth_changed(&self) {}

    fn notify_models_updated(&self) {
        let available = self.available();
        let current = self.current_model_id();
        let count = available.len();
        markd_ai_telemetry::unified_log::info(
            "model catalog: notifying clients",
            None,
            Some(serde_json::json!({
                "model_count": count,
                "current_model_id": current.0.as_ref(),
            })),
        );
        if let Some(ref gw) = *self.inner.gateway.read() {
            let model_state =
                acp::SessionModelState::new(current, available.values().cloned().collect());
            if let Ok(params) = serde_json::value::to_raw_value(&model_state) {
                gw.forward_fire_and_forget(acp::ExtNotification::new(
                    "x.ai/models/update",
                    params.into(),
                ));
            }
        }
    }

    /// The catalog is local; there is no disk cache to reload.
    pub(crate) fn reload_from_disk_cache(&self) {}

    /// The catalog is local; there is nothing to refresh in the background.
    pub fn spawn_background_refresh(&self) {}

    /// No auth tokens exist to watch.
    pub fn start_auth_refresh_watcher(&self, _notify: Arc<tokio::sync::Notify>) {}

    /// Build a `SamplingConfig` from the current model.
    pub fn sampling_config(&self) -> SamplingConfig {
        let config = self.inner.cfg.read().clone();
        let current_model_id = self.current_model_id();
        let all_models = self.models();
        let fallback;
        let current_model = match all_models
            .get(current_model_id.0.as_ref())
            .or_else(|| all_models.values().next())
        {
            Some(m) => m,
            None => {
                let current = Some(current_model_id.0.as_ref()).filter(|id| !id.is_empty());
                let default_id = fallback_model_id(&config, current);
                tracing::warn!(model = %default_id, "no models available in catalog; using the fallback model id");
                fallback = ModelEntry::fallback(&default_id, &config.endpoints);
                &fallback
            }
        };

        let credentials = resolve_credentials(current_model);

        sampling_config_for_model(
            current_model,
            credentials,
            config.endpoints.alpha_test_key.clone(),
            config.client_version.clone(),
            None,
            None,
        )
    }

    pub fn allowlist_excludes_all(&self) -> bool {
        let cfg = self.inner.cfg.read();
        allowlist_matches_nothing(&cfg, &self.inner.models.read())
    }

    /// The message that stops a prompt because no model can serve it, or `None`.
    pub(crate) async fn prompt_block_message(&self) -> Option<String> {
        if self.allowlist_excludes_all() {
            return Some(allowlist_excludes_all_message(&self.inner.cfg.read()));
        }
        None
    }

    /// Re-pick the default when the current model is gone or unselectable.
    fn reselect_current_model_if_missing(&self, config: &config::Config) {
        let current = self.inner.current_model_id.read().clone();
        let user_selected = self.inner.user_selected_model.load(Ordering::Relaxed);
        let needs_reselection = {
            let models = self.inner.models.read();
            match models.get(current.0.as_ref()) {
                None => true,
                Some(entry) => !entry.info.user_selectable || (!user_selected && !entry.info.visible_for_auth(false)),
            }
        };
        if !needs_reselection {
            return;
        }
        let (key, _, source) = {
            let models = self.inner.models.read();
            resolve_default_model(config, &models, false)
        };
        let new_id = acp::ModelId::new(Arc::from(key));
        tracing::info!(
            old = %current.0, new = %new_id.0, source = %source,
            "current model not in new catalog, reselecting default"
        );
        self.set_current_model_id_internal(new_id);
    }

    fn reselect_default_model(&self, config: &config::Config) {
        let (key, _, source) = {
            let models = self.inner.models.read();
            resolve_default_model(config, &models, false)
        };
        let new_id = acp::ModelId::new(Arc::from(key));
        let current = self.inner.current_model_id.read().clone();
        if current.0.as_ref() != new_id.0.as_ref() {
            tracing::info!(
                old = %current.0, new = %new_id.0, source = %source,
                "re-resolved default model after catalog populated"
            );
            self.set_current_model_id_internal(new_id);
        }
    }
}
