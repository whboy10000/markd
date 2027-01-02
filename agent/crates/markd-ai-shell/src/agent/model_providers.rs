use std::num::NonZeroU64;

use indexmap::IndexMap;

use super::config::{ConfigModelOverride, EnvKeys};
use super::config_model_override_parse::{ConfigWarning, ConfigWarningKind};
use crate::sampling::ApiBackend;
use markd_ai_sampler::AuthScheme;

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct ModelProviderConfig {
    pub base_url: Option<String>,
    pub api_base_url: Option<String>,
    pub env_key: Option<EnvKeys>,
    pub api_key: Option<String>,
    /// High-level protocol preset: `openai-chat` | `openai-responses` | `anthropic-messages`.
    /// Expands into `api_backend` + `auth_scheme` + default headers; explicit fields win.
    pub protocol: Option<String>,
    pub api_backend: Option<ApiBackend>,
    /// Auth header scheme; inherited by models that don't set their own.
    pub auth_scheme: Option<AuthScheme>,
    pub extra_headers: IndexMap<String, String>,
    /// Query parameters folded into every request URL; inherited by models.
    pub query_params: IndexMap<String, String>,
    /// Header name to environment variable; inherited by models, resolved at client build.
    pub env_http_headers: IndexMap<String, String>,
    pub context_window: Option<u64>,
    pub context_windows: Option<Vec<NonZeroU64>>,
    /// Request-body cap of this endpoint; inherited by models that set none of their own.
    pub max_request_bytes: Option<NonZeroU64>,
}

/// Expand the high-level `protocol` preset into concrete wire settings.
/// Explicit `api_backend` / `auth_scheme` / `extra_headers` set by the user always win.
fn apply_protocol_preset(provider: &mut ModelProviderConfig) {
    let Some(protocol) = provider.protocol.as_deref() else {
        return;
    };
    match protocol.trim().to_ascii_lowercase().as_str() {
        "openai-chat" | "chat_completions" | "chat" | "openai" => {
            provider
                .api_backend
                .get_or_insert(ApiBackend::ChatCompletions);
            provider.auth_scheme.get_or_insert(AuthScheme::Bearer);
        }
        "openai-responses" | "responses" => {
            provider.api_backend.get_or_insert(ApiBackend::Responses);
            provider.auth_scheme.get_or_insert(AuthScheme::Bearer);
        }
        "anthropic-messages" | "anthropic" | "messages" => {
            provider.api_backend.get_or_insert(ApiBackend::Messages);
            provider.auth_scheme.get_or_insert(AuthScheme::XApiKey);
            let has_version = provider
                .extra_headers
                .keys()
                .any(|k| k.eq_ignore_ascii_case("anthropic-version"));
            if !has_version {
                provider
                    .extra_headers
                    .insert("anthropic-version".to_string(), "2023-06-01".to_string());
            }
            if let Some(base) = provider.base_url.as_mut() {
                let mut normalized = base.trim_end_matches('/').to_string();
                if let Some(stripped) = normalized.strip_suffix("/messages").map(str::to_owned) {
                    normalized = stripped;
                }
                if !normalized.ends_with("/v1") && !normalized.ends_with("/v1beta") {
                    normalized.push_str("/v1");
                }
                *base = normalized;
            }
        }
        other => {
            tracing::warn!(protocol = %other, "unknown model_providers protocol preset; ignoring");
        }
    }
}

pub(crate) fn parse_model_providers(
    raw_config: &toml::Value,
) -> (IndexMap<String, ModelProviderConfig>, Vec<ConfigWarning>) {
    let mut providers = IndexMap::new();
    let mut warnings = Vec::new();
    let Some(section) = raw_config.get("model_providers") else {
        return (providers, warnings);
    };
    let Some(table) = section.as_table() else {
        warnings.push(ConfigWarning::model_provider_section(
            ConfigWarningKind::NotATable,
            format!(
                "`model_providers` must be a table of [model_providers.<id>] entries, got {}; \
                 all model providers ignored",
                section.type_str()
            ),
        ));
        return (providers, warnings);
    };
    for (id, value) in table {
        let mut unknown = Vec::new();
        match serde_ignored::deserialize::<_, _, ModelProviderConfig>(value.clone(), |path| {
            unknown.push(path.to_string());
        }) {
            Ok(mut provider) => {
                apply_protocol_preset(&mut provider);
                for key in unknown {
                    warnings.push(ConfigWarning::model_provider(
                        id,
                        Some(key.as_str()),
                        ConfigWarningKind::UnknownField,
                        "unrecognized key; field ignored".to_owned(),
                    ));
                }
                providers.insert(id.clone(), provider);
            }
            Err(error) => {
                warnings.push(ConfigWarning::model_provider(
                    id,
                    None,
                    ConfigWarningKind::InvalidValue,
                    format!(
                        "failed to parse ({error}); provider skipped, inheriting models \
                         resolve with defaults"
                    ),
                ));
            }
        }
    }
    (providers, warnings)
}

impl ConfigModelOverride {
    pub(crate) fn with_provider_defaults(
        &self,
        provider: &ModelProviderConfig,
        provider_id: &str,
    ) -> Self {
        let ModelProviderConfig {
            base_url,
            api_base_url,
            env_key,
            api_key,
            protocol: _,
            api_backend,
            auth_scheme,
            extra_headers,
            query_params,
            env_http_headers,
            context_window,
            context_windows,
            max_request_bytes,
        } = provider;

        let mut merged = self.clone();
        merged.model_provider = None;
        merged.base_url = merged.base_url.or_else(|| base_url.clone());
        merged.api_base_url = merged.api_base_url.or_else(|| api_base_url.clone());
        merged.api_backend = merged.api_backend.or_else(|| api_backend.clone());
        if merged.auth_scheme.is_none() {
            merged.auth_scheme = *auth_scheme;
        }
        merged.max_request_bytes = merged.max_request_bytes.or(*max_request_bytes);
        // Inherited wholesale only when the model sets none of its own.
        if merged.context_window.is_none() && merged.context_windows.is_none() {
            merged.context_window = *context_window;
            merged.context_windows = context_windows.clone();
        }
        if merged.extra_headers.is_empty() {
            merged.extra_headers = extra_headers.clone();
        }
        if merged.query_params.is_empty() {
            merged.query_params = query_params.clone();
        }
        if merged.env_http_headers.is_empty() {
            merged.env_http_headers = env_http_headers.clone();
        }
        let model_sets_own_api_key = self
            .api_key
            .as_deref()
            .is_some_and(|k| !k.trim().is_empty());
        let model_sets_own_env_key = self.env_key.as_ref().and_then(EnvKeys::primary).is_some();
        let model_has_own_auth = model_sets_own_api_key || model_sets_own_env_key;
        if !model_has_own_auth {
            merged.api_key = api_key.clone();
            merged.env_key = env_key.clone();
            let _ = provider_id;
        }
        merged
    }

    pub(crate) fn with_missing_provider(&self) -> Self {
        let mut merged = self.clone();
        merged.model_provider = None;
        merged
    }
}

