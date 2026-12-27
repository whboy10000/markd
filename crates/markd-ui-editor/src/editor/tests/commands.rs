use super::*;

/// 清除格式：标题 / 引用 / 列表 / 任务列表都变回普通段落，行内加粗也去掉。
#[test]
fn clear_format_turns_blocks_into_paragraph() {
    for (src, want) in [
        ("## **粗体**标题", "粗体标题"),
        ("> 引用文字", "引用文字"),
        ("- 列表项", "列表项"),
        ("1. 有序项", "有序项"),
        ("- [ ] 待办", "待办"),
        ("-:square 方点项", "方点项"),
        ("1.:cn 中文项", "中文项"),
        ("- [ ]:star 星标任务", "星标任务"),
        ("正文里有 ~~删除线~~ 和 `代码`", "正文里有 删除线 和 代码"),
    ] {
        let mut doc = Document::new(src, None);
        let mut st = EditorState::default();
        assert!(clear_format(&mut doc, &mut st), "{src}");
        assert_eq!(doc.source(), want);
    }
}

/// 代码块擦成段落时保留代码正文，不带围栏；表格等结构块不做处理。
#[test]
fn clear_format_handles_code_and_refuses_structures() {
    let mut doc = Document::new(
        "\u{60}\u{60}\u{60}rust\nfn main() {}\n\u{60}\u{60}\u{60}",
        None,
    );
    let mut st = EditorState::default();
    assert!(clear_format(&mut doc, &mut st));
    assert_eq!(doc.source(), "fn main() {}");

    let mut table = Document::new("| a | b |\n| - | - |\n| 1 | 2 |", None);
    assert!(!clear_format(&mut table, &mut st));
}

/// 点工具条按钮时编辑框已经失焦、`sel` 被清空，要用 last_sel 记住的选区
/// 才能把行内代码/加粗作用在刚选中的文字上。
#[test]
fn wrap_uses_last_selection_after_focus_loss() {
    let mut doc = Document::new("选中这段文字", None);
    let mut st = EditorState::default();
    st.sel = None;
    st.last_sel = Some((0, 0, 2));
    wrap(&mut doc, &mut st, "`", "`", true);
    assert_eq!(doc.source(), "`选中`这段文字");
    assert!(st.last_sel.is_none(), "用过的选区要清掉，避免重复包裹");
}

/// 加粗（工具条按钮）：没有选区时，整行（光标所在块）整体加粗；
/// 再点一次取消——整行已经带着 ** 时，点击就是去掉标记。
#[test]
fn bold_whole_line_toggles() {
    let mut doc = Document::new("正文一段", None);
    let mut st = EditorState::default();
    wrap(&mut doc, &mut st, "**", "**", true);
    assert_eq!(doc.source(), "**正文一段**");
    wrap(&mut doc, &mut st, "**", "**", true);
    assert_eq!(doc.source(), "正文一段");
}

/// 加粗作用在标题块时，偏移按「去掉 # 的可编辑文本」计算，# 不能被裹进标记里。
#[test]
fn bold_on_heading_keeps_marker_outside() {
    let mut doc = Document::new("# 标题内容", None);
    let mut st = EditorState::default();
    wrap(&mut doc, &mut st, "**", "**", true);
    assert_eq!(doc.source(), "# **标题内容**");
}

/// 加标题必须保留正文里的数字编号：如「1.2 核心架构」加 H1 后仍是
/// 「# 1.2 核心架构」。「1.2」是章节号不是有序列表标记，不能被剥掉。
#[test]
fn heading_keeps_section_numbers() {
    for (src, prefix, want) in [
        ("1.2 核心架构", "# ", "# 1.2 核心架构"),
        ("3.1.4 测试章节", "## ", "## 3.1.4 测试章节"),
        ("2024 年度总结", "### ", "### 2024 年度总结"),
    ] {
        let mut doc = Document::new(src, None);
        let mut st = EditorState::default();
        apply_prefix(&mut doc, &mut st, prefix);
        assert_eq!(doc.source(), want, "加标题不应剥掉正文数字：{src}");
    }
}

