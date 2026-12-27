use super::harness::*;
use super::*;
use std::sync::Mutex;

static CONFIG_LOCK: Mutex<()> = Mutex::new(());

struct ConfigGuard {
    path: PathBuf,
    original: Option<Vec<u8>>,
}

impl ConfigGuard {
    fn new() -> Self {
        let path = Config::dir().join("config.json");
        let original = std::fs::read(&path).ok();
        Self { path, original }
    }
}

impl Drop for ConfigGuard {
    fn drop(&mut self) {
        match &self.original {
            Some(bytes) => {
                if let Some(dir) = self.path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let _ = std::fs::write(&self.path, bytes);
            }
            None => {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }
}

fn click_point(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
    run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
    run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(p, true)]);
    run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(p, false)]);
    for _ in 0..2 {
        run_real_frame_stable_ext(ctx, app, frame, vec![]);
    }
}

fn text_pos(shapes: &[egui::epaint::ClippedShape], name: &str) -> Option<egui::Pos2> {
    // 非 macOS 平台标题栏里有一排应用内菜单（含「段落」），必须限定在编辑区以下，
    // 否则会先命中菜单按钮而不是正文段落（macOS 用系统原生菜单，窗口内没有这排按钮）。
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == name && t.pos.y > EDITOR_TOP => {
            Some(t.pos + t.galley.rect.center().to_vec2())
        }
        _ => None,
    })
}

#[test]
fn code_workbench_corner_lang_button_reveals_and_searches() {
    let _trace = super::harness::TRACE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _guard = CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _cfg = ConfigGuard::new();
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.config.code_show_toolbar = true;
    app.config.code_show_line_numbers = false;
    app.config.code_recent_langs = vec!["python".into(), "javascript".into(), "rust".into()];
    app.doc = Document::new(
        "段落\n\n```rust\nfn main() {\n    println!(\"hi\");\n    println!(\"bye\");\n}\n```",
        None,
    );
    app.home = false;
    app.editor.active = 0;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 独立代码块不再有常驻顶部功能栏：4 个操作按钮收进第一行右上角悬浮盒，默认隐藏；
    // 语言按钮在盒子右下角，也默认隐藏。
    assert!(
        text_pos(&shapes, "复制").is_none(),
        "悬浮操作盒默认不应显示"
    );
    assert!(
        text_pos(&shapes, "删除").is_none(),
        "悬浮操作盒默认不应显示"
    );
    assert!(
        text_pos(&shapes, "折叠").is_none(),
        "悬浮操作盒默认不应显示"
    );
    assert!(text_pos(&shapes, "Rust").is_none(), "语言按钮默认不应显示");
    let me = std::thread::current().id();
    // 操作盒与语言按钮的矩形（隐藏时也由测试钩子记录）用来模拟鼠标移动。
    crate::render::CODE_ACT_TRACE.lock().unwrap().clear();
    crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let act_box = crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == me)
        .map(|e| e.0)
        .expect("代码块应记录右上角悬浮操作盒矩形");
    let lang_btn = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.0)
        .expect("代码块应记录右下角语言按钮矩形");

    // 鼠标移到代码盒子右上角：操作盒整体浮现，多行代码时右下角语言按钮仍保持隐藏。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(act_box.center())],
    );
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        if text_pos(&shapes, "复制").is_some() {
            break;
        }
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        text_pos(&shapes, "复制").is_some()
            && text_pos(&shapes, "删除").is_some()
            && text_pos(&shapes, "折叠").is_some(),
        "鼠标移到代码盒子右上角应浮现复制/删除/折叠按钮"
    );
    assert!(
        text_pos(&shapes, "Rust").is_none(),
        "多行代码右上角只应浮现操作盒，不应同时显示右下角语言按钮"
    );

    // 鼠标只停在代码正文里（不是右下角、也没有点击进入编辑）时，按钮保持隐藏。
    let body_point = lang_btn.center() + egui::vec2(-240.0, -4.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(body_point)],
    );
    for _ in 0..2 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        assert!(
            text_pos(&shapes, "Rust").is_none(),
            "鼠标在代码正文里时不应出现语言按钮"
        );
    }

    // 1) 无需点击：鼠标移到盒子右下角热区就自动浮现语言按钮。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(lang_btn.center())],
    );
    for _ in 0..3 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        if text_pos(&shapes, "Rust").is_some() {
            break;
        }
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        text_pos(&shapes, "Rust").is_some(),
        "鼠标移到盒子右下角无需点击就应显示语言按钮"
    );

    // 2) 点语言按钮打开搜索浮层：最近使用置顶 + 全部语言。
    click_point(
        &ctx,
        &mut app,
        &mut frame,
        text_pos(&shapes, "Rust").unwrap(),
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        text_pos(&shapes, "最近使用").is_some(),
        "语言浮层应显示最近使用"
    );
    assert!(
        text_pos(&shapes, "全部语言").is_some(),
        "语言浮层应显示全部语言"
    );
    let recent_hd = text_pos(&shapes, "最近使用").expect("最近使用标题");
    let hot_hd = text_pos(&shapes, "全球热门语言").expect("语言浮层应显示全球热门语言");
    let all_hd = text_pos(&shapes, "全部语言").expect("全部语言标题");
    assert!(
        recent_hd.y < hot_hd.y && hot_hd.y < all_hd.y,
        "三组顺序应为 最近使用 → 全球热门语言 → 全部语言：{:?} / {:?} / {:?}",
        recent_hd,
        hot_hd,
        all_hd
    );
    assert!(
        text_pos(&shapes, "3 / 4").is_some(),
        "最近使用固定展示最近 4 个，计数应为 3 / 4"
    );
    assert!(
        text_pos(&shapes, "Top 16").is_some(),
        "全球热门语言应展示 TIOBE 前 16"
    );
    assert!(
        text_pos(&shapes, "Visual Basic").is_some(),
        "热门语言应包含 TIOBE 第 11 名 Visual Basic"
    );
    assert!(
        text_pos(&shapes, "Scratch").is_some(),
        "热门语言应包含 TIOBE 第 12 名 Scratch"
    );
    assert!(
        text_pos(&shapes, "JavaScript").is_some(),
        "最近使用应置顶默认语言"
    );
    assert!(
        text_pos(&shapes, "Plain Text").is_some(),
        "语言列表应使用英文 Plain Text 显示名"
    );
    assert!(
        !shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains("纯文本"),
            _ => false,
        }),
        "语言选择浮层不应出现中文语言名"
    );

    // 3) 在搜索框输入 py 模糊搜索，点 Python 行切换语言。
    let hint = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("搜索语言") => {
                Some(t.pos + egui::vec2(3.0, 3.0))
            }
            _ => None,
        })
        .expect("浮层里应有搜索框");
    click_point(&ctx, &mut app, &mut frame, hint);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("py".into())],
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        text_pos(&shapes, "搜索结果").is_some(),
        "输入后应显示搜索结果"
    );
    let py = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "Python" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("输入 py 应命中 Python");
    click_point(&ctx, &mut app, &mut frame, py);
    assert!(
        matches!(app.doc.blocks.get(2), Some(crate::ast::Block::Code { lang, .. }) if lang == "python"),
        "选 Python 后围栏语言应改为 python：{}",
        app.doc.source()
    );
    assert_eq!(
        app.config.code_recent_langs.first().map(|s| s.as_str()),
        Some("python")
    );
    assert!(app.config.code_recent_langs.len() <= 5);
}

