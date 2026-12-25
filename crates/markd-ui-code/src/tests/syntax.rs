use super::*;
use egui::text::LayoutSection;

fn section_at(job: &LayoutJob, byte: usize) -> &LayoutSection {
    job.sections
        .iter()
        .find(|s| s.byte_range.start.0 <= byte && byte < s.byte_range.end.0)
        .unwrap_or_else(|| panic!("字节 {byte} 没有对应的着色分段: {job:?}"))
}

fn token_is_colored(job: &LayoutJob, code: &str, tok: &str, default_fg: Color32) -> bool {
    let pos = code.find(tok).expect("token 应在代码里");
    let color = section_at(job, pos).format.color;
    color != default_fg && color != Color32::TRANSPARENT
}

/// 主流语言都必须经 TextMate 语法分词并产生多段着色，且编辑态文本与缓冲区逐字符一致。
#[test]
fn code_highlights_all_supported_languages() {
    let theme = Theme::get(ThemeKind::Dark);
    let default_fg = vscode_default_foreground(ThemeKind::Dark);
    let cases: &[(&str, &str, &[&str])] = &[
        ("rust", "fn main() { let x = 1; }", &["fn", "let", "main"]),
        (
            "python",
            "def foo():\n    return 42",
            &["def", "return", "foo"],
        ),
        ("bash", "echo hi", &["echo"]),
        ("zsh", "if true; then\nfi", &["if", "then", "fi"]),
        ("java", "public class Main {}", &["public", "class", "Main"]),
        ("xml", "<tag attr=\"v\">t</tag>", &["tag"]),
        (
            "go",
            "package main\nfunc run() {}",
            &["package", "func", "run"],
        ),
        ("c", "int main() { return 0; }", &["int", "main", "return"]),
        (
            "c++",
            "int main() { return 0; }",
            &["int", "main", "return"],
        ),
        ("css", "body { color: red; }", &["color"]),
        ("yml", "key: value", &["key"]),
        ("yaml", "key: value", &["key"]),
        ("html", "<div id=\"x\">hi</div>", &["div"]),
        (
            "sql",
            "SELECT * FROM users WHERE id = 1",
            &["SELECT", "FROM", "WHERE"],
        ),
        (
            "vue",
            "<template><div>hi</div></template>",
            &["template", "div"],
        ),
        ("tsx", "const x: number = 1;", &["const", "number"]),
        (
            "dockerfile",
            "FROM rust:1.85\nRUN cargo build",
            &["FROM", "RUN"],
        ),
        ("toml", "[package]\nname = \"markd\"", &["name"]),
    ];
    for &(lang, code, toks) in cases {
        let edit = code_job_edit(code, lang, &theme);
        assert_eq!(edit.text, code, "编辑态文本必须与缓冲区一致: {lang}");
        let job = code_job(code, lang, &theme);
        assert_eq!(job.text, code, "展示态文本必须与源码一致: {lang}");
        assert!(
            job.sections.len() > 1,
            "{lang} 应经 TextMate 语法产生多段高亮: {job:?}"
        );
        for tok in toks {
            assert!(
                token_is_colored(&job, code, tok, default_fg),
                "{lang} 的 `{tok}` 应按 VS Code 配色着色: {job:?}"
            );
        }
    }
}

