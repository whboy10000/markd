//! 极简 Chrome DevTools Protocol 客户端，只实现无头打印 PDF 所需的子集。
//!
//! 命令行 `--print-to-pdf` 无法自定义页眉 / 页脚模板（以及页码 `<span class="pageNumber">`），
//! 而 CDP 的 `Page.printToPDF` 原生支持页眉页脚、页码、纸张、方向、页边距与缩放。
//! 这里用标准库直接说 `ws://127.0.0.1`，不引入 WebSocket / HTTP 客户端依赖。

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// `Page.printToPDF` 的排版参数；单位为英寸（CDP 协议规定）。
#[derive(Clone, Debug)]
pub(crate) struct PrintParams {
    pub header_template: String,
    pub footer_template: String,
    pub margin_top: f64,
    pub margin_bottom: f64,
    pub margin_left: f64,
    pub margin_right: f64,
    pub paper_width: f64,
    pub paper_height: f64,
    pub landscape: bool,
    pub scale: f64,
    pub print_background: bool,
}

/// 保证无论成功、失败还是取消，临时 headless 浏览器都会被回收。
struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// 启动 headless 浏览器，通过 CDP 打印 `html_path` 并返回 PDF 字节。
pub(crate) fn print_to_pdf(
    engine: &str,
    profile_dir: &Path,
    html_url: &str,
    params: &PrintParams,
    is_cancelled: &impl Fn() -> bool,
) -> Result<Vec<u8>, String> {
    let child = Command::new(engine)
        .arg("--headless")
        .arg("--disable-gpu")
        .arg("--no-sandbox")
        .arg("--remote-debugging-port=0")
        .arg("--remote-allow-origins=*")
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-extensions")
        .arg("--disable-background-networking")
        .arg("about:blank")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("启动浏览器调试端口失败（{engine}）：{e}"))?;
    let mut guard = ChildGuard(child);

    let port = wait_for_port(profile_dir, &mut guard.0, is_cancelled)?;
    if is_cancelled() {
        return Err(crate::pdf::CANCELLED.to_string());
    }
    let ws_url = fetch_page_ws_url(port)?;
    let mut ws = WebSocket::connect(&ws_url)?;

    // 1. 开启 Page 域并导航到临时 HTML。
    ws.call(1, "Page.enable", "{}", is_cancelled)?;
    ws.call(
        2,
        "Page.navigate",
        &format!(r#"{{"url":{}}}"#, json_string(html_url)),
        is_cancelled,
    )?;
    // 等待页面真正加载完再打印，否则图片 / 样式可能还没就绪。
    wait_for_load(&mut ws, is_cancelled)?;

    // 2. 调用 Page.printToPDF，让浏览器把排版后的 PDF 以 base64 返回。
    let print_params = format!(
        concat!(
            "{{\"displayHeaderFooter\":{display_hf},",
            "\"headerTemplate\":{header},\"footerTemplate\":{footer},",
            "\"marginTop\":{mt},\"marginBottom\":{mb},\"marginLeft\":{ml},\"marginRight\":{mr},",
            "\"paperWidth\":{pw},\"paperHeight\":{ph},\"landscape\":{landscape},",
            "\"scale\":{scale},\"printBackground\":{bg},",
            "\"preferCSSPageSize\":false,\"generateDocumentOutline\":true}}"
        ),
        display_hf = !params.header_template.is_empty() || !params.footer_template.is_empty(),
        header = json_string(&params.header_template),
        footer = json_string(&params.footer_template),
        mt = params.margin_top,
        mb = params.margin_bottom,
        ml = params.margin_left,
        mr = params.margin_right,
        pw = params.paper_width,
        ph = params.paper_height,
        landscape = params.landscape,
        scale = params.scale,
        bg = params.print_background,
    );
    let response = ws.call(3, "Page.printToPDF", &print_params, is_cancelled)?;
    let encoded = extract_base64(&response)
        .ok_or_else(|| "浏览器未返回 PDF 数据，请重试或检查浏览器版本。".to_string())?;
    base64::Engine::decode(&base64::engine::general_purpose::STANDARD, encoded)
        .map_err(|e| format!("解码浏览器返回的 PDF 失败：{e}"))
}

