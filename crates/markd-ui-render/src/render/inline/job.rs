//! 行内 `LayoutJob` 构建：样式 span、选区高亮与公式美化。

use super::*;

/// 行内公式占位段左右各留的呼吸位（px），让公式不像素级贴死相邻正文。
const MATH_PAD: f32 = 1.0;

/// 渲染态书签槽位用的透明占位字符（私用区，宽 24px）。
/// 选单个字符是为了让整个槽位在折行时保持一个不可拆分的单元。
pub const BOOKMARK_SLOT_CHAR: char = '\u{E3F1}';
/// 书签槽位在行内占的宽度（px）：18px 标记 + 左右各 3px 呼吸位。
pub const BOOKMARK_SLOT_WIDTH: f32 = 24.0;
/// 0.1px 透明占位字在 epaint 里的实际推进量：字号太小会被栅格层按像素取整到 2px。
/// 以前按 0.05 估算，两个相邻书签的槽位只有 26px 且标记矩形把间距算到前一个字上，
/// 结果两个 18px 标记负 3px 叠在一起。
const BOOKMARK_TINY_ADVANCE: f32 = 2.0;
/// 段首书签前垫一个透明零宽字，让书签占位段不是整段第一个字形——
/// epaint 不会给段落首字形加 `extra_letter_spacing`，否则段首书签只剩 2px 宽。
const BOOKMARK_SLOT_PAD_CHAR: char = '\u{200B}';

/// 渲染态书签槽位格式：0.1px 透明字 + 字距，占位段总宽 = 24px。
/// 字号极小所以不会撑高行距（与公式占位同一口径）。
pub fn bookmark_slot_placeholder_format() -> TextFormat {
    TextFormat {
        font_id: FontId::new(0.1, FontFamily::Proportional),
        color: Color32::TRANSPARENT,
        extra_letter_spacing: (BOOKMARK_SLOT_WIDTH - BOOKMARK_TINY_ADVANCE).max(0.0),
        ..Default::default()
    }
}

fn bookmark_slot_pad_format() -> TextFormat {
    TextFormat {
        font_id: FontId::new(0.1, FontFamily::Proportional),
        color: Color32::TRANSPARENT,
        ..Default::default()
    }
}

/// 编辑态书签标签的格式：**保留原始标签字符**（TextEdit 的光标下标必须和
/// 缓冲区一一对应），用 0.1px 透明字 + 负/正字距把整段标签压成 24px；
/// `glyph_flags` / `plain_char_index` 按字号 ≤ 0.5 认它为隐藏标记。
pub fn bookmark_slot_tag_format(tag: &str) -> TextFormat {
    let n = tag.chars().count().max(1) as f32;
    let mut f = TextFormat {
        font_id: FontId::new(0.1, FontFamily::Proportional),
        color: Color32::TRANSPARENT,
        ..Default::default()
    };
    // 每个 0.1px 透明字实际推进 2px，n 个字符天然占 2n px（比 24px 宽得多）；
    // 用负字距把总推进量压回 24px：n·(2 + spacing) = BOOKMARK_SLOT_WIDTH。
    f.extra_letter_spacing = BOOKMARK_SLOT_WIDTH / n - BOOKMARK_TINY_ADVANCE;
    f
}

/// 编辑态扫描：`chars[i..]` 以书签 `<a id="markd-bookmark-…"></a>` 开头时
/// 返回整段标签的字符数（含开闭标签）。
fn bookmark_anchor_len(chars: &[char], i: usize) -> Option<usize> {
    if chars.get(i) != Some(&'<') || i + 3 >= chars.len() {
        return None;
    }
    // 标签最多也就几十个字符（id 是递增数字），截一段足够判断。
    let max = (chars.len() - i).min(128);
    let window: String = chars[i..i + max].iter().collect();
    if !window.starts_with("<a") {
        return None;
    }
    let gt = window.find('>')?;
    let open = &window[..=gt];
    if !crate::anchor::explicit_ids(open)
        .iter()
        .any(|id| crate::anchor::is_bookmark_id(id))
    {
        return None;
    }
    let close = window[gt + 1..].find("</a>")?;
    let end_byte = gt + 1 + close + "</a>".len();
    Some(window[..end_byte].chars().count())
}

/// 行内公式在 galley 里占用的位置信息。排版时先放一段透明占位字符，
/// 拿到 galley 后再把 RaTeX 原生形状画到占位字符的基线上。
pub struct InlineMathRun {
    pub marker: char,
    /// 原生显示列表形状（已按正文字号渲染）。
    pub math: Option<RenderedMath>,
    /// 缩放后的显示尺寸。
    pub size: egui::Vec2,
    /// 缩放后基线到公式顶部的距离。
    pub baseline: f32,
    /// 墨迹左缘相对占位段左端的偏移：以段内第一个占位字符为基准，
    /// 已扣掉 `extra_letter_spacing` 的首字符位移与 RaTeX 的左侧影。
    pub ink_dx: f32,
    /// 应用的缩放比例。
    pub scale: f32,
    /// 这一行的行高是否为这条公式特意撑高过：撑高过就在行内垂直居中，
    /// 否则按文字基线对齐（普通短公式必须贴基线，才不会看起来浮起来）。
    pub tall: bool,
}

