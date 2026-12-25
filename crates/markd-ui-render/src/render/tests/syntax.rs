use super::*;

/// 15 种语言的关键字/函数/类型/标签都要被着色，且编辑态文本与缓冲区一致。
#[test]
fn code_highlights_all_supported_languages() {
    let theme = Theme::get(ThemeKind::Dark);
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
    ];
    for &(lang, code, toks) in cases {
        let edit = code_job_edit(code, lang, &theme);
        assert_eq!(edit.text, code, "编辑态文本必须与缓冲区一致: {lang}");
        let job = code_job(code, lang, &theme);
        assert!(job.sections.len() > 2, "{lang} 应产生多段高亮: {job:?}");
        for tok in toks {
            let pos = code.find(tok).expect("token 应在代码里");
            let colored = job.sections.iter().any(|s| {
                let a = s.byte_range.start.0;
                let b = s.byte_range.end.0;
                a <= pos && pos < b && s.format.color != theme.text && s.format.color != theme.dim
            });
            assert!(colored, "{lang} 的 `{tok}` 应被着色: {job:?}");
        }
    }
}

/// 各语言的注释语法（# / // / -- / % / ; / rem / /* */ / <!-- -->）都要按注释色渲染。
#[test]
fn code_highlights_comments_across_languages() {
    let theme = Theme::get(ThemeKind::Dark);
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
        ("bat", "rem 注释", "rem 注释"),
        ("mermaid", "%% 注释", "%% 注释"),
        ("julia", "# 注释", "# 注释"),
        ("pascal", "{ 注释 }", "{ 注释 }"),
        ("ocaml", "(* 注释 *)", "(* 注释 *)"),
        ("markdown", "https://example.com", ""),
    ];
    for &(lang, code, comment) in cases {
        let [_, _, _, comment_color, _, _] = theme.syntax(lang);
        let job = code_job(code, lang, &theme);
        if comment.is_empty() {
            // 正文型语言没有注释语法，`//` 不该被当注释染掉
            assert!(
                job.sections.iter().all(|s| s.format.color != comment_color),
                "{lang} 不应出现注释色：{job:?}"
            );
            continue;
        }
        let pos = job.text.find(comment).expect("注释应在代码里");
        let is_comment_color = job.sections.iter().any(|s| {
            let a = s.byte_range.start.0;
            let b = s.byte_range.end.0;
            a <= pos && pos < b && s.format.color == comment_color
        });
        assert!(is_comment_color, "{lang} 的注释应按注释色渲染: {job:?}");
    }
}

/// 语言专属关键字表：这些词不属于所属配色族的通用表，只靠专属表才会上色。
#[test]
fn code_highlights_language_specific_keywords() {
    let theme = Theme::get(ThemeKind::Dark);
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "dockerfile",
            "FROM rust:1.85 AS build\nRUN cargo build",
            &["FROM", "RUN"],
        ),
        (
            "makefile",
            "ifeq ($(OS),Linux)\n\tinclude mk/common.mk\nendif",
            &["ifeq", "include", "endif"],
        ),
        (
            "cmake",
            "add_executable(app main.c)\ntarget_link_libraries(app m)",
            &["add_executable"],
        ),
        (
            "terraform",
            "resource \"aws_s3_bucket\" \"b\" {\n  count = 1\n}",
            &["resource", "count"],
        ),
        (
            "nginx",
            "server {\n  location / { proxy_pass http://up; }\n}",
            &["server", "location", "proxy_pass"],
        ),
        (
            "lua",
            "local function f(x)\n  if x then return 1 end\nend",
            &["local", "function", "then"],
        ),
        (
            "haskell",
            "module Main where\nmain = putStrLn \"hi\"",
            &["module", "where"],
        ),
        ("ruby", "def call\n  rescue => e\n  end", &["def", "rescue"]),
        (
            "go",
            "func main() {\n  ch := make(chan int)\n  go run(ch)\n}",
            &["func", "chan", "go"],
        ),
        (
            "latex",
            "\\begin{itemize}\\item \\textbf{x}\\end{itemize}",
            &["begin", "item", "textbf"],
        ),
        (
            "matlab",
            "function y = f(x)\n  if x, y = 1; end\nend",
            &["function", "end"],
        ),
        (
            "r",
            "f <- function(x) { if (is.na(x)) return(NA) }",
            &["function", "return"],
        ),
        (
            "julia",
            "function f(x)::Int\n  for i in 1:3 end\nend",
            &["function", "for"],
        ),
        (
            "elixir",
            "defmodule A do\n  def f(x), do: x\nend",
            &["defmodule", "def", "do", "end"],
        ),
        (
            "clojure",
            "(defn f [x] (when x (println x)))",
            &["defn", "when"],
        ),
        (
            "solidity",
            "contract A {\n  mapping(address => uint) m;\n}",
            &["contract", "mapping"],
        ),
        (
            "graphql",
            "type Query {\n  user(id: ID!): User\n}",
            &["type"],
        ),
    ];
    for &(lang, code, toks) in cases {
        let job = code_job(code, lang, &theme);
        for tok in toks {
            let Some(pos) = job.text.find(tok) else {
                panic!("{lang} 的代码里找不到 `{tok}`：{:?}", job.text);
            };
            let colored = job.sections.iter().any(|s| {
                let a = s.byte_range.start.0;
                let b = s.byte_range.end.0;
                a <= pos && pos < b && s.format.color == theme.syntax(lang)[0]
            });
            assert!(colored, "{lang} 的 `{tok}` 应按关键字色渲染: {job:?}");
        }
    }
}

/// 代码块在编辑态复用同一套高亮排版：排版文本必须与缓冲区完全一致，
/// 否则 TextEdit 的光标/选中会错位；展示态同样不再补末尾空行，
/// 避免代码框底部比顶部多出一行留白。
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
        let fmts: Vec<_> = job
            .sections
            .iter()
            .map(|s| s.format.clone())
            .collect();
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
