//! 用本机伪 FTP 服务器验证客户端完整链路：登录、列目录、下载、上传、断开。

use markd_core_remote::remote::{FtpClient, normalize_remote};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn spawn_mock_ftp() -> (u16, Arc<Mutex<Vec<u8>>>, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let uploaded = Arc::new(Mutex::new(Vec::new()));
    let commands = Arc::new(Mutex::new(Vec::new()));
    let uploaded2 = uploaded.clone();
    let commands2 = commands.clone();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut writer = stream.try_clone().unwrap();
        let mut reader = BufReader::new(stream);
        let mut data_listener: Option<TcpListener> = None;
        let mut cwd = "/".to_string();
        let reply = |w: &mut TcpStream, line: &str| {
            let _ = w.write_all(format!("{line}\r\n").as_bytes());
            let _ = w.flush();
        };
        reply(&mut writer, "220 mock ftp ready");
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            let line = line.trim_end_matches(['\r', '\n']).to_string();
            commands2.lock().unwrap().push(line.clone());
            let (cmd, arg) = line
                .split_once(' ')
                .map(|(c, a)| (c.to_ascii_uppercase(), a.to_string()))
                .unwrap_or_else(|| (line.to_ascii_uppercase(), String::new()));
            match cmd.as_str() {
                "OPTS" | "TYPE" => reply(&mut writer, "200 ok"),
                "USER" => reply(&mut writer, "331 password please"),
                "PASS" => reply(&mut writer, "230 logged in"),
                "PWD" => reply(&mut writer, &format!("257 \"{cwd}\" is current directory")),
                "CWD" => {
                    let p = normalize_remote(&arg);
                    if p == "/" || p == "/docs" {
                        cwd = p;
                        reply(&mut writer, "250 dir changed");
                    } else {
                        reply(&mut writer, "550 no such directory");
                    }
                }
                "EPSV" => {
                    let l = TcpListener::bind("127.0.0.1:0").unwrap();
                    let p = l.local_addr().unwrap().port();
                    data_listener = Some(l);
                    reply(
                        &mut writer,
                        &format!("229 Entering Extended Passive Mode (|||{p}|)"),
                    );
                }
                "PASV" => {
                    let l = TcpListener::bind("127.0.0.1:0").unwrap();
                    let p = l.local_addr().unwrap().port();
                    data_listener = Some(l);
                    reply(
                        &mut writer,
                        &format!(
                            "227 Entering Passive Mode (127,0,0,1,{}, {})",
                            p / 256,
                            p % 256
                        ),
                    );
                }
                "MLSD" => {
                    let l = data_listener.take().unwrap();
                    reply(&mut writer, "150 opening data connection");
                    let (mut data, _) = l.accept().unwrap();
                    let payload = if cwd == "/" {
                        "type=dir;modify=20261222103000; size=0; docs\r\n\
                         type=file;size=10;modify=20261222090000; hello.txt\r\n"
                    } else {
                        "type=file;size=5;modify=20261222090000; nested.md\r\n"
                    };
                    data.write_all(payload.as_bytes()).unwrap();
                    drop(data);
                    reply(&mut writer, "226 transfer complete");
                }
                "RETR" => {
                    let l = data_listener.take().unwrap();
                    reply(&mut writer, "150 opening data connection");
                    let (mut data, _) = l.accept().unwrap();
                    data.write_all(b"hello ftp\n").unwrap();
                    drop(data);
                    reply(&mut writer, "226 transfer complete");
                }
                "STOR" => {
                    let l = data_listener.take().unwrap();
                    reply(&mut writer, "150 opening data connection");
                    let (mut data, _) = l.accept().unwrap();
                    let mut buf = Vec::new();
                    data.read_to_end(&mut buf).unwrap();
                    *uploaded2.lock().unwrap() = buf;
                    reply(&mut writer, "226 transfer complete");
                }
                "MKD" => reply(&mut writer, "257 created"),
                "DELE" | "RMD" => reply(&mut writer, "250 deleted"),
                "QUIT" => {
                    reply(&mut writer, "221 bye");
                    break;
                }
                _ => reply(&mut writer, "502 unsupported"),
            }
        }
    });
    (port, uploaded, commands)
}

