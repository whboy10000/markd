//! Mermaid 铁路图（`railroad` / `railroad-ebnf` / `railroad-abnf` / `railroad-peg` / `railroad-ir`，v13 裸关键字）。
//!
//! 支持 v13 多种语法：
//! - IR：`rule = sequence(terminal("let"), nonTerminal("ident")) ;`
//! - EBNF：`rule = "a" | "b" ;`（`?` `*` `+`）
//! - ABNF：`rule = "a" / "b"`（`[ ]` `( )`）
//! - PEG：`rule <- "a" / "b"`

use super::*;

pub enum RailItem {
    Terminal(String),
    NonTerminal(String),
}

fn find_rule_sep(l: &str) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    for pat in ["::=", "<-", "->", "→", "="] {
        if let Some(i) = l.find(pat) {
            let len = pat.len();
            if best.map_or(true, |(b, _)| i < b) {
                best = Some((i, len));
            }
        }
    }
    best
}

fn parse_rhs(rhs: &str, items: &mut Vec<RailItem>) {
    let chars: Vec<char> = rhs.chars().collect();
    let mut i = 0usize;
    let mut pending: Option<bool> = None; // Some(true)=NonTerminal, Some(false)=Terminal
    while i < chars.len() {
        let c = chars[i];
        if c == '"' || c == '\'' {
            let quote = c;
            i += 1;
            let mut text = String::new();
            while i < chars.len() && chars[i] != quote {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                }
                text.push(chars[i]);
                i += 1;
            }
            i += 1;
            let is_non = pending.take().unwrap_or(false);
            if !text.is_empty() {
                if is_non {
                    items.push(RailItem::NonTerminal(text));
                } else {
                    items.push(RailItem::Terminal(text));
                }
            }
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '-')
            {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let followed_paren = j < chars.len() && chars[j] == '(';
            match word.to_lowercase().as_str() {
                "nonterminal" | "non-terminal" => pending = Some(true),
                "terminal" => pending = Some(false),
                "sequence" | "optional" | "choice" | "oneormore" | "zeroormore" | "repeat"
                | "and" | "or" => {}
                _ => {
                    if !followed_paren {
                        items.push(RailItem::NonTerminal(word));
                    }
                }
            }
        } else {
            i += 1;
        }
    }
}

/// 解析铁路图，返回（标题，项列表）。
pub fn parse_railroad(code: &str) -> (String, Vec<RailItem>) {
    let mut title = String::new();
    let mut items = Vec::new();
    let mut first_rule: Option<String> = None;
    let mut in_rule = false;
    for raw in code.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("%%") || l.starts_with("//") {
            continue;
        }
        if l.to_lowercase().starts_with("railroad") {
            continue;
        }
        if let Some(t) = l.strip_prefix("title") {
            title = t.trim().trim_matches('"').to_string();
            continue;
        }
        // 兼容旧写法。
        if let Some(rest) = l.strip_prefix("terminal") {
            if !rest.contains('(') {
                items.push(RailItem::Terminal(
                    rest.trim().trim_matches('"').to_string(),
                ));
                continue;
            }
        } else if let Some(rest) = l.strip_prefix("non-terminal") {
            if !rest.contains('(') {
                items.push(RailItem::NonTerminal(
                    rest.trim().trim_matches('"').to_string(),
                ));
                continue;
            }
        }
        if let Some((pos, len)) = find_rule_sep(l) {
            let name = l[..pos].trim().trim_matches('"').to_string();
            if first_rule.is_none() && !name.is_empty() {
                first_rule = Some(name);
            }
            let mut rhs = l[pos + len..].trim();
            let ends = rhs.ends_with(';');
            if let Some(stripped) = rhs.strip_suffix(';') {
                rhs = stripped.trim();
            }
            parse_rhs(rhs, &mut items);
            in_rule = !ends;
        } else if in_rule {
            let ends = l.ends_with(';');
            let rhs = l.strip_suffix(';').unwrap_or(l).trim();
            parse_rhs(rhs, &mut items);
            if ends {
                in_rule = false;
            }
        }
    }
    if title.is_empty() {
        if let Some(n) = first_rule {
            title = n;
        }
    }
    (title, items)
}

pub fn draw_railroad(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let (title, items) = parse_railroad(code);
    if items.is_empty() {
        return raw_code(ui, code, theme);
    }
    let item_h = 30.0;
    let pad_x = 14.0;
    let gap = 24.0;
    let text_galleys: Vec<_> = items
        .iter()
        .map(|it| {
            let (text, size) = match it {
                RailItem::Terminal(t) => (t, 11.0),
                RailItem::NonTerminal(t) => (t, 11.0),
            };
            ui.fonts_mut(|f| {
                f.layout(
                    text.clone(),
                    FontId::monospace(size),
                    theme.text,
                    f32::INFINITY,
                )
            })
        })
        .collect();
    let widths: Vec<f32> = text_galleys
        .iter()
        .map(|g| (g.size().x + pad_x * 2.0).max(52.0))
        .collect();
    let content_w: f32 = widths.iter().sum::<f32>() + gap * (items.len() - 1) as f32;
    let avail = ui.available_width().max(320.0);
    let title_h = if title.is_empty() { 0.0 } else { 24.0 };
    let h = title_h + item_h + 40.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, h), Sense::click());
    let p = ui.painter();
    if !title.is_empty() {
        p.text(
            Pos2::new(rect.center().x, rect.top() + 2.0),
            Align2::CENTER_TOP,
            &title,
            FontId::proportional(13.0),
            theme.heading,
        );
    }
    let cy = rect.top() + title_h + 10.0 + item_h / 2.0;
    let start_x = rect.center().x - content_w / 2.0;
    // 起始小圆点。
    p.circle_filled(Pos2::new(start_x - 12.0, cy), 3.5, theme.accent);
    let mut x = start_x;
    for (i, item) in items.iter().enumerate() {
        let w = widths[i];
        p.line_segment(
            [Pos2::new(x - gap, cy), Pos2::new(x, cy)],
            Stroke::new(1.2, theme.dim),
        );
        let r = Rect::from_min_size(Pos2::new(x, cy - item_h / 2.0), Vec2::new(w, item_h));
        let (radius, fill) = match item {
            RailItem::Terminal(_) => (item_h / 2.0, palette_color(theme, 1)),
            RailItem::NonTerminal(_) => (4.0, palette_color(theme, 0)),
        };
        p.rect_filled(r, radius, fill);
        p.rect_stroke(
            r,
            radius,
            Stroke::new(1.0, theme.border),
            egui::StrokeKind::Inside,
        );
        let g = &text_galleys[i];
        p.galley(
            Pos2::new(
                r.center().x - g.size().x / 2.0,
                r.center().y - g.size().y / 2.0,
            ),
            g.clone(),
            theme.text,
        );
        x += w;
    }
    // 收尾线与箭头。
    let end_x = x + 12.0;
    p.line_segment(
        [Pos2::new(x, cy), Pos2::new(end_x, cy)],
        Stroke::new(1.2, theme.dim),
    );
    paint_arrow_head(
        p,
        Pos2::new(end_x + 8.0, cy),
        (1.0, 0.0),
        theme.dim,
        ArrowHead::Triangle,
    );
    p.line_segment(
        [Pos2::new(end_x, cy), Pos2::new(end_x + 8.0, cy)],
        Stroke::new(1.2, theme.dim),
    );
    resp
}
