//! Author: aurelianus <aurelianus@126.com>

//! 文档模型：块列表、撤销/重做、统计、大纲、双向链接。

use markd_core_ast::ast::{self, Block, Inline};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// 一次块级变更：`[at, at+old_len)` 这段块被换成了 `new_len` 个块。
///
/// 视图层靠它把排版缓存（块高表、行号表）只作废在受影响区间上；
/// 整篇重解析（撤销、源码模式落盘、粘贴多块）用 `Rebuild` 表示「全作废」。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Splice {
        at: usize,
        old_len: usize,
        new_len: usize,
    },
    Rebuild,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub words: usize,
    pub chars: usize,
    pub cjk: usize,
    pub lines: usize,
    pub reading_min: usize,
}

#[derive(Clone, Debug)]
pub struct OutlineItem {
    pub level: u8,
    pub title: String,
    pub block: usize,
}

/// 一次章节拖拽重排的落点信息，用于把拖拽前的块下标（活动块、折叠大纲项）
/// 精确映射到重排后的新下标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectionMove {
    /// 被移动章节在旧块列表中的区间 `[old_start, old_end)`。
    pub old_start: usize,
    pub old_end: usize,
    /// 移除章节后，章节首块落入的新下标。
    pub new_start: usize,
    /// 目标插入边界（旧块列表坐标系，`0..=blocks.len()`）。
    pub dest: usize,
}

impl SectionMove {
    /// 把一个旧块下标映射到移动后的新下标：章节内块跟着整体平移，
    /// 被跨过的块向相反方向让位，其余块下标不变。
    pub fn map_index(&self, idx: usize) -> usize {
        let len = self.old_end - self.old_start;
        if idx >= self.old_start && idx < self.old_end {
            return self.new_start + (idx - self.old_start);
        }
        if self.dest < self.old_start {
            // 向前搬：旧 `[dest, old_start)` 这一段整体后移 len。
            if idx >= self.dest && idx < self.old_start {
                return idx + len;
            }
        } else if self.dest > self.old_end {
            // 向后搬：旧 `[old_end, dest)` 这一段整体前移 len。
            if idx >= self.old_end && idx < self.dest {
                return idx - len;
            }
        }
        idx
    }
}

fn is_cjk(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
        || ('\u{3400}'..='\u{4dbf}').contains(&c)
        || ('\u{3040}'..='\u{30ff}').contains(&c)
        || ('\u{ac00}'..='\u{d7af}').contains(&c)
}

/// 一个块的统计量。整篇 `Stats` 是它沿块求和，所以改一块只重算一块：
/// 字数是逐块可加的（按空白切词与 CJK 计数都不跨块），行数同理
/// ——块源码用 `\n` 拼接，总行数正好是各块行号之和。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct BlockStat {
    words: usize,
    chars: usize,
    cjk: usize,
    lines: usize,
}

impl BlockStat {
    fn add(&mut self, o: BlockStat) {
        self.words += o.words;
        self.chars += o.chars;
        self.cjk += o.cjk;
        self.lines += o.lines;
    }

    fn sub(&mut self, o: BlockStat) {
        self.words -= o.words;
        self.chars -= o.chars;
        self.cjk -= o.cjk;
        self.lines -= o.lines;
    }
}

fn sum_stats(stats: &[BlockStat]) -> BlockStat {
    let mut t = BlockStat::default();
    for &s in stats {
        t.add(s);
    }
    t
}

fn stat_of(b: &Block) -> BlockStat {
    let plain = b.plain();
    let cjk = plain.chars().filter(|c| is_cjk(*c)).count();
    BlockStat {
        words: plain.split_whitespace().count() + cjk,
        chars: plain.chars().filter(|c| !c.is_whitespace()).count(),
        cjk,
        lines: b.source().split('\n').count(),
    }
}

/// 快开模式的统计接收器：边剥 Markdown 标记边计数，不给每个块分配纯文本 String。
struct PlainCounter {
    words: usize,
    chars: usize,
    cjk: usize,
    in_word: bool,
}

impl ast::PlainSink for PlainCounter {
    fn push_plain(&mut self, s: &str) {
        for c in s.chars() {
            if c.is_whitespace() {
                self.in_word = false;
            } else {
                if !self.in_word {
                    self.words += 1;
                    self.in_word = true;
                }
                self.chars += 1;
                if is_cjk(c) {
                    self.cjk += 1;
                }
            }
        }
    }
}

fn stat_of_shared(b: &Block) -> BlockStat {
    let mut c = PlainCounter {
        words: 0,
        chars: 0,
        cjk: 0,
        in_word: false,
    };
    b.plain_from_source_into(&mut c);
    BlockStat {
        words: c.words + c.cjk,
        chars: c.chars,
        cjk: c.cjk,
        lines: b.source().split('\n').count(),
    }
}

/// 整表重建：小文档直接串行，大文档按块分片到多核。
/// `plain()` 要遍历行内树，1000 万字串行约 275ms，并行后约 40ms。
fn build_stats(blocks: &[Block]) -> Vec<BlockStat> {
    // 快开文档的块行内树为空，走源码直读计数，避免 866 万次 String 分配。
    let shared = blocks.iter().any(|b| b.needs_inline());
    let stat = move |b: &Block| {
        if shared {
            stat_of_shared(b)
        } else {
            stat_of(b)
        }
    };
    let serial = |blocks: &[Block]| blocks.iter().map(stat).collect::<Vec<_>>();
    if blocks.len() < 4096 {
        return serial(blocks);
    }
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    if threads < 2 {
        return serial(blocks);
    }
    let mut out = vec![BlockStat::default(); blocks.len()];
    let chunk = blocks.len().div_ceil(threads);
    std::thread::scope(|s| {
        for (dst, src) in out.chunks_mut(chunk).zip(blocks.chunks(chunk)) {
            s.spawn(move || {
                for (d, b) in dst.iter_mut().zip(src) {
                    *d = stat(b);
                }
            });
        }
    });
    out
}

/// 一步可逆的编辑。存的是**被改动那几块的源码**，不是整篇文本：
/// 1000 万字里打一个字，撤销记录只有几十字节，而不是 10MB 全文拷贝
/// （旧实现每次快照都存整篇，200 步深就要 3.3GB，且一次 Ctrl+Z 要重解析 1.5s）。
///
/// - `Splice`：`blocks[at..at+old.len())` 与 `new` 互换；
/// - `Full`：整篇块列表换成 `new`（源码模式落盘、粘贴出多块等整篇重建）。
#[derive(Clone, Debug)]
pub enum EditOp {
    Splice {
        at: usize,
        old: Vec<String>,
        new: Vec<String>,
    },
    Full {
        old: Vec<String>,
        new: Vec<String>,
    },
}

impl EditOp {
    /// 正反两方向的 (被替换源码, 替换后源码, 起始下标)。
    fn sides(&self, forward: bool) -> (&Vec<String>, &Vec<String>, usize) {
        match self {
            EditOp::Splice { at, old, new } => {
                if forward {
                    (old, new, *at)
                } else {
                    (new, old, *at)
                }
            }
            EditOp::Full { old, new } => {
                if forward {
                    (old, new, 0)
                } else {
                    (new, old, 0)
                }
            }
        }
    }

    fn is_full(&self) -> bool {
        matches!(self, EditOp::Full { .. })
    }
}

/// 源码列表 → 块列表。空源码解析结果是空列表，这里补成空块，
/// 保证「一块源码」始终还原成「一个块」，撤销后下标不会错位。
fn blocks_from(srcs: &[String]) -> Vec<Block> {
    let mut out = Vec::with_capacity(srcs.len());
    for s in srcs {
        let parsed = ast::parse(s);
        if parsed.is_empty() {
            out.push(Block::Blank {
                source: s.clone().into(),
            });
        } else {
            out.extend(parsed);
        }
    }
    out
}

