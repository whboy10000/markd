//! 同步矩阵：两台设备共享同一个用户云目录（LocalDir 提供方）下的端到端行为。

use std::path::PathBuf;
use std::sync::Arc;

use markd_core_cloud::backend::{CloudBackend, ProviderBackend};
use markd_core_cloud::index::Index;
use markd_core_cloud::model::{CloudFileMeta, ProviderConfig, ProviderKind};
use markd_core_cloud::paths::sha256_hex;
use markd_core_cloud::provider::{build_provider, run_probe};
use markd_core_cloud::sync::{OpenEvent, SyncConfig, SyncEngine, SyncFileAction};
use markd_core_cloud::{CloudPaths, Index as _IndexReexport};

struct Device {
    engine: SyncEngine,
    _dirs: (tempfile::TempDir, tempfile::TempDir),
}

/// 在共享云根目录上创建一台设备（独立本地缓存路径 + 独立索引）。
fn device(cloud_root: &tempfile::TempDir, device_id: &str, device_name: &str) -> Device {
    let cfg = ProviderConfig {
        id: "nas".into(),
        name: "家里 NAS".into(),
        kind: ProviderKind::LocalDir {
            root: cloud_root.path().to_string_lossy().to_string(),
            root_prefix: "Markd".into(),
            user_dir: "u_1001".into(),
        },
        lan_endpoint: None,
    };
    let provider = build_provider(&cfg, "").unwrap();
    let report = run_probe(&*provider);
    assert!(report.all_ok(), "probe failed: {:?}", report.steps);
    let backend: Arc<dyn CloudBackend> = Arc::new(ProviderBackend::new("nas", provider));

    let paths_dir = tempfile::tempdir().unwrap();
    let idx_dir = tempfile::tempdir().unwrap();
    let paths = CloudPaths::new(paths_dir.path().join("cloud"));
    paths.ensure().unwrap();
    let index = Arc::new(Index::open(&idx_dir.path().join("index.db")).unwrap());

    let engine = SyncEngine::new(
        backend,
        index,
        paths,
        SyncConfig::new("nas", device_id, device_name),
    );
    Device {
        engine,
        _dirs: (paths_dir, idx_dir),
    }
}

fn init(e: &SyncEngine) -> String {
    e.backend().init_workspace("acct-1", "Mac").unwrap().workspace_id
}

#[test]
fn probe_config_and_cloud_dir_layout() {
    let cloud = tempfile::tempdir().unwrap();
    let d = device(&cloud, "dev-a", "Mac-A");
    let ws = init(&d.engine);
    assert!(!ws.is_empty());
    // 用户云目录固定布局：<root>/Markd/users/u_1001/{notes,assets,.markd/...}
    let user_dir = cloud.path().join("Markd/users/u_1001");
    assert!(user_dir.join("notes").is_dir());
    assert!(user_dir.join(".markd/workspace.json").is_file());
    assert!(user_dir.join(".markd/manifest.json").is_file());
    assert!(user_dir.join(".markd/locks").is_dir());
    // 幂等
    let ws2 = d.engine.backend().init_workspace("acct-1", "Mac-A").unwrap().workspace_id;
    assert_eq!(ws, ws2);
    // 其他账号占用同一目录被拒绝
    let other = d.engine.backend().init_workspace("acct-2", "Windows").unwrap_err();
    assert!(matches!(other, markd_core_cloud::CloudError::WorkspaceOccupied { .. }), "{other}");
}

