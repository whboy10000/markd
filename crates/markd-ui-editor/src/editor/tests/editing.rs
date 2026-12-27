use super::*;

#[test]
fn mindmap_source_edit_keeps_mindmap_fence() {
    let blocks = crate::ast::parse("```mindmap\n@style theme=dawn\n中心主题\n```");
    let ek = EditKind::of(&blocks[0]);
    let src = ek.rebuild("@style theme=dawn\n中心主题2");
    assert!(
        src.starts_with("```mindmap\n"),
        "思维导图源码编辑后必须仍是 mindmap 围栏：{src:?}"
    );
    let again = crate::ast::parse(&src);
    assert!(matches!(
        &again[0],
        Block::Diagram {
            kind: crate::ast::DiagramKind::MindMap,
            ..
        }
    ));
}

/// 原地编辑：标题只编辑文字、代码块只编辑代码，写回时再补回 Markdown 标记。
#[test]
fn edit_kind_rebuilds_markdown() {
    assert_eq!(EditKind::Heading(2).rebuild("标题"), "## 标题");

    let src = EditKind::Code {
        lang: "rust".to_string(),
        quote: 0,
    }
    .rebuild("fn main() {}");
    assert_eq!(src, "```rust\nfn main() {}\n```");
    let blocks = crate::ast::parse(&src);
    assert!(
        matches!(&blocks[0], Block::Code { lang, code, .. } if lang == "rust" && code == "fn main() {}"),
        "代码块写回后应能还原成同一段代码"
    );

    // 多行代码同样可往返
    let src = EditKind::Code {
        lang: String::new(),
        quote: 0,
    }
    .rebuild("a\nb");
    let blocks = crate::ast::parse(&src);
    assert!(matches!(&blocks[0], Block::Code { code, .. } if code == "a\nb"));

    // 末尾空行（缓冲以 \n 结尾）也要能往返：在末行回车产生的空行不丢失
    let src = EditKind::Code {
        lang: "rust".to_string(),
        quote: 0,
    }
    .rebuild("a\n");
    let blocks = crate::ast::parse(&src);
    assert!(
        matches!(&blocks[0], Block::Code { code, .. } if code == "a\n"),
        "{src}"
    );
    let src = EditKind::Code {
        lang: "rust".to_string(),
        quote: 0,
    }
    .rebuild("\n");
    let blocks = crate::ast::parse(&src);
    assert!(
        matches!(&blocks[0], Block::Code { code, .. } if code == "\n"),
        "{src}"
    );
}

/// Front Matter 编辑缓冲只含 yaml 正文（不含 `---` 围栏），写回补回围栏，
/// 与代码块同一套往返口径：包括末尾空行、空正文。
#[test]
fn front_matter_edit_kind_roundtrips_yaml_body() {
    let doc = Document::new("---\ntitle: 标题\ntags: [a, b]\n---\n\n正文", None);
    let b = &doc.blocks[0];
    assert!(
        matches!(EditKind::of(b), EditKind::FrontMatter),
        "Front Matter 应有专用编辑形态"
    );
    assert_eq!(
        block_buffer(b),
        "title: 标题\ntags: [a, b]",
        "编辑缓冲不应含 --- 围栏"
    );
    assert_eq!(rebuild_source(b, &block_buffer(b)), b.source());

    // 回车在末尾产生的空行不能丢（与 Code 同一口径）。
    let src = EditKind::FrontMatter.rebuild("title: 标题\n");
    let blocks = crate::ast::parse(&src);
    assert!(
        matches!(&blocks[0], Block::FrontMatter { yaml, .. } if yaml == "title: 标题\n"),
        "{src}"
    );

    // 正文删空：围栏块仍写回空围栏，不打回普通段落。
    let src = EditKind::FrontMatter.rebuild("");
    let blocks = crate::ast::parse(&src);
    assert!(matches!(&blocks[0], Block::FrontMatter { yaml, .. } if yaml.is_empty()));
}

/// 引用块进入编辑态时隐藏 `>`，保留行内 Markdown；写回时补回相同层级。
#[test]
fn quote_edit_hides_marker_and_roundtrips() {
    let doc = Document::new("> 引用 **加粗** 文字", None);
    let b = &doc.blocks[0];
    assert!(
        matches!(EditKind::of(b), EditKind::Quote { level: 1 }),
        "引用应识别为 Quote 编辑类型"
    );
    assert_eq!(block_buffer(b), "引用 **加粗** 文字", "编辑缓冲不应含 `>`");
    assert_eq!(
        rebuild_source(b, &block_buffer(b)),
        "> 引用 **加粗** 文字",
        "写回应补回 `>` 且不丢失行内格式"
    );

    // 多级引用：连续 `>` 的层级要原样保留
    let doc = Document::new(">> 嵌套引用", None);
    let b = &doc.blocks[0];
    assert!(matches!(EditKind::of(b), EditKind::Quote { level: 2 }));
    assert_eq!(block_buffer(b), "嵌套引用");
    assert_eq!(rebuild_source(b, "嵌套引用"), ">> 嵌套引用");
}

/// 引用按钮是开关：已是引用的块再点一次变回普通段落，普通段落点一次变引用。
#[test]
fn quote_command_toggles_quote_off() {
    let mut doc = Document::new("引用文字", None);
    let mut state = EditorState::default();
    state.active = 0;
    assert!(matches!(doc.blocks[0], Block::Paragraph { .. }));

    apply_prefix(&mut doc, &mut state, "> ");
    assert!(
        matches!(doc.blocks[0], Block::Quote { .. }),
        "第一次点击应加上引用：{}",
        doc.blocks[0].source()
    );

    apply_prefix(&mut doc, &mut state, "> ");
    assert!(
        matches!(doc.blocks[0], Block::Paragraph { .. }),
        "再次点击应还原成普通段落：{}",
        doc.blocks[0].source()
    );
    assert_eq!(doc.blocks[0].source(), "引用文字", "取消引用不应丢文字");
}

