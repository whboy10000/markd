//! IPv6 连通性自检与通用网络探测。
//!
//! 状态口径与产品文档一致：
//! - [`Ipv6Status::Enabled`]：拿到可路由 IPv6 地址，并且能连通探测目标；
//! - [`Ipv6Status::LinkLocalOnly`]：只有 `fe80::` 链路本地地址，不能访问公网 IPv6；
//! - [`Ipv6Status::Unavailable`]：没有可用 IPv6（或探测失败），当前走 IPv4。
//!
//! 探测失败永远不影响主功能；界面只做状态展示，不把「软件支持 IPv6」写成
//! 「当前已连接 IPv6」。

use std::net::{Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

/// 设置页「IPv6 检测地址」默认值（阿里公共 DNS 的 IPv6 地址，端口 443）。
pub const DEFAULT_PROBE_ENDPOINT: &str = "[2400:3200::1]:443";

/// 默认检测地址列表：单个节点被防火墙拦截时还能尝试其他节点。
pub const DEFAULT_PROBE_ENDPOINTS: &[&str] = &[
    "[2400:3200::1]:443",
    "[2400:3200:baba::1]:443",
    "[2606:4700:4700::1111]:443",
];

/// 单次 IPv6 自检的总超时。
pub const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_secs(4);

/// 当前协议栈状态（只描述 IPv6 能力，不描述具体应用连接）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ipv6Status {
    /// 有可路由 IPv6 且指定探测目标可连通。
    Enabled,
    /// 仅发现链路本地地址（fe80::），无法访问公网 IPv6。
    LinkLocalOnly,
    /// 未检测到可用 IPv6，当前使用 IPv4。
    Unavailable,
}

impl Ipv6Status {
    /// 设置页状态徽标文案。
    pub fn label(self) -> &'static str {
        match self {
            Self::Enabled => "IPv6 已启用",
            Self::LinkLocalOnly => "IPv6 未就绪（当前 IPv4）",
            Self::Unavailable => "当前使用 IPv4",
        }
    }

    /// 状态说明，不夸大当前连接情况。
    pub fn detail(self) -> &'static str {
        match self {
            Self::Enabled => "已获取可路由 IPv6 地址，并连通 IPv6 检测地址；网络功能自动优先双栈。",
            Self::LinkLocalOnly => {
                "仅检测到 fe80:: 链路本地地址，无法访问公网 IPv6；网络功能自动使用 IPv4。"
            }
            Self::Unavailable => "未检测到可用 IPv6 连接；网络功能自动使用 IPv4，不影响正常使用。",
        }
    }

    pub fn is_ready(self) -> bool {
        matches!(self, Self::Enabled)
    }
}

/// 解析单个 IPv6 探测地址：支持 `[IPv6]:port`、裸 IPv6（默认 443）、
/// `https://[IPv6]:port/path` 以及能解析出 AAAA 记录的主机名。
pub fn parse_probe_endpoint(raw: &str) -> Option<SocketAddr> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let without_scheme = raw
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(raw);
    let authority = without_scheme.split('/').next().unwrap_or("").trim();
    if authority.is_empty() {
        return None;
    }

    if let Some(rest) = authority.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let ip: Ipv6Addr = host.parse().ok()?;
        let port = match after.strip_prefix(':') {
            Some(port) if !port.is_empty() => port.parse().ok()?,
            _ => 443,
        };
        return Some(SocketAddr::new(std::net::IpAddr::V6(ip), port));
    }

    if let Ok(addr) = authority.parse::<SocketAddr>() {
        return addr.is_ipv6().then_some(addr);
    }
    if let Ok(ip) = authority.parse::<Ipv6Addr>() {
        return Some(SocketAddr::new(std::net::IpAddr::V6(ip), 443));
    }

    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) && !port.is_empty() => {
            (host, port.parse::<u16>().ok()?)
        }
        _ => (authority, 443),
    };
    if host.is_empty() {
        return None;
    }
    (host, port)
        .to_socket_addrs()
        .ok()?
        .find(|addr| addr.is_ipv6())
}