#[test]
fn save_open_cache_hit_and_cross_device_sync() {
    let cloud = tempfile::tempdir().unwrap();
    let a = device(&cloud, "dev-a", "Mac-A");
    let b = device(&cloud, "dev-b", "Mac-B");
    init(&a.engine);
    assert!(b.engine.backend().init_workspace("acct-1", "Mac-B").is_ok());

    // A 新建文件（自动写工作副本）
    let body = "# 周报\n\n本周完成云盘同步第一期。\n";
    let meta = a.engine.save_new_file("", "周报.md", body.as_bytes()).unwrap();
    assert_eq!(meta.rev, 1);
    assert_eq!(meta.hash, sha256_hex(body.as_bytes()));
    // 明文直接落在 notes/ 下，用户在云盘里能直接看到
    let cloud_file = cloud.path().join("Markd/users/u_1001/notes/周报.md");
    assert_eq!(std::fs::read_to_string(&cloud_file).unwrap(), body);

    // A 立刻打开：命中本地工作副本（零网络）
    let out_a = a.engine.open_fast(&meta.file_id).unwrap();
    assert!(out_a.from_cache);
    assert_eq!(std::fs::read_to_string(&out_a.path).unwrap(), body);

    // B 拉取变更
    let rep = b.engine.sync_pull(0).unwrap();
    assert_eq!(rep.changes_applied, 1);
    // 同步报告记录逐文件明细（供「查看同步详情」展示）
    assert_eq!(rep.files.len(), 1, "{:?}", rep.files);
    assert_eq!(rep.files[0].name, "周报.md");
    assert_eq!(rep.files[0].action, SyncFileAction::Download);
    let local = b.engine.list_local().unwrap();
    assert_eq!(local.len(), 1);
    assert_eq!(local[0].file_id, meta.file_id);
    assert_eq!(local[0].rev, 1);

    // B 第一次打开：未命中 → 占位 → 进度 → 就绪
    let mut events: Vec<String> = Vec::new();
    let out_b = b
        .engine
        .open(&meta.file_id, &mut |ev| match ev {
            OpenEvent::Placeholder(m) => events.push(format!("placeholder:{}", m.name)),
            OpenEvent::Progress { downloaded, total, first_segment_done } => {
                events.push(format!("progress:{downloaded}/{:?}:{first_segment_done}", total))
            }
            OpenEvent::Ready { from_cache, .. } => events.push(format!("ready:{from_cache}")),
        })
        .unwrap();
    assert!(!out_b.from_cache);
    assert_eq!(std::fs::read_to_string(&out_b.path).unwrap(), body);
    assert_eq!(events[0], "placeholder:周报.md");
    assert!(events.iter().any(|e| e == "ready:false"), "{events:?}");
    assert!(!out_b.trace.cache_hit);
    assert!(out_b.trace.bytes > 0);

    // B 第二次打开：命中缓存
    let out_b2 = b.engine.open_fast(&meta.file_id).unwrap();
    assert!(out_b2.from_cache);
    assert!(!out_b2.trace.first_segment_used);
    assert_eq!(out_b2.trace.fetch_ms, 0.0);
    assert!(out_b2.trace.total_ms < 50.0, "cache hit too slow: {:?}", out_b2.trace);

    // B 修改并保存 → 上传
    std::fs::write(&out_b2.path, "# 周报\n\nB 设备补充了一段。\n").unwrap();
    // 改 mtime 以确保脏检测可靠（写文件本身已更新 mtime）
    b.engine.notify_local_saved(&meta.file_id).unwrap();
    assert_eq!(b.engine.status().unwrap().pending_uploads, 1);
    let push = b.engine.sync_push().unwrap();
    assert_eq!(push.uploaded, 1, "{push:?}");
    assert_eq!(push.files.len(), 1, "{:?}", push.files);
    assert_eq!(push.files[0].name, "周报.md");
    assert_eq!(push.files[0].action, SyncFileAction::Upload);
    assert_eq!(std::fs::read_to_string(&cloud_file).unwrap(), "# 周报\n\nB 设备补充了一段。\n");

    // A 拉取：本地副本内容已过期 → 索引清除本地副本记录，下次打开重新下载到新内容
    let rep_a = a.engine.sync_pull(0).unwrap();
    assert_eq!(rep_a.changes_applied, 1);
    assert_eq!(rep_a.files.len(), 1, "{:?}", rep_a.files);
    assert_eq!(rep_a.files[0].name, "周报.md");
    assert_eq!(rep_a.files[0].action, SyncFileAction::Download);
    let out_a2 = a.engine.open_fast(&meta.file_id).unwrap();
    assert_eq!(std::fs::read_to_string(&out_a2.path).unwrap(), "# 周报\n\nB 设备补充了一段。\n");
    assert!(!out_a2.from_cache, "stale local copy must be refetched");

    // 历史版本可从云端读回
    let v1 = a.engine.backend().read_version(&meta.file_id, 1).unwrap();
    assert_eq!(v1, body.as_bytes());
    let v2 = a.engine.backend().read_version(&meta.file_id, 2).unwrap();
    assert_eq!(v2, "# 周报\n\nB 设备补充了一段。\n".as_bytes());
}