/// 真正的有序列表标记（数字 + . 或 ) + 空格）仍要被剥掉，换成标题。
#[test]
fn heading_strips_real_ordered_list_marker() {
    for (src, prefix, want) in [
        ("1. 第一项", "# ", "# 第一项"),
        ("12) 第十二项", "## ", "## 第十二项"),
        ("- 列表项", "# ", "# 列表项"),
    ] {
        let mut doc = Document::new(src, None);
        let mut st = EditorState::default();
        apply_prefix(&mut doc, &mut st, prefix);
        assert_eq!(doc.source(), want, "真实块级标记应被剥掉：{src}");
    }
}

/// 鼠标拖选多个段落后再点列表：选区覆盖的每一段都要转成列表，
/// 空行保持原样；有序列表按选区顺序依次编号。
#[test]
fn apply_prefix_to_cross_selection() {
    let mut doc = Document::new("甲\n\n乙\n\n丙", None);
    let mut st = EditorState {
        cross_sel: Some((0, 0, 4, 1)),
        ..Default::default()
    };
    apply_prefix(&mut doc, &mut st, "- ");
    assert_eq!(doc.blocks[0].source(), "- 甲");
    assert!(
        matches!(doc.blocks[1], Block::Blank { .. }),
        "空行不应变成空列表项"
    );
    assert_eq!(doc.blocks[2].source(), "- 乙");
    assert_eq!(doc.blocks[4].source(), "- 丙");
    assert!(st.cross_sel.is_none(), "转换后选区应清除");
    assert_eq!(st.active, 0, "光标应落到第一段");

    // 反向拖选同样有效，有序列表要依次编号。
    let mut doc = Document::new("甲\n\n乙", None);
    let mut st = EditorState {
        cross_sel: Some((2, 0, 0, 1)),
        ..Default::default()
    };
    apply_prefix(&mut doc, &mut st, "1. ");
    assert_eq!(doc.blocks[0].source(), "1. 甲");
    assert_eq!(doc.blocks[2].source(), "2. 乙");
}

/// 列表弹窗每个预设样式都要真正写进源码，并且可以反复切换样式、
/// 最后用「无」清除回普通段落。
#[test]
fn list_preset_prefixes_apply_switch_and_clear() {
    let cases = [
        ("-:square ", "-:square 正文"),
        ("-:star-outline ", "-:star-outline 正文"),
        ("1.:cn ", "1.:cn 正文"),
        ("1.:multi-decimal ", "1.:multi-decimal 正文"),
        ("1) ", "1) 正文"),
        ("- [ ]:star ", "- [ ]:star 正文"),
        ("- [ ]:circle ", "- [ ]:circle 正文"),
    ];
    for (prefix, want) in cases {
        let mut doc = Document::new("正文", None);
        let mut st = EditorState::default();
        apply_prefix(&mut doc, &mut st, prefix);
        assert_eq!(doc.source(), want, "prefix={prefix}");

        // 从任意一种列表样式切到另一种：旧标记（含样式后缀）要整段剥掉。
        let other = if prefix.starts_with("- [") {
            "-:diamond "
        } else {
            "- [ ]:heart "
        };
        apply_prefix(&mut doc, &mut st, other);
        let tail = if other.starts_with("- [") {
            "- [ ]:heart 正文"
        } else {
            "-:diamond 正文"
        };
        assert_eq!(doc.source(), tail, "样式切换 prefix={prefix} → {other}");

        // 弹窗里的「无」：剥掉所有列表标记回到普通段落。
        apply_prefix(&mut doc, &mut st, "");
        assert_eq!(doc.source(), "正文", "清除列表样式 prefix={prefix}");
    }
}

/// 自定义有序样式跨块转换时，逐项编号但保留样式 ID。
#[test]
fn styled_ordered_prefix_increments_across_selection() {
    let mut doc = Document::new("甲\n\n乙\n\n丙", None);
    let mut st = EditorState {
        cross_sel: Some((0, 0, 4, 1)),
        ..Default::default()
    };
    apply_prefix(&mut doc, &mut st, "1.:cn ");
    assert_eq!(doc.blocks[0].source(), "1.:cn 甲");
    assert_eq!(doc.blocks[2].source(), "2.:cn 乙");
    assert_eq!(doc.blocks[4].source(), "3.:cn 丙");

    // 任务自定义样式也逐块套用同一标记（任务项不自动递增编号）。
    let mut doc = Document::new("甲\n\n乙", None);
    let mut st = EditorState {
        cross_sel: Some((0, 0, 2, 1)),
        ..Default::default()
    };
    apply_prefix(&mut doc, &mut st, "- [ ]:star ");
    assert_eq!(doc.blocks[0].source(), "- [ ]:star 甲");
    assert_eq!(doc.blocks[2].source(), "- [ ]:star 乙");
}

