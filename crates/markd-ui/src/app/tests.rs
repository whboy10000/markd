//! 应用层单元测试。

use super::*;

/// 标题栏 + 工具条占据窗口顶部；正文从这条线以下开始。
const TOP_BARS_HEIGHT: f32 = TITLEBAR_HEIGHT + TOOLBAR_HEIGHT;
const EDITOR_TOP: f32 = TOP_BARS_HEIGHT + 5.0;
/// 下半区盒子按钮的起始位置，用来把功能区选项卡文字排除在工具按钮之外。
const TOOLBOX_AREA_TOP: f32 = TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT + 3.0;

/// 拖动缩放：只给目标图片写入 `{width=N}`，其余图片属性不动；
/// 混着正文的段落不处理（重建会把文字弄丢）。
#[test]
fn resize_image_source_rewrites_width_attr() {
    let doc = Document::new("![a](imgs/a.png)\n![b](imgs/b.png){width=120}", None);
    let src = resize_image_source(&doc, 0, 1, 300).expect("纯图片段落应可重建");
    assert_eq!(src, "![a](imgs/a.png)\n![b](imgs/b.png){width=300}");
    assert!(
        resize_image_source(&doc, 0, 9, 300).is_none(),
        "序号越界不处理"
    );
    let mixed = Document::new("文字 ![a](a.png)", None);
    assert!(
        resize_image_source(&mixed, 0, 0, 300).is_none(),
        "混着正文的段落不应重建源码"
    );
}

/// 图片模式测试用的临时文档 + 一张「图片」（内容无所谓，插图只复制字节）。
fn temp_image_doc(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("markd-mode-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let doc = dir.join("note.md");
    let src = dir.join("pic.png");
    std::fs::write(&doc, "").unwrap();
    std::fs::write(&src, b"fake-png").unwrap();
    (doc, src)
}

/// 「本地模式」：文档写资源目录里的相对路径，不启动任何后台上传。
#[test]
fn local_image_mode_never_uploads() {
    let ctx = egui::Context::default();
    let (doc_path, src) = temp_image_doc("local");
    let mut app = test_app();
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.doc = Document::new("", Some(doc_path.clone()));

    app.insert_image_path_with_mode(&src, &ctx, crate::workspace::ImageInsertMode::Local);

    assert!(
        app.doc.source().contains("imgs/pic.png"),
        "{}",
        app.doc.source()
    );
    assert!(doc_path.parent().unwrap().join("imgs/pic.png").is_file());
    assert!(app.image_uploads.is_empty(), "本地模式不该起上传线程");
    let _ = std::fs::remove_dir_all(doc_path.parent().unwrap());
}

/// 新配置默认「两者共存」但还没选平台：图片照样写本地链接，并提示去选平台。
#[test]
fn both_mode_without_platform_keeps_local_link_and_notifies() {
    let ctx = egui::Context::default();
    let (doc_path, src) = temp_image_doc("no-platform");
    let mut app = test_app();
    assert_eq!(
        app.config.effective_image_mode(),
        crate::workspace::ImageInsertMode::Both
    );
    app.config.image_host = crate::image_host::ImageHostKind::Disabled;
    app.doc = Document::new("", Some(doc_path.clone()));

    app.insert_image_path_with_mode(&src, &ctx, app.config.effective_image_mode());

    assert!(
        app.doc.source().contains("imgs/pic.png"),
        "{}",
        app.doc.source()
    );
    assert!(app.image_uploads.is_empty());
    assert!(
        app.status.contains("图床平台"),
        "状态栏应提示选平台：{}",
        app.status
    );
    let _ = std::fs::remove_dir_all(doc_path.parent().unwrap());
}

/// 「两者共存」默认会尝试上传；配置不完整时保留本地链接，不启动线程。
#[test]
fn both_mode_attempts_upload_and_falls_back_when_config_incomplete() {
    let ctx = egui::Context::default();
    let (doc_path, src) = temp_image_doc("both-incomplete");
    let mut app = test_app();
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Both;
    app.config.image_host = crate::image_host::ImageHostKind::Gitee;
    app.doc = Document::new("", Some(doc_path.clone()));

    app.insert_image_path_with_mode(&src, &ctx, app.config.effective_image_mode());

    assert!(app.doc.source().contains("imgs/pic.png"));
    assert!(app.status.contains("图床配置不完整"), "{}", app.status);
    assert!(app.image_uploads.is_empty());
    let _ = std::fs::remove_dir_all(doc_path.parent().unwrap());
}

/// 右键图片：本地相对路径（含 %20）要解析到真实文件；缺文件要挡住上传。
#[test]
fn image_upload_source_resolves_local_path() {
    let (doc_path, _) = temp_image_doc("ctx-local");
    let dir = doc_path.parent().unwrap();
    let pics = dir.join("pics");
    std::fs::create_dir_all(&pics).unwrap();
    let file = pics.join("my photo.png");
    std::fs::write(&file, b"png").unwrap();

    let mut app = test_app();
    app.doc = Document::new("![p](pics/my%20photo.png)", Some(doc_path.clone()));
    match app.image_upload_source("pics/my%20photo.png").unwrap() {
        super::files::ImageUploadSource::Local { path, name } => {
            assert_eq!(path, file, "百分号编码要还原成真实文件名");
            assert_eq!(name, "my photo.png");
        }
        super::files::ImageUploadSource::Remote { .. } => {
            panic!("本地相对路径不该当成云端图片")
        }
    }
    assert!(
        app.image_upload_source("pics/missing.png").is_err(),
        "文件不存在时不应起上传线程"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// 右键云端图片：从 URL 取文件名，忽略查询串与片段。
#[test]
fn image_upload_source_takes_remote_name_without_query() {
    let app = test_app();
    match app
        .image_upload_source("https://cdn.example.com/a/my%20pic.PNG?sign=abc#frag")
        .unwrap()
    {
        super::files::ImageUploadSource::Remote { name } => assert_eq!(name, "my pic.PNG"),
        super::files::ImageUploadSource::Local { .. } => panic!("http 地址应识别为云端图片"),
    }
}

/// 没选图床时右键上传只提示，文档链接保持原样，也不起线程。
#[test]
fn reupload_image_without_platform_keeps_original_link() {
    let ctx = egui::Context::default();
    let (doc_path, _) = temp_image_doc("ctx-no-platform");
    let dir = doc_path.parent().unwrap();
    std::fs::create_dir_all(dir.join("imgs")).unwrap();
    std::fs::write(dir.join("imgs/pic.png"), b"png").unwrap();

    let mut app = test_app();
    app.config.image_host = crate::image_host::ImageHostKind::Disabled;
    app.doc = Document::new("![a](imgs/pic.png)", Some(doc_path.clone()));
    app.reupload_image("imgs/pic.png", &ctx);

    assert!(app.image_uploads.is_empty());
    assert!(app.status.contains("图床平台"), "{}", app.status);
    assert!(app.doc.source().contains("imgs/pic.png"));
    let _ = std::fs::remove_dir_all(dir);
}

/// 云端图片「上传覆盖」完成后，旧云端链接要换成新链接。
#[test]
fn upload_result_replaces_remote_url_after_overwrite() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let old = "https://cdn.example.com/old/a.png";
    let new = "https://cdn.example.com/new/b.png";
    app.doc = Document::new(&format!("![a]({old})"), None);
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(ImageUpload {
        tab_uid: 0,
        old_url: old.to_string(),
        name: "a.png".to_string(),
        replace: true,
        result: Ok(new.to_string()),
    })
    .unwrap();
    app.image_uploads.push(rx);

    app.poll_image_uploads(&ctx);

    assert!(app.doc.source().contains(new), "{}", app.doc.source());
    assert!(!app.doc.source().contains(old));
}

/// 图片右键菜单按本地/云端显示不同文案，且盖掉通用编辑区菜单。
#[test]
fn image_context_menu_shows_upload_label_by_url_kind() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("第一段", None);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    fn texts_of(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            walk(&cs.shape, &mut out);
        }
        out
    }

    // 本地图片：只有「上传到云端」，不应同时弹通用菜单的「剪切」。
    app.image_ctx_menu = Some(("imgs/a.png".to_string(), egui::pos2(600.0, 500.0)));
    // Area 首帧是 sizing pass，下一帧才真正绘制。
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts = texts_of(&shapes);
    assert!(texts.iter().any(|t| t == "上传到云端"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "剪切"), "图片菜单应盖掉通用菜单");

    // 云端图片：换成「上传覆盖」。
    app.image_ctx_menu = Some((
        "https://cdn.example.com/a.png".to_string(),
        egui::pos2(600.0, 500.0),
    ));
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts = texts_of(&shapes);
    assert!(texts.iter().any(|t| t == "上传覆盖"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "上传到云端"), "{texts:?}");
}

/// 真实渲染帧里右键点图片：应打开图片专用菜单，而不是通用编辑菜单。
#[test]
fn real_app_right_click_on_image_opens_image_menu() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    // 文件不存在时画占位框；占位框同样可右键。
    app.doc = Document::new("![a](imgs/a.png)", None);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        fn walk<'a>(shape: &'a egui::Shape, label: &str, out: &mut Vec<egui::Pos2>) {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    out.push(t.pos + t.galley.rect.center().to_vec2())
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, label, out);
                    }
                }
                _ => {}
            }
        }
        let mut found = Vec::new();
        for cs in shapes {
            walk(&cs.shape, label, &mut found);
        }
        found.into_iter().last()
    }

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let pos = label_pos(&shapes, "图片未找到：a").expect("应画出图片占位框");
    for events in [
        vec![egui::Event::PointerMoved(pos)],
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: Default::default(),
        }],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, events);
    }

    assert!(
        app.image_ctx_menu
            .as_ref()
            .is_some_and(|(url, _)| url == "imgs/a.png"),
        "右键图片应记住它的 URL：{:?}",
        app.image_ctx_menu
    );
    assert!(
        app.editor.context_menu.is_none(),
        "图片菜单优先，通用菜单不要同时出现"
    );

    // 点「上传到云端」：没配图床时只应提示，菜单随之关闭。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let item = label_pos(&shapes, "上传到云端").expect("图片菜单应渲染上传项");
    for events in [
        vec![egui::Event::PointerMoved(item)],
        vec![
            egui::Event::PointerMoved(item),
            egui::Event::PointerButton {
                pos: item,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
        vec![egui::Event::PointerButton {
            pos: item,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, events);
    }
    assert!(
        app.status.contains("图床平台"),
        "点上传项应走上传逻辑：{}",
        app.status
    );
}

/// 共存模式开启「保留本地链接」：上传成功后云端地址只提示，文档不动。
#[test]
fn upload_result_keeps_local_link_when_configured() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("![a](imgs/a.png)", None);
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(ImageUpload {
        tab_uid: 0,
        old_url: "imgs/a.png".to_string(),
        name: "a".to_string(),
        replace: false,
        result: Ok("https://cdn.example.com/a.png".to_string()),
    })
    .unwrap();
    app.image_uploads.push(rx);

    app.poll_image_uploads(&ctx);

    assert!(app.doc.source().contains("imgs/a.png"));
    assert!(!app.doc.source().contains("https://cdn.example.com/a.png"));
    assert!(app.status.contains("https://cdn.example.com/a.png"));
    assert!(app.status.contains("保留本地链接"), "{}", app.status);
}

/// 默认（或云端模式）：上传成功后仍要把本地链接换成云端链接。
#[test]
fn upload_result_replaces_link_when_configured() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("![a](imgs/a.png)", None);
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(ImageUpload {
        tab_uid: 0,
        old_url: "imgs/a.png".to_string(),
        name: "a".to_string(),
        replace: true,
        result: Ok("https://cdn.example.com/a.png".to_string()),
    })
    .unwrap();
    app.image_uploads.push(rx);

    app.poll_image_uploads(&ctx);

    assert!(app.doc.source().contains("https://cdn.example.com/a.png"));
    assert!(!app.doc.source().contains("imgs/a.png"));
}

/// 工具条下拉的「本地图片」要明确覆盖全局默认：默认「两者共存」也不上传。
#[test]
fn local_image_override_ignores_both_default() {
    let ctx = egui::Context::default();
    let (doc_path, src) = temp_image_doc("override-local");
    let mut app = test_app();
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Both;
    app.config.image_host = crate::image_host::ImageHostKind::Gitee;
    app.doc = Document::new("", Some(doc_path.clone()));

    app.insert_image_path_with_mode(&src, &ctx, crate::workspace::ImageInsertMode::Local);

    assert!(app.doc.source().contains("imgs/pic.png"));
    assert!(app.image_uploads.is_empty(), "本地图片不该起上传线程");
    let _ = std::fs::remove_dir_all(doc_path.parent().unwrap());
}

/// 工具条下拉的「云端图片」也要覆盖全局默认：config 是「本地模式」仍尝试上传。
#[test]
fn cloud_image_override_uses_cloud_even_when_config_is_local() {
    let ctx = egui::Context::default();
    let (doc_path, src) = temp_image_doc("override-cloud");
    let mut app = test_app();
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.config.image_host = crate::image_host::ImageHostKind::Disabled;
    app.doc = Document::new("", Some(doc_path.clone()));

    app.insert_image_path_with_mode(&src, &ctx, crate::workspace::ImageInsertMode::Cloud);

    assert!(
        app.doc.source().contains("imgs/pic.png"),
        "没配平台时保留本地链接"
    );
    assert!(app.status.contains("图床平台"), "{}", app.status);
    let _ = std::fs::remove_dir_all(doc_path.parent().unwrap());
}

/// 没配云端时点「云端图片」：图片照插（本地链接），并明确提示需要配置云端。
#[test]
fn cloud_image_without_host_falls_back_to_local_with_clear_notice() {
    let ctx = egui::Context::default();
    let (doc_path, src) = temp_image_doc("cloud-no-host");
    let mut app = test_app();
    app.config.image_host = crate::image_host::ImageHostKind::Disabled;
    app.doc = Document::new("", Some(doc_path.clone()));

    app.insert_image_path_with_mode(&src, &ctx, crate::workspace::ImageInsertMode::Cloud);

    assert!(
        app.doc.source().contains("imgs/pic.png"),
        "没配图床也要按本地图片插入：{}",
        app.doc.source()
    );
    assert!(doc_path.parent().unwrap().join("imgs/pic.png").is_file());
    assert!(app.image_uploads.is_empty(), "没配图床不该起上传线程");
    assert!(
        app.status.contains("已按本地图片插入") && app.status.contains("图床"),
        "提示要同时说清回退行为与配置入口：{}",
        app.status
    );
    let _ = std::fs::remove_dir_all(doc_path.parent().unwrap());
}

/// 「本地模式」下点「图片上云」也要执行：这是显式的一次性转换，
/// 不被全局默认模式拦住；没配好图床时才提示配置。
#[test]
fn bulk_upload_allowed_in_local_mode_when_explicitly_clicked() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.config.image_host = crate::image_host::ImageHostKind::Gitee;

    app.upload_local_images(&ctx);

    assert!(!app.status.contains("本地模式"), "{}", app.status);
    assert!(
        app.status.contains("图床配置不完整"),
        "应提示补图床配置：{}",
        app.status
    );
    assert!(app.image_uploads.is_empty());
}

/// 一键上传：扫描文档里所有本地图片（含 %20 路径），跳过云端链接。
#[test]
fn one_click_upload_collects_all_local_images() {
    let ctx = egui::Context::default();
    let (doc_path, _) = temp_image_doc("bulk-collect");
    let dir = doc_path.parent().unwrap();
    let pics = dir.join("pics");
    std::fs::create_dir_all(&pics).unwrap();
    std::fs::write(pics.join("my photo.png"), b"png").unwrap();
    std::fs::write(pics.join("b.png"), b"png").unwrap();

    let mut app = test_app();
    app.config.image_host = crate::image_host::ImageHostKind::Gitee;
    app.config.image_host_owner = "owner".to_string();
    app.config.image_host_repo = "repo".to_string();
    app.config.image_host_branch = "master".to_string();
    app.config.image_host_token = "token".to_string();
    app.doc = Document::new(
        "![a](pics/my%20photo.png)\n\n![remote](https://cdn.example.com/x.png)\n\n![b](pics/b.png)",
        Some(doc_path.clone()),
    );

    app.upload_local_images(&ctx);

    assert!(
        app.status.contains("正在一键上传 2 张本地图片"),
        "{}",
        app.status
    );
    assert_eq!(app.image_uploads.len(), 1, "批量上传共用一个后台通道");
    let _ = std::fs::remove_dir_all(dir);
}

/// 加粗按钮：源码用标准 Markdown 的 ** 标记（即时渲染态由 inline_job
/// 隐藏标记、显示粗体），不再写 <strong>。
#[test]
fn bold_button_writes_markdown_stars() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("加粗这段文字", None);
    app.editor.last_sel = Some((0, 2, 6)); // 选中「这段文字」
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.source(), "加粗**这段文字**");
}

/// 整行（标题 / 列表 / 引用 / 段落）连续点两次加粗必须回到原文。
/// 标题和列表项的可编辑文本是剥掉行内标记的纯文本，只看缓冲区前后缀
/// 判不出「已加粗」，会连点两次都加标记或原地空转。
#[test]
fn bold_whole_line_toggles_off_for_all_text_blocks() {
    use crate::editor::wrap;
    for (src, wanted) in [
        ("普通段落文字", "**普通段落文字**"),
        ("# 标题文字", "# **标题文字**"),
        ("- 列表项文字", "- **列表项文字**"),
        ("> 引用文字", "> **引用文字**"),
        ("1. 有序列表文字", "1. **有序列表文字**"),
    ] {
        let mut doc = Document::new(src, None);
        let mut st = EditorState::default();
        wrap(&mut doc, &mut st, "**", "**", true);
        assert_eq!(doc.source(), wanted, "{src} 第一次点击应加粗");
        wrap(&mut doc, &mut st, "**", "**", true);
        assert_eq!(doc.source(), src, "{src} 第二次点击应取消加粗");
    }
}

/// 回归：拖选一行文字后连点两次加粗。
///
/// 拖选建立的是 `cross_sel`，处理完第一次点击后活动块仍在原来的块 0；
/// 旧实现不清活动块也不记住新选区，第二次点击会把**第 0 行**加粗，
/// 视口随之跳回顶部（用户看到「导航条往上跳、文字没取消加粗」）。
#[test]
fn bold_twice_after_drag_selection_toggles_off_same_line() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("第一行\n\n第二行文字\n\n第三行", None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let click_at =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..3 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };
    let find_bold = |shapes: &[egui::epaint::ClippedShape]| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == "加粗"
                        && t.pos.y > TOOLBOX_AREA_TOP
                        && t.pos.y < TOP_BARS_HEIGHT =>
                {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .expect("工具条应有「加粗」按钮")
    };

    // 从可见文字左端拖到右端，建立落在本块内的 cross_sel（活动块仍是块 0）。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (start, end) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "第二行文字" && t.pos.y > EDITOR_TOP => {
                Some((
                    t.pos + egui::vec2(2.0, t.galley.rect.height() * 0.5),
                    t.pos + egui::vec2(t.galley.rect.width() - 2.0, t.galley.rect.height() * 0.5),
                ))
            }
            _ => None,
        })
        .expect("应渲染「第二行文字」");
    drag_select(&ctx, &mut app, &mut frame, start, end);
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 0, "拖选不应切换活动块");

    // 第一次：只加粗被选中的第二行。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    click_at(&ctx, &mut app, &mut frame, find_bold(&shapes));
    assert_eq!(
        app.doc.source(),
        "第一行\n\n**第二行文字**\n\n第三行",
        "第一次点击只应改选中行"
    );
    assert_eq!(app.editor.active, 2, "加粗后活动块应落到被改动的块");

    // 第二次：取消同一段的加粗，不能改到块 0（那会让视口跳回顶部）。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    click_at(&ctx, &mut app, &mut frame, find_bold(&shapes));
    assert_eq!(
        app.doc.source(),
        "第一行\n\n第二行文字\n\n第三行",
        "第二次点击应取消加粗，且不能碰第一行"
    );
    assert_eq!(app.editor.active, 2, "第二次点击不应把光标跳回顶部");
}

/// 跨块拖选：鼠标选中某块的文字后点加粗，只加粗选中的文字，
/// 不碰光标所在的活动块（两者往往不是同一行）。
#[test]
fn bold_applies_to_cross_sel_not_active_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("光标行\n\n第二行选中文字结尾\n\n第三行", None);
    app.editor.active = 0; // 光标在第 0 块
    // 鼠标拖选的是第 2 块的「选中文字」（字符 3..7）
    app.editor.cross_sel = Some((2, 3, 2, 7));
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.blocks[0].source(), "光标行", "光标所在行不应被加粗");
    assert_eq!(app.doc.blocks[2].source(), "第二行**选中文字**结尾");
}

/// 跨多块选区：首块取选中片段、中间块整块、尾块取片段。
#[test]
fn bold_cross_sel_spans_multiple_blocks() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("甲甲乙丙丁\n\n第二块全文\n\n戊己庚辛", None);
    app.editor.active = 0;
    // 选区：块0 的 2..5（乙丙丁） → 块4 的 0..2（戊己）；0/4 是块下标
    app.editor.cross_sel = Some((0, 2, 4, 2));
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.blocks[0].source(), "甲甲**乙丙丁**");
    assert_eq!(app.doc.blocks[4].source(), "**戊己**庚辛");
}

/// 再次对已加粗的选区点加粗 → 取消加粗。
#[test]
fn bold_cross_sel_toggles_off() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("前缀粗体后缀", None);
    app.editor.cross_sel = Some((0, 2, 0, 4));
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.source(), "前缀**粗体**后缀");
    // 渲染态仍显示纯文本「前缀粗体后缀」，再次选中「粗体」应取消加粗
    app.editor.cross_sel = Some((0, 2, 0, 4));
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.source(), "前缀粗体后缀");
}

/// 标题 / 列表项的拖选加粗也要能取消：这类块的编辑缓冲已剥掉 `**`，
/// 只看缓冲区前后缀永远判不出「已加粗」。
#[test]
fn bold_cross_sel_toggles_off_in_heading_and_list() {
    for (src, bolded) in [
        ("# 标题文字", "# **标题文字**"),
        ("- 列表项文字", "- **列表项文字**"),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.doc = Document::new(src, None);
        let len = app.doc.blocks[0].plain().chars().count();
        app.editor.cross_sel = Some((0, 0, 0, len));
        app.execute(Command::Bold, &ctx);
        assert_eq!(app.doc.source(), bolded, "{src} 第一次点击应加粗");
        app.editor.cross_sel = Some((0, 0, 0, len));
        app.execute(Command::Bold, &ctx);
        assert_eq!(app.doc.source(), src, "{src} 第二次点击应取消加粗");
    }
}

/// 无跨块选区时，加粗仍作用于活动块（原有行为不变）。
#[test]
fn bold_without_cross_sel_uses_active_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("正文一段", None);
    app.editor.last_sel = Some((0, 2, 4));
    app.execute(Command::Bold, &ctx);
    assert_eq!(app.doc.source(), "正文**一段**");
}

/// 行内代码按钮：跨块拖选一段文字后点「行内代码」，应只包裹选中文字，
/// 光标所在的活动块不受影响（与加粗共用 wrap 逻辑）。
#[test]
fn inline_code_applies_to_cross_sel() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("光标行\n\n第二行选中文字结尾", None);
    app.editor.active = 0;
    app.editor.cross_sel = Some((2, 3, 2, 7)); // 选中块2的「选中文字」
    app.execute(Command::Code, &ctx);
    assert_eq!(app.doc.blocks[0].source(), "光标行", "光标行不应被改动");
    assert_eq!(app.doc.blocks[2].source(), "第二行`选中文字`结尾");
}

/// 点「有序列表」「无序列表」按钮：把当前段落转成列表项、不新增块。
#[test]
fn list_buttons_convert_current_block() {
    let ctx = egui::Context::default();
    for (cmd, want_marker) in [(Command::Ordered, "1."), (Command::Bullet, "-")] {
        let mut app = test_app();
        app.doc = Document::new("列表内容", None);
        app.execute(cmd.clone(), &ctx);
        assert_eq!(app.doc.blocks.len(), 1, "不应新增块");
        assert!(
            matches!(&app.doc.blocks[0], crate::ast::Block::ListItem { item, .. } if item.marker == want_marker),
            "{:?} 应转成标记 {want_marker} 的列表项: {:?}",
            &cmd,
            app.doc.blocks[0]
        );
    }
}

/// 点「任务列表」按钮：把光标所在段落转成任务项，保留文字、不新增块。
#[test]
fn task_button_converts_current_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("写文档", None);
    app.execute(Command::Task, &ctx);
    assert_eq!(app.doc.blocks.len(), 1, "不应新增块，只转换当前块");
    assert!(
        matches!(&app.doc.blocks[0], crate::ast::Block::ListItem { item, .. } if item.checked == Some(false)),
        "当前段应转成任务项: {:?}",
        app.doc.blocks[0]
    );
    assert_eq!(app.doc.source(), "- [ ] 写文档");
}

/// 即时渲染态：inline_job 把 **...** 的内容渲染为粗体、标记隐藏。
#[test]
fn inline_job_renders_stars_as_bold() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let job = crate::render::inline_job("**粗体**", &theme, 16.0, theme.text, 400.0, None, None);
    assert!(
            job.sections.iter().any(|sec| {
                matches!(&sec.format.font_id.family, egui::FontFamily::Name(n) if n.as_ref() == "markd-bold")
            }),
            "双星号内容应以粗体字体渲染: {job:?}"
        );
}

/// 自动保存判定：开关 / 有修改 / 已落盘 三个条件缺一不可。
#[test]
fn autosave_requires_enabled_dirty_and_path() {
    assert!(should_autosave(true, true, true));
    assert!(!should_autosave(false, true, true));
    assert!(!should_autosave(true, false, true), "没改过不该写盘");
    assert!(
        !should_autosave(true, true, false),
        "未命名文档没有路径，不该自动写盘"
    );
}

/// 间隔判定：未到点不存、到点存；间隔下限 5 秒；时钟回拨不触发。
#[test]
fn autosave_interval_gate() {
    assert!(!autosave_due(19, 0, 20));
    assert!(autosave_due(20, 0, 20));
    assert!(autosave_due(1000, 20, 20));
    // 配置被改成 0 也至少等 5 秒，否则等于每帧写盘
    assert!(!autosave_due(4, 0, 0));
    assert!(autosave_due(5, 0, 0));
    assert!(!autosave_due(5, 100, 20), "时钟回拨时不该误触发");
}

/// 退出拦截：只有「有未保存修改 + 真的在关闭 + 未选择不保存」才弹确认框。
#[test]
fn exit_confirm_gate() {
    assert!(needs_exit_confirm(false, true, 1));
    assert!(
        !needs_exit_confirm(true, true, 1),
        "已选过「不保存」应直接放行"
    );
    assert!(!needs_exit_confirm(false, false, 1), "没点关闭不该弹窗");
    assert!(!needs_exit_confirm(false, true, 0), "没有未保存修改不弹窗");
}

/// 造一个标签：原内容 src，改成 edited 后处于脏状态；path 为 None 表示未命名。
fn dirty_tab(src: &str, edited: &str, path: Option<PathBuf>) -> Tab {
    let mut doc = Document::new(src, path.clone());
    doc.edit_block(0, edited);
    assert!(doc.dirty);
    Tab {
        uid: 0,
        path,
        seq: 1,
        state: Some(TabState {
            doc,
            editor: EditorState::default(),
            outline: Vec::new(),
            stats: Default::default(),
        }),
    }
}

/// 造一个干净的（没改过）标签。
fn clean_tab(src: &str, path: PathBuf) -> Tab {
    Tab {
        uid: 0,
        path: Some(path.clone()),
        seq: 1,
        state: Some(TabState {
            doc: Document::new(src, Some(path)),
            editor: EditorState::default(),
            outline: Vec::new(),
            stats: Default::default(),
        }),
    }
}

/// 退出批量保存：已命名的脏标签原地写回，未命名的写到刚选的路径；
/// 没有修改的标签不碰磁盘；写完后脏标记清掉。
#[test]
fn write_dirty_tabs_writes_only_dirty_ones() {
    let dir = std::env::temp_dir().join(format!("markd-exit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let a = dir.join("a.md");
    let b = dir.join("b.md");
    let c = dir.join("untouched.md");
    let mut tabs = vec![
        dirty_tab("旧 A", "新 A", Some(a.clone())),
        dirty_tab("旧 B", "新 B", None),
        clean_tab("干净", c.clone()),
    ];
    let paths = vec![Some(a.clone()), Some(b.clone()), Some(c.clone())];
    let written = write_dirty_tabs(&mut tabs, &paths).unwrap();
    assert_eq!(written, vec![a.clone(), b.clone()]);
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "新 A");
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "新 B");
    assert!(!c.exists(), "没改过的标签不该被写盘");
    assert!(!tabs[0].state.as_ref().unwrap().doc.dirty);
    assert!(!tabs[1].state.as_ref().unwrap().doc.dirty);
    assert_eq!(tabs[1].path, Some(b), "未命名标签保存后应记住路径");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 没拿到路径（用户取消）的标签保持脏状态，下一次还得提示保存。
#[test]
fn write_dirty_tabs_skips_tabs_without_path() {
    let mut tabs = vec![dirty_tab("旧 B", "新 B", None)];
    let written = write_dirty_tabs(&mut tabs, &[None]).unwrap();
    assert!(written.is_empty());
    assert!(
        tabs[0].state.as_ref().unwrap().doc.dirty,
        "没有路径时不该清掉脏标记"
    );
}

/// 大纲显隐开关：点击隐藏、再点显示，且状态可往返。
#[test]
fn outline_toggle_roundtrip() {
    // 初始隐藏（文件树）→ 点击 → 显示大纲
    let (show, tab) = outline_toggle(false);
    assert!(show);
    assert_eq!(tab, SideTab::Outline);

    // 再点击 → 隐藏（回到文件树）
    let (show2, tab2) = outline_toggle(show && tab == SideTab::Outline);
    assert!(!show2);
    assert_eq!(tab2, SideTab::Files);

    // 第三次点击 → 又显示
    let (show3, tab3) = outline_toggle(show2 && tab2 == SideTab::Outline);
    assert!(show3);
    assert_eq!(tab3, SideTab::Outline);
}

/// 验证「文件 / 大纲」入口的四种点击组合：展开、收起、互切。
#[test]
fn sidebar_click_toggles_and_switches() {
    // 1) 收起状态点「文件」→ 展开文件树
    let (show, tab, outline) = sidebar_click(false, SideTab::Outline, SideTab::Files);
    assert!(show, "应收起->展开");
    assert_eq!(tab, SideTab::Files);
    assert!(!outline);

    // 2) 正显示文件树再点「文件」→ 收起
    let (show, tab, outline) = sidebar_click(true, SideTab::Files, SideTab::Files);
    assert!(!show, "再点当前页签应收起侧栏");
    assert_eq!(tab, SideTab::Files);
    assert!(!outline);

    // 3) 正显示文件树点「大纲」→ 切换到大纲
    let (show, tab, outline) = sidebar_click(true, SideTab::Files, SideTab::Outline);
    assert!(show, "切到另一页签应保持展开");
    assert_eq!(tab, SideTab::Outline);
    assert!(outline);

    // 4) 正显示大纲再点「大纲」→ 收起
    let (show, tab, outline) = sidebar_click(true, SideTab::Outline, SideTab::Outline);
    assert!(!show, "再点当前页签应收起侧栏");
    assert_eq!(tab, SideTab::Outline);
    assert!(outline);

    // 5) 收起状态点「大纲」→ 展开大纲
    let (show, tab, outline) = sidebar_click(false, SideTab::Files, SideTab::Outline);
    assert!(show);
    assert_eq!(tab, SideTab::Outline);
    assert!(outline);
}

/// 构造一个最小化的真实 MarkdApp：不装 macOS 原生菜单、不读用户配置和
/// 快照目录，其余字段与 MarkdApp::new 相同，用来在测试里驱动
/// `eframe::App::ui` 这条真实的完整帧路径（含终端面板 / read_only 逻辑）。
fn test_app() -> MarkdApp {
    let mut config = Config::default();
    // 首次启动默认隐藏工具条；测试需要点击工具条按钮，这里显式打开。
    config.show_toolbar = true;
    let mut theme = Theme::get(config.theme);
    theme.body = config.font_size;
    theme.mono = config.font_size;
    let doc = Document::new("", None);
    let stats_cache = doc.stats();
    MarkdApp {
        stats: WritingStats::new(stats_cache.words),
        stats_cache,
        stats_at: std::time::Instant::now(),
        doc,
        config,
        theme,
        editor: EditorState::default(),
        images: crate::render::ImageCache::new(),
        icons: crate::icons::IconCache::default(),
        root: None,
        tree: Vec::new(),
        expanded: HashSet::new(),
        outline: Vec::new(),
        side_tab: SideTab::Files,
        outline_folded: HashSet::new(),
        menu: None,
        workspace_input: String::new(),
        home_search: String::new(),
        home_sort: 0,
        home_nav: 0,
        palette: Palette::default(),
        search: SearchPanel::default(),
        find: FindPanel::default(),
        graph: GraphPanel::default(),
        snapshots: SnapshotStore {
            items: Vec::new(),
            open: false,
        },
        status: String::new(),
        toast: None,
        about: false,
        table_dialog: false,
        table_rows: 3,
        table_cols: 3,
        link_dialog: Default::default(),
        anchor_dialog: Default::default(),
        video_dialog: Default::default(),
        attachment_dialog: Default::default(),
        html_dialog: Default::default(),
        font_color_dialog: Default::default(),
        comment_dialog: Default::default(),
        pandoc_dialog: Default::default(),
        file_downloads: Vec::new(),
        pandoc: pandoc_export::PandocExport::new(),
        pdf: pdf_export::PdfExport::new(),
        link_docs: HashMap::new(),
        link_rx: None,
        last_autosave: now_secs(),
        exit_dialog: false,
        code_delete_confirm: None,
        table_delete_confirm: None,
        image_uploads: Vec::new(),
        force_quit: false,
        theme_dirty: false,
        system_dark: false,
        menu_guard: false,
        workspace_dialog: false,
        quick_cache_dir: String::new(),
        quick_cache: Vec::new(),
        menu_queue: std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new())),
        terminal: Terminal::new(std::env::temp_dir()),
        settings: Default::default(),
        home: true,
        toolbar_tab: ToolbarTab::Start,
        toolbar_collapsed: false,
        ai_panel_open: false,
        ai_input: String::new(),
        ai_last_sent: String::new(),
        ai_focus: false,
        tabs: Vec::new(),
        active: 0,
        untitled_seq: 0,
        next_uid: 1,
        frame_count: 0,
        ctx_menu: None,
        image_ctx_menu: None,
        file_clipboard: None,
        rename_dialog: None,
        delete_confirm: None,
        new_dialog: None,
    }
}

/// 跑一帧真实 app：1280×800 窗口，所有面板 + 编辑区完整渲染。
fn run_real_frame(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
) {
    let _ = run_real_frame_ext(ctx, app, frame, events);
}

/// 同上，但额外返回 (全部绘制形状, 系统剪贴板收到的文本)：
/// 跨块选区的手动链路验证需要抓块坐标和剪贴板内容。
fn run_real_frame_ext(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
) -> (Vec<egui::epaint::ClippedShape>, String) {
    run_real_frame_ext_with_width(ctx, app, frame, events, 1280.0)
}

/// 同上，但可指定窗口宽度：盒子多到 1280 放不下时，用更宽的窗口验证整组居中。
fn run_real_frame_ext_with_width(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
    width: f32,
) -> (Vec<egui::epaint::ClippedShape>, String) {
    use eframe::App as _;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, 800.0),
        )),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        let mut root = egui::Ui::new(
            root.ctx().clone(),
            egui::Id::unique("markd_test_root"),
            egui::UiBuilder::new(),
        );
        app.ui(&mut root, frame);
    });
    out.textures_delta.clear();
    // 0.37 的剪贴板写入走 platform_output.commands 的 CopyText 命令
    let copied = out
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap_or_default();
    (out.shapes, copied)
}

/// 与 `run_real_frame_ext` 相同，但 root Ui 的 Id 稳定。
/// 点击类测试必须用它：自动 Id 每帧变化会让 egui 认为按下和松开不是同一个控件。
fn run_real_frame_stable_ext(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
) -> (Vec<egui::epaint::ClippedShape>, String) {
    run_real_frame_stable_ext_with_width(ctx, app, frame, events, 1280.0)
}

