//! 云盘右键菜单后台链路：复制到、列出目录、批量下载。

use std::time::Duration;

use markd_core_cloud::model::{ProviderConfig, ProviderKind};
use markd_core_cloud::paths::CloudPaths;
use markd_core_cloud::worker::{CloudEvent, CloudHandle, CloudRequest};

fn setup() -> (tempfile::TempDir, tempfile::TempDir, CloudHandle) {
    let cloud_root = tempfile::tempdir().unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let handle = CloudHandle::spawn(CloudPaths::new(paths_dir.path().join("cloud"))).unwrap();
    let cfg = ProviderConfig {
        id: "p-ctx".into(),
        name: "测试云盘".into(),
        kind: ProviderKind::LocalDir {
            root: cloud_root.path().to_string_lossy().to_string(),
            root_prefix: "Markd".into(),
            user_dir: "u_ctx".into(),
        },
        lan_endpoint: None,
    };
    handle
        .send(CloudRequest::RegisterProvider { config: cfg, secret: String::new() })
        .unwrap();
    handle
        .send(CloudRequest::InitWorkspace {
            provider_id: "p-ctx".into(),
            account_id: "acct-ctx".into(),
            device_name: "Mac".into(),
        })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::WorkspaceReady { .. } | CloudEvent::Error { .. }))
        .expect("等待初始化");
    assert!(matches!(ev, CloudEvent::WorkspaceReady { .. }), "初始化失败：{ev:?}");
    (cloud_root, paths_dir, handle)
}

fn wait_meta(handle: &CloudHandle, what: &str) -> markd_core_cloud::model::CloudFileMeta {
    loop {
        let ev = handle
            .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::Meta { .. } | CloudEvent::Error { .. }))
            .unwrap_or_else(|| panic!("等待{what}超时"));
        match ev {
            CloudEvent::Meta { meta, .. } => return meta,
            CloudEvent::Error { op, message, .. } => panic!("{what}失败（{op}）：{message}"),
            _ => {}
        }
    }
}

fn wait_event(handle: &CloudHandle, what: &str) -> CloudEvent {
    handle
        .wait_for(Duration::from_secs(10), |e| {
            matches!(
                e,
                CloudEvent::Folders { .. } | CloudEvent::BatchDownloaded { .. } | CloudEvent::Error { .. }
            )
        })
        .unwrap_or_else(|| panic!("等待{what}超时"))
}

#[test]
fn copy_entry_copies_folder_recursively_with_unique_name() {
    let (cloud_root, _paths, handle) = setup();
    handle
        .send(CloudRequest::Mkdir { provider_id: "p-ctx".into(), parent: String::new(), name: "项目".into() })
        .unwrap();
    let dir = wait_meta(&handle, "新建目录");
    assert!(dir.is_dir());
    handle
        .send(CloudRequest::SaveNew {
            provider_id: "p-ctx".into(),
            parent: "项目".into(),
            name: "a.md".into(),
            data: b"# A".to_vec(),
        })
        .unwrap();
    let file = wait_meta(&handle, "保存文件");
    assert_eq!(file.rel_path(), "项目/a.md");

    // 复制到根目录：同名目录存在 → 生成「项目 副本」
    handle
        .send(CloudRequest::CopyEntry {
            provider_id: "p-ctx".into(),
            file_id: dir.file_id.clone(),
            dest_parent: String::new(),
        })
        .unwrap();
    let copy = wait_meta(&handle, "复制目录");
    assert!(copy.is_dir());
    assert_eq!(copy.name, "项目 副本");
    handle
        .send(CloudRequest::ListFolders { provider_id: "p-ctx".into() })
        .unwrap();
    let folders = wait_event(&handle, "目录列表");
    match folders {
        CloudEvent::Folders { folders, .. } => {
            assert!(folders.contains(&"项目".to_string()), "{folders:?}");
            assert!(folders.contains(&"项目 副本".to_string()), "{folders:?}");
        }
        other => panic!("期望 Folders，实际：{other:?}"),
    }
    let mut copied_files = Vec::new();
    fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }
    walk(cloud_root.path(), &mut copied_files);
    let names: Vec<String> = copied_files
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    assert!(names.contains(&"a.md".to_string()), "{names:?}");
    // 「项目 副本/a.md」内容与源文件一致
    let copy_a = copied_files
        .iter()
        .find(|p| p.to_string_lossy().contains("项目 副本") && p.file_name().unwrap() == "a.md")
        .expect("副本目录里应有 a.md");
    assert_eq!(std::fs::read_to_string(copy_a).unwrap(), "# A");

    // 复制到自身内部应被拒绝
    handle
        .send(CloudRequest::CopyEntry {
            provider_id: "p-ctx".into(),
            file_id: dir.file_id.clone(),
            dest_parent: "项目".into(),
        })
        .unwrap();
    let err = wait_event(&handle, "复制到自身错误");
    match err {
        CloudEvent::Error { op, message, .. } => {
            assert_eq!(op, "copy");
            assert!(message.contains("自身内部"), "{message}");
        }
        other => panic!("期望 Error，实际：{other:?}"),
    }
}

