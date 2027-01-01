use std::path::Path;

use markd_ai_permission_rules::managed_policy::ManagedSettings;

/// The disabled-hooks file under `grok_home` plus the `allow_managed_hooks_only` pin of `managed`.
pub fn disabled_hooks_snapshot(
    managed: &ManagedSettings,
    grok_home: Option<&Path>,
) -> markd_ai_hooks::trust::DisabledHooks {
    markd_ai_hooks::trust::DisabledHooks::load(grok_home, managed.non_managed_hooks.is_disabled())
}
