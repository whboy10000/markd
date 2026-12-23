use super::*;

/// 内嵌 HTML 在编辑态必须露出原始源码：div 与含 span 的段落都走 `EditKind::Source`，
/// 缓冲就是带标签的整段文字，用户能直接改 style 属性；写回也原样，不会被降级成纯文本。
#[test]
fn html_blocks_edit_as_verbatim_source() {
    for src in [
        "<div style=\"background:#eee; padding:10px;\">灰色背景提示框</div>",
        "<div style=\"background:#eee;\"><span style=\"color:red\">红</span></div>",
        "前<span style=\"color:red; font-size:18px\">红色大号</span>后",
    ] {
        let doc = Document::new(src, None);
        let b = doc.blocks.first().expect("首块");
        assert!(
            block_buffer(b).contains("<span") || block_buffer(b).contains("<div"),
            "编辑态缓冲要露出标签，实际 {:?}",
            block_buffer(b)
        );
        assert_eq!(block_buffer(b), src, "缓冲应等于原始源码");
        assert_eq!(
            rebuild_source(b, &block_buffer(b)),
            src,
            "不改一字时写回应恒等"
        );
    }
}

/// 编辑态把 `#eee` 改成 `#ffe`：写回后的源码仍是合法 div，重新解析还是 div 块，
/// 不会掉成普通段落（那样框和背景色就没了）。
#[test]
fn html_div_survives_editing_roundtrip() {
    let src = "<div style=\"background:#eee;\">提示框</div>";
    let doc = Document::new(src, None);
    let b = &doc.blocks[0];
    let edited = block_buffer(b).replace("#eee", "#ffe");
    assert_ne!(edited, block_buffer(b), "用例要有真实改动");
    let rebuilt = rebuild_source(b, &edited);
    assert_eq!(rebuilt, "<div style=\"background:#ffe;\">提示框</div>");

    let again = Document::new(&rebuilt, None);
    match &again.blocks[0] {
        Block::Div { tag, content, .. } => {
            assert!(tag.contains("#ffe"), "标签要带着改过的样式: {tag}");
            assert_eq!(content.len(), 1, "正文仍是行内节点");
        }
        other => panic!("改完底色应仍是 div 块，实际 {other:?}"),
    }
    assert_eq!(block_buffer(&again.blocks[0]), rebuilt);
}

/// 跨行 div 要用多行编辑框：`is_multiline` 漏掉 Div 时，编辑器给的是单行框，
/// 块内的回车会把 div 劈成两段（源码里的 `</div>` 掉到下一个块）。
#[test]
fn multiline_div_uses_multiline_editor() {
    let src = "<div style=\"background:#eee;\">\n第一行\n第二行\n</div>";
    let doc = Document::new(src, None);
    let b = &doc.blocks[0];
    assert!(matches!(b, Block::Div { .. }), "{b:?}");
    assert!(b.source().contains('\n'), "div 源码本身是多行");
    assert!(b.is_multiline(), "跨行 div 必须走多行编辑框");
}

/// div 块也接受行内片段：`accepts_inline_tag` 漏掉 Div 时，点进提示框再插 span
/// 会直接返回 false，用户看到的现象是「按钮没反应」。
#[test]
fn span_inserts_into_div_block_at_caret() {
    let src = "<div style=\"background:#eee;\">提示框</div>";
    let mut doc = Document::new(src, None);
    // 编辑态缓冲就是整行源码，光标坐标也按源码算（含标签本身），这里落在「提」之后。
    let at = "<div style=\"background:#eee;\">提".chars().count();
    let mut state = EditorState {
        active: 0,
        last_cursor: at,
        ..Default::default()
    };
    assert_eq!(block_buffer(&doc.blocks[0]), src, "div 的编辑缓冲应是源码");
    let tag = "<span style=\"color:red\">红</span>";
    assert!(
        insert_inline_tag(&mut doc, &mut state, tag),
        "div 块应接受行内片段"
    );
    assert_eq!(
        doc.blocks[0].source(),
        "<div style=\"background:#eee;\">提<span style=\"color:red\">红</span>示框</div>",
        "标签要落在光标处"
    );
    assert_eq!(
        state.caret_req,
        Some((0, at + tag.chars().count())),
        "光标应落到片段之后"
    );
}

