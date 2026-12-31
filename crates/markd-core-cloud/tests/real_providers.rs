//! 真实远程服务联通测试（SFTP / WebDAV / S3 兼容对象存储）。
//!
//! 每个提供方由环境变量开启，未设置则跳过，避免常规 `cargo test` 依赖外部服务器：
//!
//! - SFTP：`MARKD_TEST_SFTP`（host 或 host:port）、`MARKD_TEST_SFTP_USER`、`MARKD_TEST_SFTP_PASS`、可选 `MARKD_TEST_SFTP_ROOT`（默认 `/root`）
//! - WebDAV：`MARKD_TEST_WEBDAV`（endpoint，如 `http://192.168.10.100:8081`）、`MARKD_TEST_WEBDAV_USER`、`MARKD_TEST_WEBDAV_PASS`
//! - S3：`MARKD_TEST_S3`（endpoint，如 `http://192.168.10.100:9000`）、`MARKD_TEST_S3_BUCKET`、`MARKD_TEST_S3_ACCESS`、`MARKD_TEST_S3_SECRET`
//!
//! 覆盖：连接测试（run_probe）→ 初始化用户云目录 → 设备 A 上传 → 设备 B 拉取并首次打开（非缓存）→
//! 二次打开（秒开缓存命中）→ B 修改上传 → A 拉取看到新内容与历史版本 → 删除传播。

use std::sync::Arc;
use std::time::Duration;

use markd_core_cloud::backend::{CloudBackend, ProviderBackend};
use markd_core_cloud::index::Index;
use markd_core_cloud::model::{ProviderConfig, ProviderKind};
use markd_core_cloud::paths::sha256_hex;
use markd_core_cloud::provider::{ProbeReport, build_provider, run_probe};
use markd_core_cloud::sync::{SyncConfig, SyncEngine};
use markd_core_cloud::CloudPaths;

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// 本次运行独占的用户云目录名（避免与手工数据/历史运行冲突）。
fn run_user_dir(tag: &str) -> String {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
        % 1_000_000;
    format!("u_{tag}{n:06}")
}

struct Device {
    engine: SyncEngine,
    _dirs: (tempfile::TempDir, tempfile::TempDir),
}

fn device(cfg: &ProviderConfig, secret: &str, device_id: &str, device_name: &str) -> Device {
    let provider = build_provider(cfg, secret).expect("build_provider");
    let backend: Arc<dyn CloudBackend> = Arc::new(ProviderBackend::new(&cfg.id, provider));
    let paths_dir = tempfile::tempdir().unwrap();
    let idx_dir = tempfile::tempdir().unwrap();
    let paths = CloudPaths::new(paths_dir.path().join("cloud"));
    paths.ensure().unwrap();
    let index = Arc::new(Index::open(&idx_dir.path().join("index.db")).unwrap());
    let engine = SyncEngine::new(
        backend,
        index,
        paths,
        SyncConfig::new(&cfg.id, device_id, device_name),
    );
    Device {
        engine,
        _dirs: (paths_dir, idx_dir),
    }
}

fn print_report(tag: &str, cfg: &ProviderConfig, secret: &str) -> ProbeReport {
    let p = build_provider(cfg, secret).expect("build_provider");
    let r = run_probe(&*p);
    eprintln!(
        "[{tag}] probe all_ok={} rtt={:?}ms throughput={:?}B/s caps={:?}",
        r.all_ok(),
        r.rtt_ms,
        r.throughput_bps,
        r.caps
    );
    for s in &r.steps {
        eprintln!("[{tag}]   {} {} — {}", if s.ok { "✓" } else { "✗" }, s.name, s.detail);
    }
    r
}