/// 跨块拖选后点引用：选中的引用块整体还原，空行保持原样。
#[test]
fn quote_command_toggles_off_across_selection() {
    let mut doc = Document::new("> 甲\n\n> 乙", None);
    let mut state = EditorState::default();
    state.cross_sel = Some((0, 0, 2, 1));

    apply_prefix(&mut doc, &mut state, "> ");
    assert!(
        doc.blocks.iter().all(|b| !matches!(b, Block::Quote { .. })),
        "选区内的引用块应全部还原：{:?}",
        doc.blocks.iter().map(|b| b.source()).collect::<Vec<_>>()
    );
    assert!(state.cross_sel.is_none(), "处理完应清空跨块选区");

    // 选区里混有普通段落时仍然统一加引用，不做「取消」。
    let mut doc = Document::new("> 甲\n\n乙", None);
    let mut state = EditorState::default();
    state.cross_sel = Some((0, 0, 2, 1));
    apply_prefix(&mut doc, &mut state, "> ");
    assert!(
        doc.blocks
            .iter()
            .filter(|b| !b.source().trim().is_empty())
            .all(|b| matches!(b, Block::Quote { .. })),
        "混选时应统一加引用：{:?}",
        doc.blocks.iter().map(|b| b.source()).collect::<Vec<_>>()
    );

    // 选区里包含「引用内代码块」：取消引用要把代码块每行的 `>` 都去掉，
    // 变成普通代码块，而不是只剥掉第一行前缀把代码弄坏。
    let mut doc = Document::new("> 说明\n> ```rust\n> let a = 1;\n> ```", None);
    let mut state = EditorState::default();
    state.cross_sel = Some((0, 0, 1, 0));
    apply_prefix(&mut doc, &mut state, "> ");
    assert!(matches!(doc.blocks[0], Block::Paragraph { .. }));
    assert!(matches!(
        &doc.blocks[1],
        Block::Code { quote: 0, code, .. } if code == "let a = 1;"
    ));
}

/// 引用里的代码块：编辑缓冲只含代码，写回时逐行补回 `>`，往返不丢引用。
#[test]
fn quoted_code_edit_roundtrips() {
    let doc = Document::new("> ```rust\n> let a = 1;\n> let b = 2;\n> ```", None);
    let b = &doc.blocks[0];
    assert!(matches!(EditKind::of(b), EditKind::Code { quote: 1, .. }));
    assert_eq!(block_buffer(b), "let a = 1;\nlet b = 2;");
    let src = rebuild_source(b, &block_buffer(b));
    assert_eq!(src, "> ```rust\n> let a = 1;\n> let b = 2;\n> ```");
    let re = crate::ast::parse(&src);
    assert!(matches!(
        &re[0],
        Block::Code { quote: 1, code, .. } if code == "let a = 1;\nlet b = 2;"
    ));
}

/// 在引用内代码块里打字：写回源码时每行仍带 `>`，不会把代码块挤出引用。
#[test]
fn typing_in_quoted_code_stays_quoted() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ctx = egui::Context::default();
    let run = |doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>| {
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let _ = show_editor(
                    ui,
                    doc,
                    state,
                    &theme,
                    &c,
                    &mut images,
                    None,
                    &[],
                    false,
                    false,
                    false,
                    false,
                    1,
                    &mut actions,
                );
            });
        });
        out.textures_delta.clear();
    };
    let mut doc = Document::new("> ```rust\n> fn main() {}\n> ```", None);
    let mut state = EditorState {
        active: 0,
        focus_req: Some(0),
        last_cursor: 12,
        ..Default::default()
    };
    // 第一帧把焦点交给代码块的 TextEdit，第二帧输入字符。
    run(&mut doc, &mut state, vec![]);
    run(&mut doc, &mut state, vec![egui::Event::Text("x".into())]);
    let src = doc.blocks[0].source().to_string();
    assert!(
        src.starts_with("> ```rust\n> "),
        "代码块应仍在引用内：{src}"
    );
    assert!(src.contains('x'), "输入的字符应进入引用内代码块：{src}");
    assert!(src.ends_with("> ```"), "闭合围栏应保留引用前缀：{src}");
}

/// 光标在引用里点「代码块」：插入的代码块仍属于引用（quote 层级），
/// 而不是把引用拆成两段、代码块跑到引用外面。
#[test]
fn insert_code_block_inside_quote_stays_quoted() {
    let mut doc = Document::new("> 引用文字", None);
    let mut state = EditorState::default();
    state.active = 0;
    insert_code_block(&mut doc, &mut state);
    assert_eq!(state.active, 1, "新代码块应成为活动块");
    match &doc.blocks[1] {
        Block::Code {
            quote, lang, code, ..
        } => {
            assert_eq!(*quote, 1);
            assert_eq!(lang, "");
            assert_eq!(code, "");
        }
        other => panic!("应插入引用内的空代码块，实际 {other:?}"),
    }
    // 引用本身还在，代码块没有把引用拆掉。
    assert!(matches!(doc.blocks[0], Block::Quote { .. }));
    // 普通段落里插入仍是普通代码块。
    let mut doc = Document::new("普通段落", None);
    let mut state = EditorState::default();
    state.active = 0;
    insert_code_block(&mut doc, &mut state);
    assert!(matches!(&doc.blocks[1], Block::Code { quote: 0, .. }));
}

