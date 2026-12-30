use super::*;

/// 快开（共享源码）路径必须与普通路径逐块等价，且源码无损、纯文本一致。
#[test]
fn shared_parse_matches_owned() {
    let mut src = String::new();
    for i in 0..80_000 {
        src.push_str(&format!(
            "## 第 {i} 节\n\n段落 **粗体** 与 $x$ 和 [链接](http://x)。\n\n"
        ));
        // 内嵌 HTML 也要进夹具：共享路径靠 `div_body` 剥标签，普通路径走行内树，
        // 两条口径必须逐块给出同样的纯文本，否则字数统计会随打开方式漂移。
        if i % 10 == 0 {
            src.push_str(
                    "<div style=\"background:#eee; padding:10px\">提示 **粗** 与<span style=\"color:red\">红字</span></div>\n\n<hr>\n\n",
                );
        }
    }
    assert!(src.len() > 4 * 1024 * 1024, "夹具需超过快开阈值");
    let shared = parse_auto(&src);
    let owned = parse(&src);
    assert_eq!(shared.len(), owned.len());
    assert!(shared.iter().any(|b| b.needs_inline()));
    assert_eq!(
        shared
            .iter()
            .map(|b| b.source())
            .collect::<Vec<_>>()
            .join("\n"),
        src,
        "共享源码必须无损往返"
    );
    for (i, (a, b)) in shared.iter().zip(&owned).enumerate() {
        assert_eq!(a.source(), b.source(), "第 {i} 块源码不同");
        assert_eq!(a.plain(), b.plain(), "第 {i} 块纯文本不同");
    }
}

/// 快开模式的纯文本剥离必须与行内树逐例等价，否则统计会漂移。
#[test]
fn plain_inline_matches_tree() {
    let cases = [
        "普通文字与中文标点，。！",
        "**粗体**与*斜体*和__粗__与_斜_",
        "`代码` ~~删除线~~ ==高亮==",
        "[标签](http://x) ![图片](y.png){width=300}",
        "[[维基]] [^脚注] 与 [裸括号]",
        "$x^2$ 与 \\(不改\\)",
        "<u>下划线</u> <em>斜体</em> <strong>粗体</strong>",
        "<http://example.com> 和 <不是链接>",
        "转义 \\*星号\\* 与 \\`反引号",
        "多行\n第二行\n第三行",
        "**未闭合 *嵌套** 结尾",
        "空 `` 代码与 $无闭合",
        "- [ ] 任务",
        "上文<br>下文 与 <br/> 还有 <BR /> 及 </br>",
        r#"红<span style="color:red; font-size:18px">大号</span>字 与 <SPAN style='x'>**粗**</SPAN>"#,
        r#"未闭合<span style="color:red">正文 与 <spanx>y</spanx> 与 `代码<span>`"#,
        r#"<div style="background:#eee">框</div>与<hr>"#,
        r#"正文<a id="pin"></a>后续"#,
        r#"<a name='old'></a>开头 <SPAN id=x></SPAN> 中间 <div id="d"></div>"#,
        r#"<a href="http://x">链接文字</a> 不该被藏"#,
        r#"<span id=x>可见文字</span>"#,
        r#"<A ID="upper"></A>大小写都认"#,
        "前缀 [[文档#^blk-1]] 同名 文档",
        "见 [[文档#标题|别名]] 与 别名，嵌入 ![[文档#^blk-1]] 和 文档",
        "任务 [[文档#^blk]] 文档 [[文档#标题|别名]] 别名 [[别名#标题]]",
        "块 [[ doc # target | Two Words ]] 与 Two Words 和 [[文档#标题 | ]]",
    ];
    for s in cases {
        let want = inline_plain(&parse_inline(s));
        let mut got = String::new();
        plain_inline(s, &mut got);
        assert_eq!(got, want, "plain_inline({s:?}) 与行内树不一致");
    }
}

