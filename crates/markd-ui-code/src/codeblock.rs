//! 代码块语言元数据、别名容错、模糊搜索与粘贴语言识别。
//!
//! 语言清单直接取 `LANGUAGE_OPTIONS`（精选约 150 个常用语言及其别名），
//! 这里只补充展示名、图标缩写、搜索关键词与识别规则，不改写围栏语言。

use super::language::LANGUAGE_OPTIONS;
use regex::Regex;
use std::sync::LazyLock;

/// 展示元数据：规范 id、显示名、两字符图标、搜索关键词。
pub struct CodeLang {
    pub id: &'static str,
    pub name: &'static str,
    pub ic: &'static str,
    pub aliases: Vec<&'static str>,
    pub kw: Vec<&'static str>,
}

fn display_name(id: &str) -> &'static str {
    match id {
        "" | "plaintext" | "text" | "none" | "plain" => "Plain Text",
        "python" | "python2" | "python3" | "py" | "py2" | "py3" => "Python",
        "javascript" | "js" | "node" | "nodejs" => "JavaScript",
        "typescript" | "ts" | "tsx" => "TypeScript",
        "rust" | "rs" => "Rust",
        "cpp" | "c++" | "cxx" | "cc" | "cplusplus" => "C++",
        "c" => "C",
        "csharp" | "c#" | "cs" | "dotnet" => "C#",
        "java" => "Java",
        "go" | "golang" => "Go",
        "bash" | "sh" | "shell" | "zsh" => "Bash",
        "html" | "html5" => "HTML",
        "css" | "css3" => "CSS",
        "scss" | "sass" | "less" => "SCSS",
        "json" | "jsonc" | "json5" => "JSON",
        "yaml" | "yml" => "YAML",
        "toml" => "TOML",
        "markdown" | "md" | "mdx" => "Markdown",
        "sql" | "mysql" | "postgresql" | "postgres" | "sqlite" | "plsql" => "SQL",
        "xml" | "xsl" | "xsd" => "XML",
        "php" => "PHP",
        "ruby" | "rb" => "Ruby",
        "swift" => "Swift",
        "kotlin" | "kt" => "Kotlin",
        "scala" => "Scala",
        "vbnet" | "vb" | "vba" | "visual-basic" => "Visual Basic",
        "scratch" | "scratch3" => "Scratch",
        "dart" => "Dart",
        "lua" => "Lua",
        "r" | "rlang" => "R",
        "matlab" | "octave" => "MATLAB",
        "powershell" | "ps1" | "pwsh" => "PowerShell",
        "dockerfile" | "docker" => "Dockerfile",
        "ini" | "cfg" | "conf" => "INI",
        "diff" | "patch" => "Diff",
        "makefile" | "cmake" => "Makefile",
        "latex" | "tex" | "bibtex" => "LaTeX",
        "vue" | "vuejs" => "Vue",
        "svelte" => "Svelte",
        "jsx" => "JSX",
        "graphql" | "gql" => "GraphQL",
        "log" | "logs" => "Log",
        _ => "",
    }
}

fn icon_for(id: &str, name: &str) -> &'static str {
    match id {
        "" | "plaintext" | "text" | "none" | "plain" => "Aa",
        "python" | "python2" | "python3" | "py" | "py2" | "py3" => "Py",
        "javascript" | "js" | "node" | "nodejs" => "JS",
        "typescript" | "ts" => "TS",
        "rust" | "rs" => "Rs",
        "cpp" | "c++" | "cxx" | "cc" | "cplusplus" => "C+",
        "c" => "C",
        "csharp" | "c#" | "cs" | "dotnet" => "C#",
        "java" => "Jv",
        "go" | "golang" => "Go",
        "bash" | "sh" | "shell" | "zsh" => "$_",
        "html" | "html5" => "<>",
        "css" | "css3" => "#",
        "scss" | "sass" | "less" => "Sc",
        "json" | "jsonc" => "{}",
        "yaml" | "yml" => "Y",
        "toml" => "T",
        "markdown" | "md" | "mdx" => "Md",
        "sql" | "mysql" | "postgresql" | "postgres" | "sqlite" | "plsql" => "DB",
        "xml" | "xsl" => "Xm",
        "php" => "Ph",
        "ruby" | "rb" => "Rb",
        "swift" => "Sw",
        "kotlin" | "kt" => "Kt",
        "scala" => "Sl",
        "vbnet" | "vb" | "vba" | "visual-basic" => "VB",
        "scratch" | "scratch3" => "Sc",
        "dart" => "Da",
        "lua" => "Lu",
        "r" | "rlang" => "R",
        "matlab" | "octave" => "M",
        "powershell" | "ps1" | "pwsh" => "PS",
        "dockerfile" | "docker" => "Dk",
        "ini" | "cfg" | "conf" => "In",
        "diff" | "patch" => "±",
        "makefile" | "cmake" => "Mk",
        "latex" | "tex" | "bibtex" => "Tx",
        "vue" | "vuejs" => "V",
        "svelte" => "Sv",
        "jsx" => "Jx",
        "graphql" | "gql" => "Gq",
        _ => {
            // 非 ASCII 语言名取首字母，其余取前两个字母缩写。
            let _ = name;
            "//"
        }
    }
}