#[test]
fn large_file_uses_first_segment_then_chunks_and_verifies_hash() {
    let cloud = tempfile::tempdir().unwrap();
    let a = device(&cloud, "dev-a", "Mac-A");
    let b = device(&cloud, "dev-b", "Mac-B");
    init(&a.engine);
    b.engine.backend().init_workspace("acct-1", "Mac-B").unwrap();

    // 600 KB：大于 256 KB 首段 → 首段 + 1 个 1MB 分片内的剩余部分
    let mut data = Vec::with_capacity(600 * 1024);
    for i in 0..600 * 1024u32 {
        data.push((i.wrapping_mul(131) % 251) as u8);
    }
    let meta = a.engine.save_new_file("", "大文件.md", &data).unwrap();
    a.engine.sync_pull(0).unwrap();
    b.engine.sync_pull(0).unwrap();

    let mut progress: Vec<(u64, Option<u64>, bool)> = Vec::new();
    let out = b
        .engine
        .open(&meta.file_id, &mut |ev| {
            if let OpenEvent::Progress { downloaded, total, first_segment_done } = ev {
                progress.push((downloaded, total, first_segment_done));
            }
        })
        .unwrap();
    assert_eq!(std::fs::read(&out.path).unwrap(), data);
    assert!(out.trace.first_segment_used, "600KB file must use first segment then continue");
    // 第一发进度恰好是首段 256 KB，且标了 first_segment_done
    assert_eq!(progress[0].0, 256 * 1024);
    assert!(progress[0].1.is_some());
    assert!(progress[0].2);
    assert_eq!(progress.last().unwrap().0, data.len() as u64);
    // 中间必须有多次进度（分片）
    assert!(progress.len() >= 2, "{progress:?}");
}

#[test]
fn checksum_mismatch_is_rejected_and_part_file_removed() {
    // 伪造一个 hash 不一致的元数据：下载后必须报错且不产生工作副本
    let cloud = tempfile::tempdir().unwrap();
    let a = device(&cloud, "dev-a", "Mac-A");
    init(&a.engine);
    let meta = a.engine.save_new_file("", "a.md", b"hello").unwrap();
    // 直接改云端文件内容而清单 hash 不变（模拟传输损坏 / 被外部篡改）
    let p = cloud.path().join("Markd/users/u_1001/notes/a.md");
    std::fs::write(&p, b"hellX").unwrap();
    // 清掉 A 的本地工作副本记录，强制重新下载
    let paths_dir = tempfile::tempdir().unwrap();
    let c = device(&cloud, "dev-c", "Mac-C");
    c.engine.backend().init_workspace("acct-1", "Mac-C").unwrap();
    c.engine.sync_pull(0).unwrap();
    let err = c.engine.open_fast(&meta.file_id).unwrap_err();
    assert!(matches!(err, markd_core_cloud::CloudError::ChecksumMismatch { .. }), "{err}");
    assert!(c.engine.paths().part_file("nas", &meta.file_id).exists() == false);
    assert!(c.engine.paths().work_dir("nas", &meta.file_id).join("a.md").exists() == false);
    let _ = paths_dir;
}