#[test]
fn download_folder_recursively_keeps_structure() {
    let (_cloud_root, _paths, handle) = setup();
    handle
        .send(CloudRequest::Mkdir { provider_id: "p-ctx".into(), parent: String::new(), name: "资料".into() })
        .unwrap();
    let dir = wait_meta(&handle, "新建目录");
    handle
        .send(CloudRequest::Mkdir { provider_id: "p-ctx".into(), parent: "资料".into(), name: "子目录".into() })
        .unwrap();
    let _sub = wait_meta(&handle, "新建子目录");
    handle
        .send(CloudRequest::SaveNew {
            provider_id: "p-ctx".into(),
            parent: "资料/子目录".into(),
            name: "b.md".into(),
            data: b"B body".to_vec(),
        })
        .unwrap();
    let _f = wait_meta(&handle, "保存子文件");

    let dst = tempfile::tempdir().unwrap();
    handle
        .send(CloudRequest::DownloadFolder {
            provider_id: "p-ctx".into(),
            file_id: dir.file_id.clone(),
            dst_dir: dst.path().to_path_buf(),
        })
        .unwrap();
    match wait_event(&handle, "批量下载") {
        CloudEvent::BatchDownloaded { name, dst: out_dir, files, error, .. } => {
            assert!(error.is_none(), "{error:?}");
            assert_eq!(name, "资料");
            assert_eq!(files, 1);
            assert_eq!(out_dir, dst.path());
            let target = dst.path().join("资料").join("子目录").join("b.md");
            assert_eq!(std::fs::read_to_string(target).unwrap(), "B body");
        }
        other => panic!("期望 BatchDownloaded，实际：{other:?}"),
    }
}

#[test]
fn list_versions_returns_history_newest_first_and_reads_content() {
    let (_cloud_root, _paths, handle) = setup();
    let mut metas = Vec::new();
    for body in ["v1", "v2", "v3"] {
        handle
            .send(CloudRequest::SaveNew {
                provider_id: "p-ctx".into(),
                parent: String::new(),
                name: "v.md".into(),
                data: body.as_bytes().to_vec(),
            })
            .unwrap();
        metas.push(wait_meta(&handle, "保存历史版本"));
    }
    let file_id = metas.last().unwrap().file_id.clone();
    let latest_rev = metas.last().unwrap().rev;
    assert!(metas.iter().all(|m| m.file_id == file_id));
    assert!(metas[0].rev < latest_rev);

    handle
        .send(CloudRequest::ListVersions { provider_id: "p-ctx".into(), file_id: file_id.clone() })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::Versions { .. } | CloudEvent::Error { .. }))
        .expect("等待历史版本列表");
    let versions = match ev {
        CloudEvent::Versions { versions, file_id: fid, .. } => {
            assert_eq!(fid, file_id);
            versions
        }
        other => panic!("期望 Versions，实际：{other:?}"),
    };
    assert_eq!(versions.len(), 3, "{versions:?}");
    assert!(versions.windows(2).all(|w| w[0].rev > w[1].rev), "{versions:?}");
    assert_eq!(versions[0].rev, latest_rev);

    // 读取第一个版本内容
    handle
        .send(CloudRequest::ReadVersion { provider_id: "p-ctx".into(), file_id: file_id.clone(), rev: versions[2].rev })
        .unwrap();
    let data = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::Version { .. } | CloudEvent::Error { .. }))
        .expect("等待版本内容");
    match data {
        CloudEvent::Version { data, .. } => assert_eq!(String::from_utf8_lossy(&data), "v1"),
        other => panic!("期望 Version，实际：{other:?}"),
    }
}
