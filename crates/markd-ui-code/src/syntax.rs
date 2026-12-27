//! 语法高亮：TextMate 语法分词（syntect）+ VS Code 主题 scope 配色。
//!
//! 代码块、代码组、Front Matter、图表源码与编辑态共用这一套排版结果：
//! - 语法集来自随包内置的完整 Sublime/bat TextMate 语法 dump（198 种语言）；
//! - 主题直接使用 VS Code 默认 Dark+ / Light+ 的 color-theme JSON，
//!   经 `vscode-theme-syntect` 转成 syntect `Theme`，scope→颜色映射与 VS Code 一致；
//! - `SyntaxSet` 与两套主题只在首次高亮时懒加载一次，之后全局复用，绝不每帧重建。
//!
//! 这里只取 syntect 解析出的前景色与 FontStyle（粗体/斜体/下划线）；
//! 代码块背景仍由 Markd 自己的渐变盒子绘制，不把整块刷成 VS Code 编辑器底色。

use super::language::{canonical_language, lang_key};
use crate::theme::{Theme, ThemeKind};
use egui::text::{ByteIndex, LayoutJob, LayoutSection};
use egui::{Color32, FontFamily, Stroke};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Condvar, Mutex, OnceLock};
use syntect::highlighting::{
    FontStyle, Highlighter as SyntectHighlighter, Style, Theme as SyntectTheme,
};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};
use vscode_theme_syntect::parse_vscode_theme;

// 用户选定：VS Code 2026 Dark / Light 主题（由 theme-defaults 的 include 链合并而来）。
const DARK_2026_JSON: &str = include_str!("../../../assets/themes/vscode-2026-dark.json");
const LIGHT_2026_JSON: &str = include_str!("../../../assets/themes/vscode-2026-light.json");
const BAT_SYNTAXES_BIN: &[u8] = include_bytes!("../../../assets/syntaxes/bat-syntaxes.bin");

/// 首次高亮时懒加载并一直复用的资源。
struct VscodeAssets {
    syntaxes: SyntaxSet,
    dark: SyntectTheme,
    light: SyntectTheme,
}

fn load_vscode_theme(json: &str, label: &str) -> SyntectTheme {
    // `vscode-theme-syntect 0.1.1` 的 TokenSettings 没有 camelCase 反序列化，会漏读
    // VS Code 的 `fontStyle`（粗体/斜体/下划线）；另外 syntect 的 FontStyle 没有
    // strikethrough 位，遇到该值会直接让整份主题解析失败。这里在交给转换器前
    // 做一次字段归一：strikethrough 规则降级为普通样式，fontStyle → font_style。
    let normalized = json
        .replace("\"fontStyle\": \"strikethrough\"", "\"font_style\": \"\"")
        .replace("\"fontStyle\"", "\"font_style\"");
    let parsed = parse_vscode_theme(&normalized)
        .unwrap_or_else(|e| panic!("解析 VS Code {label} 主题失败: {e}"));
    SyntectTheme::try_from(parsed)
        .unwrap_or_else(|e| panic!("转换 VS Code {label} 主题为 syntect 主题失败: {e}"))
}

fn assets() -> &'static VscodeAssets {
    static ASSETS: OnceLock<VscodeAssets> = OnceLock::new();
    ASSETS.get_or_init(|| {
        let syntaxes: SyntaxSet = syntect::dumps::from_uncompressed_data(BAT_SYNTAXES_BIN)
            .expect("内置 TextMate 语法集损坏，无法加载 bat-syntaxes.bin");
        VscodeAssets {
            syntaxes,
            dark: load_vscode_theme(DARK_2026_JSON, "2026 Dark"),
            light: load_vscode_theme(LIGHT_2026_JSON, "2026 Light"),
        }
    })
}

impl VscodeAssets {
    fn theme(&self, kind: ThemeKind) -> &SyntectTheme {
        match kind {
            ThemeKind::Dark => &self.dark,
            ThemeKind::Light => &self.light,
        }
    }
}

