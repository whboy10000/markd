//! 代码块转图片：把当前代码块画成带语法高亮与主题卡片样式的独立 SVG。
//!
//! 这里只产出 SVG 文本（不依赖 resvg / 文件对话框），app 层负责加载内置代码字体、
//! 栅格化成 PNG 并弹保存对话框。样式与主编辑区保持一致：外壳渐变、内卡圆角、
//! 语言药丸、行数信息与可选行号 gutter；颜色全部取自当前 [`Theme`] 与语法高亮结果。

use super::codeblock::lang_meta;
use super::syntax::{CodeScope, code_job_for};
use crate::theme::{Theme, ThemeKind};
use egui::{Color32, FontFamily};
use std::fmt::Write as _;
use unicode_width::UnicodeWidthChar;

/// 代码正文的 SVG 字体栈：所选字体排最前，后面是各平台常见等宽体与中文兜底。
///
/// `chosen` 是「设置 → 高级 → 代码块字体」选中的字体名；空串表示没选（用默认栈）。
fn code_font_stack(chosen: &str) -> String {
    let chosen = chosen.trim();
    if chosen.is_empty() {
        return "'JetBrains Mono', 'SF Mono', Menlo, Consolas, 'DejaVu Sans Mono', 'PingFang SC', 'Microsoft YaHei', 'Noto Sans CJK SC', monospace".to_string();
    }
    format!(
        "'{chosen}', 'JetBrains Mono', 'SF Mono', Menlo, Consolas, 'DejaVu Sans Mono', 'PingFang SC', 'Microsoft YaHei', 'Noto Sans CJK SC', monospace"
    )
}
const UI_FONT: &str = "'PingFang SC', 'Microsoft YaHei', 'Segoe UI', 'Helvetica Neue', Arial, 'Noto Sans CJK SC', sans-serif";

const CANVAS_MARGIN: f32 = 24.0;
const SHELL_RADIUS: f32 = 18.0;
const SHELL_PAD: f32 = 6.0;
const HEADER_H: f32 = 40.0;
const INNER_RADIUS: f32 = 12.0;
const PAD_Y: f32 = 12.0;
const CHAR_W_RATIO: f32 = 0.6; // JetBrains Mono 等宽字体的前进宽度：0.6em

#[derive(Clone)]
struct Run {
    text: String,
    color: Color32,
    bold: bool,
    italic: bool,
    underline: bool,
}

#[derive(Default)]
struct Line {
    runs: Vec<Run>,
}

impl Line {
    fn cols(&self) -> usize {
        self.runs
            .iter()
            .flat_map(|r| r.text.chars())
            .map(|c| c.width().unwrap_or(1))
            .sum()
    }

    fn is_empty(&self) -> bool {
        self.runs.iter().all(|r| r.text.is_empty())
    }
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn rgba_hex_alpha(c: Color32) -> (String, f32) {
    (hex(c), (c.a() as f32 / 255.0).clamp(0.0, 1.0))
}

fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            ' ' => out.push_str("&#160;"),
            c => out.push(c),
        }
    }
    out
}

/// 行首对齐的 4 列 Tab 展开；去掉源码末尾的单个换行，避免导出多出空白尾行。
fn normalize_source(code: &str) -> String {
    let code = code.strip_suffix('\n').unwrap_or(code);
    let mut out = String::with_capacity(code.len() + 8);
    for (li, line) in code.split('\n').enumerate() {
        if li > 0 {
            out.push('\n');
        }
        let mut col = 0usize;
        for ch in line.chars() {
            if ch == '\t' {
                let n = 4 - (col % 4);
                for _ in 0..n {
                    out.push(' ');
                }
                col += n;
            } else {
                out.push(ch);
                col += ch.width().unwrap_or(1);
            }
        }
    }
    out
}

fn section_flags(format: &egui::text::TextFormat) -> (bool, bool, bool) {
    let bold = matches!(
        &format.font_id.family,
        FontFamily::Name(name) if name.as_ref() == "markd-code-bold"
    );
    (bold, format.italics, format.underline.width > 0.0)
}

