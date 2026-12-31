//! 云盘文件夹整理：指定目录上传、文件夹结构保留、同名冲突策略、自动同步默认目录。

use std::path::{Path, PathBuf};
use std::time::Duration;

use markd_core_cloud::model::{
    CloudFileMeta, ProviderConfig, ProviderKind, WorkspaceState, is_markdown_name,
};
use markd_core_cloud::paths::CloudPaths;
use markd_core_cloud::worker::{
    CloudEvent, CloudHandle, CloudRequest, UploadConflictPolicy,
};

fn local_cfg(id: &str, root: &Path, user: &str) -> ProviderConfig {
    ProviderConfig {
        id: id.into(),
        name: format!("测试-{id}"),
        kind: ProviderKind::LocalDir {
            root: root.to_string_lossy().to_string(),
            root_prefix: "Markd".into(),
            user_dir: user.into(),
        },
        lan_endpoint: None,
    }
}

fn register_and_init(h: &CloudHandle, cfg: ProviderConfig, account: &str) {
    let id = cfg.id.clone();
    h.send(CloudRequest::RegisterProvider {
        config: cfg,
        secret: String::new(),
    })
    .unwrap();
    h.send(CloudRequest::InitWorkspace {
        provider_id: id.clone(),
        account_id: account.into(),
        device_name: "Mac".into(),
    })
    .unwrap();
    h.wait_for(Duration::from_secs(10), |e| {
        matches!(e, CloudEvent::WorkspaceReady { provider_id, .. } if provider_id == &id)
    })
    .expect("初始化应回传 WorkspaceReady");
}

fn list_remote(h: &CloudHandle, provider_id: &str) -> Vec<CloudFileMeta> {
    h.send(CloudRequest::ListRemote {
        provider_id: provider_id.into(),
        prefix: String::new(),
        recursive: true,
    })
    .unwrap();
    match h
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::Listed { provider_id: p, .. } if p == provider_id)
        })
        .expect("等待远端列表")
    {
        CloudEvent::Listed { files, .. } => files,
        _ => unreachable!(),
    }
}

fn upload_batch(
    h: &CloudHandle,
    provider_id: &str,
    sources: Vec<PathBuf>,
    target_parent: &str,
    keep_root_folder: bool,
    conflict: UploadConflictPolicy,
) -> (usize, usize, Vec<String>) {
    h.send(CloudRequest::UploadLocal {
        provider_id: provider_id.into(),
        sources,
        target_parent: target_parent.into(),
        keep_root_folder,
        conflict,
    })
    .unwrap();
    match h
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::UploadBatchDone { provider_id: p, .. } if p == provider_id)
        })
        .expect("等待上传批次结果")
    {
        CloudEvent::UploadBatchDone {
            uploaded,
            skipped,
            failed,
            ..
        } => (uploaded, skipped, failed),
        _ => unreachable!(),
    }
}

fn find_named(root: &Path, name: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && e.file_name().to_string_lossy() == name {
                out.push(p);
            } else if p.is_dir() {
                stack.push(p);
            }
        }
    }
    out
}

