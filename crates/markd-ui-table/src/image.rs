//! 表格「表格转图片」的 SVG 生成器。
//!
//! 样式对齐编辑器里的表格渲染：外框圆角 16 + `line_strong` 描边、表头淡靛蓝底、
//! 数据行可选斑马纹、网格线按「全部框线 / 极简框线」切换；行内格式（粗体 / 斜体 /
//! 下划线 / 删除线 / 高亮 / 行内代码 / 链接 / `<span style>` 颜色字号 / 上下标）
//! 按 `Theme` 解析成带样式的文本片段，换行后按单元格对齐方式摆放。
//!
//! 产出的 SVG 按 1x 逻辑像素绘制，由调用方栅格化成 2x PNG；本模块不依赖 egui 上下文。

use std::fmt::Write as _;

use crate::ast::{Align, Inline};
use crate::html_style::style_of;
use crate::theme::Theme;
use egui::Color32;

use crate::config::{TableDisplayConfig, TablePalette, table_cell_fill, table_palette};
use crate::workspace::TableBorderStyle;

const CANVAS_MARGIN: f32 = 24.0;
const TABLE_RADIUS: f32 = 16.0;
const CELL_PAD_X: f32 = 13.0;
const CELL_PAD_Y: f32 = 10.0;
const MIN_COL_W: f32 = 96.0;
const MAX_COL_W: f32 = 380.0;
const TARGET_MIN_W: f32 = 720.0;
const TARGET_MAX_W: f32 = 1440.0;

const UI_FONT: &str = "'Alibaba PuHuiTi 3.0','PingFang SC','Hiragino Sans GB','Noto Sans CJK SC','Microsoft YaHei','WenQuanYi Micro Hei',sans-serif";
const MONO_FONT: &str =
    "'JetBrains Mono','SF Mono','Menlo','Consolas','Noto Sans Mono CJK SC',monospace";

#[derive(Clone, Debug, PartialEq)]
struct TextStyle {
    color: Color32,
    size: f32,
    bold: bool,
    italic: bool,
    underline: Option<Color32>,
    strike: bool,
    bg: Option<Color32>,
    code: bool,
    mono: bool,
    link: bool,
    /// 0 = 正常基线，1 = 上标，-1 = 下标。
    shift: i8,
}

