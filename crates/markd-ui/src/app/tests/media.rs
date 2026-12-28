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
        super::files::ImageUploadSource::Embedded { .. } => {
            panic!("本地相对路径不该当成内联图片")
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
        super::files::ImageUploadSource::Embedded { .. } => {
            panic!("http 地址不该识别成内联图片")
        }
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
        detail: None,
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
        assert!(
            texts.iter().any(|t| t == label),
            "缺少菜单项 {label}：{texts:?}"
        );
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
    let _ = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![Event::PointerMoved(convert)],
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let html_item =
        label_pos(&shapes, "HTML 图片").expect("悬停转换语法应弹出 Markdown/HTML 子菜单");
    click(&mut app, &mut frame, html_item);
    assert!(
        app.doc
            .source()
            .contains("<img src=\"imgs/a.png\" alt=\"a\" width=\"100\" />"),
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
        detail: None,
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
        detail: None,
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

/// 插入文件弹窗：主题化卡片应渲染出标题/副标题、地址与显示名输入框、
/// 内嵌「选择文件」按钮、状态提示与底部按钮；提交失败时行内错误条可见。
#[test]
fn attachment_dialog_renders_themed_card_and_inline_error() {
    fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect()
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.open_attachment_dialog();
    let mut frame = eframe::Frame::_new_kittest();
    let mut all = Vec::new();
    for _ in 0..3 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        all = texts(&shapes);
    }
    for want in [
        "PDF · Office · 电子书 · 压缩包",
        "文件链接或本地路径",
        "选择文件",
        "显示名（可选）",
        "支持 PDF、Word、Excel、PPT、电子书、压缩包等常见文件",
        "本地文件只写引用，不复制进文档目录；移动文档时请一并带走文件。",
        "取消",
        "插入文件",
    ] {
        assert!(
            all.iter().any(|t| t == want),
            "文件弹窗应显示「{want}」，实际文本：{all:?}"
        );
    }

    // 无扩展名的地址：提交失败后行内错误条出现，弹窗保持打开。
    app.attachment_dialog.url = "https://example.com/download".to_string();
    app.confirm_attachment_dialog();
    assert!(app.attachment_dialog.open);
    assert!(app.attachment_dialog.error.is_some());
    for _ in 0..2 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        all = texts(&shapes);
    }
    assert!(
        all.iter().any(|t| t == "认不出文件类型，请确认地址带 .pdf / .docx 等扩展名"),
        "弹窗内应完整显示错误提示：{all:?}"
    );

    // 填一个有效本地路径：显示名推断、附件类型与扩展名徽标自动出现；手填显示名后立刻更新。
    app.attachment_dialog.url = "/tmp/季度 报告 (最终).xlsx".to_string();
    app.attachment_dialog.error = None;
    for _ in 0..2 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        all = texts(&shapes);
    }
    for want in ["已识别 · 电子表格", "季度 报告 (最终).xlsx", "XLSX"] {
        assert!(
            all.iter().any(|t| t == want),
            "有效附件应显示「{want}」，实际文本：{all:?}"
        );
    }
    app.attachment_dialog.name = "季度报告".to_string();
    for _ in 0..2 {
        let (shapes, _) = run_real_frame_ext(&ctx, &mut app, &mut frame, vec![]);
        all = texts(&shapes);
    }
    assert!(
        all.iter().any(|t| t == "季度报告"),
        "手填显示名应替换预览里的文件名：{all:?}"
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
    assert!(
        saved.is_file(),
        "后台应把 PNG 副本写入 images/：{}",
        saved.display()
    );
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

/// 关闭 eframe 的 clipboard_shortcuts 后，普通文本 ⌘V / Ctrl+V 仍由应用层补发
/// `Event::Paste(文本)`：剪贴板不是图片时必须原样粘进正文，不能被图片分支吞掉。
#[test]
fn raw_ctrl_v_pastes_clipboard_text_when_not_image() {
    use crate::app::dialogs::image_insert::{set_test_clipboard_image, set_test_clipboard_text};

    struct ResetClip;
    impl Drop for ResetClip {
        fn drop(&mut self) {
            set_test_clipboard_image(None);
            set_test_clipboard_text(None);
        }
    }
    let _guard = ResetClip;

    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("开头", None);
    app.editor.active = 0;
    app.editor.focus_req = Some(0);
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    set_test_clipboard_image(None);
    set_test_clipboard_text(Some("粘贴进来的文本".to_string()));
    let cmd_v = egui::Event::Key {
        key: egui::Key::V,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    run_real_frame_ext(&ctx, &mut app, &mut frame, vec![cmd_v]);
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }
    let src = app.doc.source();
    assert!(
        src.contains("粘贴进来的文本"),
        "原始 ⌘V 按键应被补发成文本粘贴：{src}"
    );
    assert!(
        !src.contains("images/image-"),
        "剪贴板不是图片时不应插入图片链接：{src}"
    );
}

#[test]
fn image_submenu_stays_open_while_moving_to_options_and_switching() {
    // 回归：图片右键菜单的「缩放图片 / 转换图片语法」子菜单，鼠标从箭头行斜着
    // 移向右侧选项时会经过行间缝隙和下方菜单行，之前会整块闪没，选项点不到。
    use egui::{Event, PointerButton};

    let root = std::env::temp_dir().join(format!(
        "markd-image-submenu-{}-{}",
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
    app.doc = Document::new("![a](imgs/a.png){width=200}", Some(doc_path));
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        fn walk(shape: &egui::Shape, label: &str, out: &mut Vec<egui::Pos2>) {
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
    let open_menu = |app: &mut MarkdApp, frame: &mut eframe::Frame| {
        app.image_ctx_menu = Some(ImageMenuTarget {
            block: 0,
            no: 0,
            url: "imgs/a.png".to_string(),
            pos: egui::pos2(120.0, 100.0),
        });
        let _ = run_real_frame_stable_ext(&ctx, app, frame, vec![]);
        let (shapes, _) = run_real_frame_stable_ext(&ctx, app, frame, vec![]);
        label_pos(&shapes, "缩放图片").expect("应打开图片右键菜单")
    };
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

    // 左键点「缩放图片」行后，一帧一帧把指针移向「50%」：中间穿过行间缝隙和
    // 「转换图片语法」行，缩放子菜单必须全程可见、可点。
    let scale = open_menu(&mut app, &mut frame);
    click(&mut app, &mut frame, scale);
    let (shapes, _) =
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![Event::PointerMoved(scale)]);
    let p50 = label_pos(&shapes, "50%").expect("悬停/点击缩放图片后子菜单应展开");
    let steps = 16;
    for k in 1..=steps {
        let t = k as f32 / steps as f32;
        let p = egui::pos2(
            scale.x + (p50.x - scale.x) * t,
            scale.y + (p50.y - scale.y) * t,
        );
        let (shapes, _) =
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![Event::PointerMoved(p)]);
        assert!(
            label_pos(&shapes, "50%").is_some(),
            "斜向移动到第 {k}/{steps} 步 {p:?} 时缩放子菜单不应消失"
        );
    }
    let (shapes, _) =
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![Event::PointerMoved(p50)]);
    let p = label_pos(&shapes, "50%").expect("到达 50% 仍应显示");
    click(&mut app, &mut frame, p);
    assert!(
        app.doc.source().contains("{width=100}"),
        "点击 50% 应写回 100px：{}",
        app.doc.source()
    );

    // 斜向移到最下面的「原始大小」：经过多行普通菜单项时子菜单也不能消失。
    let scale = open_menu(&mut app, &mut frame);
    let (shapes, _) =
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![Event::PointerMoved(scale)]);
    let original = label_pos(&shapes, "原始大小").expect("缩放子菜单应有原始大小");
    for k in 1..=steps {
        let t = k as f32 / steps as f32;
        let p = egui::pos2(
            scale.x + (original.x - scale.x) * t,
            scale.y + (original.y - scale.y) * t,
        );
        let (shapes, _) =
            run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![Event::PointerMoved(p)]);
        assert!(
            label_pos(&shapes, "原始大小").is_some(),
            "斜向移动到原始大小第 {k}/{steps} 步 {p:?} 时缩放子菜单不应消失"
        );
    }
    let (shapes, _) = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![Event::PointerMoved(original)],
    );
    let p = label_pos(&shapes, "原始大小").expect("到达原始大小仍应显示");
    click(&mut app, &mut frame, p);
    assert!(
        !app.doc.source().contains("{width="),
        "点击原始大小应去掉宽度：{}",
        app.doc.source()
    );

    // 已有缩放子菜单打开时，竖直移到另一条箭头行「转换图片语法」，停留一小会儿
    // 后应切换成语法子菜单（而不是永久卡住或闪没）。
    let scale = open_menu(&mut app, &mut frame);
    let (shapes, _) =
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![Event::PointerMoved(scale)]);
    assert!(label_pos(&shapes, "50%").is_some());
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let convert = label_pos(&shapes, "转换图片语法").expect("应有转换图片语法项");
    let mut switched = false;
    for _ in 0..24 {
        let (shapes, _) = run_real_frame_stable_ext(
            &ctx,
            &mut app,
            &mut frame,
            vec![Event::PointerMoved(convert)],
        );
        if label_pos(&shapes, "HTML 图片").is_some() {
            switched = true;
            break;
        }
    }
    assert!(switched, "停留在转换图片语法行后应切换到语法子菜单");
    let (shapes, _) = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![Event::PointerMoved(convert)],
    );
    let html = label_pos(&shapes, "HTML 图片").unwrap();
    click(&mut app, &mut frame, html);
    assert!(
        app.doc
            .source()
            .contains("<img src=\"imgs/a.png\" alt=\"a\" />"),
        "应转换为 HTML 图片语法：{}",
        app.doc.source()
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// 造一张高熵大 PNG（压缩前 >64 KB），供压缩 / 瘦身测试用。
fn write_big_png_for_test(path: &std::path::Path) {
    let mut rgba = image::RgbaImage::new(240, 180);
    let mut seed: u32 = 0x9E37_79B9;
    for (x, y, p) in rgba.enumerate_pixels_mut() {
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed & 0xFF) as u8
        };
        *p = image::Rgba([
            next().wrapping_add((x & 0xFF) as u8),
            next().wrapping_add((y & 0xFF) as u8),
            next(),
            255,
        ]);
    }
    // 故意用默认（较快、压缩率一般）的编码器写源图：后台最佳压缩才看得出体积收益。
    use image::ImageEncoder as _;
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )
        .expect("测试 PNG 编码");
    assert!(bytes.len() as u64 >= crate::optimize::MIN_SLIM_BYTES);
    std::fs::write(path, bytes).unwrap();
}