/// 行内公式排版上下文：负责取原生形状、算显示尺寸并记录占位字符。
pub struct MathBuild<'a> {
    pub ctx: &'a egui::Context,
    pub images: &'a mut ImageCache,
    pub max_width: f32,
    pub runs: Vec<InlineMathRun>,
    /// 占位字符在当前字号下的真实推进量：`(字号, 推进量)`。
    pub unit: Option<(f32, f32)>,
}

impl MathBuild<'_> {
    /// 量出一个占位字符排版时真正占掉的宽度。
    ///
    /// 占位用的是私用区字符，正文字体里没有它的字形。而 epaint 两条 API 对
    /// 「缺字形」的处理不一致：`Fonts::glyph_width` 直接返回 `0`，真正排版走的
    /// `glyph_info` 则退回该字体的 `.notdef` 豆腐块（约 0.5–0.6em）。按
    /// `glyph_width` 算个数就会得到「一像素一个字符」，每个再按豆腐块宽推进，
    /// 占位被撑成公式宽度的 6–9 倍：`$x^2$` 实测占位 144px 而墨迹只有 13.6px，
    /// 公式两侧凭空多出大段空白，整段正文被顶到好几行去。所以用一次真实排版量。
    ///
    /// 豆腐块宽度只取决于字体与字号，与是哪个私用区字符无关，按字号缓存一次。
    fn marker_unit(&mut self, sample: char, font_id: &egui::FontId, size: f32) -> f32 {
        if let Some((s, u)) = self.unit
            && (s - size).abs() < 0.01
        {
            return u;
        }
        let probe = format!("{sample}{sample}");
        let unit = self.ctx.fonts_mut(|f| {
            f.layout_no_wrap(probe, font_id.clone(), Color32::TRANSPARENT)
                .size()
                .x
        }) / 2.0;
        // 字体真给了个零宽字形时按 0.5px 兜底，免得占位彻底塌掉、正文压在公式上。
        let unit = if unit.is_finite() { unit.max(0.5) } else { 0.5 };
        self.unit = Some((size, unit));
        unit
    }

    fn push(&mut self, tex: &str, job: &mut LayoutJob, theme: &Theme, size: f32) {
        // 行内公式用正文字号渲染，与文字基线对齐。
        let Some(math) = self.images.math_shapes(tex, size, MathDisplay::Inline) else {
            return;
        };
        // 宽公式不能撑出版心。高度不再压扁到 1.45em——行列式 / 分段函数这类
        // 多行结构压扁后既看不清，又会盖住上下行：改成让占位段的行高陪着
        // 公式一起长，公式就待在自己那一行里。上限 3em：再高（十几行的矩阵）
        // 就等比缩，否则整段行距会被一条公式撑得没法看。
        let max_w = (self.max_width * 0.92).max(24.0);
        let max_h = size * 3.0;
        let scale = (max_h / math.size.y.max(1.0))
            .min(max_w / math.size.x.max(1.0))
            .min(1.0);
        let display = math.size * scale;
        let baseline = math.baseline * scale;

        let marker = char::from_u32(0xE000 + self.runs.len() as u32).unwrap_or('\u{FFFC}');
        let font_id = theme.fmt(size).font_id;
        let unit = self.marker_unit(marker, &font_id, size);
        let natural = self
            .ctx
            .fonts_mut(|f| f.row_height(&font_id))
            .max(size * 1.2);
        // 占位段宽 = 公式真实墨迹宽 + 左右各 PAD 呼吸位。RaTeX 报的 `width` 不含
        // 左侧影，墨迹会从 x=0 以左开始，照它预留会把正文挤到公式底下；用墨迹
        // 左缘反推偏移，公式就正好待在占位段里，与 `行内代码` 一样贴着正文——
        // 源文里公式两侧怎么写空格就留多少，不额外塞空隙。
        let (ink_w, ink_left) = if math.ink.is_positive() {
            (math.ink.width() * scale, math.ink.min.x * scale)
        } else {
            (display.x, 0.0)
        };
        let reserved = (ink_w + 2.0 * MATH_PAD).max(unit);

        let mut f = theme.fmt(size);
        f.color = Color32::TRANSPARENT;
        // epaint 的 `extra_letter_spacing` 加在段内**每个**字符之前（含第一个，
        // 实测 epaint 0.37），所以 n 个占位字符的总推进量是 `n·(u + s)`，第一个
        // 字符还整体右移了 s。要让占位段正好等于 reserved 并把墨迹摆正：
        //     s = reserved/n − u                      段宽 = reserved
        //     墨迹左缘 = 段左端 + (reserved − 墨迹宽)/2
        // 占位字符本身透明，靠负间距重叠在一起也看不见。
        let count = ((reserved / unit).round() as usize).clamp(2, 256);
        let spacing = reserved / count as f32 - unit;
        f.extra_letter_spacing = spacing;
        let ink_dx = (reserved - ink_w) * 0.5 - spacing - ink_left;
        // 只有当公式比正常行高还高时才撑行（上下各留 1px 净空）；
        // 普通短公式保持原行高，否则整段文字的行距会被它带松。
        let tall = display.y + 2.0 > natural;
        if tall {
            f.line_height = Some(display.y + 2.0);
        }
        job.append(&marker.to_string().repeat(count), 0.0, f);
        self.runs.push(InlineMathRun {
            marker,
            math: Some(math),
            size: display,
            baseline,
            ink_dx,
            scale,
            tall,
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub fn append_inline(
    job: &mut LayoutJob,
    inl: &Inline,
    theme: &Theme,
    size: f32,
    color: Color32,
    bold: bool,
    italic: bool,
    strike: bool,
    // 下划线颜色：`None` 无下划线；`Some(c)` 用颜色 `c` 画下划线而文字颜色不变。
    underline: Option<Color32>,
    highlight: bool,
    linked: bool,
    mut math: Option<&mut MathBuild<'_>>,
) {
    match inl {
        Inline::Text(t) => {
            let mut f = if bold {
                theme.bold_fmt(size, color)
            } else {
                theme.fmt(size)
            };
            // 高亮底色由用户自定义，亮底沿用正文色、暗底切近白；
            // 这里优先于链接色，否则高亮里的链接会在深底色上变成深蓝。
            f.color = if highlight {
                theme.highlight_fg()
            } else if linked {
                theme.link
            } else {
                color
            };
            f.italics = italic;
            if strike {
                f.strikethrough = Stroke::new(1.0, f.color);
            }
            if let Some(uc) = underline {
                f.underline = Stroke::new(1.0, uc);
            }
            if highlight {
                f.background = theme.highlight_bg();
            }
            if linked {
                f.underline = Stroke::new(1.0, theme.link);
            }
            job.append(t, 0.0, f);
        }
        Inline::Strong(v) => {
            // 继承当前正文色，用 markd-bold 真粗体字族——与编辑态 inline_job 一致。
            // 之前换成 bold_color() 强调色 + wght 伪粗，导致鼠标离开加粗文字
            // （从编辑态切到渲染态）时突然变色、且变细。
            for x in v {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    color,
                    true,
                    italic,
                    strike,
                    underline,
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
        }
        Inline::Underline {
            color: ucolor,
            content,
        } => {
            // 带颜色的下划线只改线的颜色、不改字色；无颜色（普通 `<u>`）跟随正文色。
            let uc = ucolor
                .as_deref()
                .and_then(crate::ast::parse_hex_rgb)
                .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                .unwrap_or(color);
            for x in content {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    color,
                    bold,
                    italic,
                    strike,
                    Some(uc),
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
        }
        Inline::Emph(v) => {
            for x in v {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    color,
                    bold,
                    true,
                    strike,
                    underline,
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
        }
        Inline::Strike(v) => {
            for x in v {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    color,
                    bold,
                    italic,
                    true,
                    underline,
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
        }
        Inline::Highlight(v) => {
            // 传下去的文字色按高亮底色自适应，深底色也能看清。
            let fg = theme.highlight_fg();
            for x in v {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    fg,
                    bold,
                    italic,
                    strike,
                    underline,
                    true,
                    linked,
                    math.as_deref_mut(),
                );
            }
        }
        Inline::Sup(v) | Inline::Sub(v) => {
            // 上下标：缩到正文的 72%，上标贴行顶、下标贴行底，借助 epaint 的
            // TextFormat.valign 获得真正的基线抬升 / 下沉。
            let start = job.sections.len();
            for x in v {
                append_inline(
                    job,
                    x,
                    theme,
                    size * 0.72,
                    color,
                    bold,
                    italic,
                    strike,
                    underline,
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
            let valign = if matches!(inl, Inline::Sup(_)) {
                egui::Align::TOP
            } else {
                egui::Align::BOTTOM
            };
            let end = start.min(job.sections.len());
            for sec in &mut job.sections[start..end] {
                sec.format.valign = valign;
            }
        }
        Inline::Code(t) => {
            // 行内代码样式对齐方案 B / C：字号缩到 0.88，圆角代码片由
            // inline_code_bg_shapes 单独绘制（TextFormat 的背景画不了圆角）。
            job.append(t, 0.0, inline_code_format(theme, size));
        }
        Inline::Link { label, .. } => {
            for x in label {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    color,
                    bold,
                    italic,
                    strike,
                    underline,
                    highlight,
                    true,
                    math.as_deref_mut(),
                );
            }
        }
        Inline::Image { alt, url, .. } => {
            let txt = if alt.is_empty() { url } else { alt };
            let mut f = theme.fmt(size * 0.88);
            f.color = theme.dim;
            job.append(&format!("[图片: {}]", txt), 0.0, f);
        }
        Inline::Math(t) => {
            if let Some(m) = math.as_mut() {
                m.push(t, job, theme, size);
            } else {
                let mut f = theme.mono_fmt();
                f.color = theme.heading;
                job.append(&math_pretty(t), 0.0, f);
            }
        }
        Inline::Wiki(raw) => {
            // 井号标签：显示 `#` + 内容（颜色后缀藏起来），圆角底色由
            // `tag_bg_shapes` 按 section 标记叠画在文字下层。
            let (content, spec) = crate::ast::wiki_parts(raw);
            let hf = tag_hash_format(theme, size, color, spec);
            job.append("#", 0.0, hf);
            let f = tag_text_format(theme, size, color, spec);
            job.append(content, 0.0, f);
        }
        Inline::Footnote(id) => {
            let mut f = theme.fmt(size * 0.75);
            f.color = theme.accent;
            job.append(&format!("[{}]", id), 0.0, f);
        }
        Inline::Span { tag, content } => {
            // 内嵌 HTML：`<span style="color:red; background:#fde68a; font-size:18px">`
            // 就地换颜色、背景与字号，认不出的属性沿用外层样式（读取是纯函数，
            // 定值测过）。标签本身不占字符位，与 `collect_link_ranges` 的计数口径一致。
            let st = crate::html_style::style_of(tag, size);
            let size = st.font_size_px.unwrap_or(size);
            let color = st
                .color
                .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                .unwrap_or(color);
            let bg = st.background.map(|[r, g, b]| Color32::from_rgb(r, g, b));
            let sec_start = job.sections.len();
            for x in content {
                append_inline(
                    job,
                    x,
                    theme,
                    size,
                    color,
                    bold,
                    italic,
                    strike,
                    underline,
                    highlight,
                    linked,
                    math.as_deref_mut(),
                );
            }
            if let Some(bg) = bg {
                let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
                let fg = if lum < 140.0 {
                    Color32::from_rgb(0xf8, 0xfa, 0xfc)
                } else {
                    Color32::from_rgb(0x1f, 0x29, 0x37)
                };
                let start = sec_start.min(job.sections.len());
                for sec in &mut job.sections[start..] {
                    sec.format.background = bg;
                    sec.format.color = fg;
                }
            }
        }
        // 显式锚点只是跳转落点：导出时原样写回源码，渲染态不占字符位。
        // 书签例外：留一个 24px 透明槽位，后面由 draw_bookmark_markers 叠画主题强调色标记。
        Inline::Anchor(tag) => {
            if crate::anchor::explicit_ids(tag)
                .iter()
                .any(|id| crate::anchor::is_bookmark_id(id))
            {
                if job.text.is_empty() || job.text.ends_with('\n') {
                    job.append(
                        &BOOKMARK_SLOT_PAD_CHAR.to_string(),
                        0.0,
                        bookmark_slot_pad_format(),
                    );
                }
                job.append(
                    &BOOKMARK_SLOT_CHAR.to_string(),
                    0.0,
                    bookmark_slot_placeholder_format(),
                );
            }
        }
        Inline::Break => job.append("\n", 0.0, theme.fmt(size)),
    }
}

/// 行内代码的排版格式：字号 0.88、品红/天蓝文字、垂直居中对齐。
/// 背景不在这里画——TextFormat 的背景只能是直角矩形，圆角代码片
/// 由 [`inline_code_bg_shapes`] 在文字下层单独绘制。
pub fn inline_code_format(theme: &Theme, size: f32) -> TextFormat {
    TextFormat {
        font_id: FontId::new(size * 0.88, FontFamily::Monospace),
        color: theme.inline_code_fg(),
        background: Color32::TRANSPARENT,
        expand_bg: 0.0,
        valign: egui::Align::Center,
        ..Default::default()
    }
}

pub fn build_layout(
    inlines: &[Inline],
    theme: &Theme,
    size: f32,
    color: Color32,
    bold: bool,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    // 长 URL / 无空格的中文也要按宽度折断，避免溢出窗口被裁掉。
    job.wrap.break_anywhere = true;
    for i in inlines {
        append_inline(
            &mut job, i, theme, size, color, bold, false, false, None, false, false, None,
        );
    }
    if inlines.is_empty() {
        job.append(" ", 0.0, theme.fmt(size));
    }
    job
}

/// 与 [`build_layout`] 相同，但行内公式会以 RaTeX 图片占位并记录位置。
pub fn build_layout_with_math(
    inlines: &[Inline],
    theme: &Theme,
    size: f32,
    color: Color32,
    bold: bool,
    math: &mut MathBuild<'_>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.break_anywhere = true;
    for i in inlines {
        append_inline(
            &mut job,
            i,
            theme,
            size,
            color,
            bold,
            false,
            false,
            None,
            false,
            false,
            Some(&mut *math),
        );
    }
    if inlines.is_empty() {
        job.append(" ", 0.0, theme.fmt(size));
    }
    job
}

pub fn math_pretty(tex: &str) -> String {
    let mut s = tex.to_string();
    const PAIRS: &[(&str, &str)] = &[
        ("\\times", "×"),
        ("\\cdot", "·"),
        ("\\int", "∫"),
        ("\\sum", "∑"),
        ("\\alpha", "α"),
        ("\\beta", "β"),
        ("\\gamma", "γ"),
        ("\\delta", "δ"),
        ("\\pi", "π"),
        ("\\infty", "∞"),
        ("\\sqrt", "√"),
        ("\\leq", "≤"),
        ("\\geq", "≥"),
        ("\\neq", "≠"),
        ("\\rightarrow", "→"),
        ("\\Rightarrow", "⇒"),
        ("\\in", "∈"),
        ("\\partial", "∂"),
        ("\\nabla", "∇"),
        ("\\approx", "≈"),
        ("\\pm", "±"),
        ("\\frac", ""),
        ("\\left", ""),
        ("\\right", ""),
        ("{", ""),
        ("}", ""),
        ("$$", ""),
    ];
    for (a, b) in PAIRS {
        s = s.replace(a, b);
    }
    s
}

/// 编辑态的行内排版：**缓冲区仍然是原始 Markdown**（保证光标/字节偏移正确），
/// 但把 `**`、`*`、`~~`、`` ` ``、`[label](url)` 这些标记用 0.1px 透明字渲染，
/// 于是看起来就是渲染后的富文本，而不是源码。
/// 编辑态识别 `<u>` / `<u style="text-decoration-color:#ef4444">` 开标签：
/// 返回 `(标签字符数, 颜色)`；颜色是 `#rrggbb` 解析出的 RGB。不是下划线开标签返回 None。
fn underline_tag_at(chars: &[char], i: usize) -> Option<(usize, Option<[u8; 3]>)> {
    if chars.get(i) != Some(&'<') || !matches!(chars.get(i + 1), Some('u') | Some('U')) {
        return None;
    }
    let limit = (i + 96).min(chars.len());
    let gt = (i + 2..limit).find(|&k| chars[k] == '>')?;
    let tag: String = chars[i..=gt].iter().collect();
    let color = crate::ast::underline_open_tag(&tag)?;
    let rgb = color.as_deref().and_then(crate::ast::parse_hex_rgb);
    Some((gt + 1 - i, rgb))
}

pub fn inline_job(
    text: &str,
    theme: &Theme,
    size: f32,
    color: Color32,
    wrap_width: f32,
    cursor: Option<usize>,
    // 当前文本选区（缓冲区字符下标）。行内代码的底色改由
    // inline_code_bg_shapes 画在文字下层，选区天然盖在上面，这里不再使用。
    _sel: Option<(usize, usize)>,
) -> LayoutJob {
    let marker = TextFormat {
        font_id: FontId::new(0.1, FontFamily::Proportional),
        color: Color32::TRANSPARENT,
        line_height: None,
        ..Default::default()
    };
    let bold_family = FontFamily::Name("markd-bold".into());

    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    job.wrap.break_anywhere = true;

    let chars: Vec<char> = text.chars().collect();

    // 预扫描行内标记 run：星号按「粗体 run(n>=2) / 斜体 run(n==1)」分组，
    // 波浪号、反引号各自一组。组内成对的标记隐藏渲染；落单的（手打的 *、
    // 敲了一半的 **、未闭合的反引号）按普通文字显示——否则打字时看不见刚
    // 敲的星号，像按键没生效。斜体/删除线的配对标记始终隐藏；加粗和行内代码
    // 在光标进入其内部时露出这一对标记（部分源码模式），方便看清哪些字加了
    // 格式、哪些没加、以及标记落点。
    let mut lone: Vec<usize> = Vec::new();
    // 每个反引号 run 起始处的长度（连续 n 个反引号是一组定界符）。
    let mut tick_run_len: Vec<usize> = vec![0; chars.len()];
    // 成对的行内代码反引号 run 起止位置（开、闭 run 的起始下标）。
    let mut tick_pairs: Vec<(usize, usize)> = Vec::new();
    // 没有同长度闭合串的落单反引号 run。
    let mut tick_lone: Vec<usize> = Vec::new();
    // 夹在一对同长度反引号之间、作为代码正文出现的不同长度反引号 run。
    let mut tick_content: Vec<usize> = Vec::new();
    // 成对加粗 run 的起始下标（每两个一组：开标记、闭标记）。
    let bold_runs: Vec<usize>;
    // 成对 `<em>` / `</em>` 的起始下标（同样两两一组）。斜体按钮写的就是这套
    // 标签，要和 `**` 一样支持「光标进去就露出标记」，否则点完斜体只看到倾斜的
    // 字、看不到标记落点。
    let em_tags: Vec<usize>;
    // 成对 `~~` 的起始下标（两两一组）：删除线按钮写的就是它，同一个口径。
    let strike_runs: Vec<usize>;
    // 成对 `==` 的起始下标（两两一组）：工具条 / 菜单的「高亮」写的就是它。
    let highlight_runs: Vec<usize>;
    {
        let mut ital: Vec<usize> = Vec::new();
        let mut bold: Vec<usize> = Vec::new();
        let mut tilde: Vec<usize> = Vec::new();
        let mut eq: Vec<usize> = Vec::new();
        let mut em: Vec<usize> = Vec::new();
        let mut ticks_raw: Vec<(usize, usize)> = Vec::new();
        let mut i = 0usize;
        while i < chars.len() {
            match chars[i] {
                '*' => {
                    let n = chars[i..].iter().take_while(|&&x| x == '*').count();
                    if n == 1 {
                        ital.push(i);
                    } else {
                        bold.push(i);
                    }
                    i += n;
                }
                '~' if chars.get(i + 1) == Some(&'~') => {
                    tilde.push(i);
                    i += 2;
                }
                '=' if chars.get(i + 1) == Some(&'=') => {
                    eq.push(i);
                    i += 2;
                }
                '`' => {
                    let n = chars[i..].iter().take_while(|&&x| x == '`').count();
                    tick_run_len[i] = n;
                    ticks_raw.push((i, n));
                    i += n;
                }
                '<' if tag_at(&chars, i, "<em>") => {
                    em.push(i);
                    i += 4;
                }
                '<' if tag_at(&chars, i, "</em>") => {
                    em.push(i);
                    i += 5;
                }
                _ => i += 1,
            }
        }
        // 同组奇数个时，最后一个 run 没有配对对象（落单）
        let mark_lone = |v: &[usize], out: &mut Vec<usize>| {
            if v.len() % 2 == 1 {
                out.push(v[v.len() - 1]);
            }
        };
        mark_lone(&ital, &mut lone);
        mark_lone(&bold, &mut lone);
        mark_lone(&tilde, &mut lone);
        mark_lone(&eq, &mut lone);
        // 反引号定界符必须「同长度」配对：``a`b`` 的开闭都是双反引号，
        // 中间那个单反引号只是代码正文。找不到同长度闭合串的 run 落单当普通文字。
        let mut used = vec![false; ticks_raw.len()];
        for idx in 0..ticks_raw.len() {
            if used[idx] {
                continue;
            }
            let (start, len) = ticks_raw[idx];
            if let Some(j) = (idx + 1..ticks_raw.len()).find(|&j| !used[j] && ticks_raw[j].1 == len)
            {
                used[idx] = true;
                // 开闭之间长度不同的反引号 run 是代码正文，不参与定界符配对，
                // 渲染时也不能切换 `code` 状态。
                for k in idx + 1..j {
                    if !used[k] {
                        used[k] = true;
                        tick_content.push(ticks_raw[k].0);
                    }
                }
                used[j] = true;
                tick_pairs.push((start, ticks_raw[j].0));
            } else {
                tick_lone.push(start);
            }
        }
        bold_runs = bold;
        em_tags = em;
        strike_runs = tilde;
        highlight_runs = eq;
    }
    // 光标落在某对反引号之间（含两反引号中间的空代码）→ 露出这一对反引号。
    // 加粗同理：光标在 `**粗体**` 内部时露出这一对 `**`；斜体的 `<em>`、
    // 删除线的 `~~`、高亮的 `==` 也一样。
    let mut reveal_tick: Vec<usize> = Vec::new();
    let mut reveal_bold: Vec<usize> = Vec::new();
    let mut reveal_em: Vec<usize> = Vec::new();
    let mut reveal_strike: Vec<usize> = Vec::new();
    let mut reveal_highlight: Vec<usize> = Vec::new();
    if let Some(c) = cursor {
        for &(a, b) in &tick_pairs {
            if a < c && c <= b {
                reveal_tick.push(a);
                reveal_tick.push(b);
            }
        }
        for pair in bold_runs.chunks_exact(2) {
            let (a, b) = (pair[0], pair[1]);
            if a < c && c <= b {
                reveal_bold.push(a);
                reveal_bold.push(b);
            }
        }
        for pair in em_tags.chunks(2) {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            if a < c && c <= b {
                reveal_em.push(a);
                reveal_em.push(b);
            }
        }
        for pair in strike_runs.chunks(2) {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            if a < c && c <= b {
                reveal_strike.push(a);
                reveal_strike.push(b);
            }
        }
        for pair in highlight_runs.chunks(2) {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            if a < c && c <= b {
                reveal_highlight.push(a);
                reveal_highlight.push(b);
            }
        }
    }

    // 0 = 正常，1 = 上标，-1 = 下标（`<sup>` / `<sub>` 隐藏标签并切换字号与对齐）。
    let script = std::cell::Cell::new(0i8);
    let fmt_now = |code: bool,
                   italic: bool,
                   bold: bool,
                   strike: bool,
                   highlight: bool,
                   underline: Option<Color32>| {
        // 与渲染态同口径：用户把高亮调深时，里面的字切成近白。
        let color = if highlight {
            theme.highlight_fg()
        } else {
            color
        };
        if code {
            inline_code_format(theme, size)
        } else {
            let (fsize, valign) = match script.get() {
                1 => (size * 0.72, egui::Align::TOP),
                -1 => (size * 0.72, egui::Align::BOTTOM),
                _ => (size, egui::Align::BOTTOM),
            };
            TextFormat {
                font_id: FontId::new(
                    fsize,
                    if bold {
                        bold_family.clone()
                    } else {
                        FontFamily::Proportional
                    },
                ),
                color,
                valign,
                italics: italic,
                background: if highlight {
                    theme.highlight_bg()
                } else {
                    Color32::TRANSPARENT
                },
                strikethrough: if strike {
                    Stroke::new(1.0, color)
                } else {
                    Stroke::NONE
                },
                underline: underline
                    .map(|uc| Stroke::new(1.0, uc))
                    .unwrap_or(Stroke::NONE),
                line_height: None,
                ..Default::default()
            }
        }
    };

    // 预扫描井号标签（`#内容{颜色}`），编辑态与渲染态一样始终显示为胶囊。
    let wiki_spans = crate::ast::wiki_spans(&chars);
    let mut wiki_at = vec![usize::MAX; chars.len()];
    for (idx, sp) in wiki_spans.iter().enumerate() {
        if let Some(slot) = wiki_at.get_mut(sp.open) {
            *slot = idx;
        }
    }

    let mut i = 0usize;
    let mut bold = false;
    let mut italic = false;
    let mut strike = false;
    let mut highlight = false;
    // 当前下划线颜色：`None` 无下划线；`Some(c)` 下划线用颜色 c。
    let mut underline: Option<Color32> = None;
    let mut code = false;

    fn push(job: &mut LayoutJob, c: char, f: &TextFormat) {
        let mut buf = [0u8; 4];
        job.append(c.encode_utf8(&mut buf), 0.0, f.clone());
    }

    // 判断下标 i 处是否是完整标签（如 "<strong>"）
    fn tag_at(chars: &[char], i: usize, tag: &str) -> bool {
        let t: Vec<char> = tag.chars().collect();
        i + t.len() <= chars.len() && chars[i..i + t.len()] == t[..]
    }

    while i < chars.len() {
        let c = chars[i];

        // 书签标签：隐藏源码、压成一个 24px 透明槽位（字形仍留在 galley 里，
        // 保证 TextEdit 的光标/选区下标与缓冲区一一对应），标记由视图层叠画。
        if c == '<'
            && !code
            && let Some(n) = bookmark_anchor_len(&chars, i)
        {
            let tag: String = chars[i..i + n].iter().collect();
            job.append(&tag, 0.0, bookmark_slot_tag_format(&tag));
            i += n;
            continue;
        }

        // <strong> / </strong>：与 ** 一致地隐藏标签、切换粗体；
        // 配不上对（孤立的开/闭标签）就按普通文字原样显示
        if c == '<' && tag_at(&chars, i, "<strong>") {
            let f = if bold {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for k in i..i + 8 {
                push(&mut job, chars[k], &f);
            }
            bold = !bold;
            i += 8;
            continue;
        }
        if c == '<' && tag_at(&chars, i, "</strong>") {
            let f = if bold {
                marker.clone()
            } else {
                fmt_now(code, italic, bold, strike, highlight, underline)
            };
            for k in i..i + 9 {
                push(&mut job, chars[k], &f);
            }
            bold = !bold;
            i += 9;
            continue;
        }
        // <em> / </em>：与 * 一致地隐藏标签、切换斜体；
        // 配不上对（孤立的开/闭标签）就按普通文字原样显示。
        // 光标落在这对标签之间时露出它们（部分源码模式，和 `**` 同一口径），
        // 标记本身按正体显示，免得看起来像斜体的一部分。
        if c == '<' && tag_at(&chars, i, "<em>") {
            let f = if reveal_em.contains(&i) {
                fmt_now(code, false, bold, strike, highlight, underline)
            } else if italic {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for k in i..i + 4 {
                push(&mut job, chars[k], &f);
            }
            italic = !italic;
            i += 4;
            continue;
        }
        if c == '<' && tag_at(&chars, i, "</em>") {
            let f = if reveal_em.contains(&i) {
                fmt_now(code, false, bold, strike, highlight, underline)
            } else if italic {
                marker.clone()
            } else {
                fmt_now(code, italic, bold, strike, highlight, underline)
            };
            for k in i..i + 5 {
                push(&mut job, chars[k], &f);
            }
            italic = !italic;
            i += 5;
            continue;
        }
        // <u> / </u>：下划线按钮写的就是这一对。此前没有分支，标签按普通文字
        // 原样显示——不只难看，标签还会占字宽，编辑态「看得见的文字」和
        // `plain()` 对不上，拖选/剪切的字符换算随之偏。与 `<strong>` 同口径：
        // 隐藏标签、把中间的文字置下划线。
        if c == '<'
            && !code
            && let Some((n, ucolor)) = underline_tag_at(&chars, i)
        {
            for &ch in &chars[i..i + n] {
                push(&mut job, ch, &marker);
            }
            underline = Some(
                ucolor
                    .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                    .unwrap_or(color),
            );
            i += n;
            continue;
        }
        if c == '<' && !code && tag_at(&chars, i, "</u>") {
            for &ch in &chars[i..i + 4] {
                push(&mut job, ch, &marker);
            }
            underline = None;
            i += 4;
            continue;
        }
        // `<sup>` / `<sub>`：快捷栏上下标按钮写的就是这一对。隐藏标签并把中间
        // 文字缩小、上移 / 下移；标签用透明标记槽吃掉，保持所见字符换算一致。
        if c == '<' && !code && tag_at(&chars, i, "<sup>") {
            for &ch in &chars[i..i + 5] {
                push(&mut job, ch, &marker);
            }
            script.set(1);
            i += 5;
            continue;
        }
        if c == '<' && !code && tag_at(&chars, i, "</sup>") {
            for &ch in &chars[i..i + 6] {
                push(&mut job, ch, &marker);
            }
            script.set(0);
            i += 6;
            continue;
        }
        if c == '<' && !code && tag_at(&chars, i, "<sub>") {
            for &ch in &chars[i..i + 5] {
                push(&mut job, ch, &marker);
            }
            script.set(-1);
            i += 5;
            continue;
        }
        if c == '<' && !code && tag_at(&chars, i, "</sub>") {
            for &ch in &chars[i..i + 6] {
                push(&mut job, ch, &marker);
            }
            script.set(0);
            i += 6;
            continue;
        }
        // `<br>`：所见文本里它是一个空格，标签本身不该占位置。
        if c == '<'
            && let Some(n) = break_tag_at(&chars, i)
        {
            for &ch in &chars[i..i + n] {
                push(&mut job, ch, &marker);
            }
            i += n;
            continue;
        }
        if c == '`' {
            let n = tick_run_len.get(i).copied().unwrap_or(1).max(1);
            if tick_content.contains(&i) {
                // 代码正文里的反引号：按当前 code 样式原样显示，不切换状态。
                let f = fmt_now(code, italic, bold, strike, highlight, underline);
                for _ in 0..n {
                    push(&mut job, c, &f);
                }
                i += n;
                continue;
            }
            let f = if tick_lone.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else if reveal_tick.contains(&i) {
                // 光标在代码内：这一组反引号按代码样式显示，和正文连成一片，
                // 用户可以直接删改这段源码。
                fmt_now(true, italic, bold, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for _ in 0..n {
                push(&mut job, c, &f);
            }
            code = !code;
            i += n;
            continue;
        }
        if c == '*' {
            let n = chars[i..].iter().take_while(|&&x| x == '*').count();
            let f = if lone.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else if reveal_bold.contains(&i) {
                // 光标在加粗范围内：露出这一对 **（普通字重，避免闭合标记
                // 跟着变粗、看起来像多敲了一个星号）。
                fmt_now(code, italic, false, strike, highlight, underline)
            } else {
                marker.clone()
            };
            for _ in 0..n {
                push(&mut job, '*', &f);
            }
            if n >= 2 {
                bold = !bold;
            } else {
                italic = !italic;
            }
            i += n;
            continue;
        }
        if c == '~' && i + 1 < chars.len() && chars[i + 1] == '~' {
            let f = if lone.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else if reveal_strike.contains(&i) {
                // 光标落在删除线范围内：露出这一对 ~~（不带删除线，免得
                // 标记本身被划掉、看着像多敲了两个波浪号）。
                fmt_now(code, italic, bold, false, highlight, underline)
            } else {
                marker.clone()
            };
            push(&mut job, '~', &f);
            push(&mut job, '~', &f);
            strike = !strike;
            i += 2;
            continue;
        }
        if c == '=' && i + 1 < chars.len() && chars[i + 1] == '=' {
            let f = if lone.contains(&i) {
                fmt_now(code, italic, bold, strike, highlight, underline)
            } else if reveal_highlight.contains(&i) {
                // 光标落在高亮范围内：露出这一对 `==`（不带高亮底色，免得
                // 标记本身被涂亮、看着像多涂了两个等号）。
                fmt_now(code, italic, bold, strike, false, underline)
            } else {
                marker.clone()
            };
            push(&mut job, '=', &f);
            push(&mut job, '=', &f);
            highlight = !highlight;
            i += 2;
            continue;
        }
        // 行内井号标签 `#内容` / `#内容{blue}`：
        // 始终显示为 `#` + 内容（彩色圆角胶囊），颜色后缀 `{…}` 用透明标记隐藏；
        // 和参考页一致，光标落在标签内时胶囊样式也不拆开。
        if c == '#'
            && !code
            && let Some(&idx) = wiki_at.get(i)
            && idx != usize::MAX
        {
            let sp = wiki_spans[idx];
            let raw: String = chars[sp.content_start..sp.end].iter().collect();
            let (_, spec) = crate::ast::wiki_parts(&raw);
            let hf = tag_hash_format(theme, size, color, spec);
            push(&mut job, '#', &hf);
            let tf = tag_text_format(theme, size, color, spec);
            for k in sp.content_start..sp.content_end {
                push(&mut job, chars[k], &tf);
            }
            for k in sp.content_end..sp.end {
                push(&mut job, chars[k], &marker);
            }
            i = sp.end;
            continue;
        }
        if c == '[' {
            let close = chars[i..].iter().position(|ch| *ch == ']').map(|k| i + k);
            if let Some(close) = close {
                if close + 1 < chars.len() && chars[close + 1] == '(' {
                    if let Some(rel) = chars[close + 1..].iter().position(|ch| *ch == ')') {
                        let end = close + 1 + rel;
                        let link_fmt = TextFormat {
                            font_id: FontId::new(size, FontFamily::Proportional),
                            color: theme.link,
                            underline: Stroke::new(1.0, theme.link),
                            line_height: None,
                            ..Default::default()
                        };
                        // 光标在这个链接的源码范围内（标签或地址）→ 露出
                        // `[标签](地址)`，进入可编辑的源码模式。
                        let revealed = cursor.is_some_and(|c| i < c && c <= end);
                        if revealed {
                            let plain = fmt_now(false, italic, bold, strike, highlight, underline);
                            let url_fmt = TextFormat {
                                font_id: FontId::new(size, FontFamily::Proportional),
                                color: theme.link,
                                line_height: None,
                                ..Default::default()
                            };
                            push(&mut job, chars[i], &plain); // '['
                            for k in i + 1..close {
                                push(&mut job, chars[k], &plain);
                            }
                            push(&mut job, chars[close], &plain); // ']'
                            push(&mut job, chars[close + 1], &plain); // '('
                            for k in close + 2..end {
                                push(&mut job, chars[k], &url_fmt);
                            }
                            push(&mut job, chars[end], &plain); // ')'
                        } else {
                            push(&mut job, '[', &marker);
                            for k in i + 1..close {
                                push(&mut job, chars[k], &link_fmt);
                            }
                            for k in close..=end {
                                push(&mut job, chars[k], &marker);
                            }
                        }
                        i = end + 1;
                        continue;
                    }
                }
            }
        }

        let fmt = fmt_now(code, italic, bold, strike, highlight, underline);
        push(&mut job, c, &fmt);
        i += 1;
    }
    job
}

/// `i` 处若是 `<br>` / `<br/>` / `<br />`，返回它的字符长度。
pub(super) fn break_tag_at(chars: &[char], i: usize) -> Option<usize> {
    if chars.get(i) != Some(&'<') {
        return None;
    }
    let rest: String = chars[i..chars.len().min(i + 8)].iter().collect();
    for tag in ["<br>", "<br/>", "<br />"] {
        if rest.starts_with(tag) {
            return Some(tag.chars().count());
        }
    }
    None
}