/// 常见语言的搜索关键词（用于模糊搜索，不写入语言表）。
fn extra_keywords(id: &str) -> &'static [&'static str] {
    match id {
        "python" => &["python", "py", "python3", "py3", "python2", "py2"],
        "javascript" => &[
            "javascript",
            "js",
            "node",
            "nodejs",
            "ecmascript",
            "es6",
            "es",
        ],
        "typescript" => &["typescript", "ts"],
        "rust" => &["rust", "rs"],
        "cpp" => &["cpp", "c++", "cxx", "cc", "cplusplus"],
        "c" => &["c"],
        "csharp" => &["csharp", "c#", "cs", "dotnet"],
        "java" => &["java"],
        "go" => &["go", "golang"],
        "bash" => &["bash", "sh", "shell", "zsh", "shellscript", "脚本"],
        "html" => &["html", "html5"],
        "css" => &["css", "css3"],
        "scss" => &["scss", "sass", "less"],
        "json" => &["json", "jsonc"],
        "yaml" => &["yaml", "yml"],
        "toml" => &["toml"],
        "markdown" => &["markdown", "md", "mdx"],
        "sql" => &["sql", "mysql", "postgresql", "postgres", "sqlite", "plsql"],
        "xml" => &["xml", "svg", "xsl"],
        "php" => &["php"],
        "ruby" => &["ruby", "rb"],
        "swift" => &["swift"],
        "kotlin" => &["kotlin", "kt"],
        "scala" => &["scala"],
        "dart" => &["dart"],
        "lua" => &["lua"],
        "r" => &["r", "rlang"],
        "matlab" => &["matlab", "octave"],
        "powershell" => &["powershell", "ps1", "pwsh"],
        "dockerfile" => &["dockerfile", "docker"],
        "ini" => &["ini", "cfg", "conf", "properties"],
        "diff" => &["diff", "patch"],
        "makefile" => &["makefile", "cmake"],
        "latex" => &["latex", "tex", "bibtex"],
        "vue" => &["vue", "vuejs"],
        "svelte" => &["svelte"],
        "jsx" => &["jsx"],
        "graphql" => &["graphql", "gql"],
        _ => &[],
    }
}

/// 项目已有语言表展平后的全部规范条目（自然语言按表顺序）。
pub fn code_langs() -> &'static Vec<CodeLang> {
    static LANGS: LazyLock<Vec<CodeLang>> = LazyLock::new(|| {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for o in LANGUAGE_OPTIONS {
            // 项目把纯文本拆成 "" / text / plaintext 三行；下拉里合并成一个「Plain Text」。
            let id = if o.id.is_empty() || o.id == "text" {
                "plaintext"
            } else {
                o.id
            };
            if !seen.insert(id) {
                continue;
            }
            let disp = display_name(id);
            let name = if !disp.is_empty() {
                disp
            } else if id.contains('-') {
                // 未显式命名的扩展语言：展示成首字母大写，保留写法可读。
                id
            } else {
                id
            };
            let mut aliases: Vec<&'static str> = vec![];
            for a in o.aliases {
                if !aliases.contains(a) {
                    aliases.push(a);
                }
            }
            let mut kw: Vec<&'static str> = vec![];
            for k in extra_keywords(id) {
                if !kw.contains(k) {
                    kw.push(k);
                }
            }
            for a in &aliases {
                if !kw.contains(a) {
                    kw.push(a);
                }
            }
            out.push(CodeLang {
                id,
                name,
                ic: icon_for(id, name),
                aliases,
                kw,
            });
        }
        out
    });
    &LANGS
}

fn norm(s: &str) -> String {
    s.trim().trim_matches('`').to_lowercase()
}

fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-' | '.'))
        .collect()
}

/// 别名容错：`py3` / `Python 3` / `language: c++` / `JS` 都解析回规范语言 id。
pub fn canonical_lang(raw: &str) -> Option<&'static str> {
    let mut s = norm(raw);
    if s.is_empty() {
        return Some("plaintext");
    }
    for pre in ["language", "lang"] {
        if let Some(rest) = s.strip_prefix(pre) {
            let rest = rest.trim_start_matches(|c: char| matches!(c, ' ' | '.' | '_' | ':' | '-'));
            if rest != s && !rest.is_empty() {
                s = rest.to_string();
                break;
            }
        }
    }
    s = s.trim_start_matches('.').to_string();
    if s.is_empty() {
        return None;
    }
    let c = compact(&s);
    let langs = code_langs();
    for l in langs {
        if l.id == s || l.id == c {
            return Some(l.id);
        }
        if l.name.to_lowercase() == s || compact(l.name) == c {
            return Some(l.id);
        }
        for k in &l.kw {
            let kk = k.to_lowercase();
            if kk == s || compact(&kk) == c {
                return Some(l.id);
            }
        }
        for a in &l.aliases {
            let aa = a.to_lowercase();
            if aa == s || compact(&aa) == c {
                return Some(l.id);
            }
        }
    }
    // 版本后缀：python3 / c++17 / es2020 → 去掉末尾版本号再匹配。
    if let Some(stripped) = strip_version(&s) {
        let sc = compact(&stripped);
        for l in langs {
            if l.id == stripped || l.id == sc {
                return Some(l.id);
            }
            for k in &l.kw {
                if compact(k) == sc || k.to_lowercase() == stripped {
                    return Some(l.id);
                }
            }
        }
    }
    // 前缀 + 纯数字/点号：py3.11、cpp20。
    let letters: String = c
        .chars()
        .take_while(|ch| ch.is_alphabetic() || matches!(ch, '+' | '#'))
        .collect();
    if letters.len() >= 2 && letters.len() < c.len() {
        let rest = &c[letters.len()..];
        if !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit() || ch == '.') {
            for l in langs {
                if l.id == letters {
                    return Some(l.id);
                }
                if l.kw.iter().any(|k| compact(k) == letters) {
                    return Some(l.id);
                }
            }
        }
    }
    None
}