/// 插入图片后光标落在图片下方的空段落：图片块不处于编辑态，
/// 这样插图完成即可看到渲染后的预览，而不是 `![](...)` 源码。
#[test]
fn insert_image_leaves_preview_rendered() {
    let mut doc = Document::new("段落", None);
    let mut state = EditorState::default();
    state.active = 0;
    insert_rendered_block(&mut doc, &mut state, "![a](imgs/a.png)");
    assert!(
        matches!(&doc.blocks[1], Block::Paragraph { source, .. } if source.as_str() == "![a](imgs/a.png)"),
        "图片应插成独立段落：{:?}",
        doc.blocks.iter().map(|b| b.source()).collect::<Vec<_>>()
    );
    assert!(
        matches!(&doc.blocks[2], Block::Blank { .. }),
        "图片后应补一个空段落"
    );
    assert_eq!(state.active, 2, "光标应落在图片下方的空段落");
    assert_eq!(state.focus_req, Some(2));
}

/// 点击渲染态的图片：该块进入编辑态，界面上露出 `![文件名](路径)` 源码；
/// 点击别处后图片恢复渲染。
#[test]
fn clicking_rendered_image_reveals_source() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let dir = std::env::temp_dir().join(format!("markd-img-click-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    image::RgbaImage::from_pixel(120, 80, image::Rgba([200, 40, 40, 255]))
        .save(dir.join("a.png"))
        .unwrap();
    let path = dir.join("note.md");
    std::fs::write(&path, "").unwrap();
    let mut doc = Document::new("![a](a.png)\n\n文字", Some(path));
    let mut state = EditorState::default();
    state.active = 2;
    let ctx = egui::Context::default();
    let run = |doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>| {
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let _ = show_editor(
                    ui,
                    doc,
                    state,
                    &theme,
                    &c,
                    &mut images,
                    Some(&dir),
                    &[],
                    false,
                    false,
                    false,
                    false,
                    1,
                    &mut actions,
                );
            });
        });
        out.textures_delta.clear();
    };
    // 先渲染一帧，让图片纹理与布局就绪
    run(&mut doc, &mut state, vec![]);
    let p = egui::pos2(400.0, 25.0);
    run(
        &mut doc,
        &mut state,
        vec![
            egui::Event::PointerMoved(p),
            egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    run(
        &mut doc,
        &mut state,
        vec![egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    assert_eq!(state.active, 0, "点击图片应进入该块的源码编辑态");
}

/// 列表交互对齐 Typora：
/// - 回车后下一行仍是同类型列表（有序序号 +1、任务项回到未勾选）；
/// - Tab 让当前项变成子列表（缩进一级），Shift+Tab 退回上一级。
#[test]
fn list_enter_and_tab_match_typora() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ctx = egui::Context::default();

    let key = |k: egui::Key, shift: bool| -> Vec<egui::Event> {
        vec![egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                shift,
                ..Default::default()
            },
        }]
    };

    let run = |doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>| {
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let _ = show_editor(
                    ui,
                    doc,
                    state,
                    &theme,
                    &c,
                    &mut images,
                    None,
                    &[],
                    false,
                    false,
                    false,
                    false,
                    1,
                    &mut actions,
                );
            });
        });
        out.textures_delta.clear();
    };

    // Tab：第二项缩进成子列表；Shift+Tab 退回。
    let mut doc = Document::new("- 父项\n- 子项", None);
    assert_eq!(doc.blocks.len(), 1, "连续列表应为一个列表块");
    let mut state = EditorState {
        active: 0,
        focus_req: Some(0),
        last_cursor: "父项\n".chars().count(),
        tab_size: 2,
        ..Default::default()
    };
    run(&mut doc, &mut state, key(egui::Key::Tab, false));
    assert_eq!(
        doc.blocks[0].source(),
        "- 父项\n  - 子项",
        "Tab 应把当前列表项缩进为子列表"
    );
    run(&mut doc, &mut state, key(egui::Key::Tab, true));
    assert_eq!(
        doc.blocks[0].source(),
        "- 父项\n- 子项",
        "Shift+Tab 应退回上一级"
    );

    // 最多四级：连续 Tab 到第四级后再按不再增加缩进，Shift+Tab 可逐级退回。
    let mut doc = Document::new("- 四级项", None);
    let mut state = EditorState {
        active: 0,
        focus_req: Some(0),
        tab_size: 2,
        ..Default::default()
    };
    for _ in 0..3 {
        run(&mut doc, &mut state, key(egui::Key::Tab, false));
    }
    assert_eq!(
        doc.blocks[0].source(),
        "      - 四级项",
        "三级缩进应到第四级"
    );
    run(&mut doc, &mut state, key(egui::Key::Tab, false));
    assert_eq!(
        doc.blocks[0].source(),
        "      - 四级项",
        "第四级再按 Tab 不应继续缩进"
    );
    run(&mut doc, &mut state, key(egui::Key::Tab, true));
    assert_eq!(
        doc.blocks[0].source(),
        "    - 四级项",
        "第四级按 Shift+Tab 应退回第三级"
    );

    // 无序列表回车：下一行还是无序列表。
    let mut doc = Document::new("- 父项", None);
    let mut state = EditorState {
        active: 0,
        focus_req: Some(0),
        last_cursor: 2,
        tab_size: 2,
        ..Default::default()
    };
    run(&mut doc, &mut state, key(egui::Key::Enter, false));
    assert!(
        matches!(&doc.blocks[0], Block::List { items, .. } if items.last().is_some_and(|item| item.marker == "-")),
        "回车后应新建同类型的无序列表项，实际 {:?}",
        doc.blocks
    );

    // 有序列表回车：序号自动 +1。
    let mut doc = Document::new("3. 序号", None);
    let mut state = EditorState {
        active: 0,
        focus_req: Some(0),
        last_cursor: 2,
        tab_size: 2,
        ..Default::default()
    };
    run(&mut doc, &mut state, key(egui::Key::Enter, false));
    assert!(
        matches!(&doc.blocks[0], Block::List { items, .. } if items.last().is_some_and(|item| item.marker == "4.")),
        "有序列表回车序号应 +1，实际 {:?}",
        doc.blocks
    );

    // 任务列表回车：新项保持任务列表，但回到未勾选。
    let mut doc = Document::new("- [x] 完成", None);
    let mut state = EditorState {
        active: 0,
        focus_req: Some(0),
        last_cursor: 2,
        tab_size: 2,
        ..Default::default()
    };
    run(&mut doc, &mut state, key(egui::Key::Enter, false));
    assert!(
        matches!(
            &doc.blocks[0],
            Block::List { items, .. } if items.last().is_some_and(|item| item.checked == Some(false))
        ),
        "任务列表回车应新建未勾选的任务项，实际 {:?}",
        doc.blocks
    );
}