/// 勾选自定义任务样式时只改 `[ ]↔[x]`，`:style` 后缀不能丢。
#[test]
fn toggle_styled_task_keeps_style_suffix() {
    let mut doc = Document::new("- [ ]:star 星标任务", None);
    toggle_task(&mut doc, 0);
    assert_eq!(doc.source(), "- [x]:star 星标任务");
    toggle_task(&mut doc, 0);
    assert_eq!(doc.source(), "- [ ]:star 星标任务");
}

/// 链接保持旧行为：没有选区时只在光标处插入一对空标记，不裹整行。
#[test]
fn link_inserts_at_caret_without_selection() {
    let mut doc = Document::new("正文一段", None);
    let mut st = EditorState::default();
    st.last_cursor = 2;
    wrap(&mut doc, &mut st, "[", "](https://)", false);
    assert_eq!(doc.source(), "正文[](https://)一段");
}

/// 表格结构操作：插删行列、对齐、表头保护。
#[test]
fn table_op_grid() {
    use crate::ast::Align;
    let mut grid = vec![
        vec!["A".to_string(), "B".to_string()],
        vec!["1".to_string(), "2".to_string()],
    ];
    let mut align = vec![Align::Left, Align::Left];
    assert!(table_op_on_grid(
        &mut grid,
        &mut align,
        TableOp::InsertRow(0)
    ));
    assert_eq!(grid.len(), 3, "表头下插入空行");
    assert_eq!(grid[1], vec![String::new(), String::new()]);
    assert!(table_op_on_grid(
        &mut grid,
        &mut align,
        TableOp::DeleteRow(1)
    ));
    assert_eq!(grid.len(), 2);
    assert!(table_op_on_grid(
        &mut grid,
        &mut align,
        TableOp::InsertCol(0)
    ));
    assert_eq!(grid[0].len(), 3, "第一列右侧插入空列");
    assert!(table_op_on_grid(
        &mut grid,
        &mut align,
        TableOp::DeleteCol(0)
    ));
    assert_eq!(grid[0].len(), 2);
    assert!(table_op_on_grid(
        &mut grid,
        &mut align,
        TableOp::SetAlign(Align::Center)
    ));
    assert_eq!(align, vec![Align::Center, Align::Center]);
    // 表头行不可删；只剩一列时删列无效
    assert!(!table_op_on_grid(
        &mut grid,
        &mut align,
        TableOp::DeleteRow(0)
    ));
    assert!(table_op_on_grid(
        &mut grid,
        &mut align,
        TableOp::DeleteCol(1)
    ));
    assert_eq!(grid[0].len(), 1, "删掉最后一列后仍保留一列");
    assert!(!table_op_on_grid(
        &mut grid,
        &mut align,
        TableOp::DeleteCol(0)
    ));
    assert_eq!(grid.len(), 2);
}

/// 列表项的所见即所得编辑：编辑缓冲只含正文（不含 "- [ ]" 等行首标记），
/// 写回时由 rebuild 补回标记，源码无损往返。
#[test]
fn list_item_edit_roundtrip() {
    for src in [
        "- [ ] 未完成任务",
        "- [x] 已完成任务",
        "* 普通列表项",
        "1. 编号一项",
        "  - 缩进列表项",
    ] {
        let doc = Document::new(src, None);
        match doc.blocks.first() {
            Some(b) => {
                assert!(
                    matches!(EditKind::of(b), EditKind::List { .. }),
                    "{src} 应识别为 List 编辑类型"
                );
                let buf = block_buffer(b);
                assert!(
                    !buf.contains("- [") && !buf.starts_with('-') && !buf.starts_with('1'),
                    "编辑缓冲不应含行首标记: {src} -> {buf:?}"
                );
                assert_eq!(rebuild_source(b, &buf), src, "往返必须无损: {src}");
            }
            other => panic!("{src} 应解析为列表块，实际 {other:?}"),
        }
    }
}

/// 选中文字后打开链接弹窗：确认时用记住的选区写回，选中文字必须保留。
#[test]
fn insert_link_keeps_selected_text() {
    let mut doc = Document::new("看这段文字", None);
    let mut st = EditorState::default();
    assert!(insert_link(
        &mut doc,
        &mut st,
        Some((0, 1, 3)),
        "这段",
        "https://example.com",
    ));
    assert_eq!(doc.source(), "看[这段](https://example.com)文字");
    assert_eq!(st.focus_req, Some(0));
}