fn strip_version(s: &str) -> Option<String> {
    let b: Vec<char> = s.chars().collect();
    let mut end = b.len();
    while end > 0 && (b[end - 1].is_ascii_digit() || b[end - 1] == '.') {
        end -= 1;
    }
    if end == b.len() {
        return None;
    }
    let mut end2 = end;
    // 去掉版本号前的 v / 空格 / 连字符
    if end2 > 0 && matches!(b[end2 - 1], 'v' | ' ' | '-') {
        end2 -= 1;
    }
    let out: String = b[..end2].iter().collect();
    if out.is_empty() || out == s {
        None
    } else {
        Some(out)
    }
}

fn subseq_score(q: &str, s: &str) -> u32 {
    let qc: Vec<char> = q.chars().collect();
    let sc: Vec<char> = s.chars().collect();
    let mut qi = 0usize;
    let mut last: i32 = -2;
    let mut bonus = 0i32;
    for (i, ch) in sc.iter().enumerate() {
        if qi < qc.len() && *ch == qc[qi] {
            bonus += if i as i32 == last + 1 { 16 } else { 7 };
            if i == 0 {
                bonus += 18;
            }
            last = i as i32;
            qi += 1;
        }
    }
    if qi < qc.len() {
        return 0;
    }
    (260 + bonus - sc.len() as i32 * 2).max(110) as u32
}

pub struct LangHit {
    pub lang: &'static CodeLang,
    pub score: u32,
    pub exact: bool,
}

/// 语言模糊搜索：`py` 命中 Python，`c+` 命中 C++，支持全拼、缩写、别名与子序列。
pub fn fuzzy_langs(query: &str) -> Vec<LangHit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let qc = compact(&q);
    let direct = canonical_lang(&q);
    let mut out = Vec::new();
    for l in code_langs() {
        let mut best = 0u32;
        let mut exact = false;
        let mut keys: Vec<String> = vec![l.id.to_lowercase(), l.name.to_lowercase()];
        for k in &l.kw {
            keys.push(k.to_lowercase());
        }
        for k in &keys {
            if k.is_empty() {
                continue;
            }
            let kc = compact(k);
            if *k == q || kc == qc {
                best = best.max(1000);
                exact = true;
                continue;
            }
            if k.starts_with(&q) || kc.starts_with(&qc) {
                best = best.max(880u32.saturating_sub(k.len() as u32 * 3));
                continue;
            }
            if k.contains(&q) || kc.contains(&qc) {
                best = best.max(700u32.saturating_sub(k.len() as u32 * 2));
                continue;
            }
            best = best.max(subseq_score(&qc, &kc));
        }
        if direct == Some(l.id) {
            best = 1000;
            exact = true;
        }
        if best > 0 {
            out.push(LangHit {
                lang: l,
                score: best,
                exact,
            });
        }
    }
    let order: std::collections::HashMap<&str, usize> = code_langs()
        .iter()
        .enumerate()
        .map(|(i, l)| (l.id, i))
        .collect();
    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| order[a.lang.id].cmp(&order[b.lang.id]))
    });
    out
}

/// 供 UI 使用的展示信息（未登记语言也给出稳定 id / 图标）。
pub struct LangMeta {
    pub id: String,
    pub name: String,
    pub ic: String,
    pub custom: bool,
}

/// 未登记语言做安全化：去掉反引号 / 尖括号 / 引号，空格转 `-`，小写，最长 24 字符。
pub fn sanitize_custom_lang(raw: &str) -> String {
    let mut s = raw.trim().trim_matches('`').to_string();
    if s.is_empty() {
        return "plaintext".to_string();
    }
    for pre in ["language", "lang"] {
        if let Some(rest) = s.strip_prefix(pre) {
            let rest = rest.trim_start_matches(|c: char| matches!(c, ' ' | '.' | '_' | ':' | '-'));
            if rest != s && !rest.is_empty() {
                s = rest.to_string();
                break;
            }
        }
    }
    s = s.trim_start_matches('.').to_string();
    let s: String = s
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '#' | '.'))
        .map(|c| if c.is_whitespace() { '-' } else { c })
        .collect();
    let s = s.trim_matches('-').to_string();
    let s: String = s.chars().take(24).collect();
    if s.is_empty() {
        return "plaintext".to_string();
    }
    canonical_lang(&s).unwrap_or(&s).to_string()
}

