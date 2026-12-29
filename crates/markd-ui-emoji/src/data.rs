//! 表情数据加载、搜索与分组视图构建。
//!
//! 数据来自仓库里的 `assets/emoji-icons/emoji-data.json`（1898 个 Unicode 表情、
//! 9 个分组 + 常用推荐），编译期嵌入，不依赖运行目录。

use crate::{GRID_COLS, SEARCH_CAP};
use std::collections::HashMap;
use std::sync::OnceLock;

// ============================ 表情数据 ============================

#[derive(Clone, serde::Deserialize)]
pub(crate) struct RawItem {
    pub(crate) emoji: String,
    pub(crate) label: String,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    pub(crate) shortcode: Option<String>,
    #[serde(default)]
    tones: Vec<String>,
}

#[derive(serde::Deserialize)]
pub(crate) struct RawGroup {
    id: String,
    name: String,
    icon: String,
    items: Vec<RawItem>,
}

#[derive(serde::Deserialize)]
pub(crate) struct RawMeta {
    total: usize,
}

#[derive(serde::Deserialize)]
pub(crate) struct RawData {
    meta: RawMeta,
    #[serde(rename = "hotIndexes")]
    hot_indexes: Vec<usize>,
    groups: Vec<RawGroup>,
}

pub(crate) struct EmojiGroup {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) icon: String,
    pub(crate) items: Vec<usize>,
}

pub(crate) struct EmojiData {
    pub(crate) total: usize,
    pub(crate) groups: Vec<EmojiGroup>,
    pub(crate) items: Vec<RawItem>,
    pub(crate) hot: Vec<usize>,
    by_norm: HashMap<String, usize>,
}

pub(crate) fn norm_emoji(s: &str) -> String {
    s.replace('\u{FE0F}', "")
}

impl EmojiData {
    fn load() -> Self {
        // 编译期嵌入：不依赖运行目录，桌面/测试都能直接用。
        let raw: RawData =
            serde_json::from_str(include_str!("../../../assets/emoji-icons/emoji-data.json"))
                .expect("emoji-data.json 应能解析");
        let mut items: Vec<RawItem> = Vec::new();
        let mut groups: Vec<EmojiGroup> = Vec::new();
        let mut by_norm = HashMap::new();
        for g in raw.groups {
            let mut idxs = Vec::new();
            for it in g.items {
                let idx = items.len();
                by_norm.entry(norm_emoji(&it.emoji)).or_insert(idx);
                items.push(it);
                idxs.push(idx);
            }
            groups.push(EmojiGroup {
                id: g.id,
                name: g.name,
                icon: g.icon,
                items: idxs,
            });
        }
        let hot = raw
            .hot_indexes
            .into_iter()
            .filter(|&i| i < items.len())
            .collect();
        Self {
            total: raw.meta.total.max(items.len()),
            groups,
            items,
            hot,
            by_norm,
        }
    }

    pub(crate) fn glyph(&self, idx: usize, tone: u8) -> String {
        let Some(it) = self.items.get(idx) else {
            return String::new();
        };
        if tone > 0
            && let Some(t) = it.tones.get((tone - 1) as usize)
            && !t.is_empty()
        {
            return t.clone();
        }
        it.emoji.clone()
    }

    fn index_of(&self, emoji: &str) -> Option<usize> {
        self.by_norm.get(&norm_emoji(emoji)).copied()
    }
}

pub(crate) fn data() -> &'static EmojiData {
    static DATA: OnceLock<EmojiData> = OnceLock::new();
    DATA.get_or_init(EmojiData::load)
}

/// 搜索置顶词表（与参考页 `EMOJI_SEARCH_PIN` 一致）。
const SEARCH_PIN: &[(&str, &str)] = &[
    ("火", "🔥"),
    ("火焰", "🔥"),
    ("cat", "🐱"),
    ("猫", "🐱"),
    ("猫咪", "🐱"),
    ("猫脸", "🐱"),
    ("狗", "🐶"),
    ("狗狗", "🐶"),
    ("开心", "😀"),
    ("快乐", "😀"),
    ("笑", "😄"),
    ("微笑", "😊"),
    ("哭", "😭"),
    ("难过", "😢"),
    ("生气", "😡"),
    ("爱心", "❤️"),
    ("心", "❤️"),
    ("喜欢", "😍"),
    ("点赞", "👍"),
    ("赞", "👍"),
    ("谢谢", "🙏"),
    ("感谢", "🙏"),
    ("庆祝", "🎉"),
    ("恭喜", "🎉"),
    ("咖啡", "☕"),
    ("音乐", "🎵"),
    ("书", "📚"),
    ("读书", "📚"),
    ("电脑", "💻"),
    ("工作", "💻"),
    ("飞机", "✈️"),
    ("火箭", "🚀"),
    ("太阳", "☀️"),
    ("月亮", "🌙"),
    ("下雨", "🌧️"),
    ("花", "🌸"),
    ("玫瑰", "🌹"),
    ("蛋糕", "🎂"),
    ("生日", "🎂"),
    ("礼物", "🎁"),
    ("啤酒", "🍺"),
    ("干杯", "🍻"),
    ("运动", "⚽"),
    ("足球", "⚽"),
    ("篮球", "🏀"),
    ("手机", "📱"),
    ("邮件", "📧"),
    ("时间", "⏰"),
    ("钱", "💰"),
    ("房子", "🏠"),
    ("家", "🏠"),
    ("对勾", "✅"),
    ("完成", "✅"),
    ("成功", "🎉"),
    ("错误", "❌"),
    ("警告", "⚠️"),
];

