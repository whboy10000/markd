//! PDF 导出后端：把 Markdown 渲染成自包含 HTML，再用本机浏览器打印成 PDF。
//!
//! 优先走 CDP（`Page.printToPDF`）以支持每页重复的自定义页眉 / 页脚、页码、
//! 纸张、方向、页边距、缩放与字体字号；调试通道不可用时降级为命令行
//! `--print-to-pdf`。这里只做进程构造、临时文件与结果校验，不碰 UI；
//! 调用方必须放到后台线程。

use crate::cdp::{self, PrintParams};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// 主动取消时不该被当成失败提示给用户。
pub const CANCELLED: &str = "转换已取消";

/// 本机找不到可用浏览器时给用户的提示：PDF 导出依赖无头浏览器打印。
pub const MISSING_BROWSER_MESSAGE: &str =
    "导出 PDF 功能需要安装谷歌浏览器或 IE 浏览器后才可以使用该功能。";

/// 预置字体族：展示名 → CSS `font-family` 栈；空串表示沿用导出 HTML 的默认字体。
pub const FONT_PRESETS: &[(&str, &str)] = &[
    ("跟随主题默认", ""),
    (
        "系统无衬线",
        "-apple-system,BlinkMacSystemFont,\"Segoe UI\",\"PingFang SC\",\"Microsoft YaHei\",sans-serif",
    ),
    ("系统衬线", "Georgia,\"Songti SC\",\"SimSun\",serif"),
    (
        "宋体 / 思源宋体",
        "\"Songti SC\",\"Noto Serif CJK SC\",\"SimSun\",serif",
    ),
    (
        "黑体 / 思源黑体",
        "\"PingFang SC\",\"Noto Sans CJK SC\",\"Microsoft YaHei\",sans-serif",
    ),
    ("楷体", "\"Kaiti SC\",\"STKaiti\",\"KaiTi\",serif"),
    ("等宽字体", "\"SF Mono\",Menlo,Consolas,monospace"),
];

/// 纸张规格；英寸尺寸与 CDP `Page.printToPDF` 保持一致。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PaperSize {
    #[default]
    A4,
    A3,
    Letter,
    Legal,
    B5,
}

impl PaperSize {
    pub const ALL: &'static [Self] = &[Self::A4, Self::A3, Self::Letter, Self::Legal, Self::B5];

    pub fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::Letter => "Letter",
            Self::Legal => "Legal",
            Self::B5 => "B5",
        }
    }

    pub fn css_name(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::Letter => "letter",
            Self::Legal => "legal",
            Self::B5 => "B5",
        }
    }

    /// (宽, 高)，单位英寸。
    pub fn inches(self) -> (f64, f64) {
        match self {
            Self::A4 => (8.27, 11.69),
            Self::A3 => (11.69, 16.54),
            Self::Letter => (8.5, 11.0),
            Self::Legal => (8.5, 14.0),
            Self::B5 => (6.93, 9.84),
        }
    }
}

/// 用户在 PDF 导出配置弹窗里设置的排版属性。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PdfOptions {
    pub paper: PaperSize,
    pub landscape: bool,
    /// 页边距，单位毫米。
    pub margin_top: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    pub margin_right: f32,
    /// 四边联动：修改任意一边时同步其余三边。
    pub sync_margins: bool,
    /// CSS `font-family` 栈；空串沿用导出 HTML 的默认字体。
    pub font_family: String,
    /// 正文字号，单位 pt。
    pub font_size: f32,
    /// 行高倍数。
    pub line_height: f32,
    /// 页眉文本；支持 `{title}` `{date}` `{page}` `{total}`。
    pub header: String,
    /// 页脚文本；支持与页眉相同的占位符。
    pub footer: String,
    /// 页眉 / 页脚文字大小，单位 pt。
    pub header_font_size: f32,
    /// 是否在正文前插入目录。
    pub include_toc: bool,
    /// 是否打印背景色与图片。
    pub print_background: bool,
    /// 页面缩放倍率，0.5..=2.0。
    pub scale: f32,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            paper: PaperSize::A4,
            landscape: false,
            margin_top: 20.0,
            margin_bottom: 20.0,
            margin_left: 18.0,
            margin_right: 18.0,
            sync_margins: false,
            font_family: String::new(),
            font_size: 12.0,
            line_height: 1.75,
            header: String::new(),
            footer: "{page} / {total}".to_string(),
            header_font_size: 9.0,
            include_toc: true,
            print_background: true,
            scale: 1.0,
        }
    }
}

