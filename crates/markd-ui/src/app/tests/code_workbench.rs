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
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == name => {
            Some(t.pos + t.galley.rect.center().to_vec2())
        }
        _ => None,
    })
}

#[test]
fn code_workbench_bar_lang_search_and_line_numbers() {
    let _guard = CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _cfg = ConfigGuard::new();
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.config.code_show_toolbar = true;
    app.config.code_show_line_numbers = false;
    app.config.code_recent_langs = vec!["python".into(), "javascript".into(), "rust".into()];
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
    // 新功能栏：语言名、行数/字符 meta、行号/复制/删除/折叠按钮都在。
    assert!(text_pos(&shapes, "Rust").is_some(), "应显示语言按钮 Rust");
    assert!(text_pos(&shapes, "行号").is_some(), "应显示行号按钮");
    assert!(text_pos(&shapes, "复制").is_some(), "应显示复制按钮");
    assert!(text_pos(&shapes, "删除").is_some(), "应显示删除按钮");
    assert!(text_pos(&shapes, "折叠").is_some(), "应显示折叠按钮");
    let has_meta = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => {
            t.galley.text().contains("3 行") && t.galley.text().contains("字符")
        }
        _ => false,
    });
    assert!(has_meta, "应显示「N 行 · M 字符」meta");

    // 1) 点语言按钮打开搜索浮层：最近使用置顶 + 全部语言。
    let lang_btn = text_pos(&shapes, "Rust").unwrap();
    click_point(&ctx, &mut app, &mut frame, lang_btn);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        text_pos(&shapes, "最近使用").is_some(),
        "语言浮层应显示最近使用"
    );
    assert!(
        text_pos(&shapes, "全部语言").is_some(),
        "语言浮层应显示全部语言"
    );
    assert!(
        text_pos(&shapes, "JavaScript").is_some(),
        "最近使用应置顶默认语言"
    );

    // 2) 在搜索框输入 py 模糊搜索，点 Python 行切换语言。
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

    // 3) 点「行号」打开行号栏，配置持久化；左侧 gutter 画出 1..4 行号。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let ln = text_pos(&shapes, "行号").unwrap();
    click_point(&ctx, &mut app, &mut frame, ln);
    assert!(app.config.code_show_line_numbers, "点行号应打开行号显示");
    let saved: Config =
        serde_json::from_str(&std::fs::read_to_string(Config::dir().join("config.json")).unwrap())
            .unwrap();
    assert!(saved.code_show_line_numbers, "行号偏好应持久化");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for n in ["1", "2", "3"] {
        assert!(text_pos(&shapes, n).is_some(), "应画出第 {n} 行行号");
    }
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
