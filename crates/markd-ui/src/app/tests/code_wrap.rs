use super::harness::*;
use super::*;
use std::sync::Mutex;

/// 「自动换行」点击会写 `~/.markd/config.json`；测试期间备份并在结束时恢复，
/// 并用互斥锁串行化本文件里会改配置的用例，避免互相覆盖。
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

fn clear_wrap_trace() {
    let tid = std::thread::current().id();
    if let Ok(mut t) = crate::render::WRAP_TRACE.lock() {
        t.retain(|e| e.3 != tid);
    }
}

fn take_wrap_trace() -> Vec<(egui::Rect, bool, bool)> {
    let tid = std::thread::current().id();
    let mut t = crate::render::WRAP_TRACE.lock().unwrap();
    let out = t
        .iter()
        .filter(|e| e.3 == tid)
        .map(|e| (e.0, e.1, e.2))
        .collect();
    t.retain(|e| e.3 != tid);
    out
}

fn click_at(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
    run_real_frame_stable_ext(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
    run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(p, true)]);
    run_real_frame_stable_ext(ctx, app, frame, vec![pointer_button(p, false)]);
    for _ in 0..2 {
        run_real_frame_stable_ext(ctx, app, frame, vec![]);
    }
}

fn long_code_line(marker_len: usize) -> String {
    format!("let LONG_LINE_MARKER = \"{}\";", "x".repeat(marker_len))
}

fn code_doc(marker_len: usize) -> String {
    format!("顶部段落\n\n```rust\n{}\n```", long_code_line(marker_len))
}

struct CodeShape {
    pos: egui::Pos2,
    galley: std::sync::Arc<egui::Galley>,
}

fn code_shape(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<CodeShape> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) && t.pos.y > EDITOR_TOP => {
                Some(CodeShape {
                    pos: t.pos,
                    galley: t.galley.clone(),
                })
            }
            _ => None,
        })
        .next_back()
}

fn text_rows(galley: &egui::Galley) -> usize {
    galley
        .rows
        .iter()
        .filter(|r| r.char_count_excluding_newline().0 > 0)
        .count()
}

fn wheel_event(pos: egui::Pos2, delta: egui::Vec2) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Default::default(),
        },
    ]
}

/// 真实点击渲染态与编辑态功能栏上的换行按钮：切换 `config.code_wrap`、
/// 同步 `editor.code_wrap`，并把新偏好写入配置文件。
#[test]
fn wrap_button_toggles_config_and_persists_from_render_and_edit_modes() {
    let _lock = CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _guard = ConfigGuard::new();
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(&code_doc(40), None);
    app.home = false;
    app.config.code_wrap = false;
    app.editor.code_wrap = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    // 1) 渲染态（活动块是上方段落，代码块只读展示）：点换行按钮打开。
    clear_wrap_trace();
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let trace = take_wrap_trace();
    assert_eq!(trace.len(), 1, "渲染态代码块应画出一个换行按钮");
    let (rect, active, _) = trace[0];
    assert!(!active);
    click_at(&ctx, &mut app, &mut frame, rect.center());
    assert!(app.config.code_wrap, "渲染态点击应打开自动换行");
    assert!(app.editor.code_wrap, "编辑器状态应同步为开启");
    let saved: Config = serde_json::from_str(
        &std::fs::read_to_string(Config::dir().join("config.json")).expect("应写入 config.json"),
    )
    .expect("config.json 应可解析");
    assert!(saved.code_wrap, "新偏好应持久化到 config.json");

    // 激活态的按钮记录应反映 true；再点一次关闭。
    clear_wrap_trace();
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let trace = take_wrap_trace();
    assert_eq!(trace.len(), 1);
    let (rect, active, _) = trace[0];
    assert!(active, "打开后换行按钮应为激活态");
    click_at(&ctx, &mut app, &mut frame, rect.center());
    assert!(!app.config.code_wrap, "再点一次应关闭自动换行");
    let saved: Config = serde_json::from_str(
        &std::fs::read_to_string(Config::dir().join("config.json")).expect("应写入 config.json"),
    )
    .expect("config.json 应可解析");
    assert!(!saved.code_wrap);

    // 2) 编辑态（点进代码块，active = 1）：功能栏同样有换行按钮并能切换。
    app.editor.active = 1;
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    clear_wrap_trace();
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let trace = take_wrap_trace();
    assert_eq!(trace.len(), 1, "编辑态代码块功能栏应画出一个换行按钮");
    let (rect, active, _) = trace[0];
    assert!(!active);
    click_at(&ctx, &mut app, &mut frame, rect.center());
    assert!(app.config.code_wrap, "编辑态点击应打开自动换行");
    assert!(app.editor.code_wrap, "编辑态点击后 editor.code_wrap 应同步");
    let saved: Config = serde_json::from_str(
        &std::fs::read_to_string(Config::dir().join("config.json")).expect("应写入 config.json"),
    )
    .expect("config.json 应可解析");
    assert!(saved.code_wrap, "编辑态切换同样要持久化");
}

