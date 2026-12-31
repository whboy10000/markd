//! 云端打开 / 上传的格式限制：
//! - 打开（交给编辑器）：只允许 Markdown（`.md` / `.markdown`）；
//! - 上传：官方云盘只允许 Markdown；自定义云盘允许任意格式（兼容数据备份）；
//! - 「下载到…」不受打开限制，任意格式文件都能取回。

use std::sync::Arc;

use markd_core_cloud::backend::{CloudBackend, ProviderBackend};
use markd_core_cloud::index::Index;
use markd_core_cloud::model::{
    ProviderConfig, ProviderKind, MARKDOWN_ONLY_OPEN_NOTICE, OFFICIAL_MARKDOWN_UPLOAD_NOTICE,
};
use markd_core_cloud::provider::build_provider;
use markd_core_cloud::sync::{SyncConfig, SyncEngine};
use markd_core_cloud::CloudPaths;

fn engine(provider_id: &str, cloud_root: &tempfile::TempDir, cache_root: &tempfile::TempDir) -> SyncEngine {
    let cfg = ProviderConfig {
        id: provider_id.into(),
        name: "测试云盘".into(),
        kind: ProviderKind::LocalDir {
            root: cloud_root.path().to_string_lossy().to_string(),
            root_prefix: "Markd".into(),
            user_dir: "u_format".into(),
        },
        lan_endpoint: None,
    };
    let provider = build_provider(&cfg, "").unwrap();
    let backend: Arc<dyn CloudBackend> = Arc::new(ProviderBackend::new(provider_id, provider));
    let paths = CloudPaths::new(cache_root.path().join("cloud"));
    paths.ensure().unwrap();
    let index = Arc::new(Index::open(&cache_root.path().join("index.db")).unwrap());
    SyncEngine::new(backend, index, paths, SyncConfig::new(provider_id, "dev", "Mac"))
}

#[test]
fn official_upload_only_accepts_markdown() {
    let cloud = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let e = engine("official", &cloud, &cache);
    e.backend().init_workspace("acct", "Mac").unwrap();

    let err = e
        .save_or_update_file("", "backup.zip", b"PK\x03\x04", None)
        .expect_err("官方云盘不应允许上传 zip");
    assert_eq!(err.to_string(), OFFICIAL_MARKDOWN_UPLOAD_NOTICE);

    let err = e
        .save_or_update_file("", "photo.PNG", b"png", None)
        .expect_err("官方云盘不应允许上传 png");
    assert_eq!(err.to_string(), OFFICIAL_MARKDOWN_UPLOAD_NOTICE);

    assert!(e.save_or_update_file("", "笔记.md", b"# hi", None).is_ok());
    assert!(e.save_or_update_file("", "笔记.MARKDOWN", b"# hi", None).is_ok());
}

#[test]
fn custom_provider_allows_any_upload_but_open_requires_markdown() {
    let cloud = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let e = engine("nas", &cloud, &cache);
    e.backend().init_workspace("acct", "Mac").unwrap();

    let data = b"\x89PNG\r\n\x1a\nfake";
    let (meta, _) = e
        .save_or_update_file("", "数据备份.png", data, None)
        .expect("自定义云盘应允许任意格式上传");

    // 打开（进编辑器）被拦截，并给出统一提示
    let err = e.open_fast(&meta.file_id).expect_err("非 Markdown 不应打开");
    assert_eq!(err.to_string(), MARKDOWN_ONLY_OPEN_NOTICE);

    // 「下载到…」仍可把任意格式文件取回本地
    let out = e
        .open_for_download(&meta.file_id, &mut |_| {})
        .expect("下载不应限制格式");
    assert_eq!(std::fs::read(&out.path).unwrap(), data);

    // Markdown 正常打开
    let (md, _) = e.save_or_update_file("", "文章.md", b"# title", None).unwrap();
    let opened = e.open_fast(&md.file_id).expect("Markdown 应可打开");
    assert_eq!(std::fs::read_to_string(opened.path).unwrap(), "# title");
}