/// 整篇替换能压多小：首尾按「整块源码全等」比对能相同的前后缀，
/// 中间那段才是真正改过的块。返回 `(起点, 旧段末, 新段末)`。
fn diff_range(old: &[String], new: &[String]) -> (usize, usize, usize) {
    let p = old
        .iter()
        .zip(new.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let tail = old[p..]
        .iter()
        .rev()
        .zip(new[p..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (p, old.len() - tail, new.len() - tail)
}

/// 块隐藏 ID 的全局递增序号：保证同一进程里生成的 ID 永不重复。
static BLOCK_ID_SERIAL: AtomicU64 = AtomicU64::new(1);
static BLOCK_ID_SEED: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn base36(mut n: u64, width: usize) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = vec![b'0'; width.max(1)];
    let mut i = out.len();
    while i > 0 {
        i -= 1;
        out[i] = DIGITS[(n % 36) as usize];
        n /= 36;
    }
    String::from_utf8(out).unwrap_or_default()
}

/// 把序号直接写进已有字符串：至少 `min_width` 位 base36，序号更大时自动向左增长。
/// 不分配临时 `Vec` / `String`，大文档一次生成几十万个块 ID 时省掉大量小对象。
fn push_base36(out: &mut String, mut n: u64, min_width: usize) {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut buf = [0u8; 20];
    let mut start = buf.len();
    loop {
        start -= 1;
        buf[start] = DIGITS[(n % 36) as usize];
        n /= 36;
        if n == 0 {
            break;
        }
    }
    let min_width = min_width.max(1);
    while buf.len() - start < min_width {
        start -= 1;
        buf[start] = b'0';
    }
    if let Ok(s) = std::str::from_utf8(&buf[start..]) {
        out.push_str(s);
    }
}

/// `blk-` + 4 位随机前缀 + 递增序号（base36），形如 `blk-5f2i12`。
/// 前缀在进程启动时由时钟 / pid / 栈地址混合一次生成，序号保证进程内唯一。
fn block_id_seed() -> &'static str {
    BLOCK_ID_SEED.get_or_init(|| {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let pid = std::process::id() as u64;
        let stack = &nanos as *const u64 as usize as u64;
        let mut x = nanos ^ pid.rotate_left(17) ^ stack.rotate_left(31);
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51afd7ed558ccd);
        x ^= x >> 33;
        base36(x & 0x00ff_ffff, 4)
    })
}

pub fn make_block_id() -> String {
    let serial = BLOCK_ID_SERIAL.fetch_add(1, Ordering::Relaxed);
    let seed = block_id_seed();
    let mut out = String::with_capacity(10 + seed.len());
    out.push_str("blk-");
    out.push_str(seed);
    push_base36(&mut out, serial, 2);
    out
}

fn make_block_ids(n: usize) -> Vec<String> {
    if n == 0 {
        return Vec::new();
    }
    // 一次预占整段序号：避免逐块原子自增 + format!/base36 临时分配的固定开销。
    let start = BLOCK_ID_SERIAL.fetch_add(n as u64, Ordering::Relaxed);
    let seed = block_id_seed();
    let cap = 10 + seed.len();
    let mut out = Vec::with_capacity(n);
    for serial in start..start + n as u64 {
        let mut id = String::with_capacity(cap);
        id.push_str("blk-");
        id.push_str(seed);
        push_base36(&mut id, serial, 2);
        out.push(id);
    }
    out
}

/// 一段块源码被替换后，把旧块 ID 按「源码完全一致」优先继承给新块；
/// 数量相同的编辑退回按位置继承（改字保留原 ID）；其余才分配新 ID。
fn map_region_ids(
    old_ids: &[String],
    old_sources: &[String],
    new_sources: &[String],
) -> Vec<String> {
    use std::collections::{HashMap, VecDeque};
    if old_ids.len() != old_sources.len() || old_ids.is_empty() {
        return make_block_ids(new_sources.len());
    }
    let mut buckets: HashMap<&str, VecDeque<usize>> = HashMap::new();
    for (i, src) in old_sources.iter().enumerate() {
        buckets.entry(src.as_str()).or_default().push_back(i);
    }
    let mut used = vec![false; old_ids.len()];
    let mut out: Vec<Option<String>> = vec![None; new_sources.len()];
    for (i, src) in new_sources.iter().enumerate() {
        if let Some(q) = buckets.get_mut(src.as_str())
            && let Some(oi) = q.pop_front()
        {
            used[oi] = true;
            out[i] = Some(old_ids[oi].clone());
        }
    }
    let mut leftover: Vec<&String> = old_ids
        .iter()
        .enumerate()
        .filter(|(i, _)| !used[*i])
        .map(|(_, id)| id)
        .collect();
    for slot in out.iter_mut() {
        if slot.is_none() && old_ids.len() == new_sources.len() && !leftover.is_empty() {
            *slot = Some(leftover.remove(0).clone());
        }
    }
    out.into_iter()
        .map(|id| id.unwrap_or_else(make_block_id))
        .collect()
}

pub struct Document {
    pub path: Option<PathBuf>,
    pub blocks: Vec<Block>,
    /// 与 `blocks` 一一对应的隐藏块 ID（`blk-...`），供块级引用与拖拽定位。
    pub block_ids: Vec<String>,
    pub dirty: bool,
    /// 内容修订号：每次改动 +1。弹窗类功能（查找）用它判断要不要重算，避免每帧全量扫描。
    pub rev: u64,
    /// 已闭合的撤销组：一组 = 一次 `record()` 边界之间的所有编辑，Ctrl+Z 整组回放。
    undo: Vec<Vec<EditOp>>,
    redo: Vec<Vec<EditOp>>,
    /// 自上次 `record()` 以来累积的编辑，下一次 `record()` 把它闭合成一组。
    pending: Vec<EditOp>,
    last_record: Instant,
    /// 自上次 `take_changes` 以来发生过的块级变更，供视图精确作废排版缓存。
    changes: Vec<Change>,
    /// 与 `blocks` 一一对应的统计量，`stats()` 只对它求和。
    /// 统一在 `touch` 里随块级变更同步。
    bstats: Vec<BlockStat>,
    /// 全部块统计量的增量总和，`stats()` 直接 O(1) 返回，
    /// 不再每帧沿 24 万块求和（视图每帧都要取行号总数）。
    btotal: BlockStat,
    /// 原始源码里未闭合代码围栏的起始行号（1-based；解析器会补齐合成闭合行，
    /// 必须在解析前从原始文本记录，供发布前检查使用）。
    unclosed_fence_line: Option<usize>,
}

/// 扫描原始 Markdown，返回未闭合围栏的起始行号（1-based）。
fn scan_unclosed_fence_line(src: &str) -> Option<usize> {
    let mut open: Option<(char, usize, usize)> = None;
    for (idx, line) in src.split('\n').enumerate() {
        let t = line.trim_start();
        let mut fc = '\0';
        let mut count = 0usize;
        for ch in ['`', '~'] {
            let needle = ch.to_string().repeat(3);
            if t.starts_with(&needle) {
                fc = ch;
                count = t.chars().take_while(|c| *c == ch).count();
                break;
            }
        }
        if let Some((marker, n, _line_no)) = open {
            if fc == marker && count >= n && t[count..].trim().is_empty() {
                open = None;
            }
        } else if fc != '\0' {
            open = Some((fc, count, idx + 1));
        }
    }
    open.map(|(_, _, line)| line)
}

/// 一组里最多攒多少条编辑：超过就先闭合，避免「一次 Ctrl+Z 回放十万步」。
const MAX_OPS_PER_GROUP: usize = 4096;

impl Document {
    /// 从路径直接打开：mmap 文件，不把整篇读进内存，也不复制。
    pub fn open_path(path: &std::path::Path) -> std::io::Result<Self> {
        Self::open_path_with_progress(path, |_| {})
    }

    /// 带进度回调的 [`Document::open_path`]：回调值 0.0..=1.0，覆盖 mmap 校验、
    /// 分块解析与统计构建。大文件在后台线程调用，界面线程只读取进度画进度条。
    pub fn open_path_with_progress(
        path: &std::path::Path,
        progress: impl Fn(f32) + Send + Sync,
    ) -> std::io::Result<Self> {
        progress(0.0);
        let shared = std::sync::Arc::new(ast::SharedText::from_path(path)?);
        progress(0.08);
        let blocks = ast::parse_mmap_with_progress(shared, &|f| {
            progress(0.08 + 0.78 * f.clamp(0.0, 1.0));
        });
        progress(0.88);
        let bstats = build_stats(&blocks);
        let btotal = sum_stats(&bstats);
        progress(1.0);
        Ok(Self {
            path: Some(path.to_path_buf()),
            block_ids: make_block_ids(blocks.len()),
            blocks,
            dirty: false,
            rev: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            pending: Vec::new(),
            last_record: Instant::now(),
            changes: Vec::new(),
            bstats,
            btotal,
            unclosed_fence_line: None,
        })
    }

    /// 打开文件专用入口：接管读到的字符串，大文档不再额外复制全文。
    pub fn open(text: String, path: Option<PathBuf>) -> Self {
        let unclosed_fence_line = scan_unclosed_fence_line(&text);
        let blocks = ast::parse_auto_owned(text);
        let bstats = build_stats(&blocks);
        let btotal = sum_stats(&bstats);
        Self {
            path,
            block_ids: make_block_ids(blocks.len()),
            blocks,
            dirty: false,
            rev: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            pending: Vec::new(),
            last_record: Instant::now(),
            changes: Vec::new(),
            bstats,
            btotal,
            unclosed_fence_line,
        }
    }

    pub fn new(text: &str, path: Option<PathBuf>) -> Self {
        // 大文档走并行分块解析；小文档保持串行，行为与以前完全一致。
        let blocks = ast::parse_auto(text);
        let bstats = build_stats(&blocks);
        let btotal = sum_stats(&bstats);
        Self {
            path,
            block_ids: make_block_ids(blocks.len()),
            blocks,
            dirty: false,
            rev: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            pending: Vec::new(),
            last_record: Instant::now(),
            changes: Vec::new(),
            bstats,
            btotal,
            unclosed_fence_line: scan_unclosed_fence_line(text),
        }
    }