/// 同上，但可指定窗口宽度；点击类测试在宽窗口里才能碰到所有盒子。
fn run_real_frame_stable_ext_with_width(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    events: Vec<egui::Event>,
    width: f32,
) -> (Vec<egui::epaint::ClippedShape>, String) {
    use eframe::App as _;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width, 800.0),
        )),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        let mut root = egui::Ui::new(
            root.ctx().clone(),
            egui::Id::unique("markd_test_root"),
            egui::UiBuilder::new(),
        );
        app.ui(&mut root, frame);
    });
    out.textures_delta.clear();
    let copied = out
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .unwrap_or_default();
    (out.shapes, copied)
}

/// 只跑弹窗层（`MarkdApp::windows`）的一帧，root 用固定 Id 让控件 Id 稳定。
/// `run_real_frame_*` 只画 `app.ui`（工具条 + 正文），弹窗按钮不在里面，
/// 所以要碰弹窗里的预设 / 插入 / 取消必须走这个帧。
fn run_frame_with_windows(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    events: Vec<egui::Event>,
) -> Vec<egui::epaint::ClippedShape> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 800.0),
        )),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        let ctx = root.ctx().clone();
        app.windows(&ctx);
    });
    out.textures_delta.clear();
    out.shapes
}

fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

/// 取文档编辑区里一段已渲染文字的可见中心，作为鼠标点击落点。
///
/// 两个跨平台陷阱：
/// 1. 非 macOS（CI Linux）窗口内会渲染 VS Code 风格菜单栏，「段落」既是菜单
///    分类名又是文档文字；`shapes` 按绘制顺序排列，菜单在编辑区之前，直接
///    `find_map` 会命中菜单按钮、点开菜单而不是点文档段落（macOS 用原生菜单
///    栏、窗口内无此文字，所以本地一直通过）。因此只取 y 在编辑区内的文字。
/// 2. 不能用「文字左上角 + 固定偏移」：不同平台字体度量不同，固定 y 偏移会
///    落到块间空隙、被判成「点空白」。用 `galley.rect` 中心跨平台都落在文字
///    交互矩形内。
fn text_center(shapes: &[egui::epaint::ClippedShape], name: &str) -> Option<egui::Pos2> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t),
            _ => None,
        })
        // 标题栏 + 3.2 cm 工具条共 TOP_BARS_HEIGHT；正文从 EDITOR_TOP 开始。
        .filter(|t| t.pos.y > EDITOR_TOP)
        .last()
        .map(|t| t.pos + t.galley.rect.center().to_vec2())
}

/// 手动链路验证：拖选跨块 → Cmd+C 复制剪贴板 → 退格合并 → Cmd+Z 撤销。
#[test]
fn cross_block_manual_flow() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段\n\n第二段\n\n第三段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 抓"第二段"/"第三段"的文本锚点（块文字左上角）
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> egui::Pos2 {
        for cs in shapes {
            if let egui::Shape::Text(t) = &cs.shape {
                if t.galley.text() == name {
                    return t.pos;
                }
            }
        }
        panic!("{name} 未渲染");
    };
    let p2 = find(&shapes, "第二段");
    let p4 = find(&shapes, "第三段");
    println!(
        "[坐标] 第二段@({:.1},{:.1}) 第三段@({:.1},{:.1})",
        p2.x, p2.y, p4.x, p4.y
    );
    // 拖选点：起点在块 2 文字开头（字符 0），终点在块 4 行尾空白（钳到末尾）
    let start = egui::pos2(p2.x + 3.0, p2.y + 9.0);
    let end = egui::pos2(p4.x + 300.0, p4.y + 9.0);

    // 拖选：按下 → 移动 → 多帧保持（drag_started 晚一帧生效）→ 抬起
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(start),
            pointer_button(start, true),
        ],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(end, false)]);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let sel = app.editor.cross_sel.expect("拖选后应建立跨块选区");
    let (lo, hi) = (sel.0.min(sel.2), sel.0.max(sel.2));
    assert_eq!((lo, hi), (2, 4), "选区应覆盖第二段到第三段，实际 {sel:?}");

    // Cmd+C：egui-winit 会把它转成 Event::Copy（不产生 Key 事件），
    // 剪贴板应收到两段文本。
    let (_, copied) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Copy]);
    assert_eq!(copied, "第二段\n\n第三段", "Cmd+C 应把跨块选区复制进剪贴板");

    // 退格：删除选区（跨块合并）
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    let src = app.doc.source();
    assert!(
        !src.contains("第二段") && !src.contains("第三段"),
        "退格应删除选中的两段，实际 {src:?}"
    );
    assert!(src.contains("第一段"), "未选中的第一段必须保留：{src:?}");

    // Cmd+Z：撤销恢复
    let cmd_z = egui::Event::Key {
        key: egui::Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers {
            command: true,
            ..Default::default()
        },
    };
    let mods_cmd = egui::Event::ModifiersChanged(egui::Modifiers {
        command: true,
        mac_cmd: true,
        ..Default::default()
    });
    run_real_frame(&ctx, &mut app, &mut frame, vec![mods_cmd, cmd_z]);
    assert_eq!(
        app.doc.source(),
        "第一段\n\n第二段\n\n第三段",
        "Cmd+Z 应恢复被删除的两段"
    );
}

/// Cmd+X：跨块选区应先复制进剪贴板，再从文档里删除。
#[test]
fn cross_block_cut_shortcut_copies_and_deletes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段\n\n第二段\n\n第三段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 直接给一个跨块选区：第二段(2) 到第三段(4) 全选。
    app.editor.cross_sel = Some((2, 0, 4, 3));

    // egui-winit 把 Cmd+X 转成 Event::Cut（不产生 Key 事件）。
    let (_, copied) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
    assert_eq!(copied, "第二段\n\n第三段", "Cmd+X 应把跨块选区复制进剪贴板");
    assert!(app.editor.cross_sel.is_none(), "剪切后选区应清除");
    let src = app.doc.source();
    assert!(
        !src.contains("第二段") && !src.contains("第三段"),
        "Cmd+X 应删除选中的两段，实际 {src:?}"
    );
    assert!(src.contains("第一段"), "未选中的第一段必须保留：{src:?}");
}

/// 真实 app 完整帧路径：新建文档后点编辑区空白，光标必须一直在第一行。
/// 这是用户报告 bug 的原始场景；驱动的是 `MarkdApp::ui`，不是仿真面板。
#[test]
fn real_app_blank_click_after_new_document() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();

    // 首页一帧，然后走「+ 新建」的真实路径
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    app.new_document();
    // 让 focus_req=Some(0) 落地：此时光标应已在第一行（用户确认的初始状态）
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let tab_key = app.tabs[app.active].uid;
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", tab_key, 0))),
        "新建文档后光标应默认在第一行"
    );

    // 反复点编辑区空白，每次点完光标都必须还在第一行：
    // 正文下方 / 左侧页边距 / 正文上方贴着的空白，全部覆盖。
    for (round, blank) in [
        (1, egui::pos2(600.0, 400.0)),
        (2, egui::pos2(240.0, 300.0)),
        // 工具条加高到 3.2 cm 后，130 已落在工具条里，正文上沿改成 175。
        (3, egui::pos2(600.0, 175.0)),
    ] {
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::PointerMoved(blank),
                pointer_button(blank, true),
            ],
        );
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(blank, false)],
        );
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(egui::Id::unique(("block_edit", tab_key, 0))),
            "第 {round} 次点空白后光标必须仍在第一行"
        );
        assert_eq!(
            app.editor.active, 0,
            "第 {round} 次点空白后活动块应为第一块"
        );
        assert_eq!(
            app.editor.last_cursor, 0,
            "第 {round} 次点空白后光标应在行首"
        );
    }
}

/// 单击正文块就应进入编辑并获得焦点，不能要求点第二次。
#[test]
fn real_app_single_click_focuses_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段\n\n第二段", None);
    app.home = false;
    for _ in 0..3 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let pos = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "第二段" => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > EDITOR_TOP).then_some(p)
            }
            _ => None,
        })
        .expect("第二段未渲染");

    let _ = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(pos)],
    );
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(pos, true)]);
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![pointer_button(pos, false)]);
    for _ in 0..2 {
        let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    assert_eq!(app.editor.active, 2, "单击后活动块应切到第二段");
    let tab_key = app.tabs.get(app.active).map(|t| t.uid).unwrap_or(0);
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", tab_key, 2))),
        "单击一次后第二段就必须持有焦点（光标闪烁）"
    );
}

/// 空白处右键应记录菜单位置并保持打开；点别处后关闭。
#[test]
fn real_app_blank_secondary_click_opens_context_menu() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段\n\n第二段", None);
    app.home = false;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let blank = egui::pos2(600.0, 500.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(blank),
            egui::Event::PointerButton {
                pos: blank,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    // egui 的 clicked/secondary_clicked 在松开时触发：按下帧只登记指针。
    assert!(
        app.editor.context_menu.is_none(),
        "按下右键不应提前打开菜单"
    );

    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: blank,
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    assert!(
        app.editor.context_menu.is_some(),
        "松开右键后应打开上下文菜单"
    );

    // Area 首帧是 sizing pass（不可见），下一帧才真正绘制。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn collect_texts<'a>(shape: &'a egui::Shape, out: &mut Vec<&'a str>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text()),
            egui::Shape::Vec(v) => {
                for s in v {
                    collect_texts(s, out);
                }
            }
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for cs in &shapes {
        collect_texts(&cs.shape, &mut texts);
    }
    for label in ["剪切", "拷贝", "粘贴", "段落", "格式", "插入"] {
        assert!(
            texts.contains(&label),
            "右键菜单应渲染「{label}」，实际：{texts:?}"
        );
    }
    assert!(
        app.editor.context_menu.is_some(),
        "没有点击外部时菜单应保持打开"
    );

    // 点「段落」→ 子菜单出现 → 点「一级标题」→ 当前块变成 H1。
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> egui::Pos2 {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            // 跳过菜单栏/标签栏里的同名文字，只取正文区域。
            .filter(|p| p.y > EDITOR_TOP)
            .last()
            .unwrap_or_else(|| panic!("未渲染：{name}"))
    };
    let paragraph = find(&shapes, "段落");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(paragraph, true)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(paragraph, false)],
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let h1 = find(&shapes, "一级标题");
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(h1, true)]);
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(h1, false)]);
    assert!(
        matches!(
            app.doc.blocks.first(),
            Some(crate::ast::Block::Heading { level: 1, .. })
        ),
        "点击「一级标题」应把当前块变成一级标题"
    );

    // 再验证一次「在正文块上右键」：块矩形通常占满整行，不应因此失效。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let body = find(&shapes, "第一段");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(body),
            egui::Event::PointerButton {
                pos: body,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: body,
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    assert!(
        app.editor.context_menu.is_some(),
        "在正文块上右键也应稳定打开菜单"
    );
}

/// 代码块编辑态换语言必须一次点击完成：
/// 光标在代码块内（TextEdit 持有焦点）→ 点一次语言下拉（弹层打开）→
/// 点一次语言项（语言改掉、弹层收起）。这是用户报告的「需要点两次」bug 的原始场景。
#[test]
fn real_app_code_lang_combo_one_click() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();

    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    app.new_document();
    // 把第一块做成代码块并聚焦，让 TextEdit 持有焦点（= 光标在代码块里）
    app.doc.edit_block(0, "```rust\nfn main() {}\n```");
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let tab_key = app.tabs[app.active].uid;
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", tab_key, 0))),
        "前置条件：光标应在代码块的编辑框里"
    );

    // 从测试钩子里拿到语言下拉按钮的矩形与弹层 id。
    // 只取本测试线程写入的记录：COMBO_TRACE 是全局的，并行跑别的
    // 渲染测试时也会往里 push，取 last() 会偶尔拿到别人的矩形（偶发失败）。
    let me = std::thread::current().id();
    let (rect, popup_id, ..) = *crate::render::COMBO_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.4 == me)
        .expect("代码块编辑态应渲染语言下拉");
    crate::render::COMBO_TRACE.lock().unwrap().clear();

    // 单击一次语言下拉（按下/松开分两帧），弹层必须打开
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(rect.center()),
            pointer_button(rect.center(), true),
        ],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(rect.center(), false)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        egui::Popup::is_id_open(&ctx, popup_id),
        "一次点击后语言下拉弹层应打开"
    );

    // 弹层里点第一个语言项（列表 A→Z，「纯文本」排最前）
    let popup_rect = ctx
        .read_response(popup_id)
        .map(|r| r.rect)
        .expect("弹层应已渲染出响应矩形");
    let item_pos = egui::pos2(popup_rect.left() + 30.0, popup_rect.top() + 45.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(item_pos),
            pointer_button(item_pos, true),
        ],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(item_pos, false)],
    );
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 语言必须已改掉（rust → 其它），且一次点击就生效
    let lang = match app.doc.blocks.first() {
        Some(crate::ast::Block::Code { lang, .. }) => lang.clone(),
        other => panic!("第一块应仍是代码块，实际 {other:?}"),
    };
    assert_ne!(lang, "rust", "点一次语言项后语言应已改变");
    assert!(
        !egui::Popup::is_id_open(&ctx, popup_id),
        "选完语言后弹层应收起"
    );
}

/// 从 start 拖到 end（中间经过两段之间的空档），然后松开鼠标。
fn drag_select(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    start: egui::Pos2,
    end: egui::Pos2,
) {
    run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(start)]);
    run_real_frame(ctx, app, frame, vec![pointer_button(start, true)]);
    let mid = egui::pos2(start.x, (start.y + end.y) / 2.0);
    run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(mid)]);
    run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(end)]);
    run_real_frame(ctx, app, frame, vec![pointer_button(end, false)]);
}

/// 回归：上面一段文字、下面一个列表，从文字拖到列表下方的空白处时，
/// 选区必须覆盖到最后一个列表项（以前指针离开块矩形后端点不再更新，
/// 表现为「拖到底也选不全」）。
#[test]
fn drag_paragraph_to_below_list_selects_all() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("上面这一段文字\n\n- 列表项一\n- 列表项二\n- 列表项三", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |name: &str| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
                _ => None,
            })
            .unwrap_or_else(|| panic!("未渲染：{name}"))
    };
    let start = find("上面这一段文字") + egui::vec2(2.0, 7.0);
    // 落在最后一个列表项下方：这里没有任何块的矩形，正好覆盖兜底逻辑。
    let end = find("列表项三") + egui::vec2(200.0, 40.0);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).as_deref(),
        Some("上面这一段文字\n\n列表项一\n\n列表项二\n\n列表项三"),
        "选区应覆盖整个列表，实际 {:?}",
        app.editor.cross_sel
    );
}

/// 回归：光标停在标题（活动 TextEdit）里，从标题拖到下方段落，
/// 跨块选区必须从标题里的按下字符一直覆盖到段落末端。
#[test]
fn drag_heading_to_paragraph_selects_all() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("# 标题\n\n下面是一段文字", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 活动标题的 TextEdit 只显示「标题」两个字（编辑态隐藏 `# ` 标记）；
    // 工具条/大纲/侧栏里也有同名文字，只取编辑区里（y 在工具条下方）那一个。
    let heading = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "标题" => Some(t.pos),
            _ => None,
        })
        .filter(|p| p.y > EDITOR_TOP)
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("未渲染标题");
    // 从标题文字开头按下（保证锚点落在标题内），拖到段落最后一个字上。
    let start = heading + egui::vec2(2.0, 7.0);
    let (para, size) = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "下面是一段文字" && t.pos.y > EDITOR_TOP => {
                Some((t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("未渲染段落");
    let end = para + egui::vec2(size.x - 4.0, 7.0);
    drag_select(&ctx, &mut app, &mut frame, start, end);

    let text = crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).unwrap_or_default();
    assert!(
        text.contains("下面是一段文字"),
        "从标题往下拖必须选中段落，实际选区 {:?}",
        app.editor.cross_sel
    );
    assert!(
        text.contains("标题"),
        "从标题按下时锚点必须落在标题内，实际选区 {:?}",
        app.editor.cross_sel
    );
}

/// 回归：活动段落里含 Markdown 标记（`**`）时，从可见文字处起拖，
/// 锚点必须换算到「所见文本」坐标，不能因隐藏标记而少选/漏选。
#[test]
fn drag_from_active_bold_paragraph_selects_visible_text() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("前缀**加粗**后缀\n\n下面一段文字", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |pred: &dyn Fn(&str) -> bool, min_y: f32| -> (egui::Pos2, egui::Vec2) {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if pred(t.galley.text()) && t.pos.y > min_y => {
                    Some((t.pos, t.galley.size()))
                }
                _ => None,
            })
            .expect("未渲染目标文字")
    };
    // 编辑态缓冲区仍是原文（`**` 被排成透明字），文字形状里带标记。
    let (src, _) = find(&|t| t.contains("加粗") && t.contains('*'), EDITOR_TOP);
    let (para, size) = find(&|t| t.starts_with("下面一段文字"), EDITOR_TOP);
    let start = src + egui::vec2(2.0, 7.0);
    let end = para + egui::vec2(size.x - 4.0, 7.0);
    drag_select(&ctx, &mut app, &mut frame, start, end);

    let sel = app.editor.cross_sel.expect("应建立跨块选区");
    assert_eq!(
        (sel.0, sel.2),
        (0, 2),
        "锚点/终点块应为 0 和 2，实际 {sel:?}"
    );
    assert!(sel.1 <= 2, "锚点应按所见文本换算，实际 {sel:?}");
    let text = crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).unwrap_or_default();
    assert!(text.contains("前缀"), "选区应从按下处开始，实际 {sel:?}");
    assert!(
        text.contains("下面一段文字"),
        "选区应覆盖下一段，实际 {sel:?}"
    );
}

/// 回归：反向从列表下方往上拖到段落，中间经过块间空档，也要选全。
#[test]
fn drag_list_up_to_paragraph_selects_all() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("上面这一段文字\n\n- 列表项一\n- 列表项二", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |name: &str| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
                _ => None,
            })
            .unwrap_or_else(|| panic!("未渲染：{name}"))
    };
    let start = find("列表项二") + egui::vec2(60.0, 7.0);
    let end = find("上面这一段文字") + egui::vec2(2.0, 7.0);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).as_deref(),
        Some("上面这一段文字\n\n列表项一\n\n列表项二"),
        "反向拖选也应覆盖全部内容，实际 {:?}",
        app.editor.cross_sel
    );
}

/// 行内公式必须用原生形状渲染，而不是退化成 `$x^2$` 文本。
#[test]
fn real_app_inline_math_draws_texture() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("前 $x^2 + y^2$ 后\n\n第二段", None);
    app.home = false;
    // 第一个块处于编辑态时显示源码，不会走富文本渲染；把焦点放到第二段。
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn has_native_math(shape: &egui::Shape) -> bool {
        match shape {
            // 原生公式是用默认白色纹理的实心 Mesh（区别于贴图 Mesh）。
            egui::Shape::Mesh(mesh) => {
                mesh.texture_id == egui::TextureId::default() && !mesh.vertices.is_empty()
            }
            egui::Shape::Vec(shapes) => shapes.iter().any(has_native_math),
            _ => false,
        }
    }
    assert!(
        shapes.iter().any(|cs| has_native_math(&cs.shape)),
        "行内公式没有用原生形状绘制"
    );
    let text = |needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    assert!(text("前") && text("后"), "公式两侧的文字应正常保留");
    assert!(!text("x^2") && !text("$"), "公式源码不应作为文本出现");
}

/// 块级公式 `$$...$$` 也必须渲染成居中的 RaTeX 原生形状。
#[test]
fn real_app_display_math_draws_texture() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("$$\nE = mc^2\n$$\n\n第二段", None);
    app.home = false;
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    fn has_native_math(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Mesh(mesh) => {
                mesh.texture_id == egui::TextureId::default() && !mesh.vertices.is_empty()
            }
            egui::Shape::Rect(r) => r.fill != egui::Color32::TRANSPARENT,
            egui::Shape::Vec(shapes) => shapes.iter().any(has_native_math),
            _ => false,
        }
    }
    assert!(
        shapes.iter().any(|cs| has_native_math(&cs.shape)),
        "块级公式没有用原生形状绘制"
    );
    let text = |needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    assert!(
        !text("E = mc^2") && !text("$$"),
        "块级公式源码不应作为文本出现"
    );
}

/// 回归：多列表格必须把所有列都排进版心，不能只显示第一列。
#[test]
fn real_app_table_shows_all_columns() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "| A1 | B1 | C1 | D1 |\n| --- | --- | --- | --- |\n| A2 | B2 | C2 | D2 |",
        None,
    );
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let mut xs: Vec<f32> = ["A1", "B1", "C1", "D1"]
        .iter()
        .map(|name| {
            shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == *name => Some(t.pos),
                    _ => None,
                })
                .find(|p| p.y > EDITOR_TOP)
                .unwrap_or_else(|| panic!("未渲染：{name}"))
                .x
        })
        .collect();
    xs.sort_by(f32::total_cmp);
    assert_eq!(xs.len(), 4, "四个表头都应渲染");
    for pair in xs.windows(2) {
        assert!(
            pair[1] - pair[0] < 400.0,
            "列间距过大，后面的列会被挤出屏幕：{xs:?}"
        );
    }
}

/// 表格里拖选：经过哪几格就选哪几格，Cmd+C 复制的正是这几格。
/// 之前一拖就把整张表变成跨块选区，想复制一行都不行（用户反馈）。
/// 想连上下文一起选走仍然可以：把指针拖出表格边界，整张表才进跨块选区。
#[test]
fn drag_inside_table_selects_cells_and_copies_them() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("| 名称 | 说明 |\n| --- | --- |\n| 甲 | 乙 |", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |name: &str| -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
                _ => None,
            })
            .unwrap_or_else(|| panic!("未渲染：{name}"))
    };

    // 只在表格里拖：从「甲」到「乙」= 第二行那两格。
    let start = find("甲") + egui::vec2(3.0, 3.0);
    let end = find("乙") + egui::vec2(3.0, 3.0);
    drag_select(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        app.editor.table_sel,
        Some((0, (1, 0), (1, 1))),
        "拖过的两个单元格应成为表格选区（行列含表头行）"
    );
    assert!(
        app.editor.cross_sel.is_none(),
        "表内拖选不该把整张表变成跨块选区：{:?}",
        app.editor.cross_sel
    );
    let (_, copied) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Copy]);
    assert_eq!(
        copied, "甲\t乙",
        "Cmd+C 应只复制选中的单元格，实际 {copied:?}"
    );
    // 剪切不该删掉表格内容，只复制。
    let (_, cut) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
    assert_eq!(cut, "甲\t乙", "Cmd+X 应退化成复制，实际 {cut:?}");
    assert!(
        app.doc.source().contains("甲") && app.doc.source().contains("乙"),
        "表格单元格选区不该改动文档：{:?}",
        app.doc.source()
    );

    // 拖出表格边界：整张表进跨块选区（要连着上下文一起选时靠它）。
    app.editor.table_sel = None;
    let out = find("乙") + egui::vec2(3.0, 200.0);
    drag_select(&ctx, &mut app, &mut frame, start, out);
    let len = app.doc.blocks[0].plain().chars().count();
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 0, 0, len)),
        "拖出表格后应把整张表交给跨块选区"
    );
    assert!(app.editor.table_sel.is_none(), "两套选区不能同时存在");
}

/// 回归：点表格工具条的「删除表格」必须先弹确认窗；取消不删，确认才删。
#[test]
fn table_delete_button_asks_for_confirmation() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("| 名称 | 说明 |\n| --- | --- |\n| 甲 | 乙 |", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos + egui::vec2(3.0, 5.0)),
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame(ctx, app, frame, vec![]);
        };

    // 1) 点「删除表格」→ 弹出确认窗，表格还在。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let del = find(&shapes, "删除表格").expect("编辑态表格应有「删除表格」按钮");
    click(&ctx, &mut app, &mut frame, del);
    assert_eq!(app.table_delete_confirm, Some(0), "应进入待确认状态");
    assert!(
        matches!(app.doc.blocks[0], crate::ast::Block::Table { .. }),
        "弹窗阶段不能删除表格"
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(find(&shapes, "确定删除").is_some(), "应显示确认弹窗");

    // 2) 取消：表格保留。
    let cancel = find(&shapes, "取消").expect("确认窗应有取消按钮");
    click(&ctx, &mut app, &mut frame, cancel);
    assert_eq!(app.table_delete_confirm, None);
    assert!(
        matches!(app.doc.blocks[0], crate::ast::Block::Table { .. }),
        "取消后表格应保留"
    );

    // 3) 再次点击并确认：表格变成空段落。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let del = find(&shapes, "删除表格").expect("删除表格按钮");
    click(&ctx, &mut app, &mut frame, del);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let confirm = find(&shapes, "确定删除").expect("确认按钮");
    click(&ctx, &mut app, &mut frame, confirm);
    assert_eq!(app.table_delete_confirm, None);
    assert!(
        !matches!(app.doc.blocks[0], crate::ast::Block::Table { .. }),
        "确认后表格应被删除：{:?}",
        app.doc.blocks[0].source()
    );
}

/// 回归：在引用里插入代码块后，点代码块的功能栏下方留白/分隔线也要能开始写代码。
/// 以前这类点击会被当成「点空白」，把光标甩到文档末尾，看起来像代码块不能编辑。
#[test]
fn click_quoted_code_padding_focuses_code_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("> 第一行\n> 第二行", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeBlock, &ctx);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 1, "插入后代码块应为活动块");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let combo = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "纯文本" => Some(t.pos),
            _ => None,
        })
        .expect("代码块应显示语言下拉");
    // 功能栏下方 25px：面板内、代码文本行上方的留白/分隔线区域。
    let p = combo + egui::vec2(60.0, 25.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, true)]);
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 1, "点代码块留白不应把光标甩到别的块");
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0, 1))),
        "点代码块留白应聚焦代码编辑框"
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("x".into())],
    );
    let blocks: Vec<String> = app
        .doc
        .blocks
        .iter()
        .map(|b| b.source().to_string())
        .collect();
    assert!(blocks[1].contains('x'), "输入应进入代码块：{blocks:?}");
    assert!(!blocks[2].contains('x'), "不应写进后面的引用行：{blocks:?}");
}

/// 回归：插入空代码块 → 点别处让它变成渲染态 → 再点代码区空白处，
/// 必须进入编辑并能输入。以前空代码块只把文字 label 当点击区，
/// 空白处命不中，active/focus 都不变，看起来就是「代码块不能输入」。
#[test]
fn clicking_rendered_empty_code_block_enters_edit() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("上面段落", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeBlock, &ctx);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos + egui::vec2(3.0, 5.0)),
            _ => None,
        })
    };
    // 点回上面的段落，让代码块退出编辑态（变成渲染态）。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let para = find(&shapes, "上面段落").expect("段落");
    for ev in [
        vec![egui::Event::PointerMoved(para)],
        vec![pointer_button(para, true)],
        vec![pointer_button(para, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 0);

    // 渲染态代码块的代码区留白（功能栏下方偏左）：点它应重新进入编辑。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let copy = find(&shapes, "复制").expect("渲染态复制按钮");
    let p = copy + egui::vec2(-120.0, 30.0);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 1, "点空代码块应进入编辑");
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0, 1))),
        "应聚焦代码编辑框"
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("x".into())],
    );
    let blocks: Vec<String> = app
        .doc
        .blocks
        .iter()
        .map(|b| b.source().to_string())
        .collect();
    assert!(blocks[1].contains('x'), "输入应进入代码块：{blocks:?}");
}

/// 回归：拖选正文后按工具条上的按钮（按住、轻微移动），选区必须保持不变。
/// 以前工具条坐标会被钳进视口，点「引用」时选区终点被改到工具条正下方
/// 那一行的字符，看起来就是「选区突然变成一大片」。
#[test]
fn toolbar_press_does_not_change_selection() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字\n\n第二段文字", None);
    app.home = false;
    app.editor.active = 1;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    // 在第一段（渲染态）里拖选一段文字。
    let text = find(&shapes, "第一段文字").expect("第一段");
    let p1 = text + egui::vec2(2.0, 8.0);
    let p2 = text + egui::vec2(40.0, 8.0);
    for ev in [
        vec![egui::Event::PointerMoved(p1)],
        vec![pointer_button(p1, true)],
        vec![egui::Event::PointerMoved(p2)],
        vec![pointer_button(p2, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let selected = app.editor.cross_sel.expect("应当有拖选选区");
    assert!(selected.3 > selected.1, "拖选不能是空选区：{selected:?}");

    // 按在工具条「引用」按钮上并轻微移动：选区不能被改写。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let quote = find(&shapes, "引用").expect("引用按钮");
    let p = quote + egui::vec2(8.0, 5.0);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![egui::Event::PointerMoved(p + egui::vec2(10.0, 0.0))],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.editor.cross_sel,
        Some(selected),
        "按工具条不能改变正文选区"
    );
}

/// 回归：刚插入空代码块、还没输入任何字时，鼠标移开再点代码区空白处
/// 也要能继续输入（不能因为「点击区只是文字宽度」而点不中）。
#[test]
fn moving_away_and_reclicking_empty_code_block_keeps_editing() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("段落", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeBlock, &ctx);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 鼠标离开代码块（只移动，不点击）。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(900.0, 500.0))],
    );
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let combo = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "纯文本" => Some(t.pos),
            _ => None,
        })
        .expect("代码块语言下拉");
    // 语言下拉右侧下方的代码区留白。
    let p = combo + egui::vec2(100.0, 45.0);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 1);
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::unique(("block_edit", 0, 1))),
        "点回代码区应重新聚焦"
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("x".into())],
    );
    let blocks: Vec<String> = app
        .doc
        .blocks
        .iter()
        .map(|b| b.source().to_string())
        .collect();
    assert!(blocks[1].contains('x'), "输入应进入代码块：{blocks:?}");
}

/// 代码组：插入后默认 Java / Python 两个标签，切换标签后各写各的代码，
/// 两份代码互不覆盖；源码是规范的四反引号围栏格式。
#[test]
fn code_group_inserts_and_switches_tabs() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("段落", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeGroup, &ctx);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    match &app.doc.blocks[1] {
        crate::ast::Block::CodeGroup { items, .. } => {
            assert_eq!(items.len(), 2, "默认两个标签");
            assert_eq!(items[0].lang, "java");
            assert_eq!(items[1].lang, "python");
        }
        other => panic!("应插入代码组：{other:?}"),
    }

    // 在 Java 标签下输入。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("int a = 1;".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let src = app.doc.blocks[1].source().to_string();
    assert!(src.contains("int a = 1;"), "Java 代码应写回：{src}");

    // 点 Python 标签切换，再输入 Python 代码。
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let py = find(&shapes, "python").expect("代码组应有 python 标签");
    let p = py + egui::vec2(5.0, 5.0);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.group_tab(1), 1, "应切到 python 标签");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("a = 1".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let src = app.doc.blocks[1].source().to_string();
    assert!(src.contains("int a = 1;"), "切换后 Java 代码不能丢：{src}");
    assert!(src.contains("a = 1"), "Python 代码应写回：{src}");
    assert!(src.starts_with("````code-group"), "{src}");
    assert!(
        src.contains("```java") && src.contains("```python"),
        "{src}"
    );
}

/// 渲染态代码组：点标签只切换显示的语言，不进入编辑态。
#[test]
fn rendered_code_group_tab_switches_displayed_language() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("段落", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeGroup, &ctx);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("int a = 1;".into())],
    );
    // 切换标签写入 Python 代码。
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let py = find(&shapes, "python").expect("python 标签");
    let p = py + egui::vec2(5.0, 5.0);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    // 等两帧让切标签后的焦点请求生效，再输入。
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.group_tab(1), 1, "应切到 python 标签");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("a = 1".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 点回上面的段落，让代码组进入渲染态。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let para = text_center(&shapes, "段落").expect("段落");
    for ev in [
        vec![egui::Event::PointerMoved(para)],
        vec![pointer_button(para, true)],
        vec![pointer_button(para, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 0, "代码组应变成渲染态");

    // 渲染态默认显示 Python（上次停留的标签），点 Java 切回。
    let has = |shapes: &[egui::epaint::ClippedShape], needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has(&shapes, "a = 1"), "渲染态应显示 python 代码");
    let java = find(&shapes, "java").expect("java 标签");
    let p = java + egui::vec2(5.0, 5.0);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.group_tab(1), 0, "点标签应切到 java");
    assert_eq!(app.editor.active, 0, "点标签不应进入编辑态");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(has(&shapes, "int a = 1;"), "渲染态应显示 java 代码");
}

/// 代码组的按钮：复制只复制当前标签的代码；折叠/展开、删除（带确认）与代码块一致。
#[test]
fn code_group_copy_fold_and_delete_buttons() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("段落", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeGroup, &ctx);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("int a = 1;".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };

    // 1) 复制：编辑态点「复制」，剪贴板只拿到当前标签（java）的代码。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let copy = find(&shapes, "复制").expect("编辑态应有复制按钮");
    let p = copy + egui::vec2(5.0, 5.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, true)]);
    let (_, copied) =
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(copied, "int a = 1;", "复制应只复制当前标签的代码");

    // 2) 折叠：点「折叠」后块进入折叠态，按钮变成「展开」；再点展开恢复。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let fold = find(&shapes, "折叠").expect("应有折叠按钮");
    click(&ctx, &mut app, &mut frame, fold + egui::vec2(5.0, 5.0));
    assert!(app.editor.folded.contains(&1), "折叠状态应记录在代码组上");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(find(&shapes, "已折叠").is_some() || find(&shapes, "展开").is_some());
    let unfold = find(&shapes, "展开").expect("折叠后应显示展开按钮");
    click(&ctx, &mut app, &mut frame, unfold + egui::vec2(5.0, 5.0));
    assert!(!app.editor.folded.contains(&1), "展开后应移除折叠状态");

    // 3) 删除：先取消，再确认删除。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let del = find(&shapes, "删除").expect("应有删除按钮");
    click(&ctx, &mut app, &mut frame, del + egui::vec2(5.0, 5.0));
    assert_eq!(app.code_delete_confirm, Some(1), "应弹出删除确认");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let cancel = find(&shapes, "取消").expect("确认窗应有取消");
    click(&ctx, &mut app, &mut frame, cancel + egui::vec2(3.0, 3.0));
    assert_eq!(app.code_delete_confirm, None);
    assert!(
        matches!(app.doc.blocks[1], crate::ast::Block::CodeGroup { .. }),
        "取消后代码组应保留"
    );

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let del = find(&shapes, "删除").expect("删除按钮");
    click(&ctx, &mut app, &mut frame, del + egui::vec2(5.0, 5.0));
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let confirm = find(&shapes, "确定删除").expect("确认按钮");
    click(&ctx, &mut app, &mut frame, confirm + egui::vec2(3.0, 3.0));
    assert_eq!(
        app.doc.blocks.len(),
        1,
        "确认后代码组应整块删除：{:?}",
        app.doc.source()
    );
}

/// 代码组的语言下拉：改的是当前标签的语言，tab 标签与源码围栏同步更新。
#[test]
fn code_group_language_combo_changes_active_tab() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("段落", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeGroup, &ctx);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 点回段落，让代码组进入渲染态（语言下拉在渲染态标题栏里）。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let para = text_center(&shapes, "段落").expect("段落");
    for ev in [
        vec![egui::Event::PointerMoved(para)],
        vec![pointer_button(para, true)],
        vec![pointer_button(para, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 0);

    // 从测试钩子取语言下拉按钮矩形（并行测试时只取本线程的记录）。
    crate::render::COMBO_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let me = std::thread::current().id();
    let (rect, popup_id, ..) = *crate::render::COMBO_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.4 == me)
        .expect("渲染态代码组应有语言下拉");
    // 语言下拉有 460+ 行，靠滚动定位某一行太脆：先往搜索框塞关键词，
    // 列表只剩命中项。过滤串存在下拉自己的临时内存里，键与 language_combo 一致。
    ctx.memory_mut(|m| {
        m.data.insert_temp(
            egui::Id::unique(("code_group_lang", 1)).with("filter"),
            "flutter".to_string(),
        )
    });
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::PointerMoved(rect.center()),
            pointer_button(rect.center(), true),
        ],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(rect.center(), false)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        egui::Popup::is_id_open(&ctx, popup_id),
        "语言下拉弹层应打开"
    );

    // 搜「flutter」后列表里只剩这一行（别名各自成项），点它就把围栏写成 ```flutter。
    // 弹层里的搜索框也渲染同样的关键词文字，列表项在它之后绘制，所以取最后一个匹配。
    let find_last = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().rev().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let c = find_last(&shapes, "flutter").expect("弹层里应有 flutter 这一行");
    let p = c + egui::vec2(3.0, 3.0);
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    match &app.doc.blocks[1] {
        crate::ast::Block::CodeGroup { items, .. } => {
            assert_eq!(
                items[0].lang, "flutter",
                "java 标签应改成 flutter：{items:?}"
            );
            assert_eq!(items[1].lang, "python", "其它标签不受影响：{items:?}");
        }
        other => panic!("代码组应保留：{other:?}"),
    }
    assert!(
        app.doc.blocks[1].source().contains("```flutter"),
        "源码围栏应更新"
    );
    // flutter 是 dart 的别名写法：围栏里是 flutter，高亮仍按 dart 走
    assert_eq!(
        crate::theme::lang_family("flutter"),
        crate::theme::lang_family("dart"),
        "别名写法的高亮应与规范名等价"
    );
}

