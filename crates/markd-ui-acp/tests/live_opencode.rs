//! 真实 `opencode acp` 联调（需要本机已安装并登录 opencode，默认 #[ignore]）。
//!
//! 运行：`cargo test -p markd-ui-acp --test live_opencode -- --ignored --nocapture`

use markd_ui_acp::{AcpPanel, FsHost};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[test]
#[ignore = "需要本机安装并登录 opencode，手动运行"]
fn panel_connects_opencode_and_writes_file_through_host() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let work = repo.join("test_docs/acp_ui_live");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();

    let tmp = std::env::temp_dir().join(format!("markd-ui-acp-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let mut panel = AcpPanel::with_paths(tmp.join("config.json"), tmp.join("sessions"));
    let mut host = FsHost::new(work.clone());
    let ctx = egui::Context::default();

    panel.connect_selected();

    let connect_deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < connect_deadline {
        panel.poll(&ctx, &mut host);
        if panel.is_connected() && panel.current_session_id().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(panel.is_connected(), "应在 60s 内完成 ACP 初始化");
    assert!(
        panel.current_session_id().is_some(),
        "连接成功后应自动创建会话"
    );

    let prompt = "请直接使用写文件工具在当前目录创建文件 ui_hello.md，内容只有一行：Hello from Markd UI。完成后简短回复已创建。";
    assert!(panel.send_message(prompt, &mut host), "应能提交问题");

    let target = work.join("ui_hello.md");
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut content = None;
    while Instant::now() < deadline {
        panel.poll(&ctx, &mut host);
        if target.exists() && !panel.is_busy() {
            content = std::fs::read_to_string(&target).ok();
            if content.is_some() {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        content
            .as_deref()
            .map(|c| c.contains("Hello from Markd UI"))
            .unwrap_or(false),
        "opencode 应通过面板的 fs 桥接写出 ui_hello.md，实际：{content:?}"
    );
    assert!(panel.timeline_len() >= 2, "时间线应包含用户与 Agent 消息");

    // 会话 JSONL 记录应已落盘。
    let sessions_dir = tmp.join("sessions");
    let has_jsonl = std::fs::read_dir(&sessions_dir)
        .map(|it| {
            it.flatten()
                .any(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        })
        .unwrap_or(false);
    assert!(has_jsonl, "会话记录应写入 sessions/*.jsonl");

    let _ = std::fs::remove_dir_all(&work);
    let _ = std::fs::remove_dir_all(&tmp);
}