    /// 原始源码中未闭合代码围栏的起始行号（1-based）。
    pub fn unclosed_fence_line(&self) -> Option<usize> {
        self.unclosed_fence_line
    }

    /// 快开模式下块源码共享原文、行内树尚未构建；块真正进入视口时才补这一块。
    /// 只解析单块，代价与块大小成正比，与整篇文档规模无关。
    pub fn ensure_inline(&mut self, idx: usize) {
        let need = self.blocks.get(idx).is_some_and(|b| b.needs_inline());
        if !need {
            return;
        }
        let src = self.blocks[idx].source().to_string();
        let mut parsed = ast::parse(&src);
        if let Some(first) = parsed.first_mut() {
            std::mem::swap(&mut self.blocks[idx], first);
            let old = self.bstats[idx];
            let new = stat_of(&self.blocks[idx]);
            self.bstats[idx] = new;
            self.btotal.sub(old);
            self.btotal.add(new);
        }
    }

    pub fn source(&self) -> String {
        self.blocks
            .iter()
            .map(|b| b.source())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// 某块的隐藏 ID；下标越界时返回空串。
    pub fn block_id(&self, idx: usize) -> &str {
        self.block_ids.get(idx).map(String::as_str).unwrap_or("")
    }

    /// 保证 `block_ids` 与 `blocks` 等长（防御旧数据 / 遗漏路径）。
    pub fn ensure_block_ids(&mut self) {
        if self.block_ids.len() > self.blocks.len() {
            self.block_ids.truncate(self.blocks.len());
        }
        while self.block_ids.len() < self.blocks.len() {
            self.block_ids.push(make_block_id());
        }
    }

    /// 内容变了：置脏、递增修订号，记下这次块级变更，并同步统计表。
    ///
    /// 统计表放在这里同步，而不是每个改动点各写一遍：`Change` 已经精确描述了
    /// 「哪些块被换掉、换成了几个」，任何忘记同步的改动都会在这里露出来。
    fn touch(&mut self, c: Change) {
        self.ensure_block_ids();
        self.dirty = true;
        self.rev += 1;
        match c {
            Change::Splice {
                at,
                old_len,
                new_len,
            } => {
                let at = at.min(self.blocks.len());
                let end = (at + new_len).min(self.blocks.len());
                let stats: Vec<BlockStat> = self.blocks[at..end].iter().map(stat_of).collect();
                let b_at = at.min(self.bstats.len());
                let b_end = (b_at + old_len).min(self.bstats.len());
                for &old_stat in &self.bstats[b_at..b_end] {
                    self.btotal.sub(old_stat);
                }
                for &new_stat in &stats {
                    self.btotal.add(new_stat);
                }
                self.bstats.splice(b_at..b_end, stats);
            }
            Change::Rebuild => {
                self.bstats = build_stats(&self.blocks);
                self.btotal = sum_stats(&self.bstats);
            }
        }
        if self.changes.last() == Some(&Change::Rebuild) {
            return;
        }
        // 变更表被写满（批量格式化、替换全部）时退化成整篇作废，
        // 宁可多排一次版，也不能让缓存和真实块错位。
        if self.changes.len() >= 512 {
            self.changes.clear();
        }
        self.changes.push(c);
    }

    /// 取走并清空累积的块级变更：视图每帧调用一次，据此作废排版缓存。
    pub fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.changes)
    }

    /// 闭合当前编辑段，作为一次撤销边界。调用约定是「改动之前调 `record()`」，
    /// 于是紧随其后的那步编辑落进新的一段里，Ctrl+Z 正好整段回退。
    ///
    /// 没有实际编辑时不留空组：空组会让撤销「按了没反应」。
    pub fn record(&mut self) {
        self.close_pending();
        self.last_record = Instant::now();
    }

    /// 连续输入时节流，避免每个按键都产生一条撤销记录。
    pub fn maybe_record(&mut self) {
        if self.last_record.elapsed().as_millis() > 450 {
            self.record();
        }
    }

    /// 把未闭合的编辑段收进撤销栈。与 `record()` 的区别：不清 redo 栈，
    /// 所以撤销时先收下在途编辑不会把「重做」弄丢。
    fn close_pending(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let group = std::mem::take(&mut self.pending);
        self.undo.push(group);
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
    }

    /// 记一步可撤销编辑。真实编辑一旦发生，重做链就断了——放在这里清，而不是
    /// 放在 `record()`：调用方约定「改动之前 record」，若 record 时清掉 redo，
    /// 撤销到底再打一个字就会把重做历史抹掉。
    ///
    /// 批量改动（格式化全文）可能攒很多条，超上限先闭合成组，
    /// 免得一次 Ctrl+Z 要回放十万步。
    fn push_op(&mut self, op: EditOp) {
        self.redo.clear();
        self.pending.push(op);
        if self.pending.len() >= MAX_OPS_PER_GROUP {
            self.close_pending();
        }
    }

    /// 当前块列表的源码快照，供整篇替换的记录用。
    fn srcs(&self) -> Vec<String> {
        self.blocks.iter().map(|b| b.source().to_string()).collect()
    }

    /// 回放一步编辑；`forward == false` 即撤销它。同时告诉视图要作废哪一段。
    fn apply_op(&mut self, op: &EditOp, forward: bool) {
        self.ensure_block_ids();
        let (from, to, at) = op.sides(forward);
        let blocks = blocks_from(to);
        let new_len = blocks.len();
        if op.is_full() {
            let old_sources = self.srcs();
            let old_ids = self.block_ids.clone();
            let new_sources: Vec<String> = blocks.iter().map(|b| b.source().to_string()).collect();
            self.block_ids = map_region_ids(&old_ids, &old_sources, &new_sources);
            self.blocks = blocks;
            self.touch(Change::Rebuild);
            return;
        }
        // 下标越界只可能来自上游 bug；钳住比 panic 好，撤销栈本身仍是完整真相。
        let at = at.min(self.blocks.len());
        let end = (at + from.len()).min(self.blocks.len());
        let old_sources: Vec<String> = self.blocks[at..end]
            .iter()
            .map(|b| b.source().to_string())
            .collect();
        let old_ids: Vec<String> = self.block_ids[at..end].to_vec();
        let new_ids = map_region_ids(&old_ids, &old_sources, to);
        self.blocks.splice(at..end, blocks);
        self.block_ids.splice(at..end, new_ids);
        self.touch(Change::Splice {
            at,
            old_len: end - at,
            new_len,
        });
    }

    /// 记一次「整篇块列表替换」，能压小就压成 Splice。
    ///
    /// 一律记全量快照的话，1000 万字每敲一个字留 37MB、200 组撤销上限下能涨到
    /// 7GB；而源码模式打字实际只改一个块，压成首尾差集后只留那一块。
    /// 差异摊到整篇（导入、整篇格式化）压不出东西，仍记 Full 让视图整篇作废缓存。
    fn push_srcs_op(&mut self, old: Vec<String>, new: Vec<String>) {
        if old == new {
            return;
        }
        let (at, old_end, new_end) = diff_range(&old, &new);
        let mid = (old_end - at) + (new_end - at);
        if mid * 2 >= old.len() + new.len() {
            self.push_op(EditOp::Full { old, new });
            return;
        }
        self.push_op(EditOp::Splice {
            at,
            old: old[at..old_end].to_vec(),
            new: new[at..new_end].to_vec(),
        });
    }

    pub fn set_source(&mut self, s: &str) {
        self.ensure_block_ids();
        let old = self.srcs();
        let old_ids = self.block_ids.clone();
        self.blocks = ast::parse(s);
        self.unclosed_fence_line = scan_unclosed_fence_line(s);
        let new = self.srcs();
        self.block_ids = map_region_ids(&old_ids, &old, &new);
        self.touch(Change::Rebuild);
        self.push_srcs_op(old, new);
    }

    /// 源码模式按字节区间做增量替换：只重解析被改区间覆盖到的块（并多带前后
    /// 各一块作为上下文），其余 24 万块原样保留。旧实现每次按键都 `set_source`
    /// 全文重解析并复制整篇旧/新块源码做 diff，1000 万字时一下就是几百毫秒。
    ///
    /// `start..end` 是旧 `Document::source()` 中的字节区间，`replacement` 是替换文本。
    pub fn replace_source_range(&mut self, start: usize, end: usize, replacement: &str) -> bool {
        let n = self.blocks.len();
        if n == 0 {
            let blocks = ast::parse_fragment(replacement, true);
            if blocks.is_empty() {
                return false;
            }
            let new_sources: Vec<String> = blocks.iter().map(|b| b.source().to_string()).collect();
            self.block_ids = make_block_ids(blocks.len());
            self.blocks = blocks;
            self.touch(Change::Rebuild);
            self.push_op(EditOp::Splice {
                at: 0,
                old: Vec::new(),
                new: new_sources,
            });
            return true;
        }
        let mut total_len = 0usize;
        for (i, b) in self.blocks.iter().enumerate() {
            if i > 0 {
                total_len += 1;
            }
            total_len += b.source().len();
        }
        let (start, end) = (start.min(total_len), end.min(total_len));
        if start > end {
            return false;
        }
        // 定位改动起止落在哪个块上（块源码区间含其后的分隔换行）。
        let mut i_start = n - 1;
        let mut i_end = n - 1;
        let mut found_s = false;
        let mut found_e = false;
        let mut pos = 0usize;
        for (i, b) in self.blocks.iter().enumerate() {
            let bs = pos;
            let be = bs + b.source().len();
            if !found_s && start <= be {
                i_start = i;
                found_s = true;
            }
            if !found_e && end <= be + 1 {
                i_end = i;
                found_e = true;
            }
            pos = be + 1;
        }
        // 前后各带一块上下文：编辑边界可能把相邻块合并/拆开。
        let i0 = i_start.saturating_sub(1);
        let i1 = (i_end + 1).min(n - 1);
        let mut region_start = 0usize;
        for b in &self.blocks[..i0] {
            region_start += b.source().len() + 1;
        }
        let region_src = self.blocks[i0..=i1]
            .iter()
            .map(|b| b.source())
            .collect::<Vec<_>>()
            .join("\n");
        let region_end = region_start + region_src.len();
        if start < region_start || end > region_end {
            return false;
        }
        let (rs, re) = (start - region_start, end - region_start);
        if !region_src.is_char_boundary(rs) || !region_src.is_char_boundary(re) {
            return false;
        }
        let old_region = self.blocks[i0..=i1]
            .iter()
            .map(|b| b.source())
            .collect::<Vec<_>>()
            .join("\n");
        let mut edited = region_src;
        edited.replace_range(rs..re, replacement);
        if edited == old_region {
            return true;
        }
        let new_blocks = ast::parse_fragment(&edited, i0 == 0);
        let old_len = i1 - i0 + 1;
        let new_len = new_blocks.len();
        if old_len == 1 && new_len == 1 && self.blocks[i0].source() == new_blocks[0].source() {
            return true;
        }
        let old_sources: Vec<String> = self.blocks[i0..=i1]
            .iter()
            .map(|b| b.source().to_string())
            .collect();
        let new_sources: Vec<String> = new_blocks.iter().map(|b| b.source().to_string()).collect();
        if old_sources == new_sources {
            return true;
        }
        self.ensure_block_ids();
        let old_ids: Vec<String> = self.block_ids[i0..=i1].to_vec();
        let new_ids = map_region_ids(&old_ids, &old_sources, &new_sources);
        self.blocks.splice(i0..=i1, new_blocks);
        self.block_ids.splice(i0..=i1, new_ids);
        self.touch(Change::Splice {
            at: i0,
            old_len,
            new_len,
        });
        self.push_op(EditOp::Splice {
            at: i0,
            old: old_sources,
            new: new_sources,
        });
        true
    }

    /// 编辑单个块。
    ///
    /// 绝大多数输入只改动一个块，因此优先只解析这一块并原地替换，避免每次按键
    /// 都把整篇文档重新解析一遍（10 万字时全文重解析约 20ms+）。
    /// 只有当这一块的源码解析出多个块（例如粘贴了空行）时才回退到全文重解析。
    ///
    /// 源码没变的编辑（把图片拖回原宽度、重复落盘同一内容）整条路径直接跳过：
    /// 不置脏、不记撤销。否则一次拖动几十帧会攒出几十步「按了没反应」的 Ctrl+Z。
    pub fn edit_block(&mut self, idx: usize, new_src: &str) {
        // 内容被删空：保留这个块（换成空块），否则全文重解析会把块直接删掉，
        // 块下标整体前移，编辑器的 active/光标全部错位，退格也就再也合并不回上一行。
        if new_src.trim().is_empty() {
            if let Some(b) = self.blocks.get_mut(idx) {
                let old = b.source().to_string();
                if old.is_empty() {
                    return;
                }
                *b = Block::Blank {
                    source: String::new().into(),
                };
                self.touch(Change::Splice {
                    at: idx,
                    old_len: 1,
                    new_len: 1,
                });
                self.push_op(EditOp::Splice {
                    at: idx,
                    old: vec![old],
                    new: vec![String::new()],
                });
            }
            return;
        }
        let mut parsed = ast::parse(new_src);
        if parsed.len() == 1 {
            if let Some(b) = self.blocks.get_mut(idx) {
                let old = b.source().to_string();
                *b = parsed.pop().unwrap();
                // 记录的是块自己的规范源码（不是原始入参）：入参可能被解析器
                // 归一化（去掉首尾空白等），回放时才不会再引入一点差异。
                let new = b.source().to_string();
                if old == new {
                    return;
                }
                self.touch(Change::Splice {
                    at: idx,
                    old_len: 1,
                    new_len: 1,
                });
                self.push_op(EditOp::Splice {
                    at: idx,
                    old: vec![old],
                    new: vec![new],
                });
            }
            return;
        }
        // 这一块解析出了多个块（典型场景：粘贴里带空行）：只能整篇重解析，
        // 块下标从此不可信，排版缓存整篇作废。
        self.ensure_block_ids();
        let old_all = self.srcs();
        let old_ids = self.block_ids.clone();
        if let Some(b) = self.blocks.get_mut(idx) {
            b.set_source(new_src.to_string());
        }
        let s = self.source();
        self.blocks = ast::parse(&s);
        let new_all = self.srcs();
        self.block_ids = map_region_ids(&old_ids, &old_all, &new_all);
        self.touch(Change::Rebuild);
        self.push_srcs_op(old_all, new_all);
    }

    /// 替换单个块的源码，但不重新解析。
    ///
    /// 用于段落尾部的裸换行：`ast::parse("正文\n")` 会拆出多余空块，块下标与
    /// 光标请求全部错位；这里保留块形态，编辑缓冲里就有真实的第二行可落光标。
    /// 下次用户继续打字时，正常的 `edit_block` 会按新内容重解析。
    pub fn edit_block_keep_source(&mut self, idx: usize, new_src: &str) {
        let Some(b) = self.blocks.get_mut(idx) else {
            return;
        };
        let old = b.source().to_string();
        if old == new_src {
            return;
        }
        b.set_source(new_src.to_string());
        // set_source 让源码变成 Owned，needs_inline() 随之失效；不重建行内树
        // 的话失焦后渲染态用的还是旧 content（换行消失），排版高度也算错。
        match b {
            Block::Heading { content, .. }
            | Block::Paragraph { content, .. }
            | Block::Div { content, .. }
            | Block::Quote { content, .. }
            | Block::Footnote { content, .. } => *content = ast::parse_inline(new_src),
            Block::List { items, .. } => {
                let parsed = match ast::parse(new_src).into_iter().next() {
                    Some(Block::List { items, .. }) => items,
                    _ => Vec::new(),
                };
                *items = parsed;
            }
            _ => {}
        }
        self.touch(Change::Splice {
            at: idx,
            old_len: 1,
            new_len: 1,
        });
        self.push_op(EditOp::Splice {
            at: idx,
            old: vec![old],
            new: vec![new_src.to_string()],
        });
    }

    /// 把单个块按普通段落文本写回（不交给块级解析）。
    ///
    /// 用于编辑区「先输 `---` 显示三根横杠，回车才变成分割线」的延迟转换：
    /// 写回阶段若走正常 `edit_block`，`ast::parse("---")` 会当场把块换成 Rule，
    /// 光标与编辑态被掐断。这里保留为 Paragraph 并把源码原样记进文档。
    pub fn edit_block_as_paragraph(&mut self, idx: usize, new_src: &str) {
        let Some(b) = self.blocks.get_mut(idx) else {
            return;
        };
        let old = b.source().to_string();
        if old == new_src {
            return;
        }
        *b = Block::Paragraph {
            content: ast::parse_inline(new_src),
            source: new_src.to_string().into(),
        };
        self.touch(Change::Splice {
            at: idx,
            old_len: 1,
            new_len: 1,
        });
        self.push_op(EditOp::Splice {
            at: idx,
            old: vec![old],
            new: vec![new_src.to_string()],
        });
    }

    /// 在 `idx` 之后插入新块；只解析这段新源码，不重解析全文。    /// 在 `idx` 之后插入新块；只解析这段新源码，不重解析全文。
    pub fn insert_block_after(&mut self, idx: usize, source: &str) {
        let at = if idx < self.blocks.len() {
            idx + 1
        } else {
            self.blocks.len()
        };
        self.insert_at(at, source);
    }

    /// 在 `idx` 之前插入新块；`idx == 0` 时插到文档最前。
    /// 与 `insert_block_after` 一样只解析这段新源码，不重解析全文。
    pub fn insert_block_before(&mut self, idx: usize, source: &str) {
        let at = idx.min(self.blocks.len());
        self.insert_at(at, source);
    }

    fn insert_at(&mut self, at: usize, source: &str) {
        let parsed = ast::parse(source);
        let new_srcs: Vec<String> = if parsed.is_empty() {
            vec![source.to_string()]
        } else {
            parsed.iter().map(|b| b.source().to_string()).collect()
        };
        let blocks = blocks_from(&new_srcs);
        let inserted = blocks.len();
        self.ensure_block_ids();
        let at = at.min(self.blocks.len());
        self.blocks.splice(at..at, blocks);
        self.block_ids.splice(at..at, make_block_ids(inserted));
        self.touch(Change::Splice {
            at,
            old_len: 0,
            new_len: inserted,
        });
        self.push_op(EditOp::Splice {
            at,
            old: Vec::new(),
            new: new_srcs,
        });
    }

    pub fn remove_block(&mut self, idx: usize) {
        if self.blocks.len() <= 1 || idx >= self.blocks.len() {
            return;
        }
        self.ensure_block_ids();
        let removed = self.blocks.remove(idx);
        self.block_ids.remove(idx);
        let old = removed.source().to_string();
        drop(removed);
        self.touch(Change::Splice {
            at: idx,
            old_len: 1,
            new_len: 0,
        });
        self.push_op(EditOp::Splice {
            at: idx,
            old: vec![old],
            new: Vec::new(),
        });
    }

    pub fn undo(&mut self) -> bool {
        // 在途的未闭合编辑先收下，撤销才够得着它。
        self.close_pending();
        while let Some(group) = self.undo.pop() {
            if group.is_empty() {
                continue;
            }
            // 组内逆序回放：靠后的编辑先改变了下标，必须最先撤掉。
            for op in group.iter().rev() {
                self.apply_op(op, false);
            }
            // 撤销记录本身是双向的（apply_op 的 forward 参数决定方向），
            // 重做只需把这一步按原顺序再放一遍，不必再造交换过 old/new 的副本。
            self.redo.push(group);
            return true;
        }
        false
    }

    pub fn redo(&mut self) -> bool {
        if let Some(group) = self.redo.pop() {
            for op in group.iter() {
                self.apply_op(op, true);
            }
            self.undo.push(group);
            true
        } else {
            false
        }
    }

    /// 回滚自上次 `record()` 以来尚未闭合的编辑段，且不写入撤销 / 重做栈。
    ///
    /// 用于流式写入动画被中途取消：动画期间每一步都直接进入 `pending`，
    /// 取消时逆序回放这些操作即可恢复原文，不会给用户留下「按 Ctrl+Z 才恢复」的残渣。
    pub fn rollback_pending(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let group = std::mem::take(&mut self.pending);
        for op in group.iter().rev() {
            self.apply_op(op, false);
        }
        self.last_record = Instant::now();
    }

    /// 撤销/重做栈深度与占用字符数，供压力测试与诊断用。
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    /// 撤销历史占用（字节）。含 `pending`：连续输入时编辑先攒在途段，
    /// 不计进来会把「每键复制整篇」这类泄漏读成 0。
    pub fn undo_bytes(&self) -> usize {
        let op = |o: &EditOp| match o {
            EditOp::Splice { old, new, .. } | EditOp::Full { old, new } => {
                old.iter().map(|s| s.len()).sum::<usize>()
                    + new.iter().map(|s| s.len()).sum::<usize>()
            }
        };
        let groups = |gs: &Vec<Vec<EditOp>>| gs.iter().flatten().map(op).sum::<usize>();
        groups(&self.undo) + groups(&self.redo) + self.pending.iter().map(op).sum::<usize>()
    }

    pub fn save(&mut self) -> std::io::Result<()> {
        if let Some(p) = self.path.clone() {
            // 不能就地 fs::write：快开文档的块源码可能还指向该文件的 mmap，
            // 截断会令映射失效（SIGBUS）。写临时文件再原子替换，旧 inode
            // 由映射的 Arc 继续持有，直到相关块被替换或文档销毁。
            // 临时文件必须 fsync 后再 rename：否则硬断电时 rename 可能已落盘、
            // 数据却还留在页缓存里，文件变成空内容或旧内容。
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "doc.md".to_string());
            let tmp = p.with_file_name(format!(".{name}.markd-tmp-{}", std::process::id()));
            let result = (|| -> std::io::Result<()> {
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open(&tmp)?;
                file.write_all(self.source().as_bytes())?;
                file.flush()?;
                file.sync_all()?;
                drop(file);
                std::fs::rename(&tmp, &p)?;
                // rename 的目录项本身也需要落盘（ext4 等文件系统上仍可能只在缓存）。
                // Windows 上打开目录会失败，这里仅作尽力增强，不影响保存结果。
                if let Some(parent) = p.parent()
                    && let Ok(dir) = std::fs::File::open(parent)
                {
                    let _ = dir.sync_all();
                }
                Ok(())
            })();
            if result.is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
            result?;
            self.dirty = false;
        }
        Ok(())
    }

    pub fn title(&self) -> String {
        for b in &self.blocks {
            if let Some((_, t)) = b.heading() {
                if !t.trim().is_empty() {
                    return t;
                }
            }
        }
        self.path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "未命名文档".to_string())
    }

    /// 全文统计。沿块求和，不复制全文：1000 万字约 0.2ms，
    /// 于是「输入时刷新字数」不会再占用一次整篇扫描。
    pub fn stats(&self) -> Stats {
        debug_assert_eq!(
            self.bstats.len(),
            self.blocks.len(),
            "统计表与块列表错位：某处改动块却没同步统计量"
        );
        let t = self.btotal;
        Stats {
            words: t.words,
            chars: t.chars,
            cjk: t.cjk,
            // 没有块时源码是空串，`split('\n')` 仍算一行。
            lines: if self.blocks.is_empty() { 1 } else { t.lines },
            reading_min: ((t.words as f32 / 300.0).ceil() as usize).max(1),
        }
    }

    pub fn outline(&self) -> Vec<OutlineItem> {
        self.blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                b.heading().map(|(level, title)| OutlineItem {
                    level,
                    title,
                    block: i,
                })
            })
            .collect()
    }

    /// 移动一段连续块 `[start, end)` 到旧块列表中的 `dest` 边界之前。
    /// `dest` 落在被移动区间内部视为无效（没有意义）。整段移动记作一条
    /// Splice 撤销操作，Ctrl+Z 一步还原；返回移动后的新首块下标。
    pub fn move_block_range(&mut self, start: usize, end: usize, dest: usize) -> Option<usize> {
        let n = self.blocks.len();
        if start >= end || end > n || dest > n {
            return None;
        }
        // 已有区间内部插入 = 原地打乱自身顺序，拒绝。
        if dest > start && dest < end {
            return None;
        }
        // 插到自己前面或后面 = 没动。
        if dest == start || dest == end {
            return None;
        }
        let len = end - start;
        let insert = if dest < start { dest } else { dest - len };
        if insert == start {
            return None;
        }
        // 受影响的旧区间：向前搬是 [dest, end)，向后搬是 [start, dest)。
        let (region_start, region_end_old) = if dest < start {
            (dest, end)
        } else {
            (start, dest)
        };
        let old_region: Vec<String> = self.blocks[region_start..region_end_old]
            .iter()
            .map(|b| b.source().to_string())
            .collect();
        self.ensure_block_ids();
        let moved: Vec<Block> = self.blocks.drain(start..end).collect();
        let moved_ids: Vec<String> = self.block_ids.drain(start..end).collect();
        self.blocks.splice(insert..insert, moved);
        self.block_ids.splice(insert..insert, moved_ids);
        let region_end_new = region_start + old_region.len();
        let new_region: Vec<String> = self.blocks[region_start..region_end_new]
            .iter()
            .map(|b| b.source().to_string())
            .collect();
        let old_len = old_region.len();
        let new_len = new_region.len();
        if old_region == new_region {
            return None;
        }
        self.touch(Change::Splice {
            at: region_start,
            old_len,
            new_len,
        });
        self.push_op(EditOp::Splice {
            at: region_start,
            old: old_region,
            new: new_region,
        });
        Some(insert)
    }

    /// 按大纲标题拖拽重排章节：把 `src_block` 标题所属整节（标题到下一个
    /// 同级/更高级标题之前的全部块）搬到 `target_block` 标题所属整节之前或之后。
    /// 目标落在源章节内部（自己或自己的子标题）时拒绝移动。
    pub fn move_outline_section(
        &mut self,
        src_block: usize,
        target_block: usize,
        after: bool,
    ) -> Option<SectionMove> {
        let outline = self.outline();
        let si = outline.iter().position(|it| it.block == src_block)?;
        let ti = outline.iter().position(|it| it.block == target_block)?;
        if si == ti {
            return None;
        }
        let section_end = |oi: usize| -> usize {
            let lv = outline[oi].level;
            outline[oi + 1..]
                .iter()
                .find(|it| it.level <= lv)
                .map(|it| it.block)
                .unwrap_or(self.blocks.len())
        };
        let src_end = section_end(si);
        // 目标在源章节内部（源标题自己或它的子标题）：不能把章节搬进自己里面。
        if target_block >= src_block && target_block < src_end {
            return None;
        }
        let dest = if after { section_end(ti) } else { target_block };
        let new_start = self.move_block_range(src_block, src_end, dest)?;
        Some(SectionMove {
            old_start: src_block,
            old_end: src_end,
            new_start,
            dest,
        })
    }
}