#[test]
fn conflict_creates_conflict_copy_on_both_sides() {
    let cloud = tempfile::tempdir().unwrap();
    let a = device(&cloud, "dev-a", "Mac-A");
    let b = device(&cloud, "dev-b", "Mac-B");
    init(&a.engine);
    b.engine.backend().init_workspace("acct-1", "Mac-B").unwrap();
    let meta = a.engine.save_new_file("", "笔记.md", b"base").unwrap();
    a.engine.sync_pull(0).unwrap();
    b.engine.sync_pull(0).unwrap();
    let a_path = a.engine.open_fast(&meta.file_id).unwrap().path;
    let b_path = b.engine.open_fast(&meta.file_id).unwrap().path;

    // 两台设备都改（都基于 rev 1）
    std::fs::write(&a_path, b"from-A").unwrap();
    a.engine.notify_local_saved(&meta.file_id).unwrap();
    std::fs::write(&b_path, b"from-B").unwrap();
    b.engine.notify_local_saved(&meta.file_id).unwrap();

    // A 先上传成功（rev 2）
    let push_a = a.engine.sync_push().unwrap();
    assert_eq!(push_a.uploaded, 1);
    // B 后上传 → 冲突：本地内容另存为冲突副本，原文件回到云端版本
    let push_b = b.engine.sync_push().unwrap();
    assert_eq!(push_b.uploaded, 0);
    assert_eq!(push_b.conflicts.len(), 1, "{push_b:?}");
    let c = &push_b.conflicts[0];
    assert_eq!(c.file_id, meta.file_id);
    assert!(c.copy_name.contains("冲突副本"), "{}", c.copy_name);
    assert!(!c.copy_file_id.is_empty());

    // 云端：原文件是 A 的内容，冲突副本是 B 的内容，都明文可读
    let user_dir = cloud.path().join("Markd/users/u_1001/notes");
    assert_eq!(std::fs::read(user_dir.join("笔记.md")).unwrap(), b"from-A");
    assert_eq!(std::fs::read(user_dir.join(&c.copy_name)).unwrap(), b"from-B");

    // B 打开原文件拿到 A 的版本；打开冲突副本拿到自己的版本
    let orig = b.engine.open_fast(&meta.file_id).unwrap();
    assert_eq!(std::fs::read(&orig.path).unwrap(), b"from-A");
    let copy = b.engine.open_fast(&c.copy_file_id).unwrap();
    assert_eq!(std::fs::read(&copy.path).unwrap(), b"from-B");

    // A 拉取后也能看到冲突副本
    a.engine.sync_pull(0).unwrap();
    let list = a.engine.backend().list("", true).unwrap();
    assert!(list.iter().any(|m| m.file_id == c.copy_file_id && m.name == c.copy_name));
}

#[test]
fn rename_move_and_delete_propagate_across_devices() {
    let cloud = tempfile::tempdir().unwrap();
    let a = device(&cloud, "dev-a", "Mac-A");
    let b = device(&cloud, "dev-b", "Mac-B");
    init(&a.engine);
    b.engine.backend().init_workspace("acct-1", "Mac-B").unwrap();

    let dir = a.engine.create_folder("", "工作").unwrap();
    assert!(dir.is_dir());
    let meta = a.engine.save_new_file("工作", "a.md", b"aaa").unwrap();
    a.engine.sync_pull(0).unwrap();
    b.engine.sync_pull(0).unwrap();
    let _ = b.engine.open_fast(&meta.file_id).unwrap();

    // A 把文件改名并移动到根目录
    let moved = a.engine.rename_entry(&meta.file_id, "", "a-新.md").unwrap();
    assert_eq!(moved.parent, "");
    assert_eq!(moved.name, "a-新.md");
    assert_eq!(moved.rev, meta.rev + 1);
    let user_notes = cloud.path().join("Markd/users/u_1001/notes");
    assert!(!user_notes.join("工作/a.md").exists());
    assert_eq!(std::fs::read(user_notes.join("a-新.md")).unwrap(), b"aaa");

    // B 拉取后：名字已更新，本地工作副本也跟着改名，本地副本仍然有效（无需重新下载）
    b.engine.sync_pull(0).unwrap();
    let entry = b.engine.index().get("nas", &meta.file_id).unwrap().unwrap();
    assert_eq!(entry.rel_path(), "a-新.md");
    let out = b.engine.open_fast(&meta.file_id).unwrap();
    assert!(out.from_cache, "renamed file should keep valid local copy");
    assert_eq!(out.path.file_name().unwrap().to_string_lossy(), "a-新.md");
    assert_eq!(std::fs::read(&out.path).unwrap(), b"aaa");

    // A 删除 → B 拉取后条目删除、工作副本进本地回收站
    a.engine.delete_entry(&meta.file_id).unwrap();
    assert!(!user_notes.join("a-新.md").exists());
    b.engine.sync_pull(0).unwrap();
    let entry = b.engine.index().get("nas", &meta.file_id).unwrap().unwrap();
    assert!(entry.deleted);
    assert!(!b.engine.paths().work_dir("nas", &meta.file_id).exists());
    assert!(b.engine.open_fast(&meta.file_id).is_err());
    // A 的云端回收目录里留有副本
    let trash = cloud.path().join("Markd/users/u_1001/.markd/trash");
    let names: Vec<String> = std::fs::read_dir(&trash)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert!(names.iter().any(|n| n.ends_with("-a-新.md")), "{names:?}");
    // 云端清单里保留墓碑（rev 进位）
    let backend = a.engine.backend();
    let changes = backend.changes(0, 0).unwrap();
    let last = changes.changes.iter().find(|c| c.file_id == meta.file_id).unwrap();
    assert_eq!(last.kind, markd_core_cloud::ChangeKind::Delete);
}