/// 规范语言 id / 常见写法 → syntect 内置语法名。
///
/// `LANGUAGE_OPTIONS` 保留了 400+ 写法（框架名、文件名、扩展名），
/// 这里只把规范 id 与 syntect 的命名差异对上；别名先经
/// [`canonical_language`] 归一，所以同一个语言的别名一定落到同一套语法。
fn syntect_syntax_name(key: &str) -> Option<&'static str> {
    Some(match key {
        // 纯文本 / 日志 / 差异 / 正则
        "" | "text" | "plaintext" => "Plain Text",
        "log" => "log",
        "diff" => "Diff",
        "regex" | "regexp" => "Regular Expression",
        "jupyter" | "ipynb" => "JSON",
        // 数据 / 配置
        "json" | "jsonc" | "json5" | "jsonl" => "JSON",
        "yaml" => "YAML",
        "toml" => "TOML",
        "ini" => "INI",
        "properties" => "Java Properties",
        "env" => "DotENV",
        "xml" | "xslt" | "svg" | "plist" => "XML",
        "edn" => "Clojure",
        "jsonnet" => "jsonnet",
        "protobuf" => "Protocol Buffer",
        "graphql" => "GraphQL",
        "http" => "HTTP Request and Response",
        "csv" | "tsv" => "Comma Separated Values",
        // 构建 / 运维 / IaC
        "dockerfile" => "Dockerfile",
        "makefile" => "Makefile",
        "cmake" => "CMake",
        "bazel" => "Python",
        "ninja" => "Ninja",
        "nix" => "Nix",
        "terraform" | "hcl" => "Terraform",
        "puppet" => "Puppet",
        "nginx" => "nginx",
        "apache" => "Apache Conf",
        "crontab" => "Crontab",
        "gitignore" => "Git Ignore",
        "gitattributes" => "Git Attributes",
        "gitconfig" => "Git Config",
        // 命令行 / 脚本
        "bash" | "sh" | "zsh" | "ksh" => "Bourne Again Shell (bash)",
        "fish" => "Fish",
        "powershell" => "PowerShell",
        "bat" => "Batch File",
        "awk" => "AWK",
        "jq" => "JQ",
        "tcl" => "Tcl",
        "vim" => "VimL",
        // 主流编程语言
        "rust" => "Rust",
        "c" => "C",
        "cpp" => "C++",
        "objective-c" => "Objective-C",
        "csharp" => "C#",
        "java" => "Java",
        "kotlin" => "Kotlin",
        "scala" => "Scala",
        "groovy" => "Groovy",
        "swift" => "Swift",
        "dart" => "Dart",
        "go" => "Go",
        "python" => "Python",
        "javascript" | "jsx" => "JavaScript (Babel)",
        "typescript" => "TypeScript",
        "tsx" => "TypeScriptReact",
        "php" => "PHP",
        "ruby" => "Ruby",
        "perl" => "Perl",
        "lua" => "Lua",
        "r" => "R",
        "julia" => "Julia",
        "matlab" => "MATLAB",
        "fortran" => "Fortran (Modern)",
        "pascal" => "Pascal",
        "ada" => "Ada",
        "nim" => "Nim",
        "zig" => "Zig",
        "crystal" => "Crystal",
        "d" => "D",
        "actionscript" => "ActionScript",
        "coffeescript" => "CoffeeScript",
        "livescript" => "LiveScript",
        "applescript" => "AppleScript",
        // 函数式 / 学术
        "haskell" => "Haskell",
        "ocaml" | "reason" | "re" => "OCaml",
        "fsharp" => "F#",
        "elixir" => "Elixir",
        "erlang" => "Erlang",
        "clojure" => "Clojure",
        "lisp" | "scheme" | "elisp" => "Lisp",
        "racket" => "Racket",
        "elm" => "Elm",
        "lean" => "Lean",
        // 科学计算 / 统计
        "gnuplot" => "gnuplot",
        // 数据库 / 查询
        "sql" | "mysql" | "postgresql" | "plsql" | "tsql" | "sqlite" | "duckdb" | "clickhouse"
        | "bigquery" | "hive" => "SQL",
        // Web / 样式 / 模板
        "html" => "HTML",
        "css" | "postcss" => "CSS",
        "scss" => "SCSS",
        "sass" => "Sass",
        "less" => "Less",
        "stylus" => "Stylus",
        "vue" => "Vue Component",
        "svelte" => "Svelte",
        "mdx" => "Markdown",
        "haml" => "Ruby Haml",
        "slim" => "Ruby Slim",
        "twig" => "HTML (Twig)",
        "jinja2" => "Jinja2",
        "erb" => "HTML (Rails)",
        "liquid" => "HTML",
        // 标记 / 排版 / 图表
        "markdown" => "Markdown",
        "rst" => "reStructuredText",
        "asciidoc" => "AsciiDoc (Asciidoctor)",
        "org" => "orgmode",
        "mediawiki" => "MediaWiki",
        "textile" => "Textile",
        "latex" => "LaTeX",
        "bibtex" => "BibTeX",
        "dot" => "Graphviz (DOT)",
        // 底层 / 硬件 / 着色器
        "asm" => "Assembly (x86_64)",
        "llvm" => "LLVM",
        "verilog" => "Verilog",
        "glsl" => "GLSL",
        "qml" => "QML",
        // `v` 是 V 语言，不要被 Verilog 的 `.v` 扩展名抢走
        "v" => "Plain Text",
        // 智能合约
        "solidity" => "Solidity",
        "vyper" => "Vyper",
        _ => return None,
    })
}

