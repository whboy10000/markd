use super::*;

/// 下拉表与 syntect 语法解析不能脱节：每个别名都必须归一到规范 id，
/// 并和规范 id 落到同一套 TextMate 语法（`flutter`/`dart`、`c++`/`cpp` 等）。
#[test]
fn language_aliases_resolve_like_their_id() {
    let mut bad: Vec<String> = Vec::new();
    for o in LANGUAGE_OPTIONS {
        let canonical = canonical_language(o.id);
        if canonical != Some(o.id) {
            bad.push(format!("规范 id `{}` 无法归一（得到 {canonical:?}）", o.id));
        }
        for a in o.aliases {
            if canonical_language(a) != Some(o.id) {
                bad.push(format!(
                    "别名 `{a}` 应归一到 `{}`，实际 {:?}",
                    o.id,
                    canonical_language(a)
                ));
            }
            if resolved_syntax_name(a) != resolved_syntax_name(o.id) {
                bad.push(format!(
                    "别名 `{a}` → `{}` 的语法不一致：`{}` vs `{}`",
                    o.id,
                    resolved_syntax_name(a),
                    resolved_syntax_name(o.id)
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "语言别名与 syntect 语法解析不一致：\n{}",
        bad.join("\n")
    );
}

/// 主流语言必须解析到预期的 TextMate 语法，而不是全部掉回 Plain Text。
#[test]
fn language_options_map_to_expected_syntect_syntaxes() {
    let cases: &[(&str, &str)] = &[
        ("", "Plain Text"),
        ("text", "Plain Text"),
        ("rust", "Rust"),
        ("rs", "Rust"),
        ("python", "Python"),
        ("py", "Python"),
        ("cpp", "C++"),
        ("c++", "C++"),
        ("csharp", "C#"),
        ("c#", "C#"),
        ("javascript", "JavaScript (Babel)"),
        ("js", "JavaScript (Babel)"),
        ("jsx", "JavaScript (Babel)"),
        ("typescript", "TypeScript"),
        ("ts", "TypeScript"),
        ("tsx", "TypeScriptReact"),
        ("vue", "Vue Component"),
        ("svelte", "Svelte"),
        ("dart", "Dart"),
        ("flutter", "Dart"),
        ("yaml", "YAML"),
        ("k8s", "YAML"),
        ("toml", "TOML"),
        ("dockerfile", "Dockerfile"),
        ("docker", "Dockerfile"),
        ("makefile", "Makefile"),
        ("cmake", "CMake"),
        ("bash", "Bourne Again Shell (bash)"),
        ("zsh", "Bourne Again Shell (bash)"),
        ("shell", "Bourne Again Shell (bash)"),
        ("sql", "SQL"),
        ("mysql", "SQL"),
        ("html", "HTML"),
        ("css", "CSS"),
        ("scss", "SCSS"),
        ("sass", "Sass"),
        ("markdown", "Markdown"),
        ("latex", "LaTeX"),
        ("rust title=\"demo\"", "Rust"),
        ("  Rust  ", "Rust"),
        ("不存在的语言", "Plain Text"),
    ];
    for &(lang, want) in cases {
        assert_eq!(resolved_syntax_name(lang), want, "`{lang}` 应解析到 {want}");
    }
    // 常见语言不应大面积退回纯文本：抽查表中规范 id 的命中率。
    let mut resolved = 0usize;
    let mut total = 0usize;
    for o in LANGUAGE_OPTIONS {
        if o.id.is_empty() || o.id == "text" || o.id == "plaintext" {
            continue;
        }
        total += 1;
        if resolved_syntax_name(o.id) != "Plain Text" {
            resolved += 1;
        }
    }
    assert!(
        resolved * 100 / total >= 55,
        "规范语言里只有 {resolved}/{total} 命中 TextMate 语法，覆盖过低"
    );
}

/// 表本身的约束：id 唯一且小写，别名非空/小写且不占用别的 id；
/// 展平后每个写法各成一行，行文本不重复。
#[test]
fn language_table_has_no_conflicting_entries() {
    let ids: Vec<&str> = LANGUAGE_OPTIONS.iter().map(|o| o.id).collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    let dup = sorted
        .windows(2)
        .filter(|w| w[0] == w[1])
        .map(|w| w[0])
        .collect::<Vec<_>>();
    assert!(dup.is_empty(), "重复的语言 id: {dup:?}");
    for o in LANGUAGE_OPTIONS {
        assert_eq!(o.id, lang_key(o.id), "语言 id 应是小写规范名: {:?}", o.id);
        for a in o.aliases {
            assert!(!a.is_empty(), "{:?} 的别名里有空串", o.id);
            assert_eq!(a, &a.to_lowercase(), "别名应是小写: {a}");
            assert!(
                !ids.contains(a),
                "别名 `{a}`（{} 的）与另一个语言 id 冲突",
                o.id
            );
        }
    }

    let rows = lang_rows();
    let aliases = LANGUAGE_OPTIONS
        .iter()
        .map(|o| o.aliases.len())
        .sum::<usize>();
    assert_eq!(rows.len(), ids.len() + aliases, "规范名与别名应各自成一行");
    let mut texts: Vec<&str> = rows.iter().map(|r| r.text).collect();
    let before = texts.len();
    texts.sort_unstable();
    texts.dedup();
    assert_eq!(texts.len(), before, "展平后有重复写法");
    // 精简到约 150 个常用规范语言（去重后 UI 展示约 148 项），
    // 别名仍各自成行，保证常见写法都能被搜到。
    assert!(
        (140..=160).contains(&ids.len()),
        "规范语言应精简到约 150 个，实际 {} 个",
        ids.len()
    );
    assert!(
        rows.len() >= 300,
        "语言项应保留常用语言及其别名写法，实际只有 {} 行",
        rows.len()
    );
}

/// 用户点名的几种写法：都单独成一行，点它就把这一行的写法写进围栏。
#[test]
fn language_rows_include_every_spelling() {
    let rows = lang_rows();
    let texts: Vec<&str> = rows.iter().map(|r| r.text).collect();
    for want in [
        "cpp",
        "c++",
        "cxx",
        "cc",
        "dart",
        "flutter",
        "dockerfile",
        "docker",
        "containerfile",
        "yaml",
        "yml",
        "k8s",
        "github-actions",
        "python",
        "py",
        "go",
        "golang",
        "csharp",
        "c#",
        "bash",
        "shell",
        "shell-session",
        "mermaid",
        "plantuml",
        "",
    ] {
        assert!(texts.contains(&want), "下拉里应有 `{want}` 这一行");
    }
    // 别名行带得出规范名，供「与 dart 等价」提示用
    let row = rows
        .iter()
        .find(|r| r.text == "flutter")
        .expect("flutter 行");
    assert_eq!(row.canonical, "dart");
}

/// 搜索框按子串过滤：空关键词不过滤，无关关键词清空。
#[test]
fn language_search_filters_rows() {
    let hit = |q: &str| -> Vec<&'static str> {
        let q = q.to_lowercase();
        lang_rows()
            .iter()
            .filter(|r| lang_hit(r, &q))
            .map(|r| r.text)
            .collect()
    };
    // 子串匹配：搜 C++ 也会带出 objective-c++，这是想要的（两种都能点）
    assert!(hit("C++").contains(&"c++"));
    assert_eq!(hit("flutter"), vec!["flutter"]);
    assert_eq!(
        hit("docker"),
        vec!["docker", "docker-compose", "dockerfile"]
    );
    assert_eq!(hit("Plain Text"), vec![""]);
    assert!(hit("纯文本").is_empty());
    assert!(hit("sh").contains(&"bash"));
    assert!(hit("sh").contains(&"shell"));
    assert_eq!(hit("").len(), lang_rows().len());
    assert!(hit("不存在的语言").is_empty());
}

/// 「全球热门语言」与 TIOBE 2026-12 前 16 对齐，且都在语言表里、展示名为英文。
#[test]
fn hot_langs_match_tiobe_top16_and_use_english_names() {
    use crate::codeblock::{HOT_LANGS, canonical_lang, code_langs, lang_meta};
    let want = [
        "python",
        "c",
        "java",
        "cpp",
        "csharp",
        "javascript",
        "r",
        "sql",
        "rust",
        "php",
        "vbnet",
        "scratch",
        "go",
        "matlab",
        "perl",
        "swift",
    ];
    assert_eq!(HOT_LANGS, &want, "热门语言应严格按 TIOBE 前 16 排名");
    let langs = code_langs();
    for id in HOT_LANGS {
        let l = langs
            .iter()
            .find(|l| l.id == *id)
            .unwrap_or_else(|| panic!("热门语言 `{id}` 不在语言表中"));
        assert!(
            l.name.is_ascii() && !l.name.is_empty(),
            "语言展示名必须全英文：`{id}` → `{}`",
            l.name
        );
    }
    assert_eq!(lang_meta("vbnet").name, "Visual Basic");
    assert_eq!(lang_meta("vb").name, "Visual Basic");
    assert_eq!(lang_meta("vba").name, "Visual Basic");
    assert_eq!(lang_meta("scratch").name, "Scratch");
    assert_eq!(canonical_lang("visual basic").as_deref(), Some("vbnet"));
}