/// 没有选区时用 URL 当显示文字，链接可见、可点。
#[test]
fn insert_link_without_selection_uses_url_label() {
    let mut doc = Document::new("正文", None);
    let mut st = EditorState::default();
    st.last_cursor = 2;
    assert!(insert_link(&mut doc, &mut st, None, "", "https://e.com"));
    assert_eq!(doc.source(), "正文[https://e.com](https://e.com)");
}

/// selection_text 在失焦后会回退到 last_sel，供链接弹窗取选中文字。
#[test]
fn selection_text_falls_back_to_last_sel() {
    let doc = Document::new("选中这段文字", None);
    let mut st = EditorState::default();
    st.last_sel = Some((0, 2, 4));
    assert_eq!(
        selection_text(&doc, &st),
        Some((0, 2, 4, "这段".to_string()))
    );
}

/// 删除线（工具条按钮）：选中文字后两侧各补一个 ~~，渲染成一条横线。
#[test]
fn strike_wraps_selection() {
    let mut doc = Document::new("普通文字", None);
    let mut st = EditorState {
        sel: Some((0, 2)),
        ..Default::default()
    };
    wrap(&mut doc, &mut st, "~~", "~~", true);
    assert_eq!(doc.source(), "~~普通~~文字");
    assert!(doc.dirty);
}

/// 图床上传完成后：把文档里的本地图片地址替换成公网 URL。
#[test]
fn replace_image_url_rewrites_link() {
    let mut doc = Document::new("文字\n\n![图片](imgs/a.png)", None);
    assert!(replace_image_url(
        &mut doc,
        "imgs/a.png",
        "https://gitee.com/u/r/raw/master/images/a.png"
    ));
    assert!(
        doc.source()
            .contains("https://gitee.com/u/r/raw/master/images/a.png"),
        "{}",
        doc.source()
    );
    // 找不到旧地址时不改文档。
    assert!(!replace_image_url(&mut doc, "imgs/missing.png", "x"));
}

/// 回归：光标停在代码块里，跨块选区选中的段落夹着已有的行内代码 / 加粗，
/// 点「行内代码」必须按所见文字精确映射回源码再包裹，并切换到被改动的段落。
#[test]
fn inline_code_cross_sel_maps_through_existing_markup() {
    let mut doc = Document::new(
        "这是把`行内代码`和**粗体**关联起来的文字\n\n```rust\nlet x = 1;\n```",
        None,
    );
    let plain_len = doc.blocks[0].plain().chars().count();
    let mut st = EditorState {
        active: 2,
        cross_sel: Some((0, 0, 0, plain_len)),
        ..Default::default()
    };
    wrap(&mut doc, &mut st, "`", "`", true);
    assert_eq!(
        doc.blocks[0].source(),
        "``这是把`行内代码`和**粗体**关联起来的文字``",
        "夹着既有标记时也要精确包裹整段，并用双反引号避免截断"
    );
    assert_eq!(
        doc.blocks[2].source(),
        "```rust\nlet x = 1;\n```",
        "活动代码块不能被改动"
    );
    assert_eq!(st.active, 0, "应用后活动块应切到被改动的段落");
}

/// 回归：跨块选区越过相邻代码块时，只给正文段落加行内代码，不能把反引号
/// 塞进代码块正文（否则看起来普通段落跟代码块「关联」在一起了）。
#[test]
fn inline_code_cross_sel_skips_adjacent_code_block() {
    let mut doc = Document::new("普通段落\n\n```rust\nlet x = 1;\n```", None);
    let code_len = doc.blocks[2].plain().chars().count();
    let mut st = EditorState {
        active: 2,
        cross_sel: Some((0, 0, 2, code_len)),
        ..Default::default()
    };
    wrap(&mut doc, &mut st, "`", "`", true);
    assert_eq!(doc.blocks[0].source(), "`普通段落`");
    assert_eq!(
        doc.blocks[2].source(),
        "```rust\nlet x = 1;\n```",
        "代码块围栏与正文都不能被行内标记改写"
    );
    assert_eq!(st.active, 0);
}