#[test]
fn code_workbench_toolbar_hides_to_mini_cluster() {
    let _guard = CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _cfg = ConfigGuard::new();
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.config.code_show_toolbar = false;
    app.doc = Document::new("段落\n\n```rust\nfn main() {}\n```", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        text_pos(&shapes, "行号").is_none(),
        "功能栏关闭后不应画完整功能栏"
    );
    assert!(
        text_pos(&shapes, "Rust · 1 行").is_some(),
        "应收起成最小控制簇"
    );
    assert!(
        text_pos(&shapes, "折叠").is_some(),
        "最小控制簇保留折叠按钮"
    );
}

/// 一至三行代码时右上角操作盒与语言按钮并排同一行；写到第四行后语言按钮才
/// 平滑转移到右下角，而操作盒保持贴齐内层右上边框不动。
#[test]
fn code_three_lines_share_row_then_fourth_moves_lang_down() {
    let _trace = super::harness::TRACE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _guard = CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _cfg = ConfigGuard::new();
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.config.code_show_toolbar = true;
    app.config.code_show_line_numbers = false;
    app.doc = Document::new("段落\n\n```rust\nfn main() {}\n```", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 等单行 → 并排的 0.26s 位移动画走完。
    for _ in 0..20 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let me = std::thread::current().id();
    crate::render::CODE_ACT_TRACE.lock().unwrap().clear();
    crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let act_box = crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == me)
        .map(|e| e.0)
        .expect("代码块应记录悬浮操作盒矩形");
    let lang_row = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.0)
        .expect("代码块应记录语言按钮矩形");
    assert!(
        (lang_row.center().y - act_box.center().y).abs() <= 4.0,
        "单行代码时语言按钮应与操作盒同一行：lang={lang_row:?} act={act_box:?}"
    );
    assert!(
        lang_row.right() < act_box.left(),
        "单行代码时语言按钮应在操作盒左侧：lang={lang_row:?} act={act_box:?}"
    );

    // 鼠标进入右上角热区：两者一起浮现，单行代码能同时看到操作按钮和语言名。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(act_box.center())],
    );
    let mut shapes = Vec::new();
    for _ in 0..4 {
        shapes = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]).0;
    }
    assert!(
        text_pos(&shapes, "Rust").is_some(),
        "单行代码右上角热区应同时显示语言按钮"
    );

    // 写到三行：仍然保持操作盒 + 语言按钮同一行。
    app.doc
        .edit_block(2, "```rust\nfn main() {\n    work();\n}\n```");
    for _ in 0..24 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    crate::render::CODE_ACT_TRACE.lock().unwrap().clear();
    crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let act_three = crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == me)
        .map(|e| e.0)
        .expect("三行代码块应继续记录操作盒矩形");
    let lang_three = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.0)
        .expect("三行代码块应继续记录同排语言按钮矩形");
    assert!(
        (lang_three.center().y - act_three.center().y).abs() <= 4.0,
        "三行代码时语言按钮仍应与操作盒同一行：lang={lang_three:?} act={act_three:?}"
    );
    assert!(
        lang_three.right() < act_three.left(),
        "三行代码时语言按钮仍应在操作盒左侧：lang={lang_three:?} act={act_three:?}"
    );

    // 写到第四行（超过三行）：语言按钮才平滑转移到右下角；操作盒仍留在右上角。
    app.doc
        .edit_block(2, "```rust\nfn main() {\n    work();\n    more();\n}\n```");
    for _ in 0..24 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    crate::render::CODE_ACT_TRACE.lock().unwrap().clear();
    crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let act_after = crate::render::CODE_ACT_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == me)
        .map(|e| e.0)
        .expect("代码块应继续记录操作盒矩形");
    let lang_after = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.0)
        .expect("代码块应记录右下角语言按钮矩形");
    assert!(
        lang_after.center().y > lang_three.center().y + 8.0,
        "写第四行后语言按钮应下移：before={lang_three:?} after={lang_after:?}"
    );
    assert!(
        (act_after.top() - act_box.top()).abs() <= 1.0
            && (act_after.right() - act_box.right()).abs() <= 1.0,
        "写第四行后操作盒应保持右上角不动：before={act_box:?} after={act_after:?}"
    );
}

