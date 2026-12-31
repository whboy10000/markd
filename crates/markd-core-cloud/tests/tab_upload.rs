//! 标签页小云上传：CloudRequest::UploadDoc → 独立保存成云端文件 → CloudEvent::DocUploaded 回传 tag 与结果。

use std::time::Duration;

use markd_core_cloud::model::{ProviderConfig, ProviderKind};
use markd_core_cloud::paths::CloudPaths;
use markd_core_cloud::worker::{CloudEvent, CloudHandle, CloudRequest};

#[test]
fn upload_doc_reports_success_with_tag_and_failure_with_error() {
    let root = tempfile::tempdir().unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let handle = CloudHandle::spawn(CloudPaths::new(paths_dir.path().join("cloud"))).unwrap();

    // 未注册云盘时上传：应回传失败而不是静默丢失
    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "missing".into(),
            parent: String::new(),
            name: "未命名.md".into(),
            data: b"x".to_vec(),
            tag: 7,
            file_id: None,
            local_path: None,
        })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(5), |e| matches!(e, CloudEvent::DocUploaded { .. }))
        .expect("应收到 DocUploaded");
    match ev {
        CloudEvent::DocUploaded { tag, error, .. } => {
            assert_eq!(tag, 7);
            assert!(error.is_some(), "未注册云盘应返回错误");
        }
        _ => unreachable!(),
    }

    let cfg = ProviderConfig {
        id: "p-up".into(),
        name: "本地上传测试".into(),
        kind: ProviderKind::LocalDir {
            root: root.path().to_string_lossy().to_string(),
            root_prefix: "Markd".into(),
            user_dir: "u_up1".into(),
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
            provider_id: "p-up".into(),
            account_id: "acct-up".into(),
            device_name: "Mac".into(),
        })
        .unwrap();
    handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::WorkspaceReady { .. }))
        .expect("等待初始化");

    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-up".into(),
            parent: String::new(),
            name: "周报.md".into(),
            data: "# 周报\n\n- 完成了小云上传".as_bytes().to_vec(),
            tag: 42,
            file_id: None,
            local_path: None,
        })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::DocUploaded { tag: 42, .. }))
        .expect("应收到本次上传结果");
    match ev {
        CloudEvent::DocUploaded { provider_id, tag, name, error, .. } => {
            assert_eq!(provider_id, "p-up");
            assert_eq!(tag, 42);
            assert_eq!(name, "周报.md");
            assert!(error.is_none(), "上传失败：{error:?}");
        }
        _ => unreachable!(),
    }

    // 云端确实落盘了这份 Markdown（按文件名在根目录下递归查找）
    let mut found = None;
    let mut stack = vec![root.path().to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if e.file_name().to_string_lossy() == "周报.md" {
                found = Some(p);
            }
        }
    }
    let path = found.expect("云盘中应存在 周报.md");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "# 周报\n\n- 完成了小云上传");
}

