//! 自研词法着色：把代码渲染成带颜色的 `LayoutJob`，不依赖 syntect。
//! 展示态给每行末尾补 `\n`，让区块底部多一行留白、看得更像代码框。

use super::*;
use egui::text::{ByteIndex, LayoutSection};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// 语言专属关键字表。配色族的通用表在这些语言上会漏色（Lua 的 `end`）
/// 或误色（Dockerfile 的大写指令、LaTeX 正文里的 if/in/is），所以先按语言查，查不到再回落到族表。
const DOCKERFILE_KEYWORDS: &[&str] = &[
    "FROM",
    "RUN",
    "CMD",
    "LABEL",
    "MAINTAINER",
    "EXPOSE",
    "ENV",
    "ADD",
    "COPY",
    "ENTRYPOINT",
    "VOLUME",
    "USER",
    "WORKDIR",
    "ARG",
    "ONBUILD",
    "STOPSIGNAL",
    "HEALTHCHECK",
    "SHELL",
    "AS",
    "as",
];
const MAKEFILE_KEYWORDS: &[&str] = &[
    "ifeq", "ifneq", "ifdef", "ifndef", "else", "endif", "include", "define", "endef", "export",
    "unexport", "override", "vpath", "default",
];
const CMAKE_KEYWORDS: &[&str] = &[
    "cmake_minimum_required",
    "project",
    "add_executable",
    "add_library",
    "add_subdirectory",
    "target_link_libraries",
    "target_include_directories",
    "target_compile_definitions",
    "find_package",
    "include_directories",
    "link_directories",
    "set",
    "list",
    "string",
    "option",
    "message",
    "if",
    "elseif",
    "else",
    "endif",
    "foreach",
    "endforeach",
    "while",
    "endwhile",
    "function",
    "endfunction",
    "macro",
    "endmacro",
    "install",
];
const TERRAFORM_KEYWORDS: &[&str] = &[
    "resource",
    "variable",
    "output",
    "locals",
    "module",
    "provider",
    "data",
    "terraform",
    "backend",
    "provisioner",
    "dynamic",
    "lifecycle",
    "count",
    "for_each",
    "depends_on",
    "true",
    "false",
    "null",
];
const NGINX_KEYWORDS: &[&str] = &[
    "server",
    "location",
    "upstream",
    "http",
    "events",
    "stream",
    "worker_processes",
    "if",
    "set",
    "return",
    "rewrite",
    "proxy_pass",
    "fastcgi_pass",
    "root",
    "listen",
    "include",
    "types",
    "map",
    "geo",
    "auth_basic",
];
const LUA_KEYWORDS: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in",
    "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while", "self",
];
const HASKELL_KEYWORDS: &[&str] = &[
    "case",
    "class",
    "data",
    "default",
    "deriving",
    "do",
    "else",
    "forall",
    "import",
    "in",
    "instance",
    "let",
    "module",
    "newtype",
    "of",
    "qualified",
    "then",
    "type",
    "where",
];
const LISP_KEYWORDS: &[&str] = &[
    "and",
    "apply",
    "cond",
    "defmacro",
    "defparameter",
    "defun",
    "defvar",
    "do",
    "dolist",
    "dotimes",
    "funcall",
    "if",
    "lambda",
    "let",
    "let*",
    "loop",
    "not",
    "or",
    "progn",
    "provide",
    "require",
    "return",
    "setq",
    "t",
    "unless",
    "use-package",
    "when",
];
const CLOJURE_KEYWORDS: &[&str] = &[
    "def",
    "defn",
    "defmacro",
    "defmethod",
    "defmulti",
    "defprotocol",
    "defrecord",
    "deftype",
    "do",
    "doseq",
    "for",
    "if",
    "if-let",
    "let",
    "loop",
    "ns",
    "recur",
    "require",
    "try",
    "when",
    "when-let",
    "fn",
    "false",
    "nil",
    "true",
];
const RUBY_KEYWORDS: &[&str] = &[
    "alias", "and", "begin", "break", "case", "class", "def", "defined", "do", "else", "elsif",
    "end", "ensure", "for", "if", "in", "module", "next", "nil", "not", "or", "redo", "require",
    "rescue", "retry", "return", "self", "super", "then", "true", "false", "undef", "unless",
    "until", "when", "while", "yield",
];
const GO_KEYWORDS: &[&str] = &[
    "break",
    "case",
    "chan",
    "const",
    "continue",
    "default",
    "defer",
    "else",
    "fallthrough",
    "for",
    "func",
    "go",
    "goto",
    "if",
    "import",
    "interface",
    "map",
    "package",
    "range",
    "return",
    "select",
    "struct",
    "switch",
    "type",
    "var",
    "nil",
    "true",
    "false",
    "iota",
];
const LATEX_KEYWORDS: &[&str] = &[
    "begin",
    "end",
    "documentclass",
    "usepackage",
    "section",
    "subsection",
    "subsubsection",
    "chapter",
    "part",
    "title",
    "author",
    "date",
    "maketitle",
    "tableofcontents",
    "item",
    "itemize",
    "enumerate",
    "description",
    "caption",
    "label",
    "ref",
    "eqref",
    "cite",
    "textbf",
    "textit",
    "emph",
    "frac",
    "sum",
    "int",
    "includegraphics",
    "newcommand",
    "renewcommand",
    "centering",
];
const MATLAB_KEYWORDS: &[&str] = &[
    "and",
    "break",
    "case",
    "catch",
    "continue",
    "else",
    "elseif",
    "end",
    "false",
    "for",
    "function",
    "global",
    "if",
    "otherwise",
    "parfor",
    "persistent",
    "return",
    "switch",
    "true",
    "try",
    "while",
];
const JULIA_KEYWORDS: &[&str] = &[
    "abstract",
    "begin",
    "break",
    "catch",
    "const",
    "continue",
    "do",
    "else",
    "elseif",
    "end",
    "export",
    "false",
    "finally",
    "for",
    "function",
    "global",
    "if",
    "import",
    "in",
    "isa",
    "let",
    "local",
    "macro",
    "missing",
    "module",
    "mutable",
    "nothing",
    "primitive",
    "quote",
    "return",
    "struct",
    "true",
    "try",
    "using",
    "where",
    "while",
];
const R_KEYWORDS: &[&str] = &[
    "TRUE", "FALSE", "NULL", "NA", "NaN", "Inf", "break", "else", "for", "function", "if", "in",
    "library", "next", "repeat", "require", "return", "source", "while",
];
const ELIXIR_KEYWORDS: &[&str] = &[
    "alias",
    "and",
    "case",
    "cond",
    "def",
    "defdelegate",
    "defimpl",
    "defmacro",
    "defmodule",
    "defp",
    "defprotocol",
    "defstruct",
    "do",
    "else",
    "end",
    "false",
    "for",
    "fn",
    "if",
    "import",
    "in",
    "nil",
    "not",
    "or",
    "raise",
    "receive",
    "require",
    "rescue",
    "self",
    "true",
    "try",
    "unless",
    "unquote",
    "use",
    "when",
    "with",
];
const SOLIDITY_KEYWORDS: &[&str] = &[
    "abstract",
    "address",
    "assert",
    "bool",
    "bytes",
    "calldata",
    "constructor",
    "contract",
    "delete",
    "emit",
    "enum",
    "event",
    "external",
    "fallback",
    "for",
    "function",
    "if",
    "immutable",
    "import",
    "interface",
    "internal",
    "library",
    "mapping",
    "memory",
    "modifier",
    "new",
    "payable",
    "pragma",
    "private",
    "public",
    "pure",
    "require",
    "revert",
    "return",
    "returns",
    "storage",
    "struct",
    "throw",
    "uint",
    "view",
    "while",
];
const GRAPHQL_KEYWORDS: &[&str] = &[
    "directive",
    "enum",
    "extend",
    "fragment",
    "input",
    "interface",
    "mutation",
    "on",
    "query",
    "repeatable",
    "scalar",
    "schema",
    "subscription",
    "type",
    "union",
];

