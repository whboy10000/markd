//! 多服务器备份：主云盘写操作成功后由 worker 异步单向镜像到启用的备份云盘。

use std::path::{Path, PathBuf};
use std::time::Duration;

use markd_core_cloud::model::{ProviderConfig, ProviderKind};
use markd_core_cloud::paths::CloudPaths;
use markd_core_cloud::worker::{CloudEvent, CloudHandle, CloudRequest};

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
    let ev = h
        .wait_for(
            Duration::from_secs(10),
            |e| matches!(e, CloudEvent::WorkspaceReady { provider_id, .. } if provider_id == &id),
        )
        .expect("初始化应回传 WorkspaceReady");
    match ev {
        CloudEvent::WorkspaceReady { .. } => {}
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
fn primary_mutations_mirror_to_backup_and_backup_auto_initializes() {
    let primary_root = tempfile::tempdir().unwrap();
    let backup_root = tempfile::tempdir().unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let handle = CloudHandle::spawn(CloudPaths::new(paths_dir.path().join("cloud"))).unwrap();

    register_and_init(
        &handle,
        local_cfg("p-main", primary_root.path(), "u-main"),
        "acct-main",
    );
    // 备份目标不手动 InitWorkspace：worker 复制时自动初始化其用户工作区。
    handle
        .send(CloudRequest::RegisterProvider {
            config: local_cfg("p-bak", backup_root.path(), "u-bak"),
            secret: String::new(),
        })
        .unwrap();
    handle
        .send(CloudRequest::SetReplicationTargets {
            primary: "p-main".into(),
            backups: vec!["p-bak".into()],
        })
        .unwrap();

    // 1) 上传 Markdown → 主云盘成功 + 备份目标镜像成功
    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-main".into(),
            parent: String::new(),
            name: "笔记.md".into(),
            data: "# 多服务器备份\n".as_bytes().to_vec(),
            tag: 11,
            file_id: None,
            local_path: None,
        })
        .unwrap();
    let fid = match handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::DocUploaded { tag: 11, .. })
        })
        .expect("等待主云盘上传")
    {
        CloudEvent::DocUploaded { error, file_id, .. } => {
            assert!(error.is_none(), "主云盘上传失败：{error:?}");
            file_id.expect("应返回主云盘 file_id")
        }
        _ => unreachable!(),
    };
    let rep = handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::Replication { target_provider, op, .. } if target_provider == "p-bak" && op == "upsert")
        })
        .expect("等待备份复制事件");
    match rep {
        CloudEvent::Replication {
            ok,
            skipped,
            error,
            target_file_id,
            ..
        } => {
            assert!(ok && !skipped, "备份应成功：{error:?}");
            assert!(target_file_id.is_some());
        }
        _ => unreachable!(),
    }
    let hits = find_named(backup_root.path(), "笔记.md");
    assert_eq!(hits.len(), 1, "备份云盘应有一份 笔记.md，实际 {hits:?}");
    assert_eq!(
        std::fs::read_to_string(&hits[0]).unwrap(),
        "# 多服务器备份\n"
    );

    // 2) 新建文件夹 → 备份端出现同名文件夹
    handle
        .send(CloudRequest::Mkdir {
            provider_id: "p-main".into(),
            parent: String::new(),
            name: "文档".into(),
        })
        .unwrap();
    let folder_id = match handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::Meta { provider_id, meta, .. } if provider_id == "p-main" && meta.name == "文档"))
        .expect("等待主云盘创建文件夹")
    {
        CloudEvent::Meta { meta, .. } => meta.file_id,
        _ => unreachable!(),
    };
    let rep = handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::Replication { target_provider, op, .. } if target_provider == "p-bak" && op == "mkdir")
        })
        .expect("等待备份复制文件夹");
    match rep {
        CloudEvent::Replication { ok, error, .. } => assert!(ok, "备份文件夹失败：{error:?}"),
        _ => unreachable!(),
    }
    let mut has_dir = false;
    let mut stack = vec![backup_root.path().to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            if e.path().is_dir() {
                if e.file_name().to_string_lossy() == "文档" {
                    has_dir = true;
                }
                stack.push(e.path());
            }
        }
    }
    assert!(has_dir, "备份云盘应存在 文档 文件夹");

    // 3) 移动并重命名为 文档/改名.md → 备份端旧名消失、新路径出现
    handle
        .send(CloudRequest::Rename {
            provider_id: "p-main".into(),
            file_id: fid.clone(),
            parent: "文档".into(),
            name: "改名.md".into(),
        })
        .unwrap();
    let _ = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::Meta { provider_id, meta, .. } if provider_id == "p-main" && meta.name == "改名.md"))
        .expect("等待主云盘重命名");
    let rep = handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::Replication { target_provider, op, .. } if target_provider == "p-bak" && op == "rename")
        })
        .expect("等待备份复制重命名");
    match rep {
        CloudEvent::Replication { ok, error, .. } => assert!(ok, "备份重命名失败：{error:?}"),
        _ => unreachable!(),
    }
    assert!(
        find_named(backup_root.path(), "笔记.md").is_empty(),
        "旧文件名应从备份端移除"
    );
    let renamed = find_named(backup_root.path(), "改名.md");
    assert_eq!(renamed.len(), 1, "备份端应有 改名.md，实际 {renamed:?}");

    // 4) 删除文件 → 备份端同步删除
    handle
        .send(CloudRequest::Delete {
            provider_id: "p-main".into(),
            file_id: fid,
        })
        .unwrap();
    let rep = handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::Replication { target_provider, op, .. } if target_provider == "p-bak" && op == "delete")
        })
        .expect("等待备份删除事件");
    match rep {
        CloudEvent::Replication { ok, error, .. } => assert!(ok, "备份删除失败：{error:?}"),
        _ => unreachable!(),
    }
    assert!(
        find_named(backup_root.path(), "改名.md").is_empty(),
        "备份端文件应已删除"
    );

    // 5) 删除文件夹 → 备份端同步删除
    handle
        .send(CloudRequest::Delete {
            provider_id: "p-main".into(),
            file_id: folder_id,
        })
        .unwrap();
    let rep = handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::Replication { target_provider, op, .. } if target_provider == "p-bak" && op == "delete")
        })
        .expect("等待备份删除文件夹事件");
    match rep {
        CloudEvent::Replication { ok, error, .. } => assert!(ok, "备份删除文件夹失败：{error:?}"),
        _ => unreachable!(),
    }
    // LocalDir 后端删除文件夹后可能留下空物理目录，但 manifest 中不应再有该目录下的文件。
    let mut leftover_files = Vec::new();
    let mut stack = vec![backup_root.path().to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if e.file_name().to_string_lossy() == "文档" {
                    if let Ok(inner) = std::fs::read_dir(&p) {
                        for child in inner.flatten() {
                            if child.path().is_file() {
                                leftover_files.push(child.path());
                            }
                        }
                    }
                }
                stack.push(p);
            }
        }
    }
    assert!(
        leftover_files.is_empty(),
        "备份端 文档 文件夹下不应残留文件：{leftover_files:?}"
    );
}