/// 代码组标签的增删：编辑态与渲染态都能「+」新增、「−」删除当前标签，
/// 至少保留一个；删减时其它标签的代码不受影响。
#[test]
fn code_group_add_and_remove_tabs() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("段落", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    app.execute(Command::CodeGroup, &ctx);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("int a = 1;".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 工具条/标签栏也有 "+"，代码组标题栏的按钮是最靠后的那个。
    let find_last = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().rev().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    let find_full = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    let tabs = |app: &MarkdApp| -> Vec<(String, String)> {
        match &app.doc.blocks[1] {
            crate::ast::Block::CodeGroup { items, .. } => items
                .iter()
                .map(|i| (i.lang.clone(), i.code.clone()))
                .collect(),
            other => panic!("代码组应保留：{other:?}"),
        }
    };

    // 1) 编辑态点「+」：变成三个标签，自动切到新标签并可输入。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let plus = find_last(&shapes, "+").expect("代码组应有新增标签按钮");
    click(&ctx, &mut app, &mut frame, plus + egui::vec2(5.0, 5.0));
    assert_eq!(tabs(&app).len(), 3, "应新增一个标签");
    assert_eq!(app.editor.group_tab(1), 2, "应自动切到新标签");
    assert_eq!(tabs(&app)[0].1, "int a = 1;", "原有 Java 代码不能丢");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("print(1)".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(tabs(&app)[2].1, "print(1)", "新标签可正常输入");

    // 2) 编辑态点「−」：删掉当前（第三个）标签，前两个保留。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let minus = find_full(&shapes, "−").expect("应有删除标签按钮");
    click(&ctx, &mut app, &mut frame, minus + egui::vec2(5.0, 5.0));
    let t = tabs(&app);
    assert_eq!(t.len(), 2, "应删除当前标签：{t:?}");
    assert_eq!(t[0], ("java".to_string(), "int a = 1;".to_string()));
    assert_eq!(t[1].0, "python", "其它标签保持原样：{t:?}");
    assert_eq!(app.editor.group_tab(1), 1, "删除后切到相邻标签");

    // 3) 渲染态点「+」：新增后直接进入编辑。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let para = text_center(&shapes, "段落").expect("段落");
    for ev in [
        vec![egui::Event::PointerMoved(para)],
        vec![pointer_button(para, true)],
        vec![pointer_button(para, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 0);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let plus = find_last(&shapes, "+").expect("渲染态代码组应有新增按钮");
    click(&ctx, &mut app, &mut frame, plus + egui::vec2(5.0, 5.0));
    assert_eq!(tabs(&app).len(), 3, "渲染态也应能新增标签");
    assert_eq!(app.editor.active, 1, "新增后应进入编辑");
    assert_eq!(app.editor.group_tab(1), 2);

    // 4) 连续「−」到只剩一个：再点不再删除（按钮已禁用）。
    for expected in [2usize, 1] {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let minus = find_full(&shapes, "−").expect("删除标签按钮");
        click(&ctx, &mut app, &mut frame, minus + egui::vec2(5.0, 5.0));
        assert_eq!(tabs(&app).len(), expected, "应删到 {expected} 个标签");
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    if let Some(minus) = find_full(&shapes, "−") {
        click(&ctx, &mut app, &mut frame, minus + egui::vec2(5.0, 5.0));
    }
    assert_eq!(tabs(&app).len(), 1, "至少保留一个标签");
    assert_eq!(tabs(&app)[0].0, "java", "保留的应是 Java");
}
/// 回归：引用按钮点一次就生效。
/// 1) 按下到松开鼠标轻微抖动（7px）仍算点击（以前会被当成拖动，要点两次）；
/// 2) 双击引用按钮只加一次引用（第二击不再立刻取消掉第一击）。
#[test]
fn quote_button_single_click_survives_jitter_and_double_click() {
    let setup = || {
        let ctx = egui::Context::default();
        // 与打包应用保持一致：放宽点击判定（见 MarkdApp::new）。
        ctx.memory_mut(|m| {
            let o = &mut m.options.input_options;
            o.max_click_dist = 10.0;
            o.max_click_duration = 1.5;
        });
        let mut app = test_app();
        let frame = eframe::Frame::_new_kittest();
        app.doc = Document::new("第一段文字\n\n第二段文字", None);
        app.home = false;
        app.editor.active = 0;
        (ctx, app, frame)
    };
    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
            _ => None,
        })
    };

    // 1) 轻微抖动的一次点击：引号应立刻加上。
    {
        let (ctx, mut app, mut frame) = setup();
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let p = find(&shapes, "引用").expect("引用按钮") + egui::vec2(5.0, 5.0);
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(p)],
        );
        run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, true)]);
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(p + egui::vec2(7.0, 0.0))],
        );
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(p + egui::vec2(7.0, 0.0), false)],
        );
        for _ in 0..2 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        assert_eq!(
            app.doc.blocks[0].source(),
            "> 第一段文字",
            "轻微抖动的单击也应生效"
        );
    }

    // 2) 双击：第一次已经加上引用，第二击不能把它取消。
    {
        let (ctx, mut app, mut frame) = setup();
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let p = find(&shapes, "引用").expect("引用按钮") + egui::vec2(5.0, 5.0);
        for _ in 0..2 {
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(p)],
            );
            run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, true)]);
            run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
        }
        for _ in 0..2 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        assert_eq!(
            app.doc.blocks[0].source(),
            "> 第一段文字",
            "双击引用按钮不应互相抵消"
        );
    }
}

/// Mermaid 下拉：覆盖全部 24 种常用图类型，每个模板都是合法的 mermaid 围栏，
/// 且插入后能解析成单个图表块（而不是普通代码块）。
#[test]
fn mermaid_templates_cover_all_types() {
    for need in [
        "流程图",
        "时序图",
        "类图",
        "状态图",
        "ER 图",
        "甘特图",
        "饼图",
        "旅程图",
        "Git 图",
        "思维导图",
        "时间线",
        "象限图",
        "XY 图表",
        "雷达图",
        "桑基图",
        "矩形树图",
        "C4 上下文图",
        "块图",
        "需求图",
        "数据包图",
        "看板",
        "泳道图",
        "Cynefin 图",
        "铁路图",
    ] {
        assert!(
            super::menu::MERMAID_TEMPLATES
                .iter()
                .any(|(l, _)| *l == need),
            "缺少图类型：{need}"
        );
    }
    for (label, tpl) in super::menu::MERMAID_TEMPLATES {
        assert!(
            tpl.starts_with("```mermaid\n") && tpl.ends_with("```"),
            "{label} 模板应是闭合的 mermaid 围栏：{tpl}"
        );
        let body = tpl
            .trim_start_matches("```mermaid\n")
            .trim_end_matches("```")
            .trim();
        let first = body.lines().next().unwrap_or_default();
        assert!(
            !first.is_empty() && !first.starts_with(' '),
            "{label} 首行应是图类型：{first:?}"
        );
        let doc = Document::new(tpl, None);
        assert_eq!(
            doc.blocks.len(),
            1,
            "{label} 应解析为单块：{:?}",
            doc.blocks
        );
        assert!(
            matches!(doc.blocks[0], crate::ast::Block::Diagram { .. }),
            "{label} 应解析为图表块，实际 {:?}",
            doc.blocks[0]
        );
    }
}

/// 取编辑区里（y > min_y）第一处包含 `key` 的文字形状，返回 (落点, galley)。
fn editor_galley<'a>(
    shapes: &'a [egui::epaint::ClippedShape],
    key: &str,
    min_y: f32,
) -> (egui::Pos2, &'a egui::Galley) {
    shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(key) && t.pos.y > min_y => {
                Some((t.pos, &*t.galley))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("编辑区里未渲染「{key}」"))
}

/// galley 里 `key` 首字符的下标。
fn char_index_of(g: &egui::Galley, key: &str) -> usize {
    let text = g.text();
    let byte = text
        .find(key)
        .unwrap_or_else(|| panic!("galley 里没有「{key}」"));
    text[..byte].chars().count()
}

/// 第 ch 个插入点的屏幕坐标。
fn point_at(shapes: &[egui::epaint::ClippedShape], key: &str, min_y: f32, ch: usize) -> egui::Pos2 {
    let (origin, g) = editor_galley(shapes, key, min_y);
    let r = g.pos_from_cursor(egui::text::CCursor::new(ch.min(g.text().chars().count())));
    origin + r.center().to_vec2()
}

/// 按 `key` 首字符偏移 k 个字符处的插入点（用来把指针精确落在某个词上）。
fn point_of_key(
    shapes: &[egui::epaint::ClippedShape],
    key: &str,
    min_y: f32,
    k: usize,
) -> egui::Pos2 {
    let (origin, g) = editor_galley(shapes, key, min_y);
    let idx = char_index_of(g, key) + k;
    let r = g.pos_from_cursor(egui::text::CCursor::new(idx.min(g.text().chars().count())));
    origin + r.center().to_vec2()
}

/// 逐帧细粒度拖动（每 8px 一步），比 `drag_select` 的三点式更接近真实鼠标。
fn drag_select_fine(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    start: egui::Pos2,
    end: egui::Pos2,
) {
    run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(start)]);
    run_real_frame(ctx, app, frame, vec![pointer_button(start, true)]);
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let steps = ((dx.hypot(dy) / 8.0).ceil() as usize).max(1);
    for k in 1..=steps {
        let t = k as f32 / steps as f32;
        run_real_frame(
            ctx,
            app,
            frame,
            vec![egui::Event::PointerMoved(egui::pos2(
                start.x + dx * t,
                start.y + dy * t,
            ))],
        );
    }
    run_real_frame(ctx, app, frame, vec![pointer_button(end, false)]);
}

/// 用户反馈①：段落里有行内代码时拖不动。活动块含 `code_block`，
/// 从段首拖到段末，选中文字必须等于整段可见文本。
#[test]
fn drag_inside_active_paragraph_with_inline_code_selects_exact() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("前缀 `code_block` 后缀文字内容\n\n下面一段文字", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (_, g) = editor_galley(&shapes, "code_block", EDITOR_TOP);
    let n = g.text().chars().count();
    let start = point_at(&shapes, "code_block", EDITOR_TOP, 0);
    let end = point_at(&shapes, "code_block", EDITOR_TOP, n);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app
        .editor
        .cross_sel
        .expect("活动块内含行内代码应能拖选出选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    let want = app.doc.blocks[0].plain();
    assert_eq!(
        got.replace(' ', "").replace('_', ""),
        want.replace(' ', "").replace('_', ""),
        "拖到段末应选中整段可见文字，实际选区 {sel:?}（{got:?} vs {want:?}）"
    );
}

/// 用户反馈②：上面是标题、下面是含行内代码的段落，从标题拖进段落要选全。
#[test]
fn drag_heading_into_paragraph_with_inline_code_selects_exact() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "# 标题文字\n\n段落里有 `inline_code` 后面的话也要一起选中\n\n第三段",
        None,
    );
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_at(&shapes, "标题文字", EDITOR_TOP, 0);
    let end = {
        let (_, g) = editor_galley(&shapes, "inline_code", EDITOR_TOP);
        point_at(&shapes, "inline_code", EDITOR_TOP, g.text().chars().count())
    };
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("标题→含行内代码段落应建立选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    let want = app.doc.blocks[2].plain();
    assert!(
        got.replace(' ', "").contains(&want.replace(' ', "")),
        "段落应整段选中，实际选区 {sel:?} 文本 {got:?}，应为 {want:?}"
    );
    assert!(got.contains("标题文字"), "标题文字应在选区内，实际 {got:?}");
}

/// 用户反馈③：按下点正好落在行内代码的字符上，再往下拖到下一段末尾。
#[test]
fn drag_started_on_inline_code_chip_selects_next_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "第一段带 `some_code` 的文字内容\n\n第二段普通文字内容",
        None,
    );
    app.home = false;
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_of_key(&shapes, "some_code", EDITOR_TOP, 3);
    let end = {
        let (_, g) = editor_galley(&shapes, "第二段普通文字", EDITOR_TOP);
        point_at(
            &shapes,
            "第二段普通文字",
            EDITOR_TOP,
            g.text().chars().count(),
        )
    };
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("从行内代码片上起拖应建立选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    assert!(
        got.contains("第二段普通文字内容"),
        "终点段应整段选中，实际选区 {sel:?} 文本 {got:?}"
    );
    assert!(
        got.contains("some_code") || got.contains("的文字内容"),
        "起点段代码片之后的文字应进入选区，实际 {got:?}"
    );
}

/// 反向拖选终点落在行内代码上：终点字符要按「所见文本」换算，不能偏。
#[test]
fn drag_ending_on_inline_code_maps_to_visible_index() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "第一段普通文字内容\n\n第二段带 `some_code` 的文字内容",
        None,
    );
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_at(&shapes, "第一段普通文字", EDITOR_TOP, 0);
    // 终点精确落在代码片中间（渲染态 galley 无隐藏标记，字符下标即可见下标）
    let end = point_of_key(&shapes, "some_code", EDITOR_TOP, 4);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("拖到行内代码处应建立选区");
    assert_eq!(
        sel.0.max(sel.2),
        2,
        "终点块应是含行内代码的段落，实际 {sel:?}"
    );
    let plain2 = app.doc.blocks[2].plain();
    let ec = if sel.2 == 2 { sel.3 } else { sel.1 };
    let upto: String = plain2
        .chars()
        .take(ec.min(plain2.chars().count()))
        .collect();
    assert!(
        upto.contains("第二段带") && upto.contains("some"),
        "终点应落在代码片内部（可见文本口径），实际 ec={ec} 前缀 {upto:?}"
    );
    assert!(!upto.contains('_'), "终点不应越过代码片，实际 {upto:?}");
}

/// 拖选路径形态。
#[derive(Copy, Clone, Debug)]
enum PathStyle {
    Fine,       // 每 8px 一步
    Coarse,     // 按下 → 中点 → 终点（旧三点式）
    Fast,       // 两大跳（真实快速甩鼠标）
    LShaped,    // 先竖直再水平（用户斜着拖出块外）
    LeftMargin, // 走左侧留白（x 比文字左缘更偏左）
    RightBlank, // 终点落在文字右侧空白
}

/// 按形态执行一次拖动。
fn drag_with_style(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    start: egui::Pos2,
    end: egui::Pos2,
    style: PathStyle,
) {
    let move_to =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
        };
    run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(start)]);
    run_real_frame(ctx, app, frame, vec![pointer_button(start, true)]);
    let put =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            move_to(ctx, app, frame, p);
        };
    match style {
        PathStyle::Fine => {
            let dx = end.x - start.x;
            let dy = end.y - start.y;
            let steps = ((dx.hypot(dy) / 8.0).ceil() as usize).max(1);
            for k in 1..=steps {
                let t = k as f32 / steps as f32;
                put(
                    ctx,
                    app,
                    frame,
                    egui::pos2(start.x + dx * t, start.y + dy * t),
                );
            }
        }
        PathStyle::Coarse => {
            put(
                ctx,
                app,
                frame,
                egui::pos2(start.x, (start.y + end.y) / 2.0),
            );
            put(ctx, app, frame, end);
        }
        PathStyle::Fast => {
            put(
                ctx,
                app,
                frame,
                egui::pos2(start.x + (end.x - start.x) * 0.6, start.y),
            );
            put(ctx, app, frame, end);
        }
        PathStyle::LShaped => {
            put(ctx, app, frame, egui::pos2(start.x, end.y));
            put(ctx, app, frame, end);
        }
        PathStyle::LeftMargin => {
            let left = egui::pos2(start.x - 24.0, (start.y + end.y) * 0.5);
            put(ctx, app, frame, left);
            put(ctx, app, frame, egui::pos2(left.x, end.y));
            put(ctx, app, frame, end);
        }
        PathStyle::RightBlank => {
            put(ctx, app, frame, egui::pos2(end.x + 120.0, end.y));
        }
    }
    let last = match style {
        PathStyle::RightBlank => egui::pos2(end.x + 120.0, end.y),
        _ => end,
    };
    run_real_frame(ctx, app, frame, vec![pointer_button(last, false)]);
    for _ in 0..2 {
        run_real_frame(ctx, app, frame, vec![]);
    }
}

/// 穷举扫描：各种块类型 × 各种路径形态 × 各种活动块位置，
/// 把「拖不出选区」或「只选中一部分」的组合全部列出来。
#[test]
fn drag_path_sweep_finds_no_stuck_selections() {
    let docs = [
        (
            "纯段落+标题",
            "# 标题文字在这里\n\n下面是一段普通文字，用来做拖拽的终点区域。\n\n第三段文字内容。",
        ),
        (
            "行内代码段落",
            "第一段带 `some_code` 的文字内容在这里\n\n第二段带 `other_code` 的文字内容也在这里\n\n第三段收尾",
        ),
        (
            "加粗与链接",
            "**粗体文字** 与 [链接文字](https://e.com) 的段落内容\n\n后面一段普通文字内容用来当终点",
        ),
        (
            "标题+列表",
            "# 列表之上的标题\n\n- 列表项一内容\n- 列表项二内容\n\n列表之后的段落。",
        ),
        (
            "引用与代码块",
            "> 引用文字内容在这里。\n\n```rust\nfn main() {}\n```\n\n代码块之后的段落文字。",
        ),
        (
            "行内公式",
            "前 $x^2 + y^2$ 后的段落文字内容\n\n第二段普通文字内容在这里。",
        ),
        (
            "表格与任务",
            "| 甲列 | 乙列 |\n|:--|--:|\n| 一 | 二 |\n\n- [ ] 任务项内容\n- [x] 已完成项\n\n表格之后的段落。",
        ),
    ];
    let styles = [
        PathStyle::Fine,
        PathStyle::Coarse,
        PathStyle::Fast,
        PathStyle::LShaped,
        PathStyle::LeftMargin,
        PathStyle::RightBlank,
    ];
    let mut bad: Vec<String> = Vec::new();
    for (name, src) in docs {
        for style in styles {
            for active in [0usize, 2, 4] {
                let ctx = egui::Context::default();
                let mut app = test_app();
                let mut frame = eframe::Frame::_new_kittest();
                app.doc = Document::new(src, None);
                app.home = false;
                app.editor.active = active.min(app.doc.blocks.len() - 1);
                for _ in 0..3 {
                    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
                }
                let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
                // 起点取第一个有文字的块首字，终点取最后一个有文字的块末字之后。
                let firsts = [
                    "标题文字在这里",
                    "第一段带",
                    "粗体文字",
                    "列表之上的标题",
                    "引用文字内容",
                    "前 ",
                    "甲列",
                ];
                let lasts = [
                    "第三段文字内容",
                    "第三段收尾",
                    "后面一段普通文字",
                    "列表之后的段落",
                    "代码块之后的段落",
                    "第二段普通文字",
                    "表格之后的段落",
                ];
                let key0 = firsts.iter().copied().find(|k| shapes.iter().any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains(k) && t.pos.y > EDITOR_TOP)));
                let key1 = lasts.iter().copied().find(|k| shapes.iter().any(|cs| matches!(&cs.shape, egui::Shape::Text(t) if t.galley.text().contains(k) && t.pos.y > EDITOR_TOP)));
                let (Some(k0), Some(k1)) = (key0, key1) else {
                    bad.push(format!(
                        "{name}｜{style:?}｜active={active}：起点/终点文字没渲染出来"
                    ));
                    continue;
                };
                let start = point_at(&shapes, k0, EDITOR_TOP, 0);
                let (_, g) = editor_galley(&shapes, k1, EDITOR_TOP);
                let end = point_at(&shapes, k1, EDITOR_TOP, g.text().chars().count());
                drag_with_style(&ctx, &mut app, &mut frame, start, end, style);
                let Some(sel) = app.editor.cross_sel else {
                    bad.push(format!("{name}｜{style:?}｜active={active}：拖不出选区"));
                    continue;
                };
                let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
                let want = crate::editor::cross_sel_text(
                    &app.doc,
                    Some((0, 0, app.doc.blocks.len() - 1, usize::MAX)),
                )
                .unwrap_or_default();
                let sg: String = got.chars().filter(|c| !c.is_whitespace()).collect();
                let sw: String = want.chars().filter(|c| !c.is_whitespace()).collect();
                if sg != sw {
                    // 报出第一段没进选区的内容，便于定位是哪一块漏了。
                    let mut tail = String::new();
                    for w in sw.split_inclusive(|c: char| c == '。' || c == '\n') {
                        if !sg.contains(&w[..w.len().min(6)]) {
                            tail.push_str(w);
                        }
                    }
                    bad.push(format!(
                        "{name}｜{style:?}｜active={active}：只选中一部分（选区 {sel:?}）漏：{}",
                        if tail.is_empty() {
                            "（内容顺序或末尾差异）".to_string()
                        } else {
                            tail
                        }
                    ));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "拖选扫描发现 {} 个未通过组合：\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// 诊断：表格起拖 + L 形路径，逐帧打印锚点与选区。
#[test]
fn diag_table_lshaped_anchor() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "| 甲列 | 乙列 |\n|:--|--:|\n| 一 | 二 |\n\n- [ ] 任务项内容\n- [x] 已完成项\n\n表格之后的段落。",
        None,
    );
    app.home = false;
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_at(&shapes, "甲列", EDITOR_TOP, 0);
    let (_, g) = editor_galley(&shapes, "表格之后的段落", EDITOR_TOP);
    let end = point_at(
        &shapes,
        "表格之后的段落",
        EDITOR_TOP,
        g.text().chars().count(),
    );
    println!(
        "诊断 start={start:?} end={end:?} 块数={}",
        app.doc.blocks.len()
    );
    for i in 0..app.doc.blocks.len() {
        println!("  块 {i}: plain={:?}", app.doc.blocks[i].plain());
    }
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(start, true)],
    );
    println!(
        "  按下后 cross_sel={:?} press_hit={:?}",
        app.editor.cross_sel, app.editor.press_hit
    );
    let mid = egui::pos2(start.x, end.y);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(mid)],
    );
    println!(
        "  竖直到 {mid:?} 后 cross_sel={:?} press_hit={:?}",
        app.editor.cross_sel, app.editor.press_hit
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(end)],
    );
    println!("  水平到终点后 cross_sel={:?}", app.editor.cross_sel);
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(end, false)]);
    println!("  松开后 cross_sel={:?}", app.editor.cross_sel);
    println!(
        "  文本 {:?}",
        crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel)
    );
}

/// 拖到「块内第 k 个字符」与「下一块首字」这类精确落点，选中文字必须逐字相等。
fn sweep_expect(doc: &Document, sel: Option<(usize, usize, usize, usize)>) -> String {
    let Some(sel) = sel else { return String::new() };
    crate::editor::cross_sel_text(doc, Some(sel)).unwrap_or_default()
}

/// 长文档 + 多行内标记混排：逐行、逐块拖选都不能漏。
#[test]
fn drag_sweep_multiline_and_marked_text_is_exact() {
    let long = "这一段足够长会自然换行到第二行甚至第三行，中间还夹着 `some_code`、**粗体文字**、\
                [一个链接](https://example.com) 以及行内公式 $x_i^2 + y_i^2$，后面继续补充内容：\
                水准测量在每个测段都要做前后视距差检核，超过限值就要重测；这里再写一些文字，\
                保证排版一定会折到第二行、第三行上去，这样拖选跨行时的端点才检验得出来。";
    let src = format!(
        "# 混排标题在上方\n\n{long}\n\n{long}\n\n> 引用同样带 `代码` 与 **粗体**，也要能整段拖选出来。\n\n\
         - 列表项里带 `代码` 的长文字，用来检查列表项作为端点时选区是否落全内容。\n- 第二个列表项文字。\n\n\
         结束段。"
    );
    let styles = [
        PathStyle::Fine,
        PathStyle::Coarse,
        PathStyle::Fast,
        PathStyle::LShaped,
        PathStyle::LeftMargin,
        PathStyle::RightBlank,
    ];
    let mut bad: Vec<String> = Vec::new();
    for style in styles {
        for active in [0usize, 2, 4, 8] {
            let ctx = egui::Context::default();
            let mut app = test_app();
            let mut frame = eframe::Frame::_new_kittest();
            app.doc = Document::new(&src, None);
            app.home = false;
            app.editor.active = active.min(app.doc.blocks.len() - 1);
            for _ in 0..3 {
                run_real_frame(&ctx, &mut app, &mut frame, vec![]);
            }
            let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
            let Some((_, g)) = shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text().contains("some_code") && t.pos.y > EDITOR_TOP =>
                {
                    Some((t.pos, &*t.galley))
                }
                _ => None,
            }) else {
                bad.push(format!("{style:?}｜active={active}：没渲染出混排段落"));
                continue;
            };
            let rows = g.rows.len();
            assert!(
                rows >= 2,
                "混排段落应换行，实际 {rows} 行（用例前提不成立）"
            );
            // 目标：从本段首字拖到「结束段」的最后一个字之后。
            let end_key = "结束段。";
            let (_, ge) = editor_galley(&shapes, end_key, EDITOR_TOP);
            // 起点取「混排段落第一个字」，与下面 want 从该块整块起算保持一致。
            let start = point_at(&shapes, "some_code", EDITOR_TOP, 0);
            let end = point_at(&shapes, end_key, EDITOR_TOP, ge.text().chars().count());
            drag_with_style(&ctx, &mut app, &mut frame, start, end, style);
            let got = sweep_expect(&app.doc, app.editor.cross_sel);
            let want = {
                let n = app.doc.blocks.len() - 1;
                let start_block = app
                    .doc
                    .blocks
                    .iter()
                    .position(|b| b.plain().contains("some_code"))
                    .expect("混排段落存在");
                let mut v: Vec<String> = Vec::new();
                for i in start_block..=n {
                    v.push(app.doc.blocks[i].plain());
                }
                v.join("\n\n")
            };
            let sg: String = got.chars().filter(|c| !c.is_whitespace()).collect();
            let sw: String = want.chars().filter(|c| !c.is_whitespace()).collect();
            if sg != sw {
                bad.push(format!(
                    "{style:?}｜active={active}｜起点段 {rows} 行：漏字（选区 {:?}）",
                    app.editor.cross_sel
                ));
            }
        }
    }
    assert!(bad.is_empty(), "混排长文拖选未通过：\n{}", bad.join("\n"));
}

/// 长文档（内容高于视口）：拖到视口之外要能自动滚动并一路选到底部块。
#[test]
fn drag_beyond_viewport_autoscrolls_to_bottom_block() {
    let mut src = String::new();
    for i in 0..40 {
        src.push_str(&format!(
            "第 {i} 段文字内容，带 `code_{i}` 的行内代码也一并排进去。\n\n"
        ));
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(&src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_of_key(&shapes, "code_0", EDITOR_TOP, 0);
    // 终点在视口外：按下后先滚一帧再落到视口底缘之外，靠越界自动滚动延伸。
    let below = egui::pos2(start.x + 40.0, 1400.0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(start, true)],
    );
    for k in 1..=20 {
        let p = egui::pos2(
            start.x + 40.0,
            start.y + (below.y - start.y) * k as f32 / 20.0,
        );
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(p)],
        );
    }
    // 停在视口之外持续滚动，直到内容不再移动（最多 120 帧）
    let mut last_sel_end = app.editor.cross_sel.map_or(0, |s| s.2);
    let mut still = 0;
    for _ in 0..120 {
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(below)],
        );
        let end = app.editor.cross_sel.map_or(0, |s| s.2.max(s.0));
        if end == last_sel_end {
            still += 1;
            if still >= 6 {
                break;
            }
        } else {
            still = 0;
            last_sel_end = end;
        }
    }
    let last = app.doc.blocks.len() - 1;
    // 松手前指针仍在视口外：按最后一次落点松手
    let p = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(below);
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    let sel = app.editor.cross_sel.unwrap_or((0, 0, 0, 0));
    assert!(
        sel.0.min(sel.2) == 0 && sel.0.max(sel.2) >= last - 2,
        "拖到视口外应自动滚动并选到文档末尾附近，实际选区 {sel:?}（末块 {last}）"
    );
    let got = sweep_expect(&app.doc, app.editor.cross_sel);
    assert!(
        got.contains("第 30 段") || got.contains("第 39 段"),
        "选区应包含视口外的段落文字，实际长度 {}",
        got.chars().count()
    );
}

/// 网格扫查用的文档集合：块类型尽量铺满（标题、段落、行内代码、加粗、链接、
/// 行内公式、图片、脚注、列表、任务项、有序列表、嵌套引用、代码块、表格、块级公式）。
const GRID_DOCS: [&str; 5] = [
    "# 网格扫查用的标题\n\n\
     带 `inline_code` 的段落文字内容，用来检查代码片附近的落点。\n\n\
     > 引用一行带 `code` 的文字内容。\n\n\
     - 列表项一内容带 `code`\n- 列表项二内容\n\n\
     ```rust\nfn grid() {}\n```\n\n\
     | 网格甲 | 网格乙 |\n|:--|--:|\n| 一 | 二 |\n\n\
     收尾段落文字内容在这里。",
    "# 带标记的标题\n\n\
     先看 `alpha_code` 与 **粗体文字** 再加 [一个链接](https://example.com) 后面的中文内容，\
     段落要足够长才会折行，第二行同样夹着 `beta_code` 与 **另一段粗体**，用来逐点验证归属。\n\n\
     前 $x_i^2 + y_i^2$ 后的行内公式段落文字内容。\n\n\
     ![配图说明](pics/notexist-9f3a.png)\n\n\
     尾注句子[^n1]与下一段。\n\n[^n1]: 网格用例的脚注内容文字。\n\n\
     收尾段落文字内容在这里。",
    "# 列表阶梯标题\n\n\
     - 任务项一内容带 `code`\n- [x] 已完成任务项内容\n\n\
     1. 有序项一内容\n2. 有序项二内容\n\n\
     > 引用第一层文字内容带 `code`。\n\n>> 引用第二层文字内容。\n\n\
     ```python\nprint('网格代码块内容')\n```\n\n\
     | 甲 | 乙 | 丙 |\n|:--|:-:|--:|\n| 1 | 2 | 3 |\n\n$$\nx^2+y^2=z^2\n$$\n\n\
     收尾段落文字内容在这里。",
    "# 段落与换行\n\n\
     一段非常长的中文正文，用来把段落撑到两三行，中间还要夹一个 `code_in_long_paragraph`\
     让代码片出现在行中与行首的位置上，看看拖选会不会漏掉后半截内容，因此继续补充文字\
     直到必然折行为止，最后一行只剩几个字。\n\n另一段普通文字内容。",
    // 用户截图那种多层嵌套列表：缩进越深、圆点与文字之间空隙越宽，
    // 左侧 -24px 采样必须照样锚定与延伸。
    "- 有哪些大模型应用开发框架呢\n  \
     - 截止到2025年7月26日，GitHub统计数据：\n    \
     - LangChain：这些工具里出现最早、最成熟的，适合复杂任务分解和单智能体应用\n      \
     - Llamalndex：专注于高效的索引和检索，适合 RAG 场景。\n        \
     - DeepSeek：注意不是Meta开发的，功能略少于LangChain，但核心功能都有。\n  \
     - [ ] 任务条目带 `code`，复选框左边也属于本行\n\
     收尾段落文字内容在这里。",
];

/// 指针网格扫查：在正文的每一个 y（含块内留白、块间空档、左侧缩进、右侧空白）
/// 落点都必须 ① 建立选区，② 终点块 = 产品本帧真实矩形里该行的归属块，
/// ③ 锚点与终点之间的所有内容块必须整块进选区（不允许「只选中一部分」）。
#[test]
fn drag_endpoint_grid_covers_every_pointer_row() {
    for src in GRID_DOCS {
        grid_sweep(src);
    }
}

fn grid_sweep(src: &str) {
    let offsets_x = [-24.0f32, 0.0, 60.0, 240.0, 520.0];
    let mut bad: Vec<String> = Vec::new();
    let mut samples = 0usize;
    for dx in offsets_x {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.doc = Document::new(src, None);
        app.home = false;
        app.editor.active = 0;
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let first_key = {
            let k: String = app.doc.blocks[0]
                .plain()
                .chars()
                .filter(|c| !c.is_whitespace())
                .take(8)
                .collect();
            if k.is_empty() {
                app.doc
                    .blocks
                    .iter()
                    .find_map(|b| {
                        let k: String = b
                            .plain()
                            .chars()
                            .filter(|c| !c.is_whitespace())
                            .take(8)
                            .collect();
                        (!k.is_empty()).then_some(k)
                    })
                    .expect("文档有可读块")
            } else {
                k
            }
        };
        let anchor = point_at(&shapes, &first_key, EDITOR_TOP, 0);
        // 本帧真实块矩形（含空白行——空行本身也是可选中、可停留的一行）。
        let rects: Vec<(usize, egui::Rect)> = app
            .editor
            .last_block_rects
            .iter()
            .map(|(i, r)| {
                (
                    *i,
                    egui::Rect::from_min_max(egui::pos2(r.0, r.1), egui::pos2(r.2, r.3)),
                )
            })
            .collect();
        assert!(
            rects.len() >= 4,
            "可见块太少，网格前提不成立：{}",
            rects.len()
        );
        let lo = rects
            .iter()
            .map(|(_, r)| r.top())
            .fold(f32::INFINITY, f32::min)
            - 4.0;
        let hi = rects.iter().map(|(_, r)| r.bottom()).fold(0.0f32, f32::max) + 4.0;
        let mut y = lo;
        while y <= hi {
            samples += 1;
            let px = anchor.x + dx;
            let expect = rects
                .iter()
                .find(|(_, r)| r.contains(egui::pos2(px, y)))
                .map(|(i, _)| *i)
                .unwrap_or_else(|| {
                    rects
                        .iter()
                        .min_by_key(|(_, r)| {
                            let d = if y < r.top() {
                                r.top() - y
                            } else if y > r.bottom() {
                                y - r.bottom()
                            } else {
                                0.0
                            };
                            (d * 1000.0) as i32
                        })
                        .map(|(i, _)| *i)
                        .unwrap_or(0)
                });
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(anchor)],
            );
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![pointer_button(anchor, true)],
            );
            // 先横着走 40px 保证被判定成拖动，再走向目标落点。
            let warm = egui::pos2(anchor.x + 40.0, anchor.y);
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(warm)],
            );
            let mut cur = warm;
            for k in 1..=8 {
                let t = k as f32 / 8.0;
                cur = egui::pos2(warm.x + (px - warm.x) * t, warm.y + (y - warm.y) * t);
                run_real_frame(
                    &ctx,
                    &mut app,
                    &mut frame,
                    vec![egui::Event::PointerMoved(cur)],
                );
            }
            run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(cur, false)]);
            let Some(sel) = app.editor.cross_sel else {
                bad.push(format!(
                    "文档「{}」dx={dx:>6.0} y={y:>6.1}：没有选区（期望块 {expect}）",
                    &src[..src.chars().take(10).collect::<Vec<_>>().len().min(30)]
                ));
                y += 12.0;
                continue;
            };
            let end_block = sel.0.max(sel.2);
            let start_block = sel.0.min(sel.2);
            if start_block != 0 {
                bad.push(format!(
                    "dx={dx:>6.0} y={y:>6.1}：锚点块 {start_block} 应为 0（{sel:?}）"
                ));
            }
            if end_block != expect {
                bad.push(format!(
                    "dx={dx:>6.0} y={y:>6.1}：终点块 {end_block} ≠ 归属块 {expect}（{sel:?}）"
                ));
            }
            // 中间所有内容块必须整块进选区。
            let got: String = crate::editor::cross_sel_text(&app.doc, Some(sel))
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            for i in (start_block + 1)..end_block {
                let Some(b) = app.doc.blocks.get(i) else {
                    continue;
                };
                if matches!(b, crate::ast::Block::Blank { .. }) {
                    continue;
                }
                let key: String = b
                    .plain()
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .take(6)
                    .collect();
                if !key.is_empty() && !got.contains(&key) {
                    bad.push(format!(
                        "dx={dx:>6.0} y={y:>6.1}：中间块 {i}「{key}」整块漏选（{sel:?}）"
                    ));
                }
            }
            app.editor.cross_sel = None;
            y += 12.0;
        }
    }
    println!(
        "网格扫查（{} 字文档）共采样 {samples} 个落点，失败 {} 个",
        src.chars().count(),
        bad.len()
    );
    assert!(
        bad.is_empty(),
        "网格扫查失败 {} 个落点（前 24 个）：\n{}",
        bad.len(),
        bad.iter().take(24).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// 行内代码 / 加粗 / 链接混排的活动段落：把指针逐点放到每个字符上，
/// 松手后的终点必须与该点在最终版式下对应的可见字符一致（允许 ±1 字符）。
/// 这一条专治「有行内代码就只选中半截」：光标进入标记内部会露出 `**`/反引号，
/// 版式当场位移，端点算错就表现为漏选。
#[test]
fn drag_endpoint_char_matches_pointer_over_marked_text() {
    let src = "先看 `alpha_code` 与 **粗体文字** 再加 [一个链接](https://example.com) 后面的中文内容，\
               段落要足够长才会折行，第二行同样夹着 `beta_code` 与 **另一段粗体**，用来逐点验证终点字符。\n\n\
               收尾段落。";
    for (tag, active) in [
        ("活动块（编辑态）", 0usize),
        ("渲染态（活动块在别处）", 2usize),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.doc = Document::new(src, None);
        app.home = false;
        app.editor.active = active;
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let key = "alpha_code";
        let (_, g) = editor_galley(&shapes, key, EDITOR_TOP);
        let n = g.text().chars().count();
        let anchor = point_at(&shapes, key, EDITOR_TOP, 0);
        let plain: String = app.doc.blocks[0].plain();
        let mut bad: Vec<String> = Vec::new();
        // 逐字符取样（步长 3 个字符，兼顾覆盖与耗时）。
        let mut ch = 2usize;
        while ch < n {
            let target = point_at(&shapes, key, EDITOR_TOP, ch);
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(anchor)],
            );
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![pointer_button(anchor, true)],
            );
            let warm = egui::pos2(anchor.x + 30.0, anchor.y);
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(warm)],
            );
            let mut cur = warm;
            let steps = (((target - warm).length() / 10.0).ceil() as usize).max(1);
            for k in 1..=steps {
                let t = k as f32 / steps as f32;
                cur = egui::pos2(
                    warm.x + (target.x - warm.x) * t,
                    warm.y + (target.y - warm.y) * t,
                );
                run_real_frame(
                    &ctx,
                    &mut app,
                    &mut frame,
                    vec![egui::Event::PointerMoved(cur)],
                );
            }
            // 期望字符按「指针被解释的那一帧的版式」换算：先抓一帧形状再松手。
            // 拖选期间标记露出是冻结的，但按下那一帧活动块可能切进编辑态、标记随之
            // 露出/藏起，同一屏幕坐标对应的字符就变了——拿松手后的版式当基准，
            // 会差好几个字（旧版本这里用「字号 ≤0.5 才算藏」的换算，恰好把那点
            // 版式差抵消掉，改用 `markup_mask` 之后就露出来了）。
            let (drag_shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
            let (o2, g2) = editor_galley(&drag_shapes, key, EDITOR_TOP);
            let expect_buf = g2
                .cursor_from_pos(cur - o2)
                .index
                .0
                .min(g2.text().chars().count());
            let expect =
                crate::render::plain_char_index(g2, &plain, expect_buf).min(plain.chars().count());
            run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(cur, false)]);
            let Some(sel) = app.editor.cross_sel else {
                bad.push(format!("{tag} 字符 {ch}：没有选区"));
                ch += 3;
                continue;
            };
            let got = if sel.2 == 0 { sel.3 } else { sel.1 };
            if got.abs_diff(expect) > 1 {
                bad.push(format!(
                    "{tag} 取样字符 {ch}（p={cur:?}）：终点字符 {got} ≠ 落点 {expect}"
                ));
            }
            app.editor.cross_sel = None;
            ch += 3;
        }
        assert!(
            bad.is_empty(),
            "{tag}：逐点拖选终点未通过 {} 处：\n{}",
            bad.len(),
            bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
        );
    }
}