fn find_named<'a>(syntaxes: &'a SyntaxSet, name: &str) -> Option<&'a SyntaxReference> {
    syntaxes
        .find_syntax_by_name(name)
        .or_else(|| syntaxes.find_syntax_by_token(name))
}

/// 围栏语言写法 → syntect 语法在下标表里的位置（首次按写法解析后缓存）。
///
/// `SyntaxSet::find_syntax_by_name` 是线性扫描；每次高亮都做一遍会拖慢
/// 编辑态逐键重排。归一后的 `lang_key` 相同就一定落到同一套语法，
/// 因此按归一 key 缓存下标即可。
fn syntax_resolve_cache() -> &'static Mutex<HashMap<String, usize>> {
    static CACHE: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn resolve_syntax_uncached<'a>(assets: &'a VscodeAssets, lang: &str) -> &'a SyntaxReference {
    let key = lang_key(lang);
    if key.is_empty() {
        return assets.syntaxes.find_syntax_plain_text();
    }
    if let Some(name) = syntect_syntax_name(&key) {
        return find_named(&assets.syntaxes, name)
            .unwrap_or_else(|| assets.syntaxes.find_syntax_plain_text());
    }
    if let Some(canonical) = canonical_language(&key)
        && canonical != key
    {
        if let Some(name) = syntect_syntax_name(canonical) {
            return find_named(&assets.syntaxes, name)
                .unwrap_or_else(|| assets.syntaxes.find_syntax_plain_text());
        }
        if let Some(found) = find_named(&assets.syntaxes, canonical) {
            return found;
        }
    }
    assets
        .syntaxes
        .find_syntax_by_token(&key)
        .unwrap_or_else(|| assets.syntaxes.find_syntax_plain_text())
}

fn syntax_index(assets: &VscodeAssets, lang: &str) -> usize {
    let key = lang_key(lang);
    if let Ok(cache) = syntax_resolve_cache().lock()
        && let Some(&idx) = cache.get(&key)
        && idx < assets.syntaxes.syntaxes().len()
    {
        return idx;
    }
    let syntax = resolve_syntax_uncached(assets, lang);
    let idx = assets
        .syntaxes
        .syntaxes()
        .iter()
        .position(|s| std::ptr::eq(s, syntax))
        .unwrap_or(0);
    if let Ok(mut cache) = syntax_resolve_cache().lock() {
        cache.insert(key, idx);
    }
    idx
}

/// 把围栏语言（含别名、大小写、`cpp title="x"` 这类带参数写法）解析成 syntect 语法。
#[cfg(test)]
fn syntax_for<'a>(assets: &'a VscodeAssets, lang: &str) -> &'a SyntaxReference {
    let idx = syntax_index(assets, lang);
    &assets.syntaxes.syntaxes()[idx]
}

/// 应用启动时在后台预热语法 dump 与两套 VS Code 主题解析，
/// 把首次高亮时的 20–50ms 一次性初始化移出 UI 首帧。
pub fn warm_up_async() {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("markd-syntax-warmup".into())
        .spawn(|| {
            let _ = assets();
        });
}

/// 调试/测试用：某个语言最终用到的 syntect 语法名。
#[cfg(test)]
pub fn resolved_syntax_name(lang: &str) -> &'static str {
    syntax_for(assets(), lang).name.as_str()
}

/// 当前 Markdown 主题对应的 VS Code 主题默认前景色。
#[cfg(test)]
pub fn vscode_default_foreground(kind: ThemeKind) -> Color32 {
    let c = assets()
        .theme(kind)
        .settings
        .foreground
        .unwrap_or(syntect::highlighting::Color {
            r: 212,
            g: 212,
            b: 212,
            a: 255,
        });
    Color32::from_rgb(c.r, c.g, c.b)
}

/// 代码场景：决定用哪一套代码字族。
///
/// 字族名由 `markd-core-font` 注册（`markd-code-inline` / `-block` / `-group`），
/// 各自把用户所选字体排在最前、后面接默认代码链。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CodeScope {
    /// 行内代码（反引号芯片）。
    Inline,
    /// 代码块。
    Block,
    /// 代码组。
    Group,
}

impl CodeScope {
    /// `markd-core-font` 注册的具名字族名。
    pub fn family_name(self) -> &'static str {
        match self {
            CodeScope::Inline => "markd-code-inline",
            CodeScope::Block => "markd-code-block",
            CodeScope::Group => "markd-code-group",
        }
    }
}