#[test]
fn ftp_client_full_flow_against_mock_server() {
    let (port, uploaded, commands) = spawn_mock_ftp();
    let mut client = FtpClient::connect("127.0.0.1", port, "alice", "secret", None).unwrap();
    assert_eq!(client.current_dir(), "/");

    let entries = client.list_current().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].name, "docs");
    assert!(entries[0].is_dir());
    assert_eq!(entries[1].name, "hello.txt");
    assert_eq!(entries[1].size, Some(10));

    assert_eq!(client.change_dir("/docs").unwrap(), "/docs");
    let nested = client.list_current().unwrap();
    assert_eq!(nested.len(), 1);
    assert_eq!(nested[0].name, "nested.md");

    let dir = std::env::temp_dir().join(format!("markd-ftp-mock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = dir.join("hello.txt");
    let mut progress = Vec::new();
    let bytes = client
        .download("/hello.txt", &local, Some(10), |done, total| {
            progress.push((done, total))
        })
        .unwrap();
    assert_eq!(bytes, 10);
    assert_eq!(std::fs::read(&local).unwrap(), b"hello ftp\n");
    assert_eq!(progress.last().copied(), Some((10, Some(10))));

    let upload_src = dir.join("upload.txt");
    std::fs::write(&upload_src, b"uploaded content").unwrap();
    let uploaded_bytes = client
        .upload(&upload_src, "/docs/upload.txt", |_done, _total| {})
        .unwrap();
    assert_eq!(uploaded_bytes, 16);
    assert_eq!(&*uploaded.lock().unwrap(), b"uploaded content");

    client.create_dir("/docs/new").unwrap();
    client.delete("/docs/new", true).unwrap();
    client.quit();

    let cmds = commands.lock().unwrap().clone();
    assert!(cmds.iter().any(|c| c == "MLSD"));
    assert!(cmds.iter().any(|c| c == "RETR /hello.txt"));
    assert!(cmds.iter().any(|c| c == "STOR /docs/upload.txt"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ftp_client_connect_failure_returns_readable_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let err = FtpClient::connect("127.0.0.1", port, "u", "p", None).unwrap_err();
    assert!(
        err.to_string().contains("无法连接"),
        "连接失败应给出可读提示，实际：{err}"
    );
}

#[test]
fn ftp_worker_handles_connect_list_transfer_and_disconnect() {
    use markd_core_remote::remote::{FtpEvent, FtpRequest, FtpWorker, TransferKind};
    use std::sync::mpsc::RecvTimeoutError;

    let (port, uploaded, _) = spawn_mock_ftp();
    let worker = FtpWorker::spawn(|| {});
    let recv = || match worker.events.recv_timeout(Duration::from_secs(5)) {
        Ok(ev) => ev,
        Err(RecvTimeoutError::Timeout) => panic!("等待 FTP 事件超时"),
        Err(e) => panic!("FTP 事件通道断开：{e:?}"),
    };

    worker
        .requests
        .send(FtpRequest::Connect {
            host: "127.0.0.1".to_string(),
            port,
            username: "alice".to_string(),
            password: "secret".to_string(),
            initial_dir: None,
        })
        .unwrap();
    match recv() {
        FtpEvent::Connected { path, entries, .. } => {
            assert_eq!(path, "/");
            assert_eq!(entries.len(), 2);
            assert_eq!(entries[0].name, "docs");
            assert!(entries[0].is_dir());
        }
        other => panic!("期望 Connected，实际 {other:?}"),
    }

    worker
        .requests
        .send(FtpRequest::List {
            path: "/docs".to_string(),
        })
        .unwrap();
    match recv() {
        FtpEvent::Listed { path, entries } => {
            assert_eq!(path, "/docs");
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].name, "nested.md");
        }
        other => panic!("期望 Listed，实际 {other:?}"),
    }

    let dir = std::env::temp_dir().join(format!("markd-ftp-worker-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = dir.join("hello.txt");
    worker
        .requests
        .send(FtpRequest::Download {
            remote: "/hello.txt".to_string(),
            local: local.clone(),
            total: Some(10),
        })
        .unwrap();
    let mut saw_progress = false;
    let mut downloaded = false;
    while !downloaded {
        match recv() {
            FtpEvent::Progress { kind, .. } if kind == TransferKind::Download => {
                saw_progress = true;
            }
            FtpEvent::Transferred { kind, bytes, .. } => {
                assert_eq!(kind, TransferKind::Download);
                assert_eq!(bytes, 10);
                downloaded = true;
            }
            other => panic!("下载过程中收到意外事件 {other:?}"),
        }
    }
    assert!(saw_progress, "下载应至少上报一次进度");
    assert_eq!(std::fs::read(&local).unwrap(), b"hello ftp\n");

    let upload_src = dir.join("up.txt");
    std::fs::write(&upload_src, b"worker upload").unwrap();
    worker
        .requests
        .send(FtpRequest::Upload {
            local: upload_src,
            remote: "/docs/up.txt".to_string(),
        })
        .unwrap();
    let mut uploaded_done = false;
    while !uploaded_done {
        match recv() {
            FtpEvent::Progress { .. } => {}
            FtpEvent::Transferred { kind, bytes, .. } => {
                assert_eq!(kind, TransferKind::Upload);
                assert_eq!(bytes, 13);
                uploaded_done = true;
            }
            other => panic!("上传过程中收到意外事件 {other:?}"),
        }
    }
    assert_eq!(&*uploaded.lock().unwrap(), b"worker upload");

    worker.requests.send(FtpRequest::Disconnect).unwrap();
    match recv() {
        FtpEvent::Disconnected => {}
        other => panic!("期望 Disconnected，实际 {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