pub(crate) const TONE_GLYPHS: [&str; 6] = ["✋", "✋🏻", "✋🏼", "✋🏽", "✋🏾", "✋🏿"];
pub(crate) const TONE_NAMES: [&str; 6] = [
    "默认肤色",
    "浅肤色",
    "中浅肤色",
    "中肤色",
    "中深肤色",
    "深肤色",
];

// ============================ 视图构建 ============================

pub(crate) enum EpRow {
    /// 分组标题（最近使用 / 常用推荐）
    Section(&'static str),
    /// 一行最多 8 个表情（全局平铺下标）
    Chunk(Vec<usize>),
}

pub(crate) struct EpView {
    pub(crate) rows: Vec<EpRow>,
    pub(crate) count_text: String,
    pub(crate) first: Option<usize>,
    pub(crate) empty_query: Option<String>,
}

fn chunk_rows(rows: &mut Vec<EpRow>, idxs: &[usize]) {
    for c in idxs.chunks(GRID_COLS) {
        rows.push(EpRow::Chunk(c.to_vec()));
    }
}

fn fmt_thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub(crate) fn search_emoji(d: &EmojiData, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let tokens: Vec<&str> = q
        .trim_matches(':')
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    let joined = tokens.join(" ");
    let pinned = SEARCH_PIN
        .iter()
        .find(|(k, _)| *k == joined)
        .and_then(|(_, v)| d.index_of(v));
    let mut scored: Vec<(i32, usize)> = Vec::new();
    for (i, it) in d.items.iter().enumerate() {
        let label = it.label.to_lowercase();
        let mut hay = label.clone();
        hay.push(' ');
        hay.push_str(&it.keywords.join(" ").to_lowercase());
        if !tokens.iter().all(|t| hay.contains(t)) {
            continue;
        }
        let short = it.shortcode.as_deref().unwrap_or("").to_lowercase();
        let mut sc = 10;
        if label == joined {
            sc = 100;
        } else if tokens.len() == 1 && format!(" {hay} ").contains(&format!(" {joined} ")) {
            sc = 80;
        } else if label.starts_with(&joined) {
            sc = 70;
        } else if short == joined {
            sc = 60;
        } else if tokens.len() == 1 && short.contains(&joined) {
            sc = 45;
        } else if label.contains(&joined) {
            sc = 35;
        }
        if pinned == Some(i) {
            sc += 200;
        }
        scored.push((sc, i));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, i)| i).collect()
}

pub(crate) fn build_view(d: &EmojiData, tab: &str, query: &str, recent: &[String]) -> EpView {
    let q = query.trim();
    if !q.is_empty() {
        let all = search_emoji(d, q);
        let mut seen = std::collections::HashSet::new();
        let shown: Vec<usize> = all
            .iter()
            .copied()
            .filter(|i| seen.insert(*i))
            .take(SEARCH_CAP)
            .collect();
        if shown.is_empty() {
            return EpView {
                rows: Vec::new(),
                count_text: "0 个匹配表情".to_string(),
                first: None,
                empty_query: Some(q.to_string()),
            };
        }
        let mut rows = Vec::new();
        chunk_rows(&mut rows, &shown);
        let count_text = if all.len() > SEARCH_CAP {
            format!(
                "找到 {} 个 · 显示前 {} 个",
                fmt_thousands(all.len()),
                SEARCH_CAP
            )
        } else {
            format!("找到 {} 个匹配表情", fmt_thousands(all.len()))
        };
        return EpView {
            rows,
            count_text,
            first: shown.first().copied(),
            empty_query: None,
        };
    }

    let mut rows = Vec::new();
    let mut recent_idxs: Vec<usize> = Vec::new();
    for e in recent {
        if let Some(idx) = d.index_of(e)
            && !recent_idxs.contains(&idx)
        {
            recent_idxs.push(idx);
        }
    }
    let count_text;
    let first;
    if tab == "hot" {
        let hot_rest: Vec<usize> = d
            .hot
            .iter()
            .copied()
            .filter(|i| !recent_idxs.contains(i))
            .collect();
        if !recent_idxs.is_empty() {
            rows.push(EpRow::Section("最近使用"));
            chunk_rows(&mut rows, &recent_idxs);
            rows.push(EpRow::Section("常用推荐"));
            chunk_rows(&mut rows, &hot_rest);
            count_text = format!(
                "最近 {} 个 · 常用推荐 {} 个",
                recent_idxs.len(),
                hot_rest.len()
            );
            first = recent_idxs
                .first()
                .copied()
                .or_else(|| hot_rest.first().copied());
        } else {
            chunk_rows(&mut rows, &hot_rest);
            count_text = format!("{} 个 Emoji · 点击插入到光标处", fmt_thousands(d.total));
            first = hot_rest.first().copied();
        }
    } else {
        let g = d
            .groups
            .iter()
            .find(|g| g.id == tab)
            .unwrap_or(&d.groups[0]);
        let idxs = g.items.clone();
        chunk_rows(&mut rows, &idxs);
        count_text = format!("{} · {} 个表情", g.name, idxs.len());
        first = idxs.first().copied();
    }
    EpView {
        rows,
        count_text,
        first,
        empty_query: None,
    }
}