/// 渲染态代码块：关闭换行时长行保持单行且可横向滚动；开启后折行、横向滚轮不再移动正文。
#[test]
fn rendered_long_code_scrolls_horizontally_only_when_wrap_off() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(&code_doc(220), None);
    app.home = false;
    app.editor.active = 0;
    app.config.code_wrap = false;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let plain = code_shape(&shapes, "LONG_LINE_MARKER").expect("渲染态应画出代码正文");
    assert_eq!(text_rows(&plain.galley), 1, "关闭换行时长行必须保持单行");
    assert!(
        plain.galley.rect.width() > 1000.0,
        "长行 galley 应保持完整行宽，实际 {}",
        plain.galley.rect.width()
    );

    // 指针移到代码上滚滚轮（横向）：内容应向左滚动。
    let p = plain.pos + egui::vec2(100.0, 10.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        wheel_event(p, egui::vec2(-160.0, 0.0)),
    );
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let scrolled = code_shape(&shapes, "LONG_LINE_MARKER").expect("滚动后仍应画出代码正文");
    assert!(
        scrolled.pos.x < plain.pos.x - 20.0,
        "关闭换行时横向滚动应让长行左移：滚动前 x={}，滚动后 x={}",
        plain.pos.x,
        scrolled.pos.x
    );

    // 打开换行：长行折行，横向滚轮不再让正文左右移动。
    app.config.code_wrap = true;
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let wrapped = code_shape(&shapes, "LONG_LINE_MARKER").expect("换行后仍应画出代码正文");
    assert!(
        text_rows(&wrapped.galley) > 1,
        "开启换行后长行应折成多行（实际 {} 行）",
        text_rows(&wrapped.galley)
    );
    let p = wrapped.pos + egui::vec2(100.0, 10.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        wheel_event(p, egui::vec2(-160.0, 0.0)),
    );
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let after = code_shape(&shapes, "LONG_LINE_MARKER").expect("仍应画出代码正文");
    assert!(
        (after.pos.x - wrapped.pos.x).abs() < 1.0,
        "开启换行后不应再有横向滚动：前 x={}，后 x={}",
        wrapped.pos.x,
        after.pos.x
    );
}

/// 编辑态代码块：关闭换行时编辑框撑出内容宽度并可横向滚动；开启后折行且不横滚。
#[test]
fn editing_long_code_scrolls_horizontally_only_when_wrap_off() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(&code_doc(220), None);
    app.home = false;
    app.editor.active = 1;
    app.config.code_wrap = false;
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let plain = code_shape(&shapes, "LONG_LINE_MARKER").expect("编辑态应画出代码正文");
    assert_eq!(
        text_rows(&plain.galley),
        1,
        "关闭换行时编辑态长行必须保持单行"
    );
    assert!(
        plain.galley.rect.width() > 1000.0,
        "编辑态长行 galley 应保持完整行宽，实际 {}",
        plain.galley.rect.width()
    );

    let p = plain.pos + egui::vec2(100.0, 10.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        wheel_event(p, egui::vec2(-160.0, 0.0)),
    );
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let scrolled = code_shape(&shapes, "LONG_LINE_MARKER").expect("编辑态滚动后仍应画出代码正文");
    assert!(
        scrolled.pos.x < plain.pos.x - 20.0,
        "编辑态关闭换行时横向滚动应让长行左移：滚动前 x={}，滚动后 x={}",
        plain.pos.x,
        scrolled.pos.x
    );

    app.config.code_wrap = true;
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let wrapped = code_shape(&shapes, "LONG_LINE_MARKER").expect("编辑态换行后仍应画出代码正文");
    assert!(
        text_rows(&wrapped.galley) > 1,
        "编辑态开启换行后长行应折成多行（实际 {} 行）",
        text_rows(&wrapped.galley)
    );
    let p = wrapped.pos + egui::vec2(100.0, 10.0);
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        wheel_event(p, egui::vec2(-160.0, 0.0)),
    );
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let after = code_shape(&shapes, "LONG_LINE_MARKER").expect("仍应画出代码正文");
    assert!(
        (after.pos.x - wrapped.pos.x).abs() < 1.0,
        "编辑态开启换行后不应再有横向滚动：前 x={}，后 x={}",
        wrapped.pos.x,
        after.pos.x
    );
}
