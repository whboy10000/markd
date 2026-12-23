//! 「折叠正文」总览模式：只保留 H1–H6 标题显示，正文块带动态展开/收起效果。
//!
//! 与 `folds.rs`（代码块 / Mermaid 折叠并持久化到 `~/.markd/folds.json`）完全独立：
//! - 不删除任何文档内容，不改 Markdown 源码，也不影响大纲侧栏的折叠态；
//! - 只通过 `BlockLayout` 的折叠高度覆盖层改变各块在编辑区里的视觉推进高度；
//! - 章节口径与参考页 `collectHeadingSection` 一致：从标题向后收集，直到遇到
//!   级别 `<=` 当前标题的标题（子标题属于本章内容的一部分）。

use super::*;

/// 参考页 CSS 关键帧时长（250ms）与错峰延迟（每块 4ms，上限 90ms）。
pub const FOLD_DURATION: f32 = 0.25;
pub const FOLD_STAGGER: f32 = 0.004;
pub const FOLD_STAGGER_MAX: f32 = 0.09;
pub const FOLD_SETTLE: f32 = 0.045;

pub fn heading_level(b: &Block) -> Option<usize> {
    match b {
        Block::Heading { level, .. } => Some(*level as usize),
        _ => None,
    }
}

pub fn is_heading(b: &Block) -> bool {
    matches!(b, Block::Heading { .. })
}

/// 收集标题 `h` 所属章节：`(含 h 与各级子标题在内的标题下标, 范围内非标题块下标, 下一个同级或更高级标题下标或 len)`。
pub fn section_of(blocks: &[Block], h: usize) -> (Vec<usize>, Vec<usize>, usize) {
    if h >= blocks.len() {
        return (Vec::new(), Vec::new(), blocks.len());
    }
    let Some(level) = heading_level(&blocks[h]) else {
        return (Vec::new(), Vec::new(), h);
    };
    let mut headings = vec![h];
    let mut body = Vec::new();
    let mut i = h + 1;
    while i < blocks.len() {
        if let Some(l) = heading_level(&blocks[i]) {
            if l <= level {
                break;
            }
            headings.push(i);
        } else {
            body.push(i);
        }
        i += 1;
    }
    (headings, body, i)
}

/// CSS `cubic-bezier(.22, 1, .36, 1)`（与参考网页折叠/展开缓动曲线完全一致）。
fn ease_out_expo_bezier(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (x1, y1, x2, y2) = (0.22_f64, 1.0_f64, 0.36_f64, 1.0_f64);
    let cx =
        |t: f64| 3.0 * (1.0 - t).powi(2) * t * x1 + 3.0 * (1.0 - t) * t.powi(2) * x2 + t * t * t;
    let cy =
        |t: f64| 3.0 * (1.0 - t).powi(2) * t * y1 + 3.0 * (1.0 - t) * t.powi(2) * y2 + t * t * t;
    let mut t = x as f64;
    for _ in 0..6 {
        let err = cx(t) - x as f64;
        if err.abs() < 1e-6 {
            return cy(t) as f32;
        }
        let dt = 1e-6;
        let deriv = (cx((t + dt).min(1.0)) - cx((t - dt).max(0.0))) / (2.0 * dt);
        if deriv.abs() < 1e-6 {
            break;
        }
        t = (t - err / deriv).clamp(0.0, 1.0);
    }
    cy(t) as f32
}

fn stagger_for_pos(pos: usize) -> f32 {
    (pos as f32 * FOLD_STAGGER).min(FOLD_STAGGER_MAX)
}

fn fold_total_time(body_count: usize) -> f64 {
    (FOLD_DURATION + stagger_for_pos(body_count.saturating_sub(1)) + FOLD_SETTLE) as f64
}

struct GlobalFoldAnim {
    closing: bool,
    start: f64,
    total: f64,
}

#[derive(Clone, Copy)]
struct BlockAnim {
    from_p: f32,
    to_p: f32,
    start: f64,
    delay: f32,
}

/// 每个标签页独立持有（挂在 `EditorState` 上，随标签页切换各自保留）。
#[derive(Default)]
pub struct BodyFold {
    /// 是否处于「折叠正文」总览态：驱动工具条按钮「折叠正文 ↔ 展开正文」与激活态。
    pub titles_only: bool,
    /// 当前目标为展开的 非标题块（对应参考页 `.fold-open` 类）下标集合（每块 O(1) 查询目标开合度）。
    open_blocks: HashSet<usize>,
    /// 视觉处于展开高亮（对应参考页 `.section-open`）的标题集合（含子标题）。
    open_headings_view: HashSet<usize>,
    /// 单章节展开/收起的进行中动画。
    block_anims: HashMap<usize, BlockAnim>,
    /// 全局「折叠正文 / 展开正文」过渡动画。
    global_anim: Option<GlobalFoldAnim>,
    /// 需要在下一帧开头全量刷新一次 `BlockLayout` 折叠覆盖高度（点击切换当帧置 true）。
    layout_dirty: bool,
    /// 当前是否已向 `BlockLayout` 写入过覆盖值（用于彻底展开后一次性清除）。
    overrides_active: bool,
}

