use super::*;

/// 书签按钮：插在光标所在列（当前文字前），不改动块级前缀，光标后移一个槽位。
#[test]
fn bookmark_inserts_at_caret() {
    let mut doc = Document::new("第一行\n第二行\n第三行", None);
    assert_eq!(doc.blocks.len(), 1, "无空行时应是一个多行段落");
    // 光标在第二行「第」与「二」之间：第一行 3 字 + 换行 = 4，加 1。
    let mut st = EditorState {
        active: 0,
        last_cursor: 5,
        ..Default::default()
    };
    let id = insert_bookmark(&mut doc, &mut st).expect("应插入书签");
    assert_eq!(id, "markd-bookmark-1");
    let tag = "<a id=\"markd-bookmark-1\"></a>";
    assert_eq!(doc.source(), format!("第一行\n第{tag}二行\n第三行"));
    let caret = 5 + tag.chars().count();
    assert_eq!(st.last_cursor, caret);
    assert_eq!(st.caret_req, Some((0, caret)));
    // 书签不进入锚点列表（避免弄脏「插入锚点」的自定义锚点列表）。
    let anchors = crate::anchor::collect(&doc.blocks);
    assert!(
        !anchors
            .iter()
            .any(|a| a.slug.starts_with("markd-bookmark-")),
        "书签不该被列为自定义锚点：{anchors:?}"
    );
}

/// 标题的书签要放在 `# ` 之后，不能把块级标记卷进正文。
#[test]
fn bookmark_keeps_heading_marker() {
    let mut doc = Document::new("# 标题文字", None);
    let mut st = EditorState {
        active: 0,
        last_cursor: 2,
        ..Default::default()
    };
    assert!(insert_bookmark(&mut doc, &mut st).is_some());
    assert_eq!(doc.source(), "# 标题<a id=\"markd-bookmark-1\"></a>文字");
    assert_eq!(
        st.caret_req,
        Some((0, 2 + "<a id=\"markd-bookmark-1\"></a>".chars().count()))
    );
}

/// 连续点两次书签用递增 id，不覆盖已有书签。
#[test]
fn bookmark_number_increments() {
    let mut doc = Document::new("正文", None);
    let mut st = EditorState::default();
    assert!(insert_bookmark(&mut doc, &mut st).is_some());
    st.last_cursor = 0;
    assert!(insert_bookmark(&mut doc, &mut st).is_some());
    let src = doc.source();
    assert!(src.contains("markd-bookmark-1"), "{src}");
    assert!(src.contains("markd-bookmark-2"), "{src}");
}

/// 代码块等非文字块：书签标签不能写进代码正文，改为在后面补一个独立书签段，
/// 光标移过去；不能返回 None 让按钮点了毫无反应。
#[test]
fn bookmark_after_code_block_gets_own_paragraph() {
    let mut doc = Document::new("```rust\nlet x = 1;\n```", None);
    let mut st = EditorState::default();
    let id = insert_bookmark(&mut doc, &mut st).expect("非文字块也要有可见反馈");
    assert_eq!(id, "markd-bookmark-1");
    assert_eq!(doc.blocks.len(), 2, "应在代码块后新增独立书签段");
    assert_eq!(doc.blocks[0].source(), "```rust\nlet x = 1;\n```");
    let tag = "<a id=\"markd-bookmark-1\"></a>";
    assert_eq!(doc.blocks[1].source(), tag);
    assert_eq!(st.active, 1);
    assert_eq!(st.last_cursor, tag.chars().count());
    assert_eq!(st.caret_req, Some((1, tag.chars().count())));
    assert_eq!(st.focus_req, Some(1));
}

/// active 停在旧文档遗留的越界下标时，退回最后一个文字块插入，不要静默失败。
#[test]
fn bookmark_stale_active_falls_back_to_last_text_block() {
    let mut doc = Document::new("第一段\n\n第二段", None);
    let mut st = EditorState {
        active: 99,
        last_cursor: 1,
        ..Default::default()
    };
    assert!(insert_bookmark(&mut doc, &mut st).is_some());
    let tag = "<a id=\"markd-bookmark-1\"></a>";
    assert_eq!(doc.source(), format!("第一段\n\n第{tag}二段"));
    assert_eq!(st.active, doc.blocks.len() - 1);
    assert_eq!(st.caret_req, Some((st.active, 1 + tag.chars().count())));
}

/// 内容提示框的正文可编辑：书签插进提示框正文，不破坏 `> [!NOTE]` 头。
#[test]
fn bookmark_inside_callout_keeps_callout_header() {
    let mut doc = Document::new("> [!NOTE]\n> 正文", None);
    let mut st = EditorState {
        active: 0,
        last_cursor: 1,
        ..Default::default()
    };
    assert!(insert_bookmark(&mut doc, &mut st).is_some());
    assert_eq!(
        doc.source(),
        "> [!NOTE]\n> 正<a id=\"markd-bookmark-1\"></a>文"
    );
}

/// 删除书签：只摘掉指定 id 的标签，其它书签保留。
#[test]
fn bookmark_remove_only_target() {
    let mut doc = Document::new(
        "甲<a id=\"markd-bookmark-1\"></a>乙<a id=\"markd-bookmark-2\"></a>丙",
        None,
    );
    let block = remove_bookmark(&mut doc, "markd-bookmark-1");
    assert_eq!(block, Some(0));
    assert_eq!(doc.source(), "甲乙<a id=\"markd-bookmark-2\"></a>丙");
    assert_eq!(remove_bookmark(&mut doc, "markd-bookmark-9"), None);
}

/// 文档书签清单：行 / 列按整篇源码算，摘要去掉书签标签。
#[test]
fn bookmark_infos_report_line_col_and_snippet() {
    let doc = Document::new(
        "# 第一章\n\n正文第一句<a id=\"markd-bookmark-1\"></a>后面\n\n- 列表项<a id=\"markd-bookmark-2\"></a>",
        None,
    );
    let bms = crate::anchor::bookmarks(&doc.blocks);
    assert_eq!(bms.len(), 2);
    assert_eq!(bms[0].id, "markd-bookmark-1");
    assert_eq!(bms[0].line, 3);
    assert_eq!(bms[0].col, 6);
    assert_eq!(bms[0].snippet, "正文第一句后面");
    assert_eq!(bms[1].id, "markd-bookmark-2");
    assert_eq!(bms[1].line, 5);
    assert_eq!(bms[1].snippet, "列表项");
}
