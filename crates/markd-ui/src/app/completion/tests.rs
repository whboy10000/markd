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
    assert_eq!(svc.stats().dismissed, 1);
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
fn acp_config_defaults_enable_background_completion() {
    let cfg = AcpConfig::default();
    assert!(cfg.auto_connect);
    assert!(cfg.auto_complete);
    assert_eq!(cfg.completion_delay_ms, 420);
    let old: AcpConfig =
        serde_json::from_str(r#"{"version":1,"agents":[],"permission_mode":"ask"}"#).unwrap();
    assert!(old.auto_connect);
    assert!(old.auto_complete);
}

#[test]
fn cache_hit_shows_ghost_without_sending_request() {
    let mut svc = CompletionService::with_config_path(temp_config_path("hit"));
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
    assert_eq!(svc.stats().cache_hits, 1);
    assert_eq!(svc.stats().requests, 0);
    assert_eq!(svc.stats().completions_shown, 1);
}

#[test]
fn ime_composition_and_selection_suppress_triggering() {
    let mut svc = CompletionService::with_config_path(temp_config_path("ime"));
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
        "version": 1,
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
        svc.stats(),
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