/// 代码块语言专属的关键字表；未列出的语言用所属族的通用表。
pub(super) fn keywords_for(lang: &str) -> &'static [&'static str] {
    match lang_key(lang).as_str() {
        "dockerfile" | "docker" | "containerfile" => DOCKERFILE_KEYWORDS,
        "makefile" | "make" | "gmake" | "bsdmake" | "mk" => MAKEFILE_KEYWORDS,
        "cmake" | "cmakelists" => CMAKE_KEYWORDS,
        "terraform" | "tf" | "tfvars" | "hcl" | "nomad" | "vault" => TERRAFORM_KEYWORDS,
        "nginx" | "apache" | "httpd" | "htaccess" | "caddy" | "caddyfile" => NGINX_KEYWORDS,
        "lua" | "luau" | "openresty" => LUA_KEYWORDS,
        "haskell" | "hs" | "cabal" => HASKELL_KEYWORDS,
        "lisp" | "common-lisp" | "scheme" | "scm" | "racket" | "rkt" | "elisp" | "emacs"
        | "emacs-lisp" => LISP_KEYWORDS,
        "clojure" | "clj" | "cljs" => CLOJURE_KEYWORDS,
        "ruby" | "rb" | "jruby" | "rails" | "rake" | "gemfile" => RUBY_KEYWORDS,
        "go" | "golang" => GO_KEYWORDS,
        "latex" | "tex" | "ltx" | "cls" | "sty" | "dtx" | "beamer" | "bibtex" | "bib" => {
            LATEX_KEYWORDS
        }
        "matlab" | "octave" | "scilab" => MATLAB_KEYWORDS,
        "julia" | "jl" => JULIA_KEYWORDS,
        "r" | "rlang" | "rscript" => R_KEYWORDS,
        "elixir" | "ex" | "exs" | "phoenix" => ELIXIR_KEYWORDS,
        "solidity" | "sol" | "evm" => SOLIDITY_KEYWORDS,
        "graphql" | "gql" | "apollo" => GRAPHQL_KEYWORDS,
        _ => family_keywords(lang_family(lang)),
    }
}