/// 轮询 `<profile>/DevToolsActivePort` 拿到调试端口，最多等 15 秒。
fn wait_for_port(
    profile_dir: &Path,
    child: &mut Child,
    is_cancelled: &impl Fn() -> bool,
) -> Result<u16, String> {
    let file = profile_dir.join("DevToolsActivePort");
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if is_cancelled() {
            return Err(crate::pdf::CANCELLED.to_string());
        }
        if let Some(status) = child
            .try_wait()
            .map_err(|e| format!("查询浏览器进程失败：{e}"))?
        {
            return Err(format!("浏览器提前退出（退出码 {status}），无法打印 PDF。"));
        }
        if let Ok(text) = std::fs::read_to_string(&file)
            && let Some(port) = text
                .lines()
                .next()
                .and_then(|s| s.trim().parse::<u16>().ok())
        {
            return Ok(port);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err("等待浏览器调试端口超时，请稍后重试或在「偏好设置 → 导出」换一个浏览器。".to_string())
}

/// 向本地调试端口请求 `/json/list`，取第一个 `page` 目标的 WebSocket 地址。
fn fetch_page_ws_url(port: u16) -> Result<String, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|e| format!("连接浏览器调试端口失败：{e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let request =
        format!("GET /json/list HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("查询浏览器页面列表失败：{e}"))?;
    // Chrome 的调试端口可能保持 keep-alive 而不发 EOF，必须按 Content-Length 读取，
    // 否则 read_to_end 会一直等到超时。
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let header_end = loop {
        let n = stream
            .read(&mut buf)
            .map_err(|e| format!("读取浏览器页面列表失败：{e}"))?;
        if n == 0 {
            return Err("浏览器调试端口提前关闭连接".to_string());
        }
        raw.extend_from_slice(&buf[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if raw.len() > 64 * 1024 {
            return Err("浏览器调试端口响应头过长".to_string());
        }
    };
    let head = String::from_utf8_lossy(&raw[..header_end]);
    let content_length = http_content_length(&head);
    let mut body = raw[header_end..].to_vec();
    if let Some(len) = content_length {
        while body.len() < len {
            let n = stream
                .read(&mut buf)
                .map_err(|e| format!("读取浏览器页面列表失败：{e}"))?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&buf[..n]);
        }
        body.truncate(len);
    } else {
        // 没有 Content-Length 时再退回到读到 EOF。
        while let Ok(n) = stream.read(&mut buf) {
            if n == 0 {
                break;
            }
            body.extend_from_slice(&buf[..n]);
        }
    }
    let body =
        std::str::from_utf8(&body).map_err(|_| "浏览器调试端口响应不是合法 UTF-8".to_string())?;
    parse_page_ws_url(body).ok_or_else(|| "浏览器调试端口没有可用页面，请重试".to_string())
}

fn http_content_length(head: &str) -> Option<usize> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())
            .flatten()
    })
}

#[cfg(test)]
fn split_http_body(raw: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(raw).ok()?;
    let (_, body) = text.split_once("\r\n\r\n")?;
    Some(body)
}

/// 从 `/json/list` 的 JSON 数组里找 `"type": "page"` 的 `webSocketDebuggerUrl`。
fn parse_page_ws_url(body: &str) -> Option<String> {
    for object in body.split('{').skip(1) {
        let object = object.split('}').next()?;
        if !object.contains("\"type\": \"page\"") && !object.contains("\"type\":\"page\"") {
            continue;
        }
        let after = match object.split_once("webSocketDebuggerUrl") {
            Some((_, rest)) => rest,
            None => continue,
        };
        // rest 形如 `": "ws://127.0.0.1:..."`，先吃掉键的闭合引号与冒号。
        let after = after.trim_start().strip_prefix('"').unwrap_or(after);
        let after = after.trim_start_matches(|c: char| c == ':' || c.is_whitespace());
        let value = match after.strip_prefix('"') {
            Some(v) => v,
            None => continue,
        };
        if let Some(end) = value.find('"') {
            return Some(value[..end].to_string());
        }
    }
    None
}

fn wait_for_load(ws: &mut WebSocket, is_cancelled: &impl Fn() -> bool) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if is_cancelled() {
            return Err(crate::pdf::CANCELLED.to_string());
        }
        let msg = ws.recv_text()?;
        if msg.contains("\"method\":\"Page.loadEventFired\"")
            || msg.contains("\"method\": \"Page.loadEventFired\"")
        {
            return Ok(());
        }
        if msg.contains("\"id\":2") && msg.contains("\"error\"") {
            return Err(format!("浏览器加载导出页面失败：{msg}"));
        }
    }
    Err("等待导出页面加载超时，请重试。".to_string())
}