/// 代码块折叠后，鼠标停在右下角热区也不能再出现「选择语言」按钮；
/// 只有代码块处于展开状态时才允许浮现。
#[test]
fn folded_code_block_hides_corner_lang_button() {
    let _trace = super::harness::TRACE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _guard = CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _cfg = ConfigGuard::new();
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.config.code_show_toolbar = true;
    app.config.code_show_line_numbers = false;
    app.doc = Document::new(
        "段落\n\n```rust\nfn main() {\n    println!(\"hi\");\n}\n```",
        None,
    );
    app.home = false;
    // 让折叠的代码块成为活动块，覆盖编辑态 / 渲染态两条悬浮层路径。
    app.editor.active = 2;
    app.editor.folded.insert(2);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let me = std::thread::current().id();
    crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let lang_btn = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.0)
        .expect("代码块应记录语言按钮矩形");
    // 鼠标直接停在折角右下角：多等几帧（覆盖 0.16s 淡入动画）仍不应出现语言按钮。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(lang_btn.center())],
    );
    for _ in 0..5 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        assert!(
            text_pos(&shapes, "Rust").is_none(),
            "代码块折叠时右下角不应显示语言选择按钮：{:?}",
            shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
    }

    // 展开后同一个右下角热区应恢复语言按钮。
    app.editor.folded.remove(&2);
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    crate::render::CODE_LANG_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let lang_btn = crate::render::CODE_LANG_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.3 == me)
        .map(|e| e.0)
        .expect("展开后代码块应记录语言按钮矩形");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(lang_btn.center())],
    );
    let mut shown = false;
    for _ in 0..5 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        if text_pos(&shapes, "Rust").is_some() {
            shown = true;
            break;
        }
    }
    assert!(shown, "代码块展开后鼠标移到右下角应恢复显示语言按钮");
}