fn kind_of(b: &crate::ast::Block) -> &'static str {
    use crate::ast::Block as B;
    match b {
        B::Heading { .. } => "Heading",
        B::Paragraph { .. } => "Paragraph",
        B::Quote { .. } => "Quote",
        B::ListItem { .. } => "ListItem",
        B::Code { .. } => "Code",
        B::Table { .. } => "Table",
        B::Math { .. } => "Math",
        B::Footnote { .. } => "Footnote",
        B::Blank { .. } => "Blank",
        _ => "其它",
    }
}

/// 逐块起拖：文档里每一种块都当作拖选的起点按下，向下拖到最后一块，
/// 锚点必须锁在被按下的块上（专治「在表格/代码块/引用/任务项上按下拖不动」）。
#[test]
fn every_block_type_can_start_a_drag() {
    let src = "# 起点扫查标题\n\n\
               起点扫查段落带 `code_a` 文字内容。\n\n\
               > 起点扫查引用文字内容。\n\n\
               - 起点扫查列表项内容带 `code_b`\n\
               - [ ] 起点扫查任务项内容\n\n\
               1. 起点扫查有序项内容\n\n\
               ```rust\nfn grid_start() {}\n```\n\n\
               | 起点甲 | 起点乙 |\n|:--|--:|\n| 丙 | 丁 |\n\n\
               $$\nx^2+y^2=z^2\n$$\n\n\
               尾注句子[^gn]与收尾段落。\n\n[^gn]: 起点扫查脚注内容文字。";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // 工具条加高后视口里可见的块会随焦点变化：块进入编辑态后高度会变，
    // 所以每一轮都要重新量矩形和文字位置，不能用一开始缓存的那一套。
    let indices: Vec<usize> = app
        .editor
        .last_block_rects
        .iter()
        .map(|(i, _)| *i)
        .collect();
    let mut bad: Vec<String> = Vec::new();
    for i in indices {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let rects: Vec<(usize, egui::Rect)> = app
            .editor
            .last_block_rects
            .iter()
            .map(|(i, r)| {
                (
                    *i,
                    egui::Rect::from_min_max(egui::pos2(r.0, r.1), egui::pos2(r.2, r.3)),
                )
            })
            .collect();
        let Some((_, r)) = rects.iter().find(|(j, _)| *j == i).copied() else {
            continue;
        };
        let (last, last_rect) = *rects.last().expect("有块矩形");
        if matches!(app.doc.blocks[i], crate::ast::Block::Blank { .. }) || i == last {
            continue;
        }
        // 按下点：块内文字优先，没有文字的块用矩形中心。
        let key: String = app.doc.blocks[i]
            .plain()
            .split_whitespace()
            .max_by_key(|w| w.chars().count())
            .unwrap_or("")
            .chars()
            .take(8)
            .collect();
        let press = match (
            key.is_empty(),
            shapes.iter().find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().contains(&key) && t.pos.y > EDITOR_TOP => {
                    Some(t.pos)
                }
                _ => None,
            }),
        ) {
            (false, Some(p)) => egui::pos2(p.x + 4.0, p.y + 7.0),
            _ => r.center(),
        };
        let end = egui::pos2(last_rect.center().x, last_rect.bottom() - 3.0);
        app.editor.cross_sel = None;
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(press)],
        );
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![pointer_button(press, true)],
        );
        let mut cur = press;
        for k in 1..=8 {
            let t = k as f32 / 8.0;
            cur = egui::pos2(
                press.x + (end.x - press.x) * t,
                press.y + (end.y - press.y) * t,
            );
            run_real_frame(
                &ctx,
                &mut app,
                &mut frame,
                vec![egui::Event::PointerMoved(cur)],
            );
        }
        run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(cur, false)]);
        let Some(sel) = app.editor.cross_sel else {
            bad.push(format!("块 {i} 起拖：没有建立选区（按下点 {press:?}）"));
            continue;
        };
        let anchor = sel.0.min(sel.2);
        if anchor != i {
            bad.push(format!(
                "块 {i}（{}）起拖：锚点应锁在本块，实际 {anchor}（{sel:?}，按下点 {press:?}）",
                kind_of(&app.doc.blocks[i])
            ));
            continue;
        }
        if sel.0.max(sel.2) < last {
            bad.push(format!("块 {i} 起拖：终点没到最后一块 {last}（{sel:?}）"));
        }
    }
    assert!(
        bad.is_empty(),
        "逐块起拖未通过 {} 处：\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// 模态对话框要开在视口正中，而不是 egui 级联出来的左上角。
/// 走真实帧：「插入表格」由命令弹出、「插入链接」由链接工具弹出。
/// 对话框外框用它的三处文字（标题 +「插入」+「取消」）的并集近似；
/// 菜单栏的「插入」在窗口顶部 80px 内，按 y 排除，标题取最后一个同名文字。
#[test]
fn modal_dialogs_open_at_viewport_center() {
    let openers: Vec<(&str, fn(&mut MarkdApp))> = vec![
        ("插入表格", |a| a.table_dialog = true),
        ("插入链接", |a| a.link_dialog.open = true),
    ];
    for (title, open) in openers {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.doc = Document::new("段落", None);
        app.home = false;
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        open(&mut app);
        let mut shapes = Vec::new();
        for _ in 0..4 {
            let (s, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
            shapes = s;
        }
        let mut box_rect = egui::Rect::NOTHING;
        let mut found: Vec<String> = Vec::new();
        for cs in shapes.iter().rev() {
            let egui::Shape::Text(t) = &cs.shape else {
                continue;
            };
            let text = t.galley.text().to_string();
            let in_body = t.pos.y >= EDITOR_TOP;
            let take = if text == title {
                // 只取最靠后的一个（弹层在菜单之后绘制）
                found.iter().all(|s| s != "标题")
            } else {
                in_body && matches!(text.as_str(), "插入" | "取消") && found.len() < 3
            };
            if take {
                box_rect = box_rect.union(t.galley.rect.translate(t.pos.to_vec2()));
                found.push(if text == title {
                    "标题".to_string()
                } else {
                    text
                });
            }
        }
        assert_eq!(
            found.len(),
            3,
            "{title} 应渲染出标题与两个按钮，实际 {found:?}"
        );
        let area = ctx.content_rect();
        let off = box_rect.center().to_vec2() - area.center().to_vec2();
        assert!(
            off.x.abs() < 80.0 && off.y.abs() < 80.0,
            "{title} 应居中弹出：对话框外框 {box_rect:?}（中心 {:.0}, {:.0}），内容区 {area:?}（中心 {:.0}, {:.0}），偏移 ({:.0}, {:.0})",
            box_rect.center().x,
            box_rect.center().y,
            area.center().x,
            area.center().y,
            off.x,
            off.y
        );
    }
}

/// 代码块 galley 里第 ch 个插入点的屏幕坐标（用于把鼠标落点对到具体字符）。
fn code_char_pos(shapes: &[egui::epaint::ClippedShape], marker: &str, ch: usize) -> egui::Pos2 {
    let t = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains(marker) => Some(t),
            _ => None,
        })
        .unwrap_or_else(|| panic!("未渲染代码正文：{marker}"));
    let r = t.galley.pos_from_cursor(egui::text::CCursor::new(ch));
    t.pos + r.center().to_vec2()
}

/// 打开一个「段落 + 4 行 Rust 代码块 + 段落」的真实 app，返回 (ctx, app, frame)。
fn code_doc_app() -> (egui::Context, MarkdApp, eframe::Frame) {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(
        "para above\n\n```rust\nlet aaa = 1;\nlet bbb = 2;\nlet ccc = 3;\nlet ddd = 4;\n```\n\npara below",
        None,
    );
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    (ctx, app, frame)
}

/// 在指定位置单击一次（移动 → 按下 → 松开 → 三帧落地）。
fn click_at(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2) {
    let mk = |pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    run_real_frame(
        ctx,
        app,
        frame,
        vec![egui::Event::PointerMoved(pos), mk(true)],
    );
    run_real_frame(ctx, app, frame, vec![mk(false)]);
    for _ in 0..3 {
        run_real_frame(ctx, app, frame, vec![]);
    }
}

/// 那份文档的代码正文（块 2）：每行 12 字符 + 换行，共 4 行。
const CODE_LEN: usize = 51;
/// 第二/三行「let xxx = 」里 x 之前的那个插入点下标。
const LINE2: usize = 17;
const LINE3: usize = 30;

/// 逐帧经过若干航点的拖拽：按下 → 每段按 6px 分步移动 → 松开。
/// 真实拖拽的鼠标事件比这密得多，`drag_select` 只有 3 帧，验证不到
/// 「锚点建立之后端点还能继续跟着指针」这一段。
fn drag_path(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    way: &[egui::Pos2],
) {
    let mk = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let first = way[0];
    run_real_frame(
        ctx,
        app,
        frame,
        vec![egui::Event::PointerMoved(first), mk(first, true)],
    );
    let mut last = first;
    for seg in way.windows(2) {
        let steps = ((seg[1] - seg[0]).length() / 6.0).ceil().max(1.0) as usize;
        for k in 1..=steps {
            let t = k as f32 / steps as f32;
            last = egui::pos2(
                seg[0].x + (seg[1].x - seg[0].x) * t,
                seg[0].y + (seg[1].y - seg[0].y) * t,
            );
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(last)]);
        }
    }
    run_real_frame(ctx, app, frame, vec![mk(last, false)]);
}

/// 回归：按下点落在代码面板之外（正文右边距）再拖进代码文字，终点要跟着
/// 指针落到字符上。此前终点只在按下点也落在代码区时才上报，锚点被兜底定成块首
/// 后就再也不更新，表现成「拖了半天一个字符也没选中」。
#[test]
fn drag_starting_outside_code_panel_follows_pointer() {
    let (ctx, mut app, mut frame) = code_doc_app();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let panel = app
        .editor
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 2)
        .map(|(_, r)| *r)
        .expect("代码块矩形");
    let start = egui::pos2(panel.2 + 6.0, code_char_pos(&shapes, "ccc", LINE3).y);
    let end = code_char_pos(&shapes, "bbb", LINE2);
    drag_path(&ctx, &mut app, &mut frame, &[start, end]);
    let (a, ac, b, bc) = app
        .editor
        .cross_sel
        .unwrap_or_else(|| panic!("代码块外起拖、拖进代码后应建立选区"));
    assert_eq!((a, b), (2, 2), "选区应只在代码块内，实际 {a}→{b}");
    let hi = ac.max(bc);
    assert!(
        (hi as isize - LINE2 as isize).abs() <= 2,
        "终点该跟到指针那一步的字符 {LINE2}，实际 ({ac}, {bc}) / 整块 0..{CODE_LEN}"
    );
}

/// 回归：往上拖经过代码块功能栏时，端点要停在最后落到的那个字符，
/// 不能因为指针落在「整块矩形内但没有文字」的位置就跳成块尾——
/// 那正是「往上拖，底下几行却全被选中」。
#[test]
fn drag_up_through_code_header_does_not_jump_to_block_end() {
    let (ctx, mut app, mut frame) = code_doc_app();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let panel = app
        .editor
        .last_block_rects
        .iter()
        .find(|(i, _)| *i == 2)
        .map(|(_, r)| *r)
        .expect("代码块矩形");
    let start = code_char_pos(&shapes, "ccc", LINE3);
    // 功能栏正中：在面板里、代码文字上方。
    let header = egui::pos2(
        start.x,
        (panel.1 + code_char_pos(&shapes, "aaa", 0).y) * 0.5,
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(start)],
    );
    let mk = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    run_real_frame(&ctx, &mut app, &mut frame, vec![mk(start, true)]);
    for t in 1..=6 {
        let f = t as f32 / 6.0;
        let p = egui::pos2(
            start.x + (header.x - start.x) * f,
            start.y + (header.y - start.y) * f,
        );
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(p)],
        );
    }
    run_real_frame(&ctx, &mut app, &mut frame, vec![mk(header, false)]);
    let (a, ac, b, bc) = app
        .editor
        .cross_sel
        .unwrap_or_else(|| panic!("代码块内往上拖应建立选区"));
    assert_eq!((a, b), (2, 2), "选区应只在代码块内");
    let (lo, hi) = (ac.min(bc), ac.max(bc));
    assert!(
        hi < CODE_LEN,
        "终点跳到块尾了（往上拖却选中下面所有行）：实际 ({lo}, {hi}) / {CODE_LEN}"
    );
}

/// 回归：锚点在代码块里，往下拖出该块（经过块间空白落到下一段文字）时，
/// 选区必须一直延伸到指针处。「锚点在本块就跳过整块端点」只该在指针仍
/// 留在该块矩形内时生效，不能把跨块延伸一起削掉。
#[test]
fn drag_from_code_block_down_across_blocks_selects_through() {
    let (ctx, mut app, mut frame) = code_doc_app();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = code_char_pos(&shapes, "ccc", LINE3);
    let end = code_char_pos(&shapes, "para below", 5);
    drag_path(&ctx, &mut app, &mut frame, &[start, end]);
    let (a, ac, b, bc) = app.editor.cross_sel.expect("跨块拖选应建立选区");
    assert_eq!(
        (a, b),
        (2, 4),
        "选区应从代码块延伸到后面的段落，实际 {a}→{b}"
    );
    assert!(ac > 0, "锚点该落在按下处的字符上，实际 {ac}");
    assert_eq!(bc, 5, "终点应落在后面段落里指针那一步的字符，实际 {bc}");
    let copied = crate::editor::cross_sel_text(&app.doc, app.editor.cross_sel).unwrap_or_default();
    for key in ["ccc", "ddd", "para"] {
        assert!(
            copied.contains(key),
            "拖过的内容漏了「{key}」，实际 {copied:?}"
        );
    }
    assert!(
        !copied.contains("aaa"),
        "没拖到的第一行不该进来，实际 {copied:?}"
    );
}

/// 点渲染态代码块的某个字符：光标要落在那里，不能跳到整段代码末尾。
/// 以前代码块不报 `Action::Caret`（只有文字块报），实测点第一行行首后
/// `last_cursor` 是 51（缓冲末尾），紧跟着按退格删掉的是最后一行的字符。
#[test]
fn clicking_code_block_char_places_caret_there() {
    let (ctx, mut app, mut frame) = code_doc_app();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 代码 galley 的下标与缓冲下标一致：CCursor(35) 就是第三行第 5 个字符。
    let p = code_char_pos(&shapes, "let ccc", LINE3 + 5);
    click_at(&ctx, &mut app, &mut frame, p);
    assert_eq!(app.editor.active, 2, "点代码块应进入该块编辑态");
    assert_eq!(
        app.editor.last_cursor,
        LINE3 + 5,
        "光标应落在第三行第 5 个字符（缓冲下标 {}），实际 {}",
        LINE3 + 5,
        app.editor.last_cursor
    );
}

/// 用户报的现场：光标在代码块第一行第一个字符，按退格不该退出代码块。
/// 真 app 帧驱动——先点第一行行首（光标落点由上一条测试钉住），再按退格。
#[test]
fn backspace_at_first_char_of_code_block_keeps_it_code() {
    let (ctx, mut app, mut frame) = code_doc_app();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = code_char_pos(&shapes, "let aaa", 0);
    click_at(&ctx, &mut app, &mut frame, p);
    assert_eq!(app.editor.last_cursor, 0, "夹具：光标应在第一行第一个字符");

    let before = app.doc.source();
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );

    assert_eq!(app.doc.source(), before, "退格不该改动文档一个字节");
    assert_eq!(app.doc.blocks.len(), 5, "代码块不该被并回上一块");
    assert!(
        matches!(app.doc.blocks[2], crate::ast::Block::Code { .. }),
        "第 2 块还得是代码块：{:?}",
        app.doc.blocks[2].source()
    );
    assert_eq!(app.editor.active, 2, "活动块不该跳走");
    assert_eq!(app.editor.last_cursor, 0, "光标应原地不动");
}

/// 三种公式收进一个下拉盒：外观与内容提示同源，点各行插入对应模板。
#[test]
fn toolbar_formula_dropdown_applies_selected_template() {
    let labels = ["行内公式", "LaTeX公式块", "math代码块公式"];
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 只认工具条下半区的文字，避开上方同名的功能区选项卡。
    let top = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    };
    let any_text = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let click =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
            );
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };

    // 插入页没有公式入口。
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels.iter().chain(std::iter::once(&"公式")) {
        assert!(
            top(&shapes, label).is_none(),
            "插入页不该再有「{label}」入口"
        );
    }

    // 高级页：三个独立盒子消失，换成一个同款下拉盒。
    app.toolbar_tab = ToolbarTab::Advanced;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels {
        assert!(
            top(&shapes, label).is_none(),
            "「{label}」已并入公式下拉，不该再单独占一个盒子"
        );
    }
    let btn = top(&shapes, "公式").expect("高级页应有「公式」下拉按钮");
    let btn_rect = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                    && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5
                    && r.rect.contains(btn) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("公式下拉应与内容提示用同尺寸盒子");
    assert!(
        btn.y > btn_rect.top() + TOOLBOX_HEIGHT * 0.5,
        "下半区写文字，上半区留给 logo"
    );

    for (label, want) in [
        ("行内公式", "$E = mc^2$"),
        ("LaTeX公式块", "$$\nE = mc^2\n$$"),
        ("math代码块公式", "```math"),
    ] {
        app.new_document();
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let btn = top(&shapes, "公式").expect("公式下拉按钮");
        click(&mut app, &ctx, &mut frame, btn);
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        for item in labels {
            assert!(
                any_text(&shapes, item).is_some(),
                "下拉菜单应显示「{item}」"
            );
        }
        let row = any_text(&shapes, label).expect("菜单选项");
        click(&mut app, &ctx, &mut frame, row);
        assert!(
            app.doc.source().contains(want),
            "点「{label}」应插入 {want:?}，实际 {:?}",
            app.doc.source()
        );
    }
}

/// 回归：点击引用进入编辑态，左侧竖线必须停在原地——横坐标、线宽、线高
/// 三者与渲染态逐像素相同（以前编辑态按 `TextEdit` 的响应矩形画线，
/// 那个矩形比文字本身高 1px，点一下竖线就长大一截，表现为「边框动了一下」）。
#[test]
fn quote_bar_geometry_is_identical_in_both_states() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("> 甲乙丙丁\n\n正文段落", None);
    app.home = false;
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let bar = |app: &mut MarkdApp, frame: &mut eframe::Frame| -> (f32, f32, f32) {
        let (shapes, _) = run_real_frame_ext(&ctx, app, frame, vec![]);
        let rects: Vec<_> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == app.theme.accent && r.rect.width() <= 4.0 => {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        let b = rects.first().expect("引用块要画左侧竖线");
        assert_eq!(rects.len(), 1, "只该有一条竖线，实际 {rects:?}");
        (b.min.x, b.width(), b.height())
    };
    let before = bar(&mut app, &mut frame);

    let p = {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().contains("甲乙丙丁") => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .expect("引用正文")
    };
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(p, false)]);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(app.editor.active, 0, "夹具：引用块要已成为活动块（编辑态）");
    let after = bar(&mut app, &mut frame);
    assert_eq!(
        after.0, before.0,
        "点击后竖线横向位置变了：{before:?} -> {after:?}"
    );
    assert_eq!(
        (after.1, after.2),
        (before.1, before.2),
        "点击后竖线尺寸变了（线宽/线高）：{before:?} -> {after:?}"
    );
    // 块高也必须一致，否则下方内容会整体位移。
    assert_eq!(
        app.editor.layout.raw_height(0),
        29.0,
        "编辑态引用块的排版高度要与渲染态一致"
    );
}

/// 原「插入」页的「代码」下拉已拆成三个独立盒子，只放在「代码和公式」选项卡。
#[test]
fn toolbar_code_boxes_are_flat_in_code_formula_tab() {
    let labels = ["行内代码", "代码块", "代码组"];
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文一段", None);
    app.home = false;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let top = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    };
    let click =
        |app: &mut MarkdApp, ctx: &egui::Context, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(
                ctx,
                app,
                frame,
                vec![egui::Event::PointerMoved(p), pointer_button(p, true)],
            );
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };

    // 插入页不再有汇总「代码」下拉，也不平铺这三项。
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels.iter().chain(std::iter::once(&"代码")) {
        assert!(
            top(&shapes, label).is_none(),
            "插入页不该再有「{label}」入口"
        );
    }

    // 代码和公式页：三个盒子平铺，点「代码组」真的插入代码组围栏。
    app.toolbar_tab = ToolbarTab::Advanced;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels {
        assert!(
            top(&shapes, label).is_some(),
            "代码和公式页应有独立的「{label}」盒子"
        );
    }
    let group = top(&shapes, "代码组").expect("代码组盒子");
    click(&mut app, &ctx, &mut frame, group);
    assert!(
        app.doc.source().contains("````code-group"),
        "点「代码组」应插入代码组，实际 {:?}",
        app.doc.source()
    );

    // 下半区不该再有「插入」汇总入口。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        top(&shapes, "插入").is_none(),
        "下半区不该再有「插入」下拉按钮"
    );
}

/// 跑一帧并指定系统深浅档（测「跟随系统」用；普通帧脚手架不带这个字段）。
fn run_frame_os_theme(
    ctx: &egui::Context,
    app: &mut MarkdApp,
    frame: &mut eframe::Frame,
    os: Option<egui::Theme>,
) {
    use eframe::App as _;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 800.0),
        )),
        system_theme: os,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        let mut root = egui::Ui::new(
            root.ctx().clone(),
            egui::Id::unique("markd_test_root"),
            egui::UiBuilder::new(),
        );
        app.ui(&mut root, frame);
    });
    out.textures_delta.clear();
}

/// 跟随系统：系统深浅档一变，配色立刻跟着换；关掉跟随后系统档不再插手。
#[test]
fn theme_follow_system_tracks_the_os_theme() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.config.theme = ThemeKind::Light;
    app.config.theme_follow_system = true;
    app.rebuild_theme();
    assert_eq!(app.theme.kind, ThemeKind::Light, "没收到系统档时按浅色兜底");

    run_frame_os_theme(&ctx, &mut app, &mut frame, Some(egui::Theme::Dark));
    assert_eq!(app.theme.kind, ThemeKind::Dark, "系统转深色应立刻换配色");
    run_frame_os_theme(&ctx, &mut app, &mut frame, Some(egui::Theme::Light));
    assert_eq!(app.theme.kind, ThemeKind::Light, "系统转回浅色也要跟着换");

    app.config.theme_follow_system = false;
    app.rebuild_theme();
    run_frame_os_theme(&ctx, &mut app, &mut frame, Some(egui::Theme::Dark));
    assert_eq!(
        app.theme.kind,
        ThemeKind::Light,
        "不跟随时系统档不该插手手动选择"
    );
}

/// 源码模式里最长的一个 galley 的行高（= 字号 × 行距倍数）。
fn source_row_height(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame) -> f32 {
    let (shapes, _) = run_real_frame_ext(ctx, app, frame, vec![]);
    let galley = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.clone()),
            _ => None,
        })
        .max_by_key(|g| g.rows.len())
        .expect("源码模式应渲染出整篇文本");
    assert!(
        galley.rows.len() >= 4,
        "至少要四行才测得出行距，实际 {} 行",
        galley.rows.len()
    );
    galley.rows.iter().map(|r| r.size.y).fold(0.0_f32, f32::max)
}

/// 源码模式行高跟随「源码模式行距」设置：字号 × 倍数。
/// 写死成物理尺寸会让源码模式字号远小于正文，行距设置也一同失效。
#[test]
fn source_mode_row_height_follows_line_height_setting() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("甲\n乙\n丙\n丁", None);
    app.home = false;
    app.execute(Command::ToggleSource, &ctx);
    assert!(app.config.source_mode, "夹具应已切到源码模式");

    for setting in [1.0, 2.0] {
        app.config.line_height = setting;
        app.apply_config(&ctx);
        let got = source_row_height(&ctx, &mut app, &mut frame);
        let want = app.theme.mono * setting;
        assert!(
            (got - want).abs() < 1.5,
            "行距设置 {setting} 下源码行高 {got:.2}pt 应为字号 × 倍数（{want:.2}pt）"
        );
    }
}

/// 标题栏锁定约 1 cm 高，且主界面按钮要在这一行里垂直居中——
/// 不能因为加高就把内容顶到上缘，跟 macOS 红绿灯错开。
#[test]
fn titlebar_is_one_centimeter_tall_and_centered() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let bar = shapes.first().expect("至少要画出标题栏背景");
    assert!(
        (bar.clip_rect.height() - TITLEBAR_HEIGHT).abs() < 0.01,
        "标题栏高度应是 {TITLEBAR_HEIGHT} 逻辑点（约 1 cm），实际 {}",
        bar.clip_rect.height()
    );
    let title = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "主界面" => Some(t),
            _ => None,
        })
        .expect("标题栏上的主界面按钮");
    let title_mid = title.pos.y + title.galley.rect.height() / 2.0;
    assert!(
        (title_mid - TITLEBAR_HEIGHT / 2.0).abs() < 2.0,
        "主界面按钮文字应在标题栏垂直居中，实际文字中点 {title_mid}"
    );
}

/// 标题栏「主界面」按钮和活动标签必须是同高、上下对齐的两块盒子。
#[test]
fn titlebar_home_button_matches_active_tab_height() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let boxes: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.rect.top() < TITLEBAR_HEIGHT
                    && r.rect.height() > 30.0
                    && r.rect.width() < 400.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    let home = boxes
        .iter()
        .find(|r| (r.width() - HOME_BUTTON_WIDTH).abs() < 0.5)
        .expect("标题栏应有主界面按钮盒子");
    let tab = boxes
        .iter()
        .find(|r| (r.width() - TAB_CHIP_WIDTH).abs() < 0.5)
        .expect("标题栏应有活动标签盒子");
    assert!(
        (home.height() - tab.height()).abs() < 0.01,
        "两个盒子高度应一致：主界面 {home:?}，标签 {tab:?}"
    );
    assert!(
        (home.top() - tab.top()).abs() < 0.01 && (home.bottom() - tab.bottom()).abs() < 0.01,
        "两个盒子上下缘应对齐：主界面 {home:?}，标签 {tab:?}"
    );
    let gap = tab.left() - home.right();
    assert!(
        (4.0..=14.0).contains(&gap),
        "主界面与第一个标签之间应留一小段缝（原 26pt 太远）：{gap:.2}pt"
    );
}

/// 标题栏只剩「主界面」入口：点它回首页，但不关闭已有文档。
#[test]
fn titlebar_main_view_button_returns_home() {
    fn button_pos(shapes: &[egui::epaint::ClippedShape], text: &str) -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text && t.pos.y < TITLEBAR_HEIGHT => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("标题栏上应有「{text}」按钮"))
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();

    app.new_document();
    assert!(!app.home && app.tabs.len() == 1);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = button_pos(&shapes, "主界面");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.home, "点标题栏「主界面」应进入首页");
    assert_eq!(app.tabs.len(), 1, "回首页不应关掉已有标签");
}

/// 主界面按钮仍是 3 cm 定宽，标签条末尾的 + 是 40 pt 小方块；文档名不占标题栏。
#[test]
fn titlebar_main_view_width_and_plus_button() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        !shapes.iter().any(|cs| matches!(
            &cs.shape,
            egui::Shape::Text(t) if t.galley.text() == "Markd" && t.pos.y < TITLEBAR_HEIGHT
        )),
        "文档名不应占据「主界面」左侧"
    );
    let center = |text: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == text && t.pos.y < TITLEBAR_HEIGHT => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let home = center("主界面").expect("标题栏应有「主界面」按钮");
    let plus = center("+").expect("标题栏应有「+ 新建」按钮");
    let spacing = ctx.style_of(egui::Theme::Dark).spacing.item_spacing.x;
    let expected =
        HOME_BUTTON_WIDTH / 2.0 + TITLEBAR_HOME_GAP + spacing + NEW_TAB_BUTTON_WIDTH / 2.0;
    assert!(
        (plus.x - home.x - expected).abs() < 2.0,
        "主界面/新建按钮宽度不符：文字中心间距 {}，按 3 cm / 40 pt 应为 {expected}",
        plus.x - home.x
    );
}

/// 恢复的标签条：+ 新建 → 出现「新建标签页一/二」标签；点标签切换、点 × 关闭。
#[test]
fn titlebar_tab_strip_creates_switches_and_closes() {
    fn center(shapes: &[egui::epaint::ClippedShape], text: &str, nth: usize) -> egui::Pos2 {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text && t.pos.y < TITLEBAR_HEIGHT => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .nth(nth)
            .unwrap_or_else(|| panic!("标题栏上应有第 {nth} 个「{text}」"))
    }
    fn click_at(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            run_real_frame(ctx, app, frame, vec![]);
        }
    }
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();

    // 首页态点 +：新建标签并离开首页。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let plus = center(&shapes, "+", 0);
    click_at(&ctx, &mut app, &mut frame, plus);
    assert!(!app.home && app.tabs.len() == 1, "+ 应新建标签并离开首页");
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let _ = center(&shapes, "新建标签页一", 0);
    let _ = center(&shapes, "×", 0);

    // 再建一个，默认名应递增为「新建标签页二」，点回第一个标签切换。
    app.new_document();
    assert_eq!(app.active, 1);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let _ = center(&shapes, "新建标签页二", 0);
    let first = center(&shapes, "新建标签页一", 0);
    click_at(&ctx, &mut app, &mut frame, first);
    assert_eq!(app.active, 0, "点第一个标签应切回第一个文档");

    // 激活标签上的 × 只关当前标签。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let close = center(&shapes, "×", 0);
    click_at(&ctx, &mut app, &mut frame, close);
    assert_eq!(app.tabs.len(), 1, "× 应只关闭激活标签");
    assert_eq!(app.active, 0);
}

/// 标签之间的间隔要紧凑（浏览器式），不是 egui 默认的 8pt：
/// 两个同宽标签的文字中心间距应恰为 TAB_CHIP_WIDTH + TAB_CHIP_GAP。
#[test]
fn titlebar_tabs_use_a_tight_gap() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.new_document(); // 「新建标签页一」「新建标签页二」两个标签。
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    let centers: Vec<f32> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text().starts_with("新建标签页") && t.pos.y < TITLEBAR_HEIGHT =>
            {
                Some((t.pos + t.galley.rect.center().to_vec2()).x)
            }
            _ => None,
        })
        .collect();
    assert_eq!(centers.len(), 2, "应有两个标签文字");
    let measured = (centers[1] - centers[0]).abs();
    let expected = TAB_CHIP_WIDTH + TAB_CHIP_GAP;
    assert!(
        (measured - expected).abs() < 1.5,
        "标签中心间距 {measured} 应约等于 标签宽 {TAB_CHIP_WIDTH} + 间隔 {TAB_CHIP_GAP} = {expected}"
    );
}

/// 连续新建的未命名标签，默认名按「新建标签页一/二/三」递增，
/// 关掉旧的再建也不复用序号（避免两个标签同名）。
#[test]
fn untitled_tabs_get_increasing_default_names() {
    let mut app = test_app();
    assert!(app.tabs.is_empty());
    app.new_document();
    assert_eq!(app.tab_display_label(0), "新建标签页一");
    app.new_document();
    assert_eq!(app.tab_display_label(0), "新建标签页一");
    assert_eq!(app.tab_display_label(1), "新建标签页二");
    app.close_tab(1);
    app.new_document();
    assert_eq!(
        app.tab_display_label(1),
        "新建标签页三",
        "序号不应复用已关闭的标签"
    );
}

/// 拖入的 .md 文件应用即时渲染模式（Hybrid View）打开，而不是继承全局的源码模式。
#[test]
fn dropping_md_file_switches_off_source_mode() {
    use eframe::App as _;
    use std::sync::Arc;

    #[derive(Debug)]
    struct TestDroppedFile(std::path::PathBuf);
    impl egui::DroppedFile for TestDroppedFile {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|e| e.to_string())
        }
    }

    // 准备一个真实的 .md 文件。
    let path = std::env::temp_dir().join(format!("markd-drop-{}.md", std::process::id()));
    std::fs::write(&path, "# 拖入的文档\n\n正文").expect("临时文件应可写");

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.config.source_mode = true; // 用户此前正处在源码模式。
    let tabs_before = app.tabs.len();

    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 800.0),
        )),
        dropped_files: vec![Arc::new(TestDroppedFile(path.clone())) as _],
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |root| {
        let mut root = egui::Ui::new(
            root.ctx().clone(),
            egui::Id::unique("markd_test_root"),
            egui::UiBuilder::new(),
        );
        app.ui(&mut root, &mut frame);
    });
    out.textures_delta.clear();

    assert!(!app.config.source_mode, "拖入 md 后应回到即时渲染模式");
    assert_eq!(
        app.tabs.len(),
        tabs_before + 1,
        "拖入的 md 应作为新标签打开"
    );
    assert!(!app.home, "拖入文件后应离开主界面");
    let _ = std::fs::remove_file(&path);
}