/// 从 CDP 响应中提取 `result.data` 的 base64 字符串。
fn extract_base64(response: &str) -> Option<&str> {
    let idx = response.find("\"data\"")?;
    let rest = response[idx..]
        .split_once(':')
        .map(|(_, r)| r.trim_start())?;
    let value = rest.strip_prefix('"')?;
    let end = value.find('"')?;
    Some(&value[..end])
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// RFC 6455 客户端帧：仅支持明文 ws:// 与客户端 masked 发送。
struct WebSocket {
    stream: TcpStream,
    next_mask: u32,
}

impl WebSocket {
    fn connect(url: &str) -> Result<Self, String> {
        let rest = url
            .strip_prefix("ws://")
            .ok_or_else(|| format!("不支持的调试地址：{url}"))?;
        let (host_port, path) = rest
            .split_once('/')
            .ok_or_else(|| format!("调试地址缺少路径：{url}"))?;
        let (host, port) = host_port
            .rsplit_once(':')
            .ok_or_else(|| format!("调试地址缺少端口：{url}"))?;
        let port: u16 = port
            .parse()
            .map_err(|_| format!("调试地址端口无效：{url}"))?;
        let mut stream =
            TcpStream::connect((host, port)).map_err(|e| format!("连接浏览器调试通道失败：{e}"))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        let nonce = random_u64();
        let key = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            nonce.to_be_bytes(),
        );
        let handshake = format!(
            "GET /{path} HTTP/1.1\r\nHost: {host_port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream
            .write_all(handshake.as_bytes())
            .map_err(|e| format!("WebSocket 握手失败：{e}"))?;
        let mut response = Vec::new();
        let mut byte = [0u8; 1];
        while !response.ends_with(b"\r\n\r\n") {
            if response.len() > 8192 {
                return Err("WebSocket 握手响应过长".to_string());
            }
            stream
                .read_exact(&mut byte)
                .map_err(|e| format!("读取 WebSocket 握手响应失败：{e}"))?;
            response.push(byte[0]);
        }
        let head = String::from_utf8_lossy(&response);
        if !head.starts_with("HTTP/1.1 101") && !head.starts_with("HTTP/1.0 101") {
            return Err(format!(
                "WebSocket 握手被拒绝：{}",
                head.lines().next().unwrap_or("")
            ));
        }
        Ok(Self {
            stream,
            next_mask: random_u32(),
        })
    }

    fn call(
        &mut self,
        id: u64,
        method: &str,
        params: &str,
        is_cancelled: &impl Fn() -> bool,
    ) -> Result<String, String> {
        let message = format!(r#"{{"id":{id},"method":"{method}","params":{params}}}"#);
        self.send_text(&message)?;
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if is_cancelled() {
                return Err(crate::pdf::CANCELLED.to_string());
            }
            if Instant::now() > deadline {
                return Err(format!("等待浏览器响应 {method} 超时"));
            }
            let msg = self.recv_text()?;
            if is_response_id(&msg, id) {
                if let Some(err) = extract_error(&msg) {
                    return Err(format!("浏览器 {method} 失败：{err}"));
                }
                return Ok(msg);
            }
        }
    }

    fn send_text(&mut self, text: &str) -> Result<(), String> {
        let payload = text.as_bytes();
        let n = payload.len();
        let mut header = Vec::with_capacity(14);
        header.push(0x81); // FIN + text
        if n < 126 {
            header.push(0x80 | n as u8);
        } else if n <= u16::MAX as usize {
            header.push(0x80 | 126);
            header.extend_from_slice(&(n as u16).to_be_bytes());
        } else {
            header.push(0x80 | 127);
            header.extend_from_slice(&(n as u64).to_be_bytes());
        }
        self.next_mask = self.next_mask.wrapping_add(0x9e37_79b9);
        let mask = self.next_mask.to_be_bytes();
        header.extend_from_slice(&mask);
        let masked: Vec<u8> = payload
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ mask[i % 4])
            .collect();
        self.stream
            .write_all(&header)
            .and_then(|_| self.stream.write_all(&masked))
            .map_err(|e| format!("发送浏览器调试命令失败：{e}"))
    }

    fn recv_text(&mut self) -> Result<String, String> {
        let mut buffer = String::new();
        loop {
            let (opcode, fin, payload) = self.read_frame()?;
            match opcode {
                0x1 | 0x0 => {
                    buffer.push_str(&String::from_utf8_lossy(&payload));
                    if fin {
                        return Ok(buffer);
                    }
                }
                0x8 => return Err("浏览器调试通道已关闭".to_string()),
                0x9 => self.send_frame(0xA, &payload)?, // pong
                0xA => {}
                other => return Err(format!("收到不支持的 WebSocket 帧类型：{other}")),
            }
        }
    }

    fn read_frame(&mut self) -> Result<(u8, bool, Vec<u8>), String> {
        let mut head = [0u8; 2];
        self.stream
            .read_exact(&mut head)
            .map_err(|e| format!("读取浏览器调试响应失败：{e}"))?;
        let fin = head[0] & 0x80 != 0;
        let opcode = head[0] & 0x0f;
        let masked = head[1] & 0x80 != 0;
        let mut len = (head[1] & 0x7f) as u64;
        if len == 126 {
            let mut ext = [0u8; 2];
            self.stream
                .read_exact(&mut ext)
                .map_err(|e| format!("读取帧长度失败：{e}"))?;
            len = u16::from_be_bytes(ext) as u64;
        } else if len == 127 {
            let mut ext = [0u8; 8];
            self.stream
                .read_exact(&mut ext)
                .map_err(|e| format!("读取帧长度失败：{e}"))?;
            len = u64::from_be_bytes(ext);
        }
        if len > 128 * 1024 * 1024 {
            return Err("浏览器返回的调试数据超出上限".to_string());
        }
        let mut mask = [0u8; 4];
        if masked {
            self.stream
                .read_exact(&mut mask)
                .map_err(|e| format!("读取帧掩码失败：{e}"))?;
        }
        let mut payload = vec![0u8; len as usize];
        self.stream
            .read_exact(&mut payload)
            .map_err(|e| format!("读取帧内容失败：{e}"))?;
        if masked {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= mask[i % 4];
            }
        }
        Ok((opcode, fin, payload))
    }

    fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), String> {
        let n = payload.len();
        let mut header = vec![0x80 | opcode];
        if n < 126 {
            header.push(0x80 | n as u8);
        } else if n <= u16::MAX as usize {
            header.push(0x80 | 126);
            header.extend_from_slice(&(n as u16).to_be_bytes());
        } else {
            header.push(0x80 | 127);
            header.extend_from_slice(&(n as u64).to_be_bytes());
        }
        self.next_mask = self.next_mask.wrapping_add(0x9e37_79b9);
        let mask = self.next_mask.to_be_bytes();
        header.extend_from_slice(&mask);
        let masked: Vec<u8> = payload
            .iter()
            .enumerate()
            .map(|(i, b)| b ^ mask[i % 4])
            .collect();
        self.stream
            .write_all(&header)
            .and_then(|_| self.stream.write_all(&masked))
            .map_err(|e| format!("发送 WebSocket 帧失败：{e}"))
    }
}