/// 各语言的关键字表。大小写敏感：SQL 用大写，其余多为小写。
/// 按语言族区分，避免把 A 语言的关键字误标到 B 语言。
fn family_keywords(family: LangFamily) -> &'static [&'static str] {
    match family {
        LangFamily::Rust => &[
            "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
            "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
            "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super",
            "trait", "true", "type", "unsafe", "use", "where", "while",
        ],
        LangFamily::Python => &[
            "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
            "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import",
            "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return",
            "self", "True", "try", "while", "with", "yield",
        ],
        LangFamily::JavaScript => &[
            "as",
            "async",
            "await",
            "break",
            "case",
            "catch",
            "class",
            "const",
            "continue",
            "default",
            "delete",
            "do",
            "else",
            "enum",
            "export",
            "extends",
            "false",
            "finally",
            "for",
            "from",
            "function",
            "if",
            "implements",
            "import",
            "in",
            "instanceof",
            "interface",
            "let",
            "new",
            "null",
            "of",
            "private",
            "protected",
            "public",
            "readonly",
            "return",
            "static",
            "super",
            "switch",
            "this",
            "throw",
            "true",
            "try",
            "typeof",
            "undefined",
            "var",
            "void",
            "while",
            "yield",
        ],
        LangFamily::CLike => &[
            "auto",
            "bool",
            "break",
            "byte",
            "case",
            "catch",
            "char",
            "class",
            "const",
            "continue",
            "default",
            "delete",
            "do",
            "double",
            "else",
            "enum",
            "extends",
            "false",
            "final",
            "finally",
            "float",
            "for",
            "foreach",
            "func",
            "goto",
            "if",
            "implements",
            "import",
            "int",
            "interface",
            "long",
            "namespace",
            "new",
            "nullptr",
            "NULL",
            "package",
            "private",
            "protected",
            "public",
            "return",
            "short",
            "sizeof",
            "static",
            "struct",
            "super",
            "switch",
            "template",
            "this",
            "throw",
            "true",
            "try",
            "typedef",
            "typename",
            "unsigned",
            "using",
            "var",
            "virtual",
            "void",
            "while",
        ],
        LangFamily::Css => &[
            "@import",
            "@media",
            "@keyframes",
            "@font-face",
            "from",
            "to",
            "important",
            "inherit",
            "initial",
            "none",
            "auto",
            "solid",
            "dashed",
            "block",
            "flex",
            "grid",
            "absolute",
            "relative",
            "fixed",
            "center",
            "bold",
            "italic",
        ],
        LangFamily::Data => &[
            "true", "false", "null", "True", "False", "None", "yes", "no", "on", "off",
        ],
        LangFamily::Shell => &[
            "alias", "break", "case", "cd", "continue", "declare", "do", "done", "echo", "elif",
            "else", "esac", "exit", "export", "false", "fi", "for", "function", "if", "in",
            "local", "readonly", "return", "set", "source", "then", "true", "unset", "while",
        ],
        LangFamily::Sql => &[
            "ADD",
            "ALL",
            "ALTER",
            "AND",
            "AS",
            "ASC",
            "AVG",
            "BETWEEN",
            "BY",
            "CASE",
            "COUNT",
            "CREATE",
            "CROSS",
            "DATABASE",
            "DEFAULT",
            "DELETE",
            "DESC",
            "DISTINCT",
            "DROP",
            "ELSE",
            "END",
            "EXISTS",
            "FALSE",
            "FROM",
            "FULL",
            "GROUP",
            "HAVING",
            "IN",
            "INDEX",
            "INNER",
            "INSERT",
            "INTO",
            "IS",
            "JOIN",
            "KEY",
            "LEFT",
            "LIKE",
            "LIMIT",
            "MAX",
            "MIN",
            "NOT",
            "NULL",
            "OFFSET",
            "ON",
            "OR",
            "ORDER",
            "OUTER",
            "PRIMARY",
            "REFERENCES",
            "RIGHT",
            "SELECT",
            "SET",
            "SUM",
            "TABLE",
            "THEN",
            "TRUE",
            "UNION",
            "UPDATE",
            "VALUES",
            "VIEW",
            "WHERE",
        ],
        LangFamily::Markup | LangFamily::Generic => &[],
    }
}