#[test]
fn folder_upload_preserves_structure_and_handles_conflicts() {
    let cloud_root = tempfile::tempdir().unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let src_parent = tempfile::tempdir().unwrap();
    let src = src_parent.path().join("项目A");
    std::fs::create_dir_all(src.join("子目录").join("空目录")).unwrap();
    std::fs::write(src.join("文档.md"), b"# v1\n").unwrap();
    std::fs::write(src.join("图.txt"), b"png-data").unwrap();
    std::fs::write(src.join(".hidden"), b"skip").unwrap();

    let handle = CloudHandle::spawn(CloudPaths::new(paths_dir.path().join("cloud"))).unwrap();
    register_and_init(
        &handle,
        local_cfg("p-up", cloud_root.path(), "u-folder"),
        "acct-up",
    );

    // 1) 上传到指定目录「工作」，保留顶层文件夹名与空文件夹
    let (up, skipped, failed) = upload_batch(
        &handle,
        "p-up",
        vec![src.clone()],
        "工作",
        true,
        UploadConflictPolicy::KeepBoth,
    );
    assert_eq!((up, skipped), (2, 0), "失败：{failed:?}");
    let files = list_remote(&handle, "p-up");
    let dirs: Vec<String> = files.iter().filter(|f| f.is_dir()).map(|f| f.rel_path()).collect();
    let names: Vec<String> = files.iter().filter(|f| !f.is_dir()).map(|f| f.rel_path()).collect();
    for expected in [
        "工作",
        "工作/项目A",
        "工作/项目A/子目录",
        "工作/项目A/子目录/空目录",
    ] {
        assert!(dirs.contains(&expected.to_string()), "缺少目录 {expected}，实际：{dirs:?}");
    }
    for expected in ["工作/项目A/文档.md", "工作/项目A/图.txt"] {
        assert!(names.contains(&expected.to_string()), "缺少文件 {expected}，实际：{names:?}");
    }
    assert!(
        !names.iter().any(|n| n.contains(".hidden")),
        "隐藏文件不应上传：{names:?}"
    );

    // 2) 再次上传同名 → 默认保留两者自动加序号
    let (up, skipped, failed) = upload_batch(
        &handle,
        "p-up",
        vec![src.clone()],
        "工作",
        true,
        UploadConflictPolicy::KeepBoth,
    );
    assert_eq!((up, skipped), (2, 0), "失败：{failed:?}");
    let names: Vec<String> = list_remote(&handle, "p-up")
        .into_iter()
        .filter(|f| !f.is_dir())
        .map(|f| f.rel_path())
        .collect();
    assert!(names.contains(&"工作/项目A/文档(1).md".to_string()), "实际：{names:?}");
    assert!(names.contains(&"工作/项目A/图(1).txt".to_string()), "实际：{names:?}");

    // 3) 跳过策略：不再新增
    let (up, skipped, failed) = upload_batch(
        &handle,
        "p-up",
        vec![src.clone()],
        "工作",
        true,
        UploadConflictPolicy::Skip,
    );
    assert_eq!((up, skipped), (0, 2), "失败：{failed:?}");

    // 4) 覆盖策略：更新同名文件（保留 file_id，rev 递增）
    std::fs::write(src.join("文档.md"), b"# v2\n").unwrap();
    let (up, skipped, failed) = upload_batch(
        &handle,
        "p-up",
        vec![src.join("文档.md")],
        "工作/项目A",
        false,
        UploadConflictPolicy::Overwrite,
    );
    assert_eq!((up, skipped), (1, 0), "失败：{failed:?}");
    let files = list_remote(&handle, "p-up");
    let doc = files
        .iter()
        .find(|f| f.rel_path() == "工作/项目A/文档.md")
        .expect("覆盖后仍应只有一份 文档.md");
    assert!(doc.rev >= 2, "覆盖应更新版本，实际 rev={}", doc.rev);
    let paths = find_named(cloud_root.path(), "文档.md");
    let hit = paths
        .iter()
        .find(|p| std::fs::read(p).unwrap_or_default() == b"# v2\n")
        .expect("覆盖后远端内容应为 v2");
    assert!(hit.exists());
}

#[test]
fn auto_local_upload_creates_default_folder_and_suffixes_collisions() {
    let cloud_root = tempfile::tempdir().unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let handle = CloudHandle::spawn(CloudPaths::new(paths_dir.path().join("cloud"))).unwrap();
    register_and_init(
        &handle,
        local_cfg("p-auto", cloud_root.path(), "u-auto"),
        "acct-auto",
    );

    // 1) 首次自动同步：目标目录「本地文档」不存在也会自动建出来
    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-auto".into(),
            parent: "本地文档".into(),
            name: "笔记.md".into(),
            data: b"v1".to_vec(),
            tag: 0,
            file_id: None,
            local_path: None,
        })
        .unwrap();
    let first_id = match handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::DocUploaded { tag: 0, .. })
        })
        .expect("首次自动同步应完成")
    {
        CloudEvent::DocUploaded { name, error, file_id, .. } => {
            assert!(error.is_none(), "首次自动同步失败：{error:?}");
            assert_eq!(name, "笔记.md");
            file_id.expect("应返回 file_id")
        }
        _ => unreachable!(),
    };

    // 2) 另一篇同名的本地文档自动同步：不覆盖已有文件，自动加 (1)
    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-auto".into(),
            parent: "本地文档".into(),
            name: "笔记.md".into(),
            data: b"other".to_vec(),
            tag: 0,
            file_id: None,
            local_path: None,
        })
        .unwrap();
    match handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::DocUploaded { tag: 0, .. })
        })
        .expect("第二篇自动同步应完成")
    {
        CloudEvent::DocUploaded { name, error, .. } => {
            assert!(error.is_none(), "第二篇自动同步失败：{error:?}");
            assert_eq!(name, "笔记(1).md");
        }
        _ => unreachable!(),
    }

    // 3) 已映射文档继续更新同一个 file_id，不应再产生新副本
    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-auto".into(),
            parent: "本地文档".into(),
            name: "笔记.md".into(),
            data: b"v2".to_vec(),
            tag: 0,
            file_id: Some(first_id.clone()),
            local_path: None,
        })
        .unwrap();
    match handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::DocUploaded { tag: 0, .. })
        })
        .expect("更新已映射文档应完成")
    {
        CloudEvent::DocUploaded { name, error, file_id, .. } => {
            assert!(error.is_none(), "更新失败：{error:?}");
            assert_eq!(name, "笔记.md");
            assert_eq!(file_id.as_deref(), Some(first_id.as_str()));
        }
        _ => unreachable!(),
    }

    let files = list_remote(&handle, "p-auto");
    let docs: Vec<&CloudFileMeta> = files
        .iter()
        .filter(|f| f.rel_path() == "本地文档/笔记.md" || f.rel_path() == "本地文档/笔记(1).md")
        .collect();
    assert_eq!(docs.len(), 2, "应恰好两份文档（一份原文件 + 一份冲突副本）：{files:?}");
    assert!(files.iter().any(|f| f.is_dir() && f.rel_path() == "本地文档"));
    let original = docs
        .iter()
        .find(|f| f.rel_path() == "本地文档/笔记.md")
        .unwrap();
    assert_eq!(original.rev, 2, "原文件应更新到第 2 版");
    let _ = is_markdown_name("笔记.md");
}

