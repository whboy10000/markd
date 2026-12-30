use super::*;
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
fn prompt_skips_code_blocks_and_non_end_cursor() {
    let code = Document::new("```rust\nfn main() {}\n```", None);
    let mut st = EditorState::default();
    st.last_cursor = 1;
    assert!(build_completion_prompt(&code, &st).is_none());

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
        block: 0,
        cursor: 5,
        doc_rev: 0,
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
        block: 0,
        cursor: 5,
        doc_rev: doc.rev,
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
        block: 0,
        cursor: 5,
        doc_rev: doc.rev,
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
    assert!(!svc.ime_composing, "只发 Text 不提交 Ime::Commit 的输入法也要恢复续写");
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
    let local_model = std::env::var("MARKD_LIVE_LOCAL_MODEL").ok().filter(|s| !s.is_empty());
    let api_key = std::env::var("MARKD_LIVE_API_KEY").ok().filter(|s| !s.is_empty());
    let use_api = api_key.is_some();
    let agent_id = std::env::var("MARKD_LIVE_AGENT").unwrap_or_else(|_| "codebuddy".into());
    let use_cloud = !use_api && (local_model.is_none() || std::env::var("MARKD_LIVE_CLOUD").is_ok());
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
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))),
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
        block: 0,
        cursor: 5,
        doc_rev: doc.rev,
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
        block: 0,
        cursor: 5,
        doc_rev: doc.rev,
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
