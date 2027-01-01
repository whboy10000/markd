use super::*;

fn test_block_anchor(doc: &Document, block: usize, cursor: usize) -> CompletionAnchor {
    CompletionAnchor {
        target: CompletionTarget::Block { block, cursor },
        doc_rev: doc.rev,
    }
}

use crate::document::Document;
use crate::editor::{self, EditorState, GhostCompletion};

fn temp_config_path(tag: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "markd-completion-test-{tag}-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    p
}

#[test]
fn sanitize_strips_wrappers_preamble_and_fences() {
    let kind = CompletionBlockKind::Paragraph;
    assert_eq!(
        sanitize_completion("续写：接着写下去", "前文", kind),
        "接着写下去"
    );
    assert_eq!(
        sanitize_completion("```markdown\nhello world\n```", "Hi", kind),
        "hello world"
    );
    assert_eq!(
        sanitize_completion("好的，以下是续写：\n继续这段内容", "前文", kind),
        "继续这段内容"
    );
    assert_eq!(sanitize_completion("抱歉，我无法补全", "前文", kind), "");
}

#[test]
fn sanitize_list_and_quote_remove_structural_prefixes() {
    assert_eq!(
        sanitize_completion("- 第二项\n1. 第三项", "- 第一项", CompletionBlockKind::List),
        "第二项\n第三项"
    );
    assert_eq!(
        sanitize_completion("> 引用续写", "> 引用", CompletionBlockKind::Quote),
        "引用续写"
    );
    assert_eq!(
        sanitize_completion("标题续写\n第二行", "标题", CompletionBlockKind::Heading),
        "标题续写"
    );
}

#[test]
fn sanitize_removes_repeated_prefix_and_preserves_leading_space() {
    assert_eq!(
        sanitize_completion(
            "world and more",
            "Hello world",
            CompletionBlockKind::Paragraph
        ),
        "and more"
    );
    assert_eq!(
        sanitize_completion(" world", "Hello", CompletionBlockKind::Paragraph),
        " world"
    );
    assert_eq!(
        sanitize_completion(
            "line1\nline2\nline3\nline4",
            "x",
            CompletionBlockKind::Paragraph
        ),
        "line1\nline2\nline3"
    );
}

#[test]
fn prompt_contains_heading_path_and_active_text() {
    let doc = Document::new("# 标题\n\n这是一段正在写的文字", None);
    let mut st = EditorState::default();
    st.active = 2;
    st.last_cursor = "这是一段正在写的文字".chars().count();
    let prompt_res = build_completion_prompt(&doc, &st);
    if prompt_res.is_none() {
        let dbg: Vec<_> = doc
            .blocks
            .iter()
            .map(|b| (b.source().to_string(), editor::block_buffer(b)))
            .collect();
        panic!(
            "should build prompt; active={} cursor={} blocks={dbg:?}",
            st.active, st.last_cursor
        );
    }
    let (prompt, kind, prefix) = prompt_res.unwrap();
    assert_eq!(kind, CompletionBlockKind::Paragraph);
    assert_eq!(prefix, "这是一段正在写的文字");
    assert!(prompt.contains("标题路径：# 标题"), "{prompt}");
    assert!(prompt.contains("这是一段正在写的文字"), "{prompt}");
    assert!(prompt.contains("当前块类型：普通段落"), "{prompt}");
}

#[test]
fn prompt_supports_code_blocks_at_end_and_requires_end_cursor() {
    let code = Document::new("```rust\nfn main() {}\n```", None);
    let mut st = EditorState::default();
    let buf = editor::active_block_buffer(&code.blocks[0], &st, 0);
    st.last_cursor = buf.chars().count();
    let (_, kind, _) = build_completion_prompt(&code, &st).expect("代码块末尾应支持续写");
    assert_eq!(kind, CompletionBlockKind::Code);

    let mut mid = EditorState::default();
    mid.last_cursor = 1;
    assert!(build_completion_prompt(&code, &mid).is_none());

    let doc = Document::new("正文内容", None);
    let mut st = EditorState::default();
    st.last_cursor = 2;
    assert!(
        build_completion_prompt(&doc, &st).is_none(),
        "只在块末尾触发"
    );
}

#[test]
fn streaming_chunk_sets_ghost_and_cancel_dismisses_it() {
    let mut svc = CompletionService::with_config_path(temp_config_path("stream"));
    svc.conn = ConnectionState::Ready;
    svc.session_id = Some("s1".into());
    svc.busy_session = true;
    svc.request = Some(PendingRequest {
        anchor: CompletionAnchor {
            target: CompletionTarget::Block {
                block: 0,
                cursor: 5,
            },
            doc_rev: 0,
        },
        started: 1.0,
        raw: String::new(),
        kind: CompletionBlockKind::Paragraph,
        prefix: "Hello".into(),
        context_key: 7,
    });
    let doc = Document::new("Hello", None);
    let mut st = EditorState::default();
    st.editor_focused = true;
    st.active = 0;
    st.last_cursor = 5;

    svc.apply_agent_chunk(" world", &doc, &mut st);
    assert_eq!(
        st.ghost_completion.as_ref().map(|g| g.text.as_str()),
        Some(" world")
    );
    assert_eq!(st.ghost_completion.as_ref().unwrap().doc_rev, doc.rev);

    // 文档变化后旧补全不能再贴到新位置。
    let mut changed = Document::new("Hello!", None);
    changed.rev = doc.rev + 1;
    svc.apply_agent_chunk(" again", &changed, &mut st);
    assert_eq!(
        st.ghost_completion.as_ref().map(|g| g.text.as_str()),
        Some(" world"),
        "过期的流式片段不能改写当前幽灵文字"
    );

    svc.on_dismissed(10.0, &mut st);
    assert!(st.ghost_completion.is_none());
    assert_eq!(svc.stats.dismissed, 1);
    assert_eq!(
        svc.suppressed_sig, None,
        "尚未记录调度签名时抑制为空，但 dirty 已清"
    );
    assert!(svc.dirty_since.is_none());
}

