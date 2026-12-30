//! 本地服务双栈监听工具。
//!
//! 需要监听局域网 / 自定义端口的本地 HTTP 服务时，优先使用
//! [`bind_dual_stack`]：绑定 `[::]:port` 并把 `IPV6_V6ONLY` 显式设为 `false`，
//! 让同一端口同时接受 IPv6 与 IPv4（IPv4 映射地址）连接。旧系统不支持 IPv6
//! 时可用 [`bind_dual_stack_or_ipv4`] 回退到 `0.0.0.0:port`。
//!
//! 注意：仅限本机回环的内部 IPC（例如 ACP 桥接）仍应绑定 `127.0.0.1`，不要
//! 为了「双栈」把内部通道暴露到局域网。

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};
use socket2::{Domain, Protocol, Socket, Type};

/// 绑定 `[::]:port` 并关闭 `IPV6_V6ONLY`，同时接受 IPv6 与 IPv4 连接。
///
/// `port = 0` 时由系统分配空闲端口，可通过返回值的 `local_addr()` 读取。
/// 若系统禁用了 IPv6 会返回错误，需要容忍旧系统的调用方请使用
/// [`bind_dual_stack_or_ipv4`]。
pub fn bind_dual_stack(port: u16) -> io::Result<TcpListener> {
    let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
    // 显式关闭 v6only：否则绑定 :: 只接受 IPv6，IPv4 客户端会连接失败。
    socket.set_only_v6(false)?;
    socket.set_reuse_address(true)?;
    let addr = SocketAddr::from((Ipv6Addr::UNSPECIFIED, port));
    socket.bind(&addr.into())?;
    socket.listen(128)?;
    Ok(socket.into())
}

/// 优先绑定 IPv4 / IPv6 双栈；系统不支持 IPv6 时回退到 `0.0.0.0:port`。
pub fn bind_dual_stack_or_ipv4(port: u16) -> io::Result<TcpListener> {
    match bind_dual_stack(port) {
        Ok(listener) => Ok(listener),
        Err(_) => TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;
    use std::time::Duration;

    #[test]
    fn dual_stack_listener_accepts_ipv4_and_ipv6() {
        let Ok(listener) = bind_dual_stack(0) else {
            // 某些 CI 容器没有 IPv6 内核支持，跳过而不是误报失败。
            return;
        };
        let port = listener.local_addr().unwrap().port();
        assert_ne!(port, 0);
        let accept = std::thread::spawn(move || {
            let mut accepted = Vec::new();
            for _ in 0..2 {
                match listener.accept() {
                    Ok((_stream, addr)) => accepted.push(addr),
                    Err(_) => break,
                }
            }
            accepted
        });
        // IPv4 通过 ::ffff:127.0.0.1 映射连接。
        let v4 = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            Duration::from_secs(2),
        );
        assert!(v4.is_ok(), "双栈监听应接受 IPv4 回环连接: {v4:?}");
        let v6 = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv6Addr::LOCALHOST, port)),
            Duration::from_secs(2),
        );
        assert!(v6.is_ok(), "双栈监听应接受 IPv6 回环连接: {v6:?}");
        let accepted = accept.join().unwrap();
        assert_eq!(accepted.len(), 2);
        assert!(
            accepted
                .iter()
                .any(|a| a.ip().to_canonical().is_ipv4()),
            "IPv4 连接应映射为 ::ffff:a.b.c.d: {accepted:?}"
        );
        assert!(
            accepted
                .iter()
                .any(|a| a.ip().to_canonical().is_ipv6()),
            "IPv6 连接应保留原地址: {accepted:?}"
        );
    }

    #[test]
    fn fallback_listener_binds_an_ephemeral_port() {
        let listener = bind_dual_stack_or_ipv4(0).unwrap();
        assert_ne!(listener.local_addr().unwrap().port(), 0);
    }
}