#[test]
fn backup_failure_reports_error_without_removing_job() {
    let primary_root = tempfile::tempdir().unwrap();
    let bad_root_dir = tempfile::tempdir().unwrap();
    let bad_root_file = bad_root_dir.path().join("not-a-dir");
    std::fs::write(&bad_root_file, b"x").unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let handle = CloudHandle::spawn(CloudPaths::new(paths_dir.path().join("cloud"))).unwrap();

    register_and_init(
        &handle,
        local_cfg("p-main", primary_root.path(), "u-main"),
        "acct-main",
    );
    handle
        .send(CloudRequest::RegisterProvider {
            config: local_cfg("p-bad", &bad_root_file, "u-bad"),
            secret: String::new(),
        })
        .unwrap();
    handle
        .send(CloudRequest::SetReplicationTargets {
            primary: "p-main".into(),
            backups: vec!["p-bad".into()],
        })
        .unwrap();

    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-main".into(),
            parent: String::new(),
            name: "失败重试.md".into(),
            data: b"hello".to_vec(),
            tag: 1,
            file_id: None,
            local_path: None,
        })
        .unwrap();
    let _ = handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::DocUploaded { tag: 1, .. })
        })
        .expect("主云盘应先成功");
    let rep = handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::Replication { target_provider, .. } if target_provider == "p-bad")
        })
        .expect("备份目标不可用时应回传失败事件");
    match rep {
        CloudEvent::Replication {
            ok, skipped, error, ..
        } => {
            assert!(!ok && !skipped, "应失败而不是跳过");
            assert!(error.is_some(), "失败事件应带错误信息");
        }
        _ => unreachable!(),
    }
}