/// 表格格子：请求必须带上标签原文（只记坐标的话，视图帧只会插 `<br>`），
/// 并在同一帧写进草稿与源码，否则下一次按键会用旧草稿把片段盖掉。
#[test]
fn table_inline_request_carries_the_tag() {
    let theme = Theme::get(crate::theme::ThemeKind::Light);
    let ctx = egui::Context::default();
    let mut images = ImageCache::new();
    let mut actions: Vec<crate::render::Action> = Vec::new();
    let mut frame = |doc: &mut Document, state: &mut EditorState| {
        frame_warm(
            &ctx,
            800.0,
            600.0,
            doc,
            state,
            &theme,
            &mut images,
            &[],
            &mut actions,
        );
    };
    let mut doc = Document::new("| A | B |\n| --- | --- |\n| 甲乙 | 丙 |", None);
    let mut state = EditorState::default();
    // 先跑两帧建立表格草稿，单元格的编辑目标才是草稿而不是源码
    frame(&mut doc, &mut state);
    frame(&mut doc, &mut state);
    state.table_cell = Some((0, 1, 0, 1));
    let tag = "<span style=\"color:red\">红</span>";
    assert!(
        insert_inline_tag(&mut doc, &mut state, tag),
        "表格应接受片段请求"
    );
    assert_eq!(
        state.table_inline_req,
        Some(((0, 1, 0, 1), tag.to_string())),
        "请求要带标签原文与落点（只记坐标的话帧内只会插 <br>）"
    );
    frame(&mut doc, &mut state);
    assert_eq!(
        state.table_inline_req, None,
        "请求必须一帧内用完，否则会重复插入"
    );
    assert!(
        doc.source().contains(&format!("甲{tag}乙")),
        "标签要写进那一格的源码：{:?}",
        doc.source()
    );
    assert_eq!(
        state.table_draft.as_ref().expect("草稿还在").1[1][0],
        format!("甲{tag}乙"),
        "草稿与源码要同步"
    );
}

/// 换颜色：给已着色的文字应用另一种颜色，应替换旧 span 而不是层层嵌套。
/// 用户报告的 bug 就是嵌套 `<span 紫><span 黄>文字</span></span>`，
/// 随后想删内层 `</span></span>` 却发现选区映射跳过标签、退格删不掉。
#[test]
fn changing_font_color_replaces_old_span_instead_of_nesting() {
    let mut doc = Document::new("hhahahaahha", None);
    let mut state = EditorState {
        active: 0,
        sel: Some((0, 11)),
        ..Default::default()
    };
    let purple = "<span style=\"color:#8a54c4\">";
    let yellow = "<span style=\"color:#d9b323\">";
    wrap(&mut doc, &mut state, purple, "</span>", true);
    assert_eq!(
        doc.source(),
        format!("{purple}hhahahaahha</span>"),
        "第一次上色包一层"
    );
    // 重新选中整段文字（wrap 用完会清选区），再换黄色。
    state.sel = Some((0, doc.source().chars().count()));
    wrap_color(&mut doc, &mut state, yellow, "</span>", true);
    assert_eq!(
        doc.source(),
        format!("{yellow}hhahahaahha</span>"),
        "换色应替换旧 span，不该嵌套成两层"
    );
}

/// 用户文档里已存在的多层嵌套（反复换色攒出来的），换色时应一次性清理成单层。
/// 这样用户不必手动去删那些选区映射会跳过、退格删不掉的内层 `</span>`。
#[test]
fn changing_color_cleans_up_existing_nested_spans() {
    let purple = "<span style=\"color:#8a54c4\">";
    let yellow = "<span style=\"color:#d9b323\">";
    let blue = "<span style=\"color:#006ab1\">";
    let src = format!("{purple}{yellow}hhahahaahha</span></span>");
    let mut doc = Document::new(&src, None);
    let mut state = EditorState {
        active: 0,
        sel: Some((0, src.chars().count())),
        ..Default::default()
    };
    wrap_color(&mut doc, &mut state, blue, "</span>", true);
    assert_eq!(
        doc.source(),
        format!("{blue}hhahahaahha</span>"),
        "换色应把所有嵌套颜色 span 收成一层"
    );
}

/// 同色再点一次仍是「取消」：清理掉所有嵌套颜色 span，回到纯文本。
#[test]
fn applying_same_color_to_nested_spans_removes_all() {
    let purple = "<span style=\"color:#8a54c4\">";
    let yellow = "<span style=\"color:#d9b323\">";
    let src = format!("{purple}{yellow}hhahahaahha</span></span>");
    let mut doc = Document::new(&src, None);
    let mut state = EditorState {
        active: 0,
        sel: Some((0, src.chars().count())),
        ..Default::default()
    };
    // 最外层是紫色，应用紫色 = 取消。
    wrap_color(&mut doc, &mut state, purple, "</span>", true);
    assert_eq!(
        doc.source(),
        "hhahahaahha",
        "同色应剥掉所有嵌套颜色 span，回到纯文本"
    );
}

/// 调色板「自动」：整块（无选区）应剥掉颜色 span，包括历史嵌套，不留孤立标签。
#[test]
fn clearing_font_color_removes_outer_and_nested_spans() {
    let purple = "<span style=\"color:#8a54c4\">";
    let yellow = "<span style=\"color:#d9b323\">";
    let src = format!("{purple}{yellow}hhahahaahha</span></span>");
    let mut doc = Document::new(&src, None);
    let mut state = EditorState {
        active: 0,
        ..Default::default()
    };
    clear_color(&mut doc, &mut state);
    assert_eq!(doc.source(), "hhahahaahha");
    assert!(!doc.source().contains("span"), "不能留下孤立的闭合标签");
}

