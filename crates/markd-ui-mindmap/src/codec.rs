use super::*;
use crate::prelude::*;

// 原生思维导图的指令行：`@style key=value …`，不再使用 Mermaid 的 `%%` 注释。
// 旧文档里的 `%% markd-*` 仍能读取，写回时统一转换成新格式。
pub const STYLE_PREFIX: &str = "@style";
pub const POS_PREFIX: &str = "@pos";
pub const WATERMARK_PREFIX: &str = "@watermark";
pub const SUMMARY_PREFIX: &str = "@summary";
pub const FRAME_PREFIX: &str = "@frame";
pub const NODE_PREFIX: &str = "@node";
pub const NODE_BOLD_PREFIX: &str = "@nb";
pub const ANNOTATION_PREFIX: &str = "@note";
pub const TAG_PREFIX: &str = "@tag";
pub const RELATION_PREFIX: &str = "@rel";
pub const LEGACY_STYLE_PREFIX: &str = "%% markd-style";
pub const LEGACY_POS_PREFIX: &str = "%% markd-pos";
pub const LEGACY_WATERMARK_PREFIX: &str = "%% markd-watermark";

pub fn hex_color(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(Color32::from_rgb(r, g, b))
}

pub fn color_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// 本地图片路径写进 `@style` 时做最小转义，避免空格截断键值。
pub fn encode_path_token(path: &str) -> String {
    path.replace('%', "%25").replace(' ', "%20")
}

pub fn decode_path_token(token: &str) -> String {
    token.replace("%20", " ").replace("%25", "%")
}

/// 导出 SVG 时把本地背景图内联为 data URI，避免导出后丢图。
pub fn image_data_uri(path: &str) -> Option<(&'static str, String)> {
    let mime = match std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        _ => return None,
    };
    let bytes = std::fs::read(path).ok()?;
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some((mime, b64))
}

/// 画布背景图片纹理：按路径缓存，避免每帧重新解码。
pub fn canvas_bg_texture(ui: &egui::Ui, path: &str) -> Option<egui::TextureHandle> {
    let id = egui::Id::NULL.with(("markd::mindmap::bg-image", path));
    if let Some(tex) = ui.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(tex);
    }
    let img = image::open(path).ok()?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 {
        return None;
    }
    let ci = egui::ColorImage::from_rgba_unmultiplied([w, h], img.as_raw());
    let tex = ui.ctx().load_texture(
        format!("markd-mindmap-bg:{path}"),
        ci,
        egui::TextureOptions::LINEAR,
    );
    ui.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// 读取样式注释；没写或写错就回落到默认值，绝不让一条坏注释毁掉渲染。
