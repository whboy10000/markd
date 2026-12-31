//! 官方云盘端到端：真实 HTTP 打到 `markd-backend` 的 `/api/v1/cloud/*`。
//!
//! 需要环境变量 `MARKD_CLOUD_BASE`（如 `http://127.0.0.1:8080`）与 `MARKD_CLOUD_TOKEN`
//! （登录后拿到的 access token）；未设置时跳过，保证 `cargo test` 无外部依赖。

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use markd_core_cloud::backend::{CloudBackend, OfficialBackend};
use markd_core_cloud::client::{CloudClient, StaticToken};
use markd_core_cloud::index::Index;
use markd_core_cloud::sync::{OpenEvent, SyncConfig, SyncEngine};
use markd_core_cloud::CloudPaths;

struct Device {
    engine: SyncEngine,
    _dirs: (tempfile::TempDir, tempfile::TempDir, tempfile::TempDir),
}

fn official(device_id: &str, base: &str, token: &str) -> Device {
    let client = CloudClient::new(base, Arc::new(StaticToken(token.to_string())), device_id);
    let backend: Arc<dyn CloudBackend> = Arc::new(OfficialBackend::new(client));
    let paths_dir = tempfile::tempdir().unwrap();
    let idx_dir = tempfile::tempdir().unwrap();
    let cfg_dir = tempfile::tempdir().unwrap();
    let paths = CloudPaths::new(paths_dir.path().join("cloud"));
    paths.ensure().unwrap();
    let index = Arc::new(Index::open(&idx_dir.path().join("index.db")).unwrap());
    let mut cfg = SyncConfig::new("official", device_id, device_id);
    cfg.device_id = device_id.to_string();
    let engine = SyncEngine::new(backend, index, paths, cfg);
    let _ = &cfg_dir;
    Device {
        engine,
        _dirs: (paths_dir, idx_dir, cfg_dir),
    }
}