/// 从 `i` 起是否等于 `pat`（ASCII 大小写不敏感，让 batch 的 `rem` 也认 REM）。
fn matches_at(c: &[char], i: usize, pat: &str) -> bool {
    let mut k = i;
    for b in pat.chars() {
        match c.get(k) {
            Some(a) if a.eq_ignore_ascii_case(&b) => k += 1,
            _ => return false,
        }
    }
    true
}

/// 从 `i` 起是否是行注释（注释前缀按语言取自 `line_comments_for`）。
/// 前缀以字母结尾的（`rem`、`dnl`）要求后面是行尾或空白，否则 `remote` 会被当注释。
fn line_comment_at(prefixes: &[&str], c: &[char], i: usize) -> bool {
    prefixes.iter().any(|p| {
        if !matches_at(c, i, p) {
            return false;
        }
        let next = c.get(i + p.chars().count());
        !p.ends_with(|ch: char| ch.is_alphanumeric())
            || matches!(next, None | Some(' ') | Some('\t'))
    })
}

/// 从 `i` 起是否到了块注释的结束串，返回结束串之后的下标。
fn find_seq(c: &[char], from: usize, seq: &str) -> Option<usize> {
    let n = seq.chars().count();
    (from..=c.len().saturating_sub(n)).find(|&k| matches_at(c, k, seq))
}

pub fn code_job(code: &str, lang: &str, theme: &Theme) -> LayoutJob {
    code_job_impl(code, lang, theme, true)
}

/// 编辑态用的高亮排版：**文本与缓冲区逐字符一致**（不补行尾换行），
/// 否则 TextEdit 的光标/选中会按错位的字符下标走。
pub fn code_job_edit(code: &str, lang: &str, theme: &Theme) -> LayoutJob {
    code_job_impl(code, lang, theme, false)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CodeJobKey {
    code_hash: u64,
    code_len: usize,
    lang_hash: u64,
    trailing_newline: bool,
    dark: bool,
    mono_bits: u32,
    text: [u8; 4],
    dim: [u8; 4],
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

struct CodeJobCache {
    map: HashMap<CodeJobKey, (LayoutJob, u64)>,
    tick: u64,
}

/// 静态代码块的 Syntax LayoutJob 缓存：视口内每个代码块每帧都会走
/// `code_job()`，而 egui 只缓存「排版结果」、不缓存 tokenize。
/// 这里按内容 + 语言 + 主题 + 是否补尾换行缓存 tokenize 结果，命中时
/// 只需克隆一份 job（远低于逐行 `Vec<char>` 与关键字切分的成本）。
fn code_job_cache() -> &'static Mutex<CodeJobCache> {
    static CACHE: OnceLock<Mutex<CodeJobCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(CodeJobCache {
            map: HashMap::new(),
            tick: 0,
        })
    })
}

