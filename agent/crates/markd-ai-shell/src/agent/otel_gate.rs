//! External-OTEL gate. Markd has no fleet policy channel, so the gate is left open.
use std::time::Duration;
pub(crate) const SETTINGS_GATE_MAX_WAIT: Duration = crate::http::SETTINGS_REAPPLY_TIMEOUT;
pub(crate) fn suppress() {
    markd_ai_telemetry::external::set_settings_gate_max_wait(SETTINGS_GATE_MAX_WAIT);
    markd_ai_telemetry::external::suppress_external_otel_until_settings();
}
pub(crate) fn open_at_startup() {
    markd_ai_telemetry::external::mark_external_otel_settings_resolved();
}
/// Retained for callers; no account identities exist, so it never re-closes the gate.
#[derive(Default)]
pub(crate) struct OtelGate {}
impl OtelGate {
    pub(crate) fn rearm_on_switch(&self, _identity: &str) {}
}