/// 代码块编辑态：Tab 向右缩进 4 个空格、Shift+Tab 向左缩进 4 个空格；
/// 选中多行时逐行缩进并保持原文字仍在选区里（连续按 Tab 才能继续缩进）。
#[test]
fn code_block_tab_and_shift_tab_indent_by_four_spaces() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ctx = egui::Context::default();
    let tab_key = 1u64;
    let id = egui::Id::unique(("block_edit", tab_key, 0usize));

    let run = |doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>| {
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let c = ui.ctx().clone();
                let _ = show_editor(
                    ui,
                    doc,
                    state,
                    &theme,
                    &c,
                    &mut images,
                    None,
                    &[],
                    false,
                    false,
                    false,
                    false,
                    tab_key,
                    &mut actions,
                );
            });
        });
        out.textures_delta.clear();
    };
    let tab = |shift: bool| {
        vec![egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                shift,
                ..Default::default()
            },
        }]
    };

    let mut doc = Document::new("```rust\naa\nbb\ncc\n```", None);
    let mut state = EditorState {
        active: 0,
        focus_req: Some(0),
        last_cursor: 0,
        ..Default::default()
    };
    // 先空跑两帧：第一帧让代码编辑框拿到焦点，第二帧把 Tab 锁焦过滤器注册上，
    // 再在它的 TextEdit 里放下选区 "aa\nbb"。
    run(&mut doc, &mut state, vec![]);
    run(&mut doc, &mut state, vec![]);
    let mut ts = egui::TextEdit::load_state(&ctx, id).expect("代码编辑框应已建立状态");
    ts.cursor.set_char_range(Some(egui::text::CCursorRange::two(
        egui::text::CCursor::new(0),
        egui::text::CCursor::new(5),
    )));
    ts.store(&ctx, id);

    run(&mut doc, &mut state, tab(false));
    assert_eq!(
        doc.source(),
        "```rust\n    aa\n    bb\ncc\n```",
        "Tab 应把选中两行各缩进 4 个空格"
    );
    assert_eq!(state.sel, Some((4, 13)), "缩进后选区应仍覆盖原文字");

    run(&mut doc, &mut state, tab(true));
    assert_eq!(
        doc.source(),
        "```rust\naa\nbb\ncc\n```",
        "Shift+Tab 应把选中两行各退回 4 个空格"
    );
    assert_eq!(state.sel, Some((0, 5)), "反缩进后选区应回到原范围");

    // 无选区：Tab 在光标处插入 4 个空格，Shift+Tab 再退回；缩进宽度固定 4，
    // 不受列表缩进设置（tab_size=2）影响。
    let mut ts = egui::TextEdit::load_state(&ctx, id).unwrap();
    ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(
        egui::text::CCursor::new(0),
    )));
    ts.store(&ctx, id);
    let mut state = EditorState {
        active: 0,
        last_cursor: 0,
        tab_size: 2,
        ..state
    };
    run(&mut doc, &mut state, vec![]);
    run(&mut doc, &mut state, tab(false));
    assert_eq!(
        doc.source(),
        "```rust\n    aa\nbb\ncc\n```",
        "无选区 Tab 应在光标处插入 4 个空格"
    );
    assert_eq!(state.last_cursor, 4);
    run(&mut doc, &mut state, tab(true));
    assert_eq!(
        doc.source(),
        "```rust\naa\nbb\ncc\n```",
        "无选区 Shift+Tab 应把光标所在行退回 4 个空格"
    );
    assert_eq!(state.last_cursor, 0);
}

/// 引用按钮作用于代码块：围栏与每一行正文都补 `>`，只生成一个引用内代码块，
/// 而不是「空代码块 + 正文段落 + 空代码块」。
#[test]
fn quote_command_on_code_block_keeps_code() {
    let mut doc = Document::new("```rust\nlet a = 1;\nlet b = 2;\n```", None);
    let mut state = EditorState::default();
    state.active = 0;
    apply_prefix(&mut doc, &mut state, "> ");
    assert_eq!(
        doc.blocks.len(),
        1,
        "代码块不应被拆散：{:?}",
        doc.blocks.iter().map(|b| b.source()).collect::<Vec<_>>()
    );
    assert!(
        matches!(
            &doc.blocks[0],
            Block::Code { quote: 1, lang, code, .. }
                if lang == "rust" && code == "let a = 1;\nlet b = 2;"
        ),
        "应变成引用内代码块且代码不变：{}",
        doc.blocks[0].source()
    );
    assert_eq!(state.focus_req, Some(0), "改完应把焦点还给编辑区");

    // 再点一次取消引用，代码原样保留。
    apply_prefix(&mut doc, &mut state, "> ");
    assert!(matches!(
        &doc.blocks[0],
        Block::Code { quote: 0, code, .. } if code == "let a = 1;\nlet b = 2;"
    ));
}