/// 光标停在代码块里且没有选区时点行内代码：什么都不该改（尤其不能把代码
/// 正文包进反引号）。
#[test]
fn inline_code_ignores_active_code_block() {
    let mut doc = Document::new("段落\n\n```rust\nlet x = 1;\n```", None);
    let before = doc.source();
    let mut st = EditorState {
        active: 2,
        ..Default::default()
    };
    wrap(&mut doc, &mut st, "`", "`", true);
    assert_eq!(doc.source(), before, "代码块不能被行内代码包裹");
    assert_eq!(st.active, 2);
}

/// 段落本身带反引号时整块包裹用双反引号，再点一次要能取消回原文。
#[test]
fn inline_code_double_ticks_toggle_whole_block() {
    let mut doc = Document::new("这是把`行内代码`关联起来的文字", None);
    let mut st = EditorState::default();
    wrap(&mut doc, &mut st, "`", "`", true);
    assert_eq!(
        doc.source(),
        "``这是把`行内代码`关联起来的文字``",
        "整块内容含反引号时用双反引号"
    );
    wrap(&mut doc, &mut st, "`", "`", true);
    assert_eq!(
        doc.source(),
        "这是把`行内代码`关联起来的文字",
        "第二次点击应取消包裹、还原原文"
    );
}

/// 粘贴 AI 常见的 `\(...\)` / `\[...\]` 时自动转换成 Markdown 数学定界符，
/// 普通文本（含金额 `$5`）原样粘贴。
#[test]
fn paste_converts_ai_latex_delimiters_but_keeps_plain_text() {
    let mut doc = Document::new("", None);
    let mut st = EditorState::default();
    let pasted = "模型给出 \\(x+1\\) 与 \\[E = mc^2\\]";
    assert!(super::commands::paste_text(&mut doc, &mut st, pasted));
    assert_eq!(doc.source(), "模型给出 $x+1$ 与 $$E = mc^2$$");
    assert!(
        doc.source().contains("$x+1$"),
        "行内 AI 定界符应转成 `$...$`: {:?}",
        doc.source()
    );

    // 多行 `\[...\]` 转成独立块，可被解析成 Block::Math
    let mut doc = Document::new("", None);
    let mut st = EditorState::default();
    let pasted = "结果：\n\\[\na = b\nc = d\n\\]";
    assert!(super::commands::paste_text(&mut doc, &mut st, pasted));
    assert_eq!(doc.source(), "结果：\n$$\na = b\nc = d\n$$");
    assert!(
        doc.blocks
            .iter()
            .any(|b| matches!(b, Block::Math { tex, .. } if tex == "a = b\nc = d")),
        "转换后的块应解析成公式块: {:?}",
        doc.blocks
    );

    // 普通文本与金额不应被改动
    let mut doc = Document::new("", None);
    let mut st = EditorState::default();
    assert!(super::commands::paste_text(
        &mut doc,
        &mut st,
        "价格 $5 和 $10，公式 $x$"
    ));
    assert_eq!(doc.source(), "价格 $5 和 $10，公式 $x$");
}

/// 选区清除格式：一次选中段落里的各类受支持行内格式，全部退化成普通文字。
#[test]
fn clear_format_selection_strips_all_supported_inline_formats() {
    let src = "**粗** *斜* <u>下</u> ~~删~~ ==亮== <span style=\"color:#ff0000\">红</span> <span style=\"background:#ffff00\">黄</span> `代码` $x^2$";
    let mut doc = Document::new(src, None);
    let n = doc.blocks[0].plain().chars().count();
    let mut st = EditorState::default();
    st.cross_sel = Some((0, 0, 0, n));
    assert_eq!(
        clear_format_selection(&mut doc, &mut st),
        ClearSelectionOutcome::Cleared
    );
    assert_eq!(doc.source(), "粗 斜 下 删 亮 红 黄 代码 x^2");
    assert!(st.cross_sel.is_none());
    assert!(st.last_sel.is_none());
}