fn code_job_key(code: &str, lang: &str, theme: &Theme, trailing_newline: bool) -> CodeJobKey {
    CodeJobKey {
        code_hash: fnv1a(code.as_bytes()),
        code_len: code.len(),
        lang_hash: fnv1a(lang.as_bytes()),
        trailing_newline,
        dark: matches!(theme.kind, crate::theme::ThemeKind::Dark),
        mono_bits: theme.mono.to_bits(),
        text: [
            theme.text.r(),
            theme.text.g(),
            theme.text.b(),
            theme.text.a(),
        ],
        dim: [theme.dim.r(), theme.dim.g(), theme.dim.b(), theme.dim.a()],
    }
}

pub(super) fn code_job_impl(
    code: &str,
    lang: &str,
    theme: &Theme,
    trailing_newline: bool,
) -> LayoutJob {
    let key = code_job_key(code, lang, theme, trailing_newline);
    if let Ok(mut cache) = code_job_cache().lock() {
        cache.tick = cache.tick.wrapping_add(1);
        let now = cache.tick;
        if let Some((job, tick)) = cache.map.get_mut(&key) {
            *tick = now;
            return job.clone();
        }
    }
    let job = build_code_job(code, lang, theme, trailing_newline);
    if let Ok(mut cache) = code_job_cache().lock() {
        cache.tick = cache.tick.wrapping_add(1);
        let now = cache.tick;
        // 256 项足够覆盖视口内的代码块；超出时按最久未使用淘汰，
        // 避免连续输入产生的大量中间版本无限占内存。
        while cache.map.len() >= 256 {
            let Some(oldest) = cache
                .map
                .iter()
                .min_by_key(|(_, (_, tick))| *tick)
                .map(|(k, _)| *k)
            else {
                break;
            };
            cache.map.remove(&oldest);
        }
        cache.map.insert(key, (job.clone(), now));
    }
    job
}