impl BodyFold {
    pub fn is_section_open_view(&self, idx: usize) -> bool {
        self.open_headings_view.contains(&idx)
    }

    pub fn is_animating(&self) -> bool {
        self.global_anim.is_some() || !self.block_anims.is_empty()
    }

    /// 文档结构在折叠态下发生变化（如外部快捷键插入/撤销）：重置单章展开索引，
    /// 避免标题下标漂移后指向错误的章节，下次展开仍从干净的标题总览开始。
    pub fn invalidate_structure(&mut self) {
        if self.titles_only || self.is_animating() {
            self.open_blocks.clear();
            self.open_headings_view.clear();
            self.block_anims.clear();
            self.layout_dirty = true;
        }
    }

    /// 工具条「折叠正文 / 展开正文」点击：切换整篇标题总览态。
    pub fn toggle_global(&mut self, blocks: &[Block], now: f64) {
        self.titles_only = !self.titles_only;
        self.open_blocks.clear();
        self.open_headings_view.clear();
        self.block_anims.clear();
        let body_count = blocks.iter().filter(|b| !is_heading(b)).count();
        self.global_anim = Some(GlobalFoldAnim {
            closing: self.titles_only,
            start: now,
            total: fold_total_time(body_count),
        });
        self.layout_dirty = true;
    }

    /// 折叠态下点击某个标题：展开或收起这一节（子标题范围同参考页 `collectHeadingSection`），带动画。
    /// 与参考页 `toggleInlineSection` 口径一致：
    /// - `willOpen` 由该标题当前的 `.section-open`（`open_headings_view`）决定，因此父节展开后再点子标题会收起子节正文而不影响父节直属正文；
    /// - 展开给本章所有非标题块加 `fold-open`、所有子标题加 `section-open`；收起移除本章所有非标题块的 `fold-open` 与本章标题的 `section-open`。
    pub fn toggle_section(&mut self, h: usize, blocks: &[Block], now: f64) -> bool {
        if !self.titles_only || self.global_anim.is_some() || h >= blocks.len() {
            return false;
        }
        if heading_level(&blocks[h]).is_none() {
            return false;
        }
        let (headings, body_blocks, _) = section_of(blocks, h);
        if body_blocks.is_empty() {
            return false;
        }
        let will_open = !self.open_headings_view.contains(&h);
        // 先取改动前的当前开合度，中途反向点击也不会跳变。
        let from_ps: Vec<f32> = body_blocks.iter().map(|&i| self.progress(i, now)).collect();

        for &rh in &headings {
            if will_open {
                self.open_headings_view.insert(rh);
            } else {
                self.open_headings_view.remove(&rh);
            }
        }
        for &b in &body_blocks {
            if will_open {
                self.open_blocks.insert(b);
            } else {
                self.open_blocks.remove(&b);
            }
        }

        for (k, &i) in body_blocks.iter().enumerate() {
            let to_p = if self.open_blocks.contains(&i) {
                1.0
            } else {
                0.0
            };
            self.block_anims.insert(
                i,
                BlockAnim {
                    from_p: from_ps[k],
                    to_p,
                    start: now,
                    delay: stagger_for_pos(k),
                },
            );
        }
        self.layout_dirty = true;
        true
    }

    /// 非标题块在 `now` 时刻的开合进度 `0..=1`（标题恒为 1）。纯函数、O(1) 查询。
    pub fn progress(&self, idx: usize, now: f64) -> f32 {
        if let Some(ga) = &self.global_anim {
            let delay = stagger_for_pos(idx);
            let t = (((now - ga.start) as f32 - delay) / FOLD_DURATION).clamp(0.0, 1.0);
            let e = ease_out_expo_bezier(t);
            return if ga.closing { 1.0 - e } else { e };
        }
        let target = if !self.titles_only || self.open_blocks.contains(&idx) {
            1.0
        } else {
            0.0
        };
        if let Some(ba) = self.block_anims.get(&idx) {
            let t = (now - ba.start) as f32 - ba.delay;
            if t >= FOLD_DURATION {
                return ba.to_p;
            }
            if t <= 0.0 {
                return ba.from_p;
            }
            let e = ease_out_expo_bezier(t / FOLD_DURATION);
            return ba.from_p + (ba.to_p - ba.from_p) * e;
        }
        target
    }

    /// 推进内部动画生命周期。返回 `true` 表示动画仍在进行，调用方应 `ctx.request_repaint()`。
    pub fn tick(&mut self, now: f64) -> bool {
        self.block_anims
            .retain(|_, ba| (now - ba.start) as f32 - ba.delay < FOLD_DURATION);
        if let Some(ga) = &self.global_anim
            && now >= ga.start + ga.total
        {
            self.global_anim = None;
        }
        self.is_animating()
    }

