//! 字体表：直接复用编辑器 `markd-core-font::definitions()` 扫到的真实字体字节，
//! 让导出与编辑区使用完全相同的正文/标题/代码字体链；PDF 嵌入交给 printpdf
//! 的子集化与 ToUnicode，不手写子集与 cmap。

use std::collections::HashMap;
use std::sync::Arc;

use parley::fontique::{Blob, CollectionOptions};
use parley::{FontContext, StyleProperty};

use crate::style::FamilyRole;
use crate::tree::FontKey;

#[derive(Clone)]
pub struct FontEntry {
    pub bytes: Arc<Vec<u8>>,
    pub index: u32,
    pub egui_key: String,
    pub family: String,
}

pub struct FontTable {
    pub entries: Vec<FontEntry>,
    /// egui 家族名（proportional / monospace / markd-bold / markd-h1-...）→ parley CSS 字体链。
    pub family_sources: HashMap<String, String>,
    pub warnings: Vec<String>,
}

impl FontTable {
    pub fn entry(&self, key: FontKey) -> Option<&FontEntry> {
        self.entries.get(key)
    }

    /// 找一个能承载该字体族的字体 key（渲染代码片段/表格等不走 shaping 的 TextRun 用）。
    pub fn key_for_role(&self, role: &FamilyRole) -> FontKey {
        let src = self.source_for(role);
        let first = src
            .split(',')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('\'')
            .to_string();
        if let Some(pos) = self.entries.iter().position(|e| e.family == first) {
            return pos;
        }
        if let Some(pos) = self
            .entries
            .iter()
            .position(|e| e.egui_key == "puhuiti_regular" || e.egui_key.contains("puhuiti"))
        {
            return pos;
        }
        0
    }

    pub fn source_for(&self, role: &FamilyRole) -> String {
        let key = role.key();
        if let Some(s) = self.family_sources.get(&key.to_ascii_lowercase()) {
            return s.clone();
        }
        if let Some(s) = self.family_sources.get(&key) {
            return s.clone();
        }
        self.family_sources
            .get(&"proportional".to_string())
            .cloned()
            .unwrap_or_else(|| "sans-serif".to_string())
    }
}