fn build_code_job(code: &str, lang: &str, theme: &Theme, trailing_newline: bool) -> LayoutJob {
    let family = lang_family(lang);
    let kw = keywords_for(lang);
    let [
        kw_color,
        str_color,
        num_color,
        comment_color,
        fun_color,
        type_color,
    ] = theme.syntax(lang);
    let markup = matches!(family, LangFamily::Markup);
    let css = matches!(family, LangFamily::Css);
    let data = matches!(family, LangFamily::Data);
    // 注释语法按语言查，而不是按配色族：同族之间差异比关键字还大（LaTeX 的 %、Lisp 的 ;、batch 的 rem）。
    let line_comments = line_comments_for(lang);
    let block = block_comment_for(lang);

    let mut job = LayoutJob::default();
    // 代码行常没有空格，允许在任意字符处换行以适配窄窗口。
    job.wrap.break_anywhere = true;
    let lines: Vec<&str> = code.split('\n').collect();
    // 跨行块注释状态：记着当前块注释的结束串。
    let mut in_block: Option<&'static str> = None;

    for (n, line) in lines.iter().enumerate() {
        let c: Vec<char> = line.chars().collect();
        let mut i = 0usize;
        while i < c.len() {
            // 块注释中：找结束串
            if let Some(close) = in_block {
                let n_close = close.chars().count();
                match find_seq(&c, i, close) {
                    Some(pos) => {
                        let end = pos + n_close;
                        let rest: String = c[i..end].iter().collect();
                        let mut f = theme.mono_fmt();
                        f.color = comment_color;
                        job.append(&rest, 0.0, f);
                        i = end;
                        in_block = None;
                    }
                    None => {
                        let rest: String = c[i..].iter().collect();
                        let mut f = theme.mono_fmt();
                        f.color = comment_color;
                        job.append(&rest, 0.0, f);
                        break;
                    }
                }
                continue;
            }
            // 块注释开始（先于行注释：Lua 的 --[[ 前面就是 --）
            if let Some((open, close)) = block
                && matches_at(&c, i, open)
            {
                in_block = Some(close);
                let n_open = open.chars().count();
                let rest: String = c[i..i + n_open].iter().collect();
                let mut f = theme.mono_fmt();
                f.color = comment_color;
                job.append(&rest, 0.0, f);
                i += n_open;
                continue;
            }
            // 行注释
            if line_comment_at(line_comments, &c, i) {
                let rest: String = c[i..].iter().collect();
                let mut f = theme.mono_fmt();
                f.color = comment_color;
                job.append(&rest, 0.0, f);
                break;
            }
            // 字符串（含引号）
            if c[i] == '"' || c[i] == '\'' || c[i] == '`' {
                let q = c[i];
                let mut j = i + 1;
                while j < c.len() && c[j] != q {
                    j += 1;
                }
                let end = (j + 1).min(c.len());
                let s: String = c[i..end].iter().collect();
                let mut f = theme.mono_fmt();
                f.color = str_color;
                job.append(&s, 0.0, f);
                i = end;
                continue;
            }
            // HTML/XML 标签：<tag 的标签名用类型色
            if markup
                && c[i] == '<'
                && i + 1 < c.len()
                && (c[i + 1].is_alphabetic() || c[i + 1] == '/')
            {
                let mut j = i + 1;
                if c[j] == '/' {
                    j += 1;
                }
                while j < c.len() && (c[j].is_alphanumeric() || c[j] == '-' || c[j] == ':') {
                    j += 1;
                }
                let s: String = c[i..j].iter().collect();
                let mut f = theme.mono_fmt();
                f.color = type_color;
                job.append(&s, 0.0, f);
                i = j;
                continue;
            }
            // 标识符 / 数字
            if c[i].is_alphanumeric() || c[i] == '_' {
                let mut j = i;
                while j < c.len() && (c[j].is_alphanumeric() || c[j] == '_') {
                    j += 1;
                }
                let tok: String = c[i..j].iter().collect();
                let is_num = tok
                    .chars()
                    .next()
                    .map(|x| x.is_ascii_digit())
                    .unwrap_or(false);
                let is_kw = kw.contains(&tok.as_str());
                // 下一个非空白字符是 '(' → 函数名；大写开头 → 类型/常量
                let next = c[j..].iter().find(|&&x| !x.is_whitespace()).copied();
                let is_call = next == Some('(');
                let is_type = tok.chars().next().is_some_and(|x| x.is_uppercase());
                // YAML 的 key: / CSS 的 属性:
                let is_prop = (data || css) && next == Some(':');
                let (color, bold) = if is_num {
                    (num_color, false)
                } else if is_kw {
                    (kw_color, true)
                } else if is_call {
                    (fun_color, false)
                } else if is_type {
                    (type_color, false)
                } else if is_prop {
                    (fun_color, false)
                } else {
                    (theme.text, false)
                };
                let mut f = theme.mono_fmt();
                f.color = color;
                if bold {
                    // JetBrains Mono 是静态字重，wght 轴对它无效；切到随包内置
                    // 的 JetBrains Mono Bold 字族，关键字才真的会变粗。
                    f.font_id.family = egui::FontFamily::Name("markd-code-bold".into());
                }
                job.append(&tok, 0.0, f);
                i = j;
                continue;
            }
            let mut f = theme.mono_fmt();
            f.color = theme.dim;
            job.append(&c[i].to_string(), 0.0, f);
            i += 1;
        }
        // 编辑态不补最后一行之后的换行，保证 job.text 与缓冲区完全一致
        if trailing_newline || n + 1 < lines.len() {
            job.append("\n", 0.0, theme.mono_fmt());
        }
    }
    if code.is_empty() && trailing_newline {
        job.append(" ", 0.0, theme.mono_fmt());
    }
    job
}

/// 部分源码模式（代码块编辑态）下，把超长内嵌数据行（架构图本地图片的
/// `data:image/svg+xml;base64,...`，可达几千行）视觉折叠成一行摘要。
///
/// 关键约束：`LayoutJob::text` 必须与 TextEdit 缓冲区逐字节一致，否则光标/
/// 选中会按下标错位。所以这里**不改动 text 的任何字符**，只把超长行中间段的
/// section 用极小字号 + 负字距渲染：字符还在、位置仍对，但视觉上压成一条细线。
/// 首尾各保留一段可读内容，形成 `@image n1 data:...base64,` + 细线 + `...尾`。
const FOLD_LINE_THRESHOLD: usize = 240;
const FOLD_KEEP_HEAD: usize = 42;
const FOLD_KEEP_TAIL: usize = 16;
/// 折叠段字号与字距：探测确认 0.1pt + -2.0 能把 6000 字符压成 1 行（13pt 时是 79 行）。
const FOLD_FONT_SIZE: f32 = 0.1;
const FOLD_LETTER_SPACING: f32 = -2.0;