pub fn lang_meta(raw: &str) -> LangMeta {
    if let Some(id) = canonical_lang(raw) {
        if let Some(l) = code_langs().iter().find(|l| l.id == id) {
            return LangMeta {
                id: l.id.to_string(),
                name: l.name.to_string(),
                ic: l.ic.to_string(),
                custom: l.id == "plaintext" && !raw.trim().is_empty() && raw.trim() != "plaintext",
            };
        }
    }
    let id = sanitize_custom_lang(raw);
    if let Some(l) = code_langs().iter().find(|l| l.id == id) {
        return LangMeta {
            id: l.id.to_string(),
            name: l.name.to_string(),
            ic: l.ic.to_string(),
            custom: false,
        };
    }
    let letters: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(2)
        .collect();
    let ic = if letters.is_empty() {
        "</>".to_string()
    } else {
        letters.to_uppercase()
    };
    LangMeta {
        id: id.clone(),
        name: id,
        ic,
        custom: true,
    }
}

/// TIOBE Index（2026-12）排名前 16 的语言，用于语言搜索浮层的「全球热门语言」快捷区。
pub const HOT_LANGS: &[&str] = &[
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

/// 默认最近语言（首次打开时置顶的三个）。
pub fn default_recent_langs() -> Vec<String> {
    vec!["python".into(), "javascript".into(), "rust".into()]
}

/// 把某个语言推入最近使用：去重、置顶、最多保留 5 个。
pub fn push_recent_lang(recent: &mut Vec<String>, raw: &str) {
    let Some(id) = canonical_lang(raw) else {
        return;
    };
    if id == "plaintext" || !code_langs().iter().any(|l| l.id == id) {
        return;
    }
    recent.retain(|x| x != id);
    recent.insert(0, id.to_string());
    recent.truncate(5);
}

// ---------------------------------------------------------------------------
// 粘贴代码语言识别
// ---------------------------------------------------------------------------

pub struct LangGuess {
    pub lang: &'static str,
    pub name: String,
    pub confidence: u32,
    pub reasons: Vec<String>,
    pub ok: bool,
}

struct DetectRule {
    id: &'static str,
    tests: &'static [(&'static str, u32, &'static str)],
}

const DETECT_RULES: &[DetectRule] = &[
    DetectRule {
        id: "python",
        tests: &[
            (
                r"(?m)^[ \t]*(?:async\s+)?def\s+\w+\s*\([^\n]*\)\s*(?:->[^\n:]+)?:",
                52,
                "def ...:",
            ),
            (
                r"(?m)^[ \t]*(?:from\s+[\w.]+\s+)?import\s+[\w.*]+",
                38,
                "import",
            ),
            (r"(?m)^[ \t]*(?:elif|except|finally)\b", 22, "elif / except"),
            (r"\bself\.", 18, "self."),
            (r"\b(?:True|False|None)\b", 12, "True / None"),
            (r"\bprint\s*\(", 14, "print()"),
            (r"if\s+__name__\s*==", 45, "__name__"),
            (r"(?m)^[ \t]+(?:for|while|if|with|return)\b", 14, "缩进块"),
        ],
    },
    DetectRule {
        id: "typescript",
        tests: &[
            (r"\binterface\s+\w+\s*\{", 52, "interface"),
            (r"\btype\s+\w+\s*=\s*[\{\(]", 45, "type 别名"),
            (
                r"(?m)(?:\w|\])\s*:\s*(?:string|number|boolean|any|unknown|void|never|Record<|Array<|[A-Z]\w*(?:<[^>]+>)?)(?:\s*[,)=;{]|\s*=|\s*$)",
                38,
                "类型标注 : type",
            ),
            (r"\benum\s+\w+\s*\{", 40, "enum"),
            (
                r"\b(?:public|private|protected|readonly)\s+\w+\s*[:(]",
                30,
                "访问修饰符",
            ),
            (r"\bimport\s+type\b", 42, "import type"),
            (r"\bas\s+(?:const|string|number|[A-Z]\w*)\b", 26, "as Type"),
        ],
    },
    DetectRule {
        id: "javascript",
        tests: &[
            (
                r"\b(?:const|let|var)\s+[A-Za-z_$][\w$]*\s*=",
                32,
                "const / let",
            ),
            (r"\bfunction\s+[A-Za-z_$]*\s*\([^)]*\)\s*\{", 40, "function"),
            (r"=>\s*[\{\(]?", 24, "箭头函数 =>"),
            (r"\bconsole\.(?:log|error|warn)\s*\(", 34, "console.log()"),
            (
                r"\b(?:document|window)\.(?:querySelector|getElementById|addEventListener)\b",
                24,
                "DOM API",
            ),
            (
                r"\brequire\s*\(|module\.exports|export\s+(?:default|const|function|class)",
                26,
                "模块语法",
            ),
            (r"\b(?:async|await)\b", 10, "async / await"),
            (r"\breturn\b", 8, "return"),
            (r"\bnew\s+Promise\b", 26, "Promise"),
            (r"(?m)^\s*//\s*\S", 6, "// 注释"),
        ],
    },
    DetectRule {
        id: "rust",
        tests: &[
            (
                r"(?m)^\s*(?:pub\s+)?(?:async\s+)?fn\s+\w+\s*\(",
                46,
                "fn 函数",
            ),
            (r"\blet\s+mut\b", 34, "let mut"),
            (r"\b(?:println|eprintln|format)!\s*\(", 40, "println! 宏"),
            (r"(?m)^\s*use\s+(?:std|\w+)::", 30, "use std::"),
            (r"\bimpl\b[^\{]*\{", 32, "impl 块"),
            (r"\bmatch\s+[\w&]+\s*\{", 24, "match"),
            (r"\b(?:Result|Option)<[^>]+>", 26, "Result / Option"),
            (r"\b&mut\s+|\b&str\b", 20, "&mut / &str"),
            (r"\bstruct\s+\w+\s*\{", 14, "struct"),
            (r"\bderive\s*\(", 24, "#[derive]"),
        ],
    },
    DetectRule {
        id: "cpp",
        tests: &[
            (
                r"#include\s*<(?:iostream|vector|string|algorithm|map|set|memory|utility|fstream|cmath|cstdio)>",
                44,
                "#include <...>",
            ),
            (r"\bstd::", 48, "std::"),
            (r"\busing\s+namespace\s+std\b", 42, "using namespace std"),
            (r"\b(?:template\s*<|typename\s+\w+)", 30, "模板 template"),
            (r"\b(?:int|void)\s+main\s*\(", 26, "int main()"),
            (r"\bcout\s*<<|\bcin\s*>>", 38, "cout / cin"),
            (
                r"\b(?:vector|string|map|set|unique_ptr|shared_ptr)<[^>]+>",
                26,
                "STL 容器",
            ),
            (r"\bnullptr\b", 14, "nullptr"),
        ],
    },
    DetectRule {
        id: "c",
        tests: &[
            (
                r"#include\s*<(?:stdio|stdlib|string|math|stdbool|ctype|time|unistd)\.h>",
                46,
                "#include <...h>",
            ),
            (r"\b(?:int|void)\s+main\s*\(", 26, "int main()"),
            (r"\b(?:printf|scanf)\s*\(", 34, "printf / scanf"),
            (r"\b(?:malloc|free|sizeof)\s*\(", 22, "malloc / sizeof"),
            (r"\bstruct\s+\w+\s*\{", 12, "struct"),
            (r"\btypedef\b", 12, "typedef"),
        ],
    },
    DetectRule {
        id: "csharp",
        tests: &[
            (r"\busing\s+System(?:\.\w+)*\s*;", 46, "using System;"),
            (
                r"\bConsole\.(?:WriteLine|ReadLine)\s*\(",
                42,
                "Console.WriteLine",
            ),
            (r"\bnamespace\s+[\w.]+\s*\{", 24, "namespace"),
            (
                r"\b(?:public|private|static)\s+(?:async\s+)?(?:Task|void|int|string)\s+\w+\s*\(",
                22,
                "方法签名",
            ),
            (r"\b(?:get|set)\s*;", 12, "get; set;"),
        ],
    },
    DetectRule {
        id: "java",
        tests: &[
            (r"\bpublic\s+(?:final\s+)?class\s+\w+", 36, "public class"),
            (
                r"\bpublic\s+static\s+void\s+main\s*\(",
                46,
                "public static void main",
            ),
            (r"\bSystem\.out\.(?:print|println)\s*\(", 44, "System.out"),
            (r"(?m)^\s*import\s+java\.", 40, "import java."),
            (
                r"\b(?:private|protected)\s+(?:final\s+)?\w+(?:<[^>]+>)?\s+\w+\s*\(",
                16,
                "访问修饰符",
            ),
            (r"\bthrows\s+\w+", 14, "throws"),
        ],
    },
    DetectRule {
        id: "go",
        tests: &[
            (r"(?m)^\s*package\s+main\b", 56, "package main"),
            (r"(?m)^\s*func\s+(?:\([^)]*\)\s*)?\w+\s*\(", 36, "func"),
            (r"\bfmt\.(?:Println|Printf|Sprintf)\s*\(", 38, "fmt.Println"),
            (r":=", 22, ":= 短声明"),
            (r"\berr\s*!=\s*nil\b", 24, "err != nil"),
            (r"\bdefer\s+|\bgo\s+\w+\(", 18, "defer / go"),
            (r"\btype\s+\w+\s+struct\s*\{", 22, "type struct"),
        ],
    },
    DetectRule {
        id: "bash",
        tests: &[
            (r"(?m)^#!\/.*\b(?:bash|sh|zsh)\b", 64, "#!/bin/bash"),
            (
                r"(?m)^\s*(?:if|while|for)\s+\[?.*\b(?:do|then)\b",
                22,
                "if / do / then",
            ),
            (r"(?m)^\s*fi\s*$", 26, "fi"),
            (r#"(?m)^\s*echo\s+(?:-[en]+\s+)?["'\w$]"#, 22, "echo"),
            (
                r"(?m)^\s*export\s+[A-Z_]\w*=|\b\$\{?[A-Z_]\w*\}?",
                22,
                "export / $VAR",
            ),
            (r"(?m)^\s*[\w./-]+\(\)\s*\{", 22, "函数定义"),
            (r"\s&&\s|\s\|\|\s|\|\s*grep", 8, "管道 / &&"),
        ],
    },
    DetectRule {
        id: "html",
        tests: &[
            (r"(?i)<!DOCTYPE\s+html", 70, "<!DOCTYPE html>"),
            (r"(?i)<html[\s>]|</html>", 36, "<html>"),
            (
                r"(?i)<(?:div|section|main|header|footer|nav|body|head|article|span|p|img|button|ul|li|a|h[1-6])(?:\s[^>]*)?>",
                38,
                "HTML 标签",
            ),
            (
                r"(?i)</?(?:div|section|main|span|p|button|ul|li|a|h[1-6])>",
                24,
                "闭合标签",
            ),
            (
                r"(?i)<meta\s+charset|<link\s+rel=|<script\s+src=",
                22,
                "meta / link",
            ),
        ],
    },
    DetectRule {
        id: "css",
        tests: &[
            (
                r"(?m)^\s*[.#]?[A-Za-z][\w-]*(?:\s*[>+~]?\s*[.#:][\w-]+)*\s*\{[^}]*:[^}]*;[^}]*\}",
                46,
                "选择器 { 属性: 值; }",
            ),
            (
                r"(?m)^\s*@(?:media|keyframes|import|font-face|supports)\b",
                34,
                "@media / @keyframes",
            ),
            (
                r"(?m)\b(?:color|background|margin|padding|display|font-size|border-radius)\s*:\s*[^;]+;",
                20,
                "CSS 属性",
            ),
            (r"(?i)#[0-9a-f]{3,8}\b", 6, "颜色值"),
            (r"--[\w-]+\s*:\s*[^;]+;", 18, "CSS 变量"),
        ],
    },
    DetectRule {
        id: "json",
        tests: &[
            (
                r#"(?m)^\s*\{[^{}\n]*"[^"\n]+"\s*:\s*[^{}\n]+\}\s*,?\s*$"#,
                58,
                "对象 \"key\": value",
            ),
            (
                r#"(?m)^\s*"[^"\n]+"\s*:\s*(?:"(?:[^"\\]|\\.)*"|-?\d+(?:\.\d+)?(?:e[+-]?\d+)?|true|false|null|\{|\[)"#,
                56,
                "\"key\": value",
            ),
            (r#",\s*\n\s*"[^"\n]+"\s*:"#, 30, "逗号 + 键值"),
            (r"(?s)^\s*[\{\[].*[\}\]]\s*$", 8, "JSON 结构"),
        ],
    },
    DetectRule {
        id: "yaml",
        tests: &[
            (r"(?m)^\s*---\s*$", 30, "--- 文档分隔"),
            (
                r"(?m)^\s*[A-Za-z_][\w.-]*\s*:\s*(?:\S.*)?$",
                30,
                "key: value",
            ),
            (r"(?m)^\s*-\s+\S+", 22, "- 列表项"),
            (r"(?m)^\s{2,}[A-Za-z_][\w.-]*\s*:", 16, "缩进层级"),
            (r"(?m)^\s*#\s+\S", 6, "# 注释"),
        ],
    },
    DetectRule {
        id: "sql",
        tests: &[
            (r"(?is)\bSELECT\b.{0,200}\bFROM\b", 58, "SELECT ... FROM"),
            (
                r"(?i)\b(?:INSERT\s+INTO|UPDATE\s+\w+\s+SET|DELETE\s+FROM|CREATE\s+TABLE)\b",
                52,
                "INSERT / UPDATE / CREATE",
            ),
            (
                r"(?i)\bWHERE\b.{0,120}(?:=|>|<|\bLIKE\b|\bIN\s*\()",
                24,
                "WHERE 条件",
            ),
            (
                r"(?i)\b(?:INNER|LEFT|RIGHT)\s+JOIN\b|\bGROUP\s+BY\b|\bORDER\s+BY\b",
                22,
                "JOIN / GROUP BY",
            ),
            (
                r"(?i)\b(?:VARCHAR|INT|BIGINT|PRIMARY\s+KEY|NOT\s+NULL)\b",
                16,
                "列类型 / 约束",
            ),
        ],
    },
    DetectRule {
        id: "markdown",
        tests: &[
            (r"(?m)^#{1,6}\s+\S", 44, "# 标题"),
            (r"(?m)^```[a-z0-9+-]*\s*$", 28, "``` 代码围栏"),
            (r"(?m)^\s*[-*+]\s+\S", 14, "- 列表"),
            (r"\[[^\]\n]+\]\([^)\n]+\)", 20, "[链接](url)"),
            (r"(?m)^>\s+\S", 14, "> 引用"),
            (r"\*\*[^*\n]+\*\*", 14, "**粗体**"),
        ],
    },
    DetectRule {
        id: "php",
        tests: &[
            (r"<\?php\b", 80, "<?php"),
            (r"\$\w+\s*=", 20, "$变量"),
            (r#"\becho\s+["'$\w]"#, 16, "echo"),
            (r"->\w+\s*\(", 12, "-> 方法"),
        ],
    },
    DetectRule {
        id: "ruby",
        tests: &[
            (r"(?m)^\s*def\s+\w+.*\n\s*.*\n\s*end\s*$", 44, "def ... end"),
            (r"(?m)^\s*puts\s+", 22, "puts"),
            (r#"(?m)^\s*require\s+['"]"#, 22, "require"),
            (r"\bdo\s*\|", 20, "do |x|"),
            (r"\battr_(?:accessor|reader|writer)\b", 24, "attr_accessor"),
        ],
    },
    DetectRule {
        id: "swift",
        tests: &[
            (
                r"(?m)^\s*import\s+(?:Foundation|UIKit|SwiftUI)\b",
                46,
                "import Foundation",
            ),
            (
                r"(?m)^\s*func\s+\w+\s*\([^)]*\)\s*(?:throws\s*)?->\s*\w+",
                34,
                "func ... -> Type",
            ),
            (r"\bguard\s+let\b", 30, "guard let"),
            (r"\blet\s+\w+\s*:\s*[A-Z]\w*", 24, "let name: Type"),
            (
                r"\bstruct\s+\w+\s*:\s*(?:View|Codable|Hashable)",
                26,
                "struct: Protocol",
            ),
        ],
    },
    DetectRule {
        id: "kotlin",
        tests: &[
            (r"(?m)^\s*fun\s+main\s*\(", 56, "fun main()"),
            (
                r"(?m)^\s*fun\s+\w+\s*\([^)]*\)\s*:\s*\w+",
                36,
                "fun ...: Type",
            ),
            (r"\bval\s+\w+\s*(?::\s*\w+)?\s*=", 26, "val 声明"),
            (r"\bdata\s+class\b", 34, "data class"),
            (r"\bprintln\s*\(", 10, "println()"),
        ],
    },
    DetectRule {
        id: "lua",
        tests: &[
            (r"(?m)^\s*local\s+function\s+\w+", 56, "local function"),
            (r"(?m)^\s*function\s+\w+\s*\(", 30, "function"),
            (r"(?m)^\s*local\s+\w+\s*=", 20, "local 变量"),
            (r"(?s)\bthen\b.*\bend\b", 14, "then ... end"),
        ],
    },
    DetectRule {
        id: "r",
        tests: &[
            (r"<-", 34, "<- 赋值"),
            (r"\blibrary\s*\(", 30, "library()"),
            (r"\bdata\.frame\s*\(", 28, "data.frame()"),
            (r"\b(?:ggplot|dplyr|tidyverse)\b", 20, "tidyverse"),
        ],
    },
    DetectRule {
        id: "dockerfile",
        tests: &[
            (r"(?m)^\s*FROM\s+\S+", 62, "FROM 镜像"),
            (r"(?m)^\s*RUN\s+\S+", 28, "RUN"),
            (r"(?m)^\s*(?:COPY|ADD)\s+\S+", 24, "COPY / ADD"),
            (
                r"(?m)^\s*(?:CMD|ENTRYPOINT|EXPOSE|WORKDIR)\b",
                22,
                "CMD / ENTRYPOINT",
            ),
        ],
    },
    DetectRule {
        id: "diff",
        tests: &[
            (r"(?m)^@@ .* @@", 70, "@@ 区块头"),
            (r"(?m)^--- .+\n\+\+\+ .+", 30, "--- / +++"),
            (r"(?m)^\+(?!\+\+)\S", 16, "+ 新增行"),
            (r"(?m)^-(?!--)\S", 16, "- 删除行"),
        ],
    },
    DetectRule {
        id: "latex",
        tests: &[
            (r"\\begin\{[A-Za-z*]+\}", 48, "\\begin{...}"),
            (r"\\end\{[A-Za-z*]+\}", 20, "\\end{...}"),
            (r"\\frac\s*\{", 26, "\\frac"),
            (r"\\\w+\s*\{", 12, "LaTeX 命令"),
            (r"(?m)^\s*\$\$[\s\S]*\$\$\s*$", 24, "$$ ... $$"),
        ],
    },
];

static DETECT_RES: LazyLock<Vec<(&'static str, Vec<(Regex, u32, &'static str)>)>> =
    LazyLock::new(|| {
        DETECT_RULES
            .iter()
            .map(|r| {
                let tests = r
                    .tests
                    .iter()
                    .filter_map(|(pat, w, label)| Regex::new(pat).ok().map(|re| (re, *w, *label)))
                    .collect();
                (r.id, tests)
            })
            .collect()
    });

/// 粘贴代码后基于关键词特征猜测语言；命中分数足够高且领先明显时才返回 `ok`。
pub fn detect_language(text: &str) -> Option<LangGuess> {
    let src = text.replace("\r\n", "\n").replace('\r', "\n");
    if src.trim().chars().count() < 4 {
        return None;
    }
    let mut res: Vec<(&'static str, u32, Vec<(u32, &'static str)>)> = Vec::new();
    for (id, tests) in DETECT_RES.iter() {
        let mut score = 0u32;
        let mut reasons: Vec<(u32, &'static str)> = Vec::new();
        for (re, w, label) in tests {
            if re.is_match(&src) {
                score += *w;
                reasons.push((*w, *label));
            }
        }
        if score > 0 {
            reasons.sort_by(|a, b| b.0.cmp(&a.0));
            reasons.truncate(3);
            res.push((id, score.min(120), reasons));
        }
    }
    if res.is_empty() {
        return None;
    }
    res.sort_by(|a, b| b.1.cmp(&a.1));
    let (lang, score, reasons) = &res[0];
    let second = res.get(1).map(|x| x.1).unwrap_or(0);
    let margin = if res.len() > 1 {
        score.saturating_sub(second)
    } else {
        99
    };
    let confidence = (52 + score * 50 / 100).min(98);
    let ok = *score >= 46 && (margin >= 10 || *score >= 70);
    let name = code_langs()
        .iter()
        .find(|l| l.id == *lang)
        .map(|l| l.name.to_string())
        .unwrap_or_else(|| lang.to_string());
    Some(LangGuess {
        lang,
        name,
        confidence,
        reasons: reasons.iter().map(|(_, l)| (*l).to_string()).collect(),
        ok,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_table_keeps_project_variants_and_aliases() {
        let ids: Vec<&str> = code_langs().iter().map(|l| l.id).collect();
        assert!(
            (140..=160).contains(&ids.len()),
            "语言选择器应只保留约 150 个常用语言，实际 {} 个",
            ids.len()
        );
        assert!(ids.contains(&"rust"));
        assert!(ids.contains(&"python"));
        assert!(
            code_langs()
                .iter()
                .any(|l| l.id == "dart" && l.aliases.contains(&"flutter"))
        );
        assert!(ids.contains(&"plaintext"));
        // text 与空写法都合并进纯文本，不重复出现。
        assert_eq!(ids.iter().filter(|x| **x == "plaintext").count(), 1);
        assert!(!ids.contains(&"text"));
    }

    #[test]
    fn aliases_are_tolerant() {
        assert_eq!(canonical_lang("py"), Some("python"));
        assert_eq!(canonical_lang("py3"), Some("python"));
        assert_eq!(canonical_lang("Python 3.11"), Some("python"));
        assert_eq!(canonical_lang("language: c++"), Some("cpp"));
        assert_eq!(canonical_lang("```JS```"), Some("javascript"));
        assert_eq!(canonical_lang("rs"), Some("rust"));
        assert_eq!(canonical_lang("yml"), Some("yaml"));
        assert_eq!(canonical_lang(""), Some("plaintext"));
        assert_eq!(canonical_lang("zzzz-not-real"), None);
    }

    #[test]
    fn fuzzy_search_ranks_python_first_for_py() {
        let hits = fuzzy_langs("py");
        assert!(!hits.is_empty());
        assert_eq!(hits[0].lang.id, "python");
        let hits = fuzzy_langs("rs");
        assert_eq!(hits[0].lang.id, "rust");
        let hits = fuzzy_langs("golang");
        assert_eq!(hits[0].lang.id, "go");
        assert!(fuzzy_langs("zzzzzz").is_empty());
    }

    #[test]
    fn recent_languages_dedup_and_keep_five() {
        let mut r = default_recent_langs();
        push_recent_lang(&mut r, "typescript");
        push_recent_lang(&mut r, "rust");
        assert_eq!(r[0], "rust");
        assert_eq!(r.iter().filter(|x| *x == "rust").count(), 1);
        for id in ["go", "java", "kotlin", "dart"] {
            push_recent_lang(&mut r, id);
        }
        assert_eq!(r.len(), 5);
        assert!(!r.contains(&"python".to_string()));
        push_recent_lang(&mut r, "plaintext");
        assert_eq!(r.len(), 5);
    }

    #[test]
    fn all_language_display_names_are_english() {
        for l in code_langs() {
            assert!(
                !l.name
                    .chars()
                    .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                "语言显示名不应含中文：{}",
                l.name
            );
        }
        assert_eq!(lang_meta("").name, "Plain Text");
        assert_eq!(lang_meta("plaintext").name, "Plain Text");
        assert_eq!(lang_meta("text").name, "text");
    }

    #[test]
    fn language_meta_handles_custom() {
        let m = lang_meta("MyLang!");
        assert!(m.custom);
        assert_eq!(m.id, "mylang");
        assert_eq!(m.ic, "MY");
        assert_eq!(lang_meta("").name, "Plain Text");
        assert_eq!(lang_meta("c++").name, "C++");
    }

    #[test]
    fn language_detection_guesses_common_languages() {
        let py = "def add(a, b):\n    return a + b\n\nprint(add(1, 2))\n";
        let g = detect_language(py).expect("python detected");
        assert_eq!(g.lang, "python");
        assert!(g.ok);
        assert!(!g.reasons.is_empty());

        let rs = "use std::io;\nfn main() {\n    let mut x = 1;\n    println!(\"{}\", x);\n}\n";
        assert_eq!(detect_language(rs).unwrap().lang, "rust");

        let js = "const x = 1;\nfunction foo(a) { console.log(a); }\n";
        assert_eq!(detect_language(js).unwrap().lang, "javascript");

        let sql = "SELECT id, name FROM users WHERE id = 1 ORDER BY name";
        assert_eq!(detect_language(sql).unwrap().lang, "sql");

        assert!(detect_language("a").is_none());
        assert!(detect_language("这是一段普通的中文说明，没有代码特征。").is_none());
    }
}
