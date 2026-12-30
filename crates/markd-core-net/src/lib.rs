//! Markd 的双栈网络基础层。
//!
//! 目标不是把软件切成「只支持 IPv6」，而是让所有网络功能在 IPv4 / IPv6
//! 双栈环境下都能正常工作：
//! - 出站 HTTP 统一走显式 `IpFamily::Any` + 短建连超时，IPv6 不通时快速回退 IPv4；
//! - 本地监听提供 `bind_dual_stack`（`[::]:port` + `IPV6_V6ONLY=0`）；
//! - IPv6 状态自检区分「可用 / 仅链路本地 / 当前 IPv4」，设置页展示且可配置探测地址；
//! - 通用联网探测同时覆盖 IPv4 与 IPv6 目标，避免纯 IPv6 环境被误判离线。

pub mod client;
pub mod listen;
pub mod probe;

pub use client::{
    DEFAULT_CONNECT_TIMEOUT, dual_stack_agent, dual_stack_agent_with_timeout,
};
pub use listen::{bind_dual_stack, bind_dual_stack_or_ipv4};
pub use probe::{
    DEFAULT_PROBE_ENDPOINT, DEFAULT_PROBE_ENDPOINTS, DEFAULT_PROBE_TIMEOUT, Ipv6Status,
    classify_ipv6, local_ipv6_addresses, network_available, parse_probe_endpoint,
    probe_any_address, probe_ipv6, probe_ipv6_targets, probe_ipv6_with_timeout, probe_targets,
};

/// 构造显式双栈的 ureq 客户端配置构建器。
///
/// ureq 的 `ConfigBuilder` 带 typestate 泛型，外部难以独立命名返回类型，因此用宏
/// 把「显式 IPv4/IPv6 + 3 秒建连超时」固化下来；调用方仍可继续链式设置
/// `timeout_global` / `proxy` / `http_status_as_error` 等选项。
///
/// 用法：
/// ```ignore
/// let agent: ureq::Agent = markd_core_net::dual_stack_builder!()
///     .timeout_global(Some(std::time::Duration::from_secs(10)))
///     .build()
///     .into();
/// ```
#[macro_export]
macro_rules! dual_stack_builder {
    () => {
        ureq::Agent::config_builder()
            .ip_family(ureq::config::IpFamily::Any)
            .timeout_connect(Some($crate::DEFAULT_CONNECT_TIMEOUT))
    };
}
