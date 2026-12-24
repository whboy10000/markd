//! 原生公式形状缓存。
//!
//! 按 `(公式, 字号×100 取整, 显示模式)` 缓存 RaTeX 解析与字形细分结果，
//! 避免每一帧都重新排版同一段公式。缓存由渲染层持有并注入到行内/块级绘制。

use std::collections::HashMap;

use crate::engine::{MathDisplay, RenderedMath, render_formula};

/// 原生显示列表公式缓存。
#[derive(Default)]
pub struct FormulaCache {
    entries: HashMap<(String, u32, MathDisplay), Option<RenderedMath>>,
}

impl FormulaCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// 取一条公式的原生形状；未命中时调用 RaTeX 排版并缓存结果。
    pub fn shapes(
        &mut self,
        tex: &str,
        font_size: f32,
        display: MathDisplay,
    ) -> Option<RenderedMath> {
        let key = (tex.to_string(), (font_size * 100.0).round() as u32, display);
        if let Some(v) = self.entries.get(&key) {
            return v.clone();
        }
        let rendered = render_formula(tex, font_size, display);
        self.entries.insert(key, rendered.clone());
        rendered
    }

    /// 清空缓存（主题/字号切换后的整体失效入口）。
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