fn is_response_id(msg: &str, id: u64) -> bool {
    let needle = format!("\"id\":{id}");
    for pat in [needle.clone(), needle.replace(':', ": ")] {
        if let Some(idx) = msg.find(&pat) {
            let after = &msg[idx + pat.len()..];
            if !after.starts_with(|c: char| c.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

fn extract_error(msg: &str) -> Option<String> {
    let idx = msg.find("\"error\"")?;
    let rest = msg[idx..].split_once("\"message\"")?.1;
    let rest = rest.trim_start_matches(|c: char| c == ':' || c.is_whitespace());
    let value = rest.strip_prefix('"')?;
    let end = value.find('"')?;
    Some(value[..end].to_string())
}

fn random_u64() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x1234_5678_9abc_def0);
    nanos ^ (std::process::id() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

fn random_u32() -> u32 {
    random_u64() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_string_escapes_quotes_and_controls() {
        assert_eq!(json_string("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
    }

    #[test]
    fn extract_base64_reads_result_data() {
        let msg = r#"{"id":3,"result":{"data":"JVBERi0xLjQ="}}"#;
        assert_eq!(extract_base64(msg), Some("JVBERi0xLjQ="));
    }

    #[test]
    fn parse_page_ws_url_finds_page_target() {
        let body = r#"[{"type":"other","webSocketDebuggerUrl":"ws://127.0.0.1:1/x"},{"title":"about:blank","type": "page","webSocketDebuggerUrl": "ws://127.0.0.1:62353/devtools/page/abc"}]"#;
        assert_eq!(
            parse_page_ws_url(body).as_deref(),
            Some("ws://127.0.0.1:62353/devtools/page/abc")
        );
    }

    #[test]
    fn http_content_length_reads_case_insensitive_header() {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\ncontent-length: 128\r\n";
        assert_eq!(http_content_length(head), Some(128));
        assert_eq!(http_content_length("HTTP/1.1 200 OK\r\n"), None);
    }

    #[test]
    fn split_http_body_separates_headers() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n[1,2]";
        assert_eq!(split_http_body(raw), Some("[1,2]"));
    }

    #[test]
    fn is_response_id_matches_compact_and_spaced_json() {
        assert!(is_response_id(r#"{"id":3,"result":{}}"#, 3));
        assert!(is_response_id(r#"{ "id": 3, "result": {} }"#, 3));
        assert!(!is_response_id(r#"{"id":30,"result":{}}"#, 3));
    }

    #[test]
    fn extract_error_reads_cdp_message() {
        assert_eq!(
            extract_error(r#"{"id":3,"error":{"code":-32000,"message":"boom"}}"#).as_deref(),
            Some("boom")
        );
    }
}