/// 构建字体表，同时把同一批字体注册进一个新的 parley `FontContext`。
///
/// 只注册编辑器字体定义里实际存在的字体：普惠体优先，缺字由后续中文字体兜底，
/// 避免依赖某个固定路径（不同系统/发行版路径不同）。
pub fn build_font_table() -> (FontTable, FontContext) {
    let defs = markd_core_font::fonts::definitions();
    let mut fcx = FontContext {
        collection: parley::fontique::Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        }),
        ..Default::default()
    };

    let mut entries: Vec<FontEntry> = Vec::new();
    let mut key_to_idx: HashMap<String, usize> = HashMap::new();
    let mut key_to_family: HashMap<String, String> = HashMap::new();
    let mut warnings = Vec::new();

    // egui FontDefinitions 的 font_data 是 HashMap，顺序不稳定；按字体族引用顺序排序
    // 之外，这里只保证同一字体字节只注册一次，族链顺序由 family_sources 决定。
    let mut keys: Vec<String> = defs.font_data.keys().cloned().collect();
    keys.sort();

    for key in keys {
        let Some(fd) = defs.font_data.get(&key) else {
            continue;
        };
        let bytes: Vec<u8> = fd.font.as_ref().as_ref().to_vec();
        if bytes.is_empty() {
            continue;
        }
        let index = fd.index;
        // 同一个字体字节（例如多个具名字族共享同一份）只注册一次，复用 family 名。
        if entries.iter().any(|e| {
            e.bytes.as_ptr() == bytes.as_ptr()
                || (e.bytes.len() == bytes.len()
                    && e.bytes.as_slice() == bytes.as_slice()
                    && e.index == index)
        }) {
            // 字节相同：按内容找已注册项
            if let Some(pos) = entries
                .iter()
                .position(|e| e.index == index && e.bytes.as_slice() == bytes.as_slice())
            {
                key_to_idx.insert(key.clone(), pos);
                key_to_family.insert(key.clone(), entries[pos].family.clone());
                continue;
            }
        }
        let before: Vec<String> = fcx
            .collection
            .family_names()
            .map(|s| s.to_string())
            .collect();
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            fcx.collection
                .register_fonts(Blob::from(bytes.clone()), None)
        }));
        let families = match res {
            Ok(v) => v,
            Err(_) => {
                warnings.push(format!("字体 {key} 解析失败，已跳过"));
                continue;
            }
        };
        let after: Vec<String> = fcx
            .collection
            .family_names()
            .map(|s| s.to_string())
            .collect();
        let mut new_names: Vec<String> =
            after.into_iter().filter(|n| !before.contains(n)).collect();
        let family = families
            .first()
            .and_then(|(id, _)| fcx.collection.family_name(*id).map(|s| s.to_string()))
            .or_else(|| new_names.pop())
            .unwrap_or_else(|| key.clone());
        let idx = entries.len();
        entries.push(FontEntry {
            bytes: Arc::new(bytes),
            index,
            egui_key: key.clone(),
            family: family.clone(),
        });
        key_to_idx.insert(key.clone(), idx);
        key_to_family.insert(key, family);
    }

    // 每个 egui 字体族的实际族名链（按 egui 的优先顺序，保持原样）。
    let mut family_sources: HashMap<String, String> = HashMap::new();
    for (fam, list) in &defs.families {
        let name = match fam {
            egui::FontFamily::Proportional => "proportional".to_string(),
            egui::FontFamily::Monospace => "monospace".to_string(),
            egui::FontFamily::Name(n) => n.to_string(),
        };
        let mut names: Vec<String> = Vec::new();
        for key in list {
            if let Some(f) = key_to_family.get(key) {
                let quoted = quote_family(f);
                if !names.contains(&quoted) {
                    names.push(quoted);
                }
            }
        }
        if !names.is_empty() {
            family_sources.insert(name.to_ascii_lowercase(), names.join(", "));
            family_sources.insert(name, names.join(", "));
        }
    }

    // 代码字体族：如果用户在设置里选了非默认字体，并存在具名字族就优先使用；
    // 没有具名字族时回退到 monospace（仍与编辑器代码链一致）。
    for (name, keys) in [
        (
            "markd-code-bold",
            vec![
                "markd_jetbrains_mono_bold",
                "markd_puhuiti_bold",
                "markd_jetbrains_mono",
                "markd_pingfang",
                "markd_noto_sans_sc",
                "markd_yahei",
            ],
        ),
        (
            "markd-bold",
            vec![
                "markd_puhuiti_bold",
                "markd_jetbrains_mono_bold",
                "markd_pingfang",
                "markd_noto_sans_sc",
                "markd_yahei",
            ],
        ),
    ] {
        let names: Vec<String> = keys
            .iter()
            .filter_map(|k| key_to_family.get(*k))
            .map(|f| quote_family(f))
            .fold(Vec::new(), |mut acc, s| {
                if !acc.contains(&s) {
                    acc.push(s);
                }
                acc
            });
        if !names.is_empty() {
            family_sources
                .entry(name.to_string())
                .or_insert_with(|| names.join(", "));
            family_sources
                .entry(name.to_ascii_lowercase())
                .or_insert_with(|| names.join(", "));
        }
    }

    // 基础兜底：system_fonts=false 意味着没注册就没字体，所以至少保证
    // proportional 有内容；否则 parley 会 panic/空字形。
    if !family_sources.contains_key("proportional") {
        if let Some(e) = entries.first() {
            let q = quote_family(&e.family);
            family_sources.insert("proportional".into(), q.clone());
            family_sources.insert("monospace".into(), q);
        }
    }
    if !family_sources.contains_key("monospace") {
        if let Some(s) = family_sources.get("proportional").cloned() {
            family_sources.insert("monospace".into(), s);
        }
    }

    let table = FontTable {
        entries,
        family_sources,
        warnings,
    };
    (table, fcx)
}

fn quote_family(name: &str) -> String {
    if name.contains(' ') || name.contains(',') {
        format!("'{}'", name.replace('\'', ""))
    } else {
        name.to_string()
    }
}

pub fn apply_font_family(props: &mut Vec<StyleProperty<'static, ()>>, source: &str) {
    props.push(StyleProperty::FontFamily(parley::FontFamily::Source(
        std::borrow::Cow::Owned(source.to_string()),
    )));
}