/// 跨块拖选里包含代码块时点引用：代码块每行都补 `>`，正文不被拆出来。
#[test]
fn quote_command_on_selected_code_block_keeps_code() {
    let mut doc = Document::new("前言\n\n```rust\nlet a = 1;\n```", None);
    let mut state = EditorState::default();
    state.cross_sel = Some((0, 0, 2, 1));
    apply_prefix(&mut doc, &mut state, "> ");
    assert!(matches!(&doc.blocks[0], Block::Quote { .. }));
    assert!(
        matches!(&doc.blocks[2], Block::Code { quote: 1, code, .. } if code == "let a = 1;"),
        "选区里的代码块应整体变成引用内代码块：{}",
        doc.blocks[2].source()
    );
}

/// 点工具条按钮会让编辑框失焦；改完块级格式后必须把焦点和光标还回去，
/// 否则用户继续打字会「没反应」。
#[test]
fn quote_command_keeps_focus_for_typing() {
    let mut doc = Document::new("文字", None);
    let mut state = EditorState::default();
    state.active = 0;
    apply_prefix(&mut doc, &mut state, "> ");
    type_after(&mut doc, &mut state, "x");
    assert_eq!(
        doc.blocks[0].source(),
        "> 文字x",
        "点引用后应能直接继续输入"
    );
}

/// 插入代码块后立刻键盘输入：内容应进入新代码块，而不是丢失。
#[test]
fn insert_code_block_allows_immediate_typing() {
    let mut doc = Document::new("文字", None);
    let mut state = EditorState::default();
    state.active = 0;
    insert_code_block(&mut doc, &mut state);
    assert_eq!(state.last_cursor, 0, "光标应落在代码正文开头");
    type_after(&mut doc, &mut state, "x");
    assert_eq!(doc.source(), "文字\n```\nx\n```");
}

/// 引用里插入代码块后立刻输入：内容进入引用内代码块。
#[test]
fn insert_code_block_in_quote_allows_immediate_typing() {
    let mut doc = Document::new("> 引用", None);
    let mut state = EditorState::default();
    state.active = 0;
    insert_code_block(&mut doc, &mut state);
    type_after(&mut doc, &mut state, "x");
    assert_eq!(doc.source(), "> 引用\n> ```\n> x\n> ```");
}

/// 跑一帧让焦点落地，再注入一个文本事件。
fn type_after(doc: &mut Document, state: &mut EditorState, text: &str) {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    run_editor_frame(&ctx, doc, state, &theme, &mut images, &mut actions, vec![]);
    run_editor_frame(
        &ctx,
        doc,
        state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Text(text.into())],
    );
}

/// 刚插入的空代码块点引用：保持为一个引用内代码块，光标回位后能继续输入。
/// 回归：以前只给第一行加 `>`，会被解析成「空代码块 + 正文」，看起来像代码块坏了。
#[test]
fn quote_command_on_empty_code_block_allows_typing() {
    let mut doc = Document::new("文字", None);
    let mut state = EditorState::default();
    state.active = 0;
    insert_code_block(&mut doc, &mut state);
    apply_prefix(&mut doc, &mut state, "> ");
    assert_eq!(
        doc.blocks.len(),
        2,
        "插入的代码块应整体变成引用内代码块：{:?}",
        doc.blocks.iter().map(|b| b.source()).collect::<Vec<_>>()
    );
    assert!(matches!(
        &doc.blocks[1],
        Block::Code { quote: 1, code, .. } if code.is_empty()
    ));
    type_after(&mut doc, &mut state, "x");
    assert_eq!(doc.source(), "文字\n> ```\n> x\n> ```");
}

/// 注入一次按键事件（按下 + 松开），复用同一个 ctx 让焦点/galley 保持热态。
fn enter_after(doc: &mut Document, state: &mut EditorState) {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    run_editor_frame(&ctx, doc, state, &theme, &mut images, &mut actions, vec![]);
    for pressed in [true, false] {
        run_editor_frame(
            &ctx,
            doc,
            state,
            &theme,
            &mut images,
            &mut actions,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
    }
}

/// Front Matter 编辑态要和代码块一样能回车换行：在 yaml 正文里加一行，
/// 围栏 `---` 保持完整、AST 仍是一个 FrontMatter 块。
#[test]
fn front_matter_edit_allows_enter_within_yaml() {
    // 现在 Front Matter 以元数据卡片呈现，不在编辑区进入 TextEdit 源码编辑；
    // 回车不会把 yaml 改乱或拆成多个块，编辑统一走元数据弹窗。
    let mut doc = Document::new("---\ntitle: 标题\n---\n\n正文", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    state.last_cursor = 6;
    let before = doc.source();
    enter_after(&mut doc, &mut state);
    assert_eq!(doc.source(), before, "Front Matter 活动块不应被回车改写");
    assert_eq!(doc.blocks.len(), 3, "不应拆出新的块");
}

/// Front Matter 编辑态：常驻功能栏（左侧主题强调色标签 + 复制/删除/折叠）、
/// 分隔线、yaml 编辑区。渲染态保持悬浮按钮，不受此测试影响。
#[test]
fn front_matter_edit_shows_permanent_header() {
    let ctx = egui::Context::default();
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut doc = Document::new("---\ntitle: 标题\n---\n\n正文", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    let mut images = ImageCache::new();
    let outline = doc.outline();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let _ = show_editor(
                    ui,
                    &mut doc,
                    &mut state,
                    &theme,
                    &ctx,
                    &mut images,
                    None,
                    &outline,
                    false,
                    false,
                    false,
                    false,
                    1,
                    &mut actions,
                );
            });
        },
    );
    let mut out = out;
    out.textures_delta.clear();
    let texts: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t == "文档元数据"),
        "元数据卡片应常驻「文档元数据」：{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == "编辑" || t == "yaml"),
        "右上角编辑入口只保留图标，不再画「编辑」文字或旧代码块 yaml 功能栏：{texts:?}"
    );
    let btn = crate::render::YFM_TOOL_BTN;
    let icon_boxes: Vec<_> = out
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - btn).abs() < 0.5 && (r.rect.height() - btn).abs() < 0.5 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    assert!(
        icon_boxes.len() >= 4,
        "元数据卡片头部应常驻 4 个图标盒子（编辑/复制/折叠/删除），实际 {}",
        icon_boxes.len()
    );
}