/// 格式工具条总高 3.2 cm，上 0.7 cm 留白、下 2.5 cm 放按钮，中间一条横线。
#[test]
fn toolbar_is_split_by_a_divider_after_reserved_space() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    let toolbar = shapes
        .iter()
        .find(|cs| (cs.clip_rect.min.y - TITLEBAR_HEIGHT).abs() < 0.01)
        .expect("标题栏下方应有工具条面板");
    assert!(
        (toolbar.clip_rect.height() - TOOLBAR_HEIGHT).abs() < 0.01,
        "工具条应是 {TOOLBAR_HEIGHT} 逻辑点（约 3.2 cm），实际 {}",
        toolbar.clip_rect.height()
    );

    let divider_y = TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT;
    let divider = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::LineSegment { points, .. }
                if (points[0].y - divider_y).abs() < 3.0 && points[1].x - points[0].x > 1000.0 =>
            {
                Some(points)
            }
            _ => None,
        })
        .expect("留白区与按钮区之间应有横线");
    assert!(
        divider[0].x < 1.0 && divider[1].x > 1270.0,
        "横线应横跨整条工具条，实际 {divider:?}"
    );

    let upper_labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.pos.y > TITLEBAR_HEIGHT && t.pos.y < divider_y + 3.0 => {
                Some(t.galley.text())
            }
            _ => None,
        })
        .collect();
    for label in ["开始", "插入", "高级", "视图", "工具", "AI"] {
        assert!(
            upper_labels.contains(&label),
            "上半区应有「{label}」选项卡，实际 {upper_labels:?}"
        );
    }
    assert!(
        upper_labels
            .iter()
            .all(|l| ["开始", "插入", "高级", "视图", "工具", "AI"].contains(l)),
        "上半区只该有七个选项卡文字，实际 {upper_labels:?}"
    );
}

/// 下半区每个功能都是独立盒子：1.5 cm × 1.7 cm，上半图标、下半文字。
#[test]
fn toolbar_buttons_are_independent_icon_text_boxes() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let boxes: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                    && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    assert!(
        boxes.len() >= 16,
        "每个功能应占一个独立盒子，实际 {}",
        boxes.len()
    );
    // 撤销/重做已改成选项卡行左侧的纯图标，不该再出现在下方盒子里。
    assert!(
        !shapes.iter().any(|cs| matches!(&cs.shape, egui::Shape::Text(t)
            if (t.galley.text() == "撤销" || t.galley.text() == "重做") && t.pos.y > TOOLBOX_AREA_TOP)),
        "撤销/重做应只留符号并放在选项卡行最左边"
    );

    let label = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "加粗" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("盒子里应有「加粗」文字");
    let b = boxes
        .iter()
        .find(|b| b.contains(label))
        .expect("文字应落在某个盒子里");
    assert!(
        label.y > b.top() + TOOLBOX_HEIGHT * 0.5,
        "文字应在盒子下半区，实际 {label:?} vs {b:?}"
    );

    let icon = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "B" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("加粗盒子应有 B 图标");
    assert!(
        icon.y < b.top() + TOOLBOX_HEIGHT * 0.5,
        "图标应在盒子上半区，实际 {icon:?}"
    );
}

/// 三种列表收进一个下拉盒：外观与内容提示同源，点各行仍套用对应前缀。
#[test]
fn toolbar_list_dropdown_applies_selected_prefix() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    fn any_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }

    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            run_real_frame(ctx, app, frame, vec![]);
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["无序列表", "有序列表", "任务列表"] {
        assert!(
            label_pos(&shapes, label).is_none(),
            "「{label}」已并入列表下拉，不该再单独占一个盒子"
        );
    }
    let btn = label_pos(&shapes, "列表").expect("开始页应有「列表」下拉按钮");
    let btn_rect = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                    && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5
                    && r.rect.contains(btn) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("列表下拉应与内容提示用同尺寸盒子");
    assert!(
        btn.y > btn_rect.top() + TOOLBOX_HEIGHT * 0.5,
        "下半区写文字，上半区留给 logo"
    );

    for (label, want) in [
        ("无序列表", "- "),
        ("有序列表", "1. "),
        ("任务列表", "- [ ] "),
    ] {
        app.new_document();
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        run_real_frame(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::Text("甲".into())],
        );
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let btn = label_pos(&shapes, "列表").expect("列表下拉按钮");
        click(&ctx, &mut app, &mut frame, btn);
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        for item in ["无序列表", "有序列表", "任务列表"] {
            assert!(
                any_text(&shapes, item).is_some(),
                "下拉菜单应显示「{item}」"
            );
        }
        let row = any_text(&shapes, label).expect("菜单选项");
        click(&ctx, &mut app, &mut frame, row);
        assert!(
            app.doc.source().starts_with(want),
            "点「{label}」应把当前段转成 {want} 前缀，实际 {:?}",
            app.doc.source()
        );
    }
}

/// 正文段落与一级到六级标题已拆成七个独立盒子，不再收在「标题」下拉里。
#[test]
fn toolbar_heading_commands_are_seven_separate_boxes() {
    const WIDTH: f32 = 1800.0;

    fn paint(
        ctx: &egui::Context,
        app: &mut MarkdApp,
        frame: &mut eframe::Frame,
        events: Vec<egui::Event>,
    ) -> Vec<egui::epaint::ClippedShape> {
        run_real_frame_stable_ext_with_width(ctx, app, frame, events, WIDTH).0
    }

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            paint(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            paint(ctx, app, frame, vec![]);
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let shapes = paint(&ctx, &mut app, &mut frame, vec![]);

    for label in [
        "正文段落",
        "一级标题",
        "二级标题",
        "三级标题",
        "四级标题",
        "五级标题",
        "六级标题",
    ] {
        assert!(
            label_pos(&shapes, label).is_some(),
            "开始页应有独立的「{label}」盒子"
        );
    }
    assert!(
        label_pos(&shapes, "标题").is_none(),
        "不应再有汇总的「标题」下拉"
    );

    for (label, want) in [
        ("正文段落", ""),
        ("一级标题", "# "),
        ("二级标题", "## "),
        ("三级标题", "### "),
        ("四级标题", "#### "),
        ("五级标题", "##### "),
        ("六级标题", "###### "),
    ] {
        app.new_document();
        for _ in 0..3 {
            paint(&ctx, &mut app, &mut frame, vec![]);
        }
        paint(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::Text("甲".into())],
        );
        let shapes = paint(&ctx, &mut app, &mut frame, vec![]);
        let p = label_pos(&shapes, label).unwrap_or_else(|| panic!("未找到「{label}」"));
        click(&ctx, &mut app, &mut frame, p);
        if want.is_empty() {
            assert_eq!(app.doc.source(), "甲", "点「{label}」应恢复正文段落");
        } else {
            assert!(
                app.doc.source().starts_with(want),
                "点「{label}」应把当前段转成 {want} 前缀，实际 {:?}",
                app.doc.source()
            );
        }
    }
}

/// 原「插入」下拉里的各项已全部展开，且只出现在「插入」选项卡里。
#[test]
fn toolbar_insert_items_are_separate_boxes() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
    }

    let labels = [
        "表格",
        "分隔线",
        "内容提示",
        "Mermaid",
        "图表",
        "流程图",
        "脚注",
        "目录",
        "图片",
    ];

    // 开始页不该出现这些展开项，也不该再有汇总的「插入」下拉。
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels {
        assert!(
            label_pos(&shapes, label).is_none(),
            "「{label}」应只放在插入选项卡里"
        );
    }
    assert!(
        label_pos(&shapes, "插入").is_none(),
        "下半区不该再有「插入」下拉按钮"
    );

    // 插入页：展开项都独立存在。
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in labels {
        assert!(
            label_pos(&shapes, label).is_some(),
            "插入页应有独立的「{label}」盒子"
        );
    }
    for label in ["警告", "提示"] {
        assert!(
            label_pos(&shapes, label).is_none(),
            "「{label}」已并入内容提示下拉，不该再单独占一个盒子"
        );
    }
    // 公式 / 代码两组下拉连同展开项都已迁到「代码和公式」页。
    for label in [
        "公式",
        "代码",
        "行内公式",
        "LaTeX公式块",
        "math代码块公式",
        "行内代码",
        "代码块",
        "代码组",
    ] {
        assert!(
            label_pos(&shapes, label).is_none(),
            "「{label}」已迁到代码和公式页，不该留在插入页"
        );
    }

    // 逐个真实点击可安全验证的命令（图片下拉会弹系统文件框，另有用例只验菜单结构）。
    for (label, expect) in [
        ("表格", None),
        ("分隔线", Some("---")),
        ("图表", Some("```mermaid")),
        ("流程图", Some("```mermaid")),
        ("脚注", Some("[^1]:")),
        ("目录", Some("[TOC]")),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.new_document();
        app.toolbar_tab = ToolbarTab::Insert;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..3 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let p = label_pos(&shapes, label).unwrap_or_else(|| panic!("未找到「{label}」"));
        click(&ctx, &mut app, &mut frame, p);
        match expect {
            None => assert!(app.table_dialog, "点「表格」应打开表格对话框"),
            Some(s) => assert!(
                app.doc.source().contains(s),
                "点「{label}」应插入含 {s:?} 的内容，实际 {:?}",
                app.doc.source()
            ),
        }
    }
}

/// 内容提示下拉：按钮上 logo 下文字+箭头，菜单顶部 logo 区、下方五项左文字右图标；
/// 点其中一项应写入对应 marker，而不是仍走原来两个独立按钮。
#[test]
fn toolbar_callout_dropdown_inserts_selected_kind() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.toolbar_tab = ToolbarTab::Insert;
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };
    let any_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text() == "内容提示"
                    && t.pos.y > TOOLBOX_AREA_TOP
                    && t.pos.y < TOP_BARS_HEIGHT =>
            {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("插入页应有内容提示下拉按钮");
    let btn_rect = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                    && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5
                    && r.rect.contains(btn) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("内容提示应有与参考图同尺寸的圆角盒");
    assert!(
        btn.y > btn_rect.top() + TOOLBOX_HEIGHT * 0.5,
        "文字应在盒子下半区，上半留给 logo 图标"
    );

    click(&ctx, &mut app, &mut frame, btn);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in [
        "内容提示框",
        "提醒内容",
        "建议内容",
        "重要内容",
        "注意内容",
        "警告内容",
    ] {
        assert!(
            any_text(&shapes, label).is_some(),
            "下拉菜单应显示「{label}」，实际文字: {:?}",
            shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
    }

    let center_y = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some((t.pos + t.galley.rect.center().to_vec2()).y)
            }
            _ => None,
        })
    };
    let header_y = center_y(&shapes, "内容提示框").expect("菜单顶部 logo 标题");
    for label in ["提醒内容", "建议内容", "重要内容", "注意内容", "警告内容"] {
        assert!(
            center_y(&shapes, label).expect("菜单选项") > header_y,
            "「{label}」应排在 logo 标题下方"
        );
    }

    let caution = any_text(&shapes, "注意内容").expect("注意内容选项");
    click(&ctx, &mut app, &mut frame, caution);
    assert!(
        app.doc.source().contains("> [!CAUTION]"),
        "点「注意内容」应插入对应标记，实际 {:?}",
        app.doc.source()
    );
}

/// 图片下拉：按钮与内容提示同款，菜单里是「本地图片 / 云端图片 / AI生成图片」三项，
/// 原来的两个独立按钮不该再出现。
#[test]
fn toolbar_image_dropdown_replaces_two_buttons() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.toolbar_tab = ToolbarTab::Insert;
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let any_text = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let btn = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text() == "图片"
                    && t.pos.y > TOOLBOX_AREA_TOP
                    && t.pos.y < TOP_BARS_HEIGHT =>
            {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("插入页应有图片下拉按钮");
    let btn_rect = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                    && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5
                    && r.rect.contains(btn) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("图片按钮应与内容提示用同尺寸下拉盒");
    assert!(btn.y > btn_rect.top() + TOOLBOX_HEIGHT * 0.5);
    assert!(
        any_text(&shapes, "上传图片").is_none(),
        "独立上传按钮已移除"
    );
    assert!(
        any_text(&shapes, "本地图片").is_none(),
        "选项只在菜单里出现"
    );

    click(&ctx, &mut app, &mut frame, btn);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let local = any_text(&shapes, "本地图片").expect("菜单应有本地图片选项");
    let cloud = any_text(&shapes, "云端图片").expect("菜单应有云端图片选项");
    let ai = any_text(&shapes, "AI生成图片").expect("菜单应有 AI 生成图片占位项");
    assert!(cloud.y > local.y, "前两项应上下排列");
    assert!(ai.y > cloud.y, "AI生成图片应排在云端图片下方");
}

/// Mermaid 下拉与内容提示同款：同样的按钮盒尺寸与文字位置，菜单同为 logo 头 +
/// 下方左文字右图标；点模板仍能插入 mermaid 围栏。
#[test]
fn toolbar_mermaid_dropdown_matches_callout_style() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.toolbar_tab = ToolbarTab::Insert;
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let button = |shapes: &[egui::epaint::ClippedShape], label: &str| {
        let p = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == label
                        && t.pos.y > TOOLBOX_AREA_TOP
                        && t.pos.y < TOP_BARS_HEIGHT =>
                {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("插入页应有「{label}」下拉按钮"));
        let rect = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r)
                    if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                        && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5
                        && r.rect.contains(p) =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("下拉按钮应与工具盒同尺寸");
        (p, rect)
    };
    let (hint, hint_rect) = button(&shapes, "内容提示");
    let (mermaid, mermaid_rect) = button(&shapes, "Mermaid");
    assert!(
        ((hint.y - hint_rect.top()) - (mermaid.y - mermaid_rect.top())).abs() < 0.5,
        "两个下拉的文字都应在下半区同一高度：{hint:?} {mermaid:?}"
    );
    assert!(
        hint.y > hint_rect.top() + TOOLBOX_HEIGHT * 0.5
            && mermaid.y > mermaid_rect.top() + TOOLBOX_HEIGHT * 0.5,
        "上半区留给 logo，文字在下半区"
    );

    click(&ctx, &mut app, &mut frame, mermaid);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let text_y = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<f32> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some((t.pos + t.galley.rect.center().to_vec2()).y)
            }
            _ => None,
        })
    };
    let header_y = text_y(&shapes, "Mermaid 图表").expect("Mermaid 菜单顶部 logo 标题");
    let row_y = text_y(&shapes, "饼图").expect("菜单应有模板行");
    assert!(row_y > header_y, "模板行应排在 logo 标题下方");
    let row = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "饼图" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("饼图选项");
    click(&ctx, &mut app, &mut frame, row);
    assert!(
        app.doc.source().contains("```mermaid"),
        "点模板应插入 mermaid 围栏，实际 {:?}",
        app.doc.source()
    );
}

/// 七个功能区选项卡：开始/插入/高级有按钮，其余先留白；点选项卡能来回切。
#[test]
fn toolbar_tabs_switch_between_button_areas_and_blank_placeholders() {
    fn toolbox_text(shapes: &[egui::epaint::ClippedShape], label: &str) -> bool {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let y = t.pos.y + t.galley.rect.center().y;
                y > TOOLBOX_AREA_TOP && y < TOP_BARS_HEIGHT
            }
            _ => false,
        })
    }
    fn text_center(
        shapes: &[egui::epaint::ClippedShape],
        label: &str,
        min_y: f32,
        max_y: f32,
    ) -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.y > min_y && p.y < max_y).then_some(p)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("未找到「{label}」"))
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            run_real_frame(ctx, app, frame, vec![]);
        }
    }
    let tab_range = (
        TITLEBAR_HEIGHT + 1.0,
        TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT,
    );
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::Start);
    assert!(text_center(&shapes, "加粗", TOOLBOX_AREA_TOP, TOP_BARS_HEIGHT).x > 0.0);

    // 原「代码和公式」选项卡已隐藏，6 个按钮并入「高级」页。
    let tab = text_center(&shapes, "高级", tab_range.0, tab_range.1);
    click(&ctx, &mut app, &mut frame, tab);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::Advanced);
    for label in ["行内代码", "代码块", "代码组", "快照", "关系图", "统计"] {
        assert!(toolbox_text(&shapes, label), "高级页应有「{label}」盒子");
    }
    assert!(
        toolbox_text(&shapes, "公式"),
        "三种公式已收进「公式」下拉盒"
    );
    assert!(!toolbox_text(&shapes, "代码"), "不该再有汇总的「代码」盒子");

    // 「视图」仍是留白占位，点它不该画出工具盒子。
    let tab = text_center(&shapes, "视图", tab_range.0, tab_range.1);
    click(&ctx, &mut app, &mut frame, tab);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::View);
    assert!(
        !shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Rect(r)
            if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5)),
        "留白选项卡不该画工具盒子"
    );

    let tab = text_center(&shapes, "插入", tab_range.0, tab_range.1);
    click(&ctx, &mut app, &mut frame, tab);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::Insert);
    assert!(text_center(&shapes, "图片", TOOLBOX_AREA_TOP, TOP_BARS_HEIGHT).x > 0.0);
    // 「加粗」只属于开始选项卡。
    assert!(
        !shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t)
            if t.galley.text() == "加粗" && t.pos.y > TOOLBOX_AREA_TOP)),
        "插入选项卡不该出现开始选项卡的加粗"
    );

    let tab = text_center(&shapes, "开始", tab_range.0, tab_range.1);
    click(&ctx, &mut app, &mut frame, tab);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::Start);
    assert!(text_center(&shapes, "加粗", TOOLBOX_AREA_TOP, TOP_BARS_HEIGHT).x > 0.0);
    // 快照 / 关系图 / 统计已迁走，开始页不再有这三个盒子。
    assert!(
        !toolbox_text(&shapes, "快照")
            && !toolbox_text(&shapes, "关系图")
            && !toolbox_text(&shapes, "统计"),
        "开始页不该再有快照 / 关系图 / 统计"
    );

    let tab = text_center(&shapes, "高级", tab_range.0, tab_range.1);
    click(&ctx, &mut app, &mut frame, tab);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.toolbar_tab, ToolbarTab::Advanced);
    for label in ["快照", "关系图", "统计"] {
        assert!(toolbox_text(&shapes, label), "高级页应有「{label}」盒子");
    }
    assert!(!toolbox_text(&shapes, "加粗"), "高级页不该出现开始页的加粗");
}

/// 选项卡行最右侧的折叠按钮：点一下收起下半工具区（工具条只剩 0.7 cm），再点展开。
#[test]
fn toolbar_collapse_button_folds_tool_area() {
    fn chevron_center(shapes: &[egui::epaint::ClippedShape]) -> egui::Pos2 {
        // chevron 是选项卡行 y 范围内最右侧的短线段（选项卡下划线居中）。
        let pts: Vec<egui::Pos2> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::LineSegment { points, .. }
                    if points[0].y > TITLEBAR_HEIGHT
                        && points[1].y < TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT
                        && points[0].x > 1150.0 =>
                {
                    Some(*points)
                }
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!pts.is_empty(), "选项卡行最右侧应有折叠 chevron 图标");
        let left = pts.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        let right = pts.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
        let top = pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let bottom = pts.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        let center_x = (left + right) * 0.5;
        // V / ∧ 的两个端点必须同高且分居中线两侧。旧的 down 态把一端画成
        // (6, 3) 水平尾巴，端点落在中线和右边——这里直接钉住对称性。
        let at_extreme = |y: f32| {
            // 两条线段共用顶点，顶点会被收集两次；按 x 去重再看端点。
            let mut xs: Vec<f32> = pts
                .iter()
                .filter(|p| (p.y - y).abs() < 0.5)
                .map(|p| p.x)
                .collect();
            xs.sort_by(|a, b| a.total_cmp(b));
            xs.dedup_by(|a, b| (*a - *b).abs() < 0.5);
            xs
        };
        let ends = if at_extreme(top).len() == 2 {
            at_extreme(top)
        } else {
            assert_eq!(at_extreme(bottom).len(), 2, "chevron 应有两条对称斜线");
            at_extreme(bottom)
        };
        assert!(
            ends.iter().any(|x| *x < center_x) && ends.iter().any(|x| *x > center_x),
            "chevron 两端应分居中线两侧，实际 {ends:?} / center {center_x}"
        );
        egui::pos2(center_x, (top + bottom) * 0.5)
    }

    fn click_chevron(
        ctx: &egui::Context,
        app: &mut MarkdApp,
        frame: &mut eframe::Frame,
        p: egui::Pos2,
    ) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();

    // 初始展开：工具条 3.2 cm，下半区画出工具按钮。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let toolbar = shapes
        .iter()
        .find(|cs| (cs.clip_rect.min.y - TITLEBAR_HEIGHT).abs() < 0.01)
        .expect("标题栏下方应有工具条面板");
    assert!(
        (toolbar.clip_rect.height() - TOOLBAR_HEIGHT).abs() < 0.01,
        "初始应为展开的 3.2 cm，实际 {}",
        toolbar.clip_rect.height()
    );
    assert!(!app.toolbar_collapsed);
    let p = chevron_center(&shapes);

    click_chevron(&ctx, &mut app, &mut frame, p);
    assert!(app.toolbar_collapsed, "点最右侧 chevron 应折叠工具区");

    // 折叠后：工具条只剩 0.7 cm 选项卡行，下半区不再画盒子与按钮文字。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let toolbar = shapes
        .iter()
        .find(|cs| (cs.clip_rect.min.y - TITLEBAR_HEIGHT).abs() < 0.01)
        .expect("折叠后工具条面板仍在");
    assert!(
        (toolbar.clip_rect.height() - TOOLBAR_RESERVED_HEIGHT).abs() < 0.01,
        "折叠后工具条应只剩 0.7 cm，实际 {}",
        toolbar.clip_rect.height()
    );
    assert!(
        !shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t)
            if t.galley.text() == "加粗" && t.pos.y > TITLEBAR_HEIGHT)),
        "折叠后不该再画工具按钮"
    );
    assert!(
        !shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Rect(r)
            if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5)),
        "折叠后不该有工具盒子"
    );

    // 再点一下（图标换成向下 chevron）展开，工具区恢复。
    let p = chevron_center(&shapes);
    click_chevron(&ctx, &mut app, &mut frame, p);
    assert!(!app.toolbar_collapsed, "再点 chevron 应展开工具区");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::Shape::Text(t)
            if t.galley.text() == "加粗" && t.pos.y > TITLEBAR_HEIGHT)),
        "展开后应恢复工具按钮"
    );
}

/// 工具区折叠按钮只画 chevron，不画圆角底色——图标要融进选项卡行。
#[test]
fn toolbar_collapse_chevron_has_no_background() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();

    fn chevron_center(shapes: &[egui::epaint::ClippedShape]) -> egui::Pos2 {
        let pts: Vec<egui::Pos2> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::LineSegment { points, .. }
                    if points[0].y > TITLEBAR_HEIGHT
                        && points[1].y < TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT
                        && points[0].x > 1150.0 =>
                {
                    Some(*points)
                }
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!pts.is_empty(), "选项卡行最右侧应有折叠 chevron");
        let xs: Vec<f32> = pts.iter().map(|p| p.x).collect();
        let ys: Vec<f32> = pts.iter().map(|p| p.y).collect();
        egui::pos2(
            (xs.iter().copied().fold(f32::INFINITY, f32::min)
                + xs.iter().copied().fold(f32::NEG_INFINITY, f32::max))
                * 0.5,
            (ys.iter().copied().fold(f32::INFINITY, f32::min)
                + ys.iter().copied().fold(f32::NEG_INFINITY, f32::max))
                * 0.5,
        )
    }
    fn assert_no_pad(shapes: &[egui::epaint::ClippedShape], p: egui::Pos2) {
        let pads = shapes
            .iter()
            .filter(|cs| {
                matches!(&cs.shape, egui::Shape::Rect(r)
                    if r.fill != egui::Color32::TRANSPARENT
                        && (16.0..20.0).contains(&r.rect.width())
                        && (16.0..20.0).contains(&r.rect.height())
                        && r.corner_radius.sw > 0
                        && r.rect.contains(p))
            })
            .count();
        assert_eq!(pads, 0, "折叠图标周围不该有圆角底色（{p:?}）");
    }

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = chevron_center(&shapes);
    assert_no_pad(&shapes, p);
    // 悬停态也不许冒出底板（旧实现 hover 时底色反而更深）。
    let (shapes, _) = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(p)],
    );
    assert_no_pad(&shapes, chevron_center(&shapes));
}

/// 工具盒子放得下时整组居中；21 个盒子在 1280 宽窗口放不下，改为单行横向滚动。
#[test]
fn toolbar_button_boxes_are_centered() {
    fn box_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Rect> {
        let rects: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Rect(r)
                    if (r.rect.width() - TOOLBOX_WIDTH).abs() < 0.5
                        && (r.rect.height() - TOOLBOX_HEIGHT).abs() < 0.5 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        assert!(!rects.is_empty(), "当前选项卡应画出工具盒子");
        rects
    }
    fn center(rects: &[egui::Rect]) -> f32 {
        let left = rects.iter().map(|r| r.left()).fold(f32::INFINITY, f32::min);
        let right = rects
            .iter()
            .map(|r| r.right())
            .fold(f32::NEG_INFINITY, f32::max);
        (left + right) * 0.5
    }

    // 1280 宽：开始页 16 个盒子（含「高亮」「字体颜色」、列表下拉）可能超出宽度；
    // 无论如何都只占一行，放不下时从左侧铺到右侧（横向滚动），放得下时整组居中。
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let rects = box_rects(&shapes);
    assert!(
        rects.len() <= 16,
        "开始页最多 16 个盒子，实际 {}",
        rects.len()
    );
    let left = rects.iter().map(|r| r.left()).fold(f32::INFINITY, f32::min);
    let right = rects
        .iter()
        .map(|r| r.right())
        .fold(f32::NEG_INFINITY, f32::max);
    if left < 20.0 {
        assert!(
            right > 1250.0,
            "溢出时可见盒子应横向铺满视口，实际 {left}..{right}"
        );
    } else {
        assert!(
            ((left + right) * 0.5 - 640.0).abs() < 3.0,
            "放得下时应整组居中，实际 {left}..{right}"
        );
    }
    assert!(
        rects.iter().all(|r| (r.top() - rects[0].top()).abs() < 0.5),
        "下半区只够一行盒子，不能换行"
    );

    // 1800 宽：全部盒子放得下，整组应在窗口里居中。
    let ctx_wide = egui::Context::default();
    let mut app_wide = test_app();
    app_wide.home = false; // 工具条只在编辑态显示
    let mut frame_wide = eframe::Frame::_new_kittest();
    let (shapes, _) =
        run_real_frame_ext_with_width(&ctx_wide, &mut app_wide, &mut frame_wide, vec![], 1800.0);
    let rects = box_rects(&shapes);
    assert_eq!(
        rects.len(),
        16,
        "宽窗口应画出开始页全部 16 个盒子，实际 {}",
        rects.len()
    );
    let start_center = center(&rects);
    assert!(
        (start_center - 900.0).abs() < 3.0,
        "宽窗口里开始页盒子组应居中，实际中心 {start_center}"
    );

    // 插入页拆走公式 / 代码两组后剩 13 个盒子，加「锚点」14 个，
    // 「警告 / 提示」合并成一个内容提示下拉盒后 15 个，
    // 「图片 / 上传图片」再合并成一个图片下拉盒——14 个；再加「批注」共 15 个，
    // 1280 宽下仍应居中。
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let insert_rects = box_rects(&shapes);
    assert_eq!(
        insert_rects.len(),
        15,
        "插入页应有 15 个盒子，实际 {}",
        insert_rects.len()
    );
    let insert_center = center(&insert_rects);
    assert!(
        (insert_center - 640.0).abs() < 3.0,
        "插入页盒子组也应居中，实际中心 {insert_center}"
    );

    // 「代码和公式」选项卡已隐藏，代码 3 个并入高级页，三种公式收进一个下拉；
    // 高级页共 7 个盒子，1280 宽下应整组居中。
    app.toolbar_tab = ToolbarTab::Advanced;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let advanced_rects = box_rects(&shapes);
    assert_eq!(
        advanced_rects.len(),
        7,
        "高级页应有 7 个盒子（原 3 + 代码 3 + 公式下拉），实际 {}",
        advanced_rects.len()
    );
    let advanced_center = center(&advanced_rects);
    assert!(
        (advanced_center - 640.0).abs() < 3.0,
        "高级页盒子组也应居中，实际中心 {advanced_center}"
    );

    // 工具页：两个导出 + 图片上云 + 两个比对占位 + YAML Front Matter + 查找和替换，共 7 个盒子。
    app.toolbar_tab = ToolbarTab::Tools;
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let tools_rects = box_rects(&shapes);
    assert_eq!(
        tools_rects.len(),
        7,
        "工具页应有 7 个盒子，实际 {}",
        tools_rects.len()
    );
    let tools_center = center(&tools_rects);
    assert!(
        (tools_center - 640.0).abs() < 3.0,
        "工具页盒子组也应居中，实际中心 {tools_center}"
    );
}

/// 快照 / 关系图 / 统计已从「开始」迁到「高级」选项卡；「查找和替换」迁到「工具」。
#[test]
fn toolbar_advanced_tab_holds_snapshot_graph_and_stats() {
    // 用宽窗口，保证整组盒子都画得出来（1280 宽下开始页会横向滚动）。
    const WIDTH: f32 = 1800.0;

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    fn paint(
        ctx: &egui::Context,
        app: &mut MarkdApp,
        frame: &mut eframe::Frame,
        events: Vec<egui::Event>,
    ) -> Vec<egui::epaint::ClippedShape> {
        run_real_frame_stable_ext_with_width(ctx, app, frame, events, WIDTH).0
    }

    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            paint(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            paint(ctx, app, frame, vec![]);
        }
    }

    let moved = ["快照", "关系图", "统计"];

    // 开始页：三个迁移按钮与「查找和替换」都不再出现。
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false; // 工具条只在编辑态显示
    let mut frame = eframe::Frame::_new_kittest();
    let shapes = paint(&ctx, &mut app, &mut frame, vec![]);
    for label in moved {
        assert!(
            label_pos(&shapes, label).is_none(),
            "「{label}」不该再留在开始页"
        );
    }
    assert!(
        label_pos(&shapes, "查找和替换").is_none(),
        "「查找和替换」已迁到工具页，不该再留在开始页"
    );

    // 高级页：三个按钮都在，且没有「查找和替换」。
    app.toolbar_tab = ToolbarTab::Advanced;
    let shapes = paint(&ctx, &mut app, &mut frame, vec![]);
    for label in moved {
        assert!(
            label_pos(&shapes, label).is_some(),
            "高级页应有独立的「{label}」盒子"
        );
    }
    assert!(
        label_pos(&shapes, "查找和替换").is_none(),
        "高级页不该有「查找和替换」"
    );

    // 工具页：迁移过来的「查找和替换」在，点它要能打开替换面板。
    app.toolbar_tab = ToolbarTab::Tools;
    let shapes = paint(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "查找和替换").expect("工具页应有「查找和替换」盒子");
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.find.open, "点工具页「查找和替换」应打开查找面板");

    // 真实点一下「统计」，确认盒子仍绑定正确命令（纯 UI 状态，不写盘不起线程）。
    app.toolbar_tab = ToolbarTab::Advanced;
    let shapes = paint(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "统计").unwrap_or_else(|| panic!("未找到「统计」"));
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.stats.open, "点高级页「统计」应打开写作统计面板");
}

/// 主界面只留新建/打开、搜索和最近文档；工具条、导航项与模板区都不渲染。
#[test]
fn home_view_only_has_actions_search_and_recent_table() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.config.recent = vec![format!("{}/Cargo.toml", env!("CARGO_MANIFEST_DIR"))];
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let has = |text: &str| {
        shapes.iter().any(|cs| {
            matches!(
                &cs.shape,
                egui::Shape::Text(t)
                    if t.galley.text() == text && t.pos.y > TITLEBAR_HEIGHT
            )
        })
    };
    for text in [
        "＋   新建",
        "打开",
        "搜索文件、模板…",
        "最近文档",
        "来源",
        "打开时间排序",
        "文件大小",
        "本地文件",
        "Cargo.toml",
        // 侧栏占位导航（照参考图加回）：工作台/云文件/团队空间/回收站 + 底部两项。
        "工作台",
        "云文件",
        "团队空间",
        "回收站",
        "个人中心",
        "选项",
    ] {
        assert!(has(text), "主界面应渲染「{text}」");
    }
    for text in ["开始", "推荐", "空白文档", "插入"] {
        assert!(!has(text), "主界面不应渲染「{text}」");
    }
}

/// 侧栏占位导航：点「云文件」只把高亮挪过去，不离开主界面、不打开任何文档。
/// 后续接上真实业务时，这条测试应改成断言对应页面/动作。
#[test]
fn home_nav_click_only_moves_highlight() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.home_nav, 0, "默认应高亮第一项「工作台」");

    let target = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "云文件" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("应渲染「云文件」导航行");

    // egui 的 clicked 在松开帧触发：先按下、再松开。
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }],
    );
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerButton {
            pos: target,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    assert_eq!(app.home_nav, 1, "点击「云文件」后高亮应挪过去");
    assert!(app.home, "点占位导航不应离开主界面");
}

/// 活动标签要和下方页面「一体化」（Chrome 式新标签页）：胶囊用内容区底色
/// （theme.bg）填充并向下延伸到标题栏底缘，而不是一块悬空的灰色药丸。
#[test]
fn active_tab_chip_merges_with_content_below() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document(); // 开一个「新建标签页一」，标签条随即出现。
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    let label = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "新建标签页一" => Some(t.pos.x),
            _ => None,
        })
        .expect("标题栏应有「新建标签页一」标签");

    // 同一列上必须有一块 theme.bg 矩形填充，且底缘一直铺到标题栏底部。
    let has_bg_strip = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => {
            r.fill == app.theme.bg
                && r.rect.min.x <= label
                && r.rect.max.x >= label
                && r.rect.min.y < 20.0
                && r.rect.max.y >= TITLEBAR_HEIGHT - 0.5
        }
        _ => false,
    });
    assert!(
        has_bg_strip,
        "活动标签应有延伸到标题栏底缘的 theme.bg 填充（一体化画法）"
    );

    // 底缘圆角：页签四个角都圆，尤其底部两角要把 fill 柔和地收进页面，
    // 不能再退回上一版的「顶圆底直角」硬切。
    let has_rounded_bottom = shapes.iter().any(|cs| match &cs.shape {
        egui::Shape::Rect(r) => {
            r.fill == app.theme.bg
                && r.rect.min.x <= label
                && r.rect.max.x >= label
                && r.corner_radius.sw > 0
                && r.corner_radius.se > 0
        }
        _ => false,
    });
    assert!(has_rounded_bottom, "活动标签底缘两角应有圆角，柔和收进页面");
}

/// 插入选项卡的「视频」盒子：点开弹窗，粘贴 B 站链接后插入 ```video 围栏；
/// 认不出的链接不动文档。
#[test]
fn toolbar_video_box_opens_dialog_and_inserts_fence() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    // 「视频」只在插入页出现。
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        label_pos(&shapes, "视频").is_none(),
        "「视频」应只放在插入选项卡里"
    );
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "视频").expect("插入页应有「视频」盒子");

    // 真实点击：打开弹窗而不是直接插模板（链接要先认得出是 B 站）。
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.video_dialog.open, "点「视频」应打开插入视频弹窗");
    assert!(
        !app.doc.source().contains("```video"),
        "没填链接前不该改文档：{:?}",
        app.doc.source()
    );

    // 粘贴 B 站链接后确认：插入围栏、弹窗关闭、状态栏给出视频标识。
    app.new_document();
    app.video_dialog.url = "https://www.bilibili.com/bangumi/play/ep406221".to_string();
    app.confirm_video_dialog();
    let src = app.doc.source();
    assert!(
        src.contains("```video\nhttps://www.bilibili.com/bangumi/play/ep406221"),
        "{src:?}"
    );
    assert!(!app.video_dialog.open, "插入后弹窗应关闭");
    assert!(
        app.status.contains("ep406221"),
        "状态栏应报视频标识：{}",
        app.status
    );
    // 围栏块不进编辑态：卡片直接以渲染态显示（与插图一致）。
    let video_idx = crate::ast::parse(&src)
        .iter()
        .position(|b| matches!(b, crate::ast::Block::Code { lang, .. } if lang == "video"))
        .expect("应有 video 围栏块");
    assert!(
        app.editor.active > video_idx,
        "活动块应落在视频块之后，让卡片可见：active={}, video_idx={video_idx}",
        app.editor.active
    );

    // 认不出的链接：文档不动，状态栏说明原因。
    app.new_document();
    let before = app.doc.source();
    app.video_dialog.url = "https://example.com/not-a-bilibili-video".to_string();
    app.video_dialog.open = true;
    app.confirm_video_dialog();
    assert_eq!(app.doc.source(), before, "无效链接不该改文档");
    assert!(
        app.status.contains("认不出"),
        "状态栏应提示识别失败：{}",
        app.status
    );
    assert!(
        app.video_dialog.open,
        "识别失败时弹窗保持打开，可改链接重试"
    );

    // 空链接同样不动文档。
    app.video_dialog.url = "   ".to_string();
    app.confirm_video_dialog();
    assert_eq!(app.doc.source(), before);
    assert!(app.status.contains("请先粘贴"), "{}", app.status);
}

