use super::harness::*;
use super::*;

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

/// 图片右键菜单：功能项齐全、紫色主题菜单盖掉通用编辑区菜单，本地/云端都能打开。
#[test]
fn image_context_menu_shows_all_actions_by_url_kind() {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("![a](imgs/a.png)", None);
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

    // 本地图片：菜单里应有截图里的全部功能项，且不弹通用菜单的「剪切」。
    app.image_ctx_menu = Some(ImageMenuTarget {
        block: 0,
        no: 0,
        url: "imgs/a.png".to_string(),
        pos: egui::pos2(600.0, 500.0),
    });
    // Area 首帧是 sizing pass，下一帧才真正绘制。
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts = texts_of(&shapes);
    for label in [
        "在浏览器中打开图片…",
        "上传图片",
        "复制图片到…",
        "缩放图片",
        "转换图片语法",
        "删除图片",
        "剪切",
        "拷贝",
        "拷贝图片",
        "将图像另存为…",
    ] {
        assert!(texts.iter().any(|t| t == label), "缺少菜单项 {label}：{texts:?}");
    }

    // 云端图片同样能打开同一套菜单（上传会走覆盖逻辑）。
    app.doc = Document::new("![a](https://cdn.example.com/a.png)", None);
    app.image_ctx_menu = Some(ImageMenuTarget {
        block: 0,
        no: 0,
        url: "https://cdn.example.com/a.png".to_string(),
        pos: egui::pos2(600.0, 500.0),
    });
    let _ = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
    let texts = texts_of(&shapes);
    assert!(texts.iter().any(|t| t == "上传图片"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "拷贝图片"), "{texts:?}");
}

/// 图片语法转换 / 宽度 / 删除的源码级回归：Markdown ↔ HTML、缩放写回、删最后一张删块。
#[test]
fn image_menu_source_helpers_convert_scale_and_delete() {
    let doc = Document::new("![a](imgs/a.png){width=300}", None);
    let html = convert_image_syntax_source(&doc, 0, 0, ImageSyntax::Html).unwrap();
    assert_eq!(html, "<img src=\"imgs/a.png\" alt=\"a\" width=\"300\" />");
    let html_doc = Document::new(&html, None);
    assert!(
        matches!(
            &html_doc.blocks[0],
            crate::ast::Block::Paragraph { content, .. }
                if matches!(&content[0], crate::ast::Inline::Image { url, width: Some(300), .. } if url == "imgs/a.png")
        ),
        "HTML 图片语法应解析成 Inline::Image：{:?}",
        html_doc.blocks[0]
    );
    if let crate::ast::Block::Paragraph { content, .. } = &html_doc.blocks[0] {
        assert_eq!(crate::ast::inline_plain(content), "a");
    }
    let md = convert_image_syntax_source(&html_doc, 0, 0, ImageSyntax::Markdown).unwrap();
    assert_eq!(md, "![a](imgs/a.png){width=300}");

    let scaled = set_image_width_source(&doc, 0, 0, Some(150)).unwrap();
    assert_eq!(scaled, "![a](imgs/a.png){width=150}");
    let reset = set_image_width_source(&doc, 0, 0, None).unwrap();
    assert_eq!(reset, "![a](imgs/a.png)");
    assert_eq!(
        image_source_token(&doc, 0, 0).as_deref(),
        Some("![a](imgs/a.png){width=300}")
    );

    assert_eq!(
        delete_image_source(&doc, 0, 0),
        Some(ImageSourceEdit::Remove)
    );

    // 混排段落：只摘掉图片，文字保留。
    let mixed = Document::new("前文 ![a](imgs/a.png) 后文", None);
    let edited = delete_image_source(&mixed, 0, 0).unwrap();
    assert_eq!(edited, ImageSourceEdit::Replace("前文  后文".to_string()));
    let mixed_width = set_image_width_source(&mixed, 0, 0, Some(120)).unwrap();
    assert_eq!(mixed_width, "前文 ![a](imgs/a.png){width=120} 后文");
}

