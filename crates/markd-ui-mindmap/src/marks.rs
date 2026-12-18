//! 节点标记（图标）的自绘几何。
//!
//! 标记前缀写在大纲文字里（如 `📌 主题`），但 emoji 在普惠体/苹方/思源黑体里
//! 都没有字形，直接当文字画会变成黑块。这里把标记识别成自绘图形，
//! 画布与 SVG 共用同一份描述，文字部分再交给字体渲染。

use crate::prelude::*;

/// 一个标记的绘制方式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkGlyph {
    /// 彩色圆底 + 白色文字（①、✓、★、Jan、emoji 等）。
    Badge { text: String, rgb: [u8; 3] },
    /// 进度饼图：1~8 格，8 为满格白勾。
    Progress { eighths: u8, rgb: [u8; 3] },
    /// 彩色圆底 + 白色旗帜。
    Flag { rgb: [u8; 3] },
    /// 直接以文字绘制（仅用于普通字体确定有字形的符号）。
    Plain { text: String },
    /// Remix Icon 矢量图标：token + 彩色，path 从 ri_icons 查表。
    Ri { token: String, rgb: [u8; 3] },
}

const MC: [[u8; 3]; 8] = [
    [226, 64, 64],
    [240, 140, 50],
    [240, 200, 60],
    [70, 170, 100],
    [60, 120, 210],
    [140, 90, 200],
    [220, 90, 160],
    [120, 120, 130],
];

const PROGRESS_COLORS: [[u8; 3]; 8] = [
    [243, 55, 79],
    [252, 73, 9],
    [252, 121, 9],
    [254, 173, 10],
    [108, 198, 0],
    [45, 196, 1],
    [19, 176, 44],
    [20, 176, 55],
];