/// 代码正文的基准文字格式：字号/行高/颜色取自主题，字族换成该场景的具名字族。
fn base_code_fmt(theme: &Theme, scope: CodeScope) -> egui::text::TextFormat {
    let mut fmt = theme.code_fmt();
    fmt.font_id.family = FontFamily::Name(scope.family_name().to_string().into());
    fmt
}

fn format_for_style(style: Style, base: &egui::text::TextFormat) -> egui::text::TextFormat {
    let mut fmt = base.clone();
    fmt.color = Color32::from_rgb(style.foreground.r, style.foreground.g, style.foreground.b);
    // 背景由代码块盒子自己绘制（渐变/自定义纯色），这里不铺 TextFormat 背景。
    fmt.background = Color32::TRANSPARENT;
    fmt.italics = style.font_style.contains(FontStyle::ITALIC);
    if style.font_style.contains(FontStyle::UNDERLINE) {
        fmt.underline = Stroke::new(1.0, fmt.color);
    }
    if style.font_style.contains(FontStyle::BOLD) {
        // JetBrains Mono 是静态字重，wght 轴无效；切到随包内置的
        // JetBrains Mono Bold 字族，关键字/类型加粗才会真正生效。
        fmt.font_id.family = FontFamily::Name("markd-code-bold".into());
    }
    fmt
}

pub fn code_job(code: &str, lang: &str, theme: &Theme) -> LayoutJob {
    code_job_for(code, lang, theme, CodeScope::Block)
}

/// 指定代码场景的 [`code_job`]。
pub fn code_job_for(code: &str, lang: &str, theme: &Theme, scope: CodeScope) -> LayoutJob {
    let mut job = code_job_impl(code, lang, theme, scope);
    // 空代码块仍保留一行可点击的高度；非空代码块绝不补尾随空行。
    if code.is_empty() {
        job.append(" ", 0.0, base_code_fmt(theme, scope));
    }
    job
}

/// 编辑态用的高亮排版：与展示态共用同一份排版，文本与缓冲区逐字符一致，
/// TextEdit 的光标/选中下标不会错位。
pub fn code_job_edit(code: &str, lang: &str, theme: &Theme) -> LayoutJob {
    code_job_edit_for(code, lang, theme, CodeScope::Block)
}

/// 指定代码场景的 [`code_job_edit`]。
pub fn code_job_edit_for(code: &str, lang: &str, theme: &Theme, scope: CodeScope) -> LayoutJob {
    code_job_impl(code, lang, theme, scope)
}

/// 编辑态用的高亮排版，但超大代码块不阻塞当帧：
/// 与非编辑态的 [`code_job_bg_for`] 一样，超过门槛先返回纯文本占位
/// （文本与缓冲区逐字节一致，光标/选区下标不会错），后台线程高亮完成
/// 后写回缓存并请求重绘；小代码块仍然同步高亮。
///
/// 空代码块不能走 `code_job_bg_for`——它会补一个尾随空格作为占位高度，
/// 编辑态缓冲区必须与 TextEdit 文本完全一致，所以空串回退同步实现。
pub fn code_job_edit_bg_for(
    ctx: &egui::Context,
    code: &str,
    lang: &str,
    theme: &Theme,
    scope: CodeScope,
) -> LayoutJob {
    if code.is_empty() {
        code_job_edit_for(code, lang, theme, scope)
    } else {
        code_job_bg_for(ctx, code, lang, theme, scope)
    }
}

/// 大代码块走后台线程高亮的门槛（满足任一即异步）。
/// 小代码块同步高亮只需零点几毫秒，直接同步省掉一次重绘更稳；
/// 超过门槛先给纯文本 LayoutJob 保证当帧不卡，后台高亮完再换入。
const BACKGROUND_MIN_LINES: usize = 160;
const BACKGROUND_MIN_BYTES: usize = 16 * 1024;

/// 解析状态检查点间隔（行）。编辑时从改动行之前最近的检查点恢复，
/// 最坏只需重解析 `CHECKPOINT_EVERY_LINES` 行而不是整个代码块。
const CHECKPOINT_EVERY_LINES: usize = 200;

/// 触发增量解析状态缓存的最小代码块规模；小段落直接全量重解析更省内存。
const INCREMENTAL_MIN_LINES: usize = 48;
const INCREMENTAL_MIN_BYTES: usize = 4 * 1024;

