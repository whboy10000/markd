//! Author: aurelianus <aurelianus@126.com>

//! 块排版表：视口裁剪所需的「每块高度 + 顶边位置 + 起始行号」。
//!
//! 为什么需要这张表：混合模式原先每帧把全部块排版一遍，帧成本与文档规模成正比
//! （实测每块约 23µs，1000 万字 = 24 万块 → 静置帧 5.7s、首帧 13.9s）。有了
//! 每块顶边，一帧里就只需要排版看得见的那几十块，帧成本与文档规模无关。
//!
//! 表里两个数用 0 当「未测量」哨兵：块高 0（任何块排版后至少有一行高）、
//! 源码行数 0（`split('\n').count()` 恒 ≥1）。未测量的块用兜底值估算，
//! 一旦被排版就用实测值替换，所以滚动条长度与行号会随着翻阅自我收敛。

use crate::ast::Block;
use crate::document::Change;

/// 未测量块的兜底高度初值（像素）：一行正文 + 块间距的量级。
/// 排版过程中会被「已测量块的平均高度」取代。
const FALLBACK_H: f32 = 24.0;
/// 未测量块的兜底行数。
const FALLBACK_LINES: u32 = 1;
/// 视口上下各多排版多少块：吸收滚轮惯性、补齐相邻块的接缝（引用竖线跨块续画），
/// 并避免每滚一行就重新测量一批块。
pub const MARGIN_BLOCKS: usize = 24;
/// 实测高度相差超过它才算「块高变了」，触发前缀和重算。
/// 小于它的抖动（亚像素、字体微调）不值得重排整篇。
const EPS: f32 = 0.5;

/// 块排版表。长度始终等于块数；`apply` 之后由视图把可见块的实测值喂进来。
#[derive(Clone, Debug)]
pub struct BlockLayout {
    /// 每块占用的推进高度（含块后的间距）。0 = 未测量。
    heights: Vec<f32>,
    /// 「折叠正文」专用的高度覆盖层：Some(h) 时按 h 推进（允许 h = 0 完全折叠），
    /// 不改动 `heights` 里的自然块高——展开动画才能从原高度平滑恢复。
    fold_h: Vec<Option<f32>>,
    /// 每块的源码行数。0 = 未测量。
    lines: Vec<u32>,
    /// 段树叶子基数（不小于块数的 2 的幂）。块高/行数前缀和全部走段树，
    /// 单块测量只需 O(log n)，不再每帧从脏位置往表尾线性重算。
    base: usize,
    /// 段树：已测量块的高度和与计数；未测量块在查询时按当前 `fallback_h` 折算。
    tree_h_sum: Vec<f64>,
    tree_h_cnt: Vec<u32>,
    /// 段树：已测量块的行数和与计数；未测量块按 `FALLBACK_LINES` 折算。
    tree_l_sum: Vec<u64>,
    tree_l_cnt: Vec<u32>,
    /// 已测量块的高度合计与块数：用来当未测量块的兜底高度。
    sum_h: f64,
    n_measured: u64,
    /// 还没测到行数的块数：为 0 时行号表可以直接跳过全表扫描。
    lines_unknown: usize,
    /// 兜底高度（= 已测量均值，没有测量结果时用 FALLBACK_H）。
    fallback_h: f32,
    /// 影响块高的外部条件指纹（版心宽度、字号、专注模式、行号栏）。
    key: [i32; 4],
}

impl Default for BlockLayout {
    fn default() -> Self {
        Self {
            heights: Vec::new(),
            fold_h: Vec::new(),
            lines: Vec::new(),
            base: 0,
            tree_h_sum: Vec::new(),
            tree_h_cnt: Vec::new(),
            tree_l_sum: Vec::new(),
            tree_l_cnt: Vec::new(),
            sum_h: 0.0,
            n_measured: 0,
            lines_unknown: 0,
            fallback_h: FALLBACK_H,
            key: [0; 4],
        }
    }
}

impl BlockLayout {
    pub fn len(&self) -> usize {
        self.heights.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heights.is_empty()
    }

    /// 内容总高（未测量块按兜底高度计）。
    pub fn total_height(&mut self) -> f32 {
        self.prefix_h(self.heights.len()) as f32
    }