/// 注释按 VS Code 2026 主题的 `comment` scope 着色：Dark `#8B949E`、Light `#6E7781`。
#[test]
fn code_highlights_comments_with_vscode_comment_colors() {
    let cases: &[(&str, &str, &str)] = &[
        ("rust", "// 注释", "// 注释"),
        ("python", "# 注释", "# 注释"),
        ("bash", "# 注释", "# 注释"),
        ("sql", "-- 注释", "-- 注释"),
        ("html", "<!-- 注释 -->", "<!-- 注释 -->"),
        ("c", "/* 注释 */", "/* 注释 */"),
        ("dockerfile", "# 注释", "# 注释"),
        ("yaml", "# 注释", "# 注释"),
        ("lua", "-- 注释", "-- 注释"),
        ("haskell", "-- 注释", "-- 注释"),
        ("latex", "% 注释", "% 注释"),
        ("matlab", "% 注释", "% 注释"),
        ("ini", "; 注释", "; 注释"),
        ("asm", "; 注释", "; 注释"),
        ("clojure", "; 注释", "; 注释"),
        ("fortran", "! 注释", "! 注释"),
        ("bat", ":: 注释", ":: 注释"),
        ("julia", "# 注释", "# 注释"),
        ("pascal", "{ 注释 }", "{ 注释 }"),
        ("ocaml", "(* 注释 *)", "(* 注释 *)"),
    ];
    for (kind, expected) in [
        (ThemeKind::Dark, Color32::from_rgb(0x8B, 0x94, 0x9E)),
        (ThemeKind::Light, Color32::from_rgb(0x6E, 0x77, 0x81)),
    ] {
        let theme = Theme::get(kind);
        for &(lang, code, comment) in cases {
            let job = code_job(code, lang, &theme);
            let pos = job.text.find(comment).expect("注释应在代码里");
            let color = section_at(&job, pos).format.color;
            assert_eq!(
                color, expected,
                "{lang:?} 的注释应按 VS Code {kind:?} 注释色渲染: {job:?}"
            );
        }
    }
    // 纯文本不应凭空着色：整段只有默认前景色。
    let theme = Theme::get(ThemeKind::Dark);
    let default_fg = vscode_default_foreground(ThemeKind::Dark);
    for lang in ["", "text", "plaintext", "mermaid"] {
        let job = code_job("https://example.com // 不是注释", lang, &theme);
        assert!(
            job.sections.iter().all(|s| s.format.color == default_fg),
            "{lang:?} 应退回纯文本、不出现注释色: {job:?}"
        );
    }
}

/// 多行状态：跨行块注释、跨行字符串必须延续同一 scope，不能每行重新起算。
#[test]
fn syntect_carries_multiline_state_between_lines() {
    let theme = Theme::get(ThemeKind::Dark);
    let comment = Color32::from_rgb(0x8B, 0x94, 0x9E);
    let rust = "/* 第一行\n第二行 */\nlet x = 1;";
    let job = code_job(rust, "rust", &theme);
    assert_eq!(job.text, rust);
    let second = job.text.find("第二行").unwrap();
    assert_eq!(
        section_at(&job, second).format.color,
        comment,
        "跨行块注释的第二行仍应是注释色: {job:?}"
    );
    let after = job.text.find("let x").unwrap();
    assert_ne!(
        section_at(&job, after).format.color,
        comment,
        "块注释结束后应退出注释 scope: {job:?}"
    );

    let py = "s = \"\"\"第一行\n第二行\"\"\"\nx = 1";
    let job = code_job(py, "python", &theme);
    assert_eq!(job.text, py);
    let second = job.text.find("第二行").unwrap();
    let str_color = section_at(&job, second).format.color;
    assert_ne!(
        str_color,
        vscode_default_foreground(ThemeKind::Dark),
        "跨行三引号字符串的第二行仍应是字符串色: {job:?}"
    );
    let after = job.text.find("x = 1").unwrap();
    assert_ne!(section_at(&job, after).format.color, str_color);
}

/// VS Code 2026 Dark / Light 主题资源：默认前景与关键字/字符串/函数颜色都要来自内置主题 JSON。
#[test]
fn vscode_dark_and_light_themes_drive_the_palette() {
    assert_eq!(
        vscode_default_foreground(ThemeKind::Dark),
        Color32::from_rgb(0xBB, 0xBE, 0xBF)
    );
    assert_eq!(
        vscode_default_foreground(ThemeKind::Light),
        Color32::from_rgb(0x20, 0x20, 0x20)
    );
    let code = "fn main() { let s = \"hi\"; // 注释\n}";
    let dark = code_job(code, "rust", &Theme::get(ThemeKind::Dark));
    let kw = section_at(&dark, code.find("fn").unwrap()).format.color;
    assert_eq!(
        kw,
        Color32::from_rgb(0xFF, 0x7B, 0x72),
        "2026 Dark 关键字色"
    );
    let func = section_at(&dark, code.find("main").unwrap()).format.color;
    assert_eq!(
        func,
        Color32::from_rgb(0xD2, 0xA8, 0xFF),
        "2026 Dark 函数名色"
    );
    let string = section_at(&dark, code.find("\"hi\"").unwrap()).format.color;
    assert_eq!(
        string,
        Color32::from_rgb(0xA5, 0xD6, 0xFF),
        "2026 Dark 字符串色"
    );

    let light = code_job(code, "rust", &Theme::get(ThemeKind::Light));
    let kw = section_at(&light, code.find("fn").unwrap()).format.color;
    assert_eq!(
        kw,
        Color32::from_rgb(0xCF, 0x22, 0x2E),
        "2026 Light 关键字色"
    );
    let func = section_at(&light, code.find("main").unwrap()).format.color;
    assert_eq!(
        func,
        Color32::from_rgb(0x82, 0x50, 0xDF),
        "2026 Light 函数名色"
    );
    let string = section_at(&light, code.find("\"hi\"").unwrap())
        .format
        .color;
    assert_eq!(
        string,
        Color32::from_rgb(0x0A, 0x30, 0x69),
        "2026 Light 字符串色"
    );
}