const JOB_CACHE_CAP: usize = 256;
const INCREMENTAL_CACHE_CAP: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CodeJobKey {
    code_hash: u64,
    code_len: usize,
    lang_hash: u64,
    dark: bool,
    font_bits: u32,
    line_bits: u32,
    /// 字族随场景变，缓存键必须带上，否则代码块与代码组会串字体。
    scope: CodeScope,
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

struct CodeJobEntry {
    job: LayoutJob,
    tick: u64,
    /// true 表示当前只是纯文本占位，后台线程还在算真正的高亮结果。
    pending: bool,
}

struct CodeJobCache {
    map: HashMap<CodeJobKey, CodeJobEntry>,
    tick: u64,
}

/// 静态代码块的 Syntax LayoutJob 缓存：视口内每个代码块每帧都会走
/// `code_job()`，而 egui 只缓存「排版结果」、不缓存分词。
/// 这里按内容 + 语言 + 主题字号缓存 syntect 分词与 LayoutJob，
/// 命中时只需克隆一份 job。
fn code_job_cache() -> &'static Mutex<CodeJobCache> {
    static CACHE: OnceLock<Mutex<CodeJobCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(CodeJobCache {
            map: HashMap::new(),
            tick: 0,
        })
    })
}

fn code_job_key(code: &str, lang: &str, theme: &Theme, scope: CodeScope) -> CodeJobKey {
    CodeJobKey {
        code_hash: fnv1a(code.as_bytes()),
        code_len: code.len(),
        lang_hash: fnv1a(lang_key(lang).as_bytes()),
        dark: matches!(theme.kind, ThemeKind::Dark),
        font_bits: theme.code_font_size().to_bits(),
        line_bits: theme.code_line_height().to_bits(),
        scope,
    }
}

fn insert_job_entry(cache: &mut CodeJobCache, key: CodeJobKey, job: LayoutJob, pending: bool) {
    cache.tick = cache.tick.wrapping_add(1);
    let now = cache.tick;
    if cache.map.len() >= JOB_CACHE_CAP && !cache.map.contains_key(&key) {
        // 256 项足够覆盖视口内的代码块；超出时按最久未使用淘汰，
        // 避免连续输入产生的大量中间版本无限占内存。
        if let Some(oldest) = cache
            .map
            .iter()
            .min_by_key(|(_, e)| e.tick)
            .map(|(k, _)| *k)
        {
            cache.map.remove(&oldest);
        }
    }
    cache.map.insert(
        key,
        CodeJobEntry {
            job,
            tick: now,
            pending,
        },
    );
}

pub(super) fn code_job_impl(code: &str, lang: &str, theme: &Theme, scope: CodeScope) -> LayoutJob {
    let key = code_job_key(code, lang, theme, scope);
    if let Ok(mut cache) = code_job_cache().lock() {
        cache.tick = cache.tick.wrapping_add(1);
        let now = cache.tick;
        if let Some(entry) = cache.map.get_mut(&key) {
            entry.tick = now;
            // 后台占位的纯文本结果不能给编辑态用：编辑态要求当帧给出真高亮。
            if !entry.pending {
                return entry.job.clone();
            }
        }
    }
    let job = build_code_job_incremental(code, lang, theme, scope);
    if let Ok(mut cache) = code_job_cache().lock() {
        insert_job_entry(&mut cache, key, job.clone(), false);
    }
    job
}

/// 展示态使用的高亮入口：大代码块不阻塞当前帧。
///
/// - 缓存命中直接返回；
/// - 小代码块同步高亮；
/// - 大代码块先返回纯文本占位 LayoutJob，同时交给全局唯一的高亮线程，
///   旧任务会被新任务覆盖（始终只处理最新状态），完成后写回缓存并请求重绘。
pub fn code_job_bg(ctx: &egui::Context, code: &str, lang: &str, theme: &Theme) -> LayoutJob {
    code_job_bg_for(ctx, code, lang, theme, CodeScope::Block)
}

/// 指定代码场景的 [`code_job_bg`]。
pub fn code_job_bg_for(
    ctx: &egui::Context,
    code: &str,
    lang: &str,
    theme: &Theme,
    scope: CodeScope,
) -> LayoutJob {
    if code.is_empty() {
        return code_job_for(code, lang, theme, scope);
    }
    let key = code_job_key(code, lang, theme, scope);
    if let Ok(mut cache) = code_job_cache().lock() {
        cache.tick = cache.tick.wrapping_add(1);
        let now = cache.tick;
        if let Some(entry) = cache.map.get_mut(&key) {
            entry.tick = now;
            return entry.job.clone();
        }
    }

    let heavy = code.len() >= BACKGROUND_MIN_BYTES
        || code.bytes().filter(|&b| b == b'\n').count() >= BACKGROUND_MIN_LINES;
    if !heavy {
        let job = build_code_job_incremental(code, lang, theme, scope);
        if let Ok(mut cache) = code_job_cache().lock() {
            insert_job_entry(&mut cache, key, job.clone(), false);
        }
        return job;
    }

    let placeholder = plain_code_job(code, theme, scope);
    if let Ok(mut cache) = code_job_cache().lock() {
        insert_job_entry(&mut cache, key, placeholder.clone(), true);
    }
    schedule_background(BackgroundRequest {
        key,
        code: code.to_string(),
        lang: lang.to_string(),
        theme: theme.clone(),
        ctx: ctx.clone(),
        scope,
    });
    placeholder
}