/// 通用端到端同步验证：返回首次打开耗时（毫秒）与缓存命中耗时（毫秒）。
fn run_sync_flow(tag: &str, cfg: &ProviderConfig, secret: &str) -> (f64, f64) {
    let a = device(cfg, secret, "dev-a", "Mac-A");
    let b = device(cfg, secret, "dev-b", "Mac-B");

    let ws = a.engine.backend().init_workspace("acct-real", "Mac-A").expect("init_workspace A").workspace_id;
    assert!(!ws.is_empty());
    // 第二台设备在同一用户云目录上初始化：幂等成功
    let ws_b = b.engine.backend().init_workspace("acct-real", "Mac-B").expect("init_workspace B").workspace_id;
    assert_eq!(ws, ws_b, "同一用户云目录必须共享同一个 workspace");

    // A 新建：明文直接落在用户云目录 notes/ 下
    let body = format!("# {tag} 实测\n\n从云端下载要非常快。\n");
    let meta = a.engine.save_new_file("", &format!("{tag}-周报.md"), body.as_bytes()).unwrap();
    assert_eq!(meta.rev, 1);
    assert_eq!(meta.hash, sha256_hex(body.as_bytes()));

    // A 立刻打开：命中本地工作副本（零网络）
    let out_a = a.engine.open_fast(&meta.file_id).unwrap();
    assert!(out_a.from_cache);
    assert_eq!(std::fs::read_to_string(&out_a.path).unwrap(), body);

    // B 拉取变更列表
    let rep = b.engine.sync_pull(0).unwrap();
    eprintln!("[{tag}] B sync_pull: changes_applied={} errors={:?}", rep.changes_applied, rep.errors);
    assert_eq!(rep.changes_applied, 1, "{rep:?}");
    let local = b.engine.list_local().unwrap();
    assert_eq!(local.len(), 1);
    assert_eq!(local[0].rev, 1);

    // B 首次打开：未命中缓存 → 走网络下载（占位 → 进度 → 就绪）
    let out_b = b.engine.open_fast(&meta.file_id).unwrap();
    assert!(!out_b.from_cache, "首次打开必须走网络");
    assert_eq!(std::fs::read_to_string(&out_b.path).unwrap(), body);
    let first_ms = out_b.trace.total_ms;
    eprintln!(
        "[{tag}] B 首次打开: {:.1} ms (fetch {:.1} ms, {} 字节, 首段优先 {})",
        out_b.trace.total_ms,
        out_b.trace.fetch_ms,
        out_b.trace.bytes,
        out_b.trace.first_segment_used,
    );

    // B 二次打开：命中本地缓存，秒开
    let out_b2 = b.engine.open_fast(&meta.file_id).unwrap();
    assert!(out_b2.from_cache);
    assert_eq!(out_b2.trace.fetch_ms, 0.0);
    assert_eq!(std::fs::read_to_string(&out_b2.path).unwrap(), body);
    eprintln!("[{tag}] B 缓存命中打开: {:.2} ms", out_b2.trace.total_ms);

    // B 修改并上传
    std::fs::write(&out_b2.path, format!("{body}\nB 设备补充了一段。\n")).unwrap();
    b.engine.notify_local_saved(&meta.file_id).unwrap();
    let push = b.engine.sync_push().unwrap();
    assert_eq!(push.uploaded, 1, "{push:?}");

    // A 拉取 → 打开拿到新内容（本地副本过期需重下）
    let rep_a = a.engine.sync_pull(0).unwrap();
    assert_eq!(rep_a.changes_applied, 1, "{rep_a:?}");
    let out_a2 = a.engine.open_fast(&meta.file_id).unwrap();
    assert!(!out_a2.from_cache);
    assert_eq!(
        std::fs::read_to_string(&out_a2.path).unwrap(),
        format!("{body}\nB 设备补充了一段。\n")
    );

    // 历史版本从云端读回
    let v1 = a.engine.backend().read_version(&meta.file_id, 1).unwrap();
    assert_eq!(v1, body.as_bytes());
    let v2 = a.engine.backend().read_version(&meta.file_id, 2).unwrap();
    assert!(v2.ends_with("B 设备补充了一段。\n".as_bytes()));

    // 文件夹 + 大文件（跨首段 256KB，验证分片与哈希）往返
    a.engine.create_folder("", "实测目录").unwrap();
    let mut big = Vec::with_capacity(300 * 1024);
    for i in 0..300 * 1024u32 {
        big.push((i.wrapping_mul(131) % 251) as u8);
    }
    let big_meta = a.engine.save_new_file("实测目录", &format!("{tag}-大文件.bin"), &big).unwrap();
    b.engine.reconcile().unwrap();
    let out_big = b.engine.open_fast(&big_meta.file_id).unwrap();
    assert_eq!(std::fs::read(&out_big.path).unwrap(), big);
    assert!(b.engine.backend().list("实测目录", false).unwrap().iter().any(|m| m.name.ends_with("大文件.bin")));

    // 删除传播
    a.engine.delete_entry(&meta.file_id).unwrap();
    b.engine.sync_pull(0).unwrap();
    let entry = b.engine.index().get(&cfg.id, &meta.file_id).unwrap().unwrap();
    assert!(entry.deleted);
    assert!(b.engine.open_fast(&meta.file_id).is_err());

    (first_ms, out_b2.trace.total_ms)
}