/// 插入选项卡的「文件」盒子：点开弹窗 → 填本地路径 → 插入 `[名](路径)` 链接；
/// 认不出类型的地址与空地址都不动文档。附件不复制文件，所以这里只验链接形状。
#[test]
fn toolbar_file_box_opens_dialog_and_inserts_attachment_link() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    // 「文件」只在插入页出现。
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        label_pos(&shapes, "文件").is_none(),
        "「文件」应只放在插入选项卡里"
    );
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "文件").expect("插入页应有「文件」盒子");

    // 真实点击：打开弹窗，文档一个字都不该动。
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.attachment_dialog.open, "点「文件」应打开插入文件弹窗");
    let before = app.doc.source();

    // 空地址不动文档。
    app.attachment_dialog.url = "   ".to_string();
    app.confirm_attachment_dialog();
    assert_eq!(app.doc.source(), before, "空地址不该改文档");
    assert!(app.status.contains("请先粘贴"), "{}", app.status);

    // 认不出类型的地址（无扩展名）同样不动文档，弹窗留着改。
    app.attachment_dialog.url = "https://example.com/download".to_string();
    app.confirm_attachment_dialog();
    assert_eq!(app.doc.source(), before, "认不出类型不该改文档");
    assert!(app.status.contains("认不出文件类型"), "{}", app.status);
    assert!(
        app.attachment_dialog.open,
        "失败时弹窗保持打开，可改地址重试"
    );

    // 带空格与中文的本地路径：写进文档时百分号编码，显示名用用户填的名字。
    // 相对还是绝对取决于当前文档存不存在路径，这里只钉住「名字 + 转义」这两件与文档无关的事。
    app.new_document();
    app.attachment_dialog.url = "/tmp/季度 报告 (最终).xlsx".to_string();
    app.attachment_dialog.name = "季度报告".to_string();
    app.attachment_dialog.open = true;
    app.confirm_attachment_dialog();
    let src = app.doc.source();
    assert!(
        src.contains("[季度报告](") && src.contains("%20报告%20%28最终%29.xlsx)"),
        "空格与括号应百分号编码后用「季度报告」作显示名：{src:?}"
    );
    assert!(!app.attachment_dialog.open, "插入成功后弹窗应关闭");
    assert!(
        app.status.contains("已插入") && app.status.contains("电子表格"),
        "状态栏应说明插入了什么：{}",
        app.status
    );
}

/// 点卡片预览不存在的本地附件：如实提示，不去起外部程序、也不动文档。
#[test]
fn preview_missing_local_attachment_reports() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let before = app.doc.source();
    app.preview_attachment("files/根本不存在.pdf", &ctx);
    assert!(
        app.status.contains("找不到本地文件") && app.status.contains("根本不存在.pdf"),
        "应提示找不到的文件名：{}",
        app.status
    );
    assert_eq!(app.doc.source(), before, "预览不该改文档");
    assert!(app.file_downloads.is_empty(), "本地路径不该起下载线程");
    assert!(!app.images.is_downloading("files/根本不存在.pdf"));
}

/// 「段落」菜单（Windows / Linux 的窗口内菜单栏）也要挂上插入视频与插入文件，
#[test]
fn paragraph_menu_exposes_video_command() {
    let items = menu_commands(MenuKind::Paragraph);
    let at = items
        .iter()
        .position(|c| *c == Command::Video)
        .expect("段落菜单应含插入视频");
    assert_eq!(items[at - 1], Command::Footnote, "视频应紧跟脚注");
    assert_eq!(items[at + 1], Command::Attachment, "插入文件应紧跟插入视频");
    assert_eq!(
        items[at + 2],
        Command::FrontMatter,
        "两个插入项都应在 Front Matter 之前"
    );
    assert_eq!(Command::Video.label(), "插入视频（哔哩哔哩）");
    assert_eq!(Command::Attachment.label(), "插入文件（PDF/Word/Excel…）");
}

/// 正文区（工具条下方）里某段文字的中心点，用来当点击坐标。
fn body_text_center(shapes: &[egui::epaint::ClippedShape], want: &str) -> Option<egui::Pos2> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == want => {
            let p = t.pos + t.galley.rect.center().to_vec2();
            (p.y > TOP_BARS_HEIGHT).then_some(p)
        }
        _ => None,
    })
}

/// 开始选项卡的「换行」盒子：真实点击在段落光标处插裸换行（编辑态即断行），撤销可回退；
/// 表格里点进单元格后再按，标签要写进那一格的源码。
/// 命令面板与标签口径（label / all）也在这里一起验，防止只加了按钮没登记命令。
#[test]
fn toolbar_line_break_box_inserts_tag() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    // 命令登记：命令面板列得出、标签读得通
    assert!(
        Command::all().contains(&Command::LineBreak),
        "命令面板应含「换行」"
    );
    assert_eq!(Command::LineBreak.label(), "换行");

    // 段落：先点进文字左缘把光标落到段首，再按「换行」
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.editor.active = 0;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let body = body_text_center(&shapes, "第一段文字").expect("编辑态应画出整段源码");
    // 点正文中心偏左 10px：落点必须严格在段中而不是段尾，否则「插到光标处」和
    // 「追加到末尾」这两种实现分不出来。注意不能再往左，行号栏以右才算正文，
    // 落在栏上会被判成点空白、光标直接跳到段尾。
    click(&ctx, &mut app, &mut frame, body - egui::vec2(10.0, 0.0));
    let caret = app.editor.last_cursor;
    assert!(
        (1..4).contains(&caret),
        "点段落前半应把光标落在段中，实际 {caret}"
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    // 图标名写错会掉进 toolbar_icon 的兜底分支，画出一个「?」——这里顺手把
    // 开始页整排盒子的图标名一起验掉，不只验「换行」这一个。
    let fallback_icons: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "?" => {
                let c = t.pos + t.galley.rect.center().to_vec2();
                (c.y > TOOLBOX_AREA_TOP && c.y < TOP_BARS_HEIGHT).then_some(c.to_string())
            }
            _ => None,
        })
        .collect();
    assert!(
        fallback_icons.is_empty(),
        "开始页有盒子落在兜底「?」图标上（图标名拼错）：{fallback_icons:?}"
    );
    let p = label_pos(&shapes, "换行").expect("开始页应有「换行」盒子");
    click(&ctx, &mut app, &mut frame, p);
    let expect: String = {
        let chars: Vec<char> = "第一段文字".chars().collect();
        let mut out: Vec<char> = chars[..caret].to_vec();
        out.push('\n');
        out.extend(&chars[caret..]);
        out.into_iter().collect()
    };
    assert_eq!(app.doc.source(), expect, "点「换行」应在光标处断行");
    app.execute(Command::Undo, &ctx);
    assert_eq!(app.doc.source(), "第一段文字", "换行应可撤销");

    // 表格：先点进单元格，再按「换行」
    let mut app2 = test_app();
    app2.doc = Document::new("| A | B |\n| --- | --- |\n| 甲 | 乙 |", None);
    app2.home = false;
    app2.toolbar_tab = ToolbarTab::Start;
    app2.editor.active = 0;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app2, &mut frame, vec![]);
    let cell = body_text_center(&shapes, "甲").expect("应画出单元格文字「甲」");
    click(&ctx, &mut app2, &mut frame, cell);
    assert_eq!(
        app2.editor.table_cell.map(|(_, r, c, _)| (r, c)),
        Some((1, 0)),
        "点进单元格后应记住所在格：{:?}",
        app2.editor.table_cell
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app2, &mut frame, vec![]);
    let p = label_pos(&shapes, "换行").expect("开始页应有「换行」盒子");
    click(&ctx, &mut app2, &mut frame, p);
    assert!(
        app2.doc.source().contains("甲<br>") || app2.doc.source().contains("<br>甲"),
        "标签应写进光标所在的单元格：{:?}",
        app2.doc.source()
    );
}

/// 表格单元格里点「换行」：编辑态也要真的断成两行，不能只把 <br> 当字面文本画出来。
#[test]
fn table_cell_line_break_shows_two_visual_lines() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.doc = Document::new("| A | B |\n| --- | --- |\n| 甲乙 | 丙 |", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let cell = body_text_center(&shapes, "甲乙").expect("应画出单元格文字");
    click(&ctx, &mut app, &mut frame, cell);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "换行").expect("应有换行盒子");
    click(&ctx, &mut app, &mut frame, p);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains('\n')),
        "表格点换行后编辑态应真的断行，实际 {texts:?}"
    );
}

/// 段落里点「换行」：绘制出的 galley 必须真的断成两行（用户报「标题能换、段落不能」）。
#[test]
fn paragraph_line_break_shows_two_visual_lines() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字", None);
    app.home = false;
    app.editor.active = 0;
    app.editor.last_cursor = 2;
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    app.execute(Command::LineBreak, &ctx);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("\n")),
        "段落换行后编辑缓冲应真的断成两行，实际 {texts:?}"
    );
    assert!(
        app.doc.blocks.len() == 1,
        "段内换行不该新建空块：{:?}",
        app.doc.source()
    );
}

/// 真实鼠标复现：多块文档里点中段某段再点「换行」盒子，换行必须落在被点的那段，
/// 活动块不能被按钮点击甩回开头/末尾（“有时跳首页、有时不动”）。
#[test]
fn real_click_line_break_stays_on_clicked_paragraph() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    let src = (0..12)
        .map(|i| format!("第{i}段独立正文文字"))
        .collect::<Vec<_>>()
        .join("\n\n");
    app.doc = Document::new(&src, None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let target = body_text_center(&shapes, "第2段独立正文文字").expect("第 2 段一定在视口内");
    click(&ctx, &mut app, &mut frame, target);
    let clicked_active = app.editor.active;
    // 文档用 \n\n 连接会插入 Blank 块：第 2 段对应块下标 4
    assert_eq!(
        clicked_active, 4,
        "点第 2 段应让它成为活动块，实际 {clicked_active}"
    );

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "换行").expect("开始页应有「换行」盒子");
    click(&ctx, &mut app, &mut frame, p);

    assert_eq!(
        app.editor.active,
        clicked_active,
        "点换行后活动块应保持 4，实际 {}（doc={:?}）",
        app.editor.active,
        app.doc.source()
    );
    assert!(
        app.doc.blocks[clicked_active].source().contains('\n'),
        "换行应写进被点的第 2 段，实际各块：{:?}",
        app.doc
            .blocks
            .iter()
            .map(|b| b.source())
            .collect::<Vec<_>>()
    );
}

/// 没点进任何段落、活动块停在默认块 0 时点「换行」：不该凭空在开头改文档。
/// （用户报“点换行有时跳回首页”对应这种入口态）
#[test]
fn line_break_without_clicked_paragraph_is_refused() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    let src = (0..6)
        .map(|i| format!("第{i}段独立正文文字"))
        .collect::<Vec<_>>()
        .join("\n\n");
    app.doc = Document::new(&src, None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    let before = app.doc.source();

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos_for_test(&shapes, "换行");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        before,
        "没点进段落时点换行不该改动开头那段：{:?}",
        app.doc.source()
    );
}

fn label_pos_for_test(shapes: &[egui::epaint::ClippedShape], label: &str) -> egui::Pos2 {
    shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
        .expect("应找到工具条盒子")
}

/// 多块文档里点段落再点换行：活动块不能被按钮点击甩走、滚动位置不能被拉回顶部。
#[test]
fn paragraph_line_break_keeps_active_block_and_scroll() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    let src = (0..12)
        .map(|i| format!("第 {i} 段文字，用来把文档撑长以便滚动到中段。"))
        .collect::<Vec<_>>()
        .join("\n\n");
    app.doc = Document::new(&src, None);
    app.home = false;
    app.editor.active = 6;

    // 先跑一帧让排版稳定，记录基线
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let before_active = app.editor.active;
    app.execute(Command::LineBreak, &ctx);
    assert_eq!(
        app.editor.scroll_req, None,
        "换行不能挂滚动请求（会把视口拉到活动块/顶部）"
    );
    assert!(!app.editor.scroll_top, "换行不能要求滚到顶部");
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.editor.active, before_active,
        "点换行后活动块应保持，实际从 {before_active} 变成 {}",
        app.editor.active
    );
}

/// 「插入 → HTML 内嵌」盒子：命令登记、真实点盒子开弹窗、预设填入、确认后落文档、
/// 撤销可回退；不像 MD 的片段一律拒绝。
#[test]
fn toolbar_html_embed_box_inserts_tags() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    // 命令登记：命令面板列得出、标签读得通
    assert!(
        Command::all().contains(&Command::HtmlEmbed),
        "命令面板应含「插入 HTML 内嵌」"
    );
    assert_eq!(
        Command::HtmlEmbed.label(),
        "插入 HTML 内嵌（颜色/提示框/分割线）"
    );

    // 插入选项卡上要有这个盒子，且图标没落到兜底「?」
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.editor.active = 0;
    // 盒子只登记在「插入」页：先在开始页确认它不出现，再切到插入页确认它出现，
    // 免得把按钮加错选项卡也能过。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        label_pos(&shapes, "HTML 内嵌").is_none(),
        "「HTML 内嵌」只应出现在插入选项卡"
    );
    app.toolbar_tab = ToolbarTab::Insert;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let fallback: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "?" => {
                let c = t.pos + t.galley.rect.center().to_vec2();
                (c.y > TOOLBOX_AREA_TOP && c.y < TOP_BARS_HEIGHT).then_some(c.to_string())
            }
            _ => None,
        })
        .collect();
    assert!(
        fallback.is_empty(),
        "插入页有盒子落在兜底「?」图标上（图标名拼错）：{fallback:?}"
    );
    let p = label_pos(&shapes, "HTML 内嵌").expect("插入页应有「HTML 内嵌」盒子");

    // 点盒子 → 弹窗带默认模板 → 直接确认 → span 落在光标处
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.html_dialog.open, "点盒子应打开弹窗");
    assert!(
        app.html_dialog.text.starts_with("<span style="),
        "弹窗应预填文字样式模板：{:?}",
        app.html_dialog.text
    );
    let caret = app.editor.last_cursor;
    app.confirm_html_dialog();
    assert!(
        app.doc
            .source()
            .contains("<span style=\"color:red; font-size:18px;\">"),
        "span 模板应写进正文：{:?}",
        app.doc.source()
    );
    assert_eq!(
        app.editor.caret_req,
        Some((0, caret + app.html_dialog.text.chars().count().max(1))),
        "光标应落到插入片段之后"
    );
    assert!(!app.html_dialog.open, "插入后弹窗应关闭");
    app.execute(Command::Undo, &ctx);
    assert_eq!(app.doc.source(), "第一段文字", "插入应可撤销");

    // 分割线预设：整块插入，前后各留一块
    app.html_dialog.text = "<hr>".to_string();
    app.html_dialog.open = true;
    app.editor.last_cursor = 2;
    app.confirm_html_dialog();
    let blocks = crate::ast::parse(&app.doc.source());
    assert!(
        blocks
            .iter()
            .any(|b| matches!(b, crate::ast::Block::Rule { .. })),
        "hr 预设应插成分隔线块：{:?}",
        app.doc.source()
    );
    assert!(
        app.doc.source().contains("第一段文字"),
        "整块插入不该吃掉原有正文：{:?}",
        app.doc.source()
    );

    // 提示框预设：div 块
    app.doc = Document::new("正文", None);
    app.editor = EditorState::default();
    app.editor.active = 0;
    app.html_dialog.text = "<div style=\"background:#eee; padding:10px;\">提示框</div>".to_string();
    app.confirm_html_dialog();
    assert!(
        app.doc.source().contains("<div style=\"background:#eee;"),
        "div 模板应整块插入：{:?}",
        app.doc.source()
    );

    // 不像 HTML 的内容：拒绝且不动文档
    let before = app.doc.source();
    app.html_dialog.text = "just words".to_string();
    app.html_dialog.open = true;
    app.confirm_html_dialog();
    assert_eq!(app.doc.source(), before, "非 HTML 片段不应写进文档");
    assert!(app.html_dialog.open, "拒绝时弹窗应留着让用户改");
    assert!(
        app.status.contains("HTML") || app.status.contains("标签"),
        "要给出可读提示：{}",
        app.status
    );
}

/// 弹窗本体：四个预设按钮填模板、点「插入」才落文档、「取消」只关窗；校验不过时
/// 文档不动、窗留着。全程走真实点击（`MarkdApp::windows` 层），保证用户点得到这些控件。
#[test]
fn html_dialog_presets_insert_and_cancel() {
    // 挂上弹窗的第一帧只登记区域、不画内容，取快照固定跑两帧
    let snapshot = |ctx: &egui::Context, app: &mut MarkdApp| -> Vec<egui::epaint::ClippedShape> {
        run_frame_with_windows(ctx, app, vec![]);
        run_frame_with_windows(ctx, app, vec![])
    };
    let widget = |shapes: &[egui::epaint::ClippedShape], label: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    };
    let click = |ctx: &egui::Context, app: &mut MarkdApp, p: egui::Pos2| {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_frame_with_windows(ctx, app, ev);
        }
        run_frame_with_windows(ctx, app, vec![])
    };
    // 工具条选项卡也叫「插入」，只取和「取消」同一行的那一处
    let insert_btn = |shapes: &[egui::epaint::ClippedShape], cancel: egui::Pos2| -> egui::Pos2 {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == "插入" => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.y > TOP_BARS_HEIGHT).then_some(p)
                }
                _ => None,
            })
            .min_by_key(|p| ((p.y - cancel.y).abs() * 1000.0) as i64)
            .expect("弹窗应有「插入」按钮")
    };

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("正文", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.editor.active = 0;
    // 先跑一帧常规画面：中文字体在这一步装好，弹窗帧才排得出文字
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    // 命令面板那条路（快速打开里选「插入 HTML 内嵌」）应开同一个弹窗
    app.execute(Command::HtmlEmbed, &ctx);
    assert!(app.html_dialog.open, "命令应打开弹窗");
    assert!(
        app.html_dialog.text.starts_with("<span style="),
        "弹窗应预填文字样式模板：{:?}",
        app.html_dialog.text
    );
    let shapes = snapshot(&ctx, &mut app);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t == "插入 HTML 内嵌"),
        "应画出弹窗标题：{texts:?}"
    );
    for preset in ["文字样式", "提示框", "分割线", "换行"] {
        assert!(
            widget(&shapes, preset).is_some(),
            "弹窗应有「{preset}」预设按钮：{texts:?}"
        );
    }
    let cancel = widget(&shapes, "取消").expect("弹窗应有「取消」按钮");
    let ins = insert_btn(&shapes, cancel);
    assert!(
        (ins.y - cancel.y).abs() < 30.0,
        "「插入」应与「取消」同排：{ins:?} {cancel:?}"
    );

    // 点预设只换框里的模板，文档要等「插入」才动
    click(
        &ctx,
        &mut app,
        widget(&shapes, "分割线").expect("分割线预设"),
    );
    assert_eq!(app.html_dialog.text, "<hr>", "点「分割线」应填入 hr 模板");
    assert_eq!(app.doc.source(), "正文", "点预设不该改文档");
    let shapes = snapshot(&ctx, &mut app);
    click(
        &ctx,
        &mut app,
        widget(&shapes, "提示框").expect("重绘后仍有「提示框」预设"),
    );
    assert!(
        app.html_dialog.text.starts_with("<div style="),
        "点「提示框」应换成 div 模板：{:?}",
        app.html_dialog.text
    );

    // 「插入」：div 整块落进文档，窗口关闭
    let shapes = snapshot(&ctx, &mut app);
    let cancel = widget(&shapes, "取消").expect("弹窗应有「取消」按钮");
    click(&ctx, &mut app, insert_btn(&shapes, cancel));
    assert!(
        app.doc.source().contains("<div style=\"background:#eee;"),
        "div 模板应整块落进文档：{:?}",
        app.doc.source()
    );
    assert!(
        app.doc.source().contains("正文"),
        "整块插入不该吃掉原有正文"
    );
    assert!(!app.html_dialog.open, "插入后应关窗");

    // 校验不过：文档不动、窗留着
    app.execute(Command::HtmlEmbed, &ctx);
    app.html_dialog.text = "just words".to_string();
    let before = app.doc.source();
    let shapes = snapshot(&ctx, &mut app);
    let cancel = widget(&shapes, "取消").expect("弹窗应有「取消」按钮");
    click(&ctx, &mut app, insert_btn(&shapes, cancel));
    assert_eq!(app.doc.source(), before, "非法片段不应写文档");
    assert!(app.html_dialog.open, "非法片段时窗应留着");

    // 「取消」：只关窗
    let shapes = snapshot(&ctx, &mut app);
    let cancel = widget(&shapes, "取消").expect("弹窗应有「取消」按钮");
    click(&ctx, &mut app, cancel);
    assert!(!app.html_dialog.open, "取消应关窗");
    assert_eq!(app.doc.source(), before, "取消不应改文档");
}

/// 工具条「工具」页的 Pandoc 导出盒子：点击后先弹窗选格式，
/// 确认才按所选格式与文件名走后台导出（不再直接按偏好设置里的格式开跑）。
#[test]
fn toolbar_tools_tab_opens_pandoc_export_dialog() {
    const WIDTH: f32 = 1280.0;

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    fn widget(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_frame_with_windows(ctx, app, ev);
        }
        run_frame_with_windows(ctx, app, vec![]);
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Tools;
    // 指向一个必然不存在的可执行文件：确认导出后后台线程立刻失败，
    // 状态栏的变化就是「命令真的被派发」的证据。
    app.config.pandoc_path = "definitely-not-a-real-pandoc-xyz".to_string();
    let mut frame = eframe::Frame::_new_kittest();
    // 先跑一帧装中文字体，弹窗帧才排得出文字。
    run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);

    let shapes = run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH).0;
    let p = label_pos(&shapes, "Pandoc 导出").expect("工具页应有 Pandoc 导出盒子");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, ev, WIDTH);
    }
    assert!(app.pandoc_dialog.open, "点工具条按钮应打开格式选择弹窗");
    assert!(
        !app.status.contains("启动 pandoc 失败"),
        "打开弹窗时还不该启动导出：{}",
        app.status
    );
    assert_eq!(app.pandoc_dialog.format_id, "html5", "默认格式取自设置页");

    // 弹窗里应同时有格式列表、保存位置、文件名与确认按钮。
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let texts: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for label in [
        "Pandoc 导出",
        "导出格式",
        "保存位置",
        "文件名称",
        "Microsoft Word (.docx)",
        "导出",
    ] {
        assert!(
            texts.iter().any(|t| t == label),
            "弹窗缺少「{label}」：{texts:?}"
        );
    }

    // 选 Word：只改本次弹窗的格式，不写回偏好设置。
    let word = widget(&shapes, "Microsoft Word (.docx)").expect("格式列表应有 Word");
    click(&ctx, &mut app, word);
    assert_eq!(
        app.pandoc_dialog.format_id, "docx",
        "点格式项应切换选中格式"
    );
    assert_eq!(
        app.config.pandoc_format, "html5",
        "弹窗里的选择不该写回设置"
    );

    app.pandoc_dialog.name = "报告".to_string();
    app.pandoc_dialog.dir = std::env::temp_dir().to_string_lossy().to_string();
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let export = widget(&shapes, "导出").expect("弹窗应有「导出」按钮");
    click(&ctx, &mut app, export);
    assert!(!app.pandoc_dialog.open, "确认后应关窗");

    for _ in 0..20 {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        if app.status.contains("启动 pandoc 失败") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        app.status.contains("启动 pandoc 失败"),
        "确认导出后应派发 Pandoc 命令，实际状态：{}",
        app.status
    );
}

/// 弹窗里填的目录/文件名决定落盘路径，扩展名由格式决定。
#[test]
fn pandoc_export_target_uses_dialog_inputs() {
    let fmt = *crate::pandoc::format_by_id("docx").unwrap();
    let p = MarkdApp::pandoc_export_target("/tmp/导出", " 报告 ", &fmt);
    assert_eq!(p, PathBuf::from("/tmp/导出/报告.docx"));

    let blank = MarkdApp::pandoc_export_target("", "", &fmt);
    assert_eq!(
        blank.file_name().and_then(|s| s.to_str()),
        Some("untitled.docx")
    );
}

/// 「取消」只关窗，绝不启动导出。
#[test]
fn pandoc_export_dialog_cancel_does_not_export() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);

    app.execute(Command::ExportWithPandoc, &ctx);
    assert!(app.pandoc_dialog.open);
    // egui 窗口首帧先定尺寸，第二帧按钮才稳定出现在可点区域。
    run_frame_with_windows(&ctx, &mut app, vec![]);
    let shapes = run_frame_with_windows(&ctx, &mut app, vec![]);
    let cancel = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "取消" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("弹窗应有「取消」按钮");
    for ev in [
        vec![egui::Event::PointerMoved(cancel)],
        vec![pointer_button(cancel, true)],
        vec![pointer_button(cancel, false)],
    ] {
        run_frame_with_windows(&ctx, &mut app, ev);
    }
    assert!(!app.pandoc_dialog.open, "取消应关窗");
    assert!(app.status.is_empty(), "取消不该启动导出：{}", app.status);
}

/// 工具页「图片上云」盒子：点击后走一键上传链路（没配图床时给出配置提示）。
#[test]
fn toolbar_tools_tab_one_click_upload_dispatches() {
    const WIDTH: f32 = 1280.0;

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    assert!(Command::all().contains(&Command::UploadImages));

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Tools;
    app.config.image_host = crate::image_host::ImageHostKind::Disabled;
    app.doc = Document::new("![a](imgs/a.png)", None);
    let mut frame = eframe::Frame::_new_kittest();

    let shapes = run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH).0;
    let p = label_pos(&shapes, "图片上云").expect("工具页应有「图片上云」盒子");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, ev, WIDTH);
    }
    assert!(
        app.status.contains("图床平台"),
        "点「图片上云」应派发一键上传，实际状态：{}",
        app.status
    );
}

/// 工具页「PDF 导出」盒子：点击后直接派发后台打印任务，不弹格式选择窗。
#[test]
fn toolbar_tools_tab_pdf_button_dispatches_export() {
    const WIDTH: f32 = 1280.0;

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }

    assert_eq!(Command::ExportPdf.label(), "导出 PDF");
    assert!(Command::all().contains(&Command::ExportPdf));

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Tools;
    // 不存在的浏览器：后台线程立刻失败，状态栏就能证明命令被派发了。
    app.config.pdf_browser_path = "definitely-not-a-real-browser-xyz".to_string();
    let mut frame = eframe::Frame::_new_kittest();

    let shapes = run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH).0;
    let p = label_pos(&shapes, "PDF 导出").expect("工具页应有 PDF 导出盒子");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, ev, WIDTH);
    }
    assert!(!app.pandoc_dialog.open, "PDF 导出不该走 Pandoc 格式弹窗");
    for _ in 0..20 {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        if app.status.contains("启动浏览器失败") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        app.status.contains("启动浏览器失败"),
        "点 PDF 导出应派发后台任务，实际状态：{}",
        app.status
    );
}

/// 点击工具条的选项卡 / 折叠 / 撤销 / 格式按钮，正文焦点与光标都不能被带走。
/// 用户报的症状：点完按钮正文视图跳回文档开头，光标不再闪烁。
#[test]
#[allow(deprecated)] // Id::new 与编辑器实际用的 Id 口径一致
fn toolbar_clicks_keep_editor_focus_and_caret() {
    const WIDTH: f32 = 1280.0;
    let source = (0..30)
        .map(|i| format!("PARA_{i:02} 内容内容"))
        .collect::<Vec<_>>()
        .join("\n\n");

    /// 当前真正画出来的正文块编号范围（只看可见 y），用来抓「视口跳回开头」。
    fn visible_range(shapes: &[egui::epaint::ClippedShape]) -> (String, String) {
        let mut v: Vec<String> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => {
                    let s = t.galley.text().to_string();
                    if s.starts_with("PARA_") {
                        let p = t.pos + t.galley.rect.center().to_vec2();
                        if p.y > TOOLBOX_AREA_TOP && p.y < 800.0 {
                            Some(s)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .collect();
        v.sort();
        v.dedup();
        (
            v.first().cloned().unwrap_or_default(),
            v.last().cloned().unwrap_or_default(),
        )
    }

    /// 按文字找工具条上的点：tab=true 取选项卡行，否则取下半盒子里。
    fn toolbar_pos(shapes: &[egui::epaint::ClippedShape], label: &str, tab: bool) -> egui::Pos2 {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    let in_range = if tab {
                        p.y > TITLEBAR_HEIGHT && p.y < TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT
                    } else {
                        p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT
                    };
                    in_range.then_some(p)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("工具条上找不到「{label}」"))
    }

    // 每种点击都用全新的 app，避免上一种的状态干扰。
    // 前两组不编辑文档，光标必须原地不动；加粗会按命令语义移动光标，只验焦点与视口。
    // 原「撤销」图标已按用户要求从工具栏移除，撤销仍走 Cmd+Z 快捷键。
    let cases: [(&str, bool, fn(&[egui::epaint::ClippedShape]) -> egui::Pos2); 3] = [
        ("选项卡", true, |shapes| {
            toolbar_pos(shapes, "插入", true)
        }),
        ("折叠", true, |_| {
            egui::pos2(
                WIDTH - 30.0,
                TITLEBAR_HEIGHT + TOOLBAR_RESERVED_HEIGHT * 0.5,
            )
        }),
        ("加粗", false, |shapes| toolbar_pos(shapes, "加粗", false)),
    ];
    for (name, passive, locate) in cases {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.home = false;
        app.doc = Document::new(&source, None);
        app.editor.active = 20;
        app.editor.focus_req = Some(20);
        app.editor.last_cursor = 2;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..5 {
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        }
        // 滚到文档尾部，让光标所在块（20）仍可见但首页不可见。
        for _ in 0..8 {
            run_real_frame_stable_ext_with_width(
                &ctx,
                &mut app,
                &mut frame,
                vec![
                    egui::Event::PointerMoved(egui::pos2(WIDTH * 0.5, 400.0)),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, -300.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers: Default::default(),
                    },
                ],
                WIDTH,
            );
        }
        let (shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        // 以真实 TextEdit 里落定的光标作基准（程序设的 last_cursor 会被首帧
        // TextEdit 自带的光标范围覆盖，这属正常初始化）。
        let caret_before = app.editor.last_cursor;
        let before = visible_range(&shapes);
        assert!(
            before.0.starts_with("PARA_1"),
            "{name}: 夹具应先滚到文档尾部，实际 {before:?}"
        );
        let pos = locate(&shapes);
        for ev in [
            vec![egui::Event::PointerMoved(pos)],
            vec![pointer_button(pos, true)],
            vec![pointer_button(pos, false)],
        ] {
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, ev, WIDTH);
        }
        for _ in 0..4 {
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        }
        let (after_shapes, _) =
            run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
        // 折叠工具条会让中央面板变高、顶部多露出几块，这是正常的；
        // 真正要钉住的是视口底部不能回到文档开头。
        assert_eq!(
            visible_range(&after_shapes).1,
            before.1,
            "{name}: 点完工具条视口不应跳回文档开头"
        );
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(egui::Id::new(("block_edit", 0u64, 20usize))),
            "{name}: 光标所在块应继续持有焦点（光标闪烁）"
        );
        if passive {
            assert_eq!(
                app.editor.last_cursor, caret_before,
                "{name}: 点工具条不应把光标改写成行尾"
            );
        }
    }
}

/// 反向用例：打开查找面板的按钮必须让面板拿焦点，不能被上面的焦点回抢覆盖。
#[test]
#[allow(deprecated)] // Id::new 与编辑器实际用的 Id 口径一致
fn toolbar_button_opening_dialog_keeps_its_focus() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("第一段\n\n第二段", None);
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 「查找和替换」在「工具」选项卡里。
    app.toolbar_tab = ToolbarTab::Tools;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let pos = toolbar_pos_for_test(&shapes, "查找和替换");
    for ev in [
        vec![egui::Event::PointerMoved(pos)],
        vec![pointer_button(pos, true)],
        vec![pointer_button(pos, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.find.open, "点「查找和替换」应打开查找面板");
    assert_ne!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::new(("block_edit", 0u64, 0usize))),
        "打开面板后焦点应留在面板，不能被编辑区抢回"
    );
}

fn toolbar_pos_for_test(shapes: &[egui::epaint::ClippedShape], label: &str) -> egui::Pos2 {
    shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("工具条上找不到「{label}」"))
}

/// 用户报：文章滚到中段后点一下标题栏，视图会跳回开头。
/// 标题栏的空白拖动区只是窗口操作，不该改变文档的滚动位置或编辑区焦点。
#[test]
#[allow(deprecated)] // Id::new 与编辑器实际用的 Id 口径一致
fn titlebar_click_keeps_scroll_and_focus() {
    const WIDTH: f32 = 1280.0;
    let source = (0..30)
        .map(|i| format!("PARA_{i:02} 内容内容"))
        .collect::<Vec<_>>()
        .join("\n\n");

    /// 当前真正画出来的正文块编号范围（只看可见 y），用来抓「视口跳回开头」。
    fn visible_range(shapes: &[egui::epaint::ClippedShape]) -> (String, String) {
        let mut v: Vec<String> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => {
                    let s = t.galley.text().to_string();
                    if s.starts_with("PARA_") {
                        let p = t.pos + t.galley.rect.center().to_vec2();
                        if p.y > TOOLBOX_AREA_TOP && p.y < 800.0 {
                            Some(s)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .collect();
        v.sort();
        v.dedup();
        (
            v.first().cloned().unwrap_or_default(),
            v.last().cloned().unwrap_or_default(),
        )
    }

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new(&source, None);
    // 打开文档后活动块停在 0（还没点进正文），随后只用滚轮浏览到中段。
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    app.editor.last_cursor = 2;
    for _ in 0..5 {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
    }
    // 滚到文档尾部，让首页不可见。
    for _ in 0..8 {
        run_real_frame_stable_ext_with_width(
            &ctx,
            &mut app,
            &mut frame,
            vec![
                egui::Event::PointerMoved(egui::pos2(WIDTH * 0.5, 400.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -300.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Default::default(),
                },
            ],
            WIDTH,
        );
    }
    let (shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
    let before = visible_range(&shapes);
    assert!(
        before.0.starts_with("PARA_1"),
        "夹具应先滚到文档尾部，实际 {before:?}"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::new(("block_edit", 0u64, 0usize))),
        "点击前应让块 0 持有焦点"
    );

    // 标题栏右侧空白 = 拖动区（终端图标在更右的位置），只点一下不拖动。
    let pos = egui::pos2(WIDTH - 60.0, TITLEBAR_HEIGHT * 0.5);
    for ev in [
        vec![egui::Event::PointerMoved(pos)],
        vec![pointer_button(pos, true)],
        vec![pointer_button(pos, false)],
    ] {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, ev, WIDTH);
    }
    for _ in 0..4 {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
    }
    let (after_shapes, _) =
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH);
    assert_eq!(
        visible_range(&after_shapes).1,
        before.1,
        "点标题栏后视口不应跳回文档开头（点击前 {before:?}）"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::new(("block_edit", 0u64, 0usize))),
        "点标题栏后光标所在块应继续持有焦点"
    );
}

/// 「工具」页的文档比对 / 英文比对是纯占位按钮：只占位置、不挂命令，
/// 点击后不改文档、不开弹窗，但仍按工具条规则把焦点还给编辑区。
#[test]
#[allow(deprecated)] // Id::new 与编辑器实际用的 Id 口径一致
fn toolbar_tools_compare_buttons_are_placeholders() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Tools;
    app.doc = Document::new("甲乙丙", None);
    let source_before = app.doc.source().to_string();
    // 只抽查会明显跳出界面的面板；占位按钮一个都不该打开。
    let dialogs = |a: &MarkdApp| {
        (
            a.find.open,
            a.palette.open,
            a.terminal.open,
            a.settings.open,
            a.table_dialog,
            a.link_dialog.open,
            a.pandoc_dialog.open,
            a.about,
            a.ctx_menu.is_some(),
        )
    };
    let dialogs_before = dialogs(&app);

    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for label in ["文档比对", "英文比对"] {
        let p = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("工具页应有「{label}」盒子"));
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
        }
        for _ in 0..3 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
    }

    assert_eq!(
        app.doc.source(),
        source_before,
        "占位按钮不该改动文档，实际 {:?}",
        app.doc.source()
    );
    assert_eq!(
        dialogs(&app),
        dialogs_before,
        "占位按钮不该打开任何弹窗或面板"
    );
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(egui::Id::new(("block_edit", 0u64, 0usize))),
        "点占位按钮后编辑区仍应持有焦点"
    );
}