#[test]
fn official_backend_e2e() {
    let Ok(base) = std::env::var("MARKD_CLOUD_BASE") else {
        eprintln!("skip: MARKD_CLOUD_BASE 未设置");
        return;
    };
    let Ok(token) = std::env::var("MARKD_CLOUD_TOKEN") else {
        eprintln!("skip: MARKD_CLOUD_TOKEN 未设置");
        return;
    };
    let base = base.trim_end_matches('/').to_string();
    let uniq = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
    let a = official("official-dev-a", &base, &token);
    let b = official("official-dev-b", &base, &token);

    // 1) ping / workspace / usage 基础面
    let ping = a.engine.backend().usage().unwrap();
    assert!(ping.quota_bytes.unwrap_or(0) > 0, "quota should be positive: {:?}", ping);
    let ws = a
        .engine
        .backend()
        .init_workspace("acct-official", "dev-a")
        .unwrap();
    assert!(!ws.workspace_id.is_empty());
    let ws2 = a.engine.backend().workspace().unwrap();
    assert!(matches!(ws2, markd_core_cloud::WorkspaceState::Ready(_)));

    // 2) 设备 A 新建文件并上传
    let name = format!("官方云盘测试-{uniq}.md");
    let body = "第一段：官方云盘端到端 😀\n\n第二段：这是一段用来验证上传、下载与秒开的中文内容。\n";
    let meta = a.engine.save_new_file("", &name, body.as_bytes()).unwrap();
    assert_eq!(meta.name, name);
    assert_eq!(meta.rev, 1);
    // save_new_file 直接写云端并把本地副本标为已同步
    let st = a.engine.status().unwrap();
    assert_eq!(st.pending_uploads, 0);

    // 3) 设备 B 拉取 → 打开（未缓存，走首段+分片下载）→ 再开（命中本地缓存，秒开）
    let pulled = b.engine.sync_pull(0).unwrap();
    assert!(pulled.errors.is_empty(), "pull: {:?}", pulled);
    assert!(pulled.changes_applied >= 1, "pull: {:?}", pulled);
    let mut events = Vec::new();
    let out = b
        .engine
        .open(&meta.file_id, &mut |ev| events.push(ev))
        .unwrap();
    assert!(!out.from_cache, "first open should download");
    assert_eq!(std::fs::read_to_string(&out.path).unwrap(), body);
    assert!(out.meta.hash.len() == 64, "sha256 hex");
    assert!(events.iter().any(|e| matches!(e, OpenEvent::Placeholder(_))));
    let out2 = b.engine.open_fast(&meta.file_id).unwrap();
    assert!(out2.from_cache, "second open must hit cache");
    assert_eq!(std::fs::read(&out2.path).unwrap(), body.as_bytes().to_vec());

    // 4) A 修改 → 推送；B 拉取到新版本
    let body2 = "第一段（修订）：来自设备 A 的更新。\n\n第二段：新版内容，验证版本号递增与历史版本读回。\n";
    let a_path = a.engine.paths().work_file("official", &meta.file_id, &name);
    assert!(a_path.is_file(), "A work copy at {a_path:?}");
    std::fs::write(&a_path, body2).unwrap();
    a.engine.notify_local_saved(&meta.file_id).unwrap();
    let push2 = a.engine.sync_push().unwrap();
    assert!(push2.uploaded >= 1, "second push: {:?}", push2);
    let head = a.engine.backend().stat(&meta.file_id).unwrap().unwrap();
    assert_eq!(head.rev, 2);
    let old = a.engine.backend().read_version(&meta.file_id, 1).unwrap();
    assert_eq!(String::from_utf8(old).unwrap(), body);
    let pulled2 = b.engine.sync_pull(0).unwrap();
    assert!(pulled2.errors.is_empty(), "pull2: {:?}", pulled2);
    assert!(pulled2.changes_applied >= 1, "pull2: {:?}", pulled2);
    let out3 = b.engine.open_fast(&meta.file_id).unwrap();
    assert_eq!(std::fs::read_to_string(&out3.path).unwrap(), body2);

    // 5) 冲突：A 和 B 同时基于 rev2 修改，A 先推，B 再拉 → 冲突副本
    let body_b = "设备 B 的并发修改。\n";
    std::fs::write(&out3.path, body_b).unwrap();
    b.engine.notify_local_saved(&meta.file_id).unwrap();
    let body_a3 = "设备 A 的并发修改。\n";
    std::fs::write(&a_path, body_a3).unwrap();
    a.engine.notify_local_saved(&meta.file_id).unwrap();
    let push3 = a.engine.sync_push().unwrap();
    assert!(push3.uploaded >= 1, "push3: {:?}", push3);
    let pull_b = b.engine.sync_pull(0).unwrap();
    let _ = pull_b;
    let push_b = b.engine.sync_push().unwrap();
    // 要么在 pull 时已生成冲突副本，要么在 push 冲突时生成
    let has_conflict = !pull_b.conflicts.is_empty() || !push_b.conflicts.is_empty();
    assert!(has_conflict, "expected conflict copy; pull={:?} push={:?}", pull_b, push_b);

    // 6) 文件夹、重命名、删除跨设备传播
    let folder = a.engine.create_folder("", &format!("资料-{uniq}")).unwrap();
    assert!(folder.is_dir());
    let moved = a.engine.rename_entry(&meta.file_id, &folder.rel_path(), &format!("归档-{uniq}.md")).unwrap();
    assert_eq!(moved.parent, folder.rel_path());
    let pull_f = b.engine.sync_pull(0).unwrap();
    let _ = pull_f;
    let listed = b.engine.list_remote("", true).unwrap();
    assert!(listed.iter().any(|f| f.file_id == folder.file_id && f.is_dir()));
    assert!(listed.iter().any(|f| f.file_id == meta.file_id && f.name == format!("归档-{uniq}.md")));
    a.engine.delete_entry(&meta.file_id).unwrap();
    let pulled_d = b.engine.sync_pull(0).unwrap();
    let _ = pulled_d;
    let after = b.engine.list_remote("", true).unwrap();
    assert!(!after.iter().any(|f| f.file_id == meta.file_id && !f.deleted));
    // 清理目录
    a.engine.delete_entry(&folder.file_id).unwrap();

    // 7) usage 可达且配额一致
    let usage = a.engine.backend().usage().unwrap();
    assert_eq!(usage.quota_bytes, ping.quota_bytes);
}