/// 真实菜单交互：悬停「缩放图片」出子菜单，点 50% 写回宽度；再转 HTML 语法、删除图片。
#[test]
fn image_context_menu_scale_convert_and_delete_clicks_work() {
    use egui::{Event, PointerButton};

    let root = std::env::temp_dir().join(format!(
        "markd-image-menu-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(root.join("imgs")).unwrap();
    image::RgbaImage::from_pixel(200, 100, image::Rgba([180, 80, 220, 255]))
        .save(root.join("imgs/a.png"))
        .unwrap();
    let doc_path = root.join("note.md");
    std::fs::write(&doc_path, "").unwrap();

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.doc = Document::new("![a](imgs/a.png){width=200}", Some(doc_path.clone()));
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        fn walk<'a>(
            shape: &'a egui::Shape,
            label: &str,
            out: &mut Vec<egui::Pos2>,
        ) {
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
    let click = |app: &mut MarkdApp, frame: &mut eframe::Frame, pos: egui::Pos2| {
        for events in [
            vec![Event::PointerMoved(pos)],
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ],
            vec![],
            vec![],
        ] {
            run_real_frame_stable_ext(&ctx, app, frame, events);
        }
    };
    let open_menu = |app: &mut MarkdApp, frame: &mut eframe::Frame| {
        app.image_ctx_menu = Some(ImageMenuTarget {
            block: 0,
            no: 0,
            url: "imgs/a.png".to_string(),
            pos: egui::pos2(120.0, 100.0),
        });
        let _ = run_real_frame_stable_ext(&ctx, app, frame, vec![]);
        let (shapes, _) = run_real_frame_stable_ext(&ctx, app, frame, vec![]);
        shapes
    };

    // 缩放：悬停行 -> 子菜单出现 -> 点 50% -> 宽度 200→100。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let _ = shapes;
    let shapes = open_menu(&mut app, &mut frame);
    let scale = label_pos(&shapes, "缩放图片").expect("应有缩放图片项");
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![Event::PointerMoved(scale)]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let sub = label_pos(&shapes, "50%").expect("悬停缩放图片应弹出百分比子菜单");
    click(&mut app, &mut frame, sub);
    assert!(
        app.doc.source().contains("{width=100}"),
        "点 50% 应写回 100px：{}",
        app.doc.source()
    );
    assert!(app.image_ctx_menu.is_none(), "点完菜单项应关闭");

    // 转换语法：Markdown -> HTML，且仍解析成图片（右键菜单可再次打开）。
    let shapes = open_menu(&mut app, &mut frame);
    let convert = label_pos(&shapes, "转换图片语法").expect("应有转换图片语法项");
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![Event::PointerMoved(convert)]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let html_item = label_pos(&shapes, "HTML 图片").expect("悬停转换语法应弹出 Markdown/HTML 子菜单");
    click(&mut app, &mut frame, html_item);
    assert!(
        app.doc.source().contains("<img src=\"imgs/a.png\" alt=\"a\" width=\"100\" />"),
        "应转换为 HTML 图片语法：{}",
        app.doc.source()
    );
    assert!(
        matches!(
            &app.doc.blocks[0],
            crate::ast::Block::Paragraph { content, .. }
                if matches!(&content[0], crate::ast::Inline::Image { width: Some(100), .. })
        ),
        "HTML 图片应继续识别为图片块：{:?}",
        app.doc.blocks[0]
    );

    // 删除：整块只剩这一张图时删除后回到空段落。
    let shapes = open_menu(&mut app, &mut frame);
    let del = label_pos(&shapes, "删除图片").expect("应有删除图片项");
    click(&mut app, &mut frame, del);
    assert!(!app.doc.source().contains("a.png"), "{}", app.doc.source());
    assert!(app.doc.blocks.len() >= 1, "删最后一张图后保留一个空段落");
    let _ = std::fs::remove_dir_all(&root);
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
            .is_some_and(|t| t.url == "imgs/a.png"),
        "右键图片应记住它的 URL：{:?}",
        app.image_ctx_menu
    );
    assert!(
        app.editor.context_menu.is_none(),
        "图片菜单优先，通用菜单不要同时出现"
    );

    // 点「上传图片」：没配图床时只应提示，菜单随之关闭。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let item = label_pos(&shapes, "上传图片").expect("图片菜单应渲染上传项");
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

/// 图片按钮：点击直接弹出「插入图片」小窗口（推荐网络图床 + 本地图片两个入口），
/// 不再有下拉菜单，也不再有「AI生成图片」占位项。
#[test]
fn toolbar_image_button_opens_insert_dialog() {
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
        .expect("插入页应有图片按钮");
    assert!(
        any_text(&shapes, "插入图片").is_none(),
        "弹窗未打开时不应出现「插入图片」窗口"
    );

    click(&ctx, &mut app, &mut frame, btn);
    assert!(app.image_dialog.open, "点击图片按钮应打开插入图片弹窗");
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        any_text(&shapes, "插入图片").is_some(),
        "应弹出插入图片小窗口"
    );
    assert!(
        any_text(&shapes, "支持本地文件、网络链接与剪贴板截图").is_some(),
        "弹窗应显示与参考页一致的副标题"
    );
    let local = any_text(&shapes, "本地图片").expect("应有本地图片页签");
    let host = any_text(&shapes, "上传图床").expect("应有上传图床页签");
    let paste = any_text(&shapes, "截图粘贴").expect("应有截图粘贴页签");
    assert!(
        any_text(&shapes, "网络图片").is_none(),
        "「网络图片」页签已改为「上传图床」"
    );
    assert!(
        host.x > local.x && paste.x > host.x,
        "三个来源页签应横向排列"
    );
    assert!(
        any_text(&shapes, "点击选择图片，或将图片拖到此处").is_some(),
        "本地图片页默认显示上传区"
    );
    assert!(
        any_text(&shapes, "取消").is_some() && any_text(&shapes, "插入图片").is_some(),
        "底栏应有取消与插入图片按钮"
    );
    assert!(
        any_text(&shapes, "AI生成图片").is_none(),
        "AI生成图片入口已删除"
    );

    // 切到「上传图床」页：显示本地选图上传区，未配置图床时提示开启路径。
    click(&ctx, &mut app, &mut frame, host);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.image_dialog.tab, ImageDialogTab::Host);
    assert!(
        any_text(&shapes, "点击选择本地图片上传图床，或将图片拖到此处").is_some(),
        "上传图床页应显示本地图片选择上传区"
    );
    assert!(
        any_text(
            &shapes,
            "尚未开启图床（到 设置 → 图像 → 平台 开启后再上传）"
        )
        .is_some(),
        "未开启图床时应提示配置入口"
    );
    // 切到「截图粘贴」页：应出现粘贴提示。
    click(&ctx, &mut app, &mut frame, paste);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.image_dialog.tab, ImageDialogTab::Paste);
    assert!(
        any_text(&shapes, "复制截图后，按 ⌘V / Ctrl+V 粘贴").is_some(),
        "截图粘贴页应显示粘贴提示"
    );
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