    /// 每帧在计算 `total_height` / `visible_range` 之前调用：
    /// 点击切换那一帧把所有非标题块的当前动画目标覆盖写入段树（一次 O(n)），
    /// 保证整篇滚动总高与首屏可见块区间立刻正确，视口外折叠块不再占兜底高度留白。
    pub fn pre_layout_sync_active(
        &mut self,
        blocks: &[Block],
        layout: &mut BlockLayout,
        now: f64,
    ) -> bool {
        let animating = self.tick(now);
        if !self.titles_only && !animating {
            if self.overrides_active {
                layout.clear_fold_overrides();
                self.overrides_active = false;
            }
            self.layout_dirty = false;
            return false;
        }
        self.overrides_active = true;
        if self.layout_dirty {
            let mut values: Vec<Option<f32>> = Vec::with_capacity(blocks.len());
            for (i, b) in blocks.iter().enumerate() {
                if is_heading(b) {
                    values.push(None);
                } else {
                    let nh = layout.natural_height(i);
                    values.push(Some(nh * self.progress(i, now)));
                }
            }
            layout.rebuild_fold_overrides(&values);
            self.layout_dirty = false;
        }
        animating
    }

    /// 在拿到本帧可见块区间后、计算块顶坐标 `anchors` 前调用：把可见非标题块的覆盖高度
    /// 更新到当前动画进度（每帧只触及视口 ± 余量内的少量块，代价 O(可见块数 log n)）。
    pub fn sync_visible_overrides(
        &self,
        order: &[usize],
        blocks: &[Block],
        layout: &mut BlockLayout,
        now: f64,
    ) {
        if !self.overrides_active {
            return;
        }
        for &idx in order {
            if idx >= blocks.len() || is_heading(&blocks[idx]) {
                continue;
            }
            let p = self.progress(idx, now);
            if p >= 0.999 && self.global_anim.is_none() && !self.block_anims.contains_key(&idx) {
                layout.set_fold_override(idx, None);
            } else {
                let nh = layout.natural_height(idx);
                layout.set_fold_override(idx, Some(nh * p));
            }
        }
    }
}

/// 折叠总览态下标题卡片的视觉参数：圆角浅底 + 主题内描边 + 右侧 chevron。
/// 返回卡片矩形（供提前铺底与后续点击命中共用同一矩形）。
pub fn fold_card_rect(band: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(band.left(), band.top() + 1.0),
        egui::pos2(band.right(), (band.bottom() - 4.5).max(band.top() + 10.0)),
    )
}

/// 在标题文字之前调用，把卡片底色画到下层（避免半透明底叠在文字上发灰）。
pub fn paint_fold_card_bg(
    painter: &egui::Painter,
    card: egui::Rect,
    theme: &Theme,
    open: bool,
    hovered: bool,
) {
    let accent = theme.accent;
    let rgba = |a: u8| egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a);
    let (fill, stroke) = if open {
        (rgba(22), Some(egui::Stroke::new(1.0, rgba(44))))
    } else if hovered {
        (rgba(15), Some(egui::Stroke::new(1.0, rgba(28))))
    } else {
        (egui::Color32::TRANSPARENT, None)
    };
    if fill != egui::Color32::TRANSPARENT {
        painter.rect_filled(card, 9.0, fill);
    }
    if let Some(st) = stroke {
        painter.rect_stroke(card, 9.0, st, egui::StrokeKind::Inside);
    }
}

/// 画标题右侧的状态箭头：收起为 `⌄`、展开为 `⌃`，角度随 `open_frac` 平滑旋转 180°。
pub fn paint_fold_card_chevron(
    painter: &egui::Painter,
    card: egui::Rect,
    theme: &Theme,
    open_frac: f32,
    hovered: bool,
) {
    let cx = card.right() - 15.0;
    let cy = card.center().y;
    // 基础形状指向右（>）：旋转 π/2 指向正下（⌄），旋转 3π/2 指向正上（⌃）。
    let angle = std::f32::consts::FRAC_PI_2 + open_frac.clamp(0.0, 1.0) * std::f32::consts::PI;
    let (sin, cos) = angle.sin_cos();
    let rot = |dx: f32, dy: f32| -> egui::Pos2 {
        egui::pos2(cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
    };
    let p0 = rot(-3.6, -3.8);
    let p1 = rot(0.6, 0.0);
    let p2 = rot(-3.6, 3.8);
    let color = if open_frac > 0.5 || hovered {
        theme.accent
    } else {
        theme.dim.gamma_multiply(0.8)
    };
    let stroke = egui::Stroke::new(1.5, color);
    painter.line_segment([p0, p1], stroke);
    painter.line_segment([p1, p2], stroke);
}