/// 插入本地图片后，后台线程无损重压资源目录里的副本，用户原图保持原样；
/// 完成后纹理缓存失效并给出压缩摘要。
#[test]
fn local_image_insert_optimizes_copied_file_in_background_and_keeps_source() {
    let root = std::env::temp_dir().join(format!(
        "markd-local-optimize-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let doc_path = root.join("note.md");
    let src = root.join("shot.png");
    std::fs::write(&doc_path, "").unwrap();
    write_big_png_for_test(&src);
    let original = std::fs::read(&src).unwrap();

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.config.image_compress_on_insert = true;
    app.doc = Document::new("", Some(doc_path.clone()));
    app.insert_image_path_with_mode(&src, &ctx, crate::workspace::ImageInsertMode::Local);
    assert!(app.doc.source().contains("imgs/shot.png"));
    assert_eq!(
        app.local_image_optimizes.len(),
        1,
        "复制副本后应起后台压缩任务"
    );

    for _ in 0..800 {
        app.poll_local_image_optimizes(&ctx);
        if app.local_image_optimizes.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.local_image_optimizes.is_empty(), "后台任务应已回收");

    let copied = root.join("imgs/shot.png");
    let copied_bytes = std::fs::read(&copied).expect("副本应存在");
    assert!(
        copied_bytes.len() < original.len(),
        "副本应被无损压小：{} vs {}",
        copied_bytes.len(),
        original.len()
    );
    assert_eq!(
        image::guess_format(&copied_bytes).unwrap(),
        image::ImageFormat::Png,
        "本地插入保持原格式，不偷偷改扩展名"
    );
    let decoded = image::load_from_memory(&copied_bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (240, 180));
    assert_eq!(std::fs::read(&src).unwrap(), original, "用户原图绝不能改");
    assert!(
        app.status.contains("后台已无损压缩图片副本"),
        "状态栏应说明后台压缩结果：{}",
        app.status
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// 一键图片瘦身：后台并行把文档里的大 PNG 转成 WebP，并把 Markdown 链接同步换成 .webp。
#[test]
fn slim_local_images_converts_large_pngs_to_webp_and_updates_links() {
    let root = std::env::temp_dir().join(format!(
        "markd-slim-app-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let imgs = root.join("images");
    std::fs::create_dir_all(&imgs).unwrap();
    let doc_path = root.join("note.md");
    std::fs::write(&doc_path, "").unwrap();
    let a = imgs.join("a.png");
    let b = imgs.join("b.png");
    write_big_png_for_test(&a);
    write_big_png_for_test(&b);
    let before = std::fs::metadata(&a).unwrap().len();

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.config.image_webp_quality = 85;
    app.doc = Document::new(
        "![a](images/a.png)\n\n![b](images/b.png)",
        Some(doc_path.clone()),
    );
    app.slim_local_images(&ctx);
    assert_eq!(app.image_slim_jobs.len(), 1, "应启动一批后台瘦身任务");
    assert!(
        app.status.contains("正在后台并行瘦身 2 张本地图片"),
        "{}",
        app.status
    );

    for _ in 0..1200 {
        app.poll_image_slim_jobs(&ctx);
        if app.image_slim_jobs.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.image_slim_jobs.is_empty(), "瘦身任务应已回收");
    let src = app.doc.source();
    assert!(src.contains("images/a.webp"), "{src}");
    assert!(src.contains("images/b.webp"), "{src}");
    assert!(!src.contains("images/a.png"), "{src}");
    assert!(!src.contains("images/b.png"), "{src}");
    for name in ["a.webp", "b.webp"] {
        let p = imgs.join(name);
        let bytes = std::fs::read(&p).unwrap_or_else(|_| panic!("缺少 {}", p.display()));
        assert_eq!(
            image::guess_format(&bytes).unwrap(),
            image::ImageFormat::WebP
        );
        assert!(bytes.len() < before as usize, "WebP 应比原 PNG 小");
    }
    assert!(a.is_file() && b.is_file(), "原图保留，不擅自删除");
    assert!(
        app.status.contains("图片瘦身完成") && app.status.contains("2 张转为 WebP"),
        "状态栏应汇总瘦身结果：{}",
        app.status
    );
    assert!(app.status.contains("共节省"), "{}", app.status);
    let _ = std::fs::remove_dir_all(&root);
}

/// 一键瘦身遇到没有大图的文档：不起后台任务，只明确提示。
#[test]
fn slim_local_images_without_large_images_only_notifies() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("![a](images/missing.png)", None);
    app.slim_local_images(&ctx);
    assert!(app.image_slim_jobs.is_empty());
    assert!(app.status.contains("没有需要瘦身的大图"), "{}", app.status);
    assert!(Command::all().contains(&Command::SlimImages));
}

/// 工具页「图片瘦身」盒子：点击后派发 Command::SlimImages（无大图时给出提示）。
#[test]
fn toolbar_tools_tab_image_slim_dispatches() {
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

    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.toolbar_tab = ToolbarTab::Tools;
    app.doc = Document::new("![a](images/missing.png)", None);
    let mut frame = eframe::Frame::_new_kittest();

    let shapes = run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, vec![], WIDTH).0;
    let p = label_pos(&shapes, "图片瘦身").expect("工具页应有「图片瘦身」盒子");
    for ev in [
        vec![egui::Event::PointerMoved(p)],
        vec![pointer_button(p, true)],
        vec![pointer_button(p, false)],
    ] {
        run_real_frame_stable_ext_with_width(&ctx, &mut app, &mut frame, ev, WIDTH);
    }
    assert!(
        app.status.contains("没有需要瘦身的大图"),
        "点「图片瘦身」应派发一键瘦身，实际状态：{}",
        app.status
    );
}

/// 对齐 / 图注源码工具：普通图片自动包成 `<figure>`，已有 figure 时保留其它属性；
/// 移除图注且居中时还原成普通 HTML 图片。
#[test]
fn image_align_and_caption_source_helpers_wrap_figure() {
    use crate::ast::Align;
    let doc = Document::new("![架构图](imgs/a.png){width=260}", None);
    let left = set_image_align_source(&doc, 0, 0, Align::Left).expect("独立图片应可设置对齐");
    assert!(
        left.contains("<figure style=\"text-align: left\">"),
        "{left}"
    );
    assert!(
        left.contains("<img src=\"imgs/a.png\" alt=\"架构图\" width=\"260\" />"),
        "{left}"
    );
    let doc = Document::new(&left, None);
    assert!(
        matches!(
            &doc.blocks[0],
            crate::ast::Block::Div { tag, .. } if crate::ast::is_figure_tag(tag)
        ),
        "figure 应解析成图片容器块：{:?}",
        doc.blocks[0]
    );
    let with_cap = set_image_caption_source(&doc, 0, 0, "图 1：系统架构").unwrap();
    assert!(
        with_cap.contains("<figcaption>图 1：系统架构</figcaption>"),
        "{with_cap}"
    );
    let doc = Document::new(&with_cap, None);
    let right = set_image_align_source(&doc, 0, 0, Align::Right).unwrap();
    assert!(right.contains("text-align: right"), "{right}");
    assert!(
        right.contains("<figcaption>图 1：系统架构</figcaption>"),
        "{right}"
    );
    assert!(right.contains("width=\"260\""), "{right}");
    let doc = Document::new(&right, None);
    // 靠右时移除图注：保留 figure 容器表达对齐。
    let still_right = set_image_caption_source(&doc, 0, 0, "").unwrap();
    assert!(still_right.contains("text-align: right"), "{still_right}");
    assert!(!still_right.contains("figcaption"), "{still_right}");
    // 居中后移除图注：还原为普通 HTML 图片。
    let doc = Document::new(&still_right, None);
    let centered = set_image_align_source(&doc, 0, 0, Align::Center).unwrap();
    let doc = Document::new(&centered, None);
    let plain = set_image_caption_source(&doc, 0, 0, "").unwrap();
    assert_eq!(
        plain,
        "<img src=\"imgs/a.png\" alt=\"架构图\" width=\"260\" />"
    );
    // 缩放 figure 内的图片：保留对齐与图注。
    let doc = Document::new(&with_cap, None);
    let resized = resize_image_source(&doc, 0, 0, 420).unwrap();
    assert!(resized.contains("width=\"420\""), "{resized}");
    assert!(
        resized.contains("<figcaption>图 1：系统架构</figcaption>"),
        "{resized}"
    );
    // 混排正文里的图片不强行包裹。
    let mixed = Document::new("正文 ![a](a.png)", None);
    assert!(set_image_align_source(&mixed, 0, 0, Align::Left).is_none());
    assert!(set_image_caption_source(&mixed, 0, 0, "图注").is_none());
}

/// 图片右键菜单：对齐子菜单把普通图片包成 figure；图注弹窗写入 `<figcaption>`；
/// 已有图注时菜单提供「编辑图注… / 移除图注」，移除后保留对齐容器。
#[test]
fn image_menu_align_and_caption_wrap_figure_end_to_end() {
    use egui::{Event, PointerButton};
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new("![架构图](imgs/a.png){width=200}", None);
    for _ in 0..2 {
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

    // 对齐：悬停「图片对齐」-> 子菜单 -> 点「靠右」。
    let shapes = open_menu(&mut app, &mut frame);
    let align_row = label_pos(&shapes, "图片对齐").expect("应有图片对齐项");
    let _ = run_real_frame_stable_ext(
        &ctx,
        &mut app,
        &mut frame,
        vec![Event::PointerMoved(align_row)],
    );
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let right_item = label_pos(&shapes, "靠右").expect("悬停图片对齐应弹出对齐子菜单");
    click(&mut app, &mut frame, right_item);
    assert!(
        app.doc.source().contains("text-align: right"),
        "{}",
        app.doc.source()
    );
    assert!(
        app.doc.source().contains("width=\"200\""),
        "{}",
        app.doc.source()
    );

    // 图注：重新打开 figure 的菜单（验证 figure 能被解析回菜单），点「添加图注…」。
    let shapes = open_menu(&mut app, &mut frame);
    let cap_row = label_pos(&shapes, "添加图注…").expect("figure 菜单应有添加图注");
    click(&mut app, &mut frame, cap_row);
    assert!(app.image_caption_dialog.is_some(), "应打开图注编辑弹窗");
    app.image_caption_dialog.as_mut().unwrap().text = "图 1：系统架构".to_string();
    let _ = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let ok = label_pos(&shapes, "确定").expect("图注弹窗应有确定按钮");
    click(&mut app, &mut frame, ok);
    assert!(
        app.doc
            .source()
            .contains("<figcaption>图 1：系统架构</figcaption>"),
        "{}",
        app.doc.source()
    );
    assert!(
        app.doc.source().contains("text-align: right"),
        "{}",
        app.doc.source()
    );

    // 已有图注：菜单应变成「编辑图注…」并出现「移除图注」。
    let shapes = open_menu(&mut app, &mut frame);
    assert!(label_pos(&shapes, "编辑图注…").is_some(), "应显示编辑图注");
    let remove = label_pos(&shapes, "移除图注").expect("应显示移除图注");
    click(&mut app, &mut frame, remove);
    assert!(
        !app.doc.source().contains("figcaption"),
        "{}",
        app.doc.source()
    );
    assert!(
        app.doc.source().contains("text-align: right"),
        "移除图注应保留对齐容器：{}",
        app.doc.source()
    );
}

fn wait_inline_jobs(app: &mut MarkdApp, ctx: &egui::Context) {
    for _ in 0..2000 {
        app.poll_image_inline_jobs(ctx);
        if app.image_inline_jobs.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(
        app.image_inline_jobs.is_empty(),
        "内联任务应在限定时间内完成"
    );
}

/// 单图右键「Base64 内联」：本地图变成 data URI 写进源码，再点一次还原成本地文件。
#[test]
fn toggle_image_inline_roundtrips_local_image() {
    let ctx = egui::Context::default();
    let dir = std::env::temp_dir().join(format!("markd-inline-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("imgs")).unwrap();
    let img = dir.join("imgs/pic.png");
    let bytes = {
        let p = dir.join("seed.png");
        image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 200, 30, 255]))
            .save(&p)
            .unwrap();
        std::fs::read(&p).unwrap()
    };
    std::fs::write(&img, &bytes).unwrap();
    let doc_path = dir.join("note.md");
    std::fs::write(&doc_path, "![p](imgs/pic.png)").unwrap();

    let mut app = test_app();
    app.home = false;
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.doc = Document::new("![p](imgs/pic.png)", Some(doc_path.clone()));

    app.toggle_image_inline("imgs/pic.png", &ctx);
    wait_inline_jobs(&mut app, &ctx);
    let src = app.doc.source();
    assert!(src.starts_with("![p](data:image/png;base64,"), "{src}");
    let data_url = src
        .strip_prefix("![p](")
        .and_then(|s| s.strip_suffix(")"))
        .unwrap()
        .to_string();
    let decoded = crate::data_uri::decode_data_uri(&data_url).expect("应生成合法 data URI");
    assert_eq!(decoded.mime, "image/png");
    assert_eq!(decoded.bytes, bytes, "内联必须保留原始图片字节");

    app.toggle_image_inline(&data_url, &ctx);
    wait_inline_jobs(&mut app, &ctx);
    let src = app.doc.source();
    assert!(!src.contains("data:image"), "{src}");
    assert!(src.contains("imgs/inline-"), "{src}");
    let url = document_image_urls(&app.doc)[0].clone();
    let restored = dir.join(&url);
    assert!(
        restored.is_file(),
        "还原后的本地文件应存在：{}",
        restored.display()
    );
    assert_eq!(std::fs::read(&restored).unwrap(), bytes);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 整篇一键切换：普通图片 + `<figure>` 图注图片一起转 Base64，再点一次全部还原本地。
#[test]
fn toggle_all_images_inline_covers_figure_and_restores() {
    let ctx = egui::Context::default();
    let dir = std::env::temp_dir().join(format!("markd-inline-all-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("imgs")).unwrap();
    for (name, color) in [
        ("a.png", image::Rgba([200, 100, 50, 255])),
        ("b.png", image::Rgba([30, 120, 220, 255])),
    ] {
        image::RgbaImage::from_pixel(4, 4, color)
            .save(dir.join("imgs").join(name))
            .unwrap();
    }
    let doc_path = dir.join("note.md");
    let src = "![a](imgs/a.png)\n\n<figure style=\"text-align: center\">\n<img src=\"imgs/b.png\" alt=\"b\" />\n</figure>";
    std::fs::write(&doc_path, src).unwrap();
    let mut app = test_app();
    app.home = false;
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.doc = Document::new(src, Some(doc_path.clone()));

    app.toggle_all_images_inline(&ctx);
    wait_inline_jobs(&mut app, &ctx);
    let inline_src = app.doc.source();
    assert_eq!(
        inline_src.matches("data:image/png;base64,").count(),
        2,
        "普通图与 figure 图都应转成 Base64：{inline_src}"
    );
    assert!(
        inline_src.contains("<figure style=\"text-align: center\">"),
        "figure 外框应保留"
    );
    assert_eq!(document_image_urls(&app.doc).len(), 2);

    app.toggle_all_images_inline(&ctx);
    wait_inline_jobs(&mut app, &ctx);
    let restored = app.doc.source();
    assert!(!restored.contains("data:image"), "{restored}");
    assert_eq!(restored.matches("imgs/inline-").count(), 2, "{restored}");
    assert!(
        restored.contains("<figure style=\"text-align: center\">"),
        "{restored}"
    );
    for url in document_image_urls(&app.doc) {
        assert!(dir.join(&url).is_file(), "还原文件应存在：{url}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 拖入多张图片：按拖入顺序生成 Markdown（每张一个独立块）并复制到资源目录。
#[test]
fn insert_dropped_images_keeps_order_and_inserts_all() {
    let ctx = egui::Context::default();
    let dir = std::env::temp_dir().join(format!("markd-drop-many-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let doc_path = dir.join("note.md");
    std::fs::write(&doc_path, "").unwrap();
    let mut paths = Vec::new();
    for (i, name) in ["c.png", "a.png", "b.png"].iter().enumerate() {
        let p = dir.join(name);
        image::RgbaImage::from_pixel(2 + i as u32, 2, image::Rgba([i as u8 * 60, 120, 220, 255]))
            .save(&p)
            .unwrap();
        paths.push(p);
    }
    let mut app = test_app();
    app.home = false;
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.config.insert_image_to_assets = true;
    app.config.image_compress_on_insert = false;
    app.config.image_relative = true;
    app.doc = Document::new("", Some(doc_path.clone()));

    app.insert_dropped_images(paths, &ctx);
    let src = app.doc.source();
    let pc = src
        .find("c.png")
        .unwrap_or_else(|| panic!("缺 c.png：{src}"));
    let pa = src
        .find("a.png")
        .unwrap_or_else(|| panic!("缺 a.png：{src}"));
    let pb = src
        .find("b.png")
        .unwrap_or_else(|| panic!("缺 b.png：{src}"));
    assert!(pc < pa && pa < pb, "必须严格按拖入顺序生成：{src}");
    assert_eq!(src.matches("![").count(), 3, "{src}");
    assert_eq!(document_image_urls(&app.doc).len(), 3);
    assert!(app.status.contains("3 张"), "{}", app.status);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 后台链接健康检查：404 标记为失效、发布给渲染层，并汇总提示；两个新命令已注册。
#[test]
fn image_link_health_check_marks_404_and_publishes() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            let _ = s.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    let url = format!("http://{addr}/missing.png");
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.home = false;
    app.doc = Document::new(&format!("![x]({url})"), None);
    assert!(Command::all().contains(&Command::CheckImageLinks));
    assert!(Command::all().contains(&Command::ToggleInlineImages));

    app.check_image_links_now(&ctx);
    assert_eq!(
        app.image_health.get(&url),
        Some(&crate::render::ImageLinkHealth::Checking)
    );
    for _ in 0..2000 {
        app.poll_image_health(&ctx);
        if app.image_health_checks.is_empty() && app.image_health_inflight.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(
        app.image_health.get(&url),
        Some(&crate::render::ImageLinkHealth::Failed(
            "HTTP 404".to_string()
        ))
    );
    assert!(app.status.contains("1 个失效"), "{}", app.status);
    app.publish_image_health(&ctx);
    assert_eq!(
        crate::render::image_link_health(&ctx, &url),
        Some(crate::render::ImageLinkHealth::Failed(
            "HTTP 404".to_string()
        ))
    );
}

/// 真实拖放事件（RawInput.dropped_files）：多张图片经 handle_dropped_files 按顺序落盘并插入。
#[test]
fn dropped_image_files_event_inserts_in_drag_order() {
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

    let dir = std::env::temp_dir().join(format!("markd-drop-event-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let doc_path = dir.join("note.md");
    std::fs::write(&doc_path, "").unwrap();
    let mut dropped = Vec::new();
    for (i, name) in ["second.png", "first.png"].iter().enumerate() {
        let p = dir.join(name);
        image::RgbaImage::from_pixel(
            3 + i as u32,
            3,
            image::Rgba([220, 40 + i as u8 * 80, 60, 255]),
        )
        .save(&p)
        .unwrap();
        dropped.push(p);
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.config.insert_image_to_assets = true;
    app.config.image_compress_on_insert = false;
    app.config.image_relative = true;
    app.doc = Document::new("", Some(doc_path));

    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 800.0),
        )),
        dropped_files: dropped
            .iter()
            .map(|p| Arc::new(TestDroppedFile(p.clone())) as _)
            .collect(),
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

    let src = app.doc.source();
    let p_second = src
        .find("second.png")
        .unwrap_or_else(|| panic!("缺 second.png：{src}"));
    let p_first = src
        .find("first.png")
        .unwrap_or_else(|| panic!("缺 first.png：{src}"));
    assert!(p_second < p_first, "应按拖入顺序生成：{src}");
    assert_eq!(src.matches("![").count(), 2, "{src}");
    assert!(app.status.contains("2 张"), "{}", app.status);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 图片右键菜单：本地图展示「转为 Base64 内联」且点击后可完成内联；失效外链在菜单顶部给出红色警示。
#[test]
fn image_menu_inline_toggle_row_works_and_shows_broken_warning() {
    use egui::{Event, PointerButton};
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let dir = std::env::temp_dir().join(format!("markd-menu-inline-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("imgs")).unwrap();
    image::RgbaImage::from_pixel(3, 3, image::Rgba([20, 120, 220, 255]))
        .save(dir.join("imgs/a.png"))
        .unwrap();
    let doc_path = dir.join("note.md");
    std::fs::write(&doc_path, "![a](imgs/a.png)").unwrap();

    let mut app = test_app();
    app.home = false;
    app.config.image_insert_mode = crate::workspace::ImageInsertMode::Local;
    app.doc = Document::new("![a](imgs/a.png)", Some(doc_path));
    for _ in 0..2 {
        run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    }

    fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Pos2)> {
        fn walk(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
            match shape {
                egui::Shape::Text(t) => out.push((
                    t.galley.text().to_string(),
                    t.pos + t.galley.rect.center().to_vec2(),
                )),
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
    let open_menu = |app: &mut MarkdApp, frame: &mut eframe::Frame, url: &str| {
        app.image_ctx_menu = Some(ImageMenuTarget {
            block: 0,
            no: 0,
            url: url.to_string(),
            pos: egui::pos2(120.0, 100.0),
        });
        let _ = run_real_frame_stable_ext(&ctx, app, frame, vec![]);
        let (shapes, _) = run_real_frame_stable_ext(&ctx, app, frame, vec![]);
        texts(&shapes)
    };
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

    let rows = open_menu(&mut app, &mut frame, "imgs/a.png");
    let inline_pos = rows
        .iter()
        .find(|(t, _)| t.contains("转为 Base64 内联"))
        .map(|(_, p)| *p)
        .unwrap_or_else(|| panic!("右键菜单应有 Base64 内联项：{rows:?}"));
    click(&mut app, &mut frame, inline_pos);
    wait_inline_jobs(&mut app, &ctx);
    assert!(
        app.doc.source().contains("data:image/png;base64,"),
        "{}",
        app.doc.source()
    );
    assert_eq!(document_image_urls(&app.doc).len(), 1);

    // 失效警示：远程图注入 Failed 状态后，菜单顶部必须显示红色警示条并给出「重新检测」入口。
    let remote_url = "http://127.0.0.1:9/missing.png";
    app.doc = Document::new(&format!("![a]({remote_url})"), None);
    app.image_health.insert(
        remote_url.to_string(),
        crate::render::ImageLinkHealth::Failed("HTTP 404".to_string()),
    );
    let rows = open_menu(&mut app, &mut frame, remote_url);
    assert!(
        rows.iter().any(|(t, _)| t.contains("图片链接已失效")),
        "失效外链的右键菜单应显示红色警示条：{rows:?}"
    );
    assert!(
        rows.iter().any(|(t, _)| t.contains("重新检测图片链接")),
        "失效外链的右键菜单应提供重新检测：{rows:?}"
    );
    assert!(
        rows.iter().any(|(t, _)| t.contains("转为 Base64 内联")),
        "远程图也应有 Base64 内联项：{rows:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// 上传失败提示：断网时给出可操作提示（不重复套「图片上传失败」前缀），且保留本地链接。
#[test]
fn offline_upload_failure_shows_actionable_hint_and_keeps_local_link() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    app.doc = Document::new("![a](imgs/a.png)", None);
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(ImageUpload {
        tab_uid: 0,
        old_url: "imgs/a.png".to_string(),
        name: "a.png".to_string(),
        detail: None,
        replace: true,
        result: Err(crate::image_host::offline_upload_message("")),
    })
    .unwrap();
    app.image_uploads.push(rx);

    app.poll_image_uploads(&ctx);

    assert!(app.status.starts_with("当前无网络连接"), "{}", app.status);
    assert!(app.status.contains("已保留本地图片"), "{}", app.status);
    assert!(app.status.contains("请检查网络"), "{}", app.status);
    assert!(
        !app.status.contains("图片上传失败：当前无网络"),
        "不应重复套前缀：{}",
        app.status
    );
    assert_eq!(app.doc.source(), "![a](imgs/a.png)");
}