impl PdfOptions {
    /// 导出纯 HTML / SVG 图稿时使用的无装饰配置：无目录、无页眉页脚、无页边距。
    pub fn plain() -> Self {
        Self {
            margin_top: 0.0,
            margin_bottom: 0.0,
            margin_left: 0.0,
            margin_right: 0.0,
            header: String::new(),
            footer: String::new(),
            include_toc: false,
            ..Self::default()
        }
    }

    pub fn clamped_margin(&self, value: f32) -> f32 {
        value.clamp(0.0, 50.0)
    }

    pub fn clamped_font_size(&self) -> f32 {
        self.font_size.clamp(8.0, 28.0)
    }

    pub fn clamped_line_height(&self) -> f32 {
        self.line_height.clamp(1.0, 2.6)
    }

    pub fn clamped_header_font_size(&self) -> f32 {
        self.header_font_size.clamp(7.0, 16.0)
    }

    pub fn clamped_scale(&self) -> f32 {
        self.scale.clamp(0.5, 2.0)
    }

    fn margins(&self) -> [f32; 4] {
        [
            self.clamped_margin(self.margin_top),
            self.clamped_margin(self.margin_bottom),
            self.clamped_margin(self.margin_left),
            self.clamped_margin(self.margin_right),
        ]
    }

    pub(crate) fn cdp_print_params(&self, title: &str) -> PrintParams {
        let [top, bottom, left, right] = self.margins();
        let (mut width, mut height) = self.paper.inches();
        if self.landscape {
            std::mem::swap(&mut width, &mut height);
        }
        PrintParams {
            header_template: header_footer_template(&self.header, self, title),
            footer_template: header_footer_template(&self.footer, self, title),
            // CDP 规定页眉 / 页脚要留在页边距内；1 英寸 = 25.4 毫米。
            margin_top: (top / 25.4) as f64,
            margin_bottom: (bottom / 25.4) as f64,
            margin_left: (left / 25.4) as f64,
            margin_right: (right / 25.4) as f64,
            paper_width: width,
            paper_height: height,
            landscape: self.landscape,
            scale: self.clamped_scale() as f64,
            print_background: self.print_background,
        }
    }
}

/// 一次 PDF 打印所需的全部输入；所有字符串在进后台线程前就已克隆好。
#[derive(Clone, Debug)]
pub struct PdfRequest {
    pub source: String,
    pub title: String,
    pub target: PathBuf,
    /// 文档所在目录。临时 HTML 里注入 `<base>`，让相对图片/附件仍找得到。
    pub base_dir: Option<PathBuf>,
    /// 浏览器可执行文件路径；由 `resolve_engine` 得到。
    pub engine: String,
    /// 本次导出的排版配置。
    pub options: PdfOptions,
}

/// 在 PATH 里找一个可执行文件。
fn from_path_env(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

/// 决定用哪个浏览器：用户设置 > 常见安装位置 > PATH。
/// 找不到时返回 None，由调用方给出可操作的提示。
pub fn resolve_engine(configured: &str) -> Option<PathBuf> {
    let configured = configured.trim();
    if !configured.is_empty() {
        return Some(PathBuf::from(configured));
    }
    // Linux 下没有预置安装路径的 push 分支，mut 只在 macOS / Windows 上需要。
    #[allow(unused_mut)]
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        for p in [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ] {
            candidates.push(PathBuf::from(p));
        }
    }
    #[cfg(target_os = "windows")]
    {
        for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            let Some(root) = std::env::var_os(key) else {
                continue;
            };
            let root = PathBuf::from(root);
            candidates.push(root.join("Google/Chrome/Application/chrome.exe"));
            candidates.push(root.join("Microsoft/Edge/Application/msedge.exe"));
        }
    }
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .or_else(|| from_path_env("google-chrome"))
        .or_else(|| from_path_env("chrome"))
        .or_else(|| from_path_env("chromium"))
        .or_else(|| from_path_env("chromium-browser"))
        .or_else(|| from_path_env("microsoft-edge"))
        .or_else(|| from_path_env("msedge"))
}