/// 根据配置生成探测目标列表。留空或使用默认值时启用内置备用列表；
/// 用户自定义时严格只测该地址，便于内网环境指向自己的节点。
pub fn probe_targets(raw: &str) -> Vec<SocketAddr> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == DEFAULT_PROBE_ENDPOINT {
        DEFAULT_PROBE_ENDPOINTS
            .iter()
            .filter_map(|endpoint| parse_probe_endpoint(endpoint))
            .collect()
    } else {
        parse_probe_endpoint(trimmed).into_iter().collect()
    }
}

/// 枚举本机非回环 IPv6 地址（包含链路本地 fe80::，供状态区分用）。
pub fn local_ipv6_addresses() -> Vec<Ipv6Addr> {
    let Ok(interfaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    interfaces
        .into_iter()
        .filter_map(|iface| match iface.addr {
            if_addrs::IfAddr::V6(v6) => Some(v6.ip),
            if_addrs::IfAddr::V4(_) => None,
        })
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
        .collect()
}

/// 纯函数分类：便于测试各种地址组合，不依赖真实网络。
pub fn classify_ipv6(local: &[Ipv6Addr], probe_ok: bool) -> Ipv6Status {
    if probe_ok {
        return Ipv6Status::Enabled;
    }
    let has_routable = local.iter().any(|ip| {
        !ip.is_loopback() && !ip.is_unspecified() && !ip.is_unicast_link_local()
    });
    let has_link_local = local.iter().any(|ip| ip.is_unicast_link_local());
    if !has_routable && has_link_local {
        Ipv6Status::LinkLocalOnly
    } else {
        Ipv6Status::Unavailable
    }
}

/// 检测当前机器的 IPv6 可用性。可能阻塞（DNS / TCP），调用方应放在后台线程。
pub fn probe_ipv6(raw_endpoint: &str) -> Ipv6Status {
    probe_ipv6_with_timeout(raw_endpoint, DEFAULT_PROBE_TIMEOUT)
}

/// 与 [`probe_ipv6`] 相同，可指定总超时（测试或调用方自定义）。
pub fn probe_ipv6_with_timeout(raw_endpoint: &str, total_timeout: Duration) -> Ipv6Status {
    let local = local_ipv6_addresses();
    let targets = probe_targets(raw_endpoint);
    let probe_ok = probe_ipv6_targets(&targets, total_timeout);
    classify_ipv6(&local, probe_ok)
}

/// 依次尝试 IPv6 探测目标，总耗时不超过 `total_timeout`。
pub fn probe_ipv6_targets(targets: &[SocketAddr], total_timeout: Duration) -> bool {
    let deadline = Instant::now() + total_timeout;
    for addr in targets.iter().filter(|addr| addr.is_ipv6()) {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let per_target = (deadline - now).min(Duration::from_secs(2));
        if TcpStream::connect_timeout(addr, per_target).is_ok() {
            return true;
        }
    }
    false
}

/// 双栈网络可用性探测目标：IPv4 / IPv6 交错排列，任何一样能连通即视为有网。
pub fn network_probe_targets() -> Vec<SocketAddr> {
    // IPv4 放在每组前面：绝大多数网络 IPv4 可达，避免常见「有 IPv6 路由但
    // 实际不通」的环境给上传前探测增加 600ms；纯 IPv6 环境 IPv4 连接通常
    // 立刻报不可达，最多多等一次 600ms 就能命中后面的 IPv6 目标。
    const TARGETS: &[&str] = &[
        "223.5.5.5:443",
        "[2400:3200::1]:443",
        "223.6.6.6:443",
        "[2400:3200:baba::1]:443",
        "1.1.1.1:443",
        "[2606:4700:4700::1111]:443",
        "114.114.114.114:53",
    ];
    TARGETS
        .iter()
        .filter_map(|target| {
            if let Some(v6) = parse_probe_endpoint(target) {
                return Some(v6);
            }
            target.parse::<SocketAddr>().ok()
        })
        .collect()
}

/// 探测任意目标是否可建立 TCP 连接；用于「当前是否有网」判断。
pub fn probe_any_address(addrs: &[SocketAddr], timeout: Duration) -> bool {
    addrs
        .iter()
        .any(|addr| TcpStream::connect_timeout(addr, timeout).is_ok())
}

/// 当前是否有可用网络（IPv4 或 IPv6 任一可达）。纯 IPv6 环境不会再误判离线。
pub fn network_available() -> bool {
    probe_any_address(&network_probe_targets(), Duration::from_millis(600))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn v6(s: &str) -> Ipv6Addr {
        s.parse().unwrap()
    }

    #[test]
    fn parses_bracketed_and_bare_ipv6_endpoints() {
        assert_eq!(
            parse_probe_endpoint("[2400:3200::1]:443"),
            Some(SocketAddr::new(v6("2400:3200::1").into(), 443))
        );
        assert_eq!(
            parse_probe_endpoint("2400:3200::1"),
            Some(SocketAddr::new(v6("2400:3200::1").into(), 443))
        );
        assert_eq!(
            parse_probe_endpoint("https://[2400:3200::1]:8443/health"),
            Some(SocketAddr::new(v6("2400:3200::1").into(), 8443))
        );
        // 明确拒绝 IPv4，避免用户填错地址却显示「IPv6 已启用」。
        assert_eq!(parse_probe_endpoint("https://223.5.5.5:443"), None);
        assert_eq!(parse_probe_endpoint("127.0.0.1:443"), None);
        assert_eq!(parse_probe_endpoint(""), None);
    }

    #[test]
    fn default_probe_uses_fallback_list_and_custom_uses_one_target() {
        let default_targets = probe_targets("");
        assert_eq!(default_targets.len(), DEFAULT_PROBE_ENDPOINTS.len());
        assert!(default_targets.iter().all(SocketAddr::is_ipv6));

        let custom = probe_targets("[2400:3200::2]:8443");
        assert_eq!(
            custom,
            vec![SocketAddr::new(v6("2400:3200::2").into(), 8443)]
        );
    }

    #[test]
    fn status_distinguishes_public_link_local_and_unavailable() {
        let global = v6("2408:8207:1234::1");
        let link_local = v6("fe80::1");
        let loopback = v6("::1");

        assert_eq!(
            classify_ipv6(&[global], true),
            Ipv6Status::Enabled,
            "探测成功应显示 IPv6 已启用"
        );
        assert_eq!(
            classify_ipv6(&[link_local], false),
            Ipv6Status::LinkLocalOnly,
            "只有 fe80:: 不能显示已启用"
        );
        assert_eq!(
            classify_ipv6(&[global, link_local], false),
            Ipv6Status::Unavailable,
            "有可路由地址但探测失败，说明当前没有可用 IPv6"
        );
        assert_eq!(
            classify_ipv6(&[loopback], false),
            Ipv6Status::Unavailable,
            "只有回环地址不能算可用 IPv6"
        );
        assert_eq!(classify_ipv6(&[], false), Ipv6Status::Unavailable);
        assert_eq!(
            classify_ipv6(&[], true),
            Ipv6Status::Enabled,
            "路由可用但枚举不到本地地址时，以实测连通结果为准"
        );
    }

    #[test]
    fn probe_targets_accepts_localhost_ipv6_listener() {
        let Ok(listener) = std::net::TcpListener::bind((Ipv6Addr::LOCALHOST, 0)) else {
            return;
        };
        let addr = listener.local_addr().unwrap();
        assert!(probe_ipv6_targets(&[addr], Duration::from_millis(400)));
        drop(listener);
        assert!(!probe_ipv6_targets(&[addr], Duration::from_millis(200)));
    }

    #[test]
    fn probe_rejects_ipv4_target_even_if_listener_accepts() {
        let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        assert!(
            !probe_ipv6_targets(&[addr], Duration::from_millis(300)),
            "IPv6 自检不能把 IPv4 连接当成 IPv6 可用"
        );
    }

    #[test]
    fn network_probe_detects_local_listener_over_v4_and_v6() {
        let v4 = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        assert!(probe_any_address(
            &[v4.local_addr().unwrap()],
            Duration::from_millis(300)
        ));
        if let Ok(v6_listener) = std::net::TcpListener::bind((Ipv6Addr::LOCALHOST, 0)) {
            assert!(probe_any_address(
                &[v6_listener.local_addr().unwrap()],
                Duration::from_millis(300)
            ));
        }
        assert!(!probe_any_address(&[], Duration::from_millis(50)));
    }
}
