//! 后台线程层面的「同步文件夹」联通测试：CloudHandle 请求 → 独立线程执行 → FolderStatus 回传。

use std::path::Path;
use std::time::Duration;

use markd_core_cloud::backend::CloudBackend;
use markd_core_cloud::model::{ProviderConfig, ProviderKind};
use markd_core_cloud::paths::CloudPaths;
use markd_core_cloud::worker::{CloudEvent, CloudHandle, CloudRequest, FolderLinkStatus};
use markd_core_cloud::{ConflictPolicy, SyncState};

fn find_file(root: &Path, name: &str) -> Option<std::path::PathBuf> {
    fn walk(dir: &Path, name: &str) -> Option<std::path::PathBuf> {
        let rd = std::fs::read_dir(dir).ok()?;
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && e.file_name().to_string_lossy() == name {
                return Some(p);
            }
            if p.is_dir() {
                if let Some(hit) = walk(&p, name) {
                    return Some(hit);
                }
            }
        }
        None
    }
    walk(root, name)
}

/// 等待满足条件的 FolderStatus。
fn wait_folder(handle: &CloudHandle, timeout: Duration, pred: impl Fn(&[FolderLinkStatus]) -> bool) -> Vec<FolderLinkStatus> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        assert!(!left.is_zero(), "等待 FolderStatus 超时");
        if let Some(CloudEvent::FolderStatus { links }) = handle.wait_for(left, |e| matches!(e, CloudEvent::FolderStatus { .. })) {
            if pred(&links) {
                return links;
            }
        }
    }
}