/// 未高亮时的纯文本 LayoutJob：与完整高亮使用相同的文本、字号与换行策略，
/// 因此先铺它不会改变代码块高度或滚动条长度。
fn plain_code_job(code: &str, theme: &Theme, scope: CodeScope) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.break_anywhere = true;
    job.append(code, 0.0, base_code_fmt(theme, scope));
    job
}

struct BackgroundRequest {
    key: CodeJobKey,
    code: String,
    lang: String,
    theme: Theme,
    ctx: egui::Context,
    scope: CodeScope,
}

/// 单线程高亮调度器：只保留最新一份待处理任务。
/// 连续滚动/快速输入时，排队中的旧任务会被直接替换掉，不会越积越多。
struct HighlightScheduler {
    slot: Mutex<Option<BackgroundRequest>>,
    cv: Condvar,
}

fn highlight_scheduler() -> &'static HighlightScheduler {
    static SCHEDULER: OnceLock<&'static HighlightScheduler> = OnceLock::new();
    SCHEDULER.get_or_init(|| {
        let sched: &'static HighlightScheduler = Box::leak(Box::new(HighlightScheduler {
            slot: Mutex::new(None),
            cv: Condvar::new(),
        }));
        let _ = std::thread::Builder::new()
            .name("markd-highlight".into())
            .spawn(move || background_worker(sched));
        sched
    })
}

fn schedule_background(req: BackgroundRequest) {
    let sched = highlight_scheduler();
    if let Ok(mut slot) = sched.slot.lock() {
        *slot = Some(req);
        sched.cv.notify_one();
    }
}

fn background_worker(sched: &'static HighlightScheduler) {
    loop {
        let req = {
            let Ok(mut slot) = sched.slot.lock() else {
                return;
            };
            loop {
                if let Some(req) = slot.take() {
                    break req;
                }
                let Ok(next) = sched.cv.wait(slot) else {
                    return;
                };
                slot = next;
            }
        };
        let job = build_code_job_incremental(&req.code, &req.lang, &req.theme, req.scope);
        if let Ok(mut cache) = code_job_cache().lock() {
            cache.tick = cache.tick.wrapping_add(1);
            let now = cache.tick;
            // 同 key 的占位项仍在才写回；若期间已被同步高亮或淘汰，直接按新结果补入。
            if let Some(entry) = cache.map.get_mut(&req.key) {
                entry.job = job;
                entry.pending = false;
                entry.tick = now;
            } else {
                insert_job_entry(&mut cache, req.key, job, false);
            }
        }
        req.ctx.request_repaint();
    }
}

/// 增量解析的基键：语法（已解析成下标）、主题/字号/行高不同都会改变配色与排版。
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct IncrementalKey {
    syntax_idx: usize,
    dark: bool,
    /// 复用的前缀排版里带着字族，场景不同绝不能共用。
    scope: CodeScope,
    font_bits: u32,
    line_bits: u32,
}

#[derive(Clone)]
struct ParseCheckpoint {
    /// 该检查点对应的 0-based 行号（从这一行开始解析时状态）。
    line: usize,
    /// 该行在源码里的字节起点。
    byte: usize,
    parse: ParseState,
    highlight: syntect::highlighting::HighlightState,
}

struct IncrementalEntry {
    code: String,
    job: LayoutJob,
    checkpoints: Vec<ParseCheckpoint>,
}

// 最近一次构建的解析检查点（每个语言/主题组合留一份）。
// 只用于加速连续编辑：复用相同前缀的 LayoutJob 与检查点，从改动行之前恢复状态。
// `ParseState` 内含 onig 正则匹配区（非 Send），因此增量缓存放在线程本地：
// UI 线程与后台高亮线程各自维护一份，既不跨线程搬状态，也不会引入锁竞争。
thread_local! {
    static INCREMENTAL_CACHE: RefCell<HashMap<IncrementalKey, IncrementalEntry>> =
        RefCell::new(HashMap::new());
}

/// 两份源码第一处不同的行号（0-based）。逐行比较，命中相同前缀就提前结束。
fn first_changed_line(prev: &str, next: &str) -> usize {
    let mut line = 0usize;
    for (a, b) in prev.split_inclusive('\n').zip(next.split_inclusive('\n')) {
        if a != b {
            return line;
        }
        line += 1;
    }
    line
}