/// 只选中可见文字点「自动」，同样能清掉外层颜色 span。
#[test]
fn clearing_font_color_with_inner_text_selection_removes_span() {
    let purple = "<span style=\"color:#8a54c4\">";
    let src = format!("{purple}hhahahaahha</span>");
    let mut doc = Document::new(&src, None);
    let a = purple.chars().count();
    let mut state = EditorState {
        active: 0,
        sel: Some((a, a + "hhahahaahha".chars().count())),
        ..Default::default()
    };
    clear_color(&mut doc, &mut state);
    assert_eq!(doc.source(), "hhahahaahha");
}

/// 用户实际场景：在编辑态里往往只拖选「可见文字」，不包含外层的 <span> 标签。
/// 换色仍应替换外层颜色，而不是在内层再包一层。
#[test]
fn changing_color_with_inner_text_selection_does_not_nest() {
    let purple = "<span style=\"color:#8a54c4\">";
    let yellow = "<span style=\"color:#d9b323\">";
    let src = format!("{purple}hhahahaahha</span>");
    let mut doc = Document::new(&src, None);
    // 选中 span 正文（不含开闭标签）
    let a = purple.chars().count();
    let z = a + "hhahahaahha".chars().count();
    let mut state = EditorState {
        active: 0,
        sel: Some((a, z)),
        ..Default::default()
    };
    wrap_color(&mut doc, &mut state, yellow, "</span>", true);
    assert_eq!(
        doc.source(),
        format!("{yellow}hhahahaahha</span>"),
        "只选可见文字换色时也应替换外层颜色，不应嵌套"
    );
}

/// 批注：选中可见文字插入 data-note span；换内容不嵌套；同标签同内容再点 = 取消。
#[test]
fn annotation_wrap_replaces_and_toggles() {
    let src = "这段文字需要说明";
    let mut doc = Document::new(src, None);
    let mut state = EditorState {
        active: 0,
        sel: Some((2, 6)),
        ..Default::default()
    };
    let open1 = "<span data-note=\"第一版\" data-tag=\"批注\">";
    wrap_annotation(&mut doc, &mut state, open1, "</span>", true);
    assert_eq!(
        doc.source(),
        format!("这段{open1}文字需要</span>说明"),
        "批注应包住选中的可见文字"
    );

    // 只选可见文字换批注内容：应替换整段旧 span，而不是在里面再套一层。
    let plain_inner = "文字需要";
    let byte_a = doc.source().find(plain_inner).unwrap();
    let a = doc.source()[..byte_a].chars().count();
    let mut state2 = EditorState {
        active: 0,
        sel: Some((a, a + plain_inner.chars().count())),
        ..Default::default()
    };
    let open2 = "<span data-note=\"第二版\" data-tag=\"重点\">";
    wrap_annotation(&mut doc, &mut state2, open2, "</span>", true);
    assert_eq!(
        doc.source(),
        format!("这段{open2}文字需要</span>说明"),
        "换批注内容应替换旧 span，不应嵌套"
    );
    assert!(!doc.source().contains("第一版"), "旧批注内容应被清掉");

    // 同标签同内容再点一次 = 取消。
    let mut state3 = EditorState {
        active: 0,
        sel: Some((a, a + plain_inner.chars().count())),
        ..Default::default()
    };
    wrap_annotation(&mut doc, &mut state3, open2, "</span>", true);
    assert_eq!(doc.source(), src, "相同批注再应用应取消，回到纯文本");
}

/// 下划线命令：按设置的颜色写出 `<u style="text-decoration-color:#rrggbb">`，
/// 换色时替换外层旧标签而不是嵌套，同色/普通 `<u>` 再点一次取消。
#[test]
fn underline_writes_configured_color_and_replaces_instead_of_nesting() {
    let mut doc = Document::new("一段文字", None);
    let mut state = EditorState {
        active: 0,
        sel: Some((0, 4)),
        ..Default::default()
    };
    wrap_underline(&mut doc, &mut state, "#111827", true);
    assert_eq!(
        doc.source(),
        r##"<u style="text-decoration-color:#111827">一段文字</u>"##,
        "默认黑色下划线应写成带 style 的 <u>"
    );
    state.sel = Some((0, doc.source().chars().count()));
    wrap_underline(&mut doc, &mut state, "#ef4444", true);
    assert_eq!(
        doc.source(),
        r##"<u style="text-decoration-color:#ef4444">一段文字</u>"##,
        "换色应替换旧的下划线标签，不该套两层"
    );
    state.sel = Some((0, doc.source().chars().count()));
    wrap_underline(&mut doc, &mut state, "#ef4444", true);
    assert_eq!(doc.source(), "一段文字", "同色再点一次应取消下划线");

    // 旧文档里的普通 `<u>`：带颜色下划线再点一次应取消，而不是套一层。
    let mut doc = Document::new("<u>旧文字</u>", None);
    let mut state = EditorState {
        active: 0,
        sel: Some((0, doc.source().chars().count())),
        ..Default::default()
    };
    wrap_underline(&mut doc, &mut state, "#111827", true);
    assert_eq!(doc.source(), "旧文字", "普通 <u> 再点下划线应取消");
}