#[test]
fn failure_backoff_is_exponential_and_capped() {
    let mut svc = CompletionService::with_config_path(temp_config_path("backoff"));
    svc.note_failure(10.0, "first");
    assert_eq!(svc.failure_count, 1);
    assert!((svc.backoff_until - 11.0).abs() < 1e-6);
    svc.note_failure(20.0, "second");
    assert!((svc.backoff_until - 22.0).abs() < 1e-6);
    for i in 0..10 {
        svc.note_failure(30.0 + i as f64, "more");
    }
    assert!((svc.backoff_until - (39.0 + 30.0)).abs() < 1e-6);
}

#[test]
fn cache_evicts_old_entries_over_capacity() {
    let mut svc = CompletionService::with_config_path(temp_config_path("cache"));
    for i in 0..(CACHE_CAPACITY as u64 + 5) {
        svc.put_cache(i, format!("v{i}"));
    }
    assert_eq!(svc.cache.len(), CACHE_CAPACITY);
    assert!(!svc.cache.contains_key(&0));
    assert!(svc.cache.contains_key(&(CACHE_CAPACITY as u64 + 4)));
}

#[test]
fn accept_ghost_inserts_text_with_single_undo() {
    let mut doc = Document::new("你好", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = 2;
    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: 2,
        doc_rev: doc.rev,
        text: "，世界".into(),
    });
    assert!(editor::accept_ghost_completion(&mut doc, &mut st));
    assert_eq!(doc.source(), "你好，世界");
    assert_eq!(st.last_cursor, 5);
    assert!(st.ghost_completion.is_none());
    assert!(doc.undo());
    assert_eq!(doc.source(), "你好");
}

#[test]
fn accept_multiline_ghost_moves_cursor_to_last_line() {
    let mut doc = Document::new("Hello", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = 5;
    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: 5,
        doc_rev: doc.rev,
        text: " world\nsecond line".into(),
    });
    assert!(editor::accept_ghost_completion(&mut doc, &mut st));
    assert_eq!(doc.source(), "Hello world\nsecond line");
    assert_eq!(st.active, 0, "Markdown 软换行仍属于同一个段落块");
    assert_eq!(st.last_cursor, doc.blocks[0].source().chars().count());

    let mut para = Document::new("Hello", None);
    let mut st = EditorState::default();
    st.last_cursor = 5;
    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: 5,
        doc_rev: para.rev,
        text: " world\n\nsecond paragraph".into(),
    });
    assert!(editor::accept_ghost_completion(&mut para, &mut st));
    assert_eq!(para.source(), "Hello world\n\nsecond paragraph");
    assert_eq!(st.active, 2, "空行也是一个 Block，活动块要落到第二段正文");
    assert_eq!(st.last_cursor, "second paragraph".chars().count());

    let mut list = Document::new("- 第一项", None);
    let mut st = EditorState::default();
    st.last_cursor = 3;
    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: 3,
        doc_rev: list.rev,
        text: "继续\n第二项".into(),
    });
    assert!(editor::accept_ghost_completion(&mut list, &mut st));
    assert_eq!(list.source(), "- 第一项继续\n- 第二项");
    assert_eq!(
        st.last_cursor, 9,
        "列表块光标应落在整块编辑缓冲（不含 “- ” 标记）的末尾"
    );
}

#[test]
fn stale_ghost_is_not_accepted_after_document_revision_changes() {
    let mut doc = Document::new("Hello", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = 5;
    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: 5,
        doc_rev: doc.rev.wrapping_sub(1),
        text: " world".into(),
    });
    assert!(!editor::accept_ghost_completion(&mut doc, &mut st));
    assert_eq!(doc.source(), "Hello");
}

#[test]
fn stale_ghost_is_not_accepted_after_cursor_moves() {
    let mut doc = Document::new("你好", None);
    let mut st = EditorState::default();
    st.last_cursor = 1;
    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: 2,
        doc_rev: doc.rev,
        text: "x".into(),
    });
    assert!(!editor::accept_ghost_completion(&mut doc, &mut st));
    assert_eq!(doc.source(), "你好");
    assert!(st.ghost_completion.is_none());
}