/// 收集块中的顶层行内节点，供搜索/双链提取使用。
pub fn block_inlines(b: &Block) -> Vec<&Inline> {
    match b {
        Block::Heading { content, .. }
        | Block::Paragraph { content, .. }
        | Block::Quote { content, .. }
        | Block::Footnote { content, .. } => content.iter().collect(),
        Block::List { items, .. } => items.iter().flat_map(|i| i.content.iter()).collect(),
        Block::Table { head, rows, .. } | Block::LiveTable { head, rows, .. } => {
            let mut v: Vec<&Inline> = head.iter().flatten().collect();
            for row in rows {
                v.extend(row.iter().flatten());
            }
            v
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// mmap 打开必须与接管字符串打开逐块等价，且不丢源码、不改变统计。
    #[test]
    fn open_path_matches_open() {
        let mut src = String::new();
        for i in 0..80_000 {
            src.push_str(&format!(
                "## 第 {i} 节\n\n段落 **粗体** 与 $x$ 和 [链接](http://x)。\n\n"
            ));
        }
        let dir = std::env::temp_dir().join(format!("markd-mmap-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("doc.md");
        std::fs::write(&path, &src).unwrap();

        let from_text = Document::open(src.clone(), Some(path.clone()));
        let from_mmap = Document::open_path(&path).unwrap();
        assert_eq!(from_mmap.blocks.len(), from_text.blocks.len());
        assert_eq!(from_mmap.stats(), from_text.stats());
        assert_eq!(from_mmap.source(), src);
        assert!(
            from_mmap.blocks.iter().any(|b| b.needs_inline()),
            "大文档应走共享源码路径"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 自动保存最终落到 Document::save：写盘后必须清掉脏标记，
    /// 否则每次检查都会重复写同一个文件。
    #[test]
    fn save_writes_file_and_clears_dirty() {
        let dir = std::env::temp_dir().join(format!("markd-save-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("doc.md");
        let mut d = Document::new("# 标题", Some(file.clone()));
        d.record();
        d.edit_block(0, "# 改过");
        assert!(d.dirty);
        d.save().unwrap();
        assert!(!d.dirty, "保存后应清掉脏标记");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# 改过");
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".markd-tmp-"))
            .collect();
        assert!(leftovers.is_empty(), "保存成功后不应残留临时文件");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 未命名文档没有路径：save() 是空操作，脏状态必须保留（等用户选路径）。
    #[test]
    fn save_without_path_keeps_dirty() {
        let mut d = Document::new("# 标题", None);
        d.record();
        d.edit_block(0, "# 改过");
        assert!(d.save().is_ok());
        assert!(d.dirty, "没有路径时不该清掉脏标记");
    }

    #[test]
    fn edit_and_undo() {
        let mut d = Document::new("# 标题\n\n正文", None);
        d.record();
        d.edit_block(0, "## 新标题");
        assert!(d.source().starts_with("## 新标题"));
        assert!(d.dirty);
        assert!(d.undo());
        assert!(d.source().starts_with("# 标题"));
        assert!(d.redo());
        assert!(d.source().starts_with("## 新标题"));
    }

    #[test]
    fn outline_and_stats() {
        let d = Document::new("# 一\n\n## 二\n\n中文正文 abc", None);
        let o = d.outline();
        assert_eq!(o.len(), 2);
        assert_eq!(o[1].level, 2);
        let s = d.stats();
        assert!(s.cjk >= 4);
        assert!(s.words > 0);
        assert_eq!(d.title(), "一");
    }

    /// 参考实现：把每块正文拼成全串再数（优化前 `stats()` 就是这么做）。
    impl Document {
        fn ensure_inline_for_test(&mut self) {
            for i in 0..self.blocks.len() {
                self.ensure_inline(i);
            }
        }
    }

    fn stats_reference(doc: &Document) -> Stats {
        let src = doc
            .blocks
            .iter()
            .map(|b| b.plain())
            .collect::<Vec<_>>()
            .join(" ");
        let chars = src.chars().filter(|c| !c.is_whitespace()).count();
        let cjk = src.chars().filter(|c| is_cjk(*c)).count();
        let words = src.split_whitespace().count() + cjk;
        let lines = doc.source().split('\n').count();
        Stats {
            words,
            chars,
            cjk,
            lines,
            reading_min: ((words as f32 / 300.0).ceil() as usize).max(1),
        }
    }

    /// `stats()` 现在只沿「每块统计量」求和，不再复制全文。
    /// 因此每一步块级改动之后都必须与全量扫描逐字段相等：
    /// 漏同步统计表不会崩，只会把字数悄悄算错，只能靠这条断言兜住。
    #[test]
    fn stats_match_full_scan_after_every_edit() {
        let text = "# 标题\n\n中文正文 abc\n\n> 引用 **加粗**\n\n- 列表项\n\n- 续行甲\n  续行乙\n\n```rust\nfn f() {}\n```";
        let mut d = Document::new(text, None);
        let para = d
            .blocks
            .iter()
            .position(|b| b.source().contains("中文正文"))
            .expect("样例里要有正文段落");
        let check = |d: &Document, step: &str| {
            assert_eq!(
                d.stats(),
                stats_reference(d),
                "{step} 之后统计量与全量扫描不一致"
            );
        };
        check(&d, "打开");
        d.record();
        d.edit_block(para, "中文正文 abc def 又加了一句");
        check(&d, "改段落");
        d.record();
        d.insert_block_after(para, "新插入的一段，中文若干。");
        check(&d, "插块");
        d.record();
        let last = d.blocks.len() - 1;
        d.remove_block(last);
        check(&d, "删末块");
        d.record();
        d.edit_block(0, "");
        check(&d, "清空首块");
        d.record();
        d.set_source("整篇替换\n\n- 甲\n\n- 乙");
        check(&d, "整篇替换");
        assert!(d.undo());
        check(&d, "撤销整篇替换");
        assert!(d.redo());
        check(&d, "重做整篇替换");
        // 粘贴带空行：一块解析出多块，走全文重解析那条回退路径
        let head = d.blocks.len() - 1;
        d.record();
        d.edit_block(head, "甲\n\n乙");
        check(&d, "粘贴出多块");
        assert!(d.undo());
        check(&d, "撤销粘贴");
    }

    /// 源码模式的区间增量替换：不改变其它块，结果与「整篇按新源码重解析」一致，
    /// 并且能正常撤销。覆盖行内输入、新增空行、跨块删除和中文多字节。
    #[test]
    fn replace_source_range_matches_full_reparse() {
        let text = "# 标题\n\n第一段中文 **粗体** 与 `code`。\n\n> 引用\n\n- 列表项\n\n```rust\nfn f() {}\n```\n\n---\n\n末段";
        let cases: &[(&str, &str)] = &[
            ("第一段中文", "第一段中文增补"),
            ("\n\n> 引用", "\n\n> 引用第二行"),
            ("\n\n```rust", "\n\n\n```rust"),
            ("- 列表项", ""),
            ("**粗体**", "**更粗**"),
            ("末段", "末段\n\n新段落"),
        ];
        for (from, to) in cases {
            let mut d = Document::new(text, None);
            let before = d.source();
            let start = before.find(from).expect("要找到替换片段");
            let end = start + from.len();
            let expected = {
                let mut s = before.clone();
                s.replace_range(start..end, to);
                s
            };
            d.replace_source_range(start, end, to);
            assert_eq!(d.source(), expected, "区间 {from:?} -> {to:?}");
            let mut full = Document::new(&expected, None);
            full.ensure_inline_for_test();
            d.ensure_inline_for_test();
            assert_eq!(d.blocks.len(), full.blocks.len(), "块数应与全文重解析一致");
            assert_eq!(d.stats(), stats_reference(&d), "统计量应与新源码一致");
            assert_eq!(d.stats(), full.stats());
        }
    }

    #[test]
    fn empty_document() {
        let d = Document::new("", None);
        assert!(d.blocks.is_empty() || d.blocks.len() == 1);
        assert_eq!(d.stats(), stats_reference(&d));
    }

    #[test]
    fn insert_block() {
        let mut d = Document::new("A\n\nB", None);
        d.insert_block_after(0, "新块");
        assert!(d.source().contains("新块"));
    }

    /// 撤销按 `record()` 边界整组回退：连续输入被节流切成一段，
    /// 一次 Ctrl+Z 撤掉一整段，而不是一个字一个字撤。
    #[test]
    fn undo_rolls_back_whole_record_group() {
        let mut d = Document::new("A\n\nB\n\nC", None);
        d.record();
        d.edit_block(0, "A1");
        d.record();
        d.edit_block(0, "A2");
        d.record();
        d.edit_block(4, "C1");
        assert_eq!(d.undo_depth(), 2, "最后一段还没闭合，栈里只有前两段");

        assert!(d.undo());
        assert_eq!(d.source(), "A2\n\nB\n\nC");
        assert!(d.undo());
        assert_eq!(d.source(), "A1\n\nB\n\nC");
        assert!(d.undo());
        assert_eq!(d.source(), "A\n\nB\n\nC");
        assert!(!d.undo(), "撤到最初状态之后没有可撤的了");

        assert!(d.redo());
        assert_eq!(d.source(), "A1\n\nB\n\nC");
        assert!(d.redo());
        assert!(d.redo());
        assert_eq!(d.source(), "A2\n\nB\n\nC1");
        assert!(!d.redo());
    }

    /// 一组里既有删块又有插入时，回放必须逆序，否则下标会互相踩。
    /// 这里不手算下标（空行也是块），只要求「撤干净 == 原文、重做完 == 改后」。
    #[test]
    fn undo_replays_mixed_ops_in_reverse_order() {
        let mut d = Document::new("A\n\nB\n\nC\n\nD", None);
        let orig = d.source();
        d.record();
        d.remove_block(2);
        d.insert_block_after(0, "新");
        d.remove_block(1);
        let edited = d.source();
        assert_ne!(edited, orig, "这三步应该真的改动了文档");
        d.record();

        assert!(d.undo());
        assert_eq!(d.source(), orig, "一组多步必须整组精确回退");
        assert!(d.redo());
        assert_eq!(d.source(), edited, "重做必须精确复原");
    }

    /// 删空一个块走的是「原地换成空块」，撤销必须把原文一字不差放回去。
    #[test]
    fn undo_restores_emptied_block() {
        let mut d = Document::new("# 标题\n\n正文", None);
        d.record();
        d.edit_block(0, "");
        d.record();
        assert!(d.undo());
        assert_eq!(d.source(), "# 标题\n\n正文");
        assert!(d.redo());
        assert_eq!(d.source(), "\n\n正文", "重做应回到「标题被清空」的状态");
    }

    /// 整篇替换（源码模式落盘、导入）记录成 Full，同样能精确往返。
    #[test]
    fn undo_covers_full_replace() {
        let mut d = Document::new("旧\n\n内容", None);
        d.record();
        d.set_source("# 新\n\n内容\n\n- 项");
        assert_eq!(d.blocks.len(), 5);
        assert!(d.undo());
        assert_eq!(d.source(), "旧\n\n内容");
        assert!(d.redo());
        assert_eq!(d.source(), "# 新\n\n内容\n\n- 项");
    }

    /// 源码模式在长文档中间敲一个字：撤销记录必须只留改动的那一块。
    /// 旧实现每敲一个字存两份整篇（1000 万字 = 37MB/键），撤销栈 200 组上限下
    /// 能吃到 7GB；压成 Splice 后与文档大小无关，且撤销/重做仍逐字节还原。
    #[test]
    fn set_source_in_the_middle_records_a_splice() {
        let text = (0..600)
            .map(|i| format!("这是第 {i} 段正文，用来撑起一篇不小的文档。\n\n"))
            .collect::<String>();
        let mut d = Document::new(&text, None);
        d.record();
        let base = d.undo_bytes();
        // 在第 300 段中间插两个字（块数不变，只动一块）。
        let at = text.find("这是第 300 段").unwrap() + 6;
        let edited = format!("{}插入{}", &text[..at], &text[at..]);
        d.set_source(&edited);
        assert!(
            d.undo_bytes() - base < text.len() / 4,
            "撤销记录该只含改动块：实际新增 {} 字节，全文才 {} 字节",
            d.undo_bytes() - base,
            text.len()
        );
        assert!(d.undo());
        assert_eq!(d.source(), text, "撤销应逐字节还原全文");
        assert!(d.redo());
        assert_eq!(d.source(), edited, "重做同样精确");
        // 每段之间那个空行也是块：600 段 = 600 段落块 + 601 空块。
        assert_eq!(d.blocks.len(), 1201, "中间插字不该改变块数");
    }

    /// 差异摊到整篇（导入、整篇重排）压不出小区间，仍走全量记录。
    #[test]
    fn whole_document_replacement_still_records_full() {
        let mut d = Document::new("甲\n\n乙\n\n丙", None);
        d.record();
        d.set_source("# 一\n\n# 二\n\n# 三\n\n# 四");
        assert!(d.undo());
        assert_eq!(d.source(), "甲\n\n乙\n\n丙");
    }

    /// 撤销栈按「编辑量」增长，不按「文档大小」增长：
    /// 这是 1000 万字能撤销的历史前提（旧实现每步复制整篇）。
    #[test]
    fn undo_stack_scales_with_edits_not_document() {
        let text = (0..400)
            .map(|i| format!("这是第 {i} 段正文，用来撑起一篇不小的文档。\n\n"))
            .collect::<String>();
        let mut d = Document::new(&text, None);
        let doc_bytes = d.source().len();
        d.record();
        for k in 0..20 {
            d.edit_block(k * 7, &format!("改过的第 {k} 段，内容比原来短。"));
            d.record();
        }
        assert_eq!(d.undo_depth(), 20);
        assert!(
            d.undo_bytes() < doc_bytes / 4,
            "20 步编辑的栈 {} 字节，接近整篇 {doc_bytes} 字节，说明还在复制全文",
            d.undo_bytes()
        );
        // 20 步一次撤干净，逐字比对原文。
        for _ in 0..20 {
            assert!(d.undo());
        }
        assert_eq!(d.source(), text);
    }

    /// 没有实际编辑时不留空组：否则 Ctrl+Z 会出现「按了没反应」。
    #[test]
    fn record_without_edit_leaves_no_empty_group() {
        let mut d = Document::new("A\n\nB", None);
        d.record();
        d.record();
        d.record();
        assert_eq!(d.undo_depth(), 0);
        d.edit_block(0, "A2");
        d.record();
        assert_eq!(d.undo_depth(), 1);
        assert!(d.undo());
        assert_eq!(d.source(), "A\n\nB");
    }

    /// 写了个一模一样的内容（拖图片宽度又拖回原值、重复落盘）必须整条跳过：
    /// 不置脏、不进撤销栈。否则一次拖动攒几十步「按了没反应」的撤销。
    #[test]
    fn no_op_edit_records_nothing() {
        let mut d = Document::new("![a](x.png \"{width=300}\")", None);
        let src = d.blocks[0].source().to_string();
        d.edit_block(0, &src);
        assert!(!d.dirty, "内容没变不该置脏");
        d.record();
        assert_eq!(d.undo_depth(), 0, "内容没变不该留下撤销步");

        // 已经是空块再写空，同样不留步
        let mut d = Document::new("\n\n正文", None);
        d.record();
        d.edit_block(0, "");
        assert_eq!(d.undo_depth(), 0);
    }

    /// 归一化只发生在解析器真正改写源码的场景（代码块围栏重建等）；
    /// 段落的首尾空格是内容的一部分，写回相同规范源码才算没变。
    /// 这里锁住「同一块反复写回自己的规范源码 = 无操作」，拖动图片宽度就走这条。
    #[test]
    fn rewriting_canonical_source_is_not_an_edit() {
        let mut d = Document::new("段落文字\n\n- 列表项\n\n> 引用\n\n```\n代码\n```", None);
        for _ in 0..30 {
            for i in 0..d.blocks.len() {
                let src = d.blocks[i].source().to_string();
                d.edit_block(i, &src);
            }
        }
        assert!(!d.dirty, "反复写回规范源码不该把文档标脏");
        d.record();
        assert_eq!(d.undo_depth(), 0, "30 轮无变化写入不该留下撤销步");
    }

    #[test]
    fn live_table_markdown_roundtrip_and_downgrade() {
        let md = "| 名称 | 工时 |\n| :--- | ---: |\n| A | 8 |\n| B | 5 |\n^ live-table template=task source=inline refresh=manual";
        let mut d = Document::new(md, None);
        assert!(matches!(
            d.blocks.iter().find(|b| matches!(b, Block::LiveTable { .. })),
            Some(Block::LiveTable { source, meta, rows, .. })
                if rows.len() == 2
                    && source.as_str() == md
                    && meta == "^ live-table template=task source=inline refresh=manual"
        ));
        assert_eq!(d.source().trim_end(), md);

        // 删除 ^ 行：该块降级为普通表格。
        let idx = d
            .blocks
            .iter()
            .position(|b| matches!(b, Block::LiveTable { .. }))
            .unwrap();
        d.record();
        d.edit_block(
            idx,
            "| 名称 | 工时 |\n| :--- | ---: |\n| A | 8 |\n| B | 5 |",
        );
        assert!(
            matches!(d.blocks.get(idx), Some(Block::Table { rows, .. }) if rows.len() == 2),
            "{:?}",
            d.blocks.get(idx)
        );
        assert!(d.undo());
        assert!(matches!(d.blocks.get(idx), Some(Block::LiveTable { .. })));
    }

    #[test]
    fn move_outline_section_moves_whole_chapter_and_undo_in_one_step() {
        let src = "# A\n\nA 正文\n\n## A1\n\nA1 正文\n\n# B\n\nB 正文\n\n# C\n\nC 正文";
        let mut d = Document::new(src, None);
        let before = d.source();
        let outline = d.outline();
        let a = outline.iter().find(|it| it.title == "A").unwrap().block;
        let a1 = outline.iter().find(|it| it.title == "A1").unwrap().block;
        let b = outline.iter().find(|it| it.title == "B").unwrap().block;
        let c = outline.iter().find(|it| it.title == "C").unwrap().block;

        // 把「A」整节（含正文与子章节 A1）拖到「C」整节之后。
        let mv = d.move_outline_section(a, c, true).expect("应允许章节后移");
        assert_eq!(mv.map_index(a), mv.new_start);
        assert_eq!(
            mv.map_index(a1),
            mv.new_start + (a1 - a),
            "子标题下标应跟着章节平移"
        );
        let after = d.source();
        let pos = |needle: &str| {
            after
                .find(needle)
                .unwrap_or_else(|| panic!("缺少 {needle}: {after}"))
        };
        assert!(
            pos("# B") < pos("# C") && pos("# C") < pos("# A") && pos("# A") < pos("## A1"),
            "{after}"
        );
        assert!(
            pos("## A1") < pos("A1 正文"),
            "子章节正文要跟着标题一起搬：{after}"
        );
        // A 正文在 A 标题之后、A1 之前。
        assert!(
            pos("# A") < pos("A 正文") && pos("A 正文") < pos("## A1"),
            "{after}"
        );
        assert_eq!(after.matches("A1 正文").count(), 1, "内容不能丢失或重复");

        // 一刀撤销回到原样，一刀重做再次搬走。
        assert!(d.undo());
        assert_eq!(d.source(), before);
        assert!(d.redo());
        assert_eq!(d.source(), after);
        assert!(d.undo());

        // 此时 A 仍包含子章节 A1：不能把 A 拖进自己的子章节；原地前后放置是无操作。
        assert!(d.move_outline_section(a, a1, true).is_none());
        assert!(d.move_outline_section(a, a, false).is_none());
        assert!(d.move_outline_section(a, a1, false).is_none());

        // 把子章节「## A1」单独拖到「B」整节之后（跨出父章节）。
        let mv2 = d
            .move_outline_section(a1, b, true)
            .expect("子章节应能拖到别的章节后面");
        let after2 = d.source();
        let p2 = |needle: &str| after2.find(needle).unwrap();
        assert!(
            p2("# A") < p2("A 正文") && p2("# B") < p2("## A1") && p2("## A1") < p2("# C"),
            "{after2}"
        );
        assert!(
            mv2.map_index(a1) > mv2.map_index(b),
            "A1 移动后下标应在 B 之后：{} vs {}",
            mv2.map_index(a1),
            mv2.map_index(b)
        );

        let outline2 = d.outline();
        let b2 = outline2.iter().find(|it| it.title == "B").unwrap().block;
        let a2 = outline2.iter().find(|it| it.title == "A").unwrap().block;
        // 现在的顺序是 A → B（A1 以二级标题跟在 B 后，归入 B 的章节）：
        // A 放到 B 前、B 放到 A 后都已经成立的相对顺序，应是 no-op。
        assert!(d.move_outline_section(b2, a2, true).is_none());
        assert!(d.move_outline_section(a2, b2, false).is_none());
    }

    /// 撤销之后再打新字，重做历史必须作废（与旧实现一致）。
    #[test]
    fn new_edit_clears_redo() {
        let mut d = Document::new("A\n\nB", None);
        d.record();
        d.edit_block(0, "A2");
        d.record();
        assert!(d.undo());
        assert_eq!(d.source(), "A\n\nB");
        // 块下标：[A, 空行, B]，改最后一块。
        d.edit_block(2, "B2");
        assert!(!d.redo(), "已有新编辑，重做链应断开");
        assert_eq!(d.source(), "A\n\nB2");
    }
    #[test]
    fn block_ids_unique_past_small_serial_rollover() {
        use std::collections::HashSet;
        // 批量生成超过两位 base36 的序号也不能截断回绕（大文档块 ID 必须唯一）。
        let ids = make_block_ids(5000);
        assert_eq!(ids.len(), 5000);
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 5000);
        assert!(ids.iter().all(|id| id.starts_with("blk-")));
        assert!(ids.iter().all(|id| {
            id.chars()
                .skip(4)
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        }));
    }

    #[test]
    fn block_ids_unique_follow_edits_moves_and_undo() {
        use std::collections::HashSet;
        let mut d = Document::new("# 标题\n\n第一段\n\n第二段", None);
        assert_eq!(d.block_ids.len(), d.blocks.len());
        let mut seen = HashSet::new();
        for id in &d.block_ids {
            assert!(id.starts_with("blk-"), "块 ID 前缀不对: {id}");
            assert!(
                id.chars()
                    .skip(4)
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
                "块 ID 只能是小写字母数字: {id}"
            );
            assert!(seen.insert(id.clone()), "块 ID 重复: {id}");
        }

        // 改字保留原块 ID。
        let id_title = d.block_id(0).to_string();
        let id_p1 = d.block_id(2).to_string();
        d.record();
        d.edit_block(0, "# 新标题");
        assert_eq!(d.block_id(0), id_title);
        assert_eq!(d.block_ids.len(), d.blocks.len());

        // 插入新块：新 ID 唯一，原块 ID 后移不动。
        d.record();
        d.insert_block_before(0, "开头");
        assert_ne!(d.block_id(0), id_title);
        assert_eq!(d.block_id(1), id_title);
        assert_eq!(d.block_id(3), id_p1);
        assert_eq!(d.block_ids.len(), d.blocks.len());
        assert_eq!(
            d.block_ids.iter().collect::<HashSet<_>>().len(),
            d.block_ids.len()
        );

        // 块移动：ID 跟着块走；撤销后块与 ID 一起还原。
        d.record();
        let new_idx = d.move_block_range(3, 4, 6).expect("段落应可移动到文末");
        assert_eq!(new_idx, 5);
        assert_eq!(d.block_id(5), id_p1, "移动后块 ID 必须跟着块搬走");
        assert_eq!(d.blocks[5].plain().trim(), "第一段");
        d.undo();
        assert_eq!(d.block_id(3), id_p1, "撤销移动后块 ID 应回到原位");
        assert_eq!(d.blocks[3].plain().trim(), "第一段");
        assert_eq!(d.block_ids.len(), d.blocks.len());

        // 删除 / 重做后长度与唯一性不变量仍成立。
        d.record();
        d.remove_block(0);
        assert_eq!(d.block_ids.len(), d.blocks.len());
        assert_eq!(
            d.block_ids.iter().collect::<HashSet<_>>().len(),
            d.block_ids.len()
        );
        d.undo();
        assert_eq!(d.block_ids.len(), d.blocks.len());
        assert_eq!(d.block_id(3), id_p1);
    }
    #[test]
    fn rollback_pending_restores_source_without_undo_entry() {
        let mut d = Document::new("# 标题\n\n原文内容", None);
        d.record();
        let before_depth = d.undo_depth();
        let src = d.source();
        let start = src.find("原文内容").unwrap();
        // 模拟流式写入：删旧 + 逐段插入，全部先进入 pending，不闭合撤销组。
        assert!(d.replace_source_range(start, start + "原文内容".len(), ""));
        assert!(d.replace_source_range(start, start, "新"));
        assert!(d.replace_source_range(start + "新".len(), start + "新".len(), "内容"));
        assert_ne!(d.source(), src);
        d.rollback_pending();
        assert_eq!(d.source(), src, "取消流式写入应回滚到写入前");
        assert_eq!(d.undo_depth(), before_depth, "取消不应留下撤销记录");
        assert!(!d.undo(), "撤销栈里不应多出空组");
    }

    #[test]
    fn streaming_edits_commit_as_single_undo_group() {
        let mut d = Document::new("# 标题\n\n原文内容", None);
        d.record();
        let before_depth = d.undo_depth();
        let src = d.source();
        let start = src.find("原文内容").unwrap();
        assert!(d.replace_source_range(start, start + "原文内容".len(), ""));
        assert!(d.replace_source_range(start, start, "新"));
        assert!(d.replace_source_range(start + "新".len(), start + "新".len(), "内容"));
        d.record();
        assert_eq!(
            d.undo_depth(),
            before_depth + 1,
            "整段流式写入应只记一步撤销"
        );
        let committed = d.source();
        assert!(d.undo());
        assert_eq!(d.source(), src, "一次撤销恢复写入前");
        assert!(d.redo());
        assert_eq!(d.source(), committed);
    }
}