/// FontStyle 映射：Markdown 标题在 VS Code 主题里是 bold + 标题色，
/// 应切到随包内置的 `markd-code-bold` 字族；斜体/下划线同理。
#[test]
fn syntect_font_styles_map_to_egui_formats() {
    let theme = Theme::get(ThemeKind::Dark);
    let code = "# 标题";
    let job = code_job(code, "markdown", &theme);
    let sec = section_at(&job, 0);
    assert_eq!(sec.format.color, Color32::from_rgb(0x79, 0xC0, 0xFF));
    assert!(
        matches!(&sec.format.font_id.family, FontFamily::Name(name) if name.as_ref() == "markd-code-bold"),
        "markup.heading 的 bold 应切到 markd-code-bold: {job:?}"
    );
    assert_eq!(sec.format.font_id.size, theme.code_font_size());
    assert_eq!(sec.format.line_height, Some(theme.code_line_height()));
}

/// 编辑态复用同一套高亮排版：排版文本必须与缓冲区完全一致，否则 TextEdit 的光标/选中会错位；
/// 展示态同样不补末尾空行，避免代码框底部比顶部多出一行留白。
#[test]
fn code_job_keeps_raw_text_and_colors_keywords() {
    let theme = Theme::get(ThemeKind::Dark);
    let src = "fn main() {\n    let x = \"s\"; // 注释\n}";
    let edit = code_job_edit(src, "rust", &theme);
    assert_eq!(edit.text, src);
    assert!(edit.sections.len() > 1, "应当有多个着色段");
    assert_eq!(
        code_job(src, "rust", &theme).text,
        src,
        "展示态不应在末尾补空行"
    );
    assert_eq!(
        code_job(src, "rust", &theme)
            .sections
            .iter()
            .map(|s| s.byte_range.end.0)
            .max(),
        Some(src.len()),
        "展示态排版文本长度应与源码完全一致"
    );
    assert_eq!(
        code_job("", "rust", &theme).text,
        " ",
        "空代码块保留一行高度，不生成空行之外的内容"
    );
}

/// 代码块字号/行高对齐参考网页 `--cb-fs: 13px` / `--cb-lh: 22px`（默认正文字号 16 时），
/// 且随设置里的正文字号等比缩放；展示态与编辑态必须一致，否则编辑时光标行高会跳。
#[test]
fn code_block_font_matches_web_13px_and_22px_line_height() {
    let theme = Theme::get(ThemeKind::Light);
    for job in [
        code_job("fn main() { let x = 1; }", "rust", &theme),
        code_job_edit("fn main() { let x = 1; }", "rust", &theme),
    ] {
        let fmts: Vec<_> = job.sections.iter().map(|s| s.format.clone()).collect();
        assert!(!fmts.is_empty());
        for f in fmts {
            assert!(
                (f.font_id.size - 13.0).abs() < 0.01,
                "代码块字号应为 13px，实际 {}",
                f.font_id.size
            );
            assert_eq!(f.line_height, Some(22.0), "代码块行高应为 22px");
        }
    }
    // 正文字号调到 20 时按 13/16、22/16 等比缩放
    let mut big = theme.clone();
    big.mono = 20.0;
    assert!((big.code_font_size() - 16.25).abs() < 0.01);
    assert!((big.code_line_height() - 27.5).abs() < 0.01);
}