/// 标题 / 引用 / 列表被选区触及的块都变成普通段落，列表里没选中的条目保持列表。
#[test]
fn clear_format_selection_converts_touched_block_formats_only() {
    let mut doc = Document::new("## **标题**", None);
    let mut st = EditorState::default();
    st.cross_sel = Some((0, 0, 0, 2));
    assert_eq!(
        clear_format_selection(&mut doc, &mut st),
        ClearSelectionOutcome::Cleared
    );
    assert_eq!(doc.source(), "标题");

    let mut doc = Document::new("> *引用*", None);
    let mut st = EditorState::default();
    st.cross_sel = Some((0, 0, 0, 2));
    assert_eq!(
        clear_format_selection(&mut doc, &mut st),
        ClearSelectionOutcome::Cleared
    );
    assert_eq!(doc.source(), "引用");

    let mut doc = Document::new("- 甲\n- **乙**\n- 丙", None);
    let mut st = EditorState::default();
    st.cross_sel = Some((0, 2, 0, 3));
    assert_eq!(
        clear_format_selection(&mut doc, &mut st),
        ClearSelectionOutcome::Cleared
    );
    assert_eq!(doc.source(), "- 甲\n\n乙\n\n- 丙");
}

/// 跨块选区把标题 / 列表 / 引用 + 行内格式一起清成普通段落。
#[test]
fn clear_format_selection_spans_multiple_blocks() {
    let mut doc = Document::new("# **标题**\n\n- **列表**项\n\n> *引用*", None);
    let last = doc.blocks.len() - 1;
    let last_len = doc.blocks[last].plain().chars().count();
    let mut st = EditorState::default();
    st.cross_sel = Some((0, 0, last, last_len));
    assert_eq!(
        clear_format_selection(&mut doc, &mut st),
        ClearSelectionOutcome::Cleared
    );
    let plain_blocks: Vec<String> = doc.blocks.iter().map(|b| b.plain()).collect();
    assert!(
        plain_blocks.contains(&"标题".to_string()),
        "{plain_blocks:?}"
    );
    assert!(
        plain_blocks.contains(&"列表项".to_string()),
        "{plain_blocks:?}"
    );
    assert!(
        plain_blocks.contains(&"引用".to_string()),
        "{plain_blocks:?}"
    );
    assert!(!doc.blocks.iter().any(|b| matches!(
        b,
        Block::Heading { .. } | Block::Quote { .. } | Block::List { .. }
    )));
}

/// 选区碰到上下标 / 链接等暂不支持格式时原子失效：整篇不动并返回 Unsupported。
#[test]
fn clear_format_selection_rejects_other_formats_without_editing() {
    for src in [
        "**粗** <sup>2</sup>",
        "**粗** [链接](https://x)",
        "**粗** <span data-note=\"批注\">批</span>",
        "**粗** ![图](a.png)",
        "| a | b |\n| - | - |\n| 1 | 2 |",
    ] {
        let mut doc = Document::new(src, None);
        let last = doc.blocks.len() - 1;
        let n = doc.blocks[0].plain().chars().count();
        let mut st = EditorState::default();
        st.cross_sel = Some((0, 0, 0, n.max(1)));
        let _ = last;
        assert_eq!(
            clear_format_selection(&mut doc, &mut st),
            ClearSelectionOutcome::Unsupported,
            "{src}"
        );
        assert_eq!(doc.source(), src, "不支持时应保持原文档不动");
    }
    // 表格是结构块，同样返回暂不支持。
    let src = "| a | b |\n| - | - |\n| 1 | 2 |";
    let mut doc = Document::new(src, None);
    let mut st = EditorState::default();
    st.last_sel = Some((0, 0, 1));
    assert_eq!(
        clear_format_selection(&mut doc, &mut st),
        ClearSelectionOutcome::Unsupported
    );
    assert_eq!(doc.source(), src);
}

/// 活动编辑缓冲里的选区（按缓冲字符下标记录）也能清除行内代码 / 标题。
#[test]
fn clear_format_selection_maps_active_edit_buffer_selection() {
    let src = "前文 **加粗** `code_here` 后文";
    let mut doc = Document::new(src, None);
    let buf = block_buffer(&doc.blocks[0]);
    let (a, z) = crate::ast::inline_code_ranges_in_source(&buf)
        .into_iter()
        .next()
        .unwrap();
    let mut st = EditorState::default();
    st.active = 0;
    st.last_sel = Some((0, a, z));
    assert_eq!(
        clear_format_selection(&mut doc, &mut st),
        ClearSelectionOutcome::Cleared
    );
    assert_eq!(doc.source(), "前文 **加粗** code_here 后文");

    let mut doc = Document::new("# **标题**", None);
    let mut st = EditorState::default();
    st.active = 0;
    st.last_sel = Some((0, 0, 2));
    assert_eq!(
        clear_format_selection(&mut doc, &mut st),
        ClearSelectionOutcome::Cleared
    );
    assert_eq!(doc.source(), "标题");
}
