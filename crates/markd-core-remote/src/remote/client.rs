//! 纯 Rust 实现的被动模式 FTP 客户端（FTP 协议 RFC 959 / EPSV RFC 2428 / MLSD RFC 3659）。
//!
//! 只依赖标准库：控制连接用 `TcpStream` + `BufReader`，数据连接按需建立
//! （优先 EPSV，不支持时回退 PASV）；传输统一走二进制模式。

use super::listing::{FtpEntry, normalize_remote, parse_list, parse_mlsd};
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

/// 单个地址的建连上限：与 HTTP 双栈策略一致，IPv6 不通时能较快回退 IPv4。
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const IO_TIMEOUT: Duration = Duration::from_secs(30);
const COPY_BUF: usize = 64 * 1024;

/// FTP 错误（连接失败、协议拒绝、IO 异常统一转成可读文案）。
#[derive(Debug, Clone)]
pub struct FtpError(String);

impl FtpError {
    fn new(msg: impl Into<String>) -> Self {
        Self(msg.into())
    }
}

impl fmt::Display for FtpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FtpError {}

impl From<io::Error> for FtpError {
    fn from(e: io::Error) -> Self {
        Self(format!("网络或文件错误：{e}"))
    }
}

pub type FtpResult<T> = std::result::Result<T, FtpError>;

/// 一条 FTP 服务器响应。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FtpReply {
    pub code: u16,
    pub text: String,
}

impl FtpReply {
    fn is_positive(&self) -> bool {
        (200..300).contains(&self.code)
    }

    fn is_preliminary(&self) -> bool {
        self.code == 125 || self.code == 150
    }

    fn as_error(&self) -> FtpError {
        let text = self.text.trim();
        if text.is_empty() {
            FtpError::new(format!("FTP 服务器返回 {}", self.code))
        } else {
            FtpError::new(format!("FTP {}：{}", self.code, text))
        }
    }
}

/// 被动模式 FTP 客户端。一次只服务一个控制连接，方法均为阻塞调用。
#[derive(Debug)]
pub struct FtpClient {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
    peer_ip: IpAddr,
    current_dir: String,
}