#[test]
fn worker_folder_sync_add_download_and_bidirectional_delete() {
    let cloud_root = tempfile::tempdir().unwrap();
    let local_root = tempfile::tempdir().unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let paths = CloudPaths::new(paths_dir.path().join("cloud"));
    let handle = CloudHandle::spawn(paths).unwrap();

    let cfg = ProviderConfig {
        id: "p-test".into(),
        name: "测试本地云盘".into(),
        kind: ProviderKind::LocalDir {
            root: cloud_root.path().to_string_lossy().to_string(),
            root_prefix: "Markd".into(),
            user_dir: "u_folder1".into(),
        },
        lan_endpoint: None,
    };
    handle
        .send(CloudRequest::RegisterProvider {
            config: cfg,
            secret: String::new(),
        })
        .unwrap();
    handle
        .send(CloudRequest::InitWorkspace {
            provider_id: "p-test".into(),
            account_id: "acct-folder".into(),
            device_name: "Mac".into(),
        })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::WorkspaceReady { .. } | CloudEvent::Error { .. }))
        .expect("等待初始化");
    assert!(matches!(ev, CloudEvent::WorkspaceReady { .. }), "初始化失败：{ev:?}");

    // 本地放一个文件 → 新增关联 → 自动上传到云端
    std::fs::write(local_root.path().join("笔记.md"), "hello folder sync").unwrap();
    handle
        .send(CloudRequest::FolderAdd {
            provider_id: "p-test".into(),
            cloud_root: "同步目录".into(),
            local_root: local_root.path().to_string_lossy().to_string(),
        })
        .unwrap();
    let links = wait_folder(&handle, Duration::from_secs(15), |l| {
        l.len() == 1 && !l[0].syncing && l[0].last_sync_ms > 0
    });
    assert!(links[0].ok, "首次同步失败：{}", links[0].summary);
    assert_eq!(links[0].summary, "上传 1");
    let link_id = links[0].link.id.clone();
    let remote_note = find_file(cloud_root.path(), "笔记.md").expect("云端应出现上传的文件");
    assert_eq!(std::fs::read_to_string(&remote_note).unwrap(), "hello folder sync");

    // 云端新增文件（通过云盘接口上传）→ 立即同步 → 本地出现该文件
    handle
        .send(CloudRequest::SaveNew {
            provider_id: "p-test".into(),
            parent: "同步目录".into(),
            name: "云端新建.md".into(),
            data: b"from cloud".to_vec(),
        })
        .unwrap();
    handle.wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::Meta { .. })).expect("等待云端保存");
    let before = links[0].last_sync_ms;
    handle.send(CloudRequest::FolderSyncNow { link_id: link_id.clone() }).unwrap();
    let links = wait_folder(&handle, Duration::from_secs(15), |l| {
        l.first().map(|x| !x.syncing && x.last_sync_ms > before).unwrap_or(false)
    });
    assert!(links[0].ok, "{}", links[0].summary);
    assert_eq!(std::fs::read_to_string(local_root.path().join("云端新建.md")).unwrap(), "from cloud");

    // 删除本地文件 → 立即同步 → 云端文件被删除
    std::fs::remove_file(local_root.path().join("云端新建.md")).unwrap();
    let before = links[0].last_sync_ms;
    // 时间戳同毫秒会撞上，稍等一毫秒确保 last_sync_ms 前进
    std::thread::sleep(Duration::from_millis(5));
    handle.send(CloudRequest::FolderSyncNow { link_id: link_id.clone() }).unwrap();
    let links = wait_folder(&handle, Duration::from_secs(15), |l| {
        l.first().map(|x| !x.syncing && x.last_sync_ms > before).unwrap_or(false)
    });
    assert!(links[0].ok, "{}", links[0].summary);
    assert!(links[0].summary.contains("删除云端 1"), "{}", links[0].summary);
    assert!(find_file(cloud_root.path(), "云端新建.md").is_none(), "云端应已删除");

    // 删除云端文件（通过云盘接口删除）→ 立即同步 → 本地文件被删除
    let meta = {
        // 通过 OpenByPath 找到不了 meta，这里直接用 ProviderBackend 查一遍
        use markd_core_cloud::provider::build_provider;
        let provider = build_provider(
            &ProviderConfig {
                id: "p-test".into(),
                name: "测试本地云盘".into(),
                kind: ProviderKind::LocalDir {
                    root: cloud_root.path().to_string_lossy().to_string(),
                    root_prefix: "Markd".into(),
                    user_dir: "u_folder1".into(),
                },
                lan_endpoint: None,
            },
            "",
        )
        .unwrap();
        let backend = markd_core_cloud::backend::ProviderBackend::new("p-test", provider);
        backend.find_by_rel("同步目录/笔记.md").unwrap().expect("云端笔记.md 存在")
    };
    handle
        .send(CloudRequest::Delete {
            provider_id: "p-test".into(),
            file_id: meta.file_id.clone(),
        })
        .unwrap();
    handle.wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::Synced { .. })).expect("等待删除");
    let before = links[0].last_sync_ms;
    std::thread::sleep(Duration::from_millis(5));
    handle.send(CloudRequest::FolderSyncNow { link_id: link_id.clone() }).unwrap();
    let links = wait_folder(&handle, Duration::from_secs(15), |l| {
        l.first().map(|x| !x.syncing && x.last_sync_ms > before).unwrap_or(false)
    });
    assert!(links[0].ok, "{}", links[0].summary);
    assert!(links[0].summary.contains("删除本地 1"), "{}", links[0].summary);
    assert!(!local_root.path().join("笔记.md").exists(), "本地应已删除");
    // 本地删除的文件进入本机回收站
    let trash = paths_dir.path().join("cloud").join("trash").join("folder-sync").join(&link_id);
    assert!(trash.exists(), "本地回收站应存在：{}", trash.display());

    // 暂停 / 恢复 / 解除关联
    handle
        .send(CloudRequest::FolderSetEnabled {
            link_id: link_id.clone(),
            enabled: false,
        })
        .unwrap();
    let links = wait_folder(&handle, Duration::from_secs(10), |l| l.first().map(|x| !x.link.enabled).unwrap_or(false));
    assert!(!links[0].link.enabled);
    handle.send(CloudRequest::FolderRemove { link_id: link_id.clone() }).unwrap();
    let links = wait_folder(&handle, Duration::from_secs(10), |l| l.is_empty());
    assert!(links.is_empty());
    // 解除关联不删除本地与云端文件
    assert!(local_root.path().exists());

    // 偏好下发不报错（冲突策略）
    handle
        .send(CloudRequest::SetSyncPrefs {
            sync_enabled: true,
            auto_sync: true,
            conflict_policy: ConflictPolicy::CloudWins,
        })
        .unwrap();
    handle.send(CloudRequest::FolderList).unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(5), |e| matches!(e, CloudEvent::FolderStatus { .. }))
        .expect("FolderList 应返回 FolderStatus");
    assert!(matches!(ev, CloudEvent::FolderStatus { links } if links.is_empty()));
    let _ = SyncState::default();
}