    /// 第 `idx` 块的顶边。越界钳到最后一块，方便调用方少写判空。
    pub fn top(&mut self, idx: usize) -> f32 {
        if self.heights.is_empty() {
            0.0
        } else {
            let i = idx.min(self.heights.len() - 1);
            self.prefix_h(i) as f32
        }
    }

    /// 第 `idx` 块之前累计的源码行数（0 基）。行号栏显示时要 +1。
    pub fn lines_before(&mut self, idx: usize) -> u32 {
        if self.heights.is_empty() {
            0
        } else {
            let i = idx.min(self.heights.len() - 1);
            self.prefix_lines(i).min(u32::MAX as u64) as u32
        }
    }

    /// 还没测到行数的块数。>0 且需要显示行号时，视图会调 `fill_lines`。
    pub fn lines_missing(&self) -> usize {
        self.lines_unknown
    }

    /// 外部条件（窗口宽度、字号、模式）变了：高度全部重测，行数保留。
    /// 用指纹比较而不是逐个浮点数比较，避免亚像素抖动引发整篇重排。
    pub fn rebase(&mut self, key: [i32; 4]) {
        if self.key != key {
            self.key = key;
            self.reset_heights();
        }
    }

    /// 第 `idx` 块当前占用的高度：有折叠覆盖用覆盖值，否则实测值优先、兜底值其次。
    pub fn height_of(&mut self, idx: usize) -> f32 {
        if idx >= self.heights.len() {
            return self
                .fold_h
                .get(idx)
                .copied()
                .flatten()
                .unwrap_or(self.fallback_h.max(1.0));
        }
        if let Some(h) = self.fold_h[idx] {
            return h;
        }
        self.height(idx)
    }

    /// 不受折叠覆盖影响的自然推进高度（含块后间距），供折叠/展开动画作为满高基准。
    pub fn natural_height(&self, idx: usize) -> f32 {
        if idx >= self.heights.len() {
            return self.fallback_h.max(1.0);
        }
        self.height(idx)
    }

    /// 设置单个块的折叠高度覆盖（O(log n) 更新段树叶子），`None` 清除覆盖恢复自然高度。
    pub fn set_fold_override(&mut self, idx: usize, h: Option<f32>) {
        if idx >= self.fold_h.len() {
            return;
        }
        let v = h.map(|x| if x.is_finite() { x.max(0.0) } else { 0.0 });
        if self.fold_h[idx] != v {
            self.fold_h[idx] = v;
            self.update_leaf(idx);
        }
    }

    /// 批量写入整张覆盖表并重建一次段树（O(n)，仅在点击切换折叠态的一帧调用）。
    pub fn rebuild_fold_overrides(&mut self, values: &[Option<f32>]) {
        self.fold_h.clear();
        self.fold_h.extend(
            values
                .iter()
                .map(|v| v.map(|x| if x.is_finite() { x.max(0.0) } else { 0.0 })),
        );
        self.fold_h.resize(self.heights.len(), None);
        self.fold_h.truncate(self.heights.len());
        self.rebuild_tree();
    }

    #[cfg(test)]
    pub fn fold_override_len_for_test(&self) -> usize {
        self.fold_h.len()
    }

    #[cfg(test)]
    pub fn len_for_test(&self) -> usize {
        self.heights.len()
    }

    /// 清除全部折叠覆盖，恢复普通流式高度。
    pub fn clear_fold_overrides(&mut self) {
        self.fold_h.clear();
        self.fold_h.resize(self.heights.len(), None);
        self.rebuild_tree();
    }

    /// 应用文档变更：只作废受影响区间，其余块高继续复用。
    pub fn apply(&mut self, changes: &[Change]) {
        for c in changes {
            match *c {
                Change::Rebuild => self.clear(),
                Change::Splice {
                    at,
                    old_len,
                    new_len,
                } => self.splice(at, old_len, new_len),
            }
        }
    }

    /// 整篇作废：块与旧表已无任何对应关系。
    pub fn clear(&mut self) {
        self.heights.clear();
        self.fold_h.clear();
        self.lines.clear();
        self.lines_unknown = 0;
        self.sum_h = 0.0;
        self.n_measured = 0;
        self.fallback_h = FALLBACK_H;
        self.base = 0;
        self.tree_h_sum.clear();
        self.tree_h_cnt.clear();
        self.tree_l_sum.clear();
        self.tree_l_cnt.clear();
    }

