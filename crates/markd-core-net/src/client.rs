//! 出站 HTTP 统一配置：显式 IPv4 / IPv6 双栈 + 短建连超时。
//!
//! ureq 3.x 的默认 `IpFamily::Any` 已经会解析 A / AAAA 并逐地址回退，这里把
//! 策略显式写死，避免未来依赖升级改变默认值；同时把单地址建连超时压到
//! [`DEFAULT_CONNECT_TIMEOUT`]，当 IPv6 路由黑洞时能较快回退到 IPv4。
//! 这相当于「顺序 Happy Eyeballs」，不依赖并行建连，跨平台行为一致。

use std::time::Duration;

/// 单个地址的建连超时。文档建议 2～3 秒；取 3 秒兼顾慢网络与回退速度。
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// 构造带双栈策略的 ureq [`ureq::Agent`]。
///
/// 业务代码通常直接用 [`crate::dual_stack_builder!`] 宏以便继续链式设置
/// `timeout_global` / `proxy` / `http_status_as_error` 等选项；这里提供一个
/// 现成的默认 Agent 方便脚本或测试使用。
pub fn dual_stack_agent() -> ureq::Agent {
    crate::dual_stack_builder!().build().into()
}

/// 构造带双栈策略、指定全局超时的 ureq Agent。
pub fn dual_stack_agent_with_timeout(timeout: Duration) -> ureq::Agent {
    crate::dual_stack_builder!()
        .timeout_global(Some(timeout))
        .build()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ureq::config::IpFamily;

    #[test]
    fn default_agent_is_explicitly_dual_stack() {
        let agent = dual_stack_agent();
        assert_eq!(agent.config().ip_family(), IpFamily::Any);
    }

    #[test]
    fn builder_macro_keeps_caller_overrides() {
        let agent: ureq::Agent = crate::dual_stack_builder!()
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .into();
        assert_eq!(agent.config().ip_family(), IpFamily::Any);
        assert!(agent.config().http_status_as_error());
    }
}