#[test]
fn reconcile_repairs_index_when_changes_were_missed() {
    let cloud = tempfile::tempdir().unwrap();
    let a = device(&cloud, "dev-a", "Mac-A");
    let b = device(&cloud, "dev-b", "Mac-B");
    init(&a.engine);
    b.engine.backend().init_workspace("acct-1", "Mac-B").unwrap();

    // B 先拉到游标 0（空）
    assert_eq!(b.engine.sync_pull(0).unwrap().changes_applied, 0);
    // A 上传两个文件，但 B 不调用 sync_pull（模拟离线期间漏掉变更）
    let m1 = a.engine.save_new_file("", "1.md", b"one").unwrap();
    let m2 = a.engine.save_new_file("", "2.md", b"two").unwrap();
    assert!(b.engine.index().all("nas").unwrap().is_empty());

    let rep = b.engine.reconcile().unwrap();
    assert_eq!(rep.changes_applied, 2, "{rep:?}");
    let ids: Vec<String> = b.engine.list_local().unwrap().into_iter().map(|e| e.file_id).collect();
    assert!(ids.contains(&m1.file_id) && ids.contains(&m2.file_id));
    let out = b.engine.open_fast(&m1.file_id).unwrap();
    assert_eq!(std::fs::read(&out.path).unwrap(), b"one");

    // 通过 A 的引擎正常删除，reconcile 才能从清单看出（B 从未缓存过该文件 → 直接标墓碑）
    a.engine.delete_entry(&m2.file_id).unwrap();
    b.engine.reconcile().unwrap();
    assert!(b.engine.index().get("nas", &m2.file_id).unwrap().unwrap().deleted);
}

#[test]
fn large_batch_of_files_lists_and_usage() {
    let cloud = tempfile::tempdir().unwrap();
    let a = device(&cloud, "dev-a", "Mac-A");
    init(&a.engine);
    let mut total = 0u64;
    for i in 0..12 {
        let data = format!("file {i} content").into_bytes();
        total += data.len() as u64;
        a.engine
            .save_new_file("", &format!("f{i:02}.md"), &data)
            .unwrap();
    }
    let listed = a.engine.backend().list("", true).unwrap();
    assert_eq!(listed.len(), 12);
    let q = a.engine.backend().usage().unwrap();
    assert_eq!(q.file_count, 12);
    assert_eq!(q.bytes_used, total);
    // 按路径找
    let found = a.engine.backend().find_by_rel("f05.md").unwrap().unwrap();
    assert_eq!(found.name, "f05.md");
}

// 让未直接使用的 re-export 不触发告警（保持公共 API 被测试引用）
#[allow(dead_code)]
fn _type_checks(_: Option<CloudFileMeta>, _: Option<PathBuf>, _: Option<_IndexReexport>) {}