#[test]
fn sftp_real_server() {
    let Some(hostport) = env("MARKD_TEST_SFTP") else {
        eprintln!("skip: MARKD_TEST_SFTP 未设置");
        return;
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().unwrap()),
        None => (hostport.clone(), 22u16),
    };
    let user = env("MARKD_TEST_SFTP_USER").unwrap_or_else(|| "root".into());
    let pass = env("MARKD_TEST_SFTP_PASS").unwrap_or_default();
    let root = env("MARKD_TEST_SFTP_ROOT").unwrap_or_else(|| "/root".into());
    let (tag, user_dir) = ("sftp", run_user_dir("sftp"));
    let cfg = ProviderConfig {
        id: "real-sftp".into(),
        name: "实测 SFTP".into(),
        kind: ProviderKind::Sftp {
            endpoint: host,
            port,
            root,
            root_prefix: "Markd".into(),
            user_dir,
            username: user.clone(),
            private_key_path: None,
        },
        lan_endpoint: None,
    };
    let r = print_report(tag, &cfg, &pass);
    assert!(r.all_ok(), "SFTP probe failed: {:?}", r.steps);
    let (first, hit) = run_sync_flow(tag, &cfg, &pass);
    eprintln!("[{tag}] 实测通过：首次打开 {first:.1} ms，缓存命中 {hit:.2} ms（用户 {user}）");
}

#[test]
fn webdav_real_server() {
    let Some(endpoint) = env("MARKD_TEST_WEBDAV") else {
        eprintln!("skip: MARKD_TEST_WEBDAV 未设置");
        return;
    };
    let user = env("MARKD_TEST_WEBDAV_USER").unwrap_or_default();
    let pass = env("MARKD_TEST_WEBDAV_PASS").unwrap_or_default();
    let (tag, user_dir) = ("webdav", run_user_dir("dav"));
    let cfg = ProviderConfig {
        id: "real-webdav".into(),
        name: "实测 WebDAV".into(),
        kind: ProviderKind::WebDav {
            endpoint,
            root: String::new(),
            root_prefix: "Markd".into(),
            user_dir,
            username: user.clone(),
        },
        lan_endpoint: None,
    };
    let r = print_report(tag, &cfg, &pass);
    assert!(r.all_ok(), "WebDAV probe failed: {:?}", r.steps);
    let (first, hit) = run_sync_flow(tag, &cfg, &pass);
    eprintln!("[{tag}] 实测通过：首次打开 {first:.1} ms，缓存命中 {hit:.2} ms（用户 {user}）");
}

#[test]
fn s3_real_server() {
    let Some(endpoint) = env("MARKD_TEST_S3") else {
        eprintln!("skip: MARKD_TEST_S3 未设置");
        return;
    };
    let bucket = env("MARKD_TEST_S3_BUCKET").unwrap_or_else(|| "markd".into());
    let access = env("MARKD_TEST_S3_ACCESS").unwrap_or_default();
    let secret = env("MARKD_TEST_S3_SECRET").unwrap_or_default();
    let (tag, user_dir) = ("s3", run_user_dir("s3"));
    let cfg = ProviderConfig {
        id: "real-s3".into(),
        name: "实测 S3".into(),
        kind: ProviderKind::S3 {
            endpoint,
            bucket,
            region: "us-east-1".into(),
            path_style: true,
            access_key_id: access.clone(),
            root_prefix: "Markd".into(),
            user_dir,
        },
        lan_endpoint: None,
    };
    let r = print_report(tag, &cfg, &secret);
    assert!(r.all_ok(), "S3 probe failed: {:?}", r.steps);
    let (first, hit) = run_sync_flow(tag, &cfg, &secret);
    eprintln!("[{tag}] 实测通过：首次打开 {first:.1} ms，缓存命中 {hit:.2} ms（access {access}）");
}

// 防止未用导入告警
#[allow(dead_code)]
fn _unused(_: Duration) {}