impl TextStyle {
    fn base(color: Color32, size: f32, bold: bool) -> Self {
        Self {
            color,
            size,
            bold,
            italic: false,
            underline: None,
            strike: false,
            bg: None,
            code: false,
            mono: false,
            link: false,
            shift: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Run {
    text: String,
    style: TextStyle,
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn hex_alpha(c: Color32) -> (String, f32) {
    (hex(c), c.a() as f32 / 255.0)
}

fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn parse_color(s: &str) -> Option<Color32> {
    crate::ast::parse_hex_rgb(s).map(|[r, g, b]| Color32::from_rgb(r, g, b))
}

/// 字符宽度估算：CJK / 全角 / emoji 占一个字号宽，等宽字体与拉丁字母按比例估算。
/// 只用于导出图片的盒内排版，不需要与屏幕上逐像素一致。
fn char_adv(ch: char, st: &TextStyle) -> f32 {
    let fs = st.size;
    if ch == '\t' {
        return fs * if st.mono { 2.4 } else { 2.0 };
    }
    let wide = ch as u32 >= 0x1100
        && (ch as u32 <= 0x115f
            || (0x2e80..=0xa4cf).contains(&(ch as u32))
            || (0xac00..=0xd7a3).contains(&(ch as u32))
            || (0xf900..=0xfaff).contains(&(ch as u32))
            || (0xfe30..=0xfe4f).contains(&(ch as u32))
            || (0xff00..=0xff60).contains(&(ch as u32))
            || (0xffe0..=0xffe6).contains(&(ch as u32))
            || (0x1f300..=0x1faff).contains(&(ch as u32))
            || (0x20000..=0x3fffd).contains(&(ch as u32)));
    if wide {
        return fs * (if st.bold { 1.02 } else { 1.0 });
    }
    if st.mono {
        return fs * 0.60;
    }
    match ch {
        ' ' => fs * 0.30,
        '\u{00a0}' => fs * 0.30,
        'i' | 'l' | 'I' | 'j' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' => fs * 0.30,
        'm' | 'w' | 'M' | 'W' => fs * 0.82,
        _ => fs * (if st.bold { 0.585 } else { 0.56 }),
    }
}

fn measure_run(text: &str, st: &TextStyle) -> f32 {
    text.chars().map(|c| char_adv(c, st)).sum()
}

fn measure_line(line: &[Run]) -> f32 {
    line.iter().map(|r| measure_run(&r.text, &r.style)).sum()
}

fn push_text(out: &mut Vec<Run>, text: &str, st: &TextStyle) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut()
        && last.style == *st
    {
        last.text.push_str(text);
        return;
    }
    out.push(Run {
        text: text.to_string(),
        style: st.clone(),
    });
}

/// 递归把行内 AST 展开成带样式的文本片段（保留换行，由换行阶段统一折断）。
fn collect_runs(inlines: &[Inline], theme: &Theme, st: &TextStyle, out: &mut Vec<Run>) {
    let recurse = |children: &[Inline], style: TextStyle, out: &mut Vec<Run>| {
        collect_runs(children, theme, &style, out);
    };
    for inl in inlines {
        match inl {
            Inline::Text(t) => push_text(out, t, st),
            Inline::Strong(v) => {
                let mut s = st.clone();
                s.bold = true;
                recurse(v, s, out);
            }
            Inline::Emph(v) => {
                let mut s = st.clone();
                s.italic = true;
                recurse(v, s, out);
            }
            Inline::Strike(v) => {
                let mut s = st.clone();
                s.strike = true;
                recurse(v, s, out);
            }
            Inline::Underline { color, content } => {
                let mut s = st.clone();
                s.underline = Some(color.as_deref().and_then(parse_color).unwrap_or(st.color));
                recurse(content, s, out);
            }
            Inline::Highlight(v) => {
                let mut s = st.clone();
                s.color = theme.highlight_fg();
                s.bg = Some(theme.highlight_bg());
                recurse(v, s, out);
            }
            Inline::Sup(v) | Inline::Sub(v) => {
                let mut s = st.clone();
                s.size = st.size * 0.72;
                s.shift = if matches!(inl, Inline::Sup(_)) { 1 } else { -1 };
                recurse(v, s, out);
            }
            Inline::Code(t) => {
                push_text(
                    out,
                    t,
                    &TextStyle {
                        color: theme.inline_code_fg(),
                        size: st.size * 0.88,
                        bold: st.bold,
                        italic: false,
                        underline: None,
                        strike: false,
                        bg: Some(theme.inline_code_bg()),
                        code: true,
                        mono: true,
                        link: false,
                        shift: 0,
                    },
                );
            }
            Inline::CodeChip { text, .. } => {
                push_text(
                    out,
                    text,
                    &TextStyle {
                        color: theme.inline_code_fg(),
                        size: st.size * 0.88,
                        bold: st.bold,
                        italic: false,
                        underline: None,
                        strike: false,
                        bg: Some(theme.inline_code_bg()),
                        code: true,
                        mono: true,
                        link: false,
                        shift: 0,
                    },
                );
            }
            Inline::Link { label, url } => {
                let mut s = st.clone();
                if url.starts_with("markd-blockref://") {
                    s.color = theme.accent;
                    s.bg = Some(theme.accent.gamma_multiply(0.12));
                } else {
                    s.color = theme.link;
                    s.link = true;
                }
                recurse(label, s, out);
            }
            Inline::Image { alt, url, .. } => {
                let txt = if alt.is_empty() { url } else { alt };
                let mut s = st.clone();
                s.color = theme.dim;
                s.size = st.size * 0.88;
                push_text(out, &format!("[图片: {txt}]"), &s);
            }
            Inline::Math(t) => {
                let mut s = st.clone();
                s.color = theme.heading;
                s.mono = true;
                push_text(out, &markd_core_math::math_pretty(t), &s);
            }
            Inline::Wiki(raw) => {
                let (content, _) = crate::ast::wiki_parts(raw);
                let mut s = st.clone();
                s.color = theme.accent;
                s.bold = true;
                push_text(out, "#", &s);
                push_text(out, content, &s);
            }
            Inline::Footnote(id) => {
                let mut s = st.clone();
                s.color = theme.accent;
                s.size = st.size * 0.75;
                push_text(out, &format!("[{id}]"), &s);
            }
            Inline::Span { tag, content } => {
                let css = style_of(tag, st.size);
                let mut s = st.clone();
                s.size = css.font_size_px.unwrap_or(st.size);
                if let Some([r, g, b]) = css.color {
                    s.color = Color32::from_rgb(r, g, b);
                }
                if let Some([r, g, b]) = css.background {
                    let bg = Color32::from_rgb(r, g, b);
                    let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
                    s.color = if lum < 140.0 {
                        Color32::from_rgb(0xf8, 0xfa, 0xfc)
                    } else {
                        Color32::from_rgb(0x1f, 0x29, 0x37)
                    };
                    s.bg = Some(bg);
                }
                recurse(content, s, out);
            }
            Inline::Break => push_text(out, "\n", st),
            Inline::Anchor(_) => {}
        }
    }
}

/// 按宽度把片段折成多行：逐字贪心断行（对应编辑器 `break_anywhere = true`），
/// 保留硬换行 `\n`，同一样式的相邻字符合并回一个 Run。
fn wrap_runs(runs: &[Run], max_w: f32) -> Vec<Vec<Run>> {
    let mut lines: Vec<Vec<Run>> = Vec::new();
    let mut cur: Vec<Run> = Vec::new();
    let mut cur_w = 0.0f32;
    let limit = max_w.max(24.0);
    for run in runs {
        for ch in run.text.chars() {
            if ch == '\n' {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0.0;
                continue;
            }
            let adv = char_adv(ch, &run.style);
            if cur_w + adv > limit && !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0.0;
            }
            if cur_w == 0.0 && ch == ' ' {
                // 折行后行首空格不占位，和浏览器/egui 折行一致。
                continue;
            }
            let mut buf = [0u8; 4];
            push_text(&mut cur, ch.encode_utf8(&mut buf), &run.style);
            cur_w += adv;
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

fn cell_runs(
    cell: &[Inline],
    theme: &Theme,
    pal: &TablePalette,
    size: f32,
    color: Color32,
    bold: bool,
) -> Vec<Run> {
    let mut out = Vec::new();
    if cell.is_empty() {
        let mut s = TextStyle::base(pal.alpha(pal.muted, 0.5), size, false);
        s.bold = false;
        push_text(&mut out, "—", &s);
        return out;
    }
    let st = TextStyle::base(color, size, bold);
    collect_runs(cell, theme, &st, &mut out);
    if out.is_empty() {
        let s = TextStyle::base(pal.alpha(pal.muted, 0.5), size, false);
        push_text(&mut out, "—", &s);
    }
    out
}

/// 生成表格图片 SVG 文本，同时返回逻辑像素下的 `(宽, 高)`。
///
/// `display.zebra` 控制斑马纹，`display.border` 控制网格线（全部框线 / 极简）；
/// 折叠预览与活动单元格高亮属于编辑态交互，不进入导出图。
pub fn table_image_svg(
    caption: &str,
    head: &[Vec<Inline>],
    rows: &[Vec<Vec<Inline>>],
    align: &[Align],
    theme: &Theme,
    display: &TableDisplayConfig,
) -> (String, f32, f32) {
    let pal = table_palette(theme);
    let zebra = display.zebra;
    let border = display.border;
    let cols = head
        .len()
        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
        .max(1);
    let total_rows = rows.len() + 1;
    let fs = theme.body.max(11.0);
    let line_h = (fs * 1.45).max(20.0);

    // 每格先按未折行状态算出自然宽度，再决定最终列宽。
    let mut col_nat = vec![MIN_COL_W; cols];
    let header_cell = |c: usize| -> &[Inline] { head.get(c).map(|v| v.as_slice()).unwrap_or(&[]) };
    let data_cell = |r: usize, c: usize| -> &[Inline] {
        rows.get(r)
            .and_then(|row| row.get(c))
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    };
    for (c, slot) in col_nat.iter_mut().enumerate() {
        let runs = cell_runs(header_cell(c), theme, &pal, fs, pal.head_ink(), true);
        let mut w = runs
            .iter()
            .map(|r| measure_run(&r.text, &r.style))
            .sum::<f32>();
        for (ri, _) in rows.iter().enumerate() {
            let runs = cell_runs(
                data_cell(ri, c),
                theme,
                &pal,
                fs,
                if c == 0 { pal.ink } else { pal.ink_soft },
                c == 0,
            );
            let rw = runs
                .iter()
                .map(|r| measure_run(&r.text, &r.style))
                .sum::<f32>();
            w = w.max(rw);
        }
        *slot = (w + CELL_PAD_X * 2.0).clamp(MIN_COL_W, MAX_COL_W);
    }
    let nat_sum: f32 = col_nat.iter().sum();
    let target = nat_sum.clamp(TARGET_MIN_W, TARGET_MAX_W);
    let mut col_w: Vec<f32> = if (nat_sum - target).abs() < 0.5 {
        col_nat.clone()
    } else if nat_sum < target {
        let extra = target - nat_sum;
        let weight_sum: f32 = col_nat.iter().sum::<f32>().max(1.0);
        col_nat
            .iter()
            .map(|w| w + extra * (*w / weight_sum))
            .collect()
    } else {
        let k = target / nat_sum.max(1.0);
        col_nat.iter().map(|w| (w * k).max(MIN_COL_W)).collect()
    };
    // 四舍五入到整像素，避免右缘出现半像素缝隙。
    for w in &mut col_w {
        *w = w.round().max(MIN_COL_W);
    }
    let table_w: f32 = col_w.iter().sum();

    // 逐行排版：表头 + 数据行，每格保留自己的折行结果与对齐方式。
    struct CellLayout {
        lines: Vec<Vec<Run>>,
    }
    let mut row_layouts: Vec<Vec<CellLayout>> = Vec::with_capacity(total_rows);
    let mut row_h: Vec<f32> = Vec::with_capacity(total_rows);
    for r in 0..total_rows {
        let is_head = r == 0;
        let data_row = r.saturating_sub(1);
        let mut cells = Vec::with_capacity(cols);
        let mut max_lines = 1usize;
        for (c, &col_width) in col_w.iter().enumerate() {
            let color = if is_head {
                pal.head_ink()
            } else if c == 0 {
                pal.ink
            } else {
                pal.ink_soft
            };
            let cell = if is_head {
                header_cell(c)
            } else {
                data_cell(data_row, c)
            };
            let runs = cell_runs(cell, theme, &pal, fs, color, is_head || c == 0);
            let lines = wrap_runs(&runs, col_width - CELL_PAD_X * 2.0);
            max_lines = max_lines.max(lines.len());
            cells.push(CellLayout { lines });
        }
        let h = (max_lines as f32 * line_h + CELL_PAD_Y * 2.0).max(42.0);
        row_layouts.push(cells);
        row_h.push(h);
    }
    let table_h: f32 = row_h.iter().sum();

    // 标题（可选）画在表格上方居中，对应编辑器里的 `table_caption_ui`。
    let cap_text = caption.trim();
    let cap_fs = (theme.body - 3.0).max(12.0);
    let cap_line_h = cap_fs * 1.55;
    let cap_lines: Vec<String> = if cap_text.is_empty() {
        Vec::new()
    } else {
        let mut out: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut w = 0.0f32;
        let cap_st = TextStyle {
            color: pal.ink,
            size: cap_fs,
            bold: true,
            italic: false,
            underline: None,
            strike: false,
            bg: None,
            code: false,
            mono: false,
            link: false,
            shift: 0,
        };
        for ch in cap_text.chars() {
            if ch == '\n' {
                out.push(std::mem::take(&mut cur));
                w = 0.0;
                continue;
            }
            let adv = char_adv(ch, &cap_st);
            if w + adv > table_w && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
                w = 0.0;
            }
            cur.push(ch);
            w += adv;
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    };
    let cap_block_h = if cap_lines.is_empty() {
        0.0
    } else {
        cap_lines.len() as f32 * cap_line_h + 10.0
    };

    let table_x = CANVAS_MARGIN;
    let table_y = CANVAS_MARGIN + cap_block_h;
    let total_w = (table_w + CANVAS_MARGIN * 2.0).round();
    let total_h = (table_y + table_h + CANVAS_MARGIN).round();
    let table_bottom = table_y + table_h;

    let mut out = String::with_capacity(2048 + table_h as usize);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{total_w:.0}\" height=\"{total_h:.0}\" viewBox=\"0 0 {total_w:.0} {total_h:.0}\" xml:space=\"preserve\">"
    );
    let _ = writeln!(
        out,
        "  <defs><clipPath id=\"tableClip\"><rect x=\"{table_x:.2}\" y=\"{table_y:.2}\" width=\"{table_w:.2}\" height=\"{table_h:.2}\" rx=\"{TABLE_RADIUS}\"/></clipPath></defs>"
    );
    let _ = writeln!(
        out,
        "  <rect x=\"0\" y=\"0\" width=\"{total_w:.0}\" height=\"{total_h:.0}\" fill=\"{}\"/>",
        hex(theme.bg)
    );

    // 标题
    if !cap_lines.is_empty() {
        for (li, line) in cap_lines.iter().enumerate() {
            let lw: f32 = {
                let st = TextStyle::base(pal.ink, cap_fs, true);
                line.chars().map(|c| char_adv(c, &st)).sum()
            };
            let x = table_x + (table_w - lw) * 0.5;
            let baseline =
                CANVAS_MARGIN + li as f32 * cap_line_h + cap_line_h * 0.5 + cap_fs * 0.34;
            let _ = writeln!(
                out,
                "  <text x=\"{x:.2}\" y=\"{baseline:.2}\" font-family=\"{UI_FONT}\" font-size=\"{cap_fs:.2}\" font-weight=\"700\" fill=\"{}\">{}</text>",
                hex(pal.ink),
                escape_text(line)
            );
        }
    }

    out.push_str("  <g clip-path=\"url(#tableClip)\">\n");
    // 单元格底色
    let mut y = table_y;
    for (r, &rh) in row_h.iter().enumerate() {
        let mut x = table_x;
        for &cw in &col_w {
            let fill = table_cell_fill(
                &pal,
                zebra,
                r == 0,
                r.saturating_sub(1),
                false,
                false,
                false,
            );
            let _ = writeln!(
                out,
                "    <rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{cw:.2}\" height=\"{rh:.2}\" fill=\"{}\"/>",
                hex(fill)
            );
            x += cw;
        }
        y += rh;
    }
    // 网格线
    if border != TableBorderStyle::Minimal {
        let mut ly = table_y;
        for (r, &rh) in row_h.iter().enumerate() {
            ly += rh;
            if r + 1 < total_rows {
                let color = if r == 0 { pal.line_strong } else { pal.line };
                let (c_hex, c_a) = hex_alpha(color);
                let _ = writeln!(
                    out,
                    "    <line x1=\"{table_x:.2}\" y1=\"{ly:.2}\" x2=\"{:.2}\" y2=\"{ly:.2}\" stroke=\"{c_hex}\" stroke-opacity=\"{c_a:.3}\" stroke-width=\"1\"/>",
                    table_x + table_w
                );
            }
        }
    }
    if border == TableBorderStyle::All {
        let mut lx = table_x;
        for &cw in col_w.iter().take(cols.saturating_sub(1)) {
            lx += cw;
            let (c_hex, c_a) = hex_alpha(pal.line);
            let _ = writeln!(
                out,
                "    <line x1=\"{lx:.2}\" y1=\"{table_y:.2}\" x2=\"{lx:.2}\" y2=\"{table_bottom:.2}\" stroke=\"{c_hex}\" stroke-opacity=\"{c_a:.3}\" stroke-width=\"1\"/>"
            );
        }
    }
    out.push_str("  </g>\n");
    let (border_hex, border_a) = hex_alpha(pal.line_strong);
    let _ = writeln!(
        out,
        "  <rect x=\"{table_x:.2}\" y=\"{table_y:.2}\" width=\"{table_w:.2}\" height=\"{table_h:.2}\" rx=\"{TABLE_RADIUS}\" fill=\"none\" stroke=\"{border_hex}\" stroke-opacity=\"{border_a:.3}\" stroke-width=\"1.2\"/>"
    );

    // 单元格文本
    let code_border = theme.inline_code_border();
    let mut y = table_y;
    for (cells, &rh) in row_layouts.iter().zip(row_h.iter()) {
        let mut x = table_x;
        for (c, cell) in cells.iter().enumerate() {
            let cw = col_w[c];
            let a = align.get(c).copied().unwrap_or(Align::Left);
            for (li, line) in cell.lines.iter().enumerate() {
                let lw = measure_line(line);
                let mut tx = match a {
                    Align::Left => x + CELL_PAD_X,
                    Align::Center => x + (cw - lw) * 0.5,
                    Align::Right => x + cw - CELL_PAD_X - lw,
                };
                let line_top = y + CELL_PAD_Y + li as f32 * line_h;
                let baseline = line_top + (line_h - fs) * 0.5 + fs * 0.80;
                for run in line {
                    let st = &run.style;
                    let rw = measure_run(&run.text, st);
                    if let Some(bg) = st.bg {
                        let (bg_hex, bg_a) = hex_alpha(bg);
                        let pad = if st.code { 2.5 } else { 1.0 };
                        let (ry, rh, rx) = if st.code {
                            (line_top + 1.0, line_h - 2.0, 5.0)
                        } else {
                            (line_top + 2.0, line_h - 4.0, 3.0)
                        };
                        let _ = writeln!(
                            out,
                            "  <rect x=\"{:.2}\" y=\"{ry:.2}\" width=\"{:.2}\" height=\"{rh:.2}\" rx=\"{rx}\" fill=\"{bg_hex}\" fill-opacity=\"{bg_a:.3}\"/>",
                            tx - pad,
                            rw + pad * 2.0
                        );
                        if st.code
                            && let Some(bc) = code_border
                        {
                            let (bc_hex, bc_a) = hex_alpha(bc);
                            let _ = writeln!(
                                out,
                                "  <rect x=\"{:.2}\" y=\"{ry:.2}\" width=\"{:.2}\" height=\"{rh:.2}\" rx=\"{rx}\" fill=\"none\" stroke=\"{bc_hex}\" stroke-opacity=\"{bc_a:.3}\" stroke-width=\"1\"/>",
                                tx - pad,
                                rw + pad * 2.0
                            );
                        }
                    }
                    let by = baseline
                        + match st.shift {
                            1 => -fs * 0.30,
                            -1 => fs * 0.18,
                            _ => 0.0,
                        };
                    let _ = write!(
                        out,
                        "  <text x=\"{tx:.2}\" y=\"{by:.2}\" font-size=\"{:.2}\"",
                        st.size
                    );
                    let _ = write!(out, "{}", text_extra_attrs(st));
                    out.push('>');
                    out.push_str(&escape_text(&run.text));
                    out.push_str("</text>\n");
                    if let Some(uc) = st.underline {
                        let (u_hex, u_a) = hex_alpha(uc);
                        let _ = writeln!(
                            out,
                            "  <line x1=\"{tx:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{u_hex}\" stroke-opacity=\"{u_a:.3}\" stroke-width=\"1.2\"/>",
                            baseline + 2.4,
                            tx + rw,
                            baseline + 2.4
                        );
                    }
                    if st.strike {
                        let _ = writeln!(
                            out,
                            "  <line x1=\"{tx:.2}\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{}\" stroke-width=\"1.1\"/>",
                            baseline - fs * 0.30,
                            tx + rw,
                            baseline - fs * 0.30,
                            hex(st.color)
                        );
                    }
                    tx += rw;
                }
            }
            x += cw;
        }
        y += rh;
    }
    out.push_str("</svg>\n");
    (out, total_w, total_h)
}

fn text_extra_attrs(st: &TextStyle) -> String {
    let mut s = format!(
        " font-family=\"{}\" fill=\"{}\" fill-opacity=\"{:.3}\"",
        if st.mono { MONO_FONT } else { UI_FONT },
        hex(st.color),
        st.color.a() as f32 / 255.0
    );
    if st.bold {
        s.push_str(" font-weight=\"700\"");
    }
    if st.italic {
        s.push_str(" font-style=\"italic\"");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeKind;

    fn has_hex(svg: &str, c: Color32) -> bool {
        svg.contains(hex(c).as_str())
    }

    fn inlines(s: &str) -> Vec<Inline> {
        vec![Inline::Text(s.to_string())]
    }

    #[test]
    fn svg_uses_theme_surfaces_and_table_fills() {
        let theme = Theme::get(ThemeKind::Light);
        let pal = table_palette(&theme);
        let head = vec![inlines("姓名"), inlines("备注")];
        let rows = vec![
            vec![inlines("小明"), inlines("第一行")],
            vec![inlines("小红"), inlines("第二行")],
        ];
        let aligns = vec![Align::Left, Align::Center];
        let cfg = TableDisplayConfig::default();
        let (svg, w, h) = table_image_svg("成员表", &head, &rows, &aligns, &theme, &cfg);
        assert!(w > 400.0 && h > 100.0);
        assert!(has_hex(&svg, theme.bg), "画布底色应取主题背景");
        assert!(has_hex(&svg, pal.paper), "表格纸面底应取主题纸面色");
        let head_fill = table_cell_fill(&pal, cfg.zebra, true, 0, false, false, false);
        let stripe_fill = table_cell_fill(&pal, cfg.zebra, false, 1, false, false, false);
        assert!(has_hex(&svg, head_fill));
        assert!(has_hex(&svg, stripe_fill));
        assert!(has_hex(&svg, pal.line_strong));
        assert!(svg.contains("成员表"));
        assert!(svg.contains("小明"));
    }

    #[test]
    fn minimal_border_has_no_grid_lines_and_no_zebra_when_disabled() {
        let theme = Theme::get(ThemeKind::Dark);
        let pal = table_palette(&theme);
        let head = vec![inlines("A"), inlines("B")];
        let rows = vec![
            vec![inlines("1"), inlines("2")],
            vec![inlines("3"), inlines("4")],
        ];
        let aligns = vec![Align::Left, Align::Left];
        let cfg = TableDisplayConfig {
            border: TableBorderStyle::Minimal,
            zebra: false,
            ..TableDisplayConfig::default()
        };
        let (svg, _, _) = table_image_svg("", &head, &rows, &aligns, &theme, &cfg);
        assert!(!svg.contains("<line"), "极简框线不应画内部分隔线");
        let stripe_fill = table_cell_fill(&pal, true, false, 1, false, false, false);
        let paper = table_cell_fill(&pal, false, false, 1, false, false, false);
        assert_ne!(stripe_fill, paper);
        assert!(!has_hex(&svg, stripe_fill), "关闭斑马纹后不应出现条纹色");
    }

    #[test]
    fn inline_styles_and_escaping_are_rendered() {
        let theme = Theme::get(ThemeKind::Light);
        let cell = vec![
            Inline::Strong(vec![Inline::Text("粗<&>".to_string())]),
            Inline::Text(" ".to_string()),
            Inline::Code("let x = 1;".to_string()),
            Inline::Strike(vec![Inline::Text("删".to_string())]),
        ];
        let cfg = TableDisplayConfig::default();
        let (svg, _, _) = table_image_svg(
            "",
            &[cell],
            &[vec![inlines("普通\u{200b}")]],
            &[Align::Left],
            &theme,
            &cfg,
        );
        assert!(svg.contains("粗&lt;&amp;&gt;"));
        assert!(svg.contains("font-weight=\"700\""));
        assert!(svg.contains("let x = 1;"));
        assert!(has_hex(&svg, theme.inline_code_fg()));
        assert!(
            svg.contains("<line") && svg.contains("stroke-width=\"1.1\""),
            "删除线应被画出"
        );
    }

    #[test]
    fn long_cell_wraps_within_column_width() {
        let theme = Theme::get(ThemeKind::Light);
        let long = "这是一段很长的单元格文字，需要按列宽自动折成多行显示，不能直接溢出到表格外。"
            .repeat(4);
        let cfg = TableDisplayConfig::default();
        let (svg, _, _) = table_image_svg(
            "",
            &[inlines("列")],
            &[vec![inlines(&long)], vec![inlines("短")]],
            &[Align::Left],
            &theme,
            &cfg,
        );
        assert!(svg.matches(">这是").count() >= 1);
        // 折行后同一单元格内容会拆成多个 <text> 元素。
        assert!(svg.matches("<text").count() >= 4);
    }
}