/// 给临时 HTML 注入 `<base>`：临时文件在系统临时目录里，文档里的
/// `imgs/a.png` 之类相对路径必须仍按原文档目录解析。
pub fn with_base(html: &str, base_dir: Option<&Path>) -> String {
    let Some(dir) = base_dir else {
        return html.to_string();
    };
    if dir.as_os_str().is_empty() {
        return html.to_string();
    }
    let absolute = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let mut href = markd_core_media::attachment::file_href(&absolute.to_string_lossy());
    if !href.ends_with('/') {
        href.push('/');
    }
    html.replacen("<head>", &format!("<head><base href=\"{href}\"/>"), 1)
}

/// 给没有目录的文档补一个纸面目录：`[TOC]` 会由 `export::to_html`
/// 渲染成 `<nav class="toc">`，列出全文各级标题。只改临时导出用的副本，
/// 不动用户文档；文档里已经写过 `[TOC]`（大小写均可）时不重复注入。
pub fn inject_toc(source: &str) -> String {
    let has_toc = markd_core_ast::ast::parse(source)
        .iter()
        .any(|b| matches!(b, markd_core_ast::ast::Block::Toc { .. }));
    if has_toc {
        return source.to_string();
    }
    format!("[TOC]\n\n{source}")
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn today_string() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// 把用户输入的页眉 / 页脚渲染成 CDP HTML 模板。
/// `{page}` / `{total}` 交给浏览器的页码类，在每一页动态求值；
/// `{title}` / `{date}` 在导出前替换，全部普通文本先做 HTML 转义。
pub fn header_footer_template(text: &str, opts: &PdfOptions, title: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    let mut body = escape_html(text)
        .replace("{title}", &escape_html(title))
        .replace("{date}", &escape_html(&today_string()))
        .replace("{page}", "<span class=\"pageNumber\"></span>")
        .replace("{total}", "<span class=\"totalPages\"></span>");
    // 页脚默认居中，页眉左对齐；用户也可以用 Markdown 之外的简单空格排版。
    let align = if text.contains("{page}") || text.contains("{total}") {
        "center"
    } else {
        "left"
    };
    let font = opts.font_family.trim();
    let font_css = if font.is_empty() {
        String::new()
    } else {
        format!("font-family:{font};")
    };
    body = body.replace('\n', "<br/>");
    format!(
        "<div style=\"width:100%;box-sizing:border-box;padding:0 2mm;text-align:{align};\
         {font_css}font-size:{}pt;color:#666;white-space:pre-wrap\">{body}</div>",
        opts.clamped_header_font_size()
    )
}

/// 注入打印专用 CSS：覆盖导出 HTML 的屏幕版心限制，让纸张 / 页边距 / 字号 / 字体生效。
/// `cli_fallback` 为真时，额外插入 `position: fixed` 的页眉页脚（命令行不支持 CDP 模板）。
pub fn inject_print_style(
    html: &str,
    opts: &PdfOptions,
    title: &str,
    cli_fallback: bool,
) -> String {
    let [top, bottom, left, right] = opts.margins();
    let orientation = if opts.landscape {
        "landscape"
    } else {
        "portrait"
    };
    let font_css = {
        let f = opts.font_family.trim();
        if f.is_empty() {
            String::new()
        } else {
            format!("font-family:{f} !important;")
        }
    };
    let mut css = format!(
        "@page{{size:{} {};margin:{}mm {}mm {}mm {}mm;}}\
         @media print{{html,body{{background:#fff !important;}}\
         body{{max-width:none !important;margin:0 !important;padding:0 !important;\
         font-size:{}pt !important;line-height:{} !important;{font_css}}}}}",
        opts.paper.css_name(),
        orientation,
        top,
        right,
        bottom,
        left,
        opts.clamped_font_size(),
        opts.clamped_line_height(),
    );
    let mut body_prefix = String::new();
    if cli_fallback {
        let hf_font = opts.clamped_header_font_size();
        let hf_font_css = if opts.font_family.trim().is_empty() {
            String::new()
        } else {
            format!("font-family:{};", opts.font_family.trim())
        };
        css.push_str(&format!(
            "@media print{{.markd-print-hf{{position:fixed;left:0;right:0;\
             font-size:{hf_font}pt;color:#666;{hf_font_css}}}.markd-print-hf.top{{top:-{}mm;}}\
             .markd-print-hf.bottom{{bottom:-{}mm;text-align:center;}}}}",
            (top - 6.0).max(2.0),
            (bottom - 6.0).max(2.0),
        ));
        let header = plain_header_footer(&opts.header, title);
        let footer = plain_header_footer(&opts.footer, title);
        if !header.is_empty() {
            body_prefix.push_str(&format!("<div class=\"markd-print-hf top\">{header}</div>"));
        }
        if !footer.is_empty() {
            body_prefix.push_str(&format!(
                "<div class=\"markd-print-hf bottom\">{footer}</div>"
            ));
        }
    }
    let style = format!("<style id=\"markd-pdf-options\">{css}</style>");
    let html = if let Some(pos) = html.rfind("</head>") {
        format!("{}{}{}", &html[..pos], style, &html[pos..])
    } else {
        format!("{style}{html}")
    };
    if body_prefix.is_empty() {
        html
    } else if let Some(pos) = html.find("<body>") {
        let insert_at = pos + "<body>".len();
        format!(
            "{}{}{}",
            &html[..insert_at],
            body_prefix,
            &html[insert_at..]
        )
    } else {
        html
    }
}

/// 命令行降级模式没有动态页码，直接去掉 `{page}` / `{total}` 占位符。
fn plain_header_footer(text: &str, title: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    escape_html(text)
        .replace("{title}", &escape_html(title))
        .replace("{date}", &escape_html(&today_string()))
        .replace("{page}", "")
        .replace("{total}", "")
        .replace('\n', "<br/>")
}

/// 命令构造单独拆出来：本机没装浏览器也能对参数做断言。
fn build_command(req: &PdfRequest, html: &Path) -> Command {
    let profile = html
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("profile");
    let mut cmd = Command::new(&req.engine);
    cmd.arg("--headless")
        .arg("--disable-gpu")
        // Linux CI/容器里没有 sandbox 权限；桌面端加上也无害。
        .arg("--no-sandbox")
        .arg("--no-pdf-header-footer")
        // Chromium 用 HTML 标题层级生成 PDF 侧边栏书签（/Outlines）。
        // 老版本不认识这个开关会直接忽略，不会导致打印失败。
        .arg("--generate-pdf-document-outline")
        .arg(format!("--print-to-pdf={}", req.target.display()))
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(markd_core_media::attachment::file_href(
            &html.to_string_lossy(),
        ));
    cmd
}

/// 截断到字符边界，避免把浏览器的一整屏报错糊到状态栏上。
fn truncate(s: &str, max_chars: usize) -> &str {
    if s.chars().count() <= max_chars {
        return s;
    }
    let mut end = s.len().min(max_chars * 4);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn unique_suffix() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// 真正打印。临时 HTML 与浏览器 profile 放在系统临时目录，结束后清理。
/// 目标文件由浏览器自己写（二进制），stdout 只做诊断。
pub fn convert(req: PdfRequest, is_cancelled: impl Fn() -> bool) -> Result<PathBuf, String> {
    if is_cancelled() {
        return Err(CANCELLED.to_string());
    }
    if req.engine.trim().is_empty() {
        return Err(format!(
            "{MISSING_BROWSER_MESSAGE}请在「偏好设置 → 导出」里指定浏览器路径。"
        ));
    }
    let tmp = std::env::temp_dir().join(format!(
        "markd-pdf-{}-{}",
        std::process::id(),
        unique_suffix()
    ));
    std::fs::create_dir_all(&tmp).map_err(|e| format!("创建临时导出目录失败：{e}"))?;
    let html_path = tmp.join("document.html");
    let source = if req.options.include_toc {
        inject_toc(&req.source)
    } else {
        req.source.clone()
    };
    let html = crate::export::to_html(&req.title, &source, false);
    let html = with_base(&html, req.base_dir.as_deref());
    // 先生成 CDP 版 HTML（不含 fixed 页眉页脚）；降级时再生成一次带 fixed 页眉页脚的。
    let html_cdp = inject_print_style(&html, &req.options, &req.title, false);
    let write_result = std::fs::write(&html_path, html_cdp);
    if let Err(e) = write_result {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(format!("写入临时 HTML 失败：{e}"));
    }

    let html_url = markd_core_media::attachment::file_href(&html_path.to_string_lossy());
    let params = req.options.cdp_print_params(&req.title);
    let cdp_result = cdp::print_to_pdf(
        &req.engine,
        &tmp.join("cdp-profile"),
        &html_url,
        &params,
        &is_cancelled,
    );

    let result = match cdp_result {
        Ok(bytes) => std::fs::write(&req.target, bytes)
            .map_err(|e| format!("写入 PDF 文件失败：{e}"))
            .map(|_| ()),
        Err(cdp_err) => {
            if is_cancelled() {
                let _ = std::fs::remove_dir_all(&tmp);
                return Err(CANCELLED.to_string());
            }
            // 老版本浏览器或调试端口被占用时，降级为命令行打印，至少保证能导出正文。
            let html_cli = inject_print_style(&html, &req.options, &req.title, true);
            if let Err(e) = std::fs::write(&html_path, html_cli) {
                let _ = std::fs::remove_dir_all(&tmp);
                return Err(format!("写入临时 HTML 失败：{e}"));
            }
            let output = build_command(&req, &html_path).output();
            match output {
                Ok(out) if out.status.success() => Ok(()),
                Ok(out) => {
                    let detail = String::from_utf8_lossy(&out.stderr);
                    Err(format!(
                        "浏览器打印失败（退出码 {:?}）：{}（调试通道：{}）",
                        out.status.code(),
                        truncate(detail.trim(), 400),
                        truncate(&cdp_err, 160)
                    ))
                }
                Err(e) => Err(format!(
                    "启动浏览器失败（{}）：{e}。请确认路径正确，或在「偏好设置 → 导出」里重新指定。",
                    req.engine
                )),
            }
        }
    };
    let _ = std::fs::remove_dir_all(&tmp);

    if is_cancelled() {
        return Err(CANCELLED.to_string());
    }
    result?;
    if !req.target.is_file() {
        return Err(format!(
            "浏览器报告成功，但没生成 PDF：{}。请换一种格式或检查目标目录权限。",
            req.target.display()
        ));
    }
    let head = std::fs::read(&req.target).map_err(|e| format!("读取生成的 PDF 失败：{e}"))?;
    if head.len() < 5 || &head[..5] != b"%PDF-" {
        return Err("生成的文件不是合法 PDF，请重试或换一种导出方式。".to_string());
    }
    Ok(req.target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> PdfRequest {
        PdfRequest {
            source: "x".to_string(),
            title: "T".to_string(),
            target: PathBuf::from("/tmp/out.pdf"),
            base_dir: None,
            engine: "/usr/bin/fake-chrome".to_string(),
            options: PdfOptions::default(),
        }
    }

    #[test]
    fn with_base_keeps_html_when_no_document_dir() {
        let html = "<html><head><meta charset=\"utf-8\"/></head><body>x</body></html>";
        assert_eq!(with_base(html, None), html);
    }

    #[test]
    fn with_base_injects_absolute_file_url() {
        let html = "<html><head><meta></head><body>x</body></html>";
        let out = with_base(html, Some(Path::new("/tmp/我的 文档")));
        assert!(
            out.contains("<head><base href=\"file:///tmp/"),
            "应注入 file 基地址：{out}"
        );
        assert!(out.contains("%E6%88%91%E7%9A%84%20%E6%96%87%E6%A1%A3/"));
        assert!(out.matches("<head>").count() == 1);
    }

    #[test]
    fn build_command_uses_headless_print_flags() {
        let req = request();
        let cmd = build_command(&req, Path::new("/tmp/markd-pdf-1/document.html"));
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect();
        assert!(args.iter().any(|a| a == "--headless"));
        assert!(args.iter().any(|a| a == "--no-pdf-header-footer"));
        assert!(args.iter().any(|a| a == "--generate-pdf-document-outline"));
        assert!(args.iter().any(|a| a == "--print-to-pdf=/tmp/out.pdf"));
        assert!(
            args.iter()
                .any(|a| a == "file:///tmp/markd-pdf-1/document.html")
        );
    }

    #[test]
    fn configured_engine_wins() {
        let p = resolve_engine("/opt/my-browser");
        assert_eq!(p, Some(PathBuf::from("/opt/my-browser")));
    }

    #[test]
    fn inject_toc_prepends_marker_and_renders_nav() {
        let src = "# 一\n\n## 二\n\n正文";
        let injected = inject_toc(src);
        assert!(injected.starts_with("[TOC]\n\n"));
        let html = crate::export::to_html("T", &injected, false);
        assert!(
            html.contains("<nav class=\"toc\">"),
            "应生成纸面目录：{html}"
        );
        assert!(html.contains("<h1"), "原标题应保留");
    }

    #[test]
    fn inject_toc_does_not_duplicate_existing_marker() {
        for marker in ["[TOC]", "[toc]"] {
            let src = format!("# 一\n\n{marker}\n\n正文");
            assert_eq!(inject_toc(&src), src, "{marker} 已存在时不应重复注入");
        }
    }

    #[test]
    fn inject_print_style_applies_paper_margins_font() {
        let opts = PdfOptions {
            paper: PaperSize::A3,
            landscape: true,
            margin_top: 30.0,
            margin_left: 12.0,
            font_size: 15.0,
            font_family: "Georgia,serif".to_string(),
            ..PdfOptions::default()
        };
        let html = "<html><head></head><body>hello</body></html>";
        let out = inject_print_style(html, &opts, "T", false);
        assert!(out.contains("@page{size:A3 landscape;margin:30mm 18mm 20mm 12mm;}"));
        assert!(out.contains("font-size:15pt !important"));
        assert!(out.contains("font-family:Georgia,serif !important"));
        assert!(
            !out.contains("markd-print-hf"),
            "CDP 模式不应插入 fixed 页眉页脚"
        );
    }

    #[test]
    fn header_footer_template_renders_placeholders_and_escapes_html() {
        let opts = PdfOptions::default();
        let out = header_footer_template("<{title}> {date} {page}/{total}", &opts, "A & B");
        assert!(out.contains("&lt;A &amp; B&gt;"));
        assert!(
            out.contains("<span class=\"pageNumber\"></span>/<span class=\"totalPages\"></span>")
        );
        assert!(out.contains(&today_string()), "{{date}} 应替换为当天日期");
        assert_eq!(header_footer_template("   ", &opts, "T"), "");
    }

    #[test]
    fn cdp_params_convert_mm_to_inches_and_swap_landscape() {
        let opts = PdfOptions {
            paper: PaperSize::A4,
            landscape: true,
            margin_top: 25.4,
            scale: 1.2,
            ..PdfOptions::default()
        };
        let p = opts.cdp_print_params("标题");
        assert!((p.margin_top - 1.0).abs() < 0.0001);
        assert!((p.paper_width - 11.69).abs() < 0.0001);
        assert!((p.paper_height - 8.27).abs() < 0.0001);
        assert!(p.landscape);
        assert!((p.scale - 1.2).abs() < 0.0001);
        assert!(p.footer_template.contains("pageNumber"));
    }

    #[test]
    fn cli_fallback_renders_fixed_header_footer_without_page_placeholders() {
        let opts = PdfOptions {
            header: "{title}".to_string(),
            ..PdfOptions::default()
        };
        let html = "<html><head></head><body>hello</body></html>";
        let out = inject_print_style(html, &opts, "标题", true);
        assert!(out.contains("class=\"markd-print-hf top\""));
        assert!(out.contains("class=\"markd-print-hf bottom\""));
        assert!(!out.contains("pageNumber"), "命令行降级没有动态页码");
    }

    #[test]
    fn include_toc_false_keeps_source_untouched() {
        let mut req = request();
        req.source = "# 标题\n\n正文".to_string();
        req.options.include_toc = false;
        let source = if req.options.include_toc {
            inject_toc(&req.source)
        } else {
            req.source.clone()
        };
        assert_eq!(source, "# 标题\n\n正文");
    }

    /// 手工验证用：本机有 Chrome/Edge 时跑一次真实打印。
    /// 默认 ignore，避免 CI 上没有浏览器或沙箱限制导致假失败。
    #[test]
    #[ignore = "需要本机安装 Chrome / Edge / Chromium"]
    fn convert_with_real_engine_writes_pdf() {
        let Some(engine) = resolve_engine("") else {
            return;
        };
        let target = std::env::temp_dir().join(format!(
            "markd-pdf-real-{}-{}.pdf",
            std::process::id(),
            unique_suffix()
        ));
        let options = PdfOptions {
            header: "{title} · {date}".to_string(),
            footer: "{title} · 第 {page} / {total} 页".to_string(),
            ..PdfOptions::default()
        };
        let req = PdfRequest {
            source: "# 中文标题\n\n正文 One two three.\n\n```rust\nfn main() {}\n```".to_string(),
            title: "PDF 测试".to_string(),
            target: target.clone(),
            base_dir: None,
            engine: engine.to_string_lossy().to_string(),
            options,
        };
        let out = convert(req, || false).expect("真实浏览器打印应成功");
        assert_eq!(out, target);
        let bytes = std::fs::read(&target).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(
            bytes.windows(9).any(|w| w == b"/Outlines"),
            "应该生成 PDF 侧边栏书签大纲"
        );
        let _ = std::fs::remove_file(&target);
    }

    /// 手工验证用：按自定义页面、字号、字体、页边距与页眉页脚导出一份多页 PDF。
    #[test]
    #[ignore = "需要本机安装 Chrome / Edge / Chromium；产物输出在临时目录"]
    fn convert_with_custom_options_writes_configured_pdf() {
        let Some(engine) = resolve_engine("") else {
            return;
        };
        let target = std::env::temp_dir().join("markd-pdf-custom-check.pdf");
        let options = PdfOptions {
            paper: PaperSize::A4,
            margin_top: 25.0,
            margin_bottom: 22.0,
            margin_left: 18.0,
            margin_right: 18.0,
            font_family: "Georgia,\"Songti SC\",serif".to_string(),
            font_size: 16.0,
            line_height: 1.8,
            header: "{title} · {date}".to_string(),
            footer: "{title} · 第 {page} / {total} 页".to_string(),
            header_font_size: 10.0,
            ..PdfOptions::default()
        };
        let source = format!(
            "# 自定义排版验证\n\n{}",
            (1..=80)
                .map(|i| format!(
                    "第 {i} 段：这是一段用于检验分页、字号、字体与页眉页脚是否生效的正文内容。"
                ))
                .collect::<Vec<_>>()
                .join("\n\n")
        );
        let req = PdfRequest {
            source,
            title: "自定义排版验证".to_string(),
            target: target.clone(),
            base_dir: None,
            engine: engine.to_string_lossy().to_string(),
            options,
        };
        convert(req, || false).expect("自定义配置打印应成功");
        let bytes = std::fs::read(&target).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.windows(9).any(|w| w == b"/Outlines"));
        eprintln!("CUSTOM_PDF={}", target.display());
    }
}