    /// 与块数对齐（防御用：变更日志漏记时，多退少补，补的部分一律未知）。
    pub fn sync(&mut self, n: usize) {
        let cur = self.heights.len();
        if n < cur {
            self.splice(n, cur - n, 0);
        } else if n > cur {
            self.splice(cur, 0, n - cur);
        }
        debug_assert_eq!(self.heights.len(), n);
    }

    /// 记录一个块的实测结果：`height` = 本块占用的推进高度（含块后间距），
    /// `lines` = 本块源码行数。
    pub fn measure(&mut self, idx: usize, height: f32, lines: u32) {
        if idx >= self.heights.len() {
            return;
        }
        let height = if height.is_finite() {
            height.max(1.0)
        } else {
            1.0
        };
        let old = self.heights[idx];
        let mut changed = false;
        if old == 0.0 {
            self.sum_h += height as f64;
            self.n_measured += 1;
            self.refresh_fallback();
            self.heights[idx] = height;
            changed = true;
        } else if (old - height).abs() > EPS {
            // 已测量的块高度变了（换行、折叠、字号）：更新均值。
            self.sum_h += (height - old) as f64;
            self.refresh_fallback();
            self.heights[idx] = height;
            changed = true;
        }
        let lines_changed = self.set_lines(idx, lines);
        if changed || lines_changed {
            self.update_leaf(idx);
        }
    }

    /// 补齐所有还没有行数的块的源码行数。只在需要显示行号、且确实缺行数时调用：
    /// 首次打开带行号的文档扫一遍全文，之后每个新块/改动块只补它自己。
    pub fn fill_lines(&mut self, blocks: &[Block]) {
        if self.lines_unknown == 0 || blocks.len() != self.heights.len() {
            return;
        }
        let mut changed = false;
        for (i, b) in blocks.iter().enumerate() {
            if self.lines[i] == 0 {
                self.lines[i] = count_lines(b);
                changed = true;
            }
        }
        if changed {
            self.lines_unknown = self.lines.iter().filter(|&&l| l == 0).count();
            self.rebuild_tree();
        }
    }

    /// 视口内需要排版的块区间（含上下边距），返回半开区间。
    /// `view_top`/`view_height` 是内容坐标系里视口的位置与高度。
    pub fn visible_range(&mut self, view_top: f32, view_height: f32) -> std::ops::Range<usize> {
        let n = self.heights.len();
        if n == 0 {
            return 0..0;
        }
        let bottom = view_top as f64 + view_height.max(1.0) as f64;
        // first = 顶边不超过 view_top 的最后一块（它的下半截还看得见）。
        let mut first = self.lower_bound_prefix(view_top as f64);
        first = first.saturating_sub(1).min(n - 1);
        // last（不含）= 第一块顶边已到/超过视口底边的块。
        let mut last = self.lower_bound_prefix(bottom);
        if last > n {
            last = n;
        }
        // 边距：向上多排 MARGIN 块（覆盖惯性滚动与接缝），向下同理。
        first = first.saturating_sub(MARGIN_BLOCKS);
        last = (last + MARGIN_BLOCKS).min(n);
        if last <= first {
            first = 0;
            last = 1.min(n);
        }
        first..last
    }