impl FtpClient {
    /// 连接并登录 FTP 服务器。`username` 为空时按匿名登录（anonymous）。
    pub fn connect(
        host: &str,
        port: u16,
        username: &str,
        password: &str,
        initial_dir: Option<&str>,
    ) -> FtpResult<Self> {
        let host = host.trim();
        if host.is_empty() {
            return Err(FtpError::new("请填写服务器地址"));
        }
        if host.contains('\r') || host.contains('\n') {
            return Err(FtpError::new("服务器地址包含非法字符"));
        }
        let addrs: Vec<SocketAddr> = (host, port)
            .to_socket_addrs()
            .map_err(|e| FtpError::new(format!("无法解析服务器地址 {host}：{e}")))?
            .collect();
        if addrs.is_empty() {
            return Err(FtpError::new(format!("无法解析服务器地址 {host}")));
        }
        let mut last_err = None;
        let mut stream = None;
        for addr in addrs {
            match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
                Ok(s) => {
                    stream = Some(s);
                    break;
                }
                Err(e) => last_err = Some(e),
            }
        }
        let stream = stream.ok_or_else(|| {
            let detail = last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "连接超时".to_string());
            FtpError::new(format!("无法连接 {host}:{port}（{detail}）"))
        })?;
        stream.set_read_timeout(Some(IO_TIMEOUT)).ok();
        stream.set_write_timeout(Some(IO_TIMEOUT)).ok();
        stream.set_nodelay(true).ok();
        let peer_ip = stream
            .peer_addr()
            .map(|a| a.ip())
            .unwrap_or(IpAddr::from([127, 0, 0, 1]));
        let reader = BufReader::new(stream.try_clone()?);
        let mut client = Self {
            stream,
            reader,
            peer_ip,
            current_dir: "/".to_string(),
        };
        let greeting = client.read_reply()?;
        if greeting.code != 220 {
            return Err(greeting.as_error());
        }
        // 文件名按 UTF-8 处理；服务器不支持时忽略即可。
        let _ = client.command("OPTS UTF8 ON");

        let user = if username.trim().is_empty() {
            "anonymous"
        } else {
            username.trim()
        };
        let user_reply = client.command(&format!("USER {user}"))?;
        match user_reply.code {
            230 => {}
            331 | 332 => {
                let pass_reply = client.command(&format!("PASS {password}"))?;
                if !pass_reply.is_positive() {
                    return Err(pass_reply.as_error());
                }
            }
            _ => return Err(user_reply.as_error()),
        }
        // 登录后先确认当前目录，再考虑初始目录。
        client.current_dir = client.query_pwd().unwrap_or_else(|_| "/".to_string());
        if let Some(dir) = initial_dir.map(str::trim).filter(|d| !d.is_empty()) {
            let dir = normalize_remote(dir);
            client.change_dir(&dir)?;
        }
        let _ = client.set_transfer_type("I");
        Ok(client)
    }

    pub fn current_dir(&self) -> &str {
        &self.current_dir
    }

    /// 查询并返回当前工作目录（PWD）。
    pub fn query_pwd(&mut self) -> FtpResult<String> {
        let reply = self.command("PWD")?;
        if !reply.is_positive() {
            return Err(reply.as_error());
        }
        Ok(parse_pwd_reply(&reply.text).unwrap_or_else(|| "/".to_string()))
    }

    /// 切换远程目录并刷新当前目录记录。
    pub fn change_dir(&mut self, path: &str) -> FtpResult<String> {
        let path = normalize_remote(path);
        let reply = self.command(&format!("CWD {}", safe_arg(&path)?))?;
        if !reply.is_positive() {
            return Err(reply.as_error());
        }
        self.current_dir = self.query_pwd().unwrap_or(path);
        Ok(self.current_dir.clone())
    }

    /// 列出当前目录内容：优先 MLSD（带结构化属性），服务器不支持时回退 LIST。
    pub fn list_current(&mut self) -> FtpResult<Vec<FtpEntry>> {
        let _ = self.set_transfer_type("A");
        match self.fetch_listing("MLSD") {
            Ok(text) => Ok(parse_mlsd(&text)),
            Err(first_err) => match self.fetch_listing("LIST") {
                Ok(text) => Ok(parse_list(&text)),
                Err(second_err) => Err(FtpError::new(format!(
                    "{first_err}；回退 LIST 也失败：{second_err}"
                ))),
            },
        }
    }

    /// 创建远程目录。
    pub fn create_dir(&mut self, path: &str) -> FtpResult<()> {
        let path = normalize_remote(path);
        let reply = self.command(&format!("MKD {}", safe_arg(&path)?))?;
        if reply.is_positive() {
            Ok(())
        } else {
            Err(reply.as_error())
        }
    }

    /// 删除远程文件或空目录。
    pub fn delete(&mut self, path: &str, is_dir: bool) -> FtpResult<()> {
        let path = normalize_remote(path);
        let cmd = if is_dir { "RMD" } else { "DELE" };
        let reply = self.command(&format!("{cmd} {}", safe_arg(&path)?))?;
        if reply.is_positive() {
            Ok(())
        } else {
            Err(reply.as_error())
        }
    }

    /// 下载远程文件到本地路径（先写临时文件，成功后再改名）。
    pub fn download(
        &mut self,
        remote: &str,
        local: &Path,
        total: Option<u64>,
        mut progress: impl FnMut(u64, Option<u64>),
    ) -> FtpResult<u64> {
        let remote = normalize_remote(remote);
        if let Some(parent) = local.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file_name = local
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "download".to_string());
        let tmp = local.with_file_name(format!(".{file_name}.markd-part"));
        let result = (|| -> FtpResult<u64> {
            let _ = self.set_transfer_type("I");
            let mut data = self.start_data_command(&format!("RETR {}", safe_arg(&remote)?))?;
            let mut file = File::create(&tmp)?;
            let mut buf = vec![0u8; COPY_BUF];
            let mut done = 0u64;
            progress(0, total);
            loop {
                let n = data.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                file.write_all(&buf[..n])?;
                done += n as u64;
                progress(done, total);
            }
            file.flush()?;
            // 关闭数据连接后读取 226/250 结尾响应。
            let _ = data.shutdown(std::net::Shutdown::Both);
            drop(data);
            self.expect_transfer_finished()?;
            Ok(done)
        })();
        match result {
            Ok(bytes) => {
                if local.exists() {
                    let _ = std::fs::remove_file(local);
                }
                std::fs::rename(&tmp, local).map_err(|e| {
                    let _ = std::fs::remove_file(&tmp);
                    FtpError::new(format!("保存文件失败：{e}"))
                })?;
                Ok(bytes)
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    /// 上传本地文件到远程路径。
    pub fn upload(
        &mut self,
        local: &Path,
        remote: &str,
        mut progress: impl FnMut(u64, Option<u64>),
    ) -> FtpResult<u64> {
        let remote = normalize_remote(remote);
        let mut file = File::open(local)
            .map_err(|e| FtpError::new(format!("无法打开本地文件 {}：{e}", local.display())))?;
        let total = file.metadata().ok().map(|m| m.len());
        let _ = self.set_transfer_type("I");
        let mut data = self.start_data_command(&format!("STOR {}", safe_arg(&remote)?))?;
        let mut buf = vec![0u8; COPY_BUF];
        let mut done = 0u64;
        progress(0, total);
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            data.write_all(&buf[..n])?;
            done += n as u64;
            progress(done, total);
        }
        data.flush()?;
        let _ = data.shutdown(std::net::Shutdown::Both);
        drop(data);
        self.expect_transfer_finished()?;
        Ok(done)
    }

    /// 退出登录并关闭控制连接。
    pub fn quit(mut self) {
        let _ = self.command("QUIT");
    }

    fn set_transfer_type(&mut self, kind: &str) -> FtpResult<()> {
        let reply = self.command(&format!("TYPE {kind}"))?;
        if reply.is_positive() {
            Ok(())
        } else {
            Err(reply.as_error())
        }
    }

    fn fetch_listing(&mut self, cmd: &str) -> FtpResult<String> {
        let mut data = self.start_data_command(cmd)?;
        let mut bytes = Vec::new();
        data.read_to_end(&mut bytes)?;
        let _ = data.shutdown(std::net::Shutdown::Both);
        drop(data);
        self.expect_transfer_finished()?;
        Ok(String::from_utf8_lossy(&bytes).to_string())
    }

    fn start_data_command(&mut self, cmd: &str) -> FtpResult<TcpStream> {
        let data = self.open_passive_data()?;
        let reply = self.command(cmd)?;
        if reply.is_preliminary() {
            Ok(data)
        } else {
            let _ = data.shutdown(std::net::Shutdown::Both);
            Err(reply.as_error())
        }
    }

    fn expect_transfer_finished(&mut self) -> FtpResult<()> {
        let reply = self.read_reply()?;
        if reply.is_positive() {
            Ok(())
        } else {
            Err(reply.as_error())
        }
    }

    /// 打开被动模式数据连接：优先 EPSV，失败再试 PASV。
    fn open_passive_data(&mut self) -> FtpResult<TcpStream> {
        // EPSV：229 Entering Extended Passive Mode (|||port|)
        let epsv = self.command("EPSV")?;
        if epsv.code == 229 {
            if let Some(port) = parse_epsv_port(&epsv.text) {
                if let Ok(stream) = self.connect_data(self.peer_ip, port) {
                    return Ok(stream);
                }
            }
        }
        let pasv = self.command("PASV")?;
        if pasv.code == 227 {
            if let Some(port) = parse_pasv_port(&pasv.text) {
                // 统一连回控制连接对端 IP，避免服务器在 NAT 后返回内网地址。
                return self.connect_data(self.peer_ip, port);
            }
        }
        Err(pasv.as_error())
    }

    fn connect_data(&self, ip: IpAddr, port: u16) -> FtpResult<TcpStream> {
        let addr = SocketAddr::new(ip, port);
        let stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)?;
        stream.set_read_timeout(Some(IO_TIMEOUT)).ok();
        stream.set_write_timeout(Some(IO_TIMEOUT)).ok();
        Ok(stream)
    }

    fn send(&mut self, line: &str) -> FtpResult<()> {
        if line.contains('\r') || line.contains('\n') {
            return Err(FtpError::new("命令包含非法换行"));
        }
        self.stream.write_all(line.as_bytes())?;
        self.stream.write_all(b"\r\n")?;
        self.stream.flush()?;
        Ok(())
    }

    fn command(&mut self, line: &str) -> FtpResult<FtpReply> {
        self.send(line)?;
        self.read_reply()
    }

    fn read_reply(&mut self) -> FtpResult<FtpReply> {
        let mut first = String::new();
        let n = self.reader.read_line(&mut first)?;
        if n == 0 {
            return Err(FtpError::new("服务器已关闭连接"));
        }
        let first_line = first.trim_end_matches(['\r', '\n']).to_string();
        if first_line.len() < 3 {
            return Err(FtpError::new(format!("无法识别的 FTP 响应：{first_line}")));
        }
        let code: u16 = first_line[..3]
            .parse()
            .map_err(|_| FtpError::new(format!("无法识别的 FTP 响应：{first_line}")))?;
        let mut text = first_line.clone();
        let multiline = first_line.as_bytes().get(3) == Some(&b'-');
        if multiline {
            text.clear();
            loop {
                let mut line = String::new();
                let n = self.reader.read_line(&mut line)?;
                if n == 0 {
                    break;
                }
                let trimmed = line.trim_end_matches(['\r', '\n']);
                text.push_str(trimmed);
                let done = trimmed.len() >= 4
                    && trimmed.starts_with(&format!("{code}"))
                    && trimmed.as_bytes()[3] == b' ';
                if done {
                    break;
                }
                text.push('\n');
            }
        }
        Ok(FtpReply { code, text })
    }
}