/// 回归：从云端打开的文件改完再次上传，不应报「已存在同名项目」，
/// 而是更新原文件（rev+1、内容为新内容、云端仅一份文件）。
#[test]
fn reupload_same_name_updates_existing_file_instead_of_conflicting() {
    let root = tempfile::tempdir().unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let handle = CloudHandle::spawn(CloudPaths::new(paths_dir.path().join("cloud"))).unwrap();
    let cfg = ProviderConfig {
        id: "p-upd".into(),
        name: "重复上传测试".into(),
        kind: ProviderKind::LocalDir {
            root: root.path().to_string_lossy().to_string(),
            root_prefix: "Markd".into(),
            user_dir: "u_upd".into(),
        },
        lan_endpoint: None,
    };
    handle
        .send(CloudRequest::RegisterProvider { config: cfg, secret: String::new() })
        .unwrap();
    handle
        .send(CloudRequest::InitWorkspace {
            provider_id: "p-upd".into(),
            account_id: "acct-upd".into(),
            device_name: "Mac".into(),
        })
        .unwrap();
    handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::WorkspaceReady { .. }))
        .expect("等待初始化");

    // 1) 首次上传：新建
    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-upd".into(),
            parent: String::new(),
            name: "day03-笔记.md".into(),
            data: b"v1".to_vec(),
            tag: 1,
            file_id: None,
            local_path: None,
        })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::DocUploaded { tag: 1, .. }))
        .expect("首次上传应完成");
    match ev {
        CloudEvent::DocUploaded { error, .. } => assert!(error.is_none(), "首次上传失败：{error:?}"),
        _ => unreachable!(),
    }

    // 2) 修改内容后再次上传同名（模拟标签页小云上传，按同名查找原文件）：应更新而不是报错
    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-upd".into(),
            parent: String::new(),
            name: "day03-笔记.md".into(),
            data: b"v2-edited".to_vec(),
            tag: 2,
            file_id: None,
            local_path: None,
        })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::DocUploaded { tag: 2, .. }))
        .expect("再次上传应完成");
    match ev {
        CloudEvent::DocUploaded { error, .. } => assert!(error.is_none(), "再次上传不应报冲突：{error:?}"),
        _ => unreachable!(),
    }

    // 3) 云端只应有一份文件，内容为新版本
    handle
        .send(CloudRequest::ListRemote {
            provider_id: "p-upd".into(),
            prefix: String::new(),
            recursive: true,
        })
        .unwrap();
    let listed = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::Listed { .. }))
        .expect("应返回列表");
    let files: Vec<_> = match listed {
        CloudEvent::Listed { files, .. } => files.into_iter().filter(|f| !f.deleted && !f.is_dir()).collect(),
        _ => unreachable!(),
    };
    let same: Vec<_> = files.iter().filter(|f| f.name == "day03-笔记.md").collect();
    assert_eq!(same.len(), 1, "云端只应保留一份同名文件，实际：{files:?}");
    assert_eq!(same[0].rev, 2, "更新后 rev 应递增为 2");

    // 4) 带 file_id 上传（从云端打开的工作副本）：即使 parent 不同也更新原文件
    let fid = same[0].file_id.clone();
    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-upd".into(),
            parent: "其他目录".into(),
            name: "改过名.md".into(),
            data: b"v3-edited".to_vec(),
            tag: 3,
            file_id: Some(fid.clone()),
            local_path: None,
        })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::DocUploaded { tag: 3, .. }))
        .expect("带 file_id 上传应完成");
    match ev {
        CloudEvent::DocUploaded { error, .. } => assert!(error.is_none(), "带 file_id 上传失败：{error:?}"),
        _ => unreachable!(),
    }
    handle
        .send(CloudRequest::ListRemote {
            provider_id: "p-upd".into(),
            prefix: String::new(),
            recursive: true,
        })
        .unwrap();
    let listed = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::Listed { .. }))
        .expect("应返回列表");
    let files: Vec<_> = match listed {
        CloudEvent::Listed { files, .. } => files.into_iter().filter(|f| !f.deleted && !f.is_dir()).collect(),
        _ => unreachable!(),
    };
    assert_eq!(files.len(), 1, "带 file_id 上传应更新原文件而不是新增：{files:?}");
    assert_eq!(files[0].file_id, fid);
    assert_eq!(files[0].name, "day03-笔记.md", "仍更新原文件，不新建到其他目录");
    assert_eq!(files[0].rev, 3);
}

/// 本地文档自动云同步：上传结果要回传 `file_id` 与 `local_path`，界面层据此持久化
/// 「本地路径 → 云端文件」映射；后续带该 file_id 上传会更新同一份文件。
#[test]
fn upload_doc_returns_file_id_and_local_path_for_local_auto_sync() {
    let root = tempfile::tempdir().unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let handle = CloudHandle::spawn(CloudPaths::new(paths_dir.path().join("cloud"))).unwrap();
    let cfg = ProviderConfig {
        id: "p-local-sync".into(),
        name: "本地文档同步测试".into(),
        kind: ProviderKind::LocalDir {
            root: root.path().to_string_lossy().to_string(),
            root_prefix: "Markd".into(),
            user_dir: "u_local_sync".into(),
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
            provider_id: "p-local-sync".into(),
            account_id: "acct-local-sync".into(),
            device_name: "Mac".into(),
        })
        .unwrap();
    handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::WorkspaceReady { .. }))
        .expect("等待初始化");

    let local = "/tmp/markd-local-note.md".to_string();
    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-local-sync".into(),
            parent: String::new(),
            name: "本地笔记.md".into(),
            data: b"v1".to_vec(),
            tag: 0,
            file_id: None,
            local_path: Some(local.clone()),
        })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::DocUploaded { tag: 0, .. }))
        .expect("应收到自动上传结果");
    let fid = match ev {
        CloudEvent::DocUploaded {
            provider_id,
            name,
            error,
            file_id,
            local_path,
            ..
        } => {
            assert_eq!(provider_id, "p-local-sync");
            assert_eq!(name, "本地笔记.md");
            assert_eq!(local_path.as_deref(), Some(local.as_str()));
            assert!(error.is_none(), "上传失败：{error:?}");
            file_id.expect("成功结果应带上云端 file_id")
        }
        _ => unreachable!(),
    };

    // 用回传的 file_id 再次上传：更新同一份云端文件，不新建
    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-local-sync".into(),
            parent: String::new(),
            name: "本地笔记.md".into(),
            data: b"v2".to_vec(),
            tag: 0,
            file_id: Some(fid.clone()),
            local_path: Some(local.clone()),
        })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::DocUploaded { .. }))
        .expect("应收到再次上传结果");
    match ev {
        CloudEvent::DocUploaded { file_id, error, .. } => {
            assert!(error.is_none(), "再次上传失败：{error:?}");
            assert_eq!(file_id.as_deref(), Some(fid.as_str()), "应更新同一份文件");
        }
        _ => unreachable!(),
    }
}