fn build_lines(code: &str, lang: &str, theme: &Theme) -> Vec<Line> {
    let mut lines: Vec<Line> = vec![Line::default()];
    if code.is_empty() {
        return lines;
    }
    let job = code_job_for(code, lang, theme, CodeScope::Block);
    for section in &job.sections {
        let Some(slice) = job
            .text
            .get(section.byte_range.start.0..section.byte_range.end.0)
        else {
            continue;
        };
        let (bold, italic, underline) = section_flags(&section.format);
        let color = section.format.color;
        let mut buf = String::new();
        for ch in slice.chars() {
            if ch == '\n' {
                if !buf.is_empty() {
                    lines.last_mut().unwrap().runs.push(Run {
                        text: std::mem::take(&mut buf),
                        color,
                        bold,
                        italic,
                        underline,
                    });
                }
                lines.push(Line::default());
            } else {
                buf.push(ch);
            }
        }
        if !buf.is_empty() {
            lines.last_mut().unwrap().runs.push(Run {
                text: buf,
                color,
                bold,
                italic,
                underline,
            });
        }
    }
    lines
}

struct Palette {
    canvas: Color32,
    shell_top: Color32,
    shell_bottom: Color32,
    shell_stroke: Color32,
    inner_top: Color32,
    inner_bottom: Color32,
    inner_stroke: Color32,
    header_line: Color32,
    pill_fill: Color32,
    pill_stroke: Color32,
    accent: Color32,
    muted: Color32,
    gutter_fill: Color32,
    gutter_line: Color32,
    line_no: Color32,
}

fn palette(theme: &Theme) -> Palette {
    let dark = theme.kind == ThemeKind::Dark;
    Palette {
        canvas: theme.bg,
        shell_top: theme.code_bg_top,
        shell_bottom: theme.code_bg_bottom,
        shell_stroke: if dark {
            Color32::from_rgba_unmultiplied(154, 162, 255, 46)
        } else {
            Color32::from_rgba_unmultiplied(99, 102, 241, 41)
        },
        inner_top: if dark {
            Color32::from_rgb(21, 29, 51)
        } else {
            Color32::from_rgb(255, 255, 255)
        },
        inner_bottom: if dark {
            Color32::from_rgb(18, 26, 46)
        } else {
            Color32::from_rgb(251, 252, 255)
        },
        inner_stroke: if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 19)
        } else {
            Color32::from_rgba_unmultiplied(27, 34, 51, 22)
        },
        header_line: if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 22)
        } else {
            Color32::from_rgba_unmultiplied(27, 34, 51, 20)
        },
        pill_fill: if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 14)
        } else {
            Color32::from_rgb(240, 243, 251)
        },
        pill_stroke: if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 25)
        } else {
            Color32::from_rgba_unmultiplied(27, 34, 51, 25)
        },
        accent: if dark {
            Color32::from_rgb(154, 162, 255)
        } else {
            Color32::from_rgb(99, 102, 241)
        },
        muted: if dark {
            Color32::from_rgb(127, 138, 167)
        } else {
            Color32::from_rgb(139, 149, 173)
        },
        gutter_fill: if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 8)
        } else {
            Color32::from_rgb(246, 248, 254)
        },
        gutter_line: if dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 18)
        } else {
            Color32::from_rgba_unmultiplied(27, 34, 51, 16)
        },
        line_no: if dark {
            Color32::from_rgb(112, 123, 153)
        } else {
            Color32::from_rgb(145, 155, 178)
        },
    }
}

fn gradient(out: &mut String, id: &str, top: Color32, bottom: Color32) {
    let _ = writeln!(
        out,
        "    <linearGradient id=\"{id}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\">\n      <stop offset=\"0\" stop-color=\"{}\"/>\n      <stop offset=\"1\" stop-color=\"{}\"/>\n    </linearGradient>",
        hex(top),
        hex(bottom)
    );
}