/// 回归：部分源码模式下超长 data URI 折叠。
/// ① 折叠后 galley 行数大幅下降（几千行→约 1 行）；② 文本逐字节不变（光标不错位）。
#[test]
fn folded_data_uri_is_one_row_with_identical_text() {
    let theme = Theme::get(ThemeKind::Dark);
    let ctx = egui::Context::default();
    let base64: String = std::iter::repeat_n('A', 6000).collect();
    let src = format!(
        "@node n0 100 200 260 180 rect 节点\n@image n0 data:image/svg+xml;base64,{base64}\n@edge n0 n1"
    );

    let result = std::sync::Arc::new(std::sync::Mutex::new(None));
    let result2 = result.clone();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900.0, 900.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let normal = super::code_job_edit(&src, "architecture", &theme);
        let folded = super::code_job_edit_folded(&src, "architecture", &theme);
        let mut njob = normal.clone();
        njob.wrap.max_width = 700.0;
        let mut fjob = folded.clone();
        fjob.wrap.max_width = 700.0;
        let nrows = ui.fonts_mut(|f| f.layout_job(njob)).rows.len();
        let frows = ui.fonts_mut(|f| f.layout_job(fjob)).rows.len();
        *result2.lock().unwrap() = Some((nrows, frows, folded.text));
    });
    out.textures_delta.clear();

    let (nrows, frows, folded_text) = result.lock().unwrap().clone().unwrap();
    println!("折叠前 {nrows} 行 → 折叠后 {frows} 行");
    assert!(nrows > 40, "未折叠应铺很多行，实际 {nrows}");
    assert!(frows <= 5, "折叠后应压成几行，实际 {frows}");
    assert_eq!(folded_text, src, "折叠不能改文本，否则光标错位");
}

/// 折叠段的 section 必须用极小字号，且首尾保留可读字号；文本分段仍完整覆盖原文。
#[test]
fn folded_sections_keep_text_and_shrink_only_middle() {
    let theme = Theme::get(ThemeKind::Dark);
    let base64: String = std::iter::repeat_n('B', 3000).collect();
    let line = format!("@image n0 data:image/svg+xml;base64,{base64}");
    let job = super::code_job_edit_folded(&line, "architecture", &theme);

    // 分段拼起来必须等于原文本（逐字节覆盖，无重叠无遗漏）。
    let mut rebuilt = String::new();
    for sec in &job.sections {
        rebuilt.push_str(&job.text[sec.byte_range.start.0..sec.byte_range.end.0]);
    }
    assert_eq!(rebuilt, line, "折叠 section 必须完整覆盖原文");

    // 必须有一个极小字号的折叠段，且其字节数远大于首尾保留段。
    let tiny: Vec<_> = job
        .sections
        .iter()
        .filter(|s| s.format.font_id.size < 1.0)
        .collect();
    assert!(!tiny.is_empty(), "应有极小字号的折叠段");
    let tiny_bytes: usize = tiny
        .iter()
        .map(|s| s.byte_range.end.0 - s.byte_range.start.0)
        .sum();
    assert!(
        tiny_bytes > 2000,
        "折叠段应覆盖中间几千字符，实际 {tiny_bytes}"
    );
    // 开头前缀仍是正常字号（可读）。
    let head = job.sections.first().unwrap();
    assert!(
        head.format.font_id.size > 8.0,
        "开头前缀应保持可读字号，实际 {}",
        head.format.font_id.size
    );
}

/// 折叠提示信息：给出超长 data URI 的行号和估算字节数，供 UI 叠加「内嵌图片 N KB」。
#[test]
fn fold_hint_lines_reports_line_and_size() {
    let base64: String = std::iter::repeat_n('A', 4096).collect();
    let src = format!(
        "@node n0 100 200 260 180 rect 节点\n@image n0 data:image/svg+xml;base64,{base64}\n@edge n0 n1"
    );
    let hints = super::fold_hint_lines(&src);
    assert_eq!(hints.len(), 1, "应只识别一行超长 data URI");
    let (line, bytes) = hints[0];
    assert_eq!(line, 1, "超长行是第 2 行（0-based 1）");
    assert!(bytes > 2000, "base64 4096 字符应约 3072 字节，实际 {bytes}");

    // 短行不应被识别。
    let short = "@image n0 data:image/svg+xml;base64,QUJD";
    assert!(super::fold_hint_lines(short).is_empty());
}
