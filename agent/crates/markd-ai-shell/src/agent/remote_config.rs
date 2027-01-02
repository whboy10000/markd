//! Local model catalog: resolution and selection from config.toml `[model.*]` plus built-in defaults.

mod manager;
mod resolution;
pub(crate) mod task_model_policy;

pub(crate) use manager::ModelsManager;
pub(crate) use resolution::{
    CatalogSource, allowlist_denied_message, allowlist_excludes_all_message,
    allowlist_matches_nothing, available_models, fallback_model_id, models_endpoint_empty_message,
    resolve_catalog_key, resolve_default_model, resolve_model_catalog,
    selectable_catalog_key_for_persisted, validate_selectable,
};

use globset::{Glob, GlobSet, GlobSetBuilder};
use indexmap::IndexMap;

use crate::agent::config::{self, ModelEntry};

/// Compile a filter list (`Ok(None)` for `None`/empty). Fails **closed**: an invalid pattern returns `Err` listing every bad one.
#[derive(Clone)]
pub(crate) struct ModelGlobSet(GlobSet);

impl ModelGlobSet {
    pub(crate) fn compile(patterns: Option<&[String]>) -> Result<Option<Self>, Vec<String>> {
        let patterns = match patterns {
            Some(patterns) if !patterns.is_empty() => patterns,
            Some(_) | None => return Ok(None),
        };

        let mut builder = GlobSetBuilder::new();
        let mut invalid = Vec::new();
        for pattern in patterns {
            match Glob::new(pattern) {
                Ok(glob) => {
                    builder.add(glob);
                }
                Err(_) => invalid.push(pattern.clone()),
            }
        }

        if !invalid.is_empty() {
            return Err(invalid);
        }
        builder
            .build()
            .map(|set| Some(Self(set)))
            .map_err(|error| vec![error.to_string()])
    }

    pub(crate) fn matches(&self, key: &str, model: &str) -> bool {
        self.0.is_match(key) || self.0.is_match(model)
    }

    pub(crate) fn matches_model(&self, model: &str) -> bool {
        self.0.is_match(model)
    }
}

pub(crate) fn task_model_error_for_catalog(
    requested: &str,
    available: &IndexMap<String, ModelEntry>,
    is_session_auth: bool,
) -> Option<String> {
    let is_available = |entry: &ModelEntry| entry.info.is_picker_eligible(is_session_auth);
    if config::find_model_by_id(available, requested).is_some_and(&is_available) {
        return None;
    }

    let mut slugs = available
        .iter()
        .filter(|(_, entry)| is_available(entry))
        .map(|(slug, _)| slug.as_str())
        .collect::<Vec<_>>();
    slugs.sort_unstable();
    let guidance = if slugs.is_empty() {
        "No valid model slugs are currently available. Omit `model` to inherit the parent model."
            .to_string()
    } else {
        format!(
            "Valid model slugs: {}. Omit `model` to inherit the parent model.",
            slugs.join(", ")
        )
    };
    Some(format!("Unknown Task.model slug '{requested}'. {guidance}"))
}