fn push_text_attrs(out: &mut String, run: &Run, fs: f32, fill: Color32) {
    let _ = write!(
        out,
        " fill=\"{}\" fill-opacity=\"{:.3}\"",
        hex(fill),
        fill.a() as f32 / 255.0
    );
    if run.bold {
        out.push_str(" font-weight=\"700\"");
    }
    if run.italic {
        out.push_str(" font-style=\"italic\"");
    }
    if run.underline {
        out.push_str(" text-decoration=\"underline\"");
    }
    let _ = write!(out, " font-size=\"{fs:.2}\"");
}

/// 生成代码块图片的 SVG 文本，同时返回逻辑像素下的 `(宽, 高)`。
/// SVG 本身按 1x 绘制，由调用方栅格化时统一放大（导出用 2x）。
pub fn code_image_svg(
    code: &str,
    lang: &str,
    theme: &Theme,
    show_line_numbers: bool,
    code_font: &str,
) -> (String, f32, f32) {
    let cp = palette(theme);
    let normalized = normalize_source(code);
    let lines = build_lines(&normalized, lang, theme);
    let line_count = lines.len().max(1);

    let fs = theme.code_font_size().clamp(11.0, 22.0);
    let line_h = theme.code_line_height().clamp(17.0, 34.0);
    let char_w = fs * CHAR_W_RATIO;
    let max_cols = lines.iter().map(Line::cols).max().unwrap_or(1).max(12);
    let lang_name = lang_meta(lang).name;
    let digits = line_count.to_string().len();
    let gutter_w = if show_line_numbers {
        16.0 + digits as f32 * char_w + 14.0
    } else {
        0.0
    };
    let code_pad_left = if show_line_numbers { 16.0 } else { 18.0 };
    let code_pad_right = 22.0;
    let text_w = max_cols as f32 * char_w;
    let inner_need_w = gutter_w + code_pad_left + text_w + code_pad_right;
    let shell_w = (inner_need_w + SHELL_PAD * 2.0).max(500.0);
    let shell_h = HEADER_H + SHELL_PAD + (PAD_Y * 2.0 + line_count as f32 * line_h) + SHELL_PAD;
    let total_w = (shell_w + CANVAS_MARGIN * 2.0).round();
    let total_h = (shell_h + CANVAS_MARGIN * 2.0).round();

    let sx = CANVAS_MARGIN;
    let sy = CANVAS_MARGIN;
    let inner_x = sx + SHELL_PAD;
    let inner_y = sy + HEADER_H + SHELL_PAD;
    let inner_w = shell_w - SHELL_PAD * 2.0;
    let inner_h = PAD_Y * 2.0 + line_count as f32 * line_h;

    let mut out = String::with_capacity(2048 + normalized.len() * 2);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{total_w:.0}\" height=\"{total_h:.0}\" viewBox=\"0 0 {total_w:.0} {total_h:.0}\" xml:space=\"preserve\">"
    );
    out.push_str("  <defs>\n");
    gradient(&mut out, "shellGrad", cp.shell_top, cp.shell_bottom);
    gradient(&mut out, "innerGrad", cp.inner_top, cp.inner_bottom);
    let _ = writeln!(
        out,
        "    <clipPath id=\"innerClip\"><rect x=\"{inner_x:.2}\" y=\"{inner_y:.2}\" width=\"{inner_w:.2}\" height=\"{inner_h:.2}\" rx=\"{INNER_RADIUS}\"/></clipPath>"
    );
    if show_line_numbers {
        let _ = writeln!(
            out,
            "    <clipPath id=\"gutterClip\"><rect x=\"{inner_x:.2}\" y=\"{inner_y:.2}\" width=\"{gutter_w:.2}\" height=\"{inner_h:.2}\"/></clipPath>"
        );
    }
    out.push_str("  </defs>\n");

    // 画布底
    let _ = writeln!(
        out,
        "  <rect x=\"0\" y=\"0\" width=\"{total_w:.0}\" height=\"{total_h:.0}\" fill=\"{}\"/>",
        hex(cp.canvas)
    );

    // 外壳
    let (shell_stroke_hex, shell_stroke_a) = rgba_hex_alpha(cp.shell_stroke);
    let _ = writeln!(
        out,
        "  <rect x=\"{sx:.2}\" y=\"{sy:.2}\" width=\"{shell_w:.2}\" height=\"{shell_h:.2}\" rx=\"{SHELL_RADIUS}\" fill=\"url(#shellGrad)\" stroke=\"{shell_stroke_hex}\" stroke-opacity=\"{shell_stroke_a:.3}\" stroke-width=\"1\"/>"
    );

    // 顶栏：语言药丸 + 行数
    let pill_h = 24.0;
    let pill_y = sy + (HEADER_H - pill_h) * 0.5;
    let pill_x = sx + 16.0;
    let pill_text_w = lang_name.chars().count() as f32 * 6.4;
    let pill_w = 26.0 + pill_text_w + 12.0;
    let (pill_stroke_hex, pill_stroke_a) = rgba_hex_alpha(cp.pill_stroke);
    let (pill_fill_hex, pill_fill_a) = rgba_hex_alpha(cp.pill_fill);
    let _ = writeln!(
        out,
        "  <rect x=\"{pill_x:.2}\" y=\"{pill_y:.2}\" width=\"{pill_w:.2}\" height=\"{pill_h}\" rx=\"8\" fill=\"{pill_fill_hex}\" fill-opacity=\"{pill_fill_a:.3}\" stroke=\"{pill_stroke_hex}\" stroke-opacity=\"{pill_stroke_a:.3}\" stroke-width=\"1\"/>"
    );
    let _ = writeln!(
        out,
        "  <circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"3\" fill=\"{}\"/>",
        pill_x + 12.0,
        pill_y + pill_h * 0.5,
        hex(cp.accent)
    );
    let _ = writeln!(
        out,
        "  <text x=\"{:.2}\" y=\"{:.2}\" font-family=\"{UI_FONT}\" font-size=\"11.5\" font-weight=\"600\" fill=\"{}\">{}</text>",
        pill_x + 21.0,
        pill_y + pill_h * 0.5 + 4.0,
        hex(cp.accent),
        escape_text(&lang_name)
    );
    let _ = writeln!(
        out,
        "  <text x=\"{:.2}\" y=\"{:.2}\" text-anchor=\"end\" font-family=\"{UI_FONT}\" font-size=\"11\" fill=\"{}\">{} 行</text>",
        sx + shell_w - 16.0,
        sy + HEADER_H * 0.5 + 4.0,
        hex(cp.muted),
        line_count
    );
    let (hl_hex, hl_a) = rgba_hex_alpha(cp.header_line);
    let _ = writeln!(
        out,
        "  <line x1=\"{:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{hl_hex}\" stroke-opacity=\"{hl_a:.3}\" stroke-width=\"1\"/>",
        sx + 14.0,
        sy + HEADER_H,
        sx + shell_w - 14.0,
        sy + HEADER_H
    );

    // 内卡底 + 内描边
    let (inner_stroke_hex, inner_stroke_a) = rgba_hex_alpha(cp.inner_stroke);
    let _ = writeln!(
        out,
        "  <rect x=\"{inner_x:.2}\" y=\"{inner_y:.2}\" width=\"{inner_w:.2}\" height=\"{inner_h:.2}\" rx=\"{INNER_RADIUS}\" fill=\"url(#innerGrad)\" stroke=\"{inner_stroke_hex}\" stroke-opacity=\"{inner_stroke_a:.3}\" stroke-width=\"1\"/>"
    );

    // 行号 gutter 背景与分隔线
    if show_line_numbers {
        let (g_hex, g_a) = rgba_hex_alpha(cp.gutter_fill);
        let _ = writeln!(
            out,
            "  <g clip-path=\"url(#innerClip)\">\n    <rect x=\"{inner_x:.2}\" y=\"{inner_y:.2}\" width=\"{gutter_w:.2}\" height=\"{inner_h:.2}\" fill=\"{g_hex}\" fill-opacity=\"{g_a:.3}\"/>"
        );
        let (gl_hex, gl_a) = rgba_hex_alpha(cp.gutter_line);
        let _ = writeln!(
            out,
            "    <line x1=\"{:.2}\" y1=\"{inner_y:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{gl_hex}\" stroke-opacity=\"{gl_a:.3}\" stroke-width=\"1\"/>\n  </g>",
            inner_x + gutter_w,
            inner_x + gutter_w,
            inner_y + inner_h
        );
    }

    // 代码文本
    let code_x = inner_x + gutter_w + code_pad_left;
    out.push_str("  <g font-family=\"");
    out.push_str(&code_font_stack(code_font));
    out.push_str("\">\n");
    for (i, line) in lines.iter().enumerate() {
        let line_top = inner_y + PAD_Y + i as f32 * line_h;
        let baseline = line_top + (line_h - fs) * 0.5 + fs * 0.78;
        if show_line_numbers {
            let _ = writeln!(
                out,
                "    <text x=\"{:.2}\" y=\"{baseline:.2}\" text-anchor=\"end\" fill=\"{}\" font-size=\"{fs:.2}\">{}</text>",
                inner_x + gutter_w - 12.0,
                hex(cp.line_no),
                i + 1
            );
        }
        if line.is_empty() {
            continue;
        }
        let _ = write!(out, "    <text x=\"{code_x:.2}\" y=\"{baseline:.2}\"");
        let mut attrs_written = false;
        for run in &line.runs {
            if !attrs_written {
                push_text_attrs(&mut out, run, fs, run.color);
                attrs_written = true;
            } else {
                out.push_str("<tspan");
                push_text_attrs(&mut out, run, fs, run.color);
                out.push('>');
                out.push_str(&escape_text(&run.text));
                out.push_str("</tspan>");
                continue;
            }
            out.push('>');
            out.push_str(&escape_text(&run.text));
        }
        out.push_str("</text>\n");
    }
    out.push_str("  </g>\n");
    out.push_str("</svg>\n");
    (out, total_w, total_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_contains_theme_surfaces_highlight_and_escapes_code() {
        let theme = Theme::get(ThemeKind::Light);
        let code = "fn main() {\n    let s = \"<a&b>\";\n}";
        let (svg, w, h) = code_image_svg(code, "rust", &theme, true, "");
        assert!(w > 500.0 && h > 120.0);
        assert!(svg.contains("linearGradient id=\"shellGrad\""));
        assert!(svg.contains("linearGradient id=\"innerGrad\""));
        assert!(svg.contains(">Rust<"));
        assert!(svg.contains(">3 行<"));
        assert!(svg.contains("&lt;a&amp;b&gt;"));
        // 语法着色：至少不止默认前景一种颜色。
        assert!(svg.matches("fill=\"#").count() > 6);
        assert!(svg.contains(">1</text>") && svg.contains(">3</text>"));
    }

    #[test]
    fn svg_without_line_numbers_omits_gutter_and_handles_empty_code() {
        let theme = Theme::get(ThemeKind::Dark);
        let (svg, _, _) = code_image_svg("", "", &theme, false, "");
        assert!(svg.contains(">Plain&#160;Text<"));
        assert!(svg.contains(">1 行<"));
        assert!(!svg.contains("gutterClip"));
    }

    #[test]
    fn tabs_expand_to_four_column_stops_and_trailing_newline_dropped() {
        let theme = Theme::get(ThemeKind::Light);
        let code = "a\tb\nab\tc\n";
        let norm = normalize_source(code);
        assert_eq!(norm, "a   b\nab  c");
        let lines = build_lines(&norm, "text", &theme);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].cols(), 5);
        assert_eq!(lines[1].cols(), 5);
    }
}