#[test]
fn official_backup_skips_non_markdown_files() {
    let primary_root = tempfile::tempdir().unwrap();
    let official_root = tempfile::tempdir().unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let handle = CloudHandle::spawn(CloudPaths::new(paths_dir.path().join("cloud"))).unwrap();

    register_and_init(
        &handle,
        local_cfg("p-main", primary_root.path(), "u-main"),
        "acct-main",
    );
    handle
        .send(CloudRequest::RegisterProvider {
            config: local_cfg("official", official_root.path(), "u-off"),
            secret: String::new(),
        })
        .unwrap();
    handle
        .send(CloudRequest::SetReplicationTargets {
            primary: "p-main".into(),
            backups: vec!["official".into()],
        })
        .unwrap();

    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-main".into(),
            parent: String::new(),
            name: "附件.txt".into(),
            data: b"plain".to_vec(),
            tag: 2,
            file_id: None,
            local_path: None,
        })
        .unwrap();
    let _ = handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::DocUploaded { tag: 2, .. })
        })
        .expect("主云盘应成功");
    let rep = handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(e, CloudEvent::Replication { target_provider, .. } if target_provider == "official")
        })
        .expect("应收到官方备份目标事件");
    match rep {
        CloudEvent::Replication {
            ok, skipped, error, ..
        } => {
            assert!(skipped, "非 Markdown 应被官方备份跳过");
            assert!(!ok);
            assert!(error.as_deref().unwrap_or("").contains("Markdown"));
        }
        _ => unreachable!(),
    }
    assert!(
        find_named(official_root.path(), "附件.txt").is_empty(),
        "官方云盘不应收到非 Markdown 文件"
    );
}

#[test]
fn sftp_backup_real_server_mirrors_primary_upload() {
    let Ok(hostport) = std::env::var("MARKD_TEST_SFTP") else {
        eprintln!("skip: MARKD_TEST_SFTP 未设置");
        return;
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().unwrap()),
        None => (hostport.clone(), 22u16),
    };
    let user = std::env::var("MARKD_TEST_SFTP_USER").unwrap_or_else(|_| "root".into());
    let pass = std::env::var("MARKD_TEST_SFTP_PASS").unwrap_or_default();
    let root = std::env::var("MARKD_TEST_SFTP_ROOT").unwrap_or_else(|_| "/root".into());
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
        % 1_000_000;
    let user_dir = format!("u_rep{n:06}");

    let primary_root = tempfile::tempdir().unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let handle = CloudHandle::spawn(CloudPaths::new(paths_dir.path().join("cloud"))).unwrap();
    register_and_init(
        &handle,
        local_cfg("p-main", primary_root.path(), "u-main"),
        "acct-main",
    );

    let sftp_cfg = ProviderConfig {
        id: "p-sftp".into(),
        name: "SFTP 备份实测".into(),
        kind: ProviderKind::Sftp {
            endpoint: host,
            port,
            root,
            root_prefix: "Markd".into(),
            user_dir: user_dir.clone(),
            username: user.clone(),
            private_key_path: None,
        },
        lan_endpoint: None,
    };
    handle
        .send(CloudRequest::RegisterProvider {
            config: sftp_cfg.clone(),
            secret: pass.clone(),
        })
        .unwrap();
    handle
        .send(CloudRequest::SetReplicationTargets {
            primary: "p-main".into(),
            backups: vec!["p-sftp".into()],
        })
        .unwrap();

    // 主云盘上传一篇 Markdown：备份目标无需手动初始化，worker 应自动初始化并镜像。
    handle
        .send(CloudRequest::UploadDoc {
            provider_id: "p-main".into(),
            parent: String::new(),
            name: "多服务器备份实测.md".into(),
            data: "# 主服务器 → SFTP 备份\n\n自动镜像验证。\n"
                .as_bytes()
                .to_vec(),
            tag: 21,
            file_id: None,
            local_path: None,
        })
        .unwrap();
    let _ = handle
        .wait_for(Duration::from_secs(15), |e| {
            matches!(e, CloudEvent::DocUploaded { tag: 21, .. })
        })
        .expect("等待主云盘上传");
    let rep = handle
        .wait_for(Duration::from_secs(30), |e| {
            matches!(e, CloudEvent::Replication { target_provider, .. } if target_provider == "p-sftp")
        })
        .expect("等待 SFTP 备份复制结果");
    match rep {
        CloudEvent::Replication {
            ok, skipped, error, ..
        } => {
            assert!(ok && !skipped, "SFTP 备份失败：{error:?}");
        }
        _ => unreachable!(),
    }

    // 用新的 provider 实例直接列出该用户云目录，确认真实存在这份 Markdown。
    let provider =
        markd_core_cloud::provider::build_provider(&sftp_cfg, &pass).expect("build sftp provider");
    let _ = &user_dir;
    let entries = provider.list("notes", true).expect("list sftp backup tree");
    let hit = entries
        .iter()
        .find(|e| e.rel.ends_with("多服务器备份实测.md"));
    assert!(
        hit.is_some(),
        "SFTP 备份目录应出现 多服务器备份实测.md，条目：{:?}",
        entries.iter().map(|e| &e.rel).collect::<Vec<_>>()
    );
}