pub fn parse_mind_style(code: &str) -> MindStyle {
    let mut style = MindStyle::default();
    for line in code.lines() {
        let line = line.trim();
        if let Some(rest) = line
            .strip_prefix(POS_PREFIX)
            .or_else(|| line.strip_prefix(LEGACY_POS_PREFIX))
        {
            for part in rest.split_whitespace() {
                let Some((key, value)) = part.split_once('=') else {
                    continue;
                };
                let Ok(idx) = key.parse::<usize>() else {
                    continue;
                };
                let mut xy = value.split(',');
                let (Some(x), Some(y)) = (xy.next(), xy.next()) else {
                    continue;
                };
                if let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>()) {
                    style.set_position(idx, Vec2::new(x, y));
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix(NODE_BOLD_PREFIX) {
            let mut parts = rest.trim_start().split_whitespace();
            if let (Some(idx), Some(value)) = (parts.next(), parts.next())
                && let Ok(idx) = idx.parse::<usize>()
            {
                style.set_node_bold(idx, value != "0");
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix(NODE_PREFIX) {
            let mut parts = rest.trim_start().split_whitespace();
            let Some(idx) = parts.next().and_then(|s| s.parse::<usize>().ok()) else {
                continue;
            };
            let mut node = MindNodeStyle {
                fill: Color32::WHITE,
                border: None,
                border_width: 0.0,
                text_color: None,
                dashed: false,
                image: None,
            };
            let mut has_fill = false;
            for part in parts {
                let Some((key, value)) = part.split_once('=') else {
                    continue;
                };
                match key {
                    "fill" => {
                        if let Some(c) = hex_color(value) {
                            node.fill = c;
                            has_fill = true;
                        }
                    }
                    "border" => node.border = hex_color(value),
                    "bw" => {
                        if let Ok(w) = value.parse::<f32>() {
                            node.border_width = w.clamp(0.0, 8.0);
                        }
                    }
                    "color" => node.text_color = hex_color(value),
                    "dashed" => node.dashed = value != "0",
                    // 图片来源：data:image/... 内嵌 或 http(s) 图床 URL。整段无空格。
                    "image"
                        if value.starts_with("data:image/")
                            || value.starts_with("http://")
                            || value.starts_with("https://") =>
                    {
                        node.image = Some(value.to_string());
                    }
                    _ => {}
                }
            }
            if has_fill || node.image.is_some() {
                style.set_node_style(idx, node);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix(ANNOTATION_PREFIX) {
            let mut parts = rest.trim_start().splitn(2, char::is_whitespace);
            if let (Some(idx), Some(text)) = (parts.next(), parts.next())
                && let Ok(idx) = idx.parse::<usize>()
            {
                let text = text.trim();
                if !text.is_empty() {
                    style.set_annotation(idx, text);
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix(TAG_PREFIX) {
            let mut parts = rest.trim_start().splitn(2, char::is_whitespace);
            if let (Some(idx), Some(tags)) = (parts.next(), parts.next())
                && let Ok(idx) = idx.parse::<usize>()
            {
                let list: Vec<String> = tags
                    .split(',')
                    .map(|t| t.trim().to_string())
                    .filter(|t| !t.is_empty())
                    .collect();
                if !list.is_empty() {
                    style.set_tags(idx, list);
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix(RELATION_PREFIX) {
            let mut parts = rest.trim_start().splitn(3, char::is_whitespace);
            if let (Some(from), Some(to)) = (parts.next(), parts.next())
                && let (Ok(from), Ok(to)) = (from.parse::<usize>(), to.parse::<usize>())
            {
                let label = parts.next().unwrap_or("").trim();
                style.set_relation(from, to, label);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix(FRAME_PREFIX) {
            for part in rest.split_whitespace() {
                if let Ok(idx) = part.parse::<usize>()
                    && !style.frames.contains(&idx)
                {
                    style.frames.push(idx);
                }
            }
            style.frames.sort_unstable();
            continue;
        }
        if let Some(rest) = line.strip_prefix(SUMMARY_PREFIX) {
            let mut parts = rest.trim_start().splitn(2, char::is_whitespace);
            if let (Some(idx), Some(text)) = (parts.next(), parts.next())
                && let Ok(idx) = idx.parse::<usize>()
            {
                let text = text.trim();
                if !text.is_empty() {
                    style.set_summary(idx, text);
                }
            }
            continue;
        }
        if let Some(rest) = line
            .strip_prefix(WATERMARK_PREFIX)
            .or_else(|| line.strip_prefix(LEGACY_WATERMARK_PREFIX))
        {
            style.watermark = rest.trim_start().to_string();
            continue;
        }
        let Some(rest) = line
            .strip_prefix(STYLE_PREFIX)
            .or_else(|| line.strip_prefix(LEGACY_STYLE_PREFIX))
        else {
            continue;
        };
        for part in rest.split_whitespace() {
            let Some((key, value)) = part.split_once('=') else {
                continue;
            };
            match key {
                "layout" => style.dir = MindDir::parse(value).unwrap_or(style.dir),
                "skeleton" => style.skeleton = MindSkeleton::parse(value).unwrap_or(style.skeleton),
                "connector" => {
                    style.connector = MindConnector::parse(value).unwrap_or(style.connector)
                }
                "theme" => style.theme = MindThemeKind::parse(value).unwrap_or(style.theme),
                "shape" => style.shape = MindShape::parse(value).unwrap_or(style.shape),
                "bg" => style.bg = hex_color(value).or(style.bg),
                "font" => {
                    if let Ok(size) = value.parse::<u16>()
                        && (10..=32).contains(&size)
                    {
                        style.font_size = size;
                    }
                }
                "family" => {
                    style.font_family = MindFont::parse(value).unwrap_or(style.font_family);
                }
                "fill" => style.fill = hex_color(value).or(style.fill),
                "border" => style.border = hex_color(value).or(style.border),
                "line" => style.line = hex_color(value).or(style.line),
                "bw" => {
                    if let Ok(w) = value.parse::<f32>()
                        && (0.0..=8.0).contains(&w)
                    {
                        style.border_width = w;
                    }
                }
                "lw" => {
                    if let Ok(w) = value.parse::<f32>()
                        && (0.0..=8.0).contains(&w)
                    {
                        style.line_width = w;
                    }
                }
                "taper" => style.line_taper = value != "0",
                "tag-sort" => style.auto_sort_tags = value != "0",
                "rainbow" => style.rainbow = value != "0",
                "palette" => {
                    if let Ok(p) = value.parse::<u8>() {
                        style.rainbow_palette = p % RAINBOW_PALETTES.len() as u8;
                    }
                }
                "endpoint" => style.endpoint = MindEndpoint::parse(value).unwrap_or(style.endpoint),
                "line-style" => {
                    style.line_style = MindLineStyle::parse(value).unwrap_or(style.line_style)
                }
                "numbering" => {
                    style.numbering = MindNumbering::parse(value).unwrap_or(style.numbering)
                }
                "numbering-depth" => {
                    style.numbering_depth =
                        MindNumberingDepth::parse(value).unwrap_or(style.numbering_depth)
                }
                "hide-root" => style.hide_root = value != "0",
                "free-layout" => style.free_layout = value != "0",
                "compact" => style.compact = value != "0",
                "auto-balance" => style.auto_balance_layout = value != "0",
                "align-siblings" => style.align_siblings = value != "0",
                "mono" => style.mono = value != "0",
                "bold" => style.bold = value != "0",
                "italic" => style.italic = value != "0",
                "underline" => style.underline = value != "0",
                "strike" => style.strike = value != "0",
                "weight" => {
                    style.font_weight = MindFontWeight::parse(value).unwrap_or(style.font_weight)
                }
                "align" => style.align = MindTextAlign::parse(value).unwrap_or(style.align),
                "dashed" => {
                    style.dashed = value != "0";
                    style.border_style = if style.dashed {
                        MindBorderStyle::Dashed
                    } else {
                        MindBorderStyle::Solid
                    };
                }
                "border-style" => {
                    if let Some(kind) = MindBorderStyle::parse(value) {
                        style.border_style = kind;
                        style.dashed = kind.is_broken();
                    }
                }
                "bh" => {
                    if let Ok(v) = value.parse::<f32>() {
                        style.branch_gap_h = v.clamp(0.0, 200.0);
                    }
                }
                "bv" => {
                    if let Ok(v) = value.parse::<f32>() {
                        style.branch_gap_v = v.clamp(0.0, 200.0);
                    }
                }
                "ch" => {
                    if let Ok(v) = value.parse::<f32>() {
                        style.child_gap_h = v.clamp(0.0, 200.0);
                    }
                }
                "cv" => {
                    if let Ok(v) = value.parse::<f32>() {
                        style.child_gap_v = v.clamp(0.0, 200.0);
                    }
                }
                "fw" => style.fixed_width = value != "0",
                "w" => {
                    if let Ok(v) = value.parse::<f32>() {
                        style.width_px = v.clamp(40.0, 400.0);
                    }
                }
                "bg-image" => {
                    let path = decode_path_token(value);
                    style.bg_image = (!path.is_empty()).then_some(path);
                }
                "collapse" => {
                    style.collapsed = value
                        .split(',')
                        .filter_map(|s| s.trim().parse::<usize>().ok())
                        .collect();
                    style.collapsed.sort_unstable();
                    style.collapsed.dedup();
                }
                "color" => style.text_color = hex_color(value).or(style.text_color),
                _ => {}
            }
        }
    }
    style
}

/// 把样式写回围栏：替换已有的 markd-style 行，没有就插在 `mindmap` 头行之后。
/// 其它 `%%` 注释和所有节点行原样保留。
pub fn with_mind_style(code: &str, style: &MindStyle) -> String {
    let hex = |c: Option<Color32>| c.map(color_hex).unwrap_or_else(|| "none".to_string());
    let mut line = format!(
        "{} layout={} theme={} shape={} bg={} font={} fill={} border={} bw={} line={} lw={}",
        STYLE_PREFIX,
        style.dir.token(),
        style.theme.token(),
        style.shape.token(),
        hex(style.bg),
        style.font_size,
        hex(style.fill),
        hex(style.border),
        style.border_width,
        hex(style.line),
        style.line_width,
    );
    // 骨架与默认逻辑图不同时才写入，旧文档保持原来的一行。
    if style.skeleton != MindSkeleton::Logic {
        line.push_str(&format!(" skeleton={}", style.skeleton.token()));
    }
    // 连线类型与默认曲线不同时才写入，旧文档保持干净。
    if style.connector != MindConnector::RoundElbow {
        line.push_str(&format!(" connector={}", style.connector.token()));
    }
    if style.line_taper {
        line.push_str(" taper=1");
    }
    // 只在确实有标签时写排序开关，避免给没有标签的旧文档凭空加字段。
    if style.auto_sort_tags && !style.tags.is_empty() {
        line.push_str(" tag-sort=1");
    }
    if style.rainbow {
        line.push_str(&format!(" rainbow=1 palette={}", style.rainbow_palette));
    }
    if style.endpoint != MindEndpoint::None {
        line.push_str(&format!(" endpoint={}", style.endpoint.token()));
    }
    if style.line_style != MindLineStyle::Solid {
        line.push_str(&format!(" line-style={}", style.line_style.token()));
    }
    if style.numbering != MindNumbering::None {
        line.push_str(&format!(" numbering={}", style.numbering.token()));
        if style.numbering_depth != MindNumberingDepth::One {
            line.push_str(&format!(
                " numbering-depth={}",
                style.numbering_depth.token()
            ));
        }
    }
    if style.hide_root {
        line.push_str(" hide-root=1");
    }
    if style.free_layout {
        line.push_str(" free-layout=1");
    }
    if style.compact {
        line.push_str(" compact=1");
    }
    if !style.auto_balance_layout {
        line.push_str(" auto-balance=0");
    }
    if style.align_siblings {
        line.push_str(" align-siblings=1");
    }
    // 非默认字体才写入，旧文档保持干净。
    if style.font_family != MindFont::System {
        line.push_str(&format!(" family={}", style.font_family.token()));
    }
    if style.font_weight != MindFontWeight::Medium {
        line.push_str(&format!(" weight={}", style.font_weight.token()));
    }
    if style.align != MindTextAlign::Left {
        line.push_str(&format!(" align={}", style.align.token()));
    }
    // 新字段只在与默认值不同时追加，旧文档写回后仍是原来的干净一行。
    for (on, key) in [
        (style.mono, "mono"),
        (style.bold, "bold"),
        (style.italic, "italic"),
        (style.underline, "underline"),
        (style.strike, "strike"),
        (style.dashed, "dashed"),
    ] {
        if on {
            line.push(' ');
            line.push_str(key);
            line.push_str("=1");
        }
    }
    // 除实线 / 普通虚线（由 dashed=1 表示）以外的边框类型才写 border-style。
    if !matches!(
        style.border_style,
        MindBorderStyle::Solid | MindBorderStyle::Dashed
    ) {
        line.push_str(&format!(" border-style={}", style.border_style.token()));
    }
    // 间距只在偏离默认值时写入，保持老文档的 @style 行简洁。
    let gaps = [
        ("bh", style.branch_gap_h, 56.0_f32),
        ("bv", style.branch_gap_v, 26.0_f32),
        ("ch", style.child_gap_h, 96.0_f32),
        ("cv", style.child_gap_v, 36.0_f32),
    ];
    for (key, value, default) in gaps {
        if (value - default).abs() > 0.01 {
            line.push_str(&format!(" {key}={value}"));
        }
    }
    if style.fixed_width {
        line.push_str(&format!(" fw=1 w={}", style.width_px));
    }
    if let Some(path) = &style.bg_image {
        line.push_str(&format!(" bg-image={}", encode_path_token(path)));
    }
    if !style.collapsed.is_empty() {
        let list = style
            .collapsed
            .iter()
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(",");
        line.push_str(&format!(" collapse={list}"));
    }
    if let Some(c) = style.text_color {
        line.push_str(&format!(" color={}", color_hex(c)));
    }
    let mut lines: Vec<String> = code
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !t.starts_with(STYLE_PREFIX)
                && !t.starts_with(POS_PREFIX)
                && !t.starts_with(WATERMARK_PREFIX)
                && !t.starts_with(SUMMARY_PREFIX)
                && !t.starts_with(FRAME_PREFIX)
                && !t.starts_with(NODE_PREFIX)
                && !t.starts_with(ANNOTATION_PREFIX)
                && !t.starts_with(RELATION_PREFIX)
                && !t.starts_with(LEGACY_STYLE_PREFIX)
                && !t.starts_with(LEGACY_POS_PREFIX)
                && !t.starts_with(LEGACY_WATERMARK_PREFIX)
        })
        .map(str::to_string)
        .collect();
    // 原生格式不再需要 `mindmap` 头行，指令行直接放在最前面。
    lines.insert(0, line);
    let mut next = 1;
    if !style.positions.is_empty() {
        let pos_line = format!(
            "{} {}",
            POS_PREFIX,
            style
                .positions
                .iter()
                .map(|(i, p)| format!("{i}={:.1},{:.1}", p.x, p.y))
                .collect::<Vec<_>>()
                .join(" ")
        );
        lines.insert(next, pos_line);
        next += 1;
    }
    let watermark = style.watermark.trim();
    if !watermark.is_empty() {
        lines.insert(next, format!("{WATERMARK_PREFIX} {watermark}"));
        next += 1;
    }
    for (line_no, text) in &style.summaries {
        lines.insert(next, format!("{SUMMARY_PREFIX} {line_no} {text}"));
        next += 1;
    }
    if !style.frames.is_empty() {
        lines.insert(
            next,
            format!(
                "{} {}",
                FRAME_PREFIX,
                style
                    .frames
                    .iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
        );
        next += 1;
    }
    for (idx, text) in &style.annotations {
        lines.insert(next, format!("{ANNOTATION_PREFIX} {idx} {text}"));
        next += 1;
    }
    for (idx, tags) in &style.tags {
        lines.insert(next, format!("{TAG_PREFIX} {idx} {}", tags.join(",")));
        next += 1;
    }
    for rel in &style.relations {
        let line = format!("{RELATION_PREFIX} {} {}", rel.from, rel.to);
        let line = if rel.label.is_empty() {
            line
        } else {
            format!("{line} {}", rel.label)
        };
        lines.insert(next, line);
        next += 1;
    }
    for (idx, bold) in &style.node_bold {
        lines.insert(
            next,
            format!("{NODE_BOLD_PREFIX} {idx} {}", if *bold { 1 } else { 0 }),
        );
        next += 1;
    }
    for (idx, node) in &style.node_styles {
        let mut line = format!(
            "{NODE_PREFIX} {idx} fill={} border={} bw={:.1} color={} dashed={}",
            color_hex(node.fill),
            node.border
                .map(color_hex)
                .unwrap_or_else(|| "none".to_string()),
            node.border_width,
            node.text_color
                .map(color_hex)
                .unwrap_or_else(|| "none".to_string()),
            if node.dashed { 1 } else { 0 },
        );
        // 图片来源整段无空格，直接追加；data URI / URL 都不会被 split_whitespace 截断。
        if let Some(image) = &node.image {
            line.push_str(&format!(" image={image}"));
        }
        lines.insert(next, line);
        next += 1;
    }
    lines.join("\n")
}
