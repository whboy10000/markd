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
        })
        .unwrap();
    let ev = handle
        .wait_for(Duration::from_secs(10), |e| matches!(e, CloudEvent::DocUploaded { tag: 42, .. }))
        .expect("应收到本次上传结果");
    match ev {
        CloudEvent::DocUploaded { provider_id, tag, name, error } => {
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