/// 「截图粘贴」完整链路：
/// 切页签自动读剪贴板 → 点击粘贴区重新读取 → ⌘V（Event::Paste 文本事件）读图且不污染后台文档 →
/// 点击「插入图片」落盘 PNG 并写入相对 Markdown 图片链接。
#[test]
fn image_dialog_paste_tab_reads_clipboard_and_inserts_png() {
    use crate::app::dialogs::image_insert::set_test_clipboard_image;

    struct ResetClip;
    impl Drop for ResetClip {
        fn drop(&mut self) {
            set_test_clipboard_image(None);
        }
    }
    let _guard = ResetClip;

    fn text_pos(shapes: &[egui::epaint::ClippedShape], s: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == s => {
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
            let _ = run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        let _ = run_real_frame_stable_ext(ctx, app, frame, vec![]);
    }

    let root = std::env::temp_dir().join(format!(
        "markd-paste-dialog-test-{}",
        std::process::id() as u64 * 1000
            + (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_millis() as u64)
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let doc_path = root.join("note.md");
    std::fs::write(&doc_path, "第一行原文").unwrap();

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.doc = Document::new("第一行原文", Some(doc_path.clone()));
    app.image_dialog.open = true;
    app.image_dialog.tab = ImageDialogTab::Local;

    // 1) 剪贴板先备好截图，点击「截图粘贴」页签即自动预览。
    set_test_clipboard_image(Some(egui::ColorImage::new(
        [60, 30],
        vec![egui::Color32::from_rgb(220, 40, 40); 60 * 30],
    )));
    for _ in 0..4 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let paste_tab = text_pos(&shapes, "截图粘贴").expect("应有截图粘贴页签");
    click(&ctx, &mut app, &mut frame, paste_tab);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert_eq!(app.image_dialog.tab, ImageDialogTab::Paste);
    assert_eq!(
        app.image_dialog.paste_image.as_ref().map(|i| i.size),
        Some([60, 30]),
        "切到截图粘贴页应自动读出剪贴板截图"
    );
    assert!(app.image_dialog.paste_texture.is_some());
    assert!(app.image_dialog.paste_bytes > 0 && app.image_dialog.paste_bytes < 60 * 30 * 4);
    assert!(
        text_pos(&shapes, "已就绪：剪贴板截图").is_some(),
        "底部状态应提示已就绪，实得 shapes={:?}",
        shapes.len()
    );

    // 2) 换一张不同尺寸的图，点击虚线粘贴区也能直接读取（之前点击无效）。
    set_test_clipboard_image(Some(egui::ColorImage::new(
        [80, 40],
        vec![egui::Color32::from_rgb(40, 180, 80); 80 * 40],
    )));
    let zone_title = text_pos(&shapes, "复制截图后，按 ⌘V / Ctrl+V 粘贴")
        .or_else(|| text_pos(&shapes, "点击重新读取剪贴板里的最新截图"));
    // 已有预览时点击预览大图本身会重新读取剪贴板；先清除回空态再点粘贴区也验一次。
    let preview_title = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("剪贴板截图 ·") => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("预览态应显示带尺寸的书签标题");
    let clear_pos = egui::pos2(preview_title.x + 253.0, preview_title.y - 121.0);
    click(&ctx, &mut app, &mut frame, clear_pos);
    assert!(
        app.image_dialog.paste_image.is_none(),
        "点 × 应清除当前截图预览"
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        app.image_dialog.paste_image.is_none(),
        "手动清除后静置帧不应把剪贴板旧图自动塞回"
    );
    let zone_hint = text_pos(&shapes, "复制截图后，按 ⌘V / Ctrl+V 粘贴").expect("空态应有粘贴提示");
    click(&ctx, &mut app, &mut frame, zone_hint);
    assert_eq!(
        app.image_dialog.paste_image.as_ref().map(|i| i.size),
        Some([80, 40]),
        "点击粘贴区应读取当前剪贴板里的新截图"
    );
    let _ = zone_title;

    // 3) 从「本地图片」页直接按 ⌘V（模拟剪贴板同时带文本，winit 只发 Event::Paste）：
    // 应自动切到截图粘贴页预览，且绝不把文本粘进后台文档。
    app.image_dialog.tab = ImageDialogTab::Local;
    let before_src = app.doc.source();
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Paste("不应该进入文档的文字".to_string())],
    );
    assert_eq!(app.image_dialog.tab, ImageDialogTab::Paste);
    assert_eq!(
        app.image_dialog.paste_image.as_ref().map(|i| i.size),
        Some([80, 40])
    );
    assert_eq!(
        app.doc.source(),
        before_src,
        "弹窗拦截粘贴后，Event::Paste 文本绝不能漏进后台编辑器文档"
    );

    // 4) 点击底部「插入图片」：落盘 PNG 到文档旁 imgs 目录并插入相对链接。
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let insert_btn = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "插入图片" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .max_by(|a, b| a.y.partial_cmp(&b.y).unwrap())
        .expect("底部应有插入图片按钮");
    click(&ctx, &mut app, &mut frame, insert_btn);
    assert!(!app.image_dialog.open, "插入成功后弹窗应关闭");
    let src = app.doc.source();
    assert!(
        src.contains("![") && src.contains("](imgs/image-"),
        "文档应插入 imgs 下的图片链接：{src}"
    );
    assert!(src.contains("第一行原文"), "原有正文必须保留：{src}");
    let file_name = src
        .split("](")
        .nth(1)
        .and_then(|s| s.split(')').next())
        .expect("图片链接括号完整");
    let saved = root.join(file_name);
    assert!(
        saved.is_file(),
        "PNG 文件应真实写入磁盘：{}",
        saved.display()
    );
    let decoded = image::open(&saved).expect("保存的 PNG 可被解码");
    assert_eq!(decoded.width(), 80);
    assert_eq!(decoded.height(), 40);

    let _ = std::fs::remove_dir_all(&root);
}

/// 剪贴板文本解析图片文件路径：支持引号、`file://` 前缀与中文百分号转义；拒绝非图片与多行文本。
#[test]
fn clipboard_image_path_parsing_handles_url_encoding() {
    let dir = std::env::temp_dir().join(format!("markd clip url {}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let png = dir.join("截图 1.png");
    std::fs::write(&png, b"fake").unwrap();
    let url_path = png.to_string_lossy().replace(' ', "%20");
    assert_eq!(
        crate::app::dialogs::image_insert::debug_image_path_from_clipboard_text(&format!(
            "\"file://{url_path}\""
        )),
        Some(png.clone())
    );
    assert!(
        crate::app::dialogs::image_insert::debug_image_path_from_clipboard_text("普通文字")
            .is_none()
    );
    assert!(
        crate::app::dialogs::image_insert::debug_image_path_from_clipboard_text(&format!(
            "/tmp/a.png\n/tmp/b.png"
        ))
        .is_none()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 写入一张真实可解码的 PNG 到临时目录，供弹窗本地预览使用。
fn write_real_png(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "markd-imgdlg-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let doc = dir.join("note.md");
    std::fs::write(&doc, "").unwrap();
    let png_path = dir.join("local.png");
    let img = image::RgbaImage::from_pixel(12, 10, image::Rgba([80, 140, 220, 255]));
    img.save(&png_path).unwrap();
    (doc, png_path)
}

/// 工具条插入图片弹窗走真实全窗口帧点击：打开弹窗、选中本地图片，再点底栏「插入图片」。
fn run_image_dialog_insert(app: &mut MarkdApp, png: &std::path::Path, tab: ImageDialogTab) {
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    app.image_dialog.open = true;
    app.image_dialog.tab = tab;
    app.image_dialog.local_path = Some(png.to_path_buf());
    app.image_dialog.local_name = "local.png".to_string();
    app.image_dialog.local_size = png.metadata().map(|m| m.len()).unwrap_or(0);
    for _ in 0..40 {
        run_real_frame_stable_ext(&ctx, app, &mut frame, vec![]);
    }
    let (shapes, _) = run_real_frame_stable_ext(&ctx, app, &mut frame, vec![]);
    let tab_y = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "本地图片" => {
                Some((t.pos + t.galley.rect.center().to_vec2()).y)
            }
            _ => None,
        })
        .unwrap_or(0.0);
    let btn = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "插入图片" => {
                let p = t.pos + t.galley.rect.center().to_vec2();
                (p.y > tab_y + 100.0).then_some(p)
            }
            _ => None,
        })
        .next()
        .expect("底栏应出现「插入图片」主按钮");
    for ev in [
        vec![egui::Event::PointerMoved(btn)],
        vec![pointer_button(btn, true)],
        vec![pointer_button(btn, false)],
    ] {
        run_real_frame_stable_ext(&ctx, app, &mut frame, ev);
    }
    for _ in 0..3 {
        run_real_frame_stable_ext(&ctx, app, &mut frame, vec![]);
    }
}

/// 「本地图片」页签：即使全局图片模式设为云端/两者共存，点插入也只写本地路径、绝不上传。
#[test]
fn image_dialog_local_tab_always_writes_local_link() {
    let (doc_path, png) = write_real_png("local-only");
    let mut app = test_app();
    app.new_document();
    app.home = false;
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Cloud;
    app.config.image_host = crate::image_host::ImageHostKind::Gitee;
    app.config.image_host_owner = "me".to_string();
    app.config.image_host_repo = "pics".to_string();
    app.config.image_host_token = "dummy-token".to_string();
    app.doc = Document::new("", Some(doc_path.clone()));

    run_image_dialog_insert(&mut app, &png, ImageDialogTab::Local);

    assert!(!app.image_dialog.open, "本地图片插入后弹窗应关闭");
    let src = app.doc.source();
    assert!(
        src.contains("imgs/local.png"),
        "应写资源目录里的本地路径：{src}"
    );
    assert!(
        !src.contains("https://"),
        "本地页签绝不能插入网络链接：{src}"
    );
    assert!(app.image_uploads.is_empty(), "本地页签绝不能启动上传线程");
    let _ = std::fs::remove_dir_all(doc_path.parent().unwrap());
}

/// 「上传图床」页签在未开启图床时：点了插入不往文档塞本地图、不关弹窗，只提示去配置图床。
#[test]
fn image_dialog_host_tab_requires_configured_image_host() {
    let (doc_path, png) = write_real_png("host-disabled");
    let mut app = test_app();
    app.new_document();
    app.home = false;
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Both;
    app.config.image_host = crate::image_host::ImageHostKind::Disabled;
    app.doc = Document::new("", Some(doc_path.clone()));

    run_image_dialog_insert(&mut app, &png, ImageDialogTab::Host);

    assert!(
        app.image_dialog.open,
        "未配置图床时弹窗保持打开方便继续操作"
    );
    assert!(
        app.doc.source().is_empty(),
        "未配置图床时不应往文档插入占位链接：{}",
        app.doc.source()
    );
    assert!(app.image_uploads.is_empty(), "未配置图床时不应启动上传线程");
    assert!(
        app.status.contains("图床"),
        "状态栏应给出图床配置提示：{}",
        app.status
    );
    let _ = std::fs::remove_dir_all(doc_path.parent().unwrap());
}


/// 主编辑器直接 Ctrl/Cmd+V 粘贴系统剪贴板图片：
/// - 不依赖 `Event::PasteImage`，剪贴板图片可被主动读出；
/// - 立刻写入引用 `images/image-*.png`，随后后台线程自动创建 `images/` 并写出 PNG；
/// - 渲染层能从 images 目录加载这份副本；剪贴板文本粘贴事件不会漏进正文。
#[test]
fn direct_ctrl_v_image_pastes_to_images_folder_async() {
    use crate::app::dialogs::image_insert::set_test_clipboard_image;

    struct ResetClip;
    impl Drop for ResetClip {
        fn drop(&mut self) {
            set_test_clipboard_image(None);
        }
    }
    let _guard = ResetClip;

    let root = std::env::temp_dir().join(format!(
        "markd-direct-paste-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let doc_path = root.join("note.md");
    std::fs::write(&doc_path, "开头").unwrap();

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.doc = Document::new("开头", Some(doc_path.clone()));
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);

    // 1) 只有 Cmd/Ctrl+V 按键事件（没有 Event::PasteImage）：也应读出剪贴板图片。
    set_test_clipboard_image(Some(egui::ColorImage::new(
        [20, 10],
        vec![egui::Color32::from_rgb(220, 40, 40); 20 * 10],
    )));
    let cmd_v = egui::Event::Key {
        key: egui::Key::V,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![cmd_v]);

    let src = app.doc.source();
    assert!(
        src.contains("](images/image-") && src.contains(".png)"),
        "文档应立刻写入 images/ 引用：{src}"
    );
    let rel = src
        .split("](")
        .nth(1)
        .and_then(|s| s.split(')').next())
        .expect("应有图片链接")
        .to_string();
    let saved = root.join(&rel);
    for _ in 0..200 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if saved.is_file() && app.clipboard_image_saves.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(root.join("images").is_dir(), "后台应自动创建 images 目录");
    assert!(saved.is_file(), "后台应把 PNG 副本写入 images/：{}", saved.display());
    assert!(app.clipboard_image_saves.is_empty(), "后台保存任务应已回收");
    let decoded = image::open(&saved).expect("images 目录里的副本应可解码");
    assert_eq!((decoded.width(), decoded.height()), (20, 10));
    // 渲染层从 images 目录里这份副本加载纹理（显示的就是 images 里的内容）。
    assert!(
        app.images.texture(&ctx, &saved).is_some(),
        "渲染缓存应能加载 images 目录中的图片副本"
    );

    // 2) winit 只发文本 Event::Paste（剪贴板带文本 + 图片）：吞掉文本，改成插图片。
    set_test_clipboard_image(Some(egui::ColorImage::new(
        [30, 15],
        vec![egui::Color32::from_rgb(40, 160, 220); 30 * 15],
    )));
    let before = app.doc.source();
    run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![egui::Event::Paste("不应该进入正文的剪贴板文字".to_string())],
    );
    let after = app.doc.source();
    assert!(!after.contains("不应该进入正文的剪贴板文字"), "{after}");
    assert_ne!(before, after, "应插入新的图片块");
    assert_eq!(after.matches("](images/image-").count(), 2, "{after}");

    // 等第二张图后台写完并回收任务。
    for _ in 0..200 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        if app.clipboard_image_saves.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.clipboard_image_saves.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