/// 带检查点恢复的增量高亮构建。若缓存里没有可比对的前缀，等价于全量构建。
fn build_code_job_incremental(
    code: &str,
    lang: &str,
    theme: &Theme,
    scope: CodeScope,
) -> LayoutJob {
    let assets = assets();
    let syntax_idx = syntax_index(assets, lang);
    let syntax = &assets.syntaxes.syntaxes()[syntax_idx];
    let syntect_theme = assets.theme(theme.kind);
    let highlighter = SyntectHighlighter::new(syntect_theme);
    let base = base_code_fmt(theme, scope);
    let fallback =
        format_for_style(
            Style {
                foreground: syntect_theme.settings.foreground.unwrap_or(
                    syntect::highlighting::Color {
                        r: 212,
                        g: 212,
                        b: 212,
                        a: 255,
                    },
                ),
                background: syntect_theme.settings.background.unwrap_or(
                    syntect::highlighting::Color {
                        r: 30,
                        g: 30,
                        b: 30,
                        a: 255,
                    },
                ),
                font_style: FontStyle::empty(),
            },
            &base,
        );

    let ikey = IncrementalKey {
        syntax_idx,
        dark: matches!(theme.kind, ThemeKind::Dark),
        scope,
        font_bits: theme.code_font_size().to_bits(),
        line_bits: theme.code_line_height().to_bits(),
    };

    // 从增量缓存里取「改动行之前最近的检查点」以及可直接复用的前缀排版。
    let reused: Option<(ParseCheckpoint, LayoutJob, Vec<ParseCheckpoint>)> = INCREMENTAL_CACHE
        .with(|cell| {
            let cache = cell.borrow();
            let entry = cache.get(&ikey)?;
            let changed_line = first_changed_line(&entry.code, code);
            let cp_idx = entry
                .checkpoints
                .partition_point(|cp| cp.line <= changed_line)
                .saturating_sub(1);
            let cp = entry.checkpoints.get(cp_idx)?;
            if cp.line == 0 && cp.byte == 0 {
                return None;
            }
            let prefix_cps = entry.checkpoints[..=cp_idx].to_vec();
            Some((cp.clone(), entry.job.clone(), prefix_cps))
        });

    let mut job = LayoutJob::default();
    job.wrap.break_anywhere = true;
    let mut checkpoints;

    let mut parse_state;
    let mut highlight_state;
    let mut line_idx;
    let start_byte;

    if let Some((cp, mut prefix_job, prefix_cps)) = reused {
        prefix_job.text.truncate(cp.byte);
        prefix_job
            .sections
            .retain(|sec| sec.byte_range.start.0 < cp.byte);
        if let Some(last) = prefix_job.sections.last_mut()
            && last.byte_range.end.0 > cp.byte
        {
            last.byte_range.end = ByteIndex(cp.byte);
        }
        job = prefix_job;
        parse_state = cp.parse;
        highlight_state = cp.highlight;
        line_idx = cp.line;
        start_byte = cp.byte;
        checkpoints = prefix_cps;
    } else {
        parse_state = ParseState::new(syntax);
        highlight_state =
            syntect::highlighting::HighlightState::new(&highlighter, ScopeStack::new());
        line_idx = 0;
        start_byte = 0;
        checkpoints = vec![ParseCheckpoint {
            line: 0,
            byte: 0,
            parse: parse_state.clone(),
            highlight: highlight_state.clone(),
        }];
    }

    let tail = &code[start_byte..];
    let mut offset = 0usize;
    for line in tail.split_inclusive('\n') {
        if line_idx > 0
            && line_idx % CHECKPOINT_EVERY_LINES == 0
            && checkpoints.last().is_none_or(|cp| cp.line < line_idx)
        {
            checkpoints.push(ParseCheckpoint {
                line: line_idx,
                byte: start_byte + offset,
                parse: parse_state.clone(),
                highlight: highlight_state.clone(),
            });
        }
        let ops = match parse_state.parse_line(line, &assets.syntaxes) {
            Ok(ops) => ops,
            Err(_) => {
                job.append(line, 0.0, fallback.clone());
                offset += line.len();
                line_idx += 1;
                continue;
            }
        };
        let iter = syntect::highlighting::HighlightIterator::new(
            &mut highlight_state,
            &ops,
            line,
            &highlighter,
        );
        for (style, text) in iter {
            if text.is_empty() {
                continue;
            }
            job.append(text, 0.0, format_for_style(style, &base));
        }
        offset += line.len();
        line_idx += 1;
    }

    // 小代码块不保留增量状态，避免为几行代码常驻 ParseState 检查点。
    let keep_incremental = line_idx >= INCREMENTAL_MIN_LINES || code.len() >= INCREMENTAL_MIN_BYTES;
    if keep_incremental {
        INCREMENTAL_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            if cache.len() >= INCREMENTAL_CACHE_CAP && !cache.contains_key(&ikey) {
                if let Some(oldest) = cache.keys().next().copied() {
                    cache.remove(&oldest);
                }
            }
            cache.insert(
                ikey,
                IncrementalEntry {
                    code: code.to_string(),
                    job: job.clone(),
                    checkpoints,
                },
            );
        });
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
    code_job_edit_folded_for(code, lang, theme, CodeScope::Block)
}