/// 「工具」选项卡的「YAML Front Matter」盒子：点击真的插入 front matter 围栏，
/// 且只出现在工具页（开始/插入页不该冒出同一个按钮）。
#[test]
fn toolbar_tools_tab_front_matter_box_inserts_block() {
    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > TOOLBOX_AREA_TOP && p.y < TOP_BARS_HEIGHT).then_some(p)
            }
            _ => None,
        })
    }
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("正文", None);
    app.toolbar_tab = ToolbarTab::Tools;
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "YFM").expect("工具页应有 YFM 盒子");
    // 图标名写错会掉进兜底「?」图标，这里顺手验掉整排。
    assert!(
        !shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "?" => {
                let c = t.pos + t.galley.rect.center().to_vec2();
                c.y > TOOLBOX_AREA_TOP && c.y < TOP_BARS_HEIGHT
            }
            _ => false,
        }),
        "工具页有盒子落在兜底「?」图标上（图标名拼错）"
    );
    click(&ctx, &mut app, &mut frame, p);
    assert!(
        app.doc.source().contains("---\ntitle: 未命名\n---"),
        "点按钮应插入 YAML Front Matter 模板，实际 {:?}",
        app.doc.source()
    );
    assert!(
        app.doc
            .blocks
            .iter()
            .any(|b| matches!(b, crate::ast::Block::FrontMatter { .. })),
        "插入后 AST 应解析出 FrontMatter 块：{:?}",
        app.doc.blocks
    );

    // 其它页不该出现同名盒子，避免按钮重复。
    for tab in [ToolbarTab::Start, ToolbarTab::Insert, ToolbarTab::Advanced] {
        app.toolbar_tab = tab;
        let shapes = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]).0;
        assert!(
            label_pos(&shapes, "YFM").is_none(),
            "{tab:?} 页不该有 YFM 按钮"
        );
    }
}

/// 回归：终端聚焦时 Cmd+Q / 菜单「退出」不应关闭整个应用。
/// 用户在终端里跑 opencode 这类 TUI，想退出的只是 TUI（/quit 或 Ctrl+X Q），
/// 按 Cmd+Q 误触应用退出会丢掉工作。终端聚焦时 Quit 必须被拦截，
/// 真正退出应用走窗口红绿灯 / 标题栏关闭按钮（close_requested 路径）。
#[test]
fn quit_command_is_blocked_while_terminal_has_focus() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();

    // 打开终端并跑几帧（focus_req 会把焦点交给终端主体）。
    app.terminal.toggle();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.terminal.has_focus(), "打开终端后应自动聚焦终端");

    // 终端聚焦时执行 Quit：不应关闭应用（status 给出提示）。
    app.execute(Command::Quit, &ctx);
    assert!(
        app.status.contains("终端有焦点"),
        "终端聚焦时 Quit 应被拦截并给出提示，实际 status={:?}",
        app.status
    );

    // 让终端失焦后，Quit 恢复正常（走 close_requested 的确认框链路）。
    app.terminal.toggle(); // 收起终端
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(!app.terminal.has_focus(), "收起终端后不应再持有焦点");
}

/// 「插入 → 内容提示 → 警告内容」的命令入口：写入单个警告框块，光标留在 `> ` 后可直接打字。
#[test]
fn warning_box_command_inserts_callout_block() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.execute(Command::WarningBox, &ctx);
    let src = app.doc.source();
    assert!(src.contains("> [!WARNING]"), "应写入警告框标记: {src:?}");
    assert!(src.ends_with("> "), "光标应落在正文行前缀之后: {src:?}");
    assert_eq!(app.editor.active, 1, "新警告框应为活动块");
    assert!(
        app.doc.blocks.iter().any(|b| matches!(
            b,
            crate::ast::Block::Div { tag, .. } if crate::ast::is_warning_callout(tag)
        )),
        "应解析成警告框 Div，而不是普通引用: {:?}",
        app.doc.blocks
    );
}

/// 「插入 → 内容提示 → 建议内容」写入 `> [!TIP]`，与其他提示框共用一套引用行解析。
#[test]
fn tip_box_command_inserts_tip_callout() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.execute(Command::TipBox, &ctx);
    let src = app.doc.source();
    assert!(src.contains("> [!TIP]"), "应写入提示框标记: {src:?}");
    assert!(
        app.doc.blocks.iter().any(|b| matches!(
            b,
            crate::ast::Block::Div { tag, .. }
                if crate::ast::callout_kind(tag) == Some(crate::ast::CalloutKind::Tip)
        )),
        "应解析成提示框 Div: {:?}",
        app.doc.blocks
    );
}

/// 五种提示框命令共用同一插入口径：标记、tag、标题一一对应。
#[test]
fn all_callout_commands_insert_matching_markers() {
    use crate::ast::{CalloutKind, callout_kind};
    for (cmd, kind) in [
        (Command::NoteBox, CalloutKind::Note),
        (Command::TipBox, CalloutKind::Tip),
        (Command::ImportantBox, CalloutKind::Important),
        (Command::CautionBox, CalloutKind::Caution),
        (Command::WarningBox, CalloutKind::Warning),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.new_document();
        app.execute(cmd, &ctx);
        let src = app.doc.source();
        assert!(
            src.contains(&format!("> {}", kind.marker())),
            "{kind:?} 应写入对应标记，实际 {src:?}"
        );
        assert!(src.ends_with("> "), "光标应落在正文前缀后: {src:?}");
        assert_eq!(app.editor.active, 1, "{kind:?} 应为活动块");
        assert!(
            app.doc.blocks.iter().any(|b| matches!(
                b,
                crate::ast::Block::Div { tag, .. } if callout_kind(tag) == Some(kind)
            )),
            "{kind:?} 应解析成对应 Div: {:?}",
            app.doc.blocks
        );
    }
}

/// 回归：拖选一段文字后点工具条的行内样式按钮，滚动条不能跳。
///
/// 拖选会留下 `cross_sel`，而工具条在编辑区上方；旧逻辑只要看到 `cross_sel`
/// 且鼠标按着，就按指针位置执行「拖选越界自动滚动」，于是点一下按钮正文
/// 就被向上拽一截（用户看到的「加粗 / 下划线后滚动条跳转」）。
#[test]
fn inline_style_after_drag_selection_keeps_scroll() {
    for (label, open, close) in [
        ("加粗", "**", "**"),
        ("下划线", "<u>", "</u>"),
        ("斜体", "<em>", "</em>"),
        ("删除线", "~~", "~~"),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let src = (1..=60)
            .map(|i| format!("第{i}段文字内容"))
            .collect::<Vec<_>>()
            .join("\n\n");
        app.doc = Document::new(&src, None);
        app.home = false;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        // 往下翻到中后段，并把滚动位置停在最大值（最容易暴露「越界自动滚动」）。
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -2800.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Default::default(),
        };
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(egui::pos2(400.0, 400.0)), wheel],
        );
        for _ in 0..30 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }

        // 取一条完整可见的段落，从文字左端拖到右端建立选区。
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let (para, rect) = (1..=60)
            .find_map(|i| {
                let n = format!("第{i}段文字内容");
                shapes.iter().find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text() == n && t.pos.y > EDITOR_TOP => {
                        Some((i, egui::Rect::from_min_size(t.pos, t.galley.rect.size())))
                    }
                    _ => None,
                })
            })
            .expect("滚动后应能看到至少一段文字");
        let start = rect.left_center() + egui::vec2(2.0, 0.0);
        let end = rect.right_center() - egui::vec2(2.0, 0.0);
        let y_before = rect.center().y;
        drag_select(&ctx, &mut app, &mut frame, start, end);
        for _ in 0..3 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        assert!(app.editor.cross_sel.is_some(), "{label}：拖选应建立选区");

        // 点工具条按钮：只改文字，画面不能动。
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let button = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == label
                        && t.pos.y > TOOLBOX_AREA_TOP
                        && t.pos.y < TOP_BARS_HEIGHT =>
                {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("工具条应有「{label}」按钮"));
        for ev in [
            vec![egui::Event::PointerMoved(button)],
            vec![pointer_button(button, true)],
            vec![pointer_button(button, false)],
        ] {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
        }
        for _ in 0..5 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let needle = format!("第{para}段文字内容");
        let y_after = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text().contains(&needle) && t.pos.y > EDITOR_TOP =>
                {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{label}：应用后应仍能看到目标段落"));
        // 编辑态比渲染态可能差 1~2pt 的排版高度，这不算滚；旧 bug 是整屏
        // 往上拽一块（实测 30pt 以上）。
        assert!(
            (y_after.y - y_before).abs() < 2.0,
            "{label}：滚动条不应跳动，目标行 y {y_before} → {}",
            y_after.y
        );
        assert_eq!(
            app.doc.blocks[(para - 1) * 2].source(),
            format!("{open}{needle}{close}"),
            "{label} 应只包裹选中的文字"
        );
    }
}

/// 回归：整行加下划线 / 加粗后光标视觉位置不动。
/// 标记插在行首会让缓冲区下标整体平移，旧实现直接把光标设到标记之后，
/// 用户看到的是「光标跳到行首」。
#[test]
fn whole_line_style_keeps_caret_visual_position() {
    for (cmd, open) in [
        (Command::Bold, "**"),
        (Command::Underline, "<u>"),
        (Command::Italic, "<em>"),
        (Command::Strike, "~~"),
    ] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        app.doc = Document::new("一行需要加样式的文字", None);
        app.editor.active = 0;
        app.editor.last_cursor = 4; // 光标停在「需」前后
        app.execute(cmd.clone(), &ctx);
        assert_eq!(
            app.editor.last_cursor,
            4 + open.chars().count(),
            "光标在缓冲区里的下标应随行首标记一起平移"
        );
        // 再点一次取消：标记被移除，下标要平移回去，视觉位置仍是原来的第 4 个字符。
        app.execute(cmd, &ctx);
        assert_eq!(
            app.editor.last_cursor, 4,
            "取消样式后光标也应回到原来的视觉位置"
        );
    }
}

#[test]
fn italic_wraps_the_selected_repeated_occurrence() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let unit = "很长的段落内容";
    let body = unit.repeat(1400);
    // 前面垫一批短段落：长段落（≈1250pt 高，比视口高）才能被滚到中间，
    // 而它的块首留在视口上方——这正是旧 bug 会跳的条件。
    let mut parts: Vec<String> = (1..=30).map(|i| format!("第{i}段文字内容")).collect();
    parts.push(body.clone());
    parts.push("后记".to_string());
    app.doc = Document::new(&parts.join("\n\n"), None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let long_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| b.plain().starts_with(unit))
        .expect("长段落应在文档里");
    // 滚到长段落中段（不用到底：到底会因块高变化被 clamp，干扰偏移比较）。
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -1500.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Default::default(),
    };
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(egui::pos2(400.0, 400.0)), wheel],
    );
    for _ in 0..40 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let offset_before = app.editor.scroll_offset;
    assert!(
        offset_before > 0.0,
        "应确实滚动过（否则这条回归不成立），offset={offset_before}"
    );

    // 选第 861 次出现的「很长的段落内容」（plain 偏移 860*7..861*7）。
    let nth = 860;
    app.editor.cross_sel = Some((long_idx, nth * 7, long_idx, (nth + 1) * 7));
    app.execute(Command::Italic, &ctx);
    for _ in 0..8 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let offset_after = app.editor.scroll_offset;
    assert!(
        (offset_after - offset_before).abs() < 1.0,
        "选后面那次加斜体不应让视口跳走：offset {offset_before} → {offset_after}"
    );

    let src = app.doc.blocks[long_idx].source();
    let want = format!(
        "{}<em>{unit}</em>{}",
        unit.repeat(nth),
        unit.repeat(1400 - nth - 1)
    );
    assert_eq!(src, want, "应包裹第 {} 次出现的文字，而不是第一次", nth + 1);
    assert_eq!(app.editor.active, long_idx);
    assert_eq!(app.editor.last_cursor, nth * 7 + 4, "光标应落在选中片段前");
}

/// 回归（用户实际路径）：在一个比视口高的段落里拖选一段文字，再点行内格式按钮，
/// 画面不能动、标记要落在拖中的那一段上。
///
/// 两个坑叠加：①工具条在编辑区上方，遗留的 `cross_sel` 会让「拖选越界自动滚动」
/// 按指针位置滚一帧；②重复内容按第一次出现定位，光标被带到块首（块比视口高，
/// 块首在视口外），TextEdit 的光标跟随又把画面拽回去。
#[test]
fn inline_style_after_drag_selection_in_tall_block_keeps_view() {
    for (label, open, close) in [("斜体", "<em>", "</em>"), ("删除线", "~~", "~~")] {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let unit = "很长的段落内容";
        let body = unit.repeat(1400);
        let mut parts: Vec<String> = (1..=30).map(|i| format!("第{i}段文字内容")).collect();
        parts.push(body.clone());
        parts.push("后记".to_string());
        app.doc = Document::new(&parts.join("\n\n"), None);
        app.home = false;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..4 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let long_idx = app
            .doc
            .blocks
            .iter()
            .position(|b| b.plain().starts_with(unit))
            .expect("长段落应在文档里");
        let wheel = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -1500.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Default::default(),
        };
        run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![egui::Event::PointerMoved(egui::pos2(400.0, 400.0)), wheel],
        );
        for _ in 0..40 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }

        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        // 长段落是一个超高的单 galley，起点已经被滚到视口上方，所以不能按 y 过滤，
        // 只要它的矩形与编辑区有交集就算「在视口里」。
        let view = egui::Rect::from_min_max(egui::pos2(0.0, EDITOR_TOP), egui::pos2(1280.0, 760.0));
        let block = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == body => {
                    let r = egui::Rect::from_min_size(t.pos, t.galley.rect.size());
                    (r.intersects(view)).then_some(r)
                }
                _ => None,
            })
            .expect("长段落应有可见部分");
        // 在视口中间那一行拖选一小段。
        let y = (EDITOR_TOP + 300.0).clamp(block.top() + 12.0, block.bottom() - 12.0);
        let start = egui::pos2(block.left() + 12.0, y);
        let end = egui::pos2(block.left() + 200.0, y);
        let offset_before = app.editor.scroll_offset;
        drag_select(&ctx, &mut app, &mut frame, start, end);
        for _ in 0..3 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        assert!(
            app.editor.cross_sel.is_some(),
            "拖选应建立选区（不然这条回归不成立）"
        );

        let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        let button = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == label
                        && t.pos.y > TOOLBOX_AREA_TOP
                        && t.pos.y < TOP_BARS_HEIGHT =>
                {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("工具条应有「{label}」按钮"));
        let offset_before_click = app.editor.scroll_offset;
        for ev in [
            vec![egui::Event::PointerMoved(button)],
            vec![pointer_button(button, true)],
            vec![pointer_button(button, false)],
        ] {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
        }
        for _ in 0..8 {
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let offset_after = app.editor.scroll_offset;
        assert!(
            (offset_after - offset_before_click).abs() < 1.0,
            "{label}：点按钮不应让视口滚走，offset {offset_before_click} → {offset_after}"
        );
        assert!(
            offset_before > 0.0,
            "应确实滚动过（否则这条回归不成立），offset={offset_before}"
        );

        let src = app.doc.blocks[long_idx].source();
        let wrap_at = src.find(open).unwrap_or_else(|| {
            panic!(
                "{label}：应给拖中的文字加标记，实际 {:?}",
                &src[..40.min(src.len())]
            )
        });
        // 拖选点在块中间（块首早已滚到视口上方），包裹位置也必须在中间。
        assert!(
            wrap_at > 100,
            "{label}：包裹位置应是拖中的那一段，而不是块首附近：{wrap_at}"
        );
        assert_eq!(app.editor.active, long_idx, "活动块应停在被改的那一段");
        assert!(
            app.editor.last_cursor > 100,
            "{label}：光标应跟着选中片段走，而不是被拉回块首，cursor={}",
            app.editor.last_cursor
        );
        assert_eq!(
            app.doc.blocks[long_idx].source().matches(open).count(),
            // 只包一段：开闭对称的标记（`~~`）出现两次，成对标记（`<em>`/`</em>`）各一次。
            if open == close { 2 } else { 1 },
            "{label}：只应包住拖中的那一段"
        );
    }
}

/// 回归（用户实际路径）：从编辑区剪切一段带格式的文字，再粘回编辑区，格式不能丢。
///
/// 剪贴板的「文本备选」以前写的是去掉标记的所见文本（`cross_sel_text`），而粘贴
/// 走的是文本格式（TextEdit 直接吃 `Event::Paste(文本)`），于是 `**`、`<em>`、
/// 反引号全被剥掉。现在文本备选写 Markdown 源码，粘回去还能解析回同样格式。
#[test]
fn cut_then_paste_keeps_inline_format() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let src = "**粗体**与<em>斜体</em>和`码`与~~删除~~与[链](https://e.com)尾";
    app.doc = Document::new(src, None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    // 整块选中，按 Ctrl+X（egui-winit 发的是 Event::Cut）。
    let len = app.doc.blocks[0].plain().chars().count();
    app.editor.cross_sel = Some((0, 0, 0, len));
    // 剪贴板内容从本帧的 CopyText 命令取：全局静态会被并行测试互相覆盖。
    let (_, copied) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(copied, src, "剪贴板文本备选应是 Markdown 源码");
    assert!(
        app.doc.blocks[0].source().is_empty(),
        "剪切应把选中的文字删掉，实际 {:?}",
        app.doc.blocks[0].source()
    );

    // 粘回去（剪贴板的文本格式就是我们刚写的源码）。
    app.editor.active = 0;
    app.editor.last_cursor = 0;
    app.editor.cross_sel = None;
    assert!(crate::editor::paste_text(
        &mut app.doc,
        &mut app.editor,
        &copied
    ));
    assert_eq!(
        app.doc.blocks[0].source(),
        src,
        "粘回后源码应与剪切前一模一样（格式靠标记带回来）"
    );
}

/// 局部选区：只选「斜体」两个字剪切再粘回，斜体标记要跟着走，正文其余不变。
#[test]
fn cut_then_paste_partial_selection_keeps_markers() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let src = "前**粗**中<em>斜体</em>后";
    app.doc = Document::new(src, None);
    app.home = false;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    // 所见文本：前0 粗1 中2 斜3 体4 后5 —— 选「斜体」(3..5)。
    app.editor.cross_sel = Some((0, 3, 0, 5));
    let (_, copied) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(copied, "<em>斜体</em>", "局部选区也要带上行内标记");
    assert_eq!(app.doc.blocks[0].source(), "前**粗**中后");

    // 粘回剪切点（段落源码即缓冲区，找「中」之后的位置）。
    app.editor.active = 0;
    app.editor.cross_sel = None;
    let kept = app.doc.blocks[0].source();
    app.editor.last_cursor = kept.chars().position(|c| c == '中').unwrap_or(0) + 1;
    assert!(crate::editor::paste_text(
        &mut app.doc,
        &mut app.editor,
        &copied
    ));
    assert_eq!(app.doc.blocks[0].source(), src, "粘回原位应还原原文");
}

/// Front Matter 必须落在文档第一行：它只有在文件开头才会被解析成元数据。
/// 以前它跟别的模板一样走「插在活动块后面」，光标停在正文中间时点按钮，
/// 生成的是两行 `---` 夹一行 yaml 的普通文本（甚至被当成分隔线）。
#[test]
fn front_matter_always_inserts_at_document_start() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("第一段\n\n第二段\n\n第三段", None);
    app.home = false;
    // 光标停在最后一段中间。
    let last = app.doc.blocks.len() - 1;
    app.editor.active = last;
    app.editor.last_cursor = 2;

    app.execute(Command::FrontMatter, &ctx);
    assert!(
        matches!(app.doc.blocks[0], crate::ast::Block::FrontMatter { .. }),
        "插到文档最前面的必须是 FrontMatter 块，实际 {:?}",
        app.doc.blocks[0]
    );
    assert_eq!(
        app.doc.blocks[0].source(),
        "---\ntitle: 未命名\n---",
        "模板内容不变"
    );
    assert!(
        app.doc.source().starts_with("---\ntitle: 未命名\n---"),
        "Front Matter 必须在文件第一行，实际 {:?}",
        app.doc.source()
    );
    // 原文一个字都不能丢。
    for para in ["第一段", "第二段", "第三段"] {
        assert!(app.doc.source().contains(para), "{para} 应保留");
    }
    assert_eq!(app.editor.active, 0, "光标应挪到 Front Matter 上");
    assert_eq!(
        app.editor.last_cursor,
        "title: 未命名".chars().count(),
        "光标应落在 yaml 末尾，方便直接改标题"
    );

    // 再点一次：不重复插入（第二段 `---…---` 不再是元数据），只把光标送回去。
    let before = app.doc.source();
    app.editor.active = last;
    app.editor.last_cursor = 0;
    app.execute(Command::FrontMatter, &ctx);
    assert_eq!(app.doc.source(), before, "已有 Front Matter 时不应再插一段");
    assert_eq!(app.editor.active, 0, "应把光标送回已有的 Front Matter");
}

/// 空文档 / 以空行开头的文档：同样落在第一行（前导空块不能跑到 Front Matter 前面）。
#[test]
fn front_matter_first_line_for_empty_and_leading_blank_docs() {
    let ctx = egui::Context::default();
    for src in ["", "\n\n正文", "   \n正文"] {
        let mut app = test_app();
        app.doc = Document::new(src, None);
        app.home = false;
        app.editor.active = app.doc.blocks.len().saturating_sub(1);
        app.execute(Command::FrontMatter, &ctx);
        assert!(
            app.doc.source().starts_with("---\ntitle: 未命名\n---"),
            "源 {src:?} 的 Front Matter 必须在第一行，实际 {:?}",
            app.doc.source()
        );
        assert!(
            matches!(app.doc.blocks[0], crate::ast::Block::FrontMatter { .. }),
            "源 {src:?} 的首块应是 FrontMatter，实际 {:?}",
            app.doc.blocks[0]
        );
    }
}

/// 第 `ch` 个字符格内部 `frac`（0..1）处的屏幕坐标。
///
/// 拖选 bug 只在「按下点落在字符格内部」时暴露：`point_at` 取的是插入点（格边界），
/// 恰好落在边界上永远不会触发 `cursor_from_pos` 的取整。这里按字符格的左右界插值。
fn point_in_char(
    shapes: &[egui::epaint::ClippedShape],
    key: &str,
    min_y: f32,
    ch: usize,
    frac: f32,
) -> egui::Pos2 {
    let (origin, g) = editor_galley(shapes, key, min_y);
    let l = g.pos_from_cursor(egui::text::CCursor::new(ch)).center();
    let r = g.pos_from_cursor(egui::text::CCursor::new(ch + 1)).center();
    egui::pos2(origin.x + l.x + (r.x - l.x) * frac, origin.y + l.y)
}

/// 用户反馈：从前往后拖一行文字，第一个字没被选中。
///
/// 按下点落在第一个字的右半边时，`cursor_from_pos` 给出的插入点在该字之后，
/// 锚点直接用它就把这个字漏在选区外。锚点必须按拖动方向取字符格左界。
#[test]
fn drag_forward_from_inside_first_char_keeps_it_selected() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字内容\n\n第二段文字", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (_, g) = editor_galley(&shapes, "第一段文字内容", EDITOR_TOP);
    let n = g.text().chars().count();
    let start = point_in_char(&shapes, "第一段文字内容", EDITOR_TOP, 0, 0.8);
    let end = point_at(&shapes, "第一段文字内容", EDITOR_TOP, n);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("活动段落内拖选应建立选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    assert_eq!(
        got, "第一段文字内容",
        "按下点落在首字右半边时，第一个字也必须在选区里；实际选区 {sel:?} 文本 {got:?}"
    );
}

/// 用户反馈：从后往前拖一行文字，最后一个字没被选中。
///
/// 按下点落在最后一个字的左半边时插入点在该字之前，锚点用它同样会漏掉这个字；
/// 往回拖时锚点要取字符格右界。
#[test]
fn drag_backward_from_inside_last_char_keeps_it_selected() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字内容\n\n第二段文字", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (_, g) = editor_galley(&shapes, "第一段文字内容", EDITOR_TOP);
    let n = g.text().chars().count();
    let start = point_in_char(&shapes, "第一段文字内容", EDITOR_TOP, n - 1, 0.2);
    let end = point_at(&shapes, "第一段文字内容", EDITOR_TOP, 0);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("反向拖选应建立选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    assert_eq!(
        got, "第一段文字内容",
        "按下点落在末字左半边时，往回拖也要选中这个字；实际选区 {sel:?} 文本 {got:?}"
    );
}

/// 渲染态块（非活动块）起拖同样按字符格算锚点：按下点在首字右半边时，
/// 首字也必须进选区。这条走的是另一条上报路径（`Action::PressCell`）。
#[test]
fn drag_from_rendered_block_keeps_pressed_first_char() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字内容\n\n第二段文字内容", None);
    app.home = false;
    // 活动块放到末尾，第一段就以渲染态呈现。
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (_, g) = editor_galley(&shapes, "第二段文字内容", EDITOR_TOP);
    let n2 = g.text().chars().count();
    let start = point_in_char(&shapes, "第一段文字内容", EDITOR_TOP, 0, 0.8);
    let end = point_at(&shapes, "第二段文字内容", EDITOR_TOP, n2);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    let sel = app.editor.cross_sel.expect("从渲染态块起拖应建立选区");
    let got = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
    assert!(
        got.starts_with("第一段文字内容"),
        "按下点在首字右半边时，首字也必须在选区里；实际选区 {sel:?} 文本 {got:?}"
    );
    assert!(
        got.ends_with("第二段文字内容"),
        "终点段应整段选中，实际选区 {sel:?} 文本 {got:?}"
    );
}

/// 用户反馈：拖选一段文字后按 Ctrl+X 剪切，光标往后跑到被删文字的末尾。
///
/// 剪切（跨块选区路径）以前只写 `last_cursor`、不设 `caret_req`，活动块的 TextEdit
/// 还留着自己那份光标状态（拖选时停在「拖到的那一头」）。缓冲区被删短后 TextEdit
/// 把旧下标钳到新长度——看上去就是光标一下子窜到被删文字的末尾。剪切后光标必须
/// 停在切走的那段文字**原来所在的位置**（选区起点）。
#[test]
fn cut_after_drag_selection_keeps_caret_at_cut_point() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("一二三四五六七八\n\n尾段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 真实拖选「三四五六」（所见字符 2..6）。
    let start = point_in_char(&shapes, "一二三四五六七八", EDITOR_TOP, 2, 0.2);
    let end = point_at(&shapes, "一二三四五六七八", EDITOR_TOP, 6);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 2, 0, 6)),
        "拖选应覆盖 2..6，实际 {:?}",
        app.editor.cross_sel
    );

    // Ctrl+X（egui-winit 发的是 Event::Cut）。这里必须用单帧：stable 变体会把同一个
    // Cut 事件在后续几帧重复投递，第二帧选区已经没了，会再走一遍单块剪切。
    run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
    for _ in 0..2 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.blocks[0].source(),
        "一二七八",
        "剪切应删掉选中的四个字，实际 {:?}",
        app.doc.blocks[0].source()
    );
    assert_eq!(
        app.editor.last_cursor, 2,
        "剪切后光标应停在切走的文字原先的位置（字符 2），实际 {}",
        app.editor.last_cursor
    );
}

/// 用户反馈：选中一行文字删掉后按 Ctrl+Z，有时候「什么也不动」。
///
/// 拖选 → 退格删除 → Cmd+Z 必须把原文一个字不差地恢复回来。
#[test]
fn undo_after_deleting_drag_selection_restores_text() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("一二三四五六七八\n\n尾段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_in_char(&shapes, "一二三四五六七八", EDITOR_TOP, 2, 0.2);
    let end = point_at(&shapes, "一二三四五六七八", EDITOR_TOP, 6);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 2, 0, 6)),
        "拖选应覆盖 2..6，实际 {:?}",
        app.editor.cross_sel
    );

    // 退格删除选中的四个字
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    for _ in 0..2 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.blocks[0].source(),
        "一二七八",
        "退格应删掉选中的四个字，实际 {:?}",
        app.doc.blocks[0].source()
    );

    // Cmd+Z 撤销
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers {
                command: true,
                mac_cmd: true,
                ..Default::default()
            }),
            egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers {
                    command: true,
                    ..Default::default()
                },
            },
        ],
    );
    for _ in 0..2 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.blocks[0].source(),
        "一二三四五六七八",
        "Cmd+Z 应恢复被删掉的四个字，实际 {:?}",
        app.doc.blocks[0].source()
    );
}

/// 用户反馈：选中一行文字删掉后按 Ctrl+Z，有时候「什么也不动」。
///
/// 退格删除若由活动块的 `TextEdit` 自己办理（键盘选区、双击选词），撤销走的是
/// 另一条链路——`maybe_record()` 写回 + `TextEdit` 自带的 `Undoer`。这里覆盖它。
#[test]
fn undo_after_textedit_deletes_selection_restores_text() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("一二三四五六七八\n\n尾段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 点进第二个字之后，光标落在活动块里（TextEdit 拿焦点）
    let at = point_in_char(&shapes, "一二三四五六七八", EDITOR_TOP, 2, 0.1);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(at), pointer_button(at, true)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(at, false)]);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(shift),
            egui::Event::Key {
                key: egui::Key::End,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: shift,
            },
        ],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.editor.last_sel.is_some(),
        "Shift+End 后活动块内应有选区，实际 {:?}",
        app.editor.last_sel
    );
    // 退格：由 TextEdit 删除选区
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.blocks[0].source(),
        "一二",
        "退格应删掉选中的后半行，实际 {:?}",
        app.doc.blocks[0].source()
    );
    // 停顿：跨过 TextEdit 内部 Undoer 的 stable_time（1s），它这份历史才会真的
    // 记下「删除后」的状态，从而在撤销时抢着再撤一次。
    for _ in 0..90 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    // Cmd+Z
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers {
                command: true,
                mac_cmd: true,
                ..Default::default()
            }),
            egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers {
                    command: true,
                    ..Default::default()
                },
            },
        ],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.blocks[0].source(),
        "一二三四五六七八",
        "Cmd+Z 应恢复被删掉的后半行，实际 {:?}",
        app.doc.blocks[0].source()
    );
}

/// 原生菜单「格式 → 高亮」的按钮已复制到「开始」选项卡：点它应给选中文字
/// 包上 `==…==`（与菜单项同一个 `Command::Highlight`）。
#[test]
fn toolbar_start_tab_highlight_button_wraps_selection() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("前缀文字中段后缀\n\n第二段文字", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    // 真实拖选「文字中段」（所见字符 2..6）。
    let start = point_in_char(&shapes, "前缀文字中段后缀", EDITOR_TOP, 2, 0.2);
    let end = point_at(&shapes, "前缀文字中段后缀", EDITOR_TOP, 6);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    assert_eq!(
        app.editor.cross_sel,
        Some((0, 2, 0, 6)),
        "拖选应覆盖 2..6，实际 {:?}",
        app.editor.cross_sel
    );

    // 开始页新增的「高亮」盒子真实点一下。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let pos = toolbar_pos_for_test(&shapes, "高亮");
    for ev in [
        vec![egui::Event::PointerMoved(pos)],
        vec![pointer_button(pos, true)],
        vec![pointer_button(pos, false)],
    ] {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.blocks[0].source(),
        "前缀==文字中段==后缀",
        "点「高亮」应只把选中的那段包起来，实际 {:?}",
        app.doc.blocks[0].source()
    );
}

/// 用户反馈「有时候」撤销没反应：真正的触发条件是**按键时机**。
///
/// 活动块的 `TextEdit` 自带一份 egui 的 `Undoer`，它只在文字「稳定 1 秒」之后
/// 才落一个撤销点。删完立刻按 Ctrl+Z，两份历史碰巧一致，看不出问题；删完停顿
/// 一下再按，`Undoer` 里已经存下了「删除后」的快照，于是文档级撤销刚恢复原文，
/// 它紧跟着又按过期快照撤一次并写回文档——看上去就是「什么也没动」。
/// 这里用 90 帧空转（约 1.5s）把那个 1 秒的稳定窗口跨过去。
#[test]
fn undo_after_pause_restores_deleted_drag_selection() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("一二三四五六七八\n\n尾段", None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let start = point_in_char(&shapes, "一二三四五六七八", EDITOR_TOP, 2, 0.2);
    let end = point_at(&shapes, "一二三四五六七八", EDITOR_TOP, 6);
    drag_select_fine(&ctx, &mut app, &mut frame, start, end);
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    // 停顿：跨过 TextEdit 内部 Undoer 的 stable_time（1s）
    for _ in 0..90 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers {
                command: true,
                mac_cmd: true,
                ..Default::default()
            }),
            egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers {
                    command: true,
                    ..Default::default()
                },
            },
        ],
    );
    for _ in 0..2 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "一二三四五六七八\n\n尾段",
        "停顿后按 Cmd+Z 也必须恢复原文，实际 {:?}",
        app.doc.source()
    );

    // 重做：Cmd+Shift+Z 应再删一次（撤销/重做用同一份历史，别把重做键吞掉）
    run_real_frame_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers {
                command: true,
                mac_cmd: true,
                shift: true,
                ..Default::default()
            }),
            egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers {
                    command: true,
                    shift: true,
                    ..Default::default()
                },
            },
        ],
    );
    for _ in 0..2 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "一二七八\n\n尾段",
        "Cmd+Shift+Z 应重做删除，实际 {:?}",
        app.doc.source()
    );
}

/// YFM（YAML Front Matter）块的「部分源码模式」：点进编辑区就把 `---` 围栏露出来。
///
/// 编辑缓冲里只有 yaml 正文（围栏是 `EditKind::rebuild` 写回时补的语法），所以
/// 渲染态看不到围栏，点进编辑区后上下各多一行**只读**的 `---`——与行内 `**` /
/// `==` 在光标落入时露出同一个口径。围栏必须紧贴正文：顶部那行把正文往下推一行，
/// 闭合那行画在编辑框多留的空档上（不额外占高度）。
#[test]
fn front_matter_edit_mode_reveals_fence_lines() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("---\ntitle: 测试\n---\n\n正文", None);
    app.home = false;
    app.editor.active = 2;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let fences = |shapes: &[egui::epaint::ClippedShape]| -> Vec<(egui::Pos2, egui::Vec2)> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text().trim() == "---" => {
                    Some((t.pos, t.galley.size()))
                }
                _ => None,
            })
            .collect()
    };
    assert!(
        fences(&shapes).is_empty(),
        "渲染态不该露出围栏，实际画了 {:?}",
        fences(&shapes)
    );

    // 点 yaml 正文进入编辑态
    let at = point_of_key(&shapes, "title", EDITOR_TOP, 0);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(at), pointer_button(at, true)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(at, false)]);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.editor.active, 0, "点 yaml 正文应进入 Front Matter 块");
    let mut fs = fences(&shapes);
    fs.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    assert_eq!(fs.len(), 2, "编辑态应露出上下两条围栏，实际 {fs:?}");
    // 三行必须严丝合缝：围栏底 = 正文顶、正文底 = 闭合围栏顶，行高一致。
    let (body_at, body) = editor_galley(&shapes, "title", EDITOR_TOP);
    assert!(
        (fs[0].0.y + fs[0].1.y - body_at.y).abs() < 1.0,
        "顶部围栏底缘应贴住正文顶：围栏 {:?}，正文顶 {}",
        fs[0],
        body_at.y
    );
    assert!(
        (fs[1].0.y - (body_at.y + body.size().y)).abs() < 1.0,
        "闭合围栏顶缘应贴住正文底：围栏 {:?}，正文底 {}",
        fs[1],
        body_at.y + body.size().y
    );
    assert!(
        (fs[0].1.y - body.size().y).abs() < 0.5,
        "围栏与正文行高必须一致：围栏 {}，正文 {}",
        fs[0].1.y,
        body.size().y
    );

    // 在编辑区打字：写回后源码仍是一对围栏（只读标记不能污染缓冲）
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("!".into())],
    );
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "---\n!title: 测试\n---\n\n正文",
        "编辑态打字应只改 yaml 正文，围栏由写回补回、不重复，实际 {:?}",
        app.doc.source()
    );
}