#[test]
fn inspect_workspace_restores_ready_state_after_worker_restart() {
    let cloud_root = tempfile::tempdir().unwrap();
    let paths1 = tempfile::tempdir().unwrap();
    let handle1 = CloudHandle::spawn(CloudPaths::new(paths1.path().join("cloud"))).unwrap();
    let cfg = local_cfg("p-probe", cloud_root.path(), "u-probe");
    handle1
        .send(CloudRequest::RegisterProvider {
            config: cfg.clone(),
            secret: String::new(),
        })
        .unwrap();
    handle1
        .send(CloudRequest::InitWorkspace {
            provider_id: "p-probe".into(),
            account_id: "acct-probe".into(),
            device_name: "Mac".into(),
        })
        .unwrap();
    let created = match handle1
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::WorkspaceReady { .. })
        })
        .expect("初始化应成功")
    {
        CloudEvent::WorkspaceReady { info, .. } => info,
        _ => unreachable!(),
    };
    drop(handle1);

    // 模拟 App 重启：新的后台线程 + 新的本地索引目录，云端目录仍然存在
    let paths2 = tempfile::tempdir().unwrap();
    let handle2 = CloudHandle::spawn(CloudPaths::new(paths2.path().join("cloud"))).unwrap();
    handle2
        .send(CloudRequest::RegisterProvider {
            config: cfg,
            secret: String::new(),
        })
        .unwrap();
    handle2
        .send(CloudRequest::InspectWorkspace {
            provider_id: "p-probe".into(),
        })
        .unwrap();
    match handle2
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::WorkspaceChecked { provider_id, .. } if provider_id == "p-probe")
        })
        .expect("等待云目录探测结果")
    {
        CloudEvent::WorkspaceChecked { state, .. } => match state {
            WorkspaceState::Ready(info) => {
                assert_eq!(info.workspace_id, created.workspace_id);
                assert_eq!(info.account_id, "acct-probe");
            }
            other => panic!("已初始化的云盘重启后应探测为 Ready，实际：{other:?}"),
        },
        _ => unreachable!(),
    }

    // 全新空目录则应探测为 NotInitialized
    let empty_root = tempfile::tempdir().unwrap();
    handle2
        .send(CloudRequest::RegisterProvider {
            config: local_cfg("p-empty", empty_root.path(), "u-empty"),
            secret: String::new(),
        })
        .unwrap();
    handle2
        .send(CloudRequest::InspectWorkspace {
            provider_id: "p-empty".into(),
        })
        .unwrap();
    match handle2
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::WorkspaceChecked { provider_id, .. } if provider_id == "p-empty")
        })
        .expect("等待空云盘探测结果")
    {
        CloudEvent::WorkspaceChecked { state, .. } => {
            assert_eq!(state, WorkspaceState::NotInitialized);
        }
        _ => unreachable!(),
    }
}