/// 指定代码场景的 [`code_job_edit_folded`]。
pub fn code_job_edit_folded_for(
    code: &str,
    lang: &str,
    theme: &Theme,
    scope: CodeScope,
) -> LayoutJob {
    let job = code_job_edit_for(code, lang, theme, scope);
    let ranges = fold_ranges(&job.text);
    if ranges.is_empty() {
        return job;
    }

    let mut folded_fmt = base_code_fmt(theme, scope);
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

#[cfg(test)]
mod perf_tests {
    use super::*;

    fn sample_code(lines: usize, marker: &str) -> String {
        let mut s = String::new();
        for i in 0..lines {
            if i == lines / 2 {
                s.push_str("    let text = \"/* not a comment\";\n");
                s.push_str("    /* nested comment\n");
            }
            if i == lines / 2 + 6 {
                s.push_str("    */\n");
            }
            if i % 4 == 0 {
                s.push_str(&format!(
                    "fn f{i}() -> usize {{ let x = {i}; x + {} }}\n",
                    marker.len()
                ));
            } else if i % 4 == 1 {
                s.push_str(&format!("// {marker} comment line {i}\n"));
            } else if i % 4 == 2 {
                s.push_str(&format!("    String::from(\"{marker} value {i}\")\n"));
            } else {
                s.push_str(&format!("    if x > {i} {{ return {i}; }}\n"));
            }
        }
        s
    }

    #[test]
    fn incremental_matches_full_rebuild_after_mid_edit() {
        let theme = Theme::get(ThemeKind::Dark);
        let base = sample_code(620, "alpha");

        // 先完整构建一次，写入检查点（每 200 行一个）。
        let first = build_code_job_incremental(&base, "rust", &theme, CodeScope::Block);

        // 在 400 行之后改一个字，触发从最近检查点恢复。
        let edited = base.replace("alpha value 502", "ALPHA value 502");
        assert_ne!(base, edited);
        let incremental = build_code_job_incremental(&edited, "rust", &theme, CodeScope::Block);

        // 清空状态后全量重算，结果必须逐段完全一致。
        INCREMENTAL_CACHE.with(|c| c.borrow_mut().clear());
        let full = build_code_job_incremental(&edited, "rust", &theme, CodeScope::Block);

        assert_eq!(incremental.text, full.text);
        assert_eq!(incremental.sections.len(), full.sections.len());
        for (a, b) in incremental.sections.iter().zip(full.sections.iter()) {
            assert_eq!(a.byte_range, b.byte_range);
            assert_eq!(a.format, b.format);
        }
        // 首版本身也必须是稳定结果。
        assert_eq!(first.wrap.break_anywhere, full.wrap.break_anywhere);
    }

    #[test]
    fn background_highlight_fills_cache_without_blocking() {
        let theme = Theme::get(ThemeKind::Light);
        let code = sample_code(420, "bg-only-unique-marker");
        let key = code_job_key(&code, "rust", &theme, CodeScope::Block);
        // 让此前遗留的缓存不影响断言。
        if let Ok(mut cache) = code_job_cache().lock() {
            cache.map.remove(&key);
        }

        let ctx = egui::Context::default();
        let placeholder = code_job_bg(&ctx, &code, "rust", &theme);
        assert_eq!(
            placeholder.text, code,
            "占位文本必须与源码一致，避免高度跳动"
        );

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        loop {
            let done = code_job_cache()
                .lock()
                .ok()
                .and_then(|cache| {
                    cache
                        .map
                        .get(&key)
                        .map(|e| !e.pending && e.job.sections.len() > 1)
                })
                .unwrap_or(false);
            if done {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "后台高亮应在超时前完成"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let final_job = code_job_bg(&ctx, &code, "rust", &theme);
        assert_eq!(final_job.text, code);
        assert!(final_job.sections.len() > 1, "完成后应拿到带语法配色的排版");
    }
}