    /// 第一个满足 `prefix(i) > y` 的下标 i（0..=n），等价于旧实现对 tops 的二分。
    fn lower_bound_prefix(&self, y: f64) -> usize {
        let n = self.heights.len();
        let mut lo = 0usize;
        let mut hi = n;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.prefix_h(mid) <= y {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }

    /// 前 `k` 块的推进高度和：已测量部分查段树，未测量块按当前兜底高度折算。
    fn prefix_h(&self, k: usize) -> f64 {
        let n = self.heights.len().min(k);
        if n == 0 || self.base == 0 {
            return 0.0;
        }
        let (sum, cnt) = self.query_h(n);
        sum + (n as f64 - cnt as f64) * self.fallback_h.max(1.0) as f64
    }

    /// 前 `k` 块的行数和：已测量部分查段树，未测量块按 `FALLBACK_LINES` 折算。
    fn prefix_lines(&self, k: usize) -> u64 {
        let n = self.heights.len().min(k);
        if n == 0 || self.base == 0 {
            return 0;
        }
        let (sum, cnt) = self.query_l(n);
        sum + (n as u64 - cnt as u64) * FALLBACK_LINES as u64
    }

    fn query_h(&self, k: usize) -> (f64, u64) {
        let mut l = self.base;
        let mut r = self.base + k;
        let mut sum = 0.0f64;
        let mut cnt = 0u64;
        while l < r {
            if l & 1 == 1 {
                sum += self.tree_h_sum[l];
                cnt += self.tree_h_cnt[l] as u64;
                l += 1;
            }
            if r & 1 == 1 {
                r -= 1;
                sum += self.tree_h_sum[r];
                cnt += self.tree_h_cnt[r] as u64;
            }
            l >>= 1;
            r >>= 1;
        }
        (sum, cnt)
    }

    fn query_l(&self, k: usize) -> (u64, u64) {
        let mut l = self.base;
        let mut r = self.base + k;
        let mut sum = 0u64;
        let mut cnt = 0u64;
        while l < r {
            if l & 1 == 1 {
                sum += self.tree_l_sum[l];
                cnt += self.tree_l_cnt[l] as u64;
                l += 1;
            }
            if r & 1 == 1 {
                r -= 1;
                sum += self.tree_l_sum[r];
                cnt += self.tree_l_cnt[r] as u64;
            }
            l >>= 1;
            r >>= 1;
        }
        (sum, cnt)
    }

    fn update_leaf(&mut self, idx: usize) {
        if self.base == 0 || idx >= self.heights.len() {
            return;
        }
        let mut p = self.base + idx;
        let h = self.fold_h[idx].unwrap_or(self.heights[idx]);
        if h > 0.0 || self.fold_h[idx].is_some() {
            self.tree_h_sum[p] = h as f64;
            self.tree_h_cnt[p] = 1;
        } else {
            self.tree_h_sum[p] = 0.0;
            self.tree_h_cnt[p] = 0;
        }
        let l = self.lines[idx];
        if l > 0 {
            self.tree_l_sum[p] = l as u64;
            self.tree_l_cnt[p] = 1;
        } else {
            self.tree_l_sum[p] = 0;
            self.tree_l_cnt[p] = 0;
        }
        p >>= 1;
        while p > 0 {
            let lc = p << 1;
            self.tree_h_sum[p] = self.tree_h_sum[lc] + self.tree_h_sum[lc | 1];
            self.tree_h_cnt[p] = self.tree_h_cnt[lc] + self.tree_h_cnt[lc | 1];
            self.tree_l_sum[p] = self.tree_l_sum[lc] + self.tree_l_sum[lc | 1];
            self.tree_l_cnt[p] = self.tree_l_cnt[lc] + self.tree_l_cnt[lc | 1];
            p >>= 1;
        }
    }

    fn rebuild_tree(&mut self) {
        self.fold_h.resize(self.heights.len(), None);
        let n = self.heights.len();
        let base = n.next_power_of_two().max(1);
        self.base = base;
        let size = base * 2;
        self.tree_h_sum.clear();
        self.tree_h_sum.resize(size, 0.0);
        self.tree_h_cnt.clear();
        self.tree_h_cnt.resize(size, 0);
        self.tree_l_sum.clear();
        self.tree_l_sum.resize(size, 0);
        self.tree_l_cnt.clear();
        self.tree_l_cnt.resize(size, 0);
        for i in 0..n {
            let p = base + i;
            let h = self.fold_h[i].unwrap_or(self.heights[i]);
            if h > 0.0 || self.fold_h[i].is_some() {
                self.tree_h_sum[p] = h as f64;
                self.tree_h_cnt[p] = 1;
            }
            if self.lines[i] > 0 {
                self.tree_l_sum[p] = self.lines[i] as u64;
                self.tree_l_cnt[p] = 1;
            }
        }
        for p in (1..base).rev() {
            let lc = p << 1;
            self.tree_h_sum[p] = self.tree_h_sum[lc] + self.tree_h_sum[lc | 1];
            self.tree_h_cnt[p] = self.tree_h_cnt[lc] + self.tree_h_cnt[lc | 1];
            self.tree_l_sum[p] = self.tree_l_sum[lc] + self.tree_l_sum[lc | 1];
            self.tree_l_cnt[p] = self.tree_l_cnt[lc] + self.tree_l_cnt[lc | 1];
        }
    }

    /// 高度表整篇作废（宽度/字号变了，旧实测值不可复用）。
    fn reset_heights(&mut self) {
        for h in self.heights.iter_mut() {
            *h = 0.0;
        }
        self.sum_h = 0.0;
        self.n_measured = 0;
        self.fallback_h = FALLBACK_H;
        self.rebuild_tree();
    }

    /// 第 i 块的高度：实测值优先，否则兜底。恒 > 0，保证分配到的矩形合法。
    fn height(&self, i: usize) -> f32 {
        let h = self.heights[i];
        if h > 0.0 { h } else { self.fallback_h.max(1.0) }
    }

    fn set_lines(&mut self, idx: usize, lines: u32) -> bool {
        let lines = lines.max(1);
        if self.lines[idx] == 0 {
            self.lines_unknown = self.lines_unknown.saturating_sub(1);
            self.lines[idx] = lines;
            true
        } else if self.lines[idx] != lines {
            self.lines[idx] = lines;
            true
        } else {
            false
        }
    }

    fn refresh_fallback(&mut self) {
        if self.n_measured > 0 {
            self.fallback_h = (self.sum_h / self.n_measured as f64) as f32;
        }
    }

    /// 在 `at` 处把 `old_len` 个槽位换成 `new_len` 个未知槽位；
    /// 其余槽位（包括已测量的块高）原样保留，位置自动前后挪动。
    fn splice(&mut self, at: usize, old_len: usize, new_len: usize) {
        let at = at.min(self.heights.len());
        let end = (at + old_len).min(self.heights.len());
        // 最常见的「原地改一个块」old_len == new_len：只清掉这几个槽位并 O(k log n)
        // 更新段树，不做整表 Vec::splice 与 rebuild_tree（24 万块时这是每键的大头）。
        if old_len == new_len {
            if old_len == 0 {
                return;
            }
            for i in at..end {
                let h = self.heights[i];
                if h > 0.0 {
                    self.sum_h -= h as f64;
                    self.n_measured = self.n_measured.saturating_sub(1);
                }
                if self.lines[i] == 0 {
                    self.lines_unknown = self.lines_unknown.saturating_sub(1);
                }
                self.heights[i] = 0.0;
                if i < self.fold_h.len() {
                    self.fold_h[i] = None;
                }
                self.lines[i] = 0;
                self.lines_unknown += 1;
            }
            self.refresh_fallback();
            for i in at..end {
                self.update_leaf(i);
            }
            return;
        }
        for i in at..end {
            let h = self.heights[i];
            if h > 0.0 {
                self.sum_h -= h as f64;
                self.n_measured = self.n_measured.saturating_sub(1);
            }
            if self.lines[i] == 0 {
                self.lines_unknown = self.lines_unknown.saturating_sub(1);
            }
        }
        self.fold_h
            .splice(at..end, std::iter::repeat_n(None, new_len));
        self.heights
            .splice(at..end, std::iter::repeat_n(0.0, new_len));
        self.lines.splice(at..end, std::iter::repeat_n(0, new_len));
        self.lines_unknown += new_len;
        self.refresh_fallback();
        self.rebuild_tree();
    }

    /// 调试/测试用：读原始表项。
    pub fn raw_height(&self, idx: usize) -> f32 {
        self.heights.get(idx).copied().unwrap_or(0.0)
    }

    pub fn raw_lines(&self, idx: usize) -> u32 {
        self.lines.get(idx).copied().unwrap_or(0)
    }
}

/// 块源码行数：与 `Document::source()` 的 `\n` 连接规则一致，恒 ≥1。
fn count_lines(b: &Block) -> u32 {
    b.source().split('\n').count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 高度表算顶边与总高：逐块累加，未测量块用兜底值。
    #[test]
    fn tops_and_total() {
        let mut l = BlockLayout::default();
        l.sync(3);
        assert_eq!(l.len(), 3);
        let fb = FALLBACK_H;
        assert_eq!(l.top(0), 0.0);
        assert_eq!(l.top(1), fb);
        assert_eq!(l.total_height(), fb * 3.0);
        l.measure(0, 10.0, 1);
        l.measure(1, 20.0, 2);
        assert_eq!(l.top(1), 10.0);
        assert_eq!(l.top(2), 30.0);
        // 第 3 块仍未测量：用前两块均值 15 兜底。
        assert_eq!(l.total_height(), 45.0);
    }

    /// 亚像素抖动不触发重算；超过阈值的改动会往后挪顶边。
    #[test]
    fn eps_gates_rebuild() {
        let mut l = BlockLayout::default();
        l.sync(2);
        l.measure(0, 30.0, 1);
        let t2 = l.top(1);
        l.measure(0, 30.0 + 0.4, 1);
        assert_eq!(l.top(1), t2, "0.4px 抖动不应改表");
        l.measure(0, 31.0, 1);
        assert_eq!(l.top(1), 31.0);
    }

    /// 删掉中间的块：后面的块高整体前移，长度对齐，被删槽位的统计要退掉。
    #[test]
    fn splice_remove_shifts() {
        let mut l = BlockLayout::default();
        l.sync(3);
        l.measure(0, 10.0, 1);
        l.measure(1, 20.0, 1);
        l.measure(2, 30.0, 1);
        l.apply(&[Change::Splice {
            at: 1,
            old_len: 1,
            new_len: 0,
        }]);
        assert_eq!(l.len(), 2);
        assert_eq!(l.raw_height(0), 10.0);
        assert_eq!(l.raw_height(1), 30.0, "后一块的实测高度应原样保留");
        assert_eq!(l.top(1), 10.0);
        assert_eq!(l.total_height(), 40.0);
    }

    /// 插入新块：新槽位标记为未测量，行号表随之要求补扫。
    #[test]
    fn splice_insert_marks_unknown() {
        let mut l = BlockLayout::default();
        l.sync(2);
        l.measure(0, 12.0, 3);
        l.measure(1, 12.0, 3);
        assert_eq!(l.lines_missing(), 0);
        l.apply(&[Change::Splice {
            at: 1,
            old_len: 0,
            new_len: 2,
        }]);
        assert_eq!(l.len(), 4);
        assert_eq!(l.raw_height(1), 0.0);
        assert_eq!(l.raw_lines(2), 0);
        assert_eq!(l.lines_missing(), 2);
        // 已知的两块仍保持原位：第 3 块顶边 = 12 + 兜底×2。
        assert_eq!(l.top(3), 12.0 + l.fallback_h * 2.0);
    }

    /// Rebuild（撤销、源码模式落盘等）把整张表清空。
    #[test]
    fn rebuild_clears_everything() {
        let mut l = BlockLayout::default();
        l.sync(2);
        l.measure(0, 12.0, 3);
        l.apply(&[Change::Rebuild]);
        assert!(l.is_empty());
        assert_eq!(l.total_height(), 0.0);
        l.sync(2);
        assert_eq!(l.raw_height(0), 0.0);
        assert_eq!(l.lines_missing(), 2);
    }

    /// 行号前缀和：按各块源码行数累加，供行号栏显示「本块起始行号」。
    #[test]
    fn line_numbers_prefix_sum() {
        let mut l = BlockLayout::default();
        l.sync(3);
        l.measure(0, 10.0, 2);
        l.measure(1, 10.0, 3);
        l.measure(2, 10.0, 1);
        assert_eq!(l.lines_before(0), 0);
        assert_eq!(l.lines_before(1), 2);
        assert_eq!(l.lines_before(2), 5);
    }

    /// 视口范围：落在中间某块内部时，该块也要排进来（它下半截可见）。
    #[test]
    fn visible_range_covers_partial_block() {
        let mut l = BlockLayout::default();
        for _ in 0..100 {
            l.sync(l.len() + 1);
        }
        for i in 0..100 {
            l.measure(i, 10.0, 1);
        }
        // 视口 305..325：块 30 占 300..310（上半截在视口外），块 32 占 320..330。
        let (m, n) = (MARGIN_BLOCKS, 100);
        let r = l.visible_range(305.0, 20.0);
        assert_eq!(r.start, 30usize.saturating_sub(m));
        assert_eq!(r.end, (33 + m).min(n), "下边界含首个越过视口底边的块");
    }

    /// 边距不会越界，空表返回空区间。
    #[test]
    fn visible_range_clamps() {
        let mut l = BlockLayout::default();
        assert_eq!(l.visible_range(0.0, 600.0), 0..0);
        l.sync(3);
        l.measure(0, 10.0, 1);
        l.measure(1, 10.0, 1);
        l.measure(2, 10.0, 1);
        let r = l.visible_range(9.0, 600.0);
        assert_eq!(r.start, 0);
        assert_eq!(r.end, 3);
    }

    /// `sync` 少退多补：长度对齐块数，补出来的槽位一律未知。
    #[test]
    fn sync_shrinks_and_grows() {
        let mut l = BlockLayout::default();
        l.sync(4);
        l.measure(0, 10.0, 1);
        l.measure(3, 11.0, 1);
        l.sync(2);
        assert_eq!(l.len(), 2);
        assert_eq!(l.raw_height(0), 10.0);
        l.sync(5);
        assert_eq!(l.len(), 5);
        assert_eq!(l.raw_height(4), 0.0);
        assert_eq!(l.raw_lines(4), 0);
    }

    /// `fill_lines` 补齐未测量块的行数：按真实解析出的块源码行数，只补缺、不重扫已知的。
    #[test]
    fn fill_lines_uses_real_block_sources() {
        // 空行在 markd 里也是独立块：标题、空块、段落(2 行)、空块、列表 → 5 块。
        let blocks = crate::ast::parse("# a\n\nb\nc\n\n- x");
        assert_eq!(blocks.len(), 5);
        let mut l = BlockLayout::default();
        l.sync(blocks.len());
        assert_eq!(l.lines_missing(), 5);
        // 先「排版测量」过第 1 块（段落 b/c）：行数由实测给出，不应被 fill_lines 覆盖。
        l.measure(2, 20.0, 2);
        assert_eq!(l.lines_missing(), 4);
        l.fill_lines(&blocks);
        assert_eq!(l.lines_missing(), 0);
        assert_eq!(
            (0..5).map(|i| l.raw_lines(i)).collect::<Vec<_>>(),
            vec![1, 1, 2, 1, 1]
        );
        assert_eq!(l.lines_before(4), 5, "第 4 块之前累计 5 行");
    }

    /// 原地替换一个块（old_len == new_len）只作废该槽位，前后已测高度保持不动。
    #[test]
    fn same_length_splice_only_invalidates_the_slot() {
        let mut l = BlockLayout::default();
        l.sync(5);
        for i in 0..5 {
            l.measure(i, 10.0 + i as f32, 1);
        }
        let before = l.top(2);
        let after = l.top(4);
        l.apply(&[Change::Splice {
            at: 2,
            old_len: 1,
            new_len: 1,
        }]);
        assert_eq!(l.raw_height(2), 0.0);
        assert_eq!(l.raw_height(1), 11.0);
        assert_eq!(l.raw_height(3), 13.0);
        assert_eq!(l.top(2), before, "第 2 块之前的前缀不受替换影响");
        assert_eq!(l.lines_missing(), 1);
        l.measure(2, 12.0, 3);
        assert_eq!(l.top(4), after);
        assert_eq!(l.lines_before(3), 1 + 1 + 3);
    }

    /// 段树前缀和与朴素累加逐项相等：混合已测/未测、再穿插删除插入也一致。
    #[test]
    fn segment_tree_prefix_matches_brute_force() {
        let mut l = BlockLayout::default();
        let n = 64usize;
        l.sync(n);
        for i in (0..n).step_by(3) {
            l.measure(i, (i % 7 + 1) as f32 * 5.0, (i % 4 + 1) as u32);
        }
        let brute_top = |l: &BlockLayout, upto: usize| -> f32 {
            (0..upto)
                .map(|i| {
                    let h = l.raw_height(i);
                    if h > 0.0 { h } else { l.fallback_h }
                })
                .sum()
        };
        for idx in 0..n {
            assert!((l.top(idx) - brute_top(&l, idx)).abs() < 0.05, "top({idx})");
        }
        l.apply(&[Change::Splice {
            at: 9,
            old_len: 1,
            new_len: 3,
        }]);
        l.apply(&[Change::Splice {
            at: 40,
            old_len: 2,
            new_len: 0,
        }]);
        for idx in 0..l.len() {
            assert!(
                (l.top(idx) - brute_top(&l, idx)).abs() < 0.05,
                "splice top({idx})"
            );
        }
    }

    /// 非法高度（NaN / 0）不能污染前缀和，否则整篇顶边全变 NaN。
    #[test]
    fn measure_clamps_bad_height() {
        let mut l = BlockLayout::default();
        l.sync(2);
        l.measure(0, f32::NAN, 1);
        assert_eq!(l.raw_height(0), 1.0);
        l.measure(1, -5.0, 0);
        assert_eq!(l.raw_height(1), 1.0);
        assert!(l.total_height().is_finite());
    }
}