/// 显式锚点：是一等行内节点、不进所见文本，但源码里的 id 仍可被跳转解析到。
#[test]
fn explicit_anchor_is_invisible_but_keeps_id() {
    let src = r#"前<a id="pin"></a>后 <span id="tail"></span>"#;
    let v = parse_inline(src);
    assert_eq!(
        v.iter().filter(|i| matches!(i, Inline::Anchor(_))).count(),
        2,
        "两个空锚点都应解析为 Inline::Anchor，实际 {v:?}"
    );
    assert_eq!(inline_plain(&v), "前后 ");
    assert_eq!(
        crate::anchor::explicit_ids(src),
        vec!["pin".to_string(), "tail".to_string()]
    );

    // 有正文的 `<span id>` / `<a href>` 不能当锚点藏掉。
    let v = parse_inline(r#"<span id=x>可见</span><a href="http://x">链接</a>"#);
    assert!(!v.iter().any(|i| matches!(i, Inline::Anchor(_))));
    assert_eq!(inline_plain(&v), "可见<a href=\"http://x\">链接</a>");
}

/// 标题 / 列表项 / 表格单元格的编辑缓冲保留显式锚点原文，编辑写回时不能把锚点抹掉。
#[test]
fn inline_cell_source_keeps_explicit_anchor_markup() {
    let src = r#"标题<a id="pin"></a>文字"#;
    let v = parse_inline(src);
    assert_eq!(inline_plain(&v), "标题文字");
    assert_eq!(inline_cell_source(&v), src);
}

/// 并行分块解析必须逐块等价于串行，且源码可无损回写。
#[test]
fn parallel_parse_matches_serial() {
    let mut src = String::from("---\ntitle: 并行\n---\n\n# 标题\n\n");
    for i in 0..300 {
        src.push_str(&format!("## 第 {i} 章\n\n"));
        src.push_str("一段 **加粗** 与 `代码` 与 [链接](http://x)。\n\n");
        src.push_str(
            "```rust\nfn main() {\n    // 围栏里有空行\n\n    println!(\"hi\");\n}\n```\n\n",
        );
        src.push_str("| a | b |\n|:--|--:|\n| 1 | 2 |\n\n");
        // 紧贴上一段的表格标题，且标题与表格之间隔空行：空行不能成为并行切片边界。
        src.push_str(&format!(
            "上一段紧贴标题\n: 表 标题 {i}\n\n| a | b |\n|:--|--:|\n| 1 | 2 |\n\n"
        ));
        src.push_str("- [ ] 待办\n- [x] 完成\n\n");
        src.push_str("> 引用\n> 继续\n\n---\n\n");
        // 内嵌 HTML 块不跨空行（见 div_block），所以在按空行切片时仍与串行逐块一致。
        src.push_str("<div style=\"background:#eee\">\n提示 **粗**\n</div>\n\n");
        src.push_str("<span style=\"color:red\">红字</span> 与正文\n\n<hr>\n\n");
    }
    let serial = parse_with(&src, 1);
    let parallel = parse_parallel(&src);
    assert_eq!(serial.len(), parallel.len(), "块数不一致");
    for (i, (a, b)) in serial.iter().zip(&parallel).enumerate() {
        assert_eq!(a, b, "第 {i} 块并行与串行不一致");
    }
    let joined = parallel
        .iter()
        .map(|b| b.source())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(joined, src, "并行解析后源码不能无损往返");
}

/// 分隔线快路径必须与原来的 char 实现逐例一致（含全角空格等非 ASCII 空白）。
/// 参考实现只认 `---` / `***` / `___`；`<hr>` 是后来加的内嵌 HTML 写法，
/// 所以断言是 `快路径 == 参考实现 || <hr> 标签`——两者都不许多判、也不许漏判。
#[test]
fn is_rule_fast_path_matches_reference() {
    fn reference(line: &str) -> bool {
        let t: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        t.len() >= 3
            && (t.chars().all(|c| c == '-')
                || t.chars().all(|c| c == '*')
                || t.chars().all(|c| c == '_'))
    }
    let cases = [
        "---",
        "***",
        "___",
        "- - -",
        "* * * ",
        "_ _ _",
        "--",
        "- -",
        "----",
        "-*-",
        "-a-",
        "",
        "   ",
        "--- x",
        "\u{3000}---\u{3000}",
        "\u{3000}-\u{3000}-\u{3000}",
        "— ——",
        "---\t",
        "<hr>",
        "<HR>",
        "<hr/>",
        "<hr />",
        "  <hr>  ",
        "</hr>",
        "<hr",
        "<hrx>",
        "甲<hr>",
    ];
    for s in cases {
        assert_eq!(
            is_rule(s),
            reference(s) || is_hr_tag(s),
            "is_rule({s:?}) 快路径与参考实现不一致"
        );
    }
}

#[test]
fn heading_and_paragraph() {
    let b = parse("# 标题\n\n正文一段");
    assert!(matches!(b[0], Block::Heading { level: 1, .. }));
    assert!(b.iter().any(|x| matches!(x, Block::Paragraph { .. })));
}

/// ```math 围栏不再享有公式特权，按普通代码块处理（保留源码无损往返）。
#[test]
fn math_fence_is_a_regular_code_block() {
    let src = "```math\n\\frac{a}{b} = c\n```";
    let blocks = parse(src);
    assert_eq!(blocks.len(), 1);
    assert!(
        matches!(&blocks[0], Block::Code { lang, .. } if lang == "math"),
        "math 围栏应按普通代码块解析，实际 {:?}",
        blocks[0]
    );
    assert_eq!(blocks[0].source(), src);
}

/// 块级公式 `$$...$$` 识别为 Math 块。
#[test]
fn display_math_source() {
    assert_eq!(
        display_math_tex("$$\nE = mc^2\n$$").as_deref(),
        Some("\nE = mc^2\n")
    );
    assert!(display_math_tex("普通文本").is_none());
    assert!(matches!(parse("$$\nE = mc^2\n$$")[0], Block::Math { .. }));
}

/// 快路径必须与逐字符主循环逐结果相同。触发字符表一旦与实际语法脱节，
/// 表现是「某类标记悄悄不生效」，只有这种对照测试能拦住。
#[test]
fn inline_fast_path_matches_char_loop() {
    let mut cases: Vec<String> = vec![
        String::new(),
        "纯文本".into(),
        "hello world 123".into(),
        "第一段很长的中文正文，没有任何标记。".into(),
        "**加粗**普通*斜体*混排".into(),
        "`代码`与 [链接](http://a.b) ".into(),
        "[[双链]]与[^注1]".into(),
        "$x^2$ 与 $$块$$".into(),
        "==高亮== 与 ~~删除~~".into(),
        "<u>下划线</u><em>斜体</em><strong>粗</strong>".into(),
        "<https://a.b>".into(),
        "转义 \\* 不是斜体".into(),
        "换行\n第二行".into(),
        "落单的 = 号 与 < 号 与 ~ 号".into(),
        "! 感叹号 后面不是图片".into(),
    ];
    // 每个 ASCII 字符嵌进「甲X乙」，覆盖表里表外的全部取值
    for b in 0u8..128 {
        cases.push(format!("甲{}乙", b as char));
        cases.push(format!("甲{}{}乙", b as char, b as char));
    }
    for s in &cases {
        assert_eq!(
            parse_inline(s),
            parse_inline_slow(s),
            "快路径与主循环结果不一致：{s:?}"
        );
    }
}

/// 行内解析被推迟到扫描结束后分片执行，写回必须「谁的正文回谁的块」。
/// 这里给每个块一个独有标号，逐块核对正文里只出现自己的标号；
/// 登记表与块下标一旦错位，别的块的标号就会串进来。
#[test]
fn deferred_inline_fills_the_right_block() {
    let mut src = String::new();
    for k in 0..60usize {
        src.push_str(&format!("# 标题{k} **粗{k}**\n\n"));
        src.push_str(&format!("段落{k} `码{k}` 与 [链{k}](http://a)\n\n"));
        src.push_str(&format!("> 引用{k} *斜{k}*\n\n"));
        src.push_str(&format!("- 项{k} ==亮{k}==\n\n"));
        src.push_str(&format!("[^{k}]: 脚注{k} **黑{k}**\n\n"));
        src.push_str(&format!(
            "| 甲{k} | 乙{k} |\n|---|---|\n| 丙{k} | 丁{k} |\n\n"
        ));
    }
    let blocks = parse(&src);
    let mut kinds: std::collections::HashMap<&'static str, usize> =
        std::collections::HashMap::new();
    for b in &blocks {
        let plain = b.plain();
        // 每个块的正文里只能有它自己那一个数字标号。
        let mut nums: Vec<String> = plain
            .split(|c: char| !c.is_ascii_digit())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect();
        nums.sort();
        nums.dedup();
        assert!(
            nums.len() <= 1,
            "块正文里串进了多个标号：{plain:?} → {nums:?}"
        );
        let name = match b {
            Block::Heading { .. } => "Heading",
            Block::Paragraph { .. } => "Paragraph",
            Block::Quote { .. } => "Quote",
            Block::List { .. } => "List",
            Block::Footnote { .. } => "Footnote",
            Block::Table { .. } => "Table",
            _ => continue,
        };
        *kinds.entry(name).or_insert(0usize) += 1;
    }
    // 六种带行内内容的块都得真的出现，否则这条测试什么都没检查。
    for name in ["Heading", "Paragraph", "Quote", "List", "Footnote", "Table"] {
        assert!(
            kinds.get(name).copied().unwrap_or(0) >= 60,
            "{name} 应有 60 块，实际 {:?}",
            kinds.get(name)
        );
    }
}

/// 并行与串行必须给出逐块相同的结果：这是「行内并行不改语义」的正面证明。
/// 512 条以下走串行分支，所以样例做得足够大，把两种分支都覆盖上。
#[test]
fn parallel_inline_matches_serial() {
    let mut src = String::new();
    for k in 0..200usize {
        src.push_str(&format!("# 标题{k} **粗{k}** $x_{k}$\n\n"));
        src.push_str(&format!(
            "段落{k} 有 `代码{k}`、[[双链{k}]] 和 <u>下划线{k}</u>。\n\n"
        ));
        src.push_str(&format!("> 引用{k} ~~删{k}~~ ==亮{k}== [^注{k}]\n\n"));
        src.push_str(&format!("- [ ] 任务{k} *斜{k}*[链接](u/{k})\n\n"));
        src.push_str(&format!(
            "| 甲{k} | 乙{k} |\n|:-:|---|\n| `c{k}` | **d{k}** |\n\n"
        ));
        src.push_str("普通段落，没有任何标记，走行内快路径。\n\n");
    }
    let one = parse_with(&src, 1);
    let many = parse_with(&src, 8);
    assert_eq!(one.len(), many.len());
    for (i, (a, b)) in one.iter().zip(&many).enumerate() {
        assert_eq!(a, b, "块 {i} 在并行与串行下不同：{a:?} vs {b:?}");
    }
    assert!(
        one.len() > 1000,
        "样例应足够大以覆盖并行分支，实际 {} 块",
        one.len()
    );
}

/// 行内公式识别后保留在 AST 中。
#[test]
fn inline_math_source() {
    assert_eq!(inline_math_tex("$x^2 + y^2$").as_deref(), Some("x^2 + y^2"));
    assert!(inline_math_tex("普通文本").is_none());
    let parsed = parse_inline("前 $x^2$ 后");
    assert!(
        parsed
            .iter()
            .any(|i| matches!(i, Inline::Math(t) if t == "x^2")),
        "应解析出行内 Math: {parsed:?}"
    );
}

/// <u>文字</u> 解析为下划线行内样式。
#[test]
fn inline_underline() {
    let v = parse_inline("<u>下划线文字</u>");
    assert!(
        v.iter()
            .any(|i| matches!(i, Inline::Underline { color: None, .. })),
        "应解析出 Underline: {:?}",
        v
    );
}

/// 空的列表标记（回车新建的空项）仍要解析为列表项，
/// 这样再次回车才能正确退出列表；但孤立一个 `-` / `*` / `+` 以及
/// `1.` / `1)` / `1.:cn` 还没敲空格时仍是普通文本，只有带空格才显示列表标记。
#[test]
fn empty_task_item_parses_as_list() {
    for src in [
        "- [ ]",
        "- [ ] ",
        "- [x]",
        "- [X]", // 任务项
        "- ",
        "* ",
        "+ ", // 带空格的空无序项
        "1. ",
        "1) ",
        "12. ", // 带空格的有序项
        "1.:cn ",
        "12):circled ", // 带空格的自定义有序样式
    ] {
        let blocks = parse(src);
        assert!(
            matches!(blocks.first(), Some(Block::List { .. })),
            "{src:?} 应解析为列表项: {blocks:?}"
        );
    }
    for src in [
        "-",
        "*",
        "+",
        "--",
        "---", // 未敲空格的孤立无序标记
        "1.",
        "1)",
        "12.",
        "1.:cn",
        "12):circled", // 未敲空格的有序标记
        "1.1",
        "1.2.3 章节编号", // 正文里的章节号 / 小数不能被当成列表
    ] {
        let blocks = parse(src);
        if src == "---" {
            assert!(
                matches!(blocks.first(), Some(Block::Rule { .. })),
                "{src:?} 应解析为分割线: {blocks:?}"
            );
        } else {
            assert!(
                matches!(blocks.first(), Some(Block::Paragraph { .. })),
                "{src:?} 不应解析为列表项或分割线: {blocks:?}"
            );
        }
    }
    // 源码无损往返：规范化前后都保持原样
    let blocks = parse("- [ ]");
    assert_eq!(blocks[0].source(), "- [ ]");
}

/// 列表预设样式 ID 写在标记的 `:` 后，仍能无损往返并正确拆出正文。
#[test]
fn styled_list_markers_parse_with_body() {
    for (src, indent, marker, checked, body) in [
        ("-:square 项目", 0, "-:square", None, "项目"),
        ("  - [ ]:star 任务", 2, "- [ ]:star", Some(false), "任务"),
        ("- [x]:heart 完成", 0, "- [x]:heart", Some(true), "完成"),
        ("-:disc-large", 0, "-:disc-large", None, ""),
        ("1.:cn 第一条", 0, "1.:cn", None, "第一条"),
        ("3.:multi-decimal 条目", 0, "3.:multi-decimal", None, "条目"),
        ("12):circled 第十二条", 0, "12):circled", None, "第十二条"),
    ] {
        let blocks = parse(src);
        match blocks.first() {
            Some(Block::List { items, .. }) if items.len() == 1 => {
                let item = &items[0];
                assert_eq!(item.indent, indent, "{src}");
                assert_eq!(item.marker, marker, "{src}");
                assert_eq!(item.checked, checked, "{src}");
                assert_eq!(blocks[0].source(), src, "源码必须无损往返");
                if body.is_empty() {
                    assert!(item.content.is_empty(), "{src}");
                } else {
                    assert_eq!(inline_plain(&item.content), body, "{src}");
                }
            }
            other => panic!("{src:?} 应解析为列表项: {other:?}"),
        }
    }
}

/// <strong>文字</strong>（加粗按钮的标记）解析为加粗行内样式。
#[test]
fn inline_strong_html() {
    let v = parse_inline("前缀<strong>加粗文字</strong>后缀");
    assert!(
        v.iter().any(|i| matches!(i, Inline::Strong(_))),
        "应解析出 Strong: {:?}",
        v
    );
    // 配不上对的孤立标签按普通文字处理，不能吞掉正文
    let v = parse_inline("<strong>只有开头");
    assert!(
        !v.iter().any(|i| matches!(i, Inline::Strong(_))),
        "孤立的开标签不应产生加粗: {:?}",
        v
    );
}

/// <em>文字</em>（斜体按钮的标记）解析为斜体行内样式。
#[test]
fn inline_em_html() {
    let v = parse_inline("前缀<em>斜体文字</em>后缀");
    assert!(
        v.iter().any(|i| matches!(i, Inline::Emph(_))),
        "应解析出 Emph: {:?}",
        v
    );
    // 配不上对的孤立标签按普通文字处理，不能吞掉正文
    let v = parse_inline("<em>只有开头");
    assert!(
        !v.iter().any(|i| matches!(i, Inline::Emph(_))),
        "孤立的开标签不应产生斜体: {:?}",
        v
    );
}

/// 换行按钮写下的硬换行标签：四种写法都归一成 Break，且标签本身必须被吃掉（不留残字）。
#[test]
fn inline_br_tag_is_hard_break() {
    for tag in ["<br>", "<br/>", "<br />", "</br>", "<BR>", "<Br />"] {
        let v = parse_inline(&format!("上文{tag}下文"));
        assert_eq!(
            v,
            vec![
                Inline::Text("上文".into()),
                Inline::Break,
                Inline::Text("下文".into())
            ],
            "{tag} 应切成一次硬换行: {v:?}"
        );
    }
}

/// `<br />` 必须整体吃掉，不能被四字符前缀 `<br>` 抢走后留下「 />」。
#[test]
fn inline_br_long_tag_wins_over_prefix() {
    let v = parse_inline("a<br />b");
    assert!(
        !v.iter()
            .any(|i| matches!(i, Inline::Text(t) if t.contains('/'))),
        "长标签被前缀截断了: {v:?}"
    );
    assert_eq!(
        v,
        vec![
            Inline::Text("a".into()),
            Inline::Break,
            Inline::Text("b".into())
        ],
        "长标签应只产一次换行: {v:?}"
    );
}

/// 表本身的定值约束：长度降序 + 互不为前缀。第二条是「任何顺序都对」这个说法的
/// 唯一凭据，将来往表里加写法时若出现前缀关系，这条必须先红，而不是让解析悄悄截标签。
#[test]
fn break_tags_sorted_and_prefix_free() {
    for w in BREAK_TAGS.windows(2) {
        assert!(
            w[0].chars().count() >= w[1].chars().count(),
            "BREAK_TAGS 未按长度降序: {BREAK_TAGS:?}"
        );
    }
    for a in BREAK_TAGS {
        for b in BREAK_TAGS {
            assert!(
                a == b || !b.to_ascii_lowercase().starts_with(&a.to_ascii_lowercase()),
                "「{a}」是「{b}」的前缀，必须把长的排在前面"
            );
        }
    }
}

/// 硬换行标签与 `\n` 软换行各自独立成一次 Break，互不吞并。
#[test]
fn inline_br_and_soft_break_coexist() {
    assert_eq!(
        parse_inline("a<br>\nb"),
        vec![
            Inline::Text("a".into()),
            Inline::Break,
            Inline::Break,
            Inline::Text("b".into())
        ],
    );
}

/// 行内代码里的 `<br>` 是字面文本，不能被换行规则吃掉（反引号规则必须排在标签规则之前）。
#[test]
fn inline_br_inside_code_stays_literal() {
    let v = parse_inline("写法 `<br>` 即可");
    assert_eq!(
        v,
        vec![
            Inline::Text("写法 ".into()),
            Inline::Code("<br>".into()),
            Inline::Text(" 即可".into())
        ],
        "代码块内的标签应保持原样: {v:?}"
    );
}

/// 表格单元格是行内解析：`<br>` 要能在单元格里成立（换行按钮对表格生效的前提）。
#[test]
fn inline_br_in_table_cell() {
    let b = parse("| A | B |\n| --- | --- |\n| 第一行<br>第二行 | x |\n");
    let table = b
        .iter()
        .find_map(|x| match x {
            Block::Table { rows, .. } => Some(rows),
            _ => None,
        })
        .expect("应解析出表格");
    let cell = &table[0][0];
    assert!(
        cell.iter().any(|i| matches!(i, Inline::Break)),
        "单元格内应有硬换行: {cell:?}"
    );
}

/// 段落同理（列表项也走行内解析）。
#[test]
fn inline_br_in_paragraph_and_list_item() {
    let b = parse("第一行<br>第二行\n\n- 甲<br>乙\n");
    assert!(
        b.iter().any(|x| matches!(
            x,
            Block::Paragraph { content, .. }
                if content.iter().any(|i| matches!(i, Inline::Break))
        )),
        "段落内应有硬换行: {b:?}"
    );
    assert!(
        b.iter().any(|x| matches!(
            x,
            Block::List { items, .. }
                if items.iter().any(|ListItem { content, .. }| {
                    content.iter().any(|i| matches!(i, Inline::Break))
                })
        )),
        "列表项内应有硬换行: {b:?}"
    );
}

/// 单元格草稿用的 `inline_cell_source` 必须把换行留成 `<br>`，其余与 `inline_plain` 一致。
#[test]
fn cell_source_keeps_break() {
    // 逐例给死期望值：换行→`<br>`，空格（真格里本来就有的）保持不变。
    let cases = [
        ("甲<br>乙", "甲 乙", "甲<br>乙"),
        ("**粗**普通<br>斜", "粗普通 斜", "粗普通<br>斜"),
        ("无换行文字", "无换行文字", "无换行文字"),
        ("[标签](http://x)<br>后", "标签 后", "标签<br>后"),
        ("甲 乙<br>丙", "甲 乙 丙", "甲 乙<br>丙"),
    ];
    for (src, plain, cell) in cases {
        let v = parse_inline(src);
        assert_eq!(inline_plain(&v), plain, "inline_plain({src:?})");
        assert_eq!(inline_cell_source(&v), cell, "inline_cell_source({src:?})");
    }
    // 未闭合的 `<br` 不是标签，两个口径都应原样留着
    let v = parse_inline("甲<br乙");
    assert_eq!(inline_plain(&v), "甲<br乙");
    assert_eq!(inline_cell_source(&v), "甲<br乙");
}

/// 内嵌 HTML 的 `<span>`：标签原文留在树里（导出原样写回），正文继续按行内规则解析，
/// 纯文本口径不含标签、单元格草稿口径必须含标签。
#[test]
fn inline_span_keeps_tag_and_content() {
    let src = r#"前<span style="color:red; font-size:18px">红色大号</span>后"#;
    let v = parse_inline(src);
    let Inline::Span { tag, content } = &v[1] else {
        panic!("第 2 个节点应是 Span: {v:?}");
    };
    assert_eq!(tag, r#"<span style="color:red; font-size:18px">"#);
    assert_eq!(content, &[Inline::Text("红色大号".to_string())]);
    assert_eq!(inline_plain(&v), "前红色大号后");
    assert_eq!(
        inline_cell_source(&v),
        src,
        "草稿必须留住标签，否则写回就把样式摊平了"
    );
    // 大小写、单引号都认；内部的行内语法继续解析成节点。
    let v = parse_inline("<SPAN style='color:red'>粗**体**</SPAN>");
    let Inline::Span { tag, content } = &v[0] else {
        panic!("大写 SPAN 也应识别: {v:?}");
    };
    assert_eq!(tag, "<SPAN style='color:red'>");
    assert_eq!(content.len(), 2, "正文与加粗应是两个节点: {content:?}");
    assert!(matches!(content[1], Inline::Strong(_)), "{content:?}");
    // 未闭合不算标签，原样当文字（与 <u>/<em> 同规则）
    let loose = r#"未闭合<span style="color:red">正文"#;
    assert_eq!(inline_plain(&parse_inline(loose)), loose);
    assert_eq!(inline_cell_source(&parse_inline(loose)), loose);
    // 名字后必须是空白或 `>`：`<spanx …>` 不是 span
    let near = r#"<spanx style="color:red">a</spanx>"#;
    assert_eq!(inline_plain(&parse_inline(near)), near);
    // 反引号里的字面标签不算语法
    let code = r#"`<span style="color:red">x</span>`"#;
    assert_eq!(
        inline_plain(&parse_inline(code)),
        r#"<span style="color:red">x</span>"#
    );
}

/// 标题 / 列表项 / 表格单元格的编辑缓冲必须带反引号：编辑态要据此画行内
/// 代码芯片，并在光标落到代码正文首字之前时露出反引号（部分源码模式）。
#[test]
fn cell_source_keeps_inline_code_markers() {
    for (src, cell) in [
        ("前`code`后", "前`code`后"),
        ("``a`b``", "``a`b``"),
        ("`` `a` ``", "`` `a` ``"),
    ] {
        let v = parse_inline(src);
        assert_eq!(
            inline_cell_source(&v),
            cell,
            "单元格/列表编辑缓冲应保留行内代码反引号: {src:?}"
        );
        assert_eq!(
            parse_inline(&inline_cell_source(&v)),
            v,
            "往返后行内树不应变化: {src:?}"
        );
    }
}

/// 嵌套 span 按最内层配对：字体颜色会在已着色的字上再套一层，
/// 若按第一个 `</span>` 收尾，内层标签就会露进所见文本。
#[test]
fn nested_spans_pair_innermost_close() {
    let src = r#"<span style="color:red">甲<span style="color:blue">乙</span>丙</span>"#;
    let v = parse_inline(src);
    assert_eq!(inline_plain(&v), "甲乙丙");
    assert_eq!(inline_cell_source(&v), src);
    let Inline::Span { content, .. } = &v[0] else {
        panic!("外层应是 Span: {v:?}");
    };
    assert_eq!(content.len(), 3, "内层 Span 应是一个节点: {content:?}");
    assert!(matches!(content[1], Inline::Span { .. }));
    // 大小写混写同样配对
    let mixed = r#"<SPAN style=color:red>甲<span style=color:blue>乙</SPAN>丙</span>"#;
    assert_eq!(inline_plain(&parse_inline(mixed)), "甲乙丙");
    // 内层没闭合时不能把第一个 `</span>` 当外层配对（否则吞掉半截标签）
    let loose = r#"<span style=color:red>甲<span style=color:blue>乙</span>"#;
    assert!(
        inline_plain(&parse_inline(loose)).starts_with("<span style=color:red>"),
        "外层没配对就应原样留在正文里"
    );
}

/// `<hr>` 等价于 `---`：整行就是一枚标签才算，嵌在句中的仍当文字。
#[test]
fn hr_tag_is_a_rule() {
    for tag in [
        "<hr />", "<hr/>", "</hr>", "<hr>", "<HR>", "  <hr>  ", "<Hr />",
    ] {
        assert!(is_rule(tag), "{tag} 应算分割线");
    }
    for other in [
        "<hr",
        "文字<hr>",
        "<hr>文字",
        "<hrx>",
        "<hr></hr>",
        "",
        "--",
    ] {
        assert!(!is_rule(other), "{other} 不该算分割线");
    }
    let b = parse("上\n\n<hr>\n\n下");
    let Block::Rule { source } = &b[2] else {
        panic!("中间那块应是 Rule: {b:?}");
    };
    assert_eq!(source.as_str(), "<hr>", "源码要原样保留用户写的标签");
    // 句中写法不进块级判定，留在段落里当文字
    let b = parse("甲<hr>乙");
    assert!(
        b.iter().all(|x| !matches!(x, Block::Rule { .. })),
        "句中 <hr> 不该变成块: {b:?}"
    );
}

/// `is_rule` 开头那条长度短路是给热路径用的：表里最长的标签（含缩进）必须仍在
/// 上限之内，否则将来加写法会静默失效——这条测试就是拦住那一天的。
#[test]
fn hr_tags_fit_the_is_rule_length_guard() {
    let longest = HR_TAGS.iter().map(|h| h.len()).max().unwrap();
    assert!(
        longest + 8 <= 16,
        "HR_TAGS 最长 {longest} 字节，加上缩进会超出 is_rule 的 16 字节短路"
    );
    for h in HR_TAGS {
        assert!(is_hr_tag(h), "{h} 应自认");
        assert!(is_hr_tag(&format!("  {h}")), "{h} 带缩进也应算分割线");
    }
}

/// 内嵌 HTML 的 `<div>`：整段成一个盒子块，源码无损、正文按行内规则解析。
#[test]
fn div_block_parses() {
    let src = r#"<div style="background:#eee; padding:10px">灰色背景提示框</div>"#;
    let b = parse(src);
    let Block::Div {
        tag,
        content,
        source,
    } = &b[0]
    else {
        panic!("首块应是 Div: {b:?}");
    };
    assert_eq!(tag, r#"<div style="background:#eee; padding:10px">"#);
    assert_eq!(source.as_str(), src);
    assert_eq!(inline_plain(content), "灰色背景提示框");
    assert_eq!(b[0].plain(), "灰色背景提示框");
    // 跨行写法：整段属于一个块，行与行之间按硬换行进树，源码无损往返。
    let src = "<div style=\"background:#eee\">\n提示 **粗**\n第二行\n</div>";
    let b = parse(&format!("{src}\n\n后文"));
    assert_eq!(b.len(), 3, "div 应吞掉整段连续非空行: {b:?}");
    let Block::Div {
        content, source, ..
    } = &b[0]
    else {
        panic!("首块应是 Div: {b:?}");
    };
    assert_eq!(source.as_str(), src);
    assert_eq!(inline_plain(content), "提示 粗 第二行");
    assert!(
        content.iter().any(|i| matches!(i, Inline::Break)),
        "跨行正文应含硬换行: {content:?}"
    );
    // div 内部的行内标签同样要解析
    let b = parse(r#"<div style="padding:4px">前<span style="color:red">红</span>后</div>"#);
    let Block::Div { content, .. } = &b[0] else {
        panic!("首块应是 Div: {b:?}");
    };
    assert!(
        content.iter().any(|i| matches!(i, Inline::Span { .. })),
        "div 内部应有 Span: {content:?}"
    );
    // 没闭合、或闭合在空行之后：不认作 div，原样是段落
    for src in [
        r#"<div style="x">正文"#,
        "<div style=\"x\">正文\n\n下一段\n</div>",
        "<divider style=\"x\">正文</divider>",
    ] {
        let b = parse(src);
        assert!(
            matches!(&b[0], Block::Paragraph { .. }),
            "{src:?} 不该变成 Div: {b:?}"
        );
        assert!(b.iter().all(|x| !matches!(x, Block::Div { .. })), "{b:?}");
    }
}

/// 警告框：`> [!WARNING]` 起的连续引用行是一个 Div，不是一堆 Quote；
/// 源码仍逐字保留，行内标记与换行照常进树。
#[test]
fn warning_callout_parses_and_roundtrips() {
    let src = "> [!WARNING]\n> 磁盘 **快满** 了\n> 第二行";
    let b = parse(src);
    assert_eq!(b.len(), 1, "整个警告框应是一个块: {b:?}");
    let Block::Div {
        tag,
        content,
        source,
    } = &b[0]
    else {
        panic!("警告框应用 Div 承载: {b:?}");
    };
    assert!(is_warning_callout(tag), "tag 应能被渲染/导出认领: {tag}");
    assert_eq!(source.as_str(), src);
    assert_eq!(
        b.iter().map(|x| x.source()).collect::<Vec<_>>().join("\n"),
        src,
        "源码必须无损往返"
    );
    assert_eq!(b[0].plain(), "磁盘 快满 了 第二行");
    assert!(
        content.iter().any(|i| matches!(i, Inline::Break)),
        "多行正文应含换行: {content:?}"
    );
}

/// 下拉里的五种语义各有 marker / tag / 标题，解析后源码无损往返。
#[test]
fn all_callout_kinds_parse_roundtrip_and_keep_titles() {
    for kind in CalloutKind::ALL {
        let src = format!("> {} 正文 **加粗**\n> 第二行", kind.marker());
        let blocks = parse(&src);
        assert_eq!(blocks.len(), 1, "{kind:?} 应是一个块: {blocks:?}");
        let Block::Div { tag, .. } = &blocks[0] else {
            panic!("{kind:?} 应用 Div 承载: {blocks:?}");
        };
        assert_eq!(callout_kind(tag), Some(kind), "{kind:?} 的 tag 不对: {tag}");
        assert_eq!(blocks[0].source(), src);
        assert_eq!(blocks[0].plain(), "正文 加粗 第二行");
    }
    let mut titles: Vec<_> = CalloutKind::ALL.iter().map(|k| k.title()).collect();
    titles.sort_unstable();
    titles.dedup();
    assert_eq!(titles.len(), 5, "五项标题不能重名: {titles:?}");
}

/// 标记大小写不敏感；普通引用不受影响，标记行后写的文字算正文。
#[test]
fn warning_marker_is_case_insensitive_and_scoped() {
    let b = parse("> [!warning] 当心\n> 正文\n\n> 普通引用");
    assert_eq!(b.len(), 3, "空行会把警告框与普通引用分开: {b:?}");
    assert!(matches!(&b[0], Block::Div { tag, .. } if is_warning_callout(tag)));
    assert_eq!(b[0].plain(), "当心 正文");
    assert!(matches!(&b[2], Block::Quote { .. }));
    // 提示框与警告框共用同一套引用行收集，只换 tag/图标语义。
    let b = parse("> [!TIP]\n> 用 **Cmd+P** 打开命令面板");
    assert!(matches!(&b[0], Block::Div { tag, .. } if callout_kind(tag) == Some(CalloutKind::Tip)));
    assert_eq!(b[0].plain(), "用 Cmd+P 打开命令面板");
    // 不在行首、或没有 `>` 前缀时不当警告框。
    for src in ["文字 > [!WARNING]", "[!WARNING]", "> 引用 [!WARNING]"] {
        let b = parse(src);
        assert!(
            b.iter().all(|x| !matches!(x, Block::Div { .. })),
            "{src:?} 不该变成警告框: {b:?}"
        );
    }
}

#[test]
fn inline_styles() {
    let v = parse_inline("**粗** *斜* `码` #双链 $x^2$ [链接](https://e.com)");
    assert!(v.iter().any(|i| matches!(i, Inline::Strong(_))));
    assert!(v.iter().any(|i| matches!(i, Inline::Emph(_))));
    assert!(v.iter().any(|i| matches!(i, Inline::Code(_))));
    assert!(v.iter().any(|i| matches!(i, Inline::Wiki(_))));
    assert!(v.iter().any(|i| matches!(i, Inline::Math(_))));
    assert!(v.iter().any(|i| matches!(i, Inline::Link { .. })));
}

/// 图片宽度属性 `{width=300}`：解析出宽度（拖动缩放写回就靠它）。
#[test]
fn image_width_attr() {
    let v = parse_inline("![a](imgs/a.png){width=300}");
    assert!(
        matches!(
            &v[0],
            Inline::Image {
                width: Some(300),
                ..
            }
        ),
        "{v:?}"
    );
    let v = parse_inline("![a](imgs/a.png){ width=240 }");
    assert!(
        matches!(
            &v[0],
            Inline::Image {
                width: Some(240),
                ..
            }
        ),
        "{v:?}"
    );
    // 没有属性时保持 None，图片后面的普通文字不受影响。
    let v = parse_inline("![a](imgs/a.png) 后面 {正常文字}");
    assert!(matches!(&v[0], Inline::Image { width: None, .. }), "{v:?}");
    assert!(v.iter().any(|i| matches!(i, Inline::Text(_))));
}

#[test]
fn list_task_and_table() {
    let b = parse("- [x] 完成\n- [ ] 待办\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n");
    assert!(b.iter().any(|x| matches!(
        x,
        Block::List { items, .. }
            if items.iter().any(|item| item.checked == Some(true))
    )));
    assert!(b.iter().any(|x| matches!(x, Block::Table { .. })));
}

#[test]
fn architecture_fence_parses_as_native_diagram() {
    let b = parse(
        "```architecture\n@node n0 0 0 168 64 rounded 客户端\n@node n1 240 0 168 64 rect 服务\n@edge n0 n1\n```\n",
    );
    assert!(b.iter().any(|x| matches!(
        x,
        Block::Diagram {
            kind: DiagramKind::Architecture,
            ..
        }
    )));
    assert_eq!(
        b.first().unwrap().source(),
        "```architecture\n@node n0 0 0 168 64 rounded 客户端\n@node n1 240 0 168 64 rect 服务\n@edge n0 n1\n```"
    );
}

#[test]
fn fenced_code_and_diagram() {
    let b = parse("```rust\nfn main() {}\n```\n\n```mermaid\ngraph LR\nA[X] --> B[Y]\n```\n");
    assert!(
        b.iter()
            .any(|x| matches!(x, Block::Code { lang, .. } if lang == "rust"))
    );
    assert!(b.iter().any(|x| matches!(
        x,
        Block::Diagram {
            kind: DiagramKind::Mermaid,
            ..
        }
    )));
}

/// 引用里的围栏代码块：`> ```lang` 起、`> ``` ` 止，正文去掉引用前缀，
/// 源码保留每行的 `>` 前缀，写回后仍是引用内的代码块。
#[test]
fn quoted_fenced_code() {
    let src = "> 前言\n> ```rust\n> fn main() {}\n> \n> println!(\"hi\");\n> ```\n> 后记\n";
    let b = parse(src);
    let code = b
        .iter()
        .find_map(|x| match x {
            Block::Code {
                lang, code, quote, ..
            } => Some((lang.clone(), code.clone(), *quote)),
            _ => None,
        })
        .expect("应解析出引用内的代码块");
    assert_eq!(code.0, "rust");
    assert_eq!(code.1, "fn main() {}\n\nprintln!(\"hi\");");
    assert_eq!(code.2, 1, "引用层级应为 1");
    // 代码块前后的引用段落仍然存在，代码块没有被拆成多行引用文字。
    assert_eq!(
        b.iter()
            .filter(|x| matches!(x, Block::Quote { .. }))
            .count(),
        2
    );
    let block_src = b
        .iter()
        .find(|x| matches!(x, Block::Code { .. }))
        .unwrap()
        .source()
        .to_string();
    assert_eq!(
        block_src,
        "> ```rust\n> fn main() {}\n> \n> println!(\"hi\");\n> ```"
    );
    // 源码写回（文档 source 由各块 source 用 \n 连接）能往返。
    assert_eq!(
        b.iter().map(|x| x.source()).collect::<Vec<_>>().join("\n"),
        src
    );
}

#[test]
fn front_matter_and_toc() {
    let b = parse("---\ntitle: T\n---\n\n[TOC]\n\n# H\n");
    assert!(matches!(b[0], Block::FrontMatter { .. }));
    assert!(b.iter().any(|x| matches!(x, Block::Toc { .. })));
}

#[test]
fn soft_break() {
    let v = parse_inline("第一行\n第二行");
    assert!(v.iter().any(|i| matches!(i, Inline::Break)));
}

#[test]
fn source_roundtrip() {
    let src = "# H\n\n段落**粗**\n\n- a\n- b\n\n```js\nlet x=1;\n```\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n";
    let blocks = parse(src);
    let joined = blocks
        .iter()
        .map(|b| b.source())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(joined.trim_end(), src.trim_end());
}

/// 复制按钮复制的正是 `Block::Code.code`：纯代码，不含围栏与语言标记。
#[test]
fn code_block_copy_content() {
    let code = parse("```rust\nfn main() {\n    println!(\"hi\");\n}\n```\n")
        .iter()
        .find_map(|b| match b {
            Block::Code { code, .. } => Some(code.clone()),
            _ => None,
        })
        .expect("应解析出代码块");
    assert_eq!(code, "fn main() {\n    println!(\"hi\");\n}");
    assert!(!code.contains("```"));
    assert!(!code.starts_with("rust"));

    let no_lang = parse("```\nalpha\nbeta\n```\n")
        .iter()
        .find_map(|b| match b {
            Block::Code { code, .. } => Some(code.clone()),
            _ => None,
        });
    assert_eq!(no_lang, Some("alpha\nbeta".to_string()));
}

/// 代码组：外层 4 个反引号，内部按 ```lang 分段；源码与标签列表无损往返。
#[test]
fn code_group_parses_languages_and_roundtrips() {
    let src = r#####"````code-group
```java
int a = 1;
```
```python
a = 1
```
````"#####;
    let blocks = parse(src);
    assert_eq!(blocks.len(), 1, "{blocks:?}");
    match &blocks[0] {
        Block::CodeGroup {
            items,
            source,
            quote,
        } => {
            assert_eq!(*quote, 0);
            assert_eq!(items.len(), 2);
            assert_eq!(items[0].lang, "java");
            assert_eq!(items[0].code, "int a = 1;");
            assert_eq!(items[1].lang, "python");
            assert_eq!(items[1].code, "a = 1");
            assert_eq!(source.as_str(), src, "源码应原样保留");
            assert_eq!(code_group_source(items), src, "规范化源码应无损往返");
        }
        other => panic!("应解析为代码组: {other:?}"),
    }
}

/// 空代码的标签也能往返（插入模板后还没输入代码时的状态）。
#[test]
fn code_group_empty_tabs_roundtrip() {
    let items = vec![
        CodeGroupItem {
            lang: "java".to_string(),
            code: String::new(),
        },
        CodeGroupItem {
            lang: "python".to_string(),
            code: String::new(),
        },
    ];
    let src = code_group_source(&items);
    match parse(&src).first() {
        Some(Block::CodeGroup { items: got, .. }) => assert_eq!(got, &items),
        other => panic!("应解析为代码组: {other:?}"),
    }
}

/// 带颜色的下划线：`<u style="text-decoration-color:#EF4444">` 解析为
/// `Inline::Underline { color: Some("#ef4444") }`，纯文本与字节版 plain 都只数
/// 正文；`<ul>` 之类不是下划线标签，不能误判。
#[test]
fn inline_underline_with_color_parses_and_plain_matches() {
    let src = r##"前<u style="text-decoration-color:#EF4444">红字</u>后"##;
    let v = parse_inline(src);
    assert!(
        v.iter().any(|i| matches!(
            i,
            Inline::Underline { color: Some(c), .. } if c == "#ef4444"
        )),
        "应解析出带颜色的 Underline: {v:?}"
    );
    assert_eq!(inline_plain(&v), "前红字后");
    let mut p = String::new();
    plain_inline(src, &mut p);
    assert_eq!(p, "前红字后");

    let ul = parse_inline("<ul>项</ul>");
    assert!(
        !ul.iter().any(|i| matches!(i, Inline::Underline { .. })),
        "<ul> 不能当成下划线标签: {ul:?}"
    );

    assert_eq!(normalize_hex_color("#ABC"), Some("#aabbcc".into()));
    assert_eq!(underline_open_tag("<u>"), Some(None));
    assert_eq!(underline_open_tag("<ul>"), None);
    assert_eq!(
        underline_open_tag(r##"<u style="text-decoration-color: #22c55e; font-weight:700">"##),
        Some(Some("#22c55e".into()))
    );
    assert_eq!(
        underline_open_html(Some("#ef4444")),
        r##"<u style="text-decoration-color:#ef4444">"##
    );
}

/// 多反引号行内代码：内容自身带反引号时用同长度的闭合串包裹，
/// 解析、所见纯文本与源码偏移映射都要一致。
#[test]
fn inline_code_multi_backtick_and_offsets() {
    for (src, code) in [("``a`b``", "a`b"), ("`` `a` ``", "`a`")] {
        let v = parse_inline(src);
        assert!(
            matches!(v.as_slice(), [Inline::Code(t)] if t == code),
            "{src} 应解析成单个行内代码：{v:?}"
        );
        assert_eq!(inline_plain(&v), code, "{src} 所见文本");
        let mut scanned = String::new();
        plain_inline(src, &mut scanned);
        assert_eq!(scanned, code, "{src} 纯文本扫描");
    }
    let src = "甲**粗**`码`乙";
    let (plain, offsets) = plain_inline_offsets(src);
    assert_eq!(plain, "甲粗码乙");
    let src_chars: Vec<char> = src.chars().collect();
    for (plain_ch, byte_off) in plain.chars().zip(offsets.iter()) {
        let at = src[..*byte_off].chars().count();
        assert_eq!(
            src_chars[at], plain_ch,
            "所见字符 {plain_ch:?} 应映射到源码里的同一字符"
        );
    }
}

#[test]
fn live_table_table_plus_meta_line_is_one_block() {
    let src = "\
| 任务名称 | 项目 | 状态 |
| :--- | :--- | :---: |
| 任务 A | Markd | 进行中 |
| 任务 B | 官网 | 待办 |
^ live-table template=task source=inline refresh=manual
";
    let blocks = parse(src);
    let non_blank: Vec<&Block> = blocks
        .iter()
        .filter(|b| !matches!(b, Block::Blank { .. }))
        .collect();
    assert_eq!(non_blank.len(), 1, "{blocks:#?}");
    match non_blank[0] {
        Block::LiveTable {
            head,
            rows,
            meta,
            source,
            ..
        } => {
            assert_eq!(head.len(), 3);
            assert_eq!(rows.len(), 2);
            assert_eq!(
                meta,
                "^ live-table template=task source=inline refresh=manual"
            );
            assert_eq!(source.as_str(), src.trim_end());
            assert_eq!(
                blocks[0].plain(),
                "任务名称 项目 状态 任务 A Markd 进行中 任务 B 官网 待办"
            );
        }
        other => panic!("应解析成活表块：{other:?}"),
    }
    // 共享源码路径同样识别成活表，且行内树在解析后补齐。
    let shared_text = std::sync::Arc::new(SharedText::from_string(src.to_string()));
    let shared = parse_with_inner(shared_text.as_str(), 1, true, Some(&shared_text));
    assert!(matches!(
        shared.first(),
        Some(b @ Block::LiveTable { .. }) if b.needs_inline()
    ));
    // 共享源码的活表在补全前也能直接由源码剥离出纯文本。
    assert_eq!(
        shared[0].plain(),
        "任务名称 项目 状态 任务 A Markd 进行中 任务 B 官网 待办"
    );
}

#[test]
fn table_without_meta_line_stays_plain_table() {
    let src = "| A | B |\n|---|---|\n| 1 | 2 |\n";
    let blocks = parse(src);
    assert!(
        matches!(blocks.first(), Some(Block::Table { .. })),
        "{blocks:#?}"
    );
    assert!(
        blocks
            .iter()
            .all(|b| matches!(b, Block::Table { .. } | Block::Blank { .. }))
    );
}

#[test]
fn meta_line_after_blank_line_does_not_bind_table() {
    let src = "\
| A | B |
|---|---|
| 1 | 2 |

^ live-table template=cus source=inline refresh=manual
";
    let blocks = parse(src);
    assert!(blocks.iter().any(|b| matches!(b, Block::Table { .. })));
    assert!(!blocks.iter().any(|b| matches!(b, Block::LiveTable { .. })));
    assert!(
        blocks
            .iter()
            .any(|b| b.source().starts_with("^ live-table"))
    );
}

#[test]
fn legacy_livetable_fence_parses_as_live_table_block() {
    let src = "```livetable\n{\"template\":\"task\",\"rows\":[]}\n```\n";
    let blocks = parse(src);
    assert!(
        matches!(blocks.first(), Some(Block::LiveTable { source, .. }) if source.as_str().starts_with("```livetable")),
        "{blocks:#?}"
    );
}

#[test]
fn hash_tags_parse_color_suffix_and_plain_text() {
    let v = parse_inline("#重点 #灵感{blue} #纯文字{none} #自定义{#ff8800}");
    let names: Vec<_> = v
        .iter()
        .filter_map(|i| match i {
            Inline::Wiki(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        names,
        vec!["重点", "灵感{blue}", "纯文字{none}", "自定义{#ff8800}"]
    );
    let mut plain = String::new();
    crate::ast::plain_inline("#重点 #灵感{blue}", &mut plain);
    assert_eq!(plain, "#重点 #灵感", "颜色后缀不算所见文本");
}

#[test]
fn hash_tag_requires_boundary_and_stops_at_punctuation() {
    // `C#`、URL 锚点、行内代码中的井号都不是标签；标签遇到标点结束，后面的正文保留。
    let v = parse_inline("C# http://a#b `#代码` #标签，后面");
    let wiki = v.iter().filter(|i| matches!(i, Inline::Wiki(_))).count();
    assert_eq!(wiki, 1, "只有独立井号是标签: {v:?}");
    let mut plain = String::new();
    crate::ast::plain_inline("C# http://a#b `#代码` #标签，后面", &mut plain);
    assert_eq!(plain, "C# http://a#b #代码 #标签，后面");
}

#[test]
fn wiki_spans_and_sanitize_for_hash_tags() {
    let chars: Vec<char> = "前 #标签{blue} 后 #第二".chars().collect();
    let sp = crate::ast::wiki_spans(&chars);
    assert_eq!(sp.len(), 2);
    assert_eq!(
        &chars[sp[0].content_start..sp[0].content_end]
            .iter()
            .collect::<String>(),
        "标签"
    );
    assert_eq!(
        &chars[sp[0].content_end..sp[0].end]
            .iter()
            .collect::<String>(),
        "{blue}"
    );
    assert_eq!(
        crate::ast::sanitize_tag_body("  重点 内容！#x "),
        "重点-内容-x"
    );
}

/// `<sup>` / `<sub>` 解析为独立行内节点，源码往返无损，纯文本只剩正文。
#[test]
fn superscript_and_subscript_parse_plain_and_roundtrip() {
    let src = "H<sub>2</sub>O 与 x<sup>2</sup>";
    let blocks = parse(src);
    let block = blocks.first().expect("应解析出段落");
    assert_eq!(block.plain(), "H2O 与 x2");
    assert_eq!(block.source(), src);
    assert!(matches!(
        block,
        Block::Paragraph { content, .. }
            if matches!(content.as_slice(), [Inline::Text(_), Inline::Sub(_), Inline::Text(_), Inline::Sup(_), ..])
    ));
}

/// Pandoc table_captions：`: 标题` 与 `Table: 标题` 都能归属到表格，
/// 标题保留在源码里无损往返，纯文本把标题放在最前。
#[test]
fn table_caption_pandoc_forms_parse_roundtrip_and_plain() {
    let src = ": 核心 模块 交付进度\n\n| A | B |\n|---|---|\n| 1 | 2 |";
    let blocks = parse(src);
    assert!(
        matches!(blocks.first(), Some(Block::Table { caption, .. }) if caption == "核心 模块 交付进度"),
        "{blocks:#?}"
    );
    assert_eq!(blocks[0].source(), src);
    assert!(blocks[0].plain().starts_with("核心 模块 交付进度 "));

    let alt = "Table: 另一种写法\n| A | B |\n|---|---|\n| 1 | 2 |\n";
    let blocks = parse(alt);
    assert!(
        matches!(blocks.first(), Some(Block::Table { caption, .. }) if caption == "另一种写法"),
        "{blocks:#?}"
    );
    assert_eq!(blocks[0].source().trim_end(), alt.trim_end());

    // 冒号后没有空白、标题为空时都不当作标题行，仍按普通段落处理。
    assert!(table_caption_line(":没有空格").is_none());
    assert!(table_caption_line(":   ").is_none());
    assert!(table_caption_line("Table:没有空格").is_none());
    assert_eq!(table_caption_line(":  标题  "), Some("标题".to_string()));
}

/// 表格标题紧贴上一段（中间没有空行）时，段落不能把 `: 标题` 行吞掉；
/// 保存后重新解析仍应归属到下方表格，否则重开文档标题就会失效。
#[test]
fn table_caption_directly_after_paragraph_stays_with_table() {
    let src = "上一段正文\n: 表1-1 this is title\n\n| A | B |\n| --- | --- |\n| 1 | 2 |";
    let blocks = parse(src);
    assert_eq!(blocks.len(), 2, "{blocks:#?}");
    assert!(matches!(&blocks[0], Block::Paragraph { .. }), "{blocks:#?}");
    assert!(
        matches!(&blocks[1], Block::Table { caption, .. } if caption == "表1-1 this is title"),
        "{blocks:#?}"
    );
    assert_eq!(
        blocks[1].source(),
        ": 表1-1 this is title\n\n| A | B |\n| --- | --- |\n| 1 | 2 |"
    );

    // 冒号开头但不是合法标题（未跟表格）仍属于普通段落文字。
    let plain = parse("上一段正文\n: 不是标题\n\n后继段落");
    assert_eq!(plain.len(), 3, "{plain:#?}");
    assert!(matches!(&plain[0], Block::Paragraph { .. }), "{plain:#?}");
    assert_eq!(plain[0].plain(), "上一段正文 : 不是标题");
}

/// 分隔行连字符数量 → 列宽权重：默认等宽返回 None；不等时按 `-` 数量作为比例。
#[test]
fn table_width_weights_from_separator_dashes() {
    assert_eq!(
        table_width_weights("| A | B |\n| :--- | :--- |\n| 1 | 2 |"),
        None,
        "等宽默认表格不应被当成自定义列宽"
    );
    assert_eq!(
        table_width_weights("| A | B |\n| :------ | ---: |\n| 1 | 2 |"),
        Some(vec![48.0, 24.0]),
        "按分隔行每格连字符数量还原列宽比例"
    );
    assert_eq!(
        table_width_weights(": 标题\n\n| A | B |\n| :----: | :--- |\n| 1 | 2 |"),
        Some(vec![32.0, 24.0]),
        "带 Pandoc 标题的表格同样能识别列宽权重"
    );
    // 对齐标记 `:` 不参与计数；单列表格没有可拖的分隔线，不返回权重。
    assert_eq!(table_width_weights("| A |\n| :-------: |\n| 1 |"), None);
}

/// 共享源码（行内树尚未构建）时的行内代码区间必须与普通解析路径一致，
/// 且下标按 plain（所见文本）而不是源码字符位置；否则快捷栏会把代码后方
/// 的普通文字误判成代码，或漏掉真正的行内代码。
#[test]
fn shared_inline_code_ranges_match_owned() {
    let cases = [
        "前文 **加粗** `code_here` 后文",
        "# 标题 **粗** 与 `heading_code` 结尾",
        "- 列表 **粗** 与 `list_code` 结尾",
        "> 引用 **粗** 与 `quote_code` 结束",
        "普通 `a` 和 **粗** 和 `` `b` `` 尾",
        "| 列 A | 列 B |\n|---|---|\n| `x` | **y** |\n",
    ];
    for src in cases {
        let owned = parse(src);
        let shared_text = std::sync::Arc::new(SharedText::from_string(src.to_string()));
        let shared = parse_with_inner(shared_text.as_str(), 1, true, Some(&shared_text));
        assert!(
            shared.iter().any(|b| b.needs_inline()),
            "夹具应以共享源码模式解析：{src}"
        );
        assert_eq!(shared.len(), owned.len(), "块数不同：{src}");
        for (i, (s, o)) in shared.iter().zip(&owned).enumerate() {
            assert_eq!(
                s.inline_code_ranges(),
                o.inline_code_ranges(),
                "第 {i} 块行内代码区间与普通路径不一致：{src}"
            );
            let ranges = s.inline_code_ranges();
            for &(a, z) in &ranges {
                let plain: Vec<char> = s.plain().chars().collect();
                assert!(z <= plain.len(), "区间越界：{src} {ranges:?}");
                let hit: String = plain[a..z].iter().collect();
                assert!(!hit.is_empty(), "空行内代码区间：{src}");
            }
        }
    }
}

/// `<figure style="text-align: …">` 图片容器：解析出图片、对齐与图注，源码无损往返。
#[test]
fn figure_block_parses_align_caption_and_roundtrips() {
    let src = "<figure style=\"text-align: left\">\n<img src=\"a.png\" alt=\"架构图\" width=\"320\" />\n<figcaption>图 1：说明 &amp; 注释</figcaption>\n</figure>";
    let blocks = parse(src);
    assert_eq!(blocks.len(), 1, "{blocks:?}");
    let Block::Div { tag, .. } = &blocks[0] else {
        panic!("figure 应复用 Block::Div 承载：{:?}", blocks[0]);
    };
    assert!(is_figure_tag(tag), "{tag}");
    assert_eq!(blocks[0].source(), src, "源码必须无损往返");
    let info = figure_info(blocks[0].source()).expect("解析 figure 失败");
    assert_eq!(info.url, "a.png");
    assert_eq!(info.alt, "架构图");
    assert_eq!(info.width, Some(320));
    assert_eq!(info.align, Align::Left);
    assert_eq!(info.caption, "图 1：说明 & 注释");
    let plain = blocks[0].plain();
    assert!(
        plain.contains("架构图") && plain.contains("图 1：说明 & 注释"),
        "{plain}"
    );
    // 共享源码（大文档快开）路径走 plain_from_source，口径必须一致。
    let shared_text = std::sync::Arc::new(SharedText::from_string(src.to_string()));
    let shared = parse_with_inner(shared_text.as_str(), 1, true, Some(&shared_text));
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0].plain(), plain);
    assert_eq!(shared[0].source(), src);
}

/// 普通 `<img>` 与未带对齐样式的 figure 都走默认居中。
#[test]
fn figure_default_align_is_center_and_plain_img_stays_paragraph() {
    let src = "<figure>\n<img src=\"b.png\" alt=\"图\" />\n</figure>";
    let blocks = parse(src);
    assert_eq!(blocks.len(), 1);
    let info = figure_info(blocks[0].source()).unwrap();
    assert_eq!(info.align, Align::Center);
    assert_eq!(info.width, None);
    assert!(info.caption.is_empty());

    let blocks = parse("![图](b.png){width=240}");
    assert!(matches!(blocks[0], Block::Paragraph { .. }));
}

/// 单行块级公式 `$$...$$` 只应占一行，不能把后续正文吞进公式。
#[test]
fn single_line_display_math_does_not_swallow_following_paragraph() {
    let src = "$$E = mc^2$$\n\n后续正文";
    let b = parse(src);
    let solid: Vec<_> = b
        .iter()
        .filter(|x| !matches!(x, Block::Blank { .. }))
        .collect();
    assert_eq!(solid.len(), 2, "应拆成公式块 + 段落两块: {b:?}");
    match &b[0] {
        Block::Math { tex, source } => {
            assert_eq!(tex, "E = mc^2");
            assert_eq!(source.as_str(), "$$E = mc^2$$");
        }
        other => panic!("首块应是公式块: {other:?}"),
    }
    assert!(
        matches!(&b[2], Block::Paragraph { content, .. } if content.iter().any(|i| matches!(i, Inline::Text(t) if t.contains("后续正文"))))
    );
    assert!(matches!(&b[1], Block::Blank { .. }));
    assert_eq!(
        b.iter().map(|x| x.source()).collect::<Vec<_>>().join("\n"),
        src
    );

    // 紧接正文（没有空行）也不能被吞
    let b = parse("$$E = mc^2$$\n下一段");
    let solid: Vec<_> = b
        .iter()
        .filter(|x| !matches!(x, Block::Blank { .. }))
        .collect();
    assert_eq!(solid.len(), 2, "单行公式后的正文不应被吞: {b:?}");
    assert!(matches!(b.last(), Some(Block::Paragraph { .. })));
}

/// 多行块级公式与 `\[...\]` 块都能解析并无损往返。
#[test]
fn display_math_multiline_and_latex_bracket_roundtrip() {
    let src = "$$\na = b\nc = d\n$$";
    let b = parse(src);
    let solid: Vec<_> = b
        .iter()
        .filter(|x| !matches!(x, Block::Blank { .. }))
        .collect();
    assert_eq!(solid.len(), 1, "{b:?}");
    match &b[0] {
        Block::Math { tex, source } => {
            assert_eq!(tex, "a = b\nc = d");
            assert_eq!(source.as_str(), src);
        }
        other => panic!("应是公式块: {other:?}"),
    }

    let src = "\\[E = mc^2\\]\n\n后文";
    let b = parse(src);
    let solid: Vec<_> = b
        .iter()
        .filter(|x| !matches!(x, Block::Blank { .. }))
        .collect();
    assert_eq!(solid.len(), 2, "{b:?}");
    match &b[0] {
        Block::Math { tex, source } => {
            assert_eq!(tex, "E = mc^2");
            assert_eq!(source.as_str(), "\\[E = mc^2\\]");
        }
        other => panic!("应是公式块: {other:?}"),
    }

    let src = "\\[\na = b\nc = d\n\\]\n\n后文";
    let b = parse(src);
    let solid: Vec<_> = b
        .iter()
        .filter(|x| !matches!(x, Block::Blank { .. }))
        .collect();
    assert_eq!(solid.len(), 2, "{b:?}");
    match &b[0] {
        Block::Math { tex, source } => {
            assert_eq!(tex, "a = b\nc = d");
            assert_eq!(source.as_str(), "\\[\na = b\nc = d\n\\]");
        }
        other => panic!("应是公式块: {other:?}"),
    }

    // 未闭合的 `\[` 不能吞掉后续正文
    let b = parse("\\[\n普通正文");
    assert!(b.iter().all(|x| !matches!(x, Block::Math { .. })), "{b:?}");
}

/// 金额里的 `$` 不能被误配成行内公式；同一行后面真正的 `$x$` 仍要识别。
#[test]
fn currency_dollars_stay_text_and_later_formula_still_parses() {
    for src in ["价格 $5 和 $10", "从 $100 涨到 $200", "这是 $ 空格 $ 文本"] {
        let v = parse_inline(src);
        assert!(
            !v.iter().any(|i| matches!(i, Inline::Math(_))),
            "{src:?} 不应出现 Math: {v:?}"
        );
        assert_eq!(
            Block::Paragraph {
                content: v,
                source: SourceText::Owned(src.to_string()),
            }
            .plain(),
            src,
            "{src:?} 的纯文本应原样保留美元符号"
        );
    }

    let v = parse_inline("价格 $5 和 $x$ 结束");
    assert!(
        v.iter().any(|i| matches!(i, Inline::Math(t) if t == "x")),
        "真正的 `$x$` 仍应解析: {v:?}"
    );
    assert!(
        v.iter()
            .any(|i| matches!(i, Inline::Text(t) if t.contains("$5"))),
        "金额 `$5` 应保留为文本: {v:?}"
    );
}

/// 行内公式的标准写法、GitHub 变体、`^...^` 与 AI 定界符都能解析成 Inline::Math，
/// 且 source 原样往返、plain 与树一致。
#[test]
fn inline_math_forms_parse_plain_and_roundtrip() {
    let cases = [
        ("前 $x^2$ 后", "x^2"),
        ("前 $$E = mc^2$$ 后", "E = mc^2"),
        ("前 $`x + $y`$ 后", "x + $y"),
        ("^a+b^ 与 H^2^O", "a+b"),
        ("前 \\(x+1\\) 后", "x+1"),
        ("前 \\[x^2\\] 后", "x^2"),
    ];
    for (src, tex) in cases {
        let v = parse_inline(src);
        assert!(
            v.iter().any(|i| matches!(i, Inline::Math(t) if t == tex)),
            "{src:?} 应解析出 Math({tex:?}): {v:?}"
        );
        let block = Block::Paragraph {
            content: v,
            source: SourceText::Owned(src.to_string()),
        };
        assert_eq!(block.source(), src, "源码必须无损往返: {src:?}");
        assert_eq!(
            block.plain(),
            block.plain_from_source(),
            "行内树与源码剥离口径不一致: {src:?}"
        );
    }

    // 行内公式里的普通 `$` 不能被当成第二个行内公式起点
    let v = parse_inline("价格$5");
    assert!(v.iter().all(|i| !matches!(i, Inline::Math(_))), "{v:?}");
}

/// 完整文档混排：公式块、金额文本、行内公式、AI 定界符与普通段落一起往返。
#[test]
fn mixed_math_document_roundtrips_without_swallowing() {
    let src = "开头一段，价格 $5 和 $10，公式 $x^2$。\n\n$$E = mc^2$$\n\n中间段落。\n\n$$\na = b\nc = d\n$$\n\n结尾 \\(y+1\\) 与 ^z^。";
    let b = parse(src);
    assert!(
        b.iter()
            .any(|x| matches!(x, Block::Math { tex, .. } if tex == "E = mc^2"))
    );
    assert!(
        b.iter()
            .any(|x| matches!(x, Block::Math { tex, .. } if tex == "a = b\nc = d"))
    );
    assert_eq!(
        b.iter().map(|x| x.source()).collect::<Vec<_>>().join("\n"),
        src
    );
    // 公式块之外的金额文本保留了 `$`
    let first = b[0].plain();
    assert!(first.contains("$5") && first.contains("$10"), "{first:?}");
    assert!(
        first.contains("x^2"),
        "行内公式纯文本应保留为可读内容: {first:?}"
    );
}

/// 引用里的列表项与代码组：解析后仍属于引用（quote > 0），源码逐行带 `>` 且无损往返。
#[test]
fn quoted_list_and_code_group_parse_and_roundtrip() {
    let src = "> - 第一项\n> - [x] 已完成\n>   - 子项";
    let blocks = parse(src);
    assert_eq!(blocks.len(), 1, "连续引用列表应合成一个块: {blocks:?}");
    match &blocks[0] {
        Block::List { items, .. } => {
            assert_eq!(items.len(), 3, "{items:?}");
            let item = &items[0];
            assert_eq!(item.quote, 1);
            assert_eq!(item.marker, "-");
            assert_eq!(item.indent, 0);
            assert_eq!(inline_plain(&item.content), "第一项");
            assert_eq!(items[1].quote, 1);
            assert_eq!(items[1].checked, Some(true));
            assert_eq!(items[2].quote, 1);
            assert_eq!(items[2].indent, 2, "引用内列表的额外缩进必须保留");
        }
        other => panic!("应解析为引用内列表块: {other:?}"),
    }
    assert_eq!(
        blocks
            .iter()
            .map(|b| b.source())
            .collect::<Vec<_>>()
            .join("\n"),
        src,
        "引用内列表源码应逐行保留 `>`"
    );

    let group_src =
        "> ````code-group\n> ```java\n> int a = 1;\n> ```\n> ```python\n> a = 1\n> ```\n> ````";
    let gb = parse(group_src);
    assert_eq!(gb.len(), 1, "{gb:?}");
    match &gb[0] {
        Block::CodeGroup {
            items,
            source,
            quote,
        } => {
            assert_eq!(*quote, 1);
            assert_eq!(items.len(), 2);
            assert_eq!(items[0].code, "int a = 1;");
            assert_eq!(items[1].code, "a = 1");
            assert_eq!(source.as_str(), group_src);
            assert_eq!(code_group_source_quoted(items, 1), group_src);
        }
        other => panic!("应解析为引用内代码组: {other:?}"),
    }
}

fn clear_range_of(src: &str, needle: &str) -> (usize, usize) {
    let plain = crate::ast::inline_plain(&crate::ast::parse_inline(src));
    let byte = plain.find(needle).expect("待选文字应在所见文本中");
    let a = plain[..byte].chars().count();
    (a, a + needle.chars().count())
}

#[test]
fn clear_inline_format_range_strips_supported_formats() {
    use crate::ast::clear_inline_format_range;
    let src = "**粗体** <em>斜体</em> <u>下划线</u> ~~删除~~ ==高亮== <span style=\"color:#ff0000\">红字</span> <span style=\"background:#ffff00\">黄字</span> `代码` $x^2$";
    let plain = crate::ast::inline_plain(&crate::ast::parse_inline(src));
    let n = plain.chars().count();
    assert_eq!(
        clear_inline_format_range(src, 0, n).unwrap(),
        "粗体 斜体 下划线 删除 高亮 红字 黄字 代码 x^2"
    );
    // 只选中间「斜体」：只剥掉它自己的标签，其余受支持格式保持原样。
    let (a, b) = clear_range_of(src, "斜体");
    let out = clear_inline_format_range(src, a, b).unwrap();
    assert_eq!(
        out,
        "**粗体** 斜体 <u>下划线</u> ~~删除~~ ==高亮== <span style=\"color:#ff0000\">红字</span> <span style=\"background:#ffff00\">黄字</span> `代码` $x^2$"
    );
}

#[test]
fn clear_inline_format_range_preserves_unsupported_formats_outside_selection() {
    use crate::ast::clear_inline_format_range;
    let src = "前**粗体**后 [链接](https://x) 尾";
    let (a, b) = clear_range_of(src, "粗体");
    assert_eq!(
        clear_inline_format_range(src, a, b).unwrap(),
        "前粗体后 [链接](https://x) 尾"
    );
    // 只选中普通文字时，后面的链接不受影响，原源码逐字节保留。
    assert_eq!(clear_inline_format_range(src, 0, 1).unwrap(), src);
}

#[test]
fn clear_inline_format_range_rejects_unsupported_formats_in_selection() {
    use crate::ast::clear_inline_format_range;
    for (src, pick) in [
        ("前<sup>2</sup>后", "2"),
        ("前<sub>x</sub>后", "x"),
        ("前 [链接](https://x) 后", "链接"),
        ("前 <span data-note=\"批注\">批</span> 后", "批"),
        ("前 <span style=\"font-size:20px\">大</span> 后", "大"),
        ("前 ![图](https://x/a.png) 后", "图"),
    ] {
        let (a, b) = clear_range_of(src, pick);
        assert!(
            clear_inline_format_range(src, a, b).is_err(),
            "{src:?} 选中 {pick:?} 应返回不支持"
        );
        // 未选中的其他格式必须原样保留，不能被误报不支持。
        if a > 0 {
            assert_eq!(
                clear_inline_format_range(src, 0, a).unwrap(),
                src,
                "{src:?} 只选普通文字不应变化"
            );
        }
    }
}

#[test]
fn clear_inline_format_range_unwraps_code_and_math_even_for_partial_selection() {
    use crate::ast::clear_inline_format_range;
    assert_eq!(
        clear_inline_format_range("a `bc` d", 3, 4).unwrap(),
        "a bc d"
    );
    assert_eq!(
        clear_inline_format_range("a $x^2$ d", 3, 4).unwrap(),
        "a x^2 d"
    );
    assert_eq!(
        clear_inline_format_range("**<u>粗</u>**", 0, 1).unwrap(),
        "粗"
    );
    assert_eq!(
        clear_inline_format_range("<span style=\"color:red; background:#eee\">红</span>", 0, 1)
            .unwrap(),
        "红"
    );
}

#[test]
fn clear_inline_format_range_skips_hidden_anchors_and_keeps_breaks() {
    use crate::ast::clear_inline_format_range;
    let src = "<a id=\"pin\"></a>甲\n乙";
    let plain = crate::ast::inline_plain(&crate::ast::parse_inline(src));
    assert_eq!(plain, "甲 乙");
    assert_eq!(
        clear_inline_format_range(src, 0, 2).unwrap(),
        "<a id=\"pin\"></a>甲\n乙"
    );
}

/// CommonMark 允许围栏开闭行带 0–3 个前导空格；带反斜杠续行的 shell 代码块
/// 若因缩进退化成段落，三反引号会被行内解析成大片行内代码（洋红色文字）。
#[test]
fn indented_fence_with_backslash_continuation_parses_as_code_block() {
    let src = "  ```bash\nchrome --headless=new --print-to-pdf=output.pdf \\\n  --print-to-pdf-no-header \\\n  --user-style-sheet=print.css \\\n  file:///path/to/rendered.html\n  ```\n";
    let blocks = crate::ast::parse(src);
    assert_eq!(blocks.len(), 2, "应只有代码块和末尾空块：{blocks:?}");
    match &blocks[0] {
        crate::ast::Block::Code { lang, code, .. } => {
            assert_eq!(lang, "bash");
            assert!(code.contains("--print-to-pdf=output.pdf \\"));
            assert!(code.contains("  --print-to-pdf-no-header \\"));
            assert!(code.contains("file:///path/to/rendered.html"));
        }
        other => panic!("缩进围栏应解析为代码块，实际：{other:?}"),
    }
    assert_eq!(blocks[0].source(), src.trim_end_matches('\n'));
    assert_eq!(crate::ast::parse_parallel(src).len(), blocks.len());
}

#[test]
fn fence_indent_limit_is_three_spaces() {
    // 3 空格仍是围栏；4 空格是缩进代码块，不能当围栏。
    let three = "   ```rust\nfn main() {}\n   ```\n";
    assert!(matches!(
        crate::ast::parse(three).first(),
        Some(crate::ast::Block::Code { lang, .. }) if lang == "rust"
    ));
    let four = "    ```rust\n    fn main() {}\n    ```\n";
    assert!(!matches!(
        crate::ast::parse(four).first(),
        Some(crate::ast::Block::Code { lang, .. }) if lang == "rust"
    ));

    // 闭合行同样允许 0–3 空格；4 空格缩进的闭合行仍在代码块正文里。
    let close3 = "```bash\necho hi\n   ```\n";
    assert!(matches!(
        crate::ast::parse(close3).first(),
        Some(crate::ast::Block::Code { code, .. }) if code == "echo hi"
    ));
    let close4 = "```bash\necho hi\n    ```\n";
    assert!(matches!(
        crate::ast::parse(close4).first(),
        Some(crate::ast::Block::Code { code, .. }) if code.contains("    ```")
    ));

    // ~~~ 围栏同样支持缩进。
    let tilde = "  ~~~python\nprint(1)\n  ~~~\n";
    assert!(matches!(
        crate::ast::parse(tilde).first(),
        Some(crate::ast::Block::Code { lang, code, .. }) if lang == "python" && code == "print(1)"
    ));
}

/// 编辑态行内代码区间扫描必须与 `parse_inline` 一样尊重反斜杠转义：
/// `\` 后面的反引号是字面字符，不该被高亮成行内代码片。
#[test]
fn inline_code_full_spans_respect_backslash_escapes() {
    for src in [r"\`a`", r"`a` \`b`", r"`` `a` `` 和 \`b`"] {
        let inlines = parse_inline(src);
        let codes: Vec<String> = inlines
            .iter()
            .filter_map(|i| match i {
                Inline::Code(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        let spans = inline_code_full_spans_in_source(src);
        let span_texts: Vec<String> = spans
            .iter()
            .map(|(_, a, b, _, _)| src.chars().skip(*a).take(b - a).collect())
            .collect();
        assert_eq!(codes, span_texts, "行内代码区间应与渲染态一致：{src}");
    }
    assert_eq!(
        inline_code_full_spans_in_source(r"`a`"),
        vec![(0, 1, 2, 3, crate::inline_code::InlineCodeStyle::Legacy)]
    );
}

/// `plain_inline_offsets` 必须与行内树同口径（含 `[[文档#目标]]` 块引用）：
/// 所见字符对应的源码字节偏移要落在块引用显示文字上，这样套字体颜色/高亮时
/// 选区才能精确映射到源码，不会退回按内容搜索而包错重复词或包进 `[[...]]`。
#[test]
fn plain_inline_offsets_map_block_ref_display_to_its_source_bytes() {
    let cases = [
        ("前缀 [[文档#^blk-1]] 同名 文档", "文档#^blk-1"),
        ("见 [[文档#标题|别名]] 与 别名", "别名"),
        (
            "块 [[ doc # target | Two Words ]] 与 Two Words",
            "Two Words",
        ),
        ("任务 [[文档#^blk]] 文档 [[文档#标题|别名]] 别名", "别名"),
    ];
    for (src, needle) in cases {
        let ast_plain = inline_plain(&parse_inline(src));
        let (mapped, offsets) = crate::ast::plain_inline_offsets(src);
        assert_eq!(
            mapped, ast_plain,
            "plain_inline_offsets({src:?}) 应与行内树一致"
        );
        assert_eq!(offsets.len(), mapped.chars().count());
        // 找最靠后的 needle（第二个/尾部出现的位置）：它必须映射到源码里
        // 同一段文字，而不是前一个块引用里的同名字符。
        let byte_at = src
            .match_indices(needle)
            .last()
            .map(|(b, _)| b)
            .unwrap_or_else(|| panic!("{src:?} 里找不到 {needle:?}"));
        let visible_byte = mapped
            .rfind(needle)
            .unwrap_or_else(|| panic!("{src:?} 的所见文本里找不到 {needle:?}"));
        let visible_idx = mapped[..visible_byte].chars().count();
        assert_eq!(
            offsets[visible_idx], byte_at,
            "{src:?} 的 {needle:?} 应把所见字符映射回源码字节 {byte_at}: offsets={offsets:?}"
        );
    }
}