/// 图片源码编辑态下用鼠标拖选上方 `![...](...)` 源码（含反向拖选），
/// 选区必须交给 TextEdit 原生处理；按退格要删除选中的图片源码，
/// 不能像旧实现那样被原子块 cross_sel 抢占成零长度选区、退格只取消选中。
#[test]
fn dragging_image_source_and_backspace_deletes_image() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let src = "![Shot](a.png)";
    for right_to_left in [true, false] {
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let mut doc = Document::new(src, None);
        let mut state = EditorState::default();
        state.active = 0;
        state.focus_req = Some(0);
        let ctx = egui::Context::default();
        let mut run = |doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>| {
            run_editor_frame(&ctx, doc, state, &theme, &mut images, &mut actions, events);
        };
        for _ in 0..3 {
            run(&mut doc, &mut state, vec![]);
        }
        let (l, t, ..) = state
            .last_block_rects
            .iter()
            .find(|(i, _)| *i == 0)
            .map(|(_, x)| *x)
            .unwrap();
        let (from, to) = if right_to_left {
            (
                egui::pos2(l + 130.0, t + 10.0),
                egui::pos2(l + 2.0, t + 10.0),
            )
        } else {
            (
                egui::pos2(l + 2.0, t + 10.0),
                egui::pos2(l + 130.0, t + 10.0),
            )
        };
        run(
            &mut doc,
            &mut state,
            vec![
                egui::Event::PointerMoved(from),
                egui::Event::PointerButton {
                    pos: from,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
        );
        run(
            &mut doc,
            &mut state,
            vec![egui::Event::PointerMoved(egui::pos2(
                (from.x + to.x) / 2.0,
                from.y,
            ))],
        );
        run(&mut doc, &mut state, vec![egui::Event::PointerMoved(to)]);
        run(&mut doc, &mut state, vec![egui::Event::PointerMoved(to)]);
        run(
            &mut doc,
            &mut state,
            vec![egui::Event::PointerButton {
                pos: to,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );
        run(
            &mut doc,
            &mut state,
            vec![egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        assert!(
            doc.source().is_empty(),
            "right_to_left={right_to_left} 退格应删除选中的图片源码，实际 {:?}",
            doc.source()
        );
    }
}

#[test]
fn image_source_drag_outside_block_backspace_deletes_whole_image() {
    // 回归：纯图片段落编辑态的源码 TextEdit 显示完整 Markdown，而 `plain()`
    // 只有 alt 文本。从源码中部按下、拖出块矩形外后按退格，必须整块删除图片，
    // 不能因为按下锚点被换算成 alt 里的错误下标而把整张图片原样拼回去。
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let src = "![iShot_2026-12-08_12.37.09](https://gitee.com/domitius/markd_images/raw/master/images/2026/12/23/1797997531265-1797997511569-iShot_2026-12-08_12-37-09.png)";
    for from_x in [2.0_f32, 80.0, 140.0] {
        let mut images = ImageCache::new();
        let mut actions: Vec<crate::render::Action> = Vec::new();
        let mut doc = Document::new(src, None);
        let mut state = EditorState::default();
        state.active = 0;
        state.focus_req = Some(0);
        let ctx = egui::Context::default();
        let mut run = |doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>| {
            run_editor_frame(&ctx, doc, state, &theme, &mut images, &mut actions, events);
        };
        for _ in 0..4 {
            run(&mut doc, &mut state, vec![]);
        }
        let (l, t, _, b) = state
            .last_block_rects
            .iter()
            .find(|(i, _)| *i == 0)
            .map(|(_, x)| *x)
            .unwrap();
        let from = egui::pos2(l + from_x, t + 8.0);
        let mid = egui::pos2(l + from_x + 60.0, t + 8.0);
        let to = egui::pos2(l + 120.0, b + 40.0);
        run(
            &mut doc,
            &mut state,
            vec![
                egui::Event::PointerMoved(from),
                egui::Event::PointerButton {
                    pos: from,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
        );
        run(&mut doc, &mut state, vec![egui::Event::PointerMoved(mid)]);
        run(&mut doc, &mut state, vec![egui::Event::PointerMoved(to)]);
        run(&mut doc, &mut state, vec![egui::Event::PointerMoved(to)]);
        run(
            &mut doc,
            &mut state,
            vec![egui::Event::PointerButton {
                pos: to,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );
        run(
            &mut doc,
            &mut state,
            vec![egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        assert!(
            doc.source().is_empty(),
            "from_x={from_x} 拖出块外后按退格应删除整张图片，实际 {:?}",
            doc.source()
        );
    }
}

#[test]
fn inserted_paragraph_above_or_below_heading_typing_keeps_layout_stable() {
    // 回归：右键「在上方/下方插入段落」得到的空段落要按完整段落高度排版，
    // 不能先按普通分隔空行的 9px 紧凑占位；否则第一笔输入时块高突然跳成整行，
    // 下方标题和正文整片往下跑。每个标题级别、上下两侧都验证。
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    for level in 1..=6u8 {
        let heading = format!("{} 标题层级{}", "#".repeat(level as usize), level);
        let src = format!("标题上方\n\n{heading}\n\n正文内容");
        for above in [true, false] {
            let mut images = ImageCache::new();
            let mut actions: Vec<crate::render::Action> = Vec::new();
            let mut doc = Document::new(&src, None);
            let mut state = EditorState::default();
            state.active = 2;
            state.focus_req = Some(2);
            let ctx = egui::Context::default();
            let mut run =
                |doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>| {
                    run_editor_frame(&ctx, doc, state, &theme, &mut images, &mut actions, events);
                };
            for _ in 0..4 {
                run(&mut doc, &mut state, vec![]);
            }
            crate::editor::commands::insert_paragraph(&mut doc, &mut state, above);
            for _ in 0..4 {
                run(&mut doc, &mut state, vec![]);
            }
            let active = state.active;
            let tops: Vec<(usize, f32)> = state
                .last_block_rects
                .iter()
                .map(|(i, r)| (*i, r.1))
                .collect();
            run(
                &mut doc,
                &mut state,
                vec![egui::Event::Text("哈哈哈".into())],
            );
            for _ in 0..4 {
                run(&mut doc, &mut state, vec![]);
            }
            let after: Vec<(usize, f32)> = state
                .last_block_rects
                .iter()
                .map(|(i, r)| (*i, r.1))
                .collect();
            let moved: Vec<_> = tops
                .iter()
                .zip(after.iter())
                .filter(|(a, b)| (a.1 - b.1).abs() > 0.5)
                .collect();
            assert!(
                moved.is_empty(),
                "L{level} above={above} 输入后周围块不应位移：{moved:?}（active={active}, src={:?}）",
                doc.source()
            );
        }
    }
}

#[test]
fn rendered_block_trailing_blank_typing_keeps_following_content_fixed() {
    // 回归：插入图片 / 渲染块后补出的空段落同样按完整段落高度预留，
    // 落字时不再把下方原有内容顶下去。
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut doc = Document::new("前文\n\n后文", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    let ctx = egui::Context::default();
    let mut run = |doc: &mut Document, state: &mut EditorState, events: Vec<egui::Event>| {
        run_editor_frame(&ctx, doc, state, &theme, &mut images, &mut actions, events);
    };
    for _ in 0..4 {
        run(&mut doc, &mut state, vec![]);
    }
    crate::editor::commands::insert_rendered_block(&mut doc, &mut state, "![a](a.png)");
    for _ in 0..4 {
        run(&mut doc, &mut state, vec![]);
    }
    let tops: Vec<(usize, f32)> = state
        .last_block_rects
        .iter()
        .map(|(i, r)| (*i, r.1))
        .collect();
    run(&mut doc, &mut state, vec![egui::Event::Text("说明".into())]);
    for _ in 0..4 {
        run(&mut doc, &mut state, vec![]);
    }
    let after: Vec<(usize, f32)> = state
        .last_block_rects
        .iter()
        .map(|(i, r)| (*i, r.1))
        .collect();
    let moved: Vec<_> = tops
        .iter()
        .zip(after.iter())
        .filter(|(a, b)| (a.1 - b.1).abs() > 0.5)
        .collect();
    assert!(
        moved.is_empty(),
        "图片下方空段落落字后不应把后续内容顶下去：{moved:?} src={:?}",
        doc.source()
    );
}

/// 引用里的列表项：编辑缓冲只含正文，写回保留引用前缀与列表标记；
/// 对引用文字套用列表命令、切换有序/任务列表都继续留在引用内部。
#[test]
fn quoted_list_edit_format_and_prefix_commands_stay_quoted() {
    let mut doc = Document::new("> 引用文字", None);
    let mut state = EditorState::default();
    state.active = 0;

    apply_prefix(&mut doc, &mut state, "- ");
    assert_eq!(doc.source(), "> - 引用文字");
    match &doc.blocks[0] {
        Block::List { items, .. } => {
            let item = items.first().expect("缺少列表项");
            assert_eq!(item.quote, 1);
            assert_eq!(item.marker, "-");
        }
        other => panic!("应变成引用内无序列表: {other:?}"),
    }
    assert_eq!(block_buffer(&doc.blocks[0]), "引用文字");
    assert_eq!(
        rebuild_source(&doc.blocks[0], &block_buffer(&doc.blocks[0])),
        "> - 引用文字"
    );

    // 引用里的列表项加粗：只改正文，引用和列表标记都不丢。
    state.active = 0;
    state.sel = Some((0, 4));
    wrap(&mut doc, &mut state, "**", "**", true);
    assert_eq!(doc.source(), "> - **引用文字**");
    assert!(matches!(
        &doc.blocks[0],
        Block::List { items, .. } if items.first().is_some_and(|item| item.quote == 1 && item.marker == "-")
    ));

    // 切换成有序列表、任务列表仍在引用里。
    apply_prefix(&mut doc, &mut state, "1. ");
    assert_eq!(doc.source(), "> 1. **引用文字**");
    assert!(matches!(
        &doc.blocks[0],
        Block::List { items, .. } if items.first().is_some_and(|item| item.quote == 1 && item.marker == "1.")
    ));
    apply_prefix(&mut doc, &mut state, "- [ ] ");
    assert_eq!(doc.source(), "> - [ ] **引用文字**");
    assert!(matches!(
        &doc.blocks[0],
        Block::List { items, .. } if items.first().is_some_and(|item| item.quote == 1 && item.checked == Some(false))
    ));

    // 取消引用后保留列表标记；再加引用仍回到引用内列表。
    apply_prefix(&mut doc, &mut state, "> ");
    assert_eq!(doc.source(), "- [ ] **引用文字**");
    assert!(matches!(
        &doc.blocks[0],
        Block::List { items, .. } if items.first().is_some_and(|item| item.quote == 0)
    ));
    apply_prefix(&mut doc, &mut state, "> ");
    assert_eq!(doc.source(), "> - [ ] **引用文字**");
    assert!(matches!(
        &doc.blocks[0],
        Block::List { items, .. } if items.first().is_some_and(|item| item.quote == 1)
    ));

    // 还原成普通段落时引用与列表一起去掉。
    apply_prefix(&mut doc, &mut state, "");
    assert_eq!(doc.source(), "**引用文字**");
}

/// 引用里插入代码组：代码组落在引用内部，每一行（含围栏与代码）都有 `>` 前缀，
/// 编辑代码后写回不会跑出引用。
#[test]
fn quoted_code_group_insert_edit_and_unquote_roundtrip() {
    let mut doc = Document::new("> 引用文字", None);
    let mut state = EditorState::default();
    state.active = 0;
    insert_code_group(&mut doc, &mut state);
    assert_eq!(state.active, 1, "新代码组应成为活动块");
    match &doc.blocks[1] {
        Block::CodeGroup { items, quote, .. } => {
            assert_eq!(*quote, 1);
            assert_eq!(items.len(), 2, "代码组至少保留两个语言标签");
        }
        other => panic!("应在引用内插入代码组: {other:?}"),
    }
    let src = doc.source();
    assert!(
        src.lines().skip(1).all(|l| l.starts_with('>')),
        "引用内代码组每一行都应带 `>` 前缀: {src:?}"
    );
    let group = &doc.blocks[1];
    let (items, quote) = match group {
        Block::CodeGroup { items, quote, .. } => (items.clone(), *quote),
        _ => unreachable!(),
    };
    let rebuilt = EditKind::CodeGroup {
        items,
        tab: 0,
        quote,
    }
    .rebuild("let a = 1;");
    assert!(
        rebuilt.lines().any(|l| l == "> let a = 1;"),
        "代码组正文写回应保留引用前缀: {rebuilt:?}"
    );
    let re = crate::ast::parse(&rebuilt);
    assert!(
        matches!(&re[0], Block::CodeGroup { quote: 1, items, .. } if items[0].code == "let a = 1;"),
        "重建源码应仍是引用内代码组: {rebuilt:?}"
    );

    // 取消引用后整组变成普通代码组。
    state.active = 1;
    apply_prefix(&mut doc, &mut state, "> ");
    assert!(
        matches!(&doc.blocks[1], Block::CodeGroup { quote: 0, .. }),
        "取消引用应去掉每行 `>`: {}",
        doc.source()
    );
}

/// 引用里的列表项回车续写：新项继承引用层级与列表标记，而不是跑出引用。
#[test]
fn quoted_list_enter_inherits_quote_prefix() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let ctx = egui::Context::default();
    let mut doc = Document::new("> - 第一项", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.focus_req = Some(0);
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![],
    );
    state.last_cursor = "第一项".chars().count();
    run_editor_frame(
        &ctx,
        &mut doc,
        &mut state,
        &theme,
        &mut images,
        &mut actions,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    assert_eq!(
        doc.blocks.len(),
        1,
        "回车应在同一引用列表块内新增一项: {:?}",
        doc.source()
    );
    assert!(
        matches!(&doc.blocks[0], Block::List { items, .. } if items.len() == 2
            && items[1].quote == 1 && items[1].marker == "-"),
        "新项应仍在引用里: {}",
        doc.source()
    );
}

/// 引用文字支持全部行内格式：加粗、斜体、下划线、删除线、高亮、
/// 字体颜色、上标、下标与行内代码；引用前缀与引用节点类型都不受影响。
#[test]
fn quote_supports_all_inline_formats() {
    let cases: Vec<(&str, &str)> = vec![
        ("**", "**"),
        ("<em>", "</em>"),
        ("~~", "~~"),
        ("==", "=="),
        ("<sup>", "</sup>"),
        ("<sub>", "</sub>"),
        ("`", "`"),
        ("<span style=\"color:#f43f5e\">", "</span>"),
        ("<span style=\"background:#fde68a\">", "</span>"),
    ];
    for (open, close) in cases {
        let mut doc = Document::new("> 引用文字", None);
        let mut state = EditorState::default();
        state.active = 0;
        state.sel = Some((0, 4));
        wrap(&mut doc, &mut state, open, close, true);
        assert_eq!(
            doc.source(),
            format!("> {open}引用文字{close}"),
            "引用文字应能套用 {open}"
        );
        assert!(
            matches!(doc.blocks[0], Block::Quote { .. }),
            "套用 {open} 后仍应保持引用块: {}",
            doc.source()
        );
    }
}

/// 引用块内拖选（走跨块选区路径 cross_sel）后加粗：应按所见文字包裹 `**`，
/// 引用前缀 `> ` 与其余文字保持不变。
#[test]
fn quote_bold_via_cross_sel_wraps_selected_text() {
    let mut doc = Document::new("> 这是一段引用文字", None);
    let mut state = EditorState::default();
    state.active = 0;
    state.cross_sel = Some((0, 0, 0, 2));
    wrap(&mut doc, &mut state, "**", "**", true);
    assert_eq!(doc.source(), "> **这是**一段引用文字");
}