/// 打开的代码块：点击代码编辑区域任意位置后，右下角语言按钮应保持显示；
/// 点击块外退出编辑后恢复隐藏（即使指针不在右下角热区）。
#[test]
fn open_code_block_click_anywhere_reveals_lang_button() {
    let _guard = CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _cfg = ConfigGuard::new();
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.config.code_show_toolbar = true;
    app.config.code_show_line_numbers = false;
    app.doc = Document::new(
        "段落\n\n```rust\nfn main() {\n    println!(\"hi\");\n}\n```",
        None,
    );
    app.home = false;
    app.editor.active = 0;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        text_pos(&shapes, "Rust").is_none(),
        "未点击进入代码块时语言按钮应保持隐藏"
    );
    let code_pt = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("fn main") => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到渲染态代码正文");
    // 点击代码编辑区域任意位置（不是右下角热区）：按钮应显示并保持。
    click_point(&ctx, &mut app, &mut frame, code_pt);
    let mut shown = false;
    for _ in 0..5 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        if text_pos(&shapes, "Rust").is_some() {
            shown = true;
            break;
        }
    }
    assert!(shown, "点击代码块编辑区域任意位置后应显示右下角语言按钮");
    // 点击块外段落文字：退出代码块编辑，语言按钮隐藏。
    let (edit_shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let para_pt = edit_shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "段落" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应找到块外段落文字");
    // 点段落文字偏左的位置：远离代码块右上角操作盒 / 右下角语言按钮的悬停热区，
    // 避免跨平台字体宽度差异把点击点落进热区而误判为「按钮未隐藏」。
    click_point(
        &ctx,
        &mut app,
        &mut frame,
        egui::pos2(para_pt.x - 12.0, para_pt.y),
    );
    assert_eq!(
        app.editor.active, 0,
        "点击块外段落后应退出代码块编辑态（para_pt={para_pt:?}）"
    );
    for _ in 0..4 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        assert!(
            text_pos(&shapes, "Rust").is_none(),
            "点击代码块外部后语言按钮应隐藏（para_pt={para_pt:?}）"
        );
    }
}

/// 渲染态点敏感信息胶囊：只临时展开原文，不把代码块切进编辑态；再点收起。
#[test]
fn sensitive_code_click_mask_reveals_without_entering_edit() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let token = "sk-abcdefghijklmnop1234";
    let code = format!("const API_KEY: &str = \"{token}\";");
    app.doc = Document::new(&format!("普通段落\n\n```rust\n{code}\n```"), None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let text_shape = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(token) => Some(t.clone()),
            _ => None,
        })
        .expect("渲染态代码块应画出原文（遮蔽只是覆盖层）");
    let byte_idx = text_shape.galley.text().find(token).unwrap();
    let char_idx = text_shape.galley.text()[..byte_idx].chars().count();
    let r0 = text_shape
        .galley
        .pos_from_cursor(egui::text::CCursor::new(char_idx));
    let r1 = text_shape
        .galley
        .pos_from_cursor(egui::text::CCursor::new(char_idx + token.chars().count()));
    let p = text_shape.pos + egui::vec2((r0.left() + r1.left()) * 0.5, r0.center().y);
    let code_start = code.find(token).unwrap();
    let key = (2usize, 0usize, code_start, code_start + token.len());

    click_point(&ctx, &mut app, &mut frame, p);
    assert_eq!(app.editor.active, 0, "点遮蔽胶囊不应把代码块切成活动编辑块");
    let now = ctx.input(|i| i.time);
    assert!(
        crate::render::mask_view::is_pinned(&ctx, key, now),
        "第一次点击应临时展开该遮蔽区"
    );
    click_point(&ctx, &mut app, &mut frame, p);
    let now = ctx.input(|i| i.time);
    assert!(
        !crate::render::mask_view::is_pinned(&ctx, key, now),
        "再次点击应取消固定展开"
    );
    assert_eq!(app.editor.active, 0);

    // 点同一行非遮蔽位置仍按原逻辑进入代码块编辑。
    let r_before = text_shape
        .galley
        .pos_from_cursor(egui::text::CCursor::new(0));
    let p_code = text_shape.pos + r_before.center().to_vec2() + egui::vec2(20.0, 0.0);
    click_point(&ctx, &mut app, &mut frame, p_code);
    assert_eq!(app.editor.active, 2, "点非遮蔽代码文字应正常进入编辑");
}