/// 解析 6 位 hex 颜色（帧面板里 `ri:flag:f33c53` 这种颜色后缀）。
pub fn parse_ri_hex_rgb(s: &str) -> Option<[u8; 3]> {
    if s.len() != 6 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// 把标记面板里的符号映射为自绘图形；非标记符号返回 None。
pub fn mark_from_symbol(symbol: &str) -> Option<MarkGlyph> {
    // Remix Icon 矢量图标：大纲里写 `ri:pushpin`，带颜色时写 `ri:flag:f33c53`。
    if let Some(token) = symbol.strip_prefix("ri:") {
        let (name, rgb_override) = match token.split_once(':') {
            Some((name, hex)) => (name, parse_ri_hex_rgb(hex)),
            None => (token, None),
        };
        if let Some(icon) = crate::ri_icon(name) {
            return Some(MarkGlyph::Ri {
                token: icon.token.to_string(),
                rgb: rgb_override.unwrap_or(icon.rgb),
            });
        }
    }
    // 进度：⅛..⅞ 与 ✓（满格）。
    for (i, s) in ["⅛", "¼", "⅜", "½", "⅝", "¾", "⅞"].iter().enumerate() {
        if symbol == *s {
            return Some(MarkGlyph::Progress {
                eighths: (i + 1) as u8,
                rgb: PROGRESS_COLORS[i],
            });
        }
    }
    if symbol == "✓" {
        return Some(MarkGlyph::Progress {
            eighths: 8,
            rgb: PROGRESS_COLORS[7],
        });
    }
    if symbol == "⚑" {
        return Some(MarkGlyph::Flag { rgb: MC[0] });
    }
    // 优先级 ①..⑯：按序号循环取色。
    let chars: Vec<char> = symbol.chars().collect();
    if chars.len() == 1 {
        let c = chars[0];
        let code = c as u32;
        if (0x2460..=0x246F).contains(&code) {
            let idx = (code - 0x2460) as usize;
            return Some(MarkGlyph::Badge {
                text: symbol.to_string(),
                rgb: MC[idx % MC.len()],
            });
        }
    }
    // 其余 badge / plain 标记：用统一的 (~22px) 彩圆白字绘制，
    // 这样 emoji 完全不经过字体，也不会出现黑块。
    const BADGES: &[(&str, [u8; 3])] = &[
        ("○", MC[4]),
        ("◔", MC[4]),
        ("◑", MC[4]),
        ("◕", MC[4]),
        ("●", MC[4]),
        ("✔", MC[3]),
        ("★", MC[0]),
        ("✖", MC[0]),
        ("📌", [0xF3, 0x3C, 0x53]),
        ("📋", [0x85, 0x3A, 0xFE]),
        ("🕓", [0x1B, 0x78, 0xF1]),
        ("⚠", MC[0]),
        ("ℹ", [0x6D, 0xC6, 0x02]),
        ("❓", [0x6A, 0x4C, 0xD1]),
        ("💡", [0xFD, 0x6F, 0x2D]),
        ("👥", [0x1B, 0x79, 0xF1]),
        ("🔒", [0x6A, 0x4D, 0xD1]),
        ("🔓", [0x28, 0xB6, 0x48]),
        ("✉", [0x85, 0x39, 0xFE]),
        ("📎", [0x1C, 0x79, 0xF1]),
        ("⚙", [0xFD, 0x70, 0x2E]),
        ("👤", [0x4A, 0x76, 0xE1]),
        ("📱", [0x10, 0x41, 0xE5]),
        ("📲", [0xD1, 0x32, 0xAF]),
        ("👍", [0x26, 0xB6, 0x47]),
        ("👎", [0x1B, 0x78, 0xF1]),
        ("🔑", [0x6A, 0x4C, 0xD1]),
        ("❤", MC[0]),
        ("🛡", [0x10, 0x41, 0xE5]),
        ("💼", [0xFD, 0x6F, 0x2D]),
        ("✏", [0x4A, 0x76, 0xE1]),
        ("📠", [0x69, 0x4C, 0xD1]),
        ("📉", [0x26, 0xB6, 0x47]),
        ("📈", MC[0]),
        ("↑", MC[1]),
        ("→", MC[1]),
        ("↓", MC[1]),
        ("←", MC[1]),
        ("↗", MC[1]),
        ("↘", MC[1]),
        ("↙", MC[1]),
        ("↖", MC[1]),
        ("✅", MC[3]),
        ("❌", MC[0]),
        ("📅", [0x1B, 0x78, 0xF1]),
        ("🕐", [0x1B, 0x78, 0xF1]),
        ("⚠️", MC[0]),
        ("ℹ️", [0x6D, 0xC6, 0x02]),
        ("⁉️", [0x6A, 0x4C, 0xD1]),
        ("🔔", [0xFD, 0x6F, 0x2D]),
        ("🧭", [0x1B, 0x78, 0xF1]),
        ("🏠", [0xFD, 0x6F, 0x2D]),
        ("✉️", [0x85, 0x39, 0xFE]),
        ("🔗", [0x85, 0x39, 0xFE]),
        ("⚙️", [0xFD, 0x70, 0x2E]),
        ("📄", [0x1C, 0x79, 0xF1]),
    ];
    for &(s, rgb) in BADGES {
        if symbol == s {
            return Some(MarkGlyph::Badge {
                text: symbol.to_string(),
                rgb,
            });
        }
    }
    // 月份 / 星期：蓝 / 灰徽章。
    const MONTHS: &[&str] = &[
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    if MONTHS.contains(&symbol) {
        return Some(MarkGlyph::Badge {
            text: symbol.to_string(),
            rgb: MC[4],
        });
    }
    const DAYS: &[&str] = &["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    if DAYS.contains(&symbol) {
        return Some(MarkGlyph::Badge {
            text: symbol.to_string(),
            rgb: MC[7],
        });
    }
    None
}

/// 从节点文字开头剥离一个标记，返回 (标记, 标记字节长度, 剩余文字)。
/// 要求标记后紧跟空白，避免把普通文字里的符号误判成标记。
pub fn split_leading_mark(label: &str) -> (Option<MarkGlyph>, usize, &str) {
    let trimmed = label.trim_start();
    let lead = label.len() - trimmed.len();
    let Some((head, tail)) = trimmed.split_once(char::is_whitespace) else {
        return (None, 0, label);
    };
    // 标记本体允许带 variation selector（如 ⚠️ / ❤️），直接整体查表。
    if let Some(glyph) = mark_from_symbol(head) {
        let consumed = lead + head.len() + (trimmed.len() - head.len() - tail.len());
        return (Some(glyph), consumed, tail.trim_start());
    }
    // ri: 前缀的标记即使 token 拼错 / 图标表缺项，也绝不能当普通文字显示
    // （否则节点里会露出 `ri:xxx` 这样的源码）。用通用信息图标兜底。
    if head.starts_with("ri:") {
        let consumed = lead + head.len() + (trimmed.len() - head.len() - tail.len());
        return (
            Some(MarkGlyph::Ri {
                token: "info".to_string(),
                rgb: MC[7],
            }),
            consumed,
            tail.trim_start(),
        );
    }
    // 兜底：不在白名单里但含 emoji 的标记（旧文档手写的、或未来面板新增的符号）
    // 也识别成徽章，避免当普通文字渲染成乱码方块。
    if !symbol_has_glyph(head) {
        let consumed = lead + head.len() + (trimmed.len() - head.len() - tail.len());
        return (
            Some(MarkGlyph::Badge {
                text: head.to_string(),
                rgb: MC[7],
            }),
            consumed,
            tail.trim_start(),
        );
    }
    (None, 0, label)
}

/// 标记图形占用的直径（逻辑像素，绘制时再乘 zoom）。
pub const MARK_SIZE: f32 = 20.0;

/// 标记的绘制图元，画布与 SVG 共用。
#[derive(Clone, Debug)]
pub enum MarkShape {
    /// 实心圆（徽章底 / 进度饼底）。
    Disc(Pos2, f32, Color32),
    /// 圆环描边。
    Ring(Pos2, f32, Color32, f32),
    /// 扇形（进度饼的一片）：中心 + 多边形点。
    Sector(Vec<Pos2>, Color32),
    /// 文字（白字徽章 / 旗帜杆面用小字替代）。
    Text(Pos2, String, f32, Color32),
    /// 折线（旗帜杆、对勾）。
    Line(Vec<Pos2>, Color32, f32),
    /// Remix Icon 矢量图标：每个子路径的点集 + 颜色。
    RiPoly(Vec<Vec<Pos2>>, Color32),
}

/// 生成某个标记在 `center` 处的全部图元（尺寸已乘 zoom）。
pub fn mark_shapes(glyph: &MarkGlyph, center: Pos2, zoom: f32) -> Vec<MarkShape> {
    let mut out = Vec::new();
    let r = MARK_SIZE * 0.5 * zoom;
    let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
    match glyph {
        MarkGlyph::Ri { token, rgb: c } => {
            let color = rgb(*c);
            if let Some(icon) = crate::ri_icon(token) {
                let polys = crate::parse_ri_path(icon.path);
                let scaled = crate::scale_ri(&polys, center, MARK_SIZE * 1.15 * zoom);
                out.push(MarkShape::RiPoly(scaled, color));
            }
        }
        MarkGlyph::Badge { text, rgb: c } => {
            out.push(MarkShape::Disc(center, r, rgb(*c)));
            // emoji 徽章上不再画 emoji 本体（字体缺字形），改画一个通用的白色小圆点，
            // 让标记在节点里始终可见；普通字符照常显示。
            // emoji（U+1F300 以上）在正文字体里没有字形，只画彩点；
            // BMP 内的符号（① ✓ ★ 等）字体有字形，照常画白字。
            let has_emoji = text.chars().any(|ch| {
                let u = ch as u32;
                u >= 0x1F000
                    || u == 0xFE0F // emoji 本体或变体选择符
                    || (0x2600..=0x27BF).contains(&u) // ✅ ❌ ⚠ 等符号型 emoji，正文字体无字形
            });
            if !has_emoji && !text.is_empty() {
                let size = if text.chars().count() > 1 { 9.0 } else { 12.0 } * zoom;
                out.push(MarkShape::Text(center, text.clone(), size, Color32::WHITE));
            }
        }
        MarkGlyph::Progress { eighths, rgb: c } => {
            let color = rgb(*c);
            if *eighths >= 8 {
                out.push(MarkShape::Disc(center, r, color));
                let s = 2.2 * zoom;
                out.push(MarkShape::Line(
                    vec![
                        center + egui::vec2(-4.6 * zoom, 0.4 * zoom),
                        center + egui::vec2(-1.2 * zoom, 3.8 * zoom),
                        center + egui::vec2(4.8 * zoom, -3.4 * zoom),
                    ],
                    Color32::WHITE,
                    s,
                ));
            } else {
                let frac = *eighths as f32 / 8.0;
                let rr = r * 0.92;
                let steps = ((frac * 32.0).ceil() as usize).max(2);
                let start = -std::f32::consts::FRAC_PI_2;
                let mut pts = vec![center];
                for i in 0..=steps {
                    let a = start + frac * std::f32::consts::TAU * i as f32 / steps as f32;
                    pts.push(center + egui::vec2(a.cos() * rr, a.sin() * rr));
                }
                out.push(MarkShape::Sector(pts, color));
                out.push(MarkShape::Ring(center, r, color, 1.8 * zoom));
            }
        }
        MarkGlyph::Flag { rgb: c } => {
            let color = rgb(*c);
            out.push(MarkShape::Disc(center, r, color));
            let white = Color32::WHITE;
            out.push(MarkShape::Line(
                vec![
                    center + egui::vec2(-4.0 * zoom, -7.5 * zoom),
                    center + egui::vec2(-4.0 * zoom, 7.0 * zoom),
                ],
                white,
                1.7 * zoom,
            ));
            out.push(MarkShape::Sector(
                vec![
                    center + egui::vec2(-3.0 * zoom, -6.6 * zoom),
                    center + egui::vec2(7.2 * zoom, -7.4 * zoom),
                    center + egui::vec2(7.2 * zoom, 1.0 * zoom),
                    center + egui::vec2(-3.0 * zoom, 1.0 * zoom),
                ],
                white,
            ));
        }
        MarkGlyph::Plain { text } => {
            let size = 12.0 * zoom;
            out.push(MarkShape::Text(center, text.clone(), size, Color32::WHITE));
        }
    }
    out
}

/// 某个符号在正文字体里是否有可靠字形。
/// emoji 本体、变体选择符、符号型 emoji（✅❌⚠ 等）在普惠体/苹方/思源黑体里
/// 都没有字形，直接当文字画会乱码；① ✓ ★ 等 BMP 普通符号则没问题。
pub fn symbol_has_glyph(text: &str) -> bool {
    !text.chars().any(|ch| {
        let u = ch as u32;
        u >= 0x1F000 || u == 0xFE0F || (0x2600..=0x27BF).contains(&u)
    })
}