fn safe_arg(s: &str) -> FtpResult<&str> {
    if s.contains('\r') || s.contains('\n') {
        return Err(FtpError::new("远程路径包含非法换行"));
    }
    Ok(s)
}

fn parse_pwd_reply(text: &str) -> Option<String> {
    // 257 "/path" is current directory；路径里的双引号按 RFC 959 写作两个连续双引号。
    let start = text.find('"')?;
    let mut chars = text[start + 1..].chars().peekable();
    let mut raw = String::new();
    while let Some(c) = chars.next() {
        if c == '"' {
            if chars.peek() == Some(&'"') {
                chars.next();
                raw.push('"');
            } else {
                break;
            }
        } else {
            raw.push(c);
        }
    }
    Some(normalize_remote(&raw))
}

fn parse_epsv_port(text: &str) -> Option<u16> {
    let start = text.find("(|||")? + 4;
    let rest = &text[start..];
    let end = rest.find('|')?;
    rest[..end].parse::<u16>().ok()
}

fn parse_pasv_port(text: &str) -> Option<u16> {
    let start = text.find('(')? + 1;
    let rest = &text[start..];
    let end = rest.find(')')?;
    let nums: Vec<u16> = rest[..end]
        .split(',')
        .map(|p| p.trim().parse::<u16>().ok())
        .collect::<Option<Vec<_>>>()?;
    if nums.len() != 6 {
        return None;
    }
    Some(nums[4] * 256 + nums[5])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_reply_helpers() {
        assert_eq!(
            parse_epsv_port("229 Entering Extended Passive Mode (|||6446|)"),
            Some(6446)
        );
        assert_eq!(
            parse_pasv_port("227 Entering Passive Mode (192,168,1,2,25,84)"),
            Some(25 * 256 + 84)
        );
        assert_eq!(
            parse_pwd_reply("257 \"/home/a \"\"b\"\"\" is current directory").as_deref(),
            Some("/home/a \"b\"")
        );
    }
}