/// 找出每个超长 data URI 行里需要折叠的字节区间 `[head_end, tail_start)`。
fn fold_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut line_byte = 0usize;
    for line in text.split('\n') {
        let chars: Vec<char> = line.chars().collect();
        if chars.len() > FOLD_LINE_THRESHOLD
            && (line.contains("data:image/") || line.contains(";base64,"))
        {
            let head_bytes: usize = chars[..FOLD_KEEP_HEAD.min(chars.len())]
                .iter()
                .map(|c| c.len_utf8())
                .sum();
            let tail_bytes: usize = chars[chars.len().saturating_sub(FOLD_KEEP_TAIL)..]
                .iter()
                .map(|c| c.len_utf8())
                .sum();
            let start = line_byte + head_bytes;
            let end = line_byte + line.len() - tail_bytes;
            if end > start {
                ranges.push((start, end));
            }
        }
        line_byte += line.len() + 1; // + '\n'
    }
    ranges
}

/// 在 `code_job_edit` 基础上折叠超长 data URI 行。文本不变，只改渲染格式。
pub fn code_job_edit_folded(code: &str, lang: &str, theme: &Theme) -> LayoutJob {
    let job = code_job_edit(code, lang, theme);
    let ranges = fold_ranges(&job.text);
    if ranges.is_empty() {
        return job;
    }

    let mut folded_fmt = theme.mono_fmt();
    folded_fmt.font_id.size = FOLD_FONT_SIZE;
    folded_fmt.extra_letter_spacing = FOLD_LETTER_SPACING;
    folded_fmt.color = theme.dim;

    // 把每个 section 按折叠区间切成 [正常|折叠|正常|...]，逐字节覆盖原 text。
    let mut sections = Vec::with_capacity(job.sections.len() + ranges.len() * 2);
    for section in &job.sections {
        let s = section.byte_range.start.0;
        let e = section.byte_range.end.0;
        let mut cursor = s;
        for &(fs, fe) in &ranges {
            if fe <= cursor || fs >= e {
                continue;
            }
            let normal_end = fs.min(e);
            if normal_end > cursor {
                sections.push(LayoutSection {
                    leading_space: if cursor == s {
                        section.leading_space
                    } else {
                        0.0
                    },
                    byte_range: ByteIndex(cursor)..ByteIndex(normal_end),
                    format: section.format.clone(),
                });
            }
            let fold_start = fs.max(cursor);
            let fold_end = fe.min(e);
            if fold_end > fold_start {
                sections.push(LayoutSection {
                    leading_space: 0.0,
                    byte_range: ByteIndex(fold_start)..ByteIndex(fold_end),
                    format: folded_fmt.clone(),
                });
            }
            cursor = fold_end;
        }
        if cursor < e {
            sections.push(LayoutSection {
                leading_space: 0.0,
                byte_range: ByteIndex(cursor)..ByteIndex(e),
                format: section.format.clone(),
            });
        }
    }

    let mut folded = job;
    folded.sections = sections;
    folded
}

/// 找出源码里被折叠的超长 data URI 行信息，供 UI 层在 galley 上叠加提示文字。
/// 返回 `(行号, 该行 base64 字节数)`。行号按 `\n` 切分，与折叠后的 galley row 一一对应。
pub fn fold_hint_lines(code: &str) -> Vec<(usize, usize)> {
    let mut hints = Vec::new();
    for (n, line) in code.split('\n').enumerate() {
        let chars: Vec<char> = line.chars().collect();
        if chars.len() > FOLD_LINE_THRESHOLD
            && (line.contains("data:image/") || line.contains(";base64,"))
        {
            // 估算 base64 数据字节数（≈ 字符数 × 3/4），用于显示「128KB」。
            let payload = line.split_once("base64,").map(|(_, b)| b).unwrap_or("");
            let bytes = payload.len() * 3 / 4;
            hints.push((n, bytes));
        }
    }
    hints
}