#[test]
fn acp_config_defaults_keep_completion_disabled_until_user_enables_it() {
    let cfg = AcpConfig::default();
    assert!(!cfg.auto_connect, "云端模型默认关闭");
    assert!(!cfg.auto_complete, "续写功能默认关闭");
    assert!(!cfg.local_completion, "本地补全默认关闭");
    assert_eq!(cfg.completion_delay_ms, 420);
    let missing: AcpConfig =
        serde_json::from_str(r#"{"agents":[],"permission_mode":"ask"}"#).unwrap();
    assert!(!missing.auto_connect);
    assert!(!missing.auto_complete);
    assert!(!missing.local_completion);

    // 旧版 v1 配置即使写过开启，载入时也迁移为默认关闭。
    let path = temp_config_path("v1-migrate");
    std::fs::write(
        &path,
        r#"{"version":1,"agents":[],"permission_mode":"ask","auto_connect":true,"auto_complete":true,"local_completion":true}"#,
    )
    .unwrap();
    let migrated = AcpConfig::load(&path);
    assert_eq!(migrated.version, 2);
    assert!(!migrated.auto_connect);
    assert!(!migrated.auto_complete);
    assert!(!migrated.local_completion);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn v2_channel_enabled_normalizes_master_switch_on_load() {
    let path = temp_config_path("v2-channel-master-normalize");
    std::fs::write(
        &path,
        r#"{"version":2,"agents":[],"permission_mode":"ask","auto_connect":false,"auto_complete":false,"cloud_api_enabled":true,"cloud_api_key":"k","cloud_api_model":"qwen-flash"}"#,
    )
    .unwrap();
    let loaded = AcpConfig::load(&path);
    assert!(
        loaded.auto_complete,
        "旧配置里只打开了云端 API 通道时，载入应补开总开关，否则输入不会触发续写"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn cache_hit_shows_ghost_without_sending_request() {
    let mut svc = CompletionService::with_config_path(temp_config_path("hit"));
    svc.prefs.auto_connect = true;
    svc.prefs.auto_complete = true;
    svc.conn = ConnectionState::Ready;
    svc.session_id = Some("s1".into());
    let doc = Document::new("Hello", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = 5;
    st.editor_focused = true;
    let (prompt, _, _) = build_completion_prompt(&doc, &st).expect("prompt");
    let key = stable_hash(&prompt);
    svc.put_cache(key, " world".into());
    svc.last_sig = Some(CompletionService::state_signature(&doc, &st));
    svc.dirty_since = Some(0.0);
    let ctx = egui::Context::default();
    // 走缓存分支不需要真实 runtime；即使 runtime 为空也不应记失败或发请求。
    svc.maybe_request(10.0, &ctx, &doc, &mut st, true);
    assert_eq!(
        st.ghost_completion.as_ref().map(|g| g.text.as_str()),
        Some(" world")
    );
    assert_eq!(svc.stats.cache_hits, 1);
    assert_eq!(svc.stats.requests, 0);
    assert_eq!(svc.stats.completions_shown, 1);
}

#[test]
fn ime_composition_and_selection_suppress_triggering() {
    let mut svc = CompletionService::with_config_path(temp_config_path("ime"));
    svc.prefs.auto_connect = true;
    svc.prefs.auto_complete = true;
    svc.conn = ConnectionState::Ready;
    svc.session_id = Some("s1".into());
    let doc = Document::new("中文输入", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = 4;
    st.editor_focused = true;

    svc.ime_composing = true;
    svc.dirty_since = Some(0.0);
    let ctx = egui::Context::default();
    svc.maybe_request(10.0, &ctx, &doc, &mut st, true);
    assert!(svc.request.is_none(), "输入法组合期间不应发起补全请求");
    assert!(svc.dirty_since.is_none());

    svc.ime_composing = false;
    st.sel = Some((0, 2));
    svc.dirty_since = Some(0.0);
    svc.maybe_request(10.0, &ctx, &doc, &mut st, true);
    assert!(svc.request.is_none(), "有选区时不应发起补全请求");
}

#[test]
fn tick_clears_ghost_after_document_changes() {
    let mut svc = CompletionService::with_config_path(temp_config_path("tick"));
    svc.prefs.auto_connect = false;
    svc.prefs.auto_complete = true;
    let mut doc = Document::new("你好", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = 2;
    st.editor_focused = true;
    st.doc_rev = doc.rev;
    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: 2,
        doc_rev: doc.rev,
        text: "世界".into(),
    });
    let sig = CompletionService::state_signature(&doc, &st);
    svc.last_sig = Some(sig);
    let ctx = egui::Context::default();
    svc.tick(&ctx, &doc, &mut st, true);
    // 同一状态不清除幽灵文字。
    assert!(st.ghost_completion.is_some());
    doc.edit_block(0, "你好！");
    st.doc_rev = doc.rev;
    st.last_cursor = 3;
    svc.tick(&ctx, &doc, &mut st, true);
    assert!(
        st.ghost_completion.is_none(),
        "编辑文档后旧幽灵文字应立即清除"
    );
    assert!(svc.dirty_since.is_some(), "新输入应重新开始防抖计时");
}

/// 手动运行的真实 OpenCode 端到端冒烟（默认忽略，避免 CI 依赖本机智能体与网络）：
/// `cargo test -p markd-ui --lib live_opencode_background_completion_e2e -- --ignored --nocapture`
#[test]
#[ignore]
fn live_opencode_background_completion_e2e() {
    let path = temp_config_path("live");
    let cfg = serde_json::json!({
        "version": 2,
        "agents": [{
            "id": "opencode",
            "name": "OpenCode",
            "command": "opencode",
            "args": ["acp"],
            "enabled": true
        }],
        "default_agent_id": "opencode",
        "permission_mode": "ask",
        "auto_connect": true,
        "auto_complete": true,
        "completion_delay_ms": 420
    });
    std::fs::write(&path, serde_json::to_string_pretty(&cfg).unwrap()).unwrap();

    let mut svc = CompletionService::with_config_path(path.clone());
    let ctx = egui::Context::default();
    let mut t = 0.0;
    let frame = |ctx: &egui::Context, t: f64| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            time: Some(t),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |_| {});
        out.textures_delta.clear();
    };

    let doc = Document::new("The quick brown", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = "The quick brown".chars().count();
    st.editor_focused = true;
    frame(&ctx, t);
    svc.tick(&ctx, &doc, &mut st, true);

    for _ in 0..600 {
        if svc.status_text().contains("已就绪") {
            break;
        }
        t += 0.15;
        frame(&ctx, t);
        svc.tick(&ctx, &doc, &mut st, true);
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    eprintln!(
        "[live] status={} err={:?}",
        svc.status_text(),
        svc.last_error
    );
    assert!(
        svc.status_text().contains("已就绪"),
        "后台补全应自动连接默认智能体并创建隐藏会话"
    );

    // 模拟用户在段尾继续输入，等待防抖后请求真实智能体。
    let doc2 = Document::new("The quick brown fox", None);
    st.last_cursor = "The quick brown fox".chars().count();
    for _ in 0..600 {
        t += 0.15;
        frame(&ctx, t);
        svc.tick(&ctx, &doc2, &mut st, true);
        if st.ghost_completion.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    eprintln!(
        "[live] ghost={:?} stats={:?} err={:?}",
        st.ghost_completion.as_ref().map(|g| g.text.clone()),
        svc.stats,
        svc.last_error
    );
    assert!(
        st.ghost_completion
            .as_ref()
            .is_some_and(|g| !g.text.is_empty()),
        "真实智能体应返回可显示的续写幽灵文字"
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn local_stream_sets_ghost_and_caches_on_done() {
    let mut svc = CompletionService::with_config_path(temp_config_path("local-stream"));
    svc.prefs.auto_connect = false;
    svc.prefs.auto_complete = true;
    svc.prefs.local_completion = true;
    let doc = Document::new("今天天气很", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = 5;
    st.editor_focused = true;
    let (tx, rx) = std::sync::mpsc::channel();
    svc.local_request = Some(LocalPending {
        anchor: test_block_anchor(&doc, 0, 5),
        started: 1.0,
        raw: String::new(),
        kind: CompletionBlockKind::Paragraph,
        prefix: "今天天气很".into(),
        context_key: 42,
        shown: false,
        cancel: Arc::new(AtomicBool::new(false)),
        rx,
    });
    tx.send(LocalStreamEvent::Chunk("好".into())).unwrap();
    svc.poll_local_events(1.1, &doc, &mut st);
    assert_eq!(
        st.ghost_completion.as_ref().map(|g| g.text.as_str()),
        Some("好")
    );
    assert_eq!(svc.ghost_source, Some(GhostSource::Local));
    tx.send(LocalStreamEvent::Done).unwrap();
    svc.poll_local_events(1.2, &doc, &mut st);
    assert!(svc.local_request.is_none());
    assert_eq!(svc.cache.get(&42).map(String::as_str), Some("好"));
    assert_eq!(svc.stats.completions_shown, 1);
}

#[test]
fn local_chunks_never_overwrite_cloud_ghost() {
    let mut svc = CompletionService::with_config_path(temp_config_path("local-cloud"));
    svc.prefs.auto_connect = false;
    svc.prefs.auto_complete = true;
    svc.prefs.local_completion = true;
    let doc = Document::new("今天天气很", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = 5;
    st.editor_focused = true;
    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: 5,
        doc_rev: doc.rev,
        text: "晴朗".into(),
    });
    svc.ghost_source = Some(GhostSource::Cloud);
    let (tx, rx) = std::sync::mpsc::channel();
    svc.local_request = Some(LocalPending {
        anchor: test_block_anchor(&doc, 0, 5),
        started: 1.0,
        raw: String::new(),
        kind: CompletionBlockKind::Paragraph,
        prefix: "今天天气很".into(),
        context_key: 7,
        shown: false,
        cancel: Arc::new(AtomicBool::new(false)),
        rx,
    });
    tx.send(LocalStreamEvent::Chunk("好".into())).unwrap();
    svc.poll_local_events(1.1, &doc, &mut st);
    assert_eq!(
        st.ghost_completion.as_ref().map(|g| g.text.as_str()),
        Some("晴朗"),
        "云端已展示的幽灵文字不能被较慢的本地分片覆盖"
    );
}

#[test]
fn ime_preedit_blocks_but_commit_and_text_resume_completion() {
    let mut svc = CompletionService::with_config_path(temp_config_path("ime-resume"));
    svc.prefs.auto_connect = true;
    svc.prefs.auto_complete = true;
    svc.conn = ConnectionState::Ready;
    svc.session_id = Some("s1".into());
    let ctx = egui::Context::default();
    let mut doc = Document::new("你好", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = 2;
    st.editor_focused = true;
    svc.last_sig = Some(CompletionService::state_signature(&doc, &st));

    // 组合中（preedit 非空）：不触发且清掉脏标记。
    let mut raw = egui::RawInput::default();
    raw.events = vec![egui::Event::Ime(egui::ImeEvent::Preedit {
        text: "shi".into(),
        active_range_chars: None,
    })];
    let mut out = ctx.run_ui(raw, |_| {});
    out.textures_delta.clear();
    svc.update_ime_state(&ctx);
    assert!(svc.ime_composing);
    svc.dirty_since = Some(0.0);
    svc.maybe_request(10.0, &ctx, &doc, &mut st, true);
    assert!(svc.request.is_none() && svc.dirty_since.is_none());

    // 提交文字（Commit + Text）后解除组合态，文档变化重新开始防抖。
    let mut raw = egui::RawInput::default();
    raw.events = vec![
        egui::Event::Ime(egui::ImeEvent::Commit("世界".into())),
        egui::Event::Text("世界".into()),
    ];
    let mut out = ctx.run_ui(raw, |_| {});
    out.textures_delta.clear();
    svc.update_ime_state(&ctx);
    assert!(!svc.ime_composing);
    doc.edit_block(0, "你好世界");
    st.last_cursor = 4;
    svc.tick(&ctx, &doc, &mut st, true);
    assert!(svc.dirty_since.is_some(), "输入法提交后应重新启动补全防抖");
    assert!(!svc.ime_composing);
}

#[test]
fn text_event_clears_stale_ime_composing() {
    let mut svc = CompletionService::with_config_path(temp_config_path("ime-text"));
    svc.ime_composing = true;
    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.events = vec![egui::Event::Text("a".into())];
    let mut out = ctx.run_ui(raw, |_| {});
    out.textures_delta.clear();
    svc.update_ime_state(&ctx);
    assert!(
        !svc.ime_composing,
        "只发 Text 不提交 Ime::Commit 的输入法也要恢复续写"
    );
}

#[test]
fn accepted_completion_chains_next_edit_suggestion_when_enabled() {
    let doc = Document::new("你好", None);
    let st = EditorState::default();
    let mut svc = CompletionService::with_config_path(temp_config_path("next-edit-on"));
    svc.prefs.next_edit_suggestion = true;
    svc.on_accepted(5.0, &doc, &st);
    assert_eq!(svc.dirty_since, Some(5.0));

    svc.prefs.next_edit_suggestion = false;
    svc.on_accepted(6.0, &doc, &st);
    assert!(svc.dirty_since.is_none());
}

#[test]
fn quiet_thought_choice_disables_thought_level_for_completion_session() {
    use markd_acp::{
        SessionConfigKindInfo, SessionConfigOptionInfo, SessionConfigSelectOptionInfo,
        SessionConfigValue,
    };
    let opt = SessionConfigOptionInfo {
        id: "thought_level".into(),
        name: "思考强度".into(),
        description: None,
        category: Some("thought_level".into()),
        kind: SessionConfigKindInfo::Select {
            current_value: "high".into(),
            options: vec![
                SessionConfigSelectOptionInfo {
                    value: "high".into(),
                    name: "High".into(),
                    description: None,
                },
                SessionConfigSelectOptionInfo {
                    value: "medium".into(),
                    name: "Medium".into(),
                    description: None,
                },
                SessionConfigSelectOptionInfo {
                    value: "low".into(),
                    name: "Low".into(),
                    description: None,
                },
            ],
        },
    };
    let choice = quiet_thought_choice(&[opt]).expect("应挑出最低思考档位");
    assert_eq!(choice.0, "thought_level");
    assert_eq!(choice.1, SessionConfigValue::ValueId("low".into()));

    let bool_opt = SessionConfigOptionInfo {
        id: "enable_thinking".into(),
        name: "Thinking".into(),
        description: None,
        category: None,
        kind: SessionConfigKindInfo::Boolean {
            current_value: true,
        },
    };
    assert_eq!(
        quiet_thought_choice(&[bool_opt]),
        Some(("enable_thinking".into(), SessionConfigValue::Boolean(false)))
    );
}

/// 手动运行的续写延迟基准（默认忽略）：
/// `MARKD_LIVE_AGENT=codebuddy MARKD_LIVE_LOCAL_MODEL=qwen3.5:0.8b cargo test -p markd-ui --lib live_completion_latency_bench -- --ignored --nocapture`
#[test]
#[ignore]
fn live_completion_latency_bench() {
    let local_model = std::env::var("MARKD_LIVE_LOCAL_MODEL")
        .ok()
        .filter(|s| !s.is_empty());
    let api_key = std::env::var("MARKD_LIVE_API_KEY")
        .ok()
        .filter(|s| !s.is_empty());
    let use_api = api_key.is_some();
    let agent_id = std::env::var("MARKD_LIVE_AGENT").unwrap_or_else(|_| "codebuddy".into());
    let use_cloud =
        !use_api && (local_model.is_none() || std::env::var("MARKD_LIVE_CLOUD").is_ok());
    let (cmd, args): (&str, Vec<&str>) = match agent_id.as_str() {
        "codebuddy" => ("codebuddy", vec!["--acp"]),
        "opencode" => ("opencode", vec!["acp"]),
        "copilot" => ("copilot", vec!["--acp"]),
        "qoder" => ("qoderclicn", vec!["--acp"]),
        _ => panic!("unknown agent {agent_id}"),
    };
    let path = temp_config_path("bench");
    let cfg = serde_json::json!({
        "version": 2,
        "agents": [{
            "id": agent_id,
            "name": agent_id,
            "command": cmd,
            "args": args,
            "enabled": true
        }],
        "default_agent_id": agent_id,
        "completion_agent_id": agent_id,
        "permission_mode": "ask",
        "auto_connect": use_cloud,
        "auto_complete": true,
        "completion_delay_ms": 420,
        "local_completion": local_model.is_some(),
        "local_model": local_model.clone().unwrap_or_default(),
        "cloud_api_enabled": use_api,
        "cloud_api_base_url": std::env::var("MARKD_LIVE_API_BASE").unwrap_or_default(),
        "cloud_api_key": api_key.unwrap_or_default(),
        "cloud_api_model": std::env::var("MARKD_LIVE_API_MODEL").unwrap_or_default()
    });
    std::fs::write(&path, serde_json::to_string_pretty(&cfg).unwrap()).unwrap();

    let mut svc = CompletionService::with_config_path(path.clone());
    let ctx = egui::Context::default();
    let started = std::time::Instant::now();
    let frame = |ctx: &egui::Context| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            time: Some(started.elapsed().as_secs_f64()),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |_| {});
        out.textures_delta.clear();
    };
    let mut doc = Document::new("人工智能正在", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = "人工智能正在".chars().count();
    st.editor_focused = true;
    frame(&ctx);
    svc.tick(&ctx, &doc, &mut st, true);

    if use_cloud {
        while started.elapsed() < std::time::Duration::from_secs(70) {
            frame(&ctx);
            svc.tick(&ctx, &doc, &mut st, true);
            if svc.status_text().contains("已就绪") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    } else if let Some(model) = &local_model {
        svc.prefs.local_model = model.clone();
        svc.local_models = Some(vec![LocalModelInfo {
            name: model.clone(),
            size: None,
        }]);
    }
    eprintln!(
        "[bench] ready={} connect_ms={} status={} err={:?}",
        svc.status_text().contains("已就绪"),
        started.elapsed().as_millis(),
        svc.status_text(),
        svc.last_error
    );
    assert!(
        svc.status_text().contains("已就绪") || local_model.is_some(),
        "未就绪: {} / {:?}",
        svc.status_text(),
        svc.last_error
    );

    // 给会话配置一点时间应用（关闭思考）。
    for _ in 0..8 {
        frame(&ctx);
        svc.tick(&ctx, &doc, &mut st, true);
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    doc.edit_block(0, "人工智能正在改变");
    st.doc_rev = doc.rev;
    st.last_cursor = "人工智能正在改变".chars().count();
    let req_start = std::time::Instant::now();
    let mut first_ghost_ms: Option<u128> = None;
    let mut final_ms: Option<u128> = None;
    while req_start.elapsed() < std::time::Duration::from_secs(45) {
        frame(&ctx);
        svc.tick(&ctx, &doc, &mut st, true);
        if first_ghost_ms.is_none() && st.ghost_completion.is_some() {
            first_ghost_ms = Some(req_start.elapsed().as_millis());
            eprintln!(
                "[bench] first_ghost_ms={} text={:?}",
                first_ghost_ms.unwrap(),
                st.ghost_completion.as_ref().map(|g| g.text.clone())
            );
        }
        let done = svc.request.is_none()
            && svc.local_request.is_none()
            && svc.api_request.is_none()
            && !svc.busy_session
            && svc.stats.requests > 0;
        if done {
            final_ms = Some(req_start.elapsed().as_millis());
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    eprintln!(
        "[bench] first_ghost_ms={:?} final_ms={:?} stats={:?} err={:?} ghost={:?}",
        first_ghost_ms,
        final_ms,
        svc.stats,
        svc.last_error,
        st.ghost_completion.as_ref().map(|g| g.text.clone())
    );
    let _ = std::fs::remove_file(path);
    assert!(first_ghost_ms.is_some(), "应有续写结果返回");
}

#[test]
fn api_stream_overrides_local_preview_and_sets_ghost() {
    let mut svc = CompletionService::with_config_path(temp_config_path("api-stream"));
    svc.prefs.auto_connect = false;
    svc.prefs.auto_complete = true;
    svc.prefs.cloud_api_enabled = true;
    svc.prefs.cloud_api_key = "sk-test".into();
    let doc = Document::new("今天天气很", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = 5;
    st.editor_focused = true;
    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: 5,
        doc_rev: doc.rev,
        text: "好".into(),
    });
    svc.ghost_source = Some(GhostSource::Local);
    let (tx, rx) = std::sync::mpsc::channel();
    svc.api_request = Some(ApiPending {
        anchor: test_block_anchor(&doc, 0, 5),
        started: 1.0,
        raw: String::new(),
        kind: CompletionBlockKind::Paragraph,
        prefix: "今天天气很".into(),
        context_key: 99,
        shown: false,
        cancel: Arc::new(AtomicBool::new(false)),
        rx,
    });
    tx.send(CloudStreamEvent::Chunk("晴朗".into())).unwrap();
    svc.poll_api_events(1.1, &doc, &mut st);
    assert_eq!(
        st.ghost_completion.as_ref().map(|g| g.text.as_str()),
        Some("晴朗")
    );
    assert_eq!(svc.ghost_source, Some(GhostSource::CloudApi));
    tx.send(CloudStreamEvent::Done).unwrap();
    svc.poll_api_events(1.2, &doc, &mut st);
    assert!(svc.api_request.is_none());
    assert_eq!(svc.cache.get(&99).map(String::as_str), Some("晴朗"));
}

#[test]
fn api_chunks_never_overwrite_acp_ghost() {
    let mut svc = CompletionService::with_config_path(temp_config_path("api-acp"));
    svc.prefs.auto_connect = false;
    svc.prefs.auto_complete = true;
    svc.prefs.cloud_api_enabled = true;
    svc.prefs.cloud_api_key = "sk-test".into();
    let doc = Document::new("今天天气很", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_cursor = 5;
    st.editor_focused = true;
    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: 5,
        doc_rev: doc.rev,
        text: "ACP结果".into(),
    });
    svc.ghost_source = Some(GhostSource::Cloud);
    let (tx, rx) = std::sync::mpsc::channel();
    svc.api_request = Some(ApiPending {
        anchor: test_block_anchor(&doc, 0, 5),
        started: 1.0,
        raw: String::new(),
        kind: CompletionBlockKind::Paragraph,
        prefix: "今天天气很".into(),
        context_key: 11,
        shown: false,
        cancel: Arc::new(AtomicBool::new(false)),
        rx,
    });
    tx.send(CloudStreamEvent::Chunk("API结果".into())).unwrap();
    svc.poll_api_events(1.1, &doc, &mut st);
    assert_eq!(
        st.ghost_completion.as_ref().map(|g| g.text.as_str()),
        Some("ACP结果")
    );
}

#[test]
fn status_text_reports_cloud_api_configuration() {
    let mut svc = CompletionService::with_config_path(temp_config_path("api-status"));
    svc.prefs.auto_complete = true;
    svc.prefs.auto_connect = false;
    svc.prefs.cloud_api_enabled = true;
    svc.prefs.cloud_api_key.clear();
    assert!(svc.status_text().contains("云端API未配置"));
    svc.prefs.cloud_api_key = "sk-test".into();
    assert!(svc.status_text().contains("云端API已就绪"));
}

#[test]
fn completable_kinds_cover_all_text_blocks_and_build_prompts() {
    let cases: &[(&str, CompletionBlockKind)] = &[
        ("普通段落续写", CompletionBlockKind::Paragraph),
        ("# 标题续写", CompletionBlockKind::Heading),
        ("- 列表续写", CompletionBlockKind::List),
        ("> 引用续写", CompletionBlockKind::Quote),
        ("[^1]: 脚注正文", CompletionBlockKind::Footnote),
        ("> [!NOTE]\n> 内容提示正文", CompletionBlockKind::Callout),
        ("<div>html 容器正文</div>", CompletionBlockKind::Div),
        ("```rust\nfn main() {", CompletionBlockKind::Code),
        (
            "````code-group\n```rust\nlet a = 1;\n```\n```python\nprint(1)\n```\n````",
            CompletionBlockKind::CodeGroup,
        ),
        ("```mermaid\ngraph TD\nA-->B", CompletionBlockKind::Diagram),
        ("---\ntitle: 你好\n---", CompletionBlockKind::FrontMatter),
    ];
    for (src, want) in cases {
        let doc = Document::new(src, None);
        let block = doc
            .blocks
            .first()
            .unwrap_or_else(|| panic!("应解析出块：{src}"));
        assert_eq!(
            completable_kind(block),
            Some(*want),
            "块类型识别失败：{src}\n实际块：{block:?}"
        );
        let mut st = EditorState::default();
        st.active = 0;
        let buf = editor::active_block_buffer(block, &st, 0);
        assert!(!buf.trim().is_empty(), "可编辑缓冲不应为空：{src}");
        st.last_cursor = buf.chars().count();
        let (prompt, kind, prefix) =
            build_completion_prompt(&doc, &st).unwrap_or_else(|| panic!("应能构造续写请求：{src}"));
        assert_eq!(kind, *want);
        assert_eq!(prefix, buf);
        assert!(prompt.contains(&format!("当前块类型：{}", want.label())));
        assert!(prompt.contains("只输出续写文本"));
    }
}

#[test]
fn code_group_prompt_and_accept_follow_current_tab() {
    let src = "````code-group\n```rust\nlet a = 1;\n```\n```python\nprint(1)\n```\n````";
    let mut doc = Document::new(src, None);
    let mut st = EditorState::default();
    st.active = 0;
    st.code_group_tab.insert(0, 1);
    let block = doc.blocks[0].clone();
    let buf = editor::active_block_buffer(&block, &st, 0);
    assert_eq!(buf, "print(1)", "代码组缓冲应取当前标签代码");
    st.last_cursor = buf.chars().count();
    let (prompt, kind, prefix) = build_completion_prompt(&doc, &st).unwrap();
    assert_eq!(kind, CompletionBlockKind::CodeGroup);
    assert_eq!(prefix, "print(1)");
    assert!(prompt.contains("print(1)"));

    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: buf.chars().count(),
        doc_rev: doc.rev,
        text: " # 注释".into(),
    });
    assert!(editor::accept_ghost_completion(&mut doc, &mut st));
    let out = doc.source();
    assert!(out.contains("print(1) # 注释"), "{out}");
    assert!(out.contains("let a = 1;"), "其他标签代码应保留：{out}");
}

#[test]
fn code_and_formula_sanitize_keep_indent_and_strip_wrappers() {
    assert_eq!(
        sanitize_completion(
            "    if x {\n        y();\n    }",
            "fn f() {",
            CompletionBlockKind::Code
        ),
        "    if x {\n        y();\n    }"
    );
    assert_eq!(
        sanitize_completion(
            "```rust\n    let x = 1;\n```",
            "fn f() {",
            CompletionBlockKind::Code
        ),
        "    let x = 1;"
    );
    assert_eq!(
        sanitize_completion("$$y + z$$", "x = ", CompletionBlockKind::MathFormula),
        "y + z"
    );
    assert_eq!(
        sanitize_completion(
            "\\(\\frac{a}{b}\\)",
            "x = ",
            CompletionBlockKind::MathFormula
        ),
        "\\frac{a}{b}"
    );
    assert_eq!(
        sanitize_completion("\\ce{2H2 + O2}", "2H2", CompletionBlockKind::ChemFormula),
        "2H2 + O2"
    );
}

#[test]
fn table_cell_request_builds_prompt_and_rejects_incomplete_context() {
    let src = "| 名称 | 说明 |\n| --- | --- |\n| 你好 | 世界 |";
    let doc = Document::new(src, None);
    assert!(
        matches!(doc.blocks.first(), Some(Block::Table { .. })),
        "测试前提：首块应为表格：{:?}",
        doc.blocks
    );
    let mut st = EditorState::default();
    st.active = 0;
    st.table_draft = Some((
        0,
        vec![
            vec!["名称".into(), "说明".into()],
            vec!["你好".into(), "世界".into()],
        ],
        vec![crate::ast::Align::Left, crate::ast::Align::Left],
    ));
    st.table_keyboard_focus = true;
    st.table_cell = Some((0, 1, 0, 2));
    st.table_text_sel = Some((0, 1, 0, 2, 2));

    let (prompt, kind, prefix, anchor) =
        build_table_completion_request(&doc, &st).expect("表格格尾应能构造续写请求");
    assert_eq!(kind, CompletionBlockKind::TableCell);
    assert_eq!(prefix, "你好");
    assert!(prompt.contains("当前块类型：表格单元格"), "{prompt}");
    assert!(prompt.contains("表格表头：名称 | 说明"), "{prompt}");
    assert!(prompt.contains("当前单元格文本（光标在末尾）"));
    assert!(anchor_valid(&anchor, &doc, &st, None));

    // 有选区 / 光标不在格尾 / 失去键盘焦点时都不触发。
    st.table_text_sel = Some((0, 1, 0, 0, 1));
    assert!(build_table_completion_request(&doc, &st).is_none());
    st.table_text_sel = Some((0, 1, 0, 2, 2));
    st.table_cell = Some((0, 1, 0, 1));
    assert!(build_table_completion_request(&doc, &st).is_none());
    st.table_cell = Some((0, 1, 0, 2));
    st.table_keyboard_focus = false;
    assert!(build_table_completion_request(&doc, &st).is_none());
    st.table_keyboard_focus = true;

    // 文档版本变化后旧请求锚点失效。
    let mut edited = doc;
    edited.edit_block(0, "| 名称 | 说明 |\n| --- | --- |\n| 你好呀 | 世界 |");
    assert!(!anchor_valid(&anchor, &edited, &st, None));
}

#[test]
fn table_cell_ghost_accepts_with_tab_writeback_to_document() {
    let src = "| 名称 | 说明 |\n| --- | --- |\n| 你好 | 世界 |";
    let mut doc = Document::new(src, None);
    let mut st = EditorState::default();
    st.active = 0;
    st.table_draft = Some((
        0,
        vec![
            vec!["名称".into(), "说明".into()],
            vec!["你好".into(), "世界".into()],
        ],
        vec![crate::ast::Align::Left, crate::ast::Align::Left],
    ));
    st.table_keyboard_focus = true;
    st.table_cell = Some((0, 1, 0, 2));
    st.table_text_sel = Some((0, 1, 0, 2, 2));

    let (_, _, _, anchor) = build_table_completion_request(&doc, &st).unwrap();
    let mut svc = CompletionService::with_config_path(temp_config_path("table-ghost"));
    svc.set_ghost(&anchor, "，欢迎使用".into(), GhostSource::CloudApi, &mut st);
    assert!(st.ghost_completion.is_none());
    assert_eq!(
        st.table_ghost_completion.as_ref().map(|g| g.text.as_str()),
        Some("，欢迎使用")
    );

    assert!(editor::accept_ghost_completion(&mut doc, &mut st));
    assert!(st.table_ghost_completion.is_none());
    assert_eq!(st.table_draft.as_ref().unwrap().1[1][0], "你好，欢迎使用");
    assert_eq!(
        st.table_cell,
        Some((0, 1, 0, 2 + "，欢迎使用".chars().count()))
    );
    assert!(
        doc.source().contains("| 你好，欢迎使用 | 世界 |"),
        "接受表格续写后应立即写回文档源码：{}",
        doc.source()
    );
    assert!(!st.table_draft_dirty);
}

#[test]
fn formula_request_requires_focus_caret_at_end_and_validates_anchor() {
    let doc = Document::new("$$a^2$$\n\n正文", None);
    let mut st = EditorState::default();
    st.active = 0;
    let mut snap = FormulaCompletionSnapshot {
        kind: FormulaCompletionKind::Math,
        edit_target: Some(0),
        text: "a^2 + ".into(),
        cursor: 6,
        focused: true,
        has_selection: false,
    };
    let (prompt, kind, prefix, anchor) =
        build_formula_completion_request(&snap, &doc, st.active).expect("公式编辑框应支持续写");
    assert_eq!(kind, CompletionBlockKind::MathFormula);
    assert_eq!(prefix, "a^2 + ");
    assert!(prompt.contains("当前编辑类型：块级数学公式"), "{prompt}");
    assert!(anchor_valid(&anchor, &doc, &st, Some(&snap)));

    // 化学公式走单独类型，且接受前置条件一致。
    let chem = FormulaCompletionSnapshot {
        kind: FormulaCompletionKind::Chem,
        edit_target: None,
        text: "2H2 + ".into(),
        cursor: 6,
        focused: true,
        has_selection: false,
    };
    let (chem_prompt, chem_kind, _, chem_anchor) =
        build_formula_completion_request(&chem, &doc, st.active).unwrap();
    assert_eq!(chem_kind, CompletionBlockKind::ChemFormula);
    assert!(chem_prompt.contains("当前编辑类型：化学公式"));
    assert!(anchor_valid(&chem_anchor, &doc, &st, Some(&chem)));

    // 未聚焦 / 有选区 / 光标不在末尾 / 空文本都不触发。
    snap.focused = false;
    assert!(build_formula_completion_request(&snap, &doc, st.active).is_none());
    snap.focused = true;
    snap.has_selection = true;
    assert!(build_formula_completion_request(&snap, &doc, st.active).is_none());
    snap.has_selection = false;
    snap.cursor = 3;
    assert!(build_formula_completion_request(&snap, &doc, st.active).is_none());
    snap.cursor = 6;
    snap.text.clear();
    assert!(build_formula_completion_request(&snap, &doc, st.active).is_none());

    // 快照文本 / 光标 / 焦点变化后旧锚点失效；弹窗关闭（None）也失效。
    snap.text = "a^2 + ".into();
    assert!(anchor_valid(&anchor, &doc, &st, Some(&snap)));
    snap.text = "a^2 + b".into();
    snap.cursor = 7;
    assert!(!anchor_valid(&anchor, &doc, &st, Some(&snap)));
    assert!(!anchor_valid(&anchor, &doc, &st, None));
}

#[test]
fn formula_ghost_is_stored_separately_and_cleared_with_other_ghosts() {
    let doc = Document::new("$$a^2$$\n\n正文", None);
    let mut st = EditorState::default();
    let snap = FormulaCompletionSnapshot {
        kind: FormulaCompletionKind::Math,
        edit_target: Some(0),
        text: "a^2 + ".into(),
        cursor: 6,
        focused: true,
        has_selection: false,
    };
    let (_, _, _, anchor) = build_formula_completion_request(&snap, &doc, st.active).unwrap();
    let mut svc = CompletionService::with_config_path(temp_config_path("formula-ghost"));
    st.ghost_completion = Some(GhostCompletion {
        block: 0,
        cursor: 1,
        doc_rev: doc.rev,
        text: "旧块幽灵".into(),
    });
    svc.set_ghost(&anchor, "b^2".into(), GhostSource::CloudApi, &mut st);
    assert!(st.ghost_completion.is_none(), "设置公式幽灵时应清掉块幽灵");
    assert!(st.table_ghost_completion.is_none());
    assert_eq!(
        svc.formula_ghost.as_ref().map(|g| g.text.as_str()),
        Some("b^2")
    );
    svc.clear_all_ghosts(&mut st);
    assert!(svc.formula_ghost.is_none());
    assert!(svc.formula_ghost_slot().is_none());
}

#[test]
fn accept_ghost_roundtrips_all_new_block_kinds() {
    let cases: &[(&str, CompletionBlockKind, &str)] = &[
        (
            "> [!NOTE]\n> 提示正文",
            CompletionBlockKind::Callout,
            "继续提示",
        ),
        ("<div>容器正文</div>", CompletionBlockKind::Div, " 补充"),
        (
            "```rust\nfn main() {",
            CompletionBlockKind::Code,
            "\n    println!(\"hi\");\n}",
        ),
        (
            "````code-group\n```rust\nlet a = 1;\n```\n```python\nprint(1)\n```\n````",
            CompletionBlockKind::CodeGroup,
            " # 注释",
        ),
        (
            "```mermaid\ngraph TD\nA-->B",
            CompletionBlockKind::Diagram,
            "\nB-->C",
        ),
        (
            "---\ntitle: 你好\n---",
            CompletionBlockKind::FrontMatter,
            "\ntags: [续写]",
        ),
        ("[^1]: 脚注正文", CompletionBlockKind::Footnote, " 补充"),
    ];
    for (src, want, add) in cases {
        let mut doc = Document::new(src, None);
        let mut st = EditorState::default();
        st.active = 0;
        let buf = editor::active_block_buffer(&doc.blocks[0], &st, 0);
        st.last_cursor = buf.chars().count();
        let (_, kind, _) =
            build_completion_prompt(&doc, &st).unwrap_or_else(|| panic!("应能构造续写请求：{src}"));
        assert_eq!(kind, *want);
        st.ghost_completion = Some(GhostCompletion {
            block: 0,
            cursor: st.last_cursor,
            doc_rev: doc.rev,
            text: (*add).into(),
        });
        assert!(
            editor::accept_ghost_completion(&mut doc, &mut st),
            "应接受续写：{src}"
        );
        let out = doc.source();
        assert!(out.contains(add), "接受后续写应写回：{src} -> {out}");
        assert_eq!(
            doc.blocks.first().and_then(completable_kind),
            Some(*want),
            "接受后不应破坏块类型：{src} -> {out}"
        );
    }
}

#[test]
fn markd_ai_api_fallback_enables_manual_continuation_without_auto_complete() {
    let mut svc = CompletionService::with_config_path(temp_config_path("fallback"));
    assert!(!svc.prefs.auto_complete);
    assert!(!svc.has_continuation_channel());
    svc.set_markd_ai_api_fallback(Some(CompletionApiConfig {
        base_url: "https://example.invalid/v1".into(),
        api_key: "sk-test".into(),
        model: "markd-ai-model".into(),
    }));
    assert!(svc.has_continuation_channel());
    assert!(!svc.api_ready(), "自动补全关闭时不算自动 API 就绪");
    assert_eq!(
        svc.api_config(),
        Some((
            "https://example.invalid/v1".into(),
            "sk-test".into(),
            "markd-ai-model".into()
        ))
    );
    // 续写页显式配置的云端 API 优先于 MarkdAI 兜底。
    svc.prefs.cloud_api_enabled = true;
    svc.prefs.cloud_api_base_url = "https://explicit.invalid/v1".into();
    svc.prefs.cloud_api_key = "sk-explicit".into();
    svc.prefs.cloud_api_model = "completion-model".into();
    assert_eq!(
        svc.api_config(),
        Some((
            "https://explicit.invalid/v1".into(),
            "sk-explicit".into(),
            "completion-model".into()
        ))
    );

    let doc = Document::new("第一段内容", None);
    let mut st = EditorState::default();
    st.active = 0;
    let buf = editor::active_block_buffer(&doc.blocks[0], &st, 0);
    st.last_cursor = buf.chars().count();
    let ctx = egui::Context::default();
    assert!(
        svc.request_manual_continue(&ctx, &doc, &mut st),
        "配置了 MarkdAI 兜底后应能手动触发续写"
    );
    assert!(svc.manual_pending);
    assert!(svc.dirty_since.is_some());

    // 未配置任何通道时手动触发失败，由调用方回退到 MarkdAI 对话。
    let mut empty = CompletionService::with_config_path(temp_config_path("fallback-empty"));
    assert!(!empty.request_manual_continue(&ctx, &doc, &mut st));
    assert!(!empty.manual_pending);
}