/// 标签页左侧不再画状态小圆点（用户反馈：新建标签页时那颗蓝点多余）。
///
/// 活动/非活动已经由「从页面里长出来的白底页签」+ 文字颜色区分，多一个点只是
/// 重复表达。去掉后文字左移到页签内边距 12pt，不再给圆点让出那 8pt。
#[test]
fn titlebar_tabs_draw_no_status_dot() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.new_document();
    app.new_document(); // 一个活动、一个非活动，两种颜色都覆盖到
    let mut frame = eframe::Frame::_new_kittest();
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);

    let dots: Vec<egui::epaint::CircleShape> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Circle(c)
                if c.center.y < TITLEBAR_HEIGHT && (c.radius - 3.0).abs() < 0.5 =>
            {
                Some(*c)
            }
            _ => None,
        })
        .collect();
    assert!(dots.is_empty(), "标签页不该再画状态小圆点，实际 {dots:?}");

    // 活动标签的页签底色（theme.bg）就是它的矩形：文字左缘应贴到 left + 12。
    let chip = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.fill == app.theme.bg
                    && (r.rect.width() - TAB_CHIP_WIDTH).abs() < 1.0
                    && r.rect.top() < TITLEBAR_HEIGHT =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("活动标签应有页签底色");
    // 活动标签的文字（落在该页签矩形内的那一条）：左缘应贴到 left + 12。
    let text = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.pos.y < TITLEBAR_HEIGHT
                    && t.galley.text().starts_with("新建标签页")
                    && t.pos.x > chip.left()
                    && t.pos.x < chip.right() =>
            {
                Some(t.pos)
            }
            _ => None,
        })
        .expect("活动标签应有文字");
    assert!(
        (text.x - (chip.left() + 12.0)).abs() < 1.5,
        "标签文字应从页签左缘 12pt 开始（不再给圆点留位）：文字 x={} 页签 left={}",
        text.x,
        chip.left()
    );
}

/// 用户反馈：选中一段文字按 Ctrl+X，剪掉的内容比选中的多出四五个字
/// （选区后面没被选中的字也一起没了）。
///
/// 触发条件是段落里有「渲染时没藏起来」的标记：`<span style=…>` 是故意露出来的
/// （方便改样式），`<u>`、`[[双链]]`、`$公式$`、`[^脚注]`、`![]()` 以前压根没有
/// 隐藏分支。它们占着 galley 的字位、字号又是正文大小，只按字号判断「不可见」
/// 就会把它们算成可见字符，换算出来的所见下标整体后移——用户看到选区是
/// 「乙下划线」，剪切却按「乙下划线丙丁」去删。
///
/// 落点用**缓冲区下标**给（按下第 1 个字符、拖到第 12 个），期望值用「所见文本
/// 前缀」独立算出来（把源码逐字符和 plain 对表），不依赖被测的那套换算。
#[test]
fn cut_after_drag_keeps_unselected_tail_in_visible_markup_blocks() {
    let docs = [
        "甲乙<u>下划线</u>丙丁戊己庚辛壬癸",
        "甲乙[[双链目标]]丙丁戊己庚辛壬癸",
        "甲乙[^注释]丙丁戊己庚辛壬癸",
        "甲乙<span style=\"color:red\">红色</span>丙丁戊己庚辛壬癸",
        "甲乙**加粗**丙丁`代码`戊己庚辛壬癸",
        "甲乙普通段落丙丁戊己庚辛壬癸",
    ];
    for src in docs {
        let ctx = egui::Context::default();
        let mut app = test_app();
        let mut frame = eframe::Frame::_new_kittest();
        app.doc = Document::new(&format!("{src}\n\n尾段文字"), None);
        app.home = false;
        app.editor.active = 0;
        for _ in 0..3 {
            run_real_frame(&ctx, &mut app, &mut frame, vec![]);
        }
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        let before = app.doc.blocks[0].plain();
        let plain_chars: Vec<char> = before.chars().collect();
        let key: String = plain_chars[0].to_string();
        let (_, g) = editor_galley(&shapes, &key, EDITOR_TOP);
        let n = g.text().chars().count();
        let start = point_at(&shapes, &key, EDITOR_TOP, 1);
        let end = point_at(&shapes, &key, EDITOR_TOP, 12.min(n));
        // 期望的所见区间：源码前 1 / 12 个字符里能对上的正文个数。
        let want_from = plain_prefix_len(src, 1);
        let want_to = plain_prefix_len(src, 12);
        let want: String = plain_chars[want_from..want_to].iter().collect();

        drag_select_fine(&ctx, &mut app, &mut frame, start, end);
        let sel = app.editor.cross_sel.expect("拖选应建立选区");
        let picked = crate::editor::cross_sel_text(&app.doc, Some(sel)).unwrap_or_default();
        assert_eq!(
            picked, want,
            "{src:?}：选区必须和看到的选中文字一致（选区={sel:?}）"
        );

        let head: String = plain_chars[..want_from].iter().collect();
        let tail: String = plain_chars[want_to..].iter().collect();
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![egui::Event::Cut]);
        for _ in 0..2 {
            run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        }
        let after = app.doc.blocks[0].plain();
        assert!(
            after.ends_with(&tail),
            "{src:?}：选区后面的字被多删了。\n  选中={picked:?}\n  应保留尾部={tail:?}\n  实际={after:?}"
        );
        assert!(
            after.starts_with(&head),
            "{src:?}：选区前面的字被多删了。\n  应保留开头={head:?}\n  实际={after:?}"
        );
    }
}

/// 纯测试用：源码前 `n` 个字符里、按 `plain` 顺序能对上的正文个数。
fn plain_prefix_len(src: &str, n: usize) -> usize {
    let plain: Vec<char> = crate::ast::parse(src)
        .first()
        .map(|b| b.plain().chars().collect())
        .unwrap_or_default();
    let mut k = 0usize;
    for ch in src.chars().take(n) {
        if plain.get(k) == Some(&ch) {
            k += 1;
        }
    }
    k
}

// ---------------------------------------------------------------- 锚点（跳转链接）

/// 「插入 → 锚点」：命令一开就把本文锚点列出来（标题 + 手写 `<a id>`）。
#[test]
fn anchor_command_opens_dialog_with_heading_list() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 第一章\n\n正文 <a id=\"pin\"></a>\n\n## 小节 一", None);
    app.home = false;
    app.execute(Command::Anchor, &ctx);
    assert!(app.anchor_dialog.open, "命令应打开锚点弹窗");
    app.load_anchor_targets();
    let slugs: Vec<&str> = app
        .anchor_dialog
        .anchors
        .iter()
        .map(|a| a.slug.as_str())
        .collect();
    assert_eq!(
        slugs,
        vec!["第一章", "pin", "小节-一"],
        "锚点列表：{slugs:?}"
    );
    assert!(
        app.anchor_dialog.anchors[1].explicit,
        "手写 <a id> 要标成显式锚点"
    );
}

/// 选中某个标题后确认：写入的是 GitHub/Typora 通用的 `[标题](#slug)`。
#[test]
fn anchor_dialog_inserts_github_style_link() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 第一章\n\n正文段落\n\n## 小节 一", None);
    app.home = false;
    // 光标停在正文段落末尾（active=2 是段落，块 1 是空行）。
    app.editor.active = 2;
    app.editor.last_cursor = app.doc.blocks[2].plain().chars().count();
    app.execute(Command::Anchor, &ctx);
    app.load_anchor_targets();
    let i = app
        .anchor_dialog
        .anchors
        .iter()
        .position(|a| a.slug == "小节-一")
        .expect("应列出二级标题");
    app.anchor_dialog.picked = Some(i);
    app.anchor_dialog.text.clear();
    app.confirm_anchor_dialog();
    assert!(
        app.doc.source().contains("[小节 一](#小节-一)"),
        "写入的链接要兼容 GitHub 的标题锚：{}",
        app.doc.source()
    );
    assert!(!app.anchor_dialog.open, "确认后弹窗关闭");
}

/// 自定义锚点 + 「同时插入节点」：文档里落地的是 `<a id="…"></a>` 加一条 `#id` 链接。
#[test]
fn anchor_dialog_custom_id_writes_node_and_link() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("正文段落", None);
    app.home = false;
    app.editor.active = 0;
    app.editor.last_cursor = app.doc.blocks[0].plain().chars().count();
    app.execute(Command::Anchor, &ctx);
    app.load_anchor_targets();
    app.anchor_dialog.custom = "我的锚点".to_string();
    app.anchor_dialog.insert_node = true;
    app.anchor_dialog.text = "跳到那里".to_string();
    app.confirm_anchor_dialog();
    let src = app.doc.source();
    assert!(
        src.contains("<a id=\"我的锚点\"></a>"),
        "应写入锚点节点：{src}"
    );
    assert!(
        src.contains("[跳到那里](#我的锚点)"),
        "应写入跳转链接：{src}"
    );
}

/// 点 `#锚点` 链接：跳到本文对应标题，并把目标块滚到视野顶部。
#[test]
fn open_link_jumps_to_heading_in_same_doc() {
    let mut app = test_app();
    app.doc = Document::new("# 开头\n\n正文\n\n# 结尾章\n\n收尾", None);
    app.home = false;
    app.open_link("#结尾章");
    assert_eq!(app.editor.active, 4, "应停在「结尾章」那一块");
    assert_eq!(app.editor.scroll_req, Some(4));
    assert!(app.editor.scroll_top, "锚点跳转对齐视口顶部");

    // 百分号编码（别处工具导出的写法）也要认。
    app.open_link("#%E7%BB%93%E5%B0%BE%E7%AB%A0");
    assert_eq!(app.editor.active, 4);

    // 找不到时给出明确提示，而不是静默无反应。
    app.open_link("#没有这一章");
    assert!(
        app.status.contains("没有锚点"),
        "未知锚点要提示：{}",
        app.status
    );
}

/// 跨文件锚点：`另一篇.md#标题` 打开那个标签页并跳到对应标题。
///
/// 这里直接往 tabs 里放一个已打开的标签，走的是「链接指向已打开文件」的分支——
/// 不经过 `open_file` 的读盘 + 写配置，测试不会碰到用户的 ~/.markd。
#[test]
fn open_link_opens_other_file_and_jumps() {
    let dir = std::env::temp_dir().join(format!("markd-anchor-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("临时目录");
    let a = dir.join("a.md");
    let b = dir.join("b.md");
    std::fs::write(&a, "# 甲\n\n正文").expect("写 a.md");
    std::fs::write(&b, "# 乙\n\n## 末章\n\n内容").expect("写 b.md");

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::open(std::fs::read_to_string(&a).unwrap(), Some(a.clone()));
    app.home = false;
    let bdoc = Document::open(std::fs::read_to_string(&b).unwrap(), Some(b.clone()));
    let outline = bdoc.outline();
    app.tabs = vec![
        Tab {
            uid: 1,
            path: Some(a.clone()),
            seq: 0,
            state: None,
        },
        Tab {
            uid: 2,
            path: Some(b.clone()),
            seq: 0,
            state: Some(TabState {
                doc: bdoc,
                editor: EditorState::default(),
                outline,
                stats: Default::default(),
            }),
        },
    ];
    app.active = 0;
    let _ = &ctx;

    app.open_link("b.md#末章");
    assert_eq!(app.doc.path.as_deref(), Some(b.as_path()), "应切到 b.md");
    assert_eq!(app.editor.active, 2, "应停在「末章」那一块");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 锚点弹窗要真的能画出来（下拉、标题列表、预览、复选框）。
///
/// 弹窗里的 UI 代码只有跑一帧才会执行：下拉里画工作区文件、列表画标题、
/// 底部有「将写入」预览。这条测试专门覆盖那段渲染路径，避免只在单测里拼
/// 数据结构、真机上一点就崩。
#[test]
fn anchor_dialog_renders_in_a_real_frame() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("# 第一章\n\n正文\n\n## 小节 一\n\n更多", None);
    app.home = false;
    app.execute(Command::Anchor, &ctx);
    app.toolbar_tab = ToolbarTab::Insert;
    let mut frame = eframe::Frame::_new_kittest();
    for _ in 0..3 {
        run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    assert!(app.anchor_dialog.open, "空转几帧后弹窗仍开着");
    assert!(
        !app.anchor_dialog.anchors.is_empty(),
        "渲染时也要把锚点列表加载好"
    );
    // 点一个标题（模拟用户单击列表项）后确认，链接要按该项生成。
    app.anchor_dialog.picked = Some(0);
    app.anchor_dialog.text.clear();
    app.confirm_anchor_dialog();
    assert!(
        app.doc.source().contains("(#第一章)"),
        "{}",
        app.doc.source()
    );
}

/// 回归：编辑态代码块的语言搜索，点搜索框 / 选语言行都不能被代码编辑框抢焦点。
/// 旧实现里块内「点留白聚焦 TextEdit」的兜底只看全局 `primary_clicked` 和坐标，
/// 弹层盖在代码块上方时把弹层点击当成正文点击：焦点抢回代码框，
/// 输入的 "Python" 直接写进代码，搜索框永远搜不了（用户报的 bug）。
#[test]
fn code_lang_search_in_edit_mode_keeps_focus_in_popup() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("```rust\nfn main() {}\n```", None);
    app.home = false;
    app.editor.active = 0; // 代码块进入编辑态，语言下拉画在功能栏里
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    crate::render::COMBO_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let me = std::thread::current().id();
    let (rect, popup_id, ..) = *crate::render::COMBO_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.4 == me)
        .expect("编辑态代码块应有语言下拉");
    for ev in [
        vec![egui::Event::PointerMoved(rect.center())],
        vec![pointer_button(rect.center(), true)],
        vec![pointer_button(rect.center(), false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    assert!(egui::Popup::is_id_open(&ctx, popup_id), "语言下拉应打开");

    // 点弹层顶部的搜索框（hint 文字的位置就在输入框内）。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let hint = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("搜索语言") => {
                Some(t.pos + egui::vec2(3.0, 3.0))
            }
            _ => None,
        })
        .expect("弹层里应有搜索框");
    for ev in [
        vec![egui::Event::PointerMoved(hint)],
        vec![pointer_button(hint, true)],
        vec![pointer_button(hint, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    // 真实键入：旧实现这几个字会落进代码正文，搜索框仍空着。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("Python".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.doc.source(),
        "```rust\nfn main() {}\n```",
        "在搜索框打字不能写进代码正文"
    );
    assert!(ctx.memory(|m| m.focused()).is_some(), "搜索框应持有焦点");

    // 过滤后 A→Z 只留下命中项；取搜索框下方的 `python` 行点它。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let row = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "python" && t.pos.y > hint.y + 20.0 => {
                Some(t.pos + egui::vec2(3.0, 3.0))
            }
            _ => None,
        })
        .next()
        .expect("搜 Python 后列表里应有 python 行");
    for ev in [
        vec![egui::Event::PointerMoved(row)],
        vec![pointer_button(row, true)],
        vec![pointer_button(row, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.doc.source(),
        "```python\nfn main() {}\n```",
        "点 python 行应把围栏语言改掉，且不碰代码正文"
    );
    assert!(
        !egui::Popup::is_id_open(&ctx, popup_id),
        "选完语言应收起下拉"
    );
}

/// 回归：渲染态代码块打开语言下拉时，点搜索框 / 打字不能误建选区或激活代码块。
/// 渲染态的跨块拖选靠全局 `press_origin()` 锚定；弹层盖在代码上时那次按下
/// 属于弹层，旧实现会在代码里锚出零长度选区，随后打字被「跨块选区输入」
/// 分支吃掉，文字又进了代码正文。
#[test]
fn code_lang_search_in_rendered_mode_keeps_code_untouched() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("段落\n\n```rust\nfn main() {}\n```", None);
    app.home = false;
    app.editor.active = 0; // 代码组是渲染态
    for _ in 0..4 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    crate::render::COMBO_TRACE.lock().unwrap().clear();
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let me = std::thread::current().id();
    let (rect, popup_id, ..) = *crate::render::COMBO_TRACE
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.4 == me)
        .expect("渲染态代码块应有语言下拉");
    for ev in [
        vec![egui::Event::PointerMoved(rect.center())],
        vec![pointer_button(rect.center(), true)],
        vec![pointer_button(rect.center(), false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    assert!(egui::Popup::is_id_open(&ctx, popup_id), "语言下拉应打开");

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let hint = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("搜索语言") => {
                Some(t.pos + egui::vec2(3.0, 3.0))
            }
            _ => None,
        })
        .expect("弹层里应有搜索框");
    for ev in [
        vec![egui::Event::PointerMoved(hint)],
        vec![pointer_button(hint, true)],
        vec![pointer_button(hint, false)],
    ] {
        run_real_frame(&ctx, &mut app, &mut frame, ev);
    }
    assert!(
        app.editor.cross_sel.is_none(),
        "点弹层搜索框不能在代码里锚出选区"
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("Python".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(
        app.doc.source(),
        "段落\n\n```rust\nfn main() {}\n```",
        "在搜索框打字既不能进代码正文，也不能把代码块切进编辑态"
    );
    assert_eq!(app.editor.active, 0, "代码块不应被弹层点击激活");
}

/// 「开始 → 字体颜色」：命令登记、真实点盒子开弹窗、色板选色写回、
/// 同一行两段不同颜色、同色再点取消与撤销。
#[test]
fn toolbar_font_color_marks_text_with_span() {
    fn label_pos_after(
        shapes: &[egui::epaint::ClippedShape],
        label: &str,
        min_y: f32,
    ) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > min_y).then_some(p)
            }
            _ => None,
        })
    }
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            for ev in [
                vec![egui::Event::PointerMoved(p)],
                vec![pointer_button(p, true)],
                vec![pointer_button(p, false)],
            ] {
                run_real_frame_stable_ext(ctx, app, frame, ev);
            }
            for _ in 0..2 {
                run_real_frame_stable_ext(ctx, app, frame, vec![]);
            }
        };

    assert!(Command::all().contains(&Command::FontColor));
    assert_eq!(Command::FontColor.label(), "字体颜色…");

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.doc = Document::new("第一行文字", None);
    app.editor.active = 0;
    let mut frame = eframe::Frame::_new_kittest();

    // 盒子在「开始」页；点它要打开调色板弹窗。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let box_pos =
        label_pos_after(&shapes, "字体颜色", TOOLBOX_AREA_TOP).expect("开始页应有「字体颜色」盒子");
    click(&ctx, &mut app, &mut frame, box_pos);
    assert!(app.font_color_dialog.open, "点盒子应打开调色板");

    // 选蓝色 → 应用：无选区时整行包一层 span。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let blue = label_pos_after(&shapes, "蓝", 150.0).expect("色板应有蓝色按钮");
    click(&ctx, &mut app, &mut frame, blue);
    assert_eq!(app.font_color_dialog.rgb, [0x3A, 0x6E, 0xD0]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let apply = label_pos_after(&shapes, "应用", 150.0).expect("弹窗应有「应用」按钮");
    click(&ctx, &mut app, &mut frame, apply);
    assert_eq!(
        app.doc.source(),
        "<span style=\"color:#3a6ed0\">第一行文字</span>"
    );
    assert!(!app.font_color_dialog.open, "应用后应关闭弹窗");

    // 弹窗记住上次颜色：再次应用同色是开关，整行颜色被去掉。
    app.confirm_font_color_dialog();
    assert_eq!(app.doc.source(), "第一行文字", "同色再点一次应取消");

    // 同一行两段不同颜色：先在缓冲区给「甲乙」上红，再给后面的「丙丁」上蓝。
    app.doc = Document::new("甲乙丙丁", None);
    app.editor = EditorState::default();
    app.editor.active = 0;
    app.font_color_dialog.rgb = [0xD9, 0x3A, 0x3A];
    app.confirm_font_color_dialog();
    let red_open = "<span style=\"color:#d93a3a\">";
    assert_eq!(app.doc.source(), format!("{red_open}甲乙丙丁</span>"));
    let off = red_open.chars().count() + 2; // 跳过 span 开标签和「甲乙」
    app.editor.sel = Some((off, off + 2));
    app.font_color_dialog.rgb = [0x3A, 0x6E, 0xD0];
    app.confirm_font_color_dialog();
    assert_eq!(
        app.doc.source(),
        format!("{red_open}甲乙<span style=\"color:#3a6ed0\">丙丁</span></span>")
    );
    let blocks = crate::ast::parse(&app.doc.source());
    assert_eq!(blocks.len(), 1, "两种颜色仍属于同一段");
    assert_eq!(blocks[0].plain(), "甲乙丙丁", "颜色标记不能进所见文本");

    app.execute(Command::Undo, &ctx);
    assert_eq!(
        app.doc.source(),
        format!("{red_open}甲乙丙丁</span>"),
        "上色应可撤销"
    );
}

/// 回归：光标在表格某行时点「− 行」，删掉该行后光标不能消失，
/// 要落到顶上来的那一行、同一列、同一格内位置继续闪烁。
#[test]
fn deleting_table_row_moves_caret_to_next_row() {
    let src = "| H0 | H1 | H2 | H3 | H4 |\n| --- | --- | --- | --- | --- |\n\
               | R1C0 | R1C1 | R1C2 | R1C3 | R1C4 |\n\
               | R2C0 | R2C1 | R2C2 | R2C3 | R2C4 |\n\
               | R3C0 | R3C1 | R3C2 | R3C3 | R3C4 |\n\
               | R4C0 | R4C1 | R4C2 | R4C3 | R4C4 |";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos + egui::vec2(3.0, 3.0)),
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame(ctx, app, frame, vec![]);
        };

    // 点第三行第三列（含表头行下标 2）的格子，让光标落在那里。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let cell = find(&shapes, "R2C2").expect("编辑态应渲染该单元格");
    click(&ctx, &mut app, &mut frame, cell);
    for _ in 0..2 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }
    assert_eq!(
        app.editor.table_cell.map(|(b, r, c, _)| (b, r, c)),
        Some((0, 2, 2)),
        "光标应先落在待删除的那一格"
    );

    // 点「− 行」：操作基准就是光标所在行。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let minus = find(&shapes, "− 行").expect("编辑态表格应有「− 行」按钮");
    click(&ctx, &mut app, &mut frame, minus);
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    assert!(
        !app.doc.source().contains("R2C2"),
        "该行应已被删除：{:?}",
        app.doc.source()
    );
    assert!(
        app.doc.source().contains("R3C2"),
        "下一行应前移：{:?}",
        app.doc.source()
    );
    assert_eq!(
        app.editor.table_cell.map(|(b, r, c, _)| (b, r, c)),
        Some((0, 2, 2)),
        "删除后光标应留在原来的行/列位置，由下一行顶上来的格子接住"
    );
    assert!(
        ctx.memory(|m| m.focused().is_some()),
        "删除行后必须有控件持有键盘焦点（光标在闪烁）"
    );
    assert_eq!(app.editor.table_focus_caret, None, "聚焦请求应已消费");
}

/// 回归：加行/减行/加列/减列之后光标都不能消失，要落到新格或顶上来的格。
#[test]
fn table_add_delete_ops_keep_caret_in_target_cell() {
    let src = "| H0 | H1 | H2 | H3 | H4 |\n| --- | --- | --- | --- | --- |\n\
               | R1C0 | R1C1 | R1C2 | R1C3 | R1C4 |\n\
               | R2C0 | R2C1 | R2C2 | R2C3 | R2C4 |\n\
               | R3C0 | R3C1 | R3C2 | R3C3 | R3C4 |\n\
               | R4C0 | R4C1 | R4C2 | R4C3 | R4C4 |";
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new(src, None);
    app.home = false;
    app.editor.active = 0;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let find = |shapes: &[egui::epaint::ClippedShape], name: &str| -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos + egui::vec2(3.0, 3.0)),
            _ => None,
        })
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame(ctx, app, frame, vec![]);
        };
    let click_named =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, name: &str| {
            let (shapes, _) = run_real_frame_ext(ctx, app, frame, vec![]);
            let p = find(&shapes, name).unwrap_or_else(|| panic!("未找到按钮/单元格：{name}"));
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            click(ctx, app, frame, p);
            for _ in 0..2 {
                run_real_frame(ctx, app, frame, vec![]);
            }
        };
    let caret_cell = |app: &MarkdApp| app.editor.table_cell.map(|(b, r, c, _)| (b, r, c));

    // 起点：第三行第三列
    click_named(&ctx, &mut app, &mut frame, "R2C2");
    assert_eq!(caret_cell(&app), Some((0, 2, 2)));

    // 加行：落到新插入的空行、同一列，光标在空开头。
    click_named(&ctx, &mut app, &mut frame, "+ 行");
    assert_eq!(caret_cell(&app), Some((0, 3, 2)), "加行后光标应落在新行");
    assert_eq!(app.editor.table_cell.map(|(_, _, _, p)| p), Some(0));
    assert!(ctx.memory(|m| m.focused().is_some()), "加行后光标应还在闪");

    // 减行：把刚加的空行删掉，下一行顶上来，列不变。
    click_named(&ctx, &mut app, &mut frame, "− 行");
    assert_eq!(
        caret_cell(&app),
        Some((0, 3, 2)),
        "减行后光标应被下一行接住"
    );
    assert!(
        app.doc.source().contains("R3C2"),
        "删掉的是光标所在的空行，下一行应仍在"
    );
    assert_eq!(app.doc.source().lines().count(), 6, "加的行应已被删掉");

    // 加列：落到新插入的空列、同一行。
    click_named(&ctx, &mut app, &mut frame, "+ 列");
    assert_eq!(caret_cell(&app), Some((0, 3, 3)), "加列后光标应落在新列");
    assert_eq!(app.editor.table_cell.map(|(_, _, _, p)| p), Some(0));

    // 换个格子再减列：光标不在被删列时也不能丢。
    click_named(&ctx, &mut app, &mut frame, "R3C2");
    assert_eq!(caret_cell(&app), Some((0, 3, 2)));
    click_named(&ctx, &mut app, &mut frame, "− 列");
    assert_eq!(
        caret_cell(&app),
        Some((0, 3, 2)),
        "减列后光标应被下一列接住"
    );
    assert!(ctx.memory(|m| m.focused().is_some()), "减列后光标应还在闪");
    assert!(
        app.doc.source().contains("R3C3"),
        "删的是第 2 列，后面的列应左移"
    );
}

/// 编辑区左右上角把手：右键开 AI 输入面板（预留），左键切大纲侧栏。
#[test]
fn editor_edge_handles_toggle_ai_input_and_outline() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 标题\n正文", None);
    app.editor.active = 0;
    app.outline = app.doc.outline();
    app.config.show_sidebar = false;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let handle = |shapes: &[egui::epaint::ClippedShape], right: bool| -> egui::Pos2 {
        let mut xs: Vec<egui::Pos2> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == "<" || t.galley.text() == ">" => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.y < 300.0).then_some(p)
                }
                _ => None,
            })
            .collect();
        xs.sort_by(|a, b| a.x.total_cmp(&b.x));
        if right {
            *xs.last().expect("应有右上角把手")
        } else {
            *xs.first().expect("应有左上角把手")
        }
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame(ctx, app, frame, vec![]);
        };

    // 右把手：打开预留输入框，打字只留在草稿里，不动正文。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = handle(&shapes, true);
    click(&ctx, &mut app, &mut frame, p);
    assert!(app.ai_panel_open, "点右把手应打开 AI 输入面板");
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("问题".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.ai_input, "问题", "输入应写进面板草稿");
    assert_eq!(app.doc.source(), "# 标题\n正文", "预留面板不能改文档");

    // 再点一次右把手：关闭。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = handle(&shapes, true);
    click(&ctx, &mut app, &mut frame, p);
    assert!(!app.ai_panel_open, "再点右把手应收起面板");

    // 左把手：默认展开大纲侧栏。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = handle(&shapes, false);
    click(&ctx, &mut app, &mut frame, p);
    assert!(
        app.config.show_sidebar && app.side_tab == SideTab::Outline && app.config.show_outline,
        "点左把手应显示大纲"
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);

    // 再点左把手：收起大纲。
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = handle(&shapes, false);
    click(&ctx, &mut app, &mut frame, p);
    assert!(!app.config.show_sidebar, "再点左把手应收起大纲");
}

/// AI 面板：回车与「发送」按钮都能提交；Shift+Enter 仍保留换行。
#[test]
fn ai_panel_sends_on_enter_and_button() {
    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.ai_panel_open = true;
    app.ai_focus = true;
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    // 回车发送：输入被清空，内容暂存在 ai_last_sent，文档不受影响。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("问题一".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.ai_input, "问题一");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![key(egui::Key::Enter, Default::default())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.ai_input, "", "回车发送后输入框应清空（不能留尾随换行）");
    assert_eq!(app.ai_last_sent, "问题一");

    // 独立发送按钮走同一条提交路径。
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("问题二".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let send = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "发送" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("AI 面板应有「发送」按钮");
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::PointerMoved(send)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![pointer_button(send, true)]);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![pointer_button(send, false)],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.ai_input, "");
    assert_eq!(app.ai_last_sent, "问题二");

    // Shift+Enter 还是换行，不该触发发送。按钮点击会让输入框失焦，先要回焦点。
    app.ai_focus = true;
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("第一行".into())],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![key(
            egui::Key::Enter,
            egui::Modifiers {
                shift: true,
                ..Default::default()
            },
        )],
    );
    run_real_frame(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Text("第二行".into())],
    );
    run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.ai_input, "第一行\n第二行", "Shift+Enter 应插入换行");
    assert_eq!(app.ai_last_sent, "问题二", "换行不能被当成发送");
}

/// 右上角把手必须完整让开垂直滚动条，不能压在滚动条上。
#[test]
fn right_edge_handle_clears_scrollbar() {
    let bounds = egui::Rect::from_min_size(egui::pos2(100.0, 200.0), egui::vec2(800.0, 500.0));
    let scroll_width = 14.0; // 条宽 + 内外边距的合成值
    let (left, right) = super::ui::edge_handle_pos(bounds, scroll_width);
    let size = egui::vec2(25.0, 46.0);
    let right_rect = egui::Rect::from_min_size(right, size);

    assert_eq!(left, bounds.min, "左把手仍贴左上角");
    assert!(
        right_rect.right() <= bounds.right() - scroll_width + 0.01,
        "右把手右缘不得进入滚动条区域：{right_rect:?}"
    );
    // 与 editor::scroll_bar_zone 同口径：从 right-2 起向右占一整条。
    let bar_zone = egui::Rect::from_min_max(
        egui::pos2(bounds.right() - 2.0, bounds.top()),
        egui::pos2(bounds.right() + scroll_width, bounds.bottom()),
    );
    assert!(!right_rect.intersects(bar_zone), "右把手不应与滚动条重叠");
}

/// 大纲默认比文件树宽，且两者宽度互不影响。
#[test]
fn outline_width_is_independent_and_wider_by_default() {
    let config = Config::default();
    assert!(
        config.outline_width > config.sidebar_width,
        "大纲标题较长，默认应比文件栏宽"
    );
    assert_eq!(
        super::update::sidebar_width_for(&config, SideTab::Outline),
        302.0
    );
    assert_eq!(
        super::update::sidebar_width_for(&config, SideTab::Files),
        189.0
    );

    let mut config = config;
    config.outline_width = 420.0;
    config.sidebar_width = 200.0;
    assert_eq!(
        super::update::sidebar_width_for(&config, SideTab::Outline),
        420.0
    );
    assert_eq!(
        super::update::sidebar_width_for(&config, SideTab::Files),
        200.0
    );
}

/// 大纲页头只留一枚「收起」图标（«），点一下收起全部小节，再点取消收起；
/// 左侧不再显示「大纲」两个小字。
#[test]
fn outline_header_uses_single_fold_toggle_icon() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.doc = Document::new("# 甲\n## 甲一\n# 乙\n## 乙一", None);
    app.outline = app.doc.outline();
    app.config.show_sidebar = true;
    app.side_tab = SideTab::Outline;
    app.config.show_sidebar_header = true;
    app.outline_folded.clear();
    for _ in 0..3 {
        run_real_frame(&ctx, &mut app, &mut frame, vec![]);
    }

    let glyph = |shapes: &[egui::epaint::ClippedShape], text: &str| -> Option<egui::Pos2> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    let p = t.pos + t.galley.rect.center().to_vec2();
                    (p.x < 400.0).then_some(p)
                }
                _ => None,
            })
            .min_by(|a, b| a.y.total_cmp(&b.y))
    };
    let click =
        |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
            run_real_frame(ctx, app, frame, vec![egui::Event::PointerMoved(p)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, true)]);
            run_real_frame(ctx, app, frame, vec![pointer_button(p, false)]);
            run_real_frame(ctx, app, frame, vec![]);
        };
    let has_text = |shapes: &[egui::epaint::ClippedShape], text: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text() == text,
            _ => false,
        })
    };

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        !has_text(&shapes, "展开") && !has_text(&shapes, "折叠"),
        "页头不应再用「展开 / 折叠」文字"
    );
    let icon = glyph(&shapes, "«").expect("页头应显示 « 收起图标");
    // 「大纲」两个字只能从页头消失；底部状态栏里的文件/大纲切换入口仍要保留，
    // 所以按「与图标同一行」来限定检查范围，避免误伤底部切换入口。
    assert!(
        !shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "大纲" => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                p.x < 400.0 && (p.y - icon.y).abs() < 20.0
            }
            _ => false,
        }),
        "页头不应再显示「大纲」两个小字"
    );
    click(&ctx, &mut app, &mut frame, icon);
    assert!(
        app.outline_folded.contains(&0) && app.outline_folded.contains(&2),
        "点图标应收起所有含小节的标题：{:?}",
        app.outline_folded
    );

    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let icon_again = glyph(&shapes, "«").expect("取消收起态仍应显示同一枚 « 图标");
    click(&ctx, &mut app, &mut frame, icon_again);
    assert!(app.outline_folded.is_empty(), "再点同一图标应取消收起");
}

/// 插入选项卡的「批注」按钮：真实点击应打开弹窗，填标签与内容后确认写
/// `<span data-note=… data-tag=…>`；同标签同内容再应用一次应取消。
#[test]
fn toolbar_comment_button_inserts_annotation_span() {
    fn label_pos_after(
        shapes: &[egui::epaint::ClippedShape],
        label: &str,
        min_y: f32,
    ) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > min_y).then_some(p)
            }
            _ => None,
        })
    }
    let click = |ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2| {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
    };

    assert!(Command::all().contains(&Command::Comment));
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Insert;
    app.doc = Document::new("这段文字", None);
    // 选中中间两个字
    app.editor.active = 0;
    app.editor.sel = Some((2, 4));
    app.editor.last_sel = Some((0, 2, 4));
    let mut frame = eframe::Frame::_new_kittest();

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let box_pos = label_pos_after(&shapes, "批注", TOOLBOX_AREA_TOP).expect("插入页应有批注盒");
    click(&ctx, &mut app, &mut frame, box_pos);
    assert!(app.comment_dialog.open, "点批注应打开弹窗");
    assert_eq!(app.comment_dialog.tag, "批注", "默认标签应是「批注」");

    app.comment_dialog.tag = "重点".to_string();
    app.comment_dialog.note = "这里需要补充说明 A > B".to_string();
    app.confirm_comment_dialog();
    assert!(!app.comment_dialog.open, "确认后应关弹窗");
    assert_eq!(
        app.doc.source(),
        "这段<span data-note=\"这里需要补充说明 A &gt; B\" data-tag=\"重点\">文字</span>",
        "应写入转义后的批注 span"
    );

    // 同标签同内容再应用一次（重新选中批注的可见文字）应取消批注。
    let src = app.doc.source();
    let byte_a = src.find('>').unwrap() + 1; // 开标签结束
    let a = src[..byte_a].chars().count();
    let z = a + "文字".chars().count();
    app.editor.sel = Some((a, z)); // 跳过开标签，选「文字」
    app.editor.last_sel = Some((0, a, z));
    app.open_comment_dialog();
    app.comment_dialog.tag = "重点".to_string();
    app.comment_dialog.note = "这里需要补充说明 A > B".to_string();
    app.confirm_comment_dialog();
    assert_eq!(app.doc.source(), "这段文字", "相同批注再应用应取消");
}
