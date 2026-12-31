//! 云盘右键「新建文件」后台链路：CreateFile 创建空 Markdown 文件，同名不覆盖。

use std::time::Duration;

use markd_core_cloud::model::{ProviderConfig, ProviderKind};
use markd_core_cloud::paths::CloudPaths;
use markd_core_cloud::worker::{CloudEvent, CloudHandle, CloudRequest};

fn find_file(root: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    fn walk(dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
        for e in std::fs::read_dir(dir).ok()?.flatten() {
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

#[test]
fn create_file_creates_empty_markdown_and_rejects_duplicate() {
    let cloud_root = tempfile::tempdir().unwrap();
    let paths_dir = tempfile::tempdir().unwrap();
    let handle = CloudHandle::spawn(CloudPaths::new(paths_dir.path().join("cloud"))).unwrap();
    let cfg = ProviderConfig {
        id: "p-create".into(),
        name: "测试云盘".into(),
        kind: ProviderKind::LocalDir {
            root: cloud_root.path().to_string_lossy().to_string(),
            root_prefix: "Markd".into(),
            user_dir: "u_create1".into(),
        },
        lan_endpoint: None,
    };
    handle
        .send(CloudRequest::RegisterProvider { config: cfg, secret: String::new() })
        .unwrap();
    handle
        .send(CloudRequest::InitWorkspace {
            provider_id: "p-create".into(),
            account_id: "acct-create".into(),
            device_name: "Mac".into(),
        })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::WorkspaceReady { .. } | CloudEvent::Error { .. }))
        .expect("等待初始化");
    assert!(matches!(ev, CloudEvent::WorkspaceReady { .. }), "初始化失败：{ev:?}");

    // 新建空文件：应返回文件元数据，云端出现大小为 0 的 Markdown 文件
    handle
        .send(CloudRequest::CreateFile {
            provider_id: "p-create".into(),
            parent: String::new(),
            name: "未命名.md".into(),
        })
        .unwrap();
    let meta = loop {
        let ev = handle
            .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::Meta { .. } | CloudEvent::Error { .. }))
            .expect("等待新建结果");
        match ev {
            CloudEvent::Meta { meta, .. } => break meta,
            CloudEvent::Error { message, .. } => panic!("新建文件失败：{message}"),
            _ => {}
        }
    };
    assert!(!meta.is_dir());
    assert_eq!(meta.name, "未命名.md");
    assert_eq!(meta.size, 0);
    let path = find_file(cloud_root.path(), "未命名.md").expect("云端应出现新建文件");
    assert_eq!(std::fs::read(&path).unwrap().len(), 0);

    // 同名再建：报错且不覆盖已有内容
    std::fs::write(&path, "已有内容").unwrap();
    handle
        .send(CloudRequest::CreateFile {
            provider_id: "p-create".into(),
            parent: String::new(),
            name: "未命名.md".into(),
        })
        .unwrap();
    let err = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::Error { .. } | CloudEvent::Meta { .. }))
        .expect("等待重复新建结果");
    match err {
        CloudEvent::Error { op, message, .. } => {
            assert_eq!(op, "create_file");
            assert!(message.contains("已存在同名文件或文件夹"), "{message}");
        }
        other => panic!("重复新建应报错，实际：{other:?}"),
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "已有内容");
}
