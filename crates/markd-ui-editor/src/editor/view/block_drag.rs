//! 块（Block）模型：隐藏 ID 的悬浮拖拽手柄、提示气泡、跟手 Ghost 卡片、
//! 落点指示线、拖动自动滚动、单击复制块引用、松手移动与一步撤销。
//!
//! 视觉与交互对齐参考网页 `markdown-toolbar.html` 的 `.blk-grip` / `.blk-tip` /
//! `.blk-ghost` / `.blk-drop-line` / `.blk-rail` / `.blk-drag-rail`：
//! - 悬停块时在正文左缘外侧显示六点手柄与竖向渐变导轨；
//! - 悬停手柄显示 `拖动排序 #blk-xxx 单击复制块引用` 气泡；
//! - 按下超过 5px 进入拖动：源块半透明、左侧源块导轨、跟手卡片与落点线；
//! - 靠近视口上下 76px 自动滚动；Esc 取消；松手后移动并闪一圈；
//! - 单击手柄（未拖动）复制 `[[文档标题#^blk-id]]` 并提示。

use super::super::*;
use crate::theme::ThemeKind;
use egui::{Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2};

const GRAB_THRESHOLD: f32 = 5.0;
const HOVER_LOST_SECS: f64 = 0.12;
const TIP_FADE_SECS: f64 = 0.14;
/// 左侧渐变导轨在块与块之间滑动的时间（与大纲/网页的丝滑缓动一致）。
const RAIL_MOVE_SECS: f64 = 0.22;
/// 导轨整体出现 / 消失的透明度过渡时间。
const RAIL_FADE_SECS: f64 = 0.14;
const GHOST_FADE_SECS: f64 = 0.12;
const FLASH_SECS: f64 = 1.0;
const AUTOSCROLL_EDGE: f32 = 76.0;

/// 块拖拽的跨帧状态（挂在 `EditorState.block_drag` 上）。
#[derive(Clone, Debug, Default)]
pub struct BlockDragState {
    /// 当前悬停块下标（手柄 / 悬停导轨属于它）。
    pub hover: Option<usize>,
    pub hover_shown_at: f64,
    pub hover_lost_at: Option<f64>,
    pub hover_mouse_y: f32,
    pub hover_grip: Option<Rect>,
    pub hover_rail: Option<Rect>,
    /// 左侧「+ / 六点手柄」的视觉动画：跨块切换时从旧块中心平滑滑到新块中心，
    /// 不再瞬间跳位或重新淡入。
    pub grip_anim: RailAnimState,
    /// 左侧渐变导轨的平滑动画（只负责视觉：跨块切换时从旧矩形滑到新矩形，
    /// 不再先消失再淡入，避免逐行点击时「闪一下」）。
    pub rail_anim: RailAnimState,
    pub tip_open: bool,
    pub tip_shown_at: f64,
    pub tip_rect: Option<Rect>,
    /// 当前拖拽。
    pub drag: Option<BlockDragActive>,
    /// 松手后源块 / 复制引用时闪一圈。
    pub flash: Option<BlockFlash>,
    pub last_scroll_offset: f32,
    pub last_viewport: Option<Rect>,
    pub doc_rev: u64,
    /// 本帧是否吞掉编辑区空白点击 / 右键（手柄点击、拖动过程与落点那一帧）。
    pub swallow_pointer: bool,
    pub guard: Option<Rect>,
    /// 按下「+」后一直保留到松开那一帧的指针保护，避免弹窗打开时底层块被误激活。
    pub plus_guard: Option<Rect>,
}

/// 左侧渐变导轨的跨帧动画状态。
#[derive(Clone, Debug, Default)]
pub struct RailAnimState {
    /// 本帧实际绘制的矩形（位移补间的插值结果）。
    pub rect: Option<Rect>,
    /// 上一次收到目标几何；用于识别悬停块是否切换。
    pub target: Option<Rect>,
    /// 位移补间：起点、终点、起始时间。
    pub move_from: Option<Rect>,
    pub move_to: Option<Rect>,
    pub move_started_at: f64,
    /// 透明度补间（出现 / 消失）。
    pub alpha: f32,
    pub alpha_from: f32,
    pub alpha_to: f32,
    pub alpha_started_at: f64,
}

impl RailAnimState {
    fn reset(&mut self) {
        *self = Self::default();
    }

    /// 推进一帧动画并返回是否仍需继续重绘。
    /// `target` 为 `None` 时淡出；换成新块时从当前显示矩形平滑滑向新矩形，
    /// 透明度保持连续，不会在点击切换的瞬间熄灭再亮起。
    fn advance(&mut self, target: Option<Rect>, now: f64) -> bool {
        let mut animating = false;

        // 1. 先推进上一帧的位移补间，得到本帧当前显示矩形。
        if let (Some(from), Some(to)) = (self.move_from, self.move_to) {
            let t = ((now - self.move_started_at) / RAIL_MOVE_SECS).clamp(0.0, 1.0);
            if t >= 1.0 {
                self.rect = Some(to);
                self.move_from = None;
                self.move_to = None;
            } else {
                self.rect = Some(lerp_rect(from, to, ease(t)));
                animating = true;
            }
        }

        // 2. 悬停目标切换：已有导轨时直接滑过去，绝不重置为「淡出 + 淡入」。
        if !option_rect_close(target, self.target) {
            self.target = target;
            match target {
                Some(next) => {
                    if let Some(cur) = self.rect {
                        if rect_close(cur, next) {
                            self.rect = Some(next);
                            self.move_from = None;
                            self.move_to = None;
                        } else {
                            self.move_from = Some(cur);
                            self.move_to = Some(next);
                            self.move_started_at = now;
                            animating = true;
                        }
                    } else {
                        self.rect = Some(next);
                        self.move_from = None;
                        self.move_to = None;
                    }
                    if self.alpha < 0.999 || self.alpha_to < 0.999 {
                        self.alpha_from = self.alpha;
                        self.alpha_to = 1.0;
                        self.alpha_started_at = now;
                        animating = true;
                    } else {
                        self.alpha_to = 1.0;
                    }
                }
                None => {
                    // 目标消失时就地淡出，不再继续滑向已经无效的旧目标。
                    self.move_from = None;
                    self.move_to = None;
                    if self.rect.is_some() && self.alpha > 0.001 {
                        self.alpha_from = self.alpha;
                        self.alpha_to = 0.0;
                        self.alpha_started_at = now;
                        animating = true;
                    } else {
                        self.reset();
                    }
                }
            }
        }

        // 3. 推进透明度补间；淡出结束才清空矩形。
        if self.alpha_from != self.alpha_to || (self.alpha - self.alpha_to).abs() > 0.001 {
            let t = ((now - self.alpha_started_at) / RAIL_FADE_SECS).clamp(0.0, 1.0);
            if t >= 1.0 {
                self.alpha = self.alpha_to;
                self.alpha_from = self.alpha_to;
                if self.alpha <= 0.001 {
                    self.reset();
                }
            } else {
                let e = ease(t);
                self.alpha = self.alpha_from + (self.alpha_to - self.alpha_from) * e;
                animating = true;
            }
        }
        animating
    }
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    Rect::from_min_max(
        Pos2::new(lerp(a.min.x, b.min.x), lerp(a.min.y, b.min.y)),
        Pos2::new(lerp(a.max.x, b.max.x), lerp(a.max.y, b.max.y)),
    )
}

fn rect_close(a: Rect, b: Rect) -> bool {
    (a.min.x - b.min.x).abs() <= 0.05
        && (a.min.y - b.min.y).abs() <= 0.05
        && (a.max.x - b.max.x).abs() <= 0.05
        && (a.max.y - b.max.y).abs() <= 0.05
}

fn option_rect_close(a: Option<Rect>, b: Option<Rect>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => rect_close(a, b),
        (None, None) => true,
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub struct BlockDragActive {
    pub src: usize,
    pub start: Pos2,
    pub pointer: Pos2,
    pub moved: bool,
    pub drag_shown_at: f64,
    /// 落点目标块（已排除固定块与源块）；`None` 表示当前没有合法落点。
    pub target: Option<usize>,
    /// `true` = 插到目标块下方，`false` = 插到上方。
    pub after: bool,
    pub target_rect: Option<Rect>,
}

#[derive(Clone, Copy, Debug)]
pub struct BlockFlash {
    pub block: usize,
    pub at: f64,
    pub dur: f64,
}

impl BlockDragState {
    /// 本帧的指针事件是否由块拖拽层占用（空白点击 / 空白右键要避开）。
    pub fn blocks_pointer(&self, pointer: Option<Pos2>) -> bool {
        if self.drag.is_some() || self.swallow_pointer {
            return true;
        }
        if let (Some(p), Some(g)) = (pointer, self.hover_grip) {
            if g.expand(3.0).contains(p) {
                return true;
            }
        }
        if let (Some(p), Some(g)) = (pointer, self.guard) {
            if g.contains(p) {
                return true;
            }
        }
        false
    }
}

fn clear_hover(st: &mut BlockDragState) {
    st.hover = None;
    st.tip_open = false;
    st.hover_lost_at = None;
    st.hover_grip = None;
    st.hover_rail = None;
    st.tip_rect = None;
}

/// 拖拽靠近视口上下边缘时的自动滚动偏移；需要直接喂给 ScrollArea。
pub(super) fn autoscroll_offset(ctx: &egui::Context, state: &EditorState) -> Option<f32> {
    let drag = state.block_drag.drag.as_ref()?;
    if !drag.moved {
        return None;
    }
    if !ctx.input(|i| i.pointer.primary_down()) {
        return None;
    }
    let pointer = ctx.input(|i| i.pointer.interact_pos())?;
    let viewport = state.block_drag.last_viewport?;
    if !viewport.is_positive() {
        return None;
    }
    let mut dy = 0.0f32;
    if pointer.y < viewport.top() + AUTOSCROLL_EDGE {
        dy = -((viewport.top() + AUTOSCROLL_EDGE - pointer.y) * 0.32).clamp(5.0, 18.0);
    } else if pointer.y > viewport.bottom() - AUTOSCROLL_EDGE {
        dy = ((pointer.y - (viewport.bottom() - AUTOSCROLL_EDGE)) * 0.32).clamp(5.0, 18.0);
    }
    if dy == 0.0 {
        return None;
    }
    let max = (state.scroll_content_h - state.scroll_viewport_h).max(0.0);
    let cur = state.scroll_offset;
    let next = (cur + dy).clamp(0.0, max);
    if (next - cur).abs() < 0.01 {
        None
    } else {
        Some(next)
    }
}

pub(super) struct DragOutcome {
    pub changed: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle(
    ctx: &egui::Context,
    doc: &mut Document,
    state: &mut EditorState,
    theme: &Theme,
    block_rects: &[(usize, Rect)],
    viewport: Rect,
    content_left: f32,
    content_right: f32,
    now: f64,
    host_layer: egui::LayerId,
    // 当前正在编辑且已聚焦的块：编辑期间由它独占手柄/导轨，
    // 鼠标停在上一块上时导轨也不会留在旧块或随输入闪烁。
    active_edit: Option<usize>,
    actions: &mut Vec<Action>,
) -> DragOutcome {
    let allow = !state.read_only && !state.body_fold.titles_only;
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    let primary_pressed = ctx.input(|i| i.pointer.primary_pressed());
    let primary_down = ctx.input(|i| i.pointer.primary_down());
    let primary_released = ctx.input(|i| i.pointer.primary_released());
    let any_pressed = ctx.input(|i| i.pointer.any_pressed());
    let buttons_down = ctx.input(|i| i.pointer.any_down());
    let press_origin = ctx.input(|i| i.pointer.press_origin()).or(pointer);
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let wheel = ctx.input(|i| {
        i.events
            .iter()
            .any(|e| matches!(e, egui::Event::MouseWheel { .. }))
    });
    let layer_ok =
        pointer.is_some_and(|p| ctx.layer_id_at(p).is_none_or(|layer| layer == host_layer));

    enum Finish {
        Cancel,
        Click(usize),
        Drop {
            src: usize,
            target: Option<usize>,
            after: bool,
        },
    }

    let mut finish: Option<Finish> = None;
    let mut changed = false;
    // 活动块的自定义光标矩形（上一/本帧由编辑框绘制时记录）。悬停导轨若属于
    // 当前正在编辑的块，竖向高度直接对齐光标，而不是按块矩形上下各内缩 2px：
    // 首行空段落等紧凑块会明显比光标短一截，看起来像导轨少了一节。
    let active_caret = active_edit.and_then(|_| state.caret_anchor);

    {
        let st = &mut state.block_drag;
        st.swallow_pointer = false;
        st.guard = None;
        // 「+」按下后的松手帧也保持吞指针：弹窗在按下帧打开，若这帧不保护，
        // 底层块会把同一次送手的 clicked 当成激活/光标点击。
        if let Some(g) = st.plus_guard {
            st.swallow_pointer = true;
            st.guard = Some(g);
            if primary_released || !primary_down {
                st.plus_guard = None;
            }
        }
        st.last_viewport = Some(viewport);

        if !allow {
            st.drag = None;
            st.plus_guard = None;
            clear_hover(st);
            st.rail_anim.reset();
            st.grip_anim.reset();
            st.doc_rev = doc.rev;
        } else {
            // 文档被外部改动（输入 / 撤销 / 切文档）时取消进行中的拖拽；
            // 但不在这里清空悬停：输入只改文档、鼠标没动，逐字清空再重建会让
            // 手柄/导轨的淡入动画从头开始，表现为每敲一个字就疯狂闪烁。
            if st.doc_rev != doc.rev {
                if st.drag.is_some() {
                    st.drag = None;
                    finish = None;
                }
            }
            st.doc_rev = doc.rev;

            // 滚轮 / 滚动偏移变化时隐藏悬停手柄（拖动中交给自动滚动）。
            if st.drag.is_none()
                && st.hover.is_some()
                && (wheel || (state.scroll_offset - st.last_scroll_offset).abs() > 0.5)
            {
                clear_hover(st);
            }
            st.last_scroll_offset = state.scroll_offset;

            // ---------- 悬停手柄 ----------
            if st.drag.is_none() {
                let prev_hover = st.hover;
                let prev_grip = st.hover_grip;

                let candidate = if !buttons_down && !wheel && layer_ok {
                    pointer.and_then(|p| {
                        if !viewport.contains(p)
                            || state.pointer_guard.is_some_and(|g| g.contains(p))
                        {
                            return None;
                        }
                        // 正在编辑的块优先持有手柄/导轨：回车进入下一块后鼠标即使
                        // 还停在上一块上，竖线也立即转移到正在输入的块上。
                        if let Some(active_idx) = active_edit {
                            if let Some((i, _)) = block_rects.iter().find(|(i, r)| {
                                *i == active_idx
                                    && r.intersects(viewport)
                                    && is_draggable_block(doc.blocks.get(*i))
                            }) {
                                return Some(*i);
                            }
                        }
                        // 除了正文块矩形本身，左侧行号栏到正文左缘之间的竖向走廊
                        // 也算「仍在该块上」：鼠标横向滑到行号栏、或从正文滑到手柄
                        // 途中的空白带时不能判成离开，否则加号与六点手柄会闪一下消失。
                        hover_candidate_at(p, viewport, content_left, &block_rects, &doc.blocks)
                    })
                } else {
                    None
                };

                let over_prev_grip = pointer.zip(prev_grip).is_some_and(|(p, r)| r.contains(p));

                if let Some(c) = candidate {
                    if st.hover != Some(c) {
                        st.hover = Some(c);
                        st.hover_shown_at = now;
                        st.tip_open = false;
                        st.tip_rect = None;
                    }
                    st.hover_lost_at = None;
                    if let Some(p) = pointer {
                        st.hover_mouse_y = p.y;
                    }
                } else if over_prev_grip && prev_hover.is_some() {
                    st.hover_lost_at = None;
                } else if st.hover.is_some() {
                    if primary_down && layer_ok {
                        // 按住正文 / 拖选时保持当前块的导轨：点击另一行的那一帧
                        // 目标已经切到新行，等松手后也由新行接管，不能在这里清空
                        // 再重建（会先淡出再淡入，看起来就是竖线闪一下）。
                        st.hover_lost_at = None;
                    } else if !layer_ok && !over_prev_grip {
                        clear_hover(st);
                    } else {
                        let lost = *st.hover_lost_at.get_or_insert(now);
                        if now - lost >= HOVER_LOST_SECS {
                            clear_hover(st);
                        } else {
                            ctx.request_repaint_after(std::time::Duration::from_millis(130));
                        }
                    }
                }

                // 根据当前块矩形重新计算手柄 / 导轨位置（随滚动与块高即时贴合）。
                if let Some(hb) = st.hover {
                    let rect = block_rects.iter().find(|(i, _)| *i == hb).map(|(_, r)| *r);
                    let caret = (Some(hb) == active_edit).then_some(active_caret).flatten();
                    let geom = rect.and_then(|r| hover_geometry(r, viewport, content_left, caret));
                    match geom {
                        Some((grip, rail)) => {
                            st.hover_grip = Some(grip);
                            st.hover_rail = rail;
                        }
                        None => clear_hover(st),
                    }
                } else {
                    st.hover_grip = None;
                    st.hover_rail = None;
                    st.tip_rect = None;
                }

                // 按住正文期间只保留导轨的滑动视觉，不显示六点手柄与气泡；
                // 松手后手柄再按当前块重新淡入，避免点击时左边突然冒出一排点。
                // 按在手柄上的那一帧要保留手柄几何，供下面进入拖拽分支判定。
                let press_on_grip = press_origin
                    .zip(st.hover_grip)
                    .is_some_and(|(p, r)| r.expand(2.0).contains(p));
                if primary_down && !press_on_grip {
                    st.hover_grip = None;
                    st.tip_open = false;
                    st.tip_rect = None;
                }

                // 六点手柄只占右半区；左半区是「+」快捷块菜单，悬停提示只跟手柄走。
                let over_grip = pointer
                    .zip(st.hover_grip)
                    .is_some_and(|(p, r)| grip_hit_rect(r).expand(1.0).contains(p));
                let tip_now = over_grip && st.hover.is_some();
                if tip_now && !st.tip_open {
                    st.tip_open = true;
                    st.tip_shown_at = now;
                } else if !tip_now {
                    st.tip_open = false;
                    st.tip_rect = None;
                }

                // 按下「+」打开快捷插入弹窗；按下右半区手柄开始拖拽。
                if primary_pressed {
                    let on_plus = st.hover.is_some()
                        && press_origin
                            .zip(st.hover_grip)
                            .is_some_and(|(p, r)| plus_hit_rect(r).expand(1.5).contains(p));
                    let on_grip = st.hover.is_some()
                        && press_origin
                            .zip(st.hover_grip)
                            .is_some_and(|(p, r)| grip_hit_rect(r).expand(1.5).contains(p));
                    if on_plus {
                        let block = st.hover.unwrap_or(0);
                        let grip = st.hover_grip.unwrap_or(viewport);
                        let anchor = plus_hit_rect(grip);
                        actions.push(Action::OpenBlockPlusMenu { block, anchor });
                        clear_hover(st);
                        st.swallow_pointer = true;
                        st.guard = Some(anchor.expand(4.0));
                        st.plus_guard = Some(anchor.expand(4.0));
                        ctx.request_repaint();
                    } else if on_grip {
                        let src = st.hover.unwrap_or(0);
                        let start = press_origin
                            .or(pointer)
                            .unwrap_or(Pos2::new(viewport.left(), viewport.top()));
                        st.drag = Some(BlockDragActive {
                            src,
                            start,
                            pointer: pointer.unwrap_or(start),
                            moved: false,
                            drag_shown_at: now,
                            target: None,
                            after: false,
                            target_rect: None,
                        });
                        clear_hover(st);
                        st.swallow_pointer = true;
                        ctx.request_repaint();
                    } else {
                        // 点在正文（搜索结果 / 光标逐行点击都走这里）：直接把悬停目标
                        // 切到按下点所在块，不先 clear_hover。这样导轨会从上一块平滑
                        // 滑到新块，而不是先熄灭再淡入。
                        let pressed = press_origin.or(pointer).and_then(|p| {
                            block_rects.iter().find_map(|(i, r)| {
                                (is_draggable_block(doc.blocks.get(*i)) && r.contains(p))
                                    .then_some(*i)
                            })
                        });
                        match pressed {
                            Some(i) => {
                                if st.hover != Some(i) {
                                    st.hover = Some(i);
                                    st.hover_shown_at = now;
                                    st.tip_open = false;
                                    st.tip_rect = None;
                                }
                                st.hover_lost_at = None;
                            }
                            None => clear_hover(st),
                        }
                    }
                } else if any_pressed && !primary_pressed {
                    clear_hover(st);
                }
            }

            // ---------- 拖拽进行中 ----------
            if let Some(drag) = st.drag.as_mut() {
                st.swallow_pointer = true;
                st.guard = Some(viewport);
                st.hover = None;
                st.tip_open = false;
                st.hover_grip = None;
                st.hover_rail = None;
                st.tip_rect = None;

                if escape || drag.src >= doc.blocks.len() {
                    finish = Some(Finish::Cancel);
                } else {
                    if let Some(p) = pointer {
                        drag.pointer = p;
                    }
                    if primary_released || !primary_down {
                        if drag.moved {
                            finish = Some(Finish::Drop {
                                src: drag.src,
                                target: drag.target,
                                after: drag.after,
                            });
                        } else {
                            finish = Some(Finish::Click(drag.src));
                        }
                    } else {
                        if !drag.moved && (drag.pointer - drag.start).length() >= GRAB_THRESHOLD {
                            drag.moved = true;
                            drag.drag_shown_at = now;
                            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                        }
                        if drag.moved {
                            let in_editor = point_in_editor(drag.pointer, viewport);
                            if in_editor {
                                let (target, after, rect) =
                                    drop_target(drag.src, drag.pointer.y, block_rects, &doc.blocks);
                                drag.target = target;
                                drag.after = after;
                                drag.target_rect = rect;
                            } else {
                                drag.target = None;
                                drag.target_rect = None;
                            }
                            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                        }
                        ctx.request_repaint();
                    }
                }
            }
        }
    }

    // ---------- 结束拖拽：复制引用 / 落盘移动 / 取消 ----------
    match finish {
        None => {}
        Some(Finish::Cancel) => {
            state.block_drag.drag = None;
            clear_hover(&mut state.block_drag);
            state.block_drag.swallow_pointer = true;
            state.block_drag.guard = Some(viewport);
            actions.push(Action::Notify("已取消移动".to_string()));
            ctx.request_repaint();
        }
        Some(Finish::Click(src)) => {
            state.block_drag.drag = None;
            clear_hover(&mut state.block_drag);
            state.block_drag.swallow_pointer = true;
            state.block_drag.guard = Some(viewport);
            doc.ensure_block_ids();
            if let Some(id) = doc.block_ids.get(src).cloned() {
                let title = doc_title(doc);
                ctx.copy_text(format!("[[{title}#^{id}]]"));
                state.block_drag.flash = Some(BlockFlash {
                    block: src,
                    at: now,
                    dur: 0.9,
                });
                actions.push(Action::Notify(format!("已复制块引用 #{id}")));
            }
            ctx.request_repaint();
        }
        Some(Finish::Drop { src, target, after }) => {
            state.block_drag.drag = None;
            clear_hover(&mut state.block_drag);
            state.block_drag.swallow_pointer = true;
            state.block_drag.guard = Some(viewport);
            if let Some(target) = target {
                let dest = if after { target + 1 } else { target };
                if src >= doc.blocks.len()
                    || target >= doc.blocks.len()
                    || dest == src
                    || dest == src + 1
                {
                    actions.push(Action::Notify("位置未变化".to_string()));
                } else {
                    doc.ensure_block_ids();
                    let type_name = block_type_name(&doc.blocks[src]);
                    let old_id = doc.block_id(src).to_string();
                    doc.record();
                    if let Some(new_idx) = doc.move_block_range(src, src + 1, dest) {
                        remap_after_block_move(state, src, new_idx, doc.blocks.len());
                        let id = if doc.block_id(new_idx).is_empty() {
                            old_id
                        } else {
                            doc.block_id(new_idx).to_string()
                        };
                        state.block_drag.flash = Some(BlockFlash {
                            block: new_idx,
                            at: now,
                            dur: FLASH_SECS,
                        });
                        actions.push(Action::Notify(format!("已移动{type_name} · #{id}")));
                        changed = true;
                    } else {
                        actions.push(Action::Notify("位置未变化".to_string()));
                    }
                }
            }
            ctx.request_repaint();
        }
    }

    if !changed {
        paint_overlays(
            ctx,
            doc,
            state,
            theme,
            block_rects,
            viewport,
            content_left,
            content_right,
            now,
            pointer,
        );
        // 悬停左缘控件上的鼠标形态：加号用点击手型，六点手柄用抓取手型。
        if state.block_drag.drag.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if let Some((r, p)) = state.block_drag.hover_grip.zip(pointer) {
            if plus_hit_rect(r).expand(1.0).contains(p) {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            } else if grip_hit_rect(r).expand(1.0).contains(p) {
                ctx.set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
    }

    DragOutcome { changed }
}

/// 指针当前应对应哪个块的悬停手柄。
///
/// 1. 指针落在块矩形内：直接命中该块；
/// 2. 指针在左侧行号栏 / 正文左缘外侧的竖向走廊（`viewport.left()..content_left`）：
///    按纵坐标找最近的可拖拽块（块间缝隙放宽 16px，避免跨过段间距时闪断）。
///    鼠标在行号栏上下滑动时手柄会平滑跟随对应块，而不会因为「不在块矩形内」消失。
fn hover_candidate_at(
    p: Pos2,
    viewport: Rect,
    content_left: f32,
    block_rects: &[(usize, Rect)],
    blocks: &[Block],
) -> Option<usize> {
    if let Some((i, _)) = block_rects
        .iter()
        .find(|(i, r)| is_draggable_block(blocks.get(*i)) && r.contains(p))
    {
        return Some(*i);
    }
    if p.x < viewport.left() || p.x >= content_left {
        return None;
    }
    const GUTTER_GAP: f32 = 16.0;
    block_rects
        .iter()
        .filter(|(i, _)| is_draggable_block(blocks.get(*i)))
        .filter_map(|(i, r)| {
            let dy = if p.y < r.top() {
                r.top() - p.y
            } else if p.y > r.bottom() {
                p.y - r.bottom()
            } else {
                0.0
            };
            (dy <= GUTTER_GAP).then_some((*i, dy))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

fn is_draggable_block(b: Option<&Block>) -> bool {
    !matches!(
        b,
        None | Some(Block::FrontMatter { .. }) | Some(Block::Footnote { .. })
    )
}

fn point_in_editor(p: Pos2, viewport: Rect) -> bool {
    p.x >= viewport.left() - 60.0
        && p.x <= viewport.right() + 36.0
        && p.y >= viewport.top() + 6.0
        && p.y <= viewport.bottom() - 6.0
}

fn drop_target(
    src: usize,
    pointer_y: f32,
    block_rects: &[(usize, Rect)],
    blocks: &[Block],
) -> (Option<usize>, bool, Option<Rect>) {
    let mut last: Option<(usize, Rect)> = None;
    for (i, r) in block_rects {
        if *i == src || !is_draggable_block(blocks.get(*i)) {
            continue;
        }
        last = Some((*i, *r));
        let mid = r.top() + r.height() * 0.5;
        if pointer_y < mid {
            return (Some(*i), false, Some(*r));
        }
    }
    match last {
        Some((i, r)) => (Some(i), true, Some(r)),
        None => (None, false, None),
    }
}

fn hover_geometry(
    block: Rect,
    viewport: Rect,
    content_left: f32,
    active_caret: Option<Rect>,
) -> Option<(Rect, Option<Rect>)> {
    let view_top = viewport.top() + 8.0;
    let view_bottom = viewport.bottom() - 8.0;
    if block.bottom() < view_top || block.top() > view_bottom {
        return None;
    }
    // 默认左边距不够放下整组控件时贴到视口左缘（仍须留在正文左侧），
    // 不能因为窗口稍窄就让手柄整体消失。
    let grip_left = (content_left - GRIP_LEFT_OFFSET).max(viewport.left());
    if content_left - grip_left < GRIP_RECT_W + 2.0 {
        return None;
    }
    // 竖向固定在块的垂直中心（块很高时也不会跟着鼠标上下走动）；块中心
    // 滚出视口时贴到视口内缘，保证控件仍然可见。只有悬停块切换时才由动画
    // `grip_anim` 平滑过渡到新块中心。正在编辑的块改以自定义光标中心对齐：
    // 空行/段落尾空行的块矩形是紧凑占位（9px），与落字后的整行光标中心
    // 并不重合，继续取块矩形中心会让加号与六点手柄整体偏高。
    // 注意：这里按「实际绘制的视觉盒」而不是 32px 点击区贴边。点击区比
    // 加号视觉盒（26px）上下各多出 3px；**加号视觉盒允许比视口上缘多露出 1px**，
    // 这样首行空块（块高 9px、光标中心在 top + 24/2 = top+12）的手柄中心
    // 能严格对齐光标中心（视觉盒 top = top-1，六点手柄 top = top）；
    // 若强行把视觉盒完全钳在视口内，首行手柄会被推低 2px。
    let grip_min_top = viewport.top() - 1.0 - GRIP_PAINT_INSET;
    let grip_max_top = (viewport.bottom() - 1.0 - (GRIP_H - GRIP_PAINT_INSET)).max(grip_min_top);
    let center_y = active_caret
        .map(|c| c.center().y)
        .unwrap_or_else(|| block.center().y);
    let top = (center_y - GRIP_H * 0.5).clamp(grip_min_top, grip_max_top);
    let grip = Rect::from_min_size(
        Pos2::new(grip_left.round(), top.round()),
        Vec2::new(GRIP_RECT_W, GRIP_H),
    );
    let (rail_top, rail_bottom) = if let Some(caret) = active_caret {
        // 正在编辑的块：导轨与自定义光标上下严格齐平（同一行框、同一内缩口径）。
        (
            caret.top().max(viewport.top()),
            caret.bottom().min(viewport.bottom()),
        )
    } else {
        (
            (block.top() + 2.0).max(view_top),
            (block.bottom() - 2.0).min(view_bottom),
        )
    };
    let rail = if rail_bottom - rail_top >= 14.0 {
        Some(Rect::from_min_size(
            Pos2::new((content_left - 12.0).round(), rail_top.round()),
            Vec2::new(3.0, (rail_bottom - rail_top).round()),
        ))
    } else {
        None
    };
    Some((grip, rail))
}

/// 左缘手柄点击区高度（也是视觉盒的垂直参考高度）。
const GRIP_H: f32 = 32.0;

/// 左缘控件区相对正文左缘的偏移：让「加号 / 六点复制引用柄 / 空行光标标记点 /
/// 悬停竖向导轨」依次排开并各留约 2–3px 间隔。光标标记点保持原位不动
/// （圆心固定在 `content_left - 16.6`），因此控件区整体左移到从 -55 开始。
const GRIP_LEFT_OFFSET: f32 = 55.0;
/// 左缘悬停区总宽：从 -55 到 -24，左侧 13.5px 为「+」，右侧 17.5px 为六点手柄。
const GRIP_RECT_W: f32 = 31.0;
/// 「+」快捷菜单按钮的点击宽度；拖动柄中心（总宽中点）必须落在右侧手柄区，
/// 悬停在总控件区中心时仍会命中拖拽区并弹出提示。
const PLUS_HIT_W: f32 = 13.5;
/// 「+」悬停视觉盒宽度（比旧版 12px 略宽，和六点手柄之间留出约 2.5px）。
const PLUS_PAINT_W: f32 = 13.5;
/// 六点手柄悬停视觉盒宽度（比旧版 11px 略宽；右边与光标标记点光晕留约 3px）。
const GRIP_PAINT_W: f32 = 12.5;
/// 加号悬停视觉盒高度；点击区高 32px，视觉盒 26px，上下各有 3px 内缩。
const PLUS_PAINT_H: f32 = 26.0;
/// 六点手柄悬停视觉盒高度。
const GRIP_PAINT_H: f32 = 24.0;
/// 视觉盒相对点击区矩形中心的上下内缩量（用于贴视口边缘时只钳制视觉盒）。
const GRIP_PAINT_INSET: f32 = (GRIP_H - PLUS_PAINT_H) * 0.5;

/// 悬停时两个按钮的视觉盒子：加号贴在点击区中心，六点手柄同样居中；
/// 配合上面的宽度，两个视觉盒之间以及与右侧光标圆点之间都不重叠。
fn grip_visual_rects(grip: Rect) -> (Rect, Rect) {
    let plus = Rect::from_center_size(
        plus_hit_rect(grip).center(),
        Vec2::new(PLUS_PAINT_W, PLUS_PAINT_H),
    );
    let handle = Rect::from_center_size(
        grip_hit_rect(grip).center(),
        Vec2::new(GRIP_PAINT_W, GRIP_PAINT_H),
    );
    (plus, handle)
}

fn plus_hit_rect(grip: Rect) -> Rect {
    Rect::from_min_size(grip.left_top(), Vec2::new(PLUS_HIT_W, grip.height()))
}

fn grip_hit_rect(grip: Rect) -> Rect {
    Rect::from_min_size(
        Pos2::new(grip.left() + PLUS_HIT_W, grip.top()),
        Vec2::new(grip.width() - PLUS_HIT_W, grip.height()),
    )
}

fn drag_rail_geometry(block: Rect, viewport: Rect, content_left: f32) -> Option<Rect> {
    let view_top = viewport.top() + 8.0;
    let view_bottom = viewport.bottom() - 8.0;
    if content_left - (content_left - GRIP_LEFT_OFFSET).max(viewport.left()) < GRIP_RECT_W + 2.0 {
        return None;
    }
    let top = (block.top() + 2.0).max(view_top);
    let bottom = (block.bottom() - 2.0).min(view_bottom);
    if bottom - top < 14.0 {
        return None;
    }
    Some(Rect::from_min_size(
        Pos2::new((content_left - 12.0).round(), top.round()),
        Vec2::new(3.0, (bottom - top).round()),
    ))
}

fn remap_after_block_move(state: &mut EditorState, src: usize, new_idx: usize, len: usize) {
    let max = len.saturating_sub(1);
    let map = |i: usize| -> usize {
        let mapped = if i == src {
            new_idx
        } else if src < new_idx && i > src && i <= new_idx {
            i - 1
        } else if new_idx < src && i >= new_idx && i < src {
            i + 1
        } else {
            i
        };
        mapped.min(max)
    };
    state.active = map(state.active);
    state.blank_marker = state.blank_marker.map(map);
    state.enter_blanks = state.enter_blanks.iter().map(|&i| map(i)).collect();
    state.folded = state.folded.iter().map(|&i| map(i)).collect();
    state.code_group_tab = state
        .code_group_tab
        .drain()
        .map(|(i, tab)| (map(i), tab))
        .collect();
    state.focus_req = None;
    state.scroll_req = None;
    state.sel = None;
    state.last_sel = None;
    state.cross_sel = None;
    state.press_hit = None;
    state.caret_req = None;
    state.last_cursor = 0;
    state.caret_blink_key = None;
    state.select_req = None;
    state.pending_caret = None;
    state.body_fold.invalidate_structure();
    state.table_draft = None;
    state.table_draft_dirty = false;
    state.table_cell = None;
    state.table_inline_req = None;
    state.table_drag_from = None;
    state.table_sel = None;
    state.table_text_sel = None;
    state.table_focus = None;
    state.table_focus_caret = None;
    state.table_focus_range = None;
    state.table_focus_select_all = false;
    state.selbar_anchor = None;
    state.selbar_anchor_block = None;
    state.selbar_drag_start = None;
}

fn doc_title(doc: &Document) -> String {
    doc.path
        .as_ref()
        .and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "未命名文档".to_string())
}

fn block_type_name(b: &Block) -> &'static str {
    match b {
        Block::Heading { level, .. } => match (*level).clamp(1, 6) {
            1 => "H1 标题",
            2 => "H2 标题",
            3 => "H3 标题",
            4 => "H4 标题",
            5 => "H5 标题",
            _ => "H6 标题",
        },
        Block::Paragraph { .. } => "段落",
        Block::Div { .. } => {
            if b.source().trim_start().starts_with("> [!") {
                "提示块"
            } else {
                "区块"
            }
        }
        Block::Quote { .. } => "引用",
        Block::List { .. } => "列表",
        Block::Code { .. } => "代码块",
        Block::CodeGroup { .. } => "代码组",
        Block::Table { .. } => "表格",
        Block::LiveTable { .. } => "活表",
        Block::Rule { .. } => "分隔线",
        Block::Math { .. } => "公式",
        Block::Diagram { .. } => "图表",
        Block::FrontMatter { .. } => "文档元数据",
        Block::Footnote { .. } => "脚注",
        Block::Toc { .. } => "目录",
        Block::Blank { .. } => "空行",
    }
}

fn block_type_badge(b: &Block) -> &'static str {
    match b {
        Block::Heading { level, .. } => match (*level).clamp(1, 6) {
            1 => "H1",
            2 => "H2",
            3 => "H3",
            4 => "H4",
            5 => "H5",
            _ => "H6",
        },
        Block::Paragraph { .. } => "¶",
        Block::Div { .. } => {
            if b.source().trim_start().starts_with("> [!") {
                "!"
            } else {
                "◆"
            }
        }
        Block::Quote { .. } => "❝",
        Block::List { .. } => "≡",
        Block::Code { .. } => "</>",
        Block::CodeGroup { .. } => "</>",
        Block::Table { .. } => "▦",
        Block::LiveTable { .. } => "▦",
        Block::Rule { .. } => "—",
        Block::Math { .. } => "∑",
        Block::Diagram { .. } => "◆",
        Block::FrontMatter { .. } => "{}",
        Block::Footnote { .. } => "†",
        Block::Toc { .. } => "☰",
        Block::Blank { .. } => "¶",
    }
}

fn block_summary(b: &Block) -> String {
    match b {
        Block::Rule { .. } => "分隔线".to_string(),
        Block::Table { rows, .. } => format!("数据表格 · {} 行", rows.len()),
        Block::LiveTable { rows, .. } => format!("活表 · {} 行", rows.len()),
        Block::FrontMatter { .. } => "文档元数据 · YAML".to_string(),
        _ => {
            let plain = b.plain();
            let text = plain.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() {
                block_type_name(b).to_string()
            } else if text.chars().count() > 44 {
                let mut s: String = text.chars().take(44).collect();
                s.push('…');
                s
            } else {
                text
            }
        }
    }
}

// ======================= 绘制 =======================

#[derive(Clone, Copy)]
struct Palette {
    dark: bool,
    primary: Color32,
    primary2: Color32,
    card: Color32,
    ink: Color32,
    muted: Color32,
}

fn palette(theme: &Theme) -> Palette {
    if theme.kind == ThemeKind::Dark {
        Palette {
            dark: true,
            primary: Color32::from_rgb(139, 147, 255),
            primary2: Color32::from_rgb(167, 139, 250),
            card: Color32::from_rgb(22, 28, 47),
            ink: Color32::from_rgb(231, 235, 245),
            muted: Color32::from_rgb(107, 119, 150),
        }
    } else {
        Palette {
            dark: false,
            primary: Color32::from_rgb(99, 102, 241),
            primary2: Color32::from_rgb(139, 92, 246),
            card: Color32::from_rgb(255, 255, 255),
            ink: Color32::from_rgb(27, 34, 51),
            muted: Color32::from_rgb(154, 163, 184),
        }
    }
}

fn alpha(c: Color32, a: f32) -> Color32 {
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

fn ease(t: f64) -> f32 {
    crate::editor::cubic_bezier_ease(t as f32, (0.22, 1.0, 0.36, 1.0))
}

fn soft_shadow(
    painter: &egui::Painter,
    rect: Rect,
    radius: u8,
    color: Color32,
    offset_y: f32,
    blur: f32,
) {
    if color.a() == 0 {
        return;
    }
    let mut shape = egui::epaint::RectShape::filled(
        rect.translate(Vec2::new(0.0, offset_y)),
        CornerRadius::same(radius),
        color,
    );
    shape.blur_width = blur;
    painter.add(egui::Shape::Rect(shape));
}

fn gradient_h(painter: &egui::Painter, rect: Rect, radius: u8, c1: Color32, c2: Color32) {
    painter.rect_filled(rect, CornerRadius::same(radius), c1);
    let inner = rect.shrink(0.6);
    if inner.width() <= 0.0 || inner.height() <= 0.0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(inner.left_top(), c1);
    mesh.colored_vertex(inner.right_top(), mix(c1, c2, 0.5));
    mesh.colored_vertex(inner.right_bottom(), c2);
    mesh.colored_vertex(inner.left_bottom(), mix(c1, c2, 0.5));
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

fn gradient_v(painter: &egui::Painter, rect: Rect, radius: u8, c1: Color32, c2: Color32) {
    painter.rect_filled(rect, CornerRadius::same(radius), c1);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), c1);
    mesh.colored_vertex(rect.right_top(), c1);
    mesh.colored_vertex(rect.right_bottom(), c2);
    mesh.colored_vertex(rect.left_bottom(), c2);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

fn bold_family(ctx: &egui::Context) -> FontFamily {
    let named = FontFamily::Name("markd-bold".into());
    let has = ctx.fonts(|f| f.definitions().families.contains_key(&named));
    if has { named } else { FontFamily::Proportional }
}

fn layout(
    ctx: &egui::Context,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    ctx.fonts_mut(|f| f.layout_no_wrap(text.into(), font, color))
}

fn layout_truncated(
    ctx: &egui::Context,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut g = layout(ctx, text, font.clone(), color);
    if g.size().x <= max_w || max_w <= 0.0 {
        return g;
    }
    let mut chars: Vec<char> = text.chars().collect();
    while chars.len() > 1 {
        chars.pop();
        let mut cand: String = chars.iter().collect();
        cand.push('…');
        g = layout(ctx, cand, font.clone(), color);
        if g.size().x <= max_w {
            return g;
        }
    }
    g
}

fn paint_rail(painter: &egui::Painter, rect: Rect, pal: &Palette, opacity: f32, glow: f32) {
    if opacity <= 0.01 {
        return;
    }
    painter.rect_filled(
        rect.expand(2.0),
        CornerRadius::same(4),
        alpha(pal.primary, 0.08 * opacity),
    );
    if glow > 0.0 {
        soft_shadow(
            painter,
            rect,
            2,
            alpha(pal.primary, 0.20 * glow * opacity),
            0.0,
            12.0,
        );
    }
    gradient_v(
        painter,
        rect,
        2,
        alpha(pal.primary, opacity),
        alpha(pal.primary2, opacity),
    );
}

fn paint_grip(painter: &egui::Painter, rect: Rect, t: f32, hovered: bool, pal: &Palette) {
    if t <= 0.01 {
        return;
    }
    let scale = 0.92 + 0.08 * t;
    let r = Rect::from_center_size(rect.center(), rect.size() * scale);
    let a = t;
    if hovered {
        // 浅主题：白底上一层很淡的靛紫（约 10% 主色），边框也走浅紫；
        // 深主题：蓝黑卡上叠一点主题紫，避免旧版 91% 主色那样发深发闷。
        let shadow_a = if pal.dark { 0.30 } else { 0.18 };
        soft_shadow(painter, r, 9, alpha(pal.primary, shadow_a * a), 3.0, 10.0);
        painter.rect_filled(
            r,
            CornerRadius::same(9),
            alpha(mix(pal.primary, pal.card, 0.90), 0.96 * a),
        );
        painter.rect_stroke(
            r,
            CornerRadius::same(9),
            Stroke::new(
                1.0,
                alpha(
                    mix(pal.primary, pal.card, 0.72),
                    if pal.dark { 0.55 } else { 0.70 } * a,
                ),
            ),
            StrokeKind::Inside,
        );
    }
    let dot_color = alpha(if hovered { pal.primary } else { pal.muted }, a);
    // 2 列 × 3 行六点：列距 4.2px、行距 5.2px，点半径 1.35px；
    // 视觉盒子收窄到 11px 后保持原六点大小，避免和右侧标记点/导轨挤在一起。
    let s = (r.width() / 11.0).clamp(0.85, 1.12);
    let c = r.center();
    for (dx, dy) in [
        (-2.1, -5.2),
        (2.1, -5.2),
        (-2.1, 0.0),
        (2.1, 0.0),
        (-2.1, 5.2),
        (2.1, 5.2),
    ] {
        painter.circle_filled(c + Vec2::new(dx * s, dy * s), 1.35 * s, dot_color);
    }
}

/// 左半区「+」按钮：与六点手柄同一套淡入与悬停主色柔光，点击打开块快捷菜单。
fn paint_plus(painter: &egui::Painter, rect: Rect, t: f32, hovered: bool, pal: &Palette) {
    if t <= 0.01 {
        return;
    }
    let scale = 0.92 + 0.08 * t;
    let r = Rect::from_center_size(rect.center(), rect.size() * scale);
    let a = t;
    if hovered {
        let shadow_a = if pal.dark { 0.26 } else { 0.16 };
        soft_shadow(painter, r, 9, alpha(pal.primary, shadow_a * a), 3.0, 9.0);
        painter.rect_filled(
            r,
            CornerRadius::same(7),
            alpha(mix(pal.primary, pal.card, 0.91), 0.96 * a),
        );
        painter.rect_stroke(
            r,
            CornerRadius::same(7),
            Stroke::new(
                1.0,
                alpha(
                    mix(pal.primary, pal.card, 0.74),
                    if pal.dark { 0.52 } else { 0.68 } * a,
                ),
            ),
            StrokeKind::Inside,
        );
    }
    let col = alpha(if hovered { pal.primary } else { pal.muted }, a);
    let c = r.center();
    let arm = 4.2 * (r.width() / 12.0).clamp(0.85, 1.12);
    let stroke = Stroke::new(1.55, col);
    painter.line_segment([c + Vec2::new(-arm, 0.0), c + Vec2::new(arm, 0.0)], stroke);
    painter.line_segment([c + Vec2::new(0.0, -arm), c + Vec2::new(0.0, arm)], stroke);
}

#[allow(clippy::too_many_arguments)]
fn paint_tip(
    painter: &egui::Painter,
    ctx: &egui::Context,
    grip: Rect,
    id: &str,
    alpha_factor: f32,
    pal: &Palette,
    screen: Rect,
) -> Rect {
    let a = alpha_factor.clamp(0.0, 1.0);
    let code_col = mix(pal.ink, pal.primary, 0.70);
    let g_bold = layout(
        ctx,
        "拖动排序",
        FontId::new(10.5, bold_family(ctx)),
        alpha(pal.ink, a),
    );
    let g_code = layout(
        ctx,
        format!("#{id}"),
        FontId::new(9.5, FontFamily::Monospace),
        alpha(code_col, a),
    );
    let g_i = layout(
        ctx,
        "单击复制块引用",
        FontId::new(10.0, FontFamily::Proportional),
        alpha(pal.muted, a),
    );
    let pad_l = 9.0;
    let pad_r = 10.0;
    let pad_y = 7.0;
    let gap = 7.0;
    let code_w = g_code.size().x + 10.0;
    let code_h = g_code.size().y + 2.0;
    let row_h = g_bold.size().y.max(code_h).max(g_i.size().y);
    let w = (pad_l + g_bold.size().x + gap + code_w + gap + g_i.size().x + pad_r).round();
    let h = (row_h + pad_y * 2.0).round();
    let left = if grip.left() - w - 10.0 >= screen.left() + 8.0 {
        grip.left() - w - 10.0
    } else {
        grip.right() + 10.0
    };
    let cy = grip.center().y.clamp(
        screen.top() + h * 0.5 + 8.0,
        screen.bottom() - h * 0.5 - 8.0,
    );
    let rect = Rect::from_min_size(
        Pos2::new(left.round(), (cy - h * 0.5).round()),
        Vec2::new(w, h),
    );
    let shadow = if pal.dark {
        alpha(Color32::BLACK, 0.62 * a)
    } else {
        Color32::from_rgba_unmultiplied(25, 35, 80, (0.42 * a * 255.0) as u8)
    };
    soft_shadow(painter, rect, 10, shadow, 6.0, 16.0);
    let bg = if pal.dark {
        alpha(Color32::from_rgb(23, 30, 51), 0.96 * a)
    } else {
        alpha(pal.card, 0.95 * a)
    };
    painter.rect_filled(rect, CornerRadius::same(10), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, alpha(pal.primary, 0.20 * a)),
        StrokeKind::Inside,
    );

    let row_cy = rect.center().y;
    let mut x = rect.left() + pad_l;
    painter.galley(
        Pos2::new(x, row_cy - g_bold.size().y * 0.5),
        g_bold.clone(),
        alpha(pal.ink, a),
    );
    x += g_bold.size().x + gap;
    let pill = Rect::from_min_size(
        Pos2::new(x, row_cy - code_h * 0.5),
        Vec2::new(code_w, code_h),
    );
    painter.rect_filled(pill, CornerRadius::same(5), alpha(pal.primary, 0.08 * a));
    painter.rect_stroke(
        pill,
        CornerRadius::same(5),
        Stroke::new(1.0, alpha(pal.primary, 0.14 * a)),
        StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(pill.left() + 5.0, row_cy - g_code.size().y * 0.5),
        g_code.clone(),
        alpha(code_col, a),
    );
    x += code_w + gap;
    painter.galley(
        Pos2::new(x, row_cy - g_i.size().y * 0.5),
        g_i,
        alpha(pal.muted, a),
    );
    rect
}

#[allow(clippy::too_many_arguments)]
fn paint_ghost(
    painter: &egui::Painter,
    ctx: &egui::Context,
    doc: &Document,
    drag: &BlockDragActive,
    now: f64,
    pal: &Palette,
    screen: Rect,
) -> Option<Rect> {
    let block = doc.blocks.get(drag.src)?;
    let id = doc.block_id(drag.src);
    let badge = block_type_badge(block);
    let name = block_type_name(block);
    let summary = block_summary(block);

    let t = ease(((now - drag.drag_shown_at) / GHOST_FADE_SECS).clamp(0.0, 1.0));
    let s = 0.96 + 0.04 * t;
    let a = t;

    // 卡片整体比网页版略大一档：中文在 9~11px 下笔画挤在一起、容易像被裁掉，
    // 放大徽标与两行文字，并给足内边距，拖动时一眼能看清块类型、摘要与块 ID。
    let pad_l = 11.0 * s;
    let pad_r = 14.0 * s;
    let pad_y = 10.0 * s;
    let gap = 10.0 * s;
    let badge_w = 34.0 * s;
    let max_w = 380.0 * s;
    let min_w = 208.0 * s;
    let text_max_w = (max_w - pad_l - badge_w - gap - pad_r).max(40.0);

    let g_sum = layout_truncated(
        ctx,
        &summary,
        FontId::new(13.0 * s, bold_family(ctx)),
        alpha(pal.ink, a),
        text_max_w,
    );
    let g_type = layout(
        ctx,
        name,
        FontId::new(11.0 * s, FontFamily::Proportional),
        alpha(pal.muted, a),
    );
    let code_text = format!("#{id}");
    let g_code = layout(
        ctx,
        code_text,
        FontId::new(10.0 * s, FontFamily::Monospace),
        alpha(mix(pal.ink, pal.primary, 0.70), a),
    );
    let code_pill_w = g_code.size().x + 10.0 * s;
    let code_pill_h = g_code.size().y + 3.0 * s;
    let meta_h = g_type.size().y.max(code_pill_h);
    let meta_w = g_type.size().x + 7.0 * s + code_pill_w;
    let text_w = g_sum.size().x.max(meta_w);
    let w = (pad_l + badge_w + gap + text_w + pad_r).clamp(min_w, max_w);
    let text_h = g_sum.size().y + 3.0 * s + meta_h;
    let h = (pad_y + badge_w.max(text_h) + pad_y).max(50.0 * s);

    let raw_x = drag.pointer.x + 10.0;
    let raw_y = drag.pointer.y + 12.0;
    let left = raw_x.clamp(
        screen.left() + 6.0,
        (screen.right() - w - 6.0).max(screen.left() + 6.0),
    );
    let top = raw_y.clamp(
        screen.top() + 6.0,
        (screen.bottom() - h - 6.0).max(screen.top() + 6.0),
    );
    let rect = Rect::from_min_size(
        Pos2::new(left.round(), top.round()),
        Vec2::new(w.round(), h.round()),
    );

    let shadow = if pal.dark {
        alpha(Color32::BLACK, 0.62 * a)
    } else {
        Color32::from_rgba_unmultiplied(25, 35, 80, (0.42 * a * 255.0) as u8)
    };
    soft_shadow(painter, rect, 12, shadow, 10.0, 22.0);

    let bg = if pal.dark {
        alpha(Color32::from_rgb(22, 28, 47), 0.96 * a)
    } else {
        alpha(pal.card, 0.96 * a)
    };
    painter.rect_filled(rect, CornerRadius::same(12), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, alpha(pal.primary, 0.28 * a)),
        StrokeKind::Inside,
    );

    let badge_rect = Rect::from_min_size(
        Pos2::new(rect.left() + pad_l, rect.top() + pad_y),
        Vec2::new(badge_w, badge_w),
    );
    soft_shadow(
        painter,
        badge_rect,
        (9.0 * s).round() as u8,
        alpha(pal.primary, 0.75 * 0.55 * a),
        4.0 * s,
        10.0 * s,
    );
    gradient_h(
        painter,
        badge_rect,
        (9.0 * s).round().max(1.0) as u8,
        alpha(pal.primary, a),
        alpha(pal.primary2, a),
    );
    // 单字符徽标（¶ / ∑ / — 等）按大字号画，双字符（H1 / 列表）略小，
    // 三字符（</> / {}）再收一档，保证都完整落在 34px 圆角块里且清晰可辨。
    let badge_size = match badge.chars().count() {
        0 | 1 => 16.0,
        2 => 13.5,
        _ => 11.5,
    };
    let g_badge = layout(
        ctx,
        badge,
        FontId::new(badge_size * s, bold_family(ctx)),
        alpha(Color32::WHITE, a),
    );
    painter.galley(
        Pos2::new(
            badge_rect.center().x - g_badge.size().x * 0.5,
            badge_rect.center().y - g_badge.size().y * 0.5,
        ),
        g_badge,
        alpha(Color32::WHITE, a),
    );

    let text_x = badge_rect.right() + gap;
    let content_h = badge_w.max(text_h);
    let text_top = rect.top() + pad_y + (content_h - text_h) * 0.5;
    painter.galley(
        Pos2::new(text_x, text_top),
        g_sum.clone(),
        alpha(pal.ink, a),
    );
    let meta_y = text_top + g_sum.size().y + 3.0 * s;
    painter.galley(
        Pos2::new(text_x, meta_y + (meta_h - g_type.size().y) * 0.5),
        g_type.clone(),
        alpha(pal.muted, a),
    );
    let pill = Rect::from_min_size(
        Pos2::new(
            text_x + g_type.size().x + 7.0 * s,
            meta_y + (meta_h - code_pill_h) * 0.5,
        ),
        Vec2::new(code_pill_w, code_pill_h),
    );
    painter.rect_filled(
        pill,
        CornerRadius::same((5.0 * s).round() as u8),
        alpha(pal.primary, 0.08 * a),
    );
    painter.rect_stroke(
        pill,
        CornerRadius::same((5.0 * s).round() as u8),
        Stroke::new(1.0, alpha(pal.primary, 0.14 * a)),
        StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(
            pill.left() + 5.0 * s,
            pill.center().y - g_code.size().y * 0.5,
        ),
        g_code.clone(),
        alpha(mix(pal.ink, pal.primary, 0.70), a),
    );
    Some(rect)
}

#[allow(clippy::too_many_arguments)]
fn paint_drop_line(
    painter: &egui::Painter,
    ctx: &egui::Context,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    pal: &Palette,
) {
    let line = Rect::from_min_size(
        Pos2::new(x.round(), (y - 1.5).round()),
        Vec2::new(w.max(70.0).round(), 3.0),
    );
    soft_shadow(painter, line, 2, alpha(pal.primary, 0.38), 4.0, 12.0);
    painter.rect_filled(
        line.expand(1.0),
        CornerRadius::same(2),
        alpha(pal.card, 0.82),
    );
    gradient_h(painter, line, 2, pal.primary, pal.primary2);

    let dot_c = Pos2::new(line.left() + 0.5, line.center().y);
    soft_shadow(
        painter,
        Rect::from_center_size(dot_c, Vec2::new(9.0, 9.0)),
        5,
        alpha(pal.primary, 0.35),
        2.0,
        6.0,
    );
    painter.circle_filled(dot_c, 4.5, pal.card);
    painter.add(egui::Shape::circle_stroke(
        dot_c,
        3.5,
        Stroke::new(2.0, pal.primary),
    ));

    let label_color = if pal.dark {
        Color32::from_rgb(199, 203, 255)
    } else {
        pal.primary
    };
    let g = layout(ctx, label, FontId::new(11.5, bold_family(ctx)), label_color);
    let pill_w = g.size().x + 20.0;
    let pill_h = g.size().y + 8.0;
    let screen = ctx.content_rect();
    let pill_left = (line.right() - pill_w).clamp(
        screen.left() + 6.0,
        (screen.right() - pill_w - 6.0).max(screen.left() + 6.0),
    );
    // 默认贴在指示线上方；靠近屏幕顶边时改放到线下方，避免提示文字被裁掉。
    let above_top = line.top() - 8.0 - pill_h;
    let pill_top = if above_top >= screen.top() + 4.0 {
        above_top
    } else {
        line.bottom() + 8.0
    };
    let pill = Rect::from_min_size(
        Pos2::new(pill_left.round(), pill_top.round()),
        Vec2::new(pill_w.round(), pill_h.round()),
    );
    let shadow = if pal.dark {
        alpha(Color32::BLACK, 0.45)
    } else {
        Color32::from_rgba_unmultiplied(30, 40, 90, 56)
    };
    soft_shadow(painter, pill, 6, shadow, 3.0, 8.0);
    let bg = if pal.dark {
        Color32::from_rgba_unmultiplied(27, 34, 56, 245)
    } else {
        // 浅色底：9% 主题色 + 91% 卡片白，文字用主题色才看得清（之前两个颜色写反，
        // 整颗标签变成深紫底配紫字，字几乎看不见）。
        mix(pal.card, pal.primary, 0.09)
    };
    painter.rect_filled(pill, CornerRadius::same(6), bg);
    let border = if pal.dark {
        Color32::from_rgba_unmultiplied(139, 147, 255, 72)
    } else {
        alpha(pal.primary, 0.22)
    };
    painter.rect_stroke(
        pill,
        CornerRadius::same(6),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(pill.left() + 10.0, pill.center().y - g.size().y * 0.5),
        g,
        label_color,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_overlays(
    ctx: &egui::Context,
    doc: &Document,
    state: &mut EditorState,
    theme: &Theme,
    block_rects: &[(usize, Rect)],
    viewport: Rect,
    content_left: f32,
    content_right: f32,
    now: f64,
    pointer: Option<Pos2>,
) {
    let pal = palette(theme);
    let screen = ctx.content_rect();
    let layer = egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("block_drag_overlay"),
    );
    let p_all = ctx.layer_painter(layer);
    let p_clip = p_all.with_clip_rect(viewport);

    // 闪一下（松手 / 复制引用后的 3px 主色光环，1s 内淡出）
    if let Some(fl) = state.block_drag.flash {
        let age = now - fl.at;
        if age >= fl.dur {
            state.block_drag.flash = None;
        } else {
            if let Some((_, r)) = block_rects.iter().find(|(i, _)| *i == fl.block) {
                let t = (age / fl.dur).clamp(0.0, 1.0);
                let remain = 1.0 - ease(t);
                if remain > 0.01 {
                    p_clip.rect_stroke(
                        r.expand(1.5),
                        CornerRadius::same(8),
                        Stroke::new(3.0, alpha(pal.primary, 0.26 * remain)),
                        StrokeKind::Outside,
                    );
                }
            }
            ctx.request_repaint();
        }
    }

    let st = &mut state.block_drag;

    // 拖动源块变淡 + 左侧源块导轨
    if let Some(drag) = st.drag.clone() {
        if drag.moved {
            if let Some((_, src_rect)) = block_rects.iter().find(|(i, _)| *i == drag.src) {
                let dim = Rect::from_min_max(
                    Pos2::new(content_left.min(src_rect.left()), src_rect.top()),
                    Pos2::new(content_right.max(src_rect.right()), src_rect.bottom()),
                );
                let clipped = dim.intersect(viewport);
                if clipped.is_positive() {
                    // 块透明度 0.32：等价于盖一层 68% 的编辑区底色。
                    p_clip.rect_filled(clipped, CornerRadius::same(6), alpha(theme.bg, 0.68));
                }
                if let Some(rail) = drag_rail_geometry(*src_rect, viewport, content_left) {
                    paint_rail(&p_clip, rail, &pal, 0.84, 1.0);
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    // 悬停导轨：跨块切换时从旧位置平滑滑到新位置（透明度连续，不再闪现）。
    if st.drag.is_some() {
        st.rail_anim.reset();
        st.grip_anim.reset();
    } else {
        let animating = st.rail_anim.advance(st.hover_rail, now);
        if let Some(rail) = st.rail_anim.rect {
            paint_rail(&p_clip, rail, &pal, 0.76 * st.rail_anim.alpha, 0.0);
        }
        if animating {
            ctx.request_repaint();
        }
    }

    // 落点指示线（固定层，和参考页一样浮在正文上方）
    if let Some(drag) = st.drag.as_ref() {
        if drag.moved
            && let Some(tr) = drag.target_rect
        {
            let y = if drag.after {
                tr.bottom() + 4.0
            } else {
                tr.top() - 4.0
            };
            let label = if drag.after {
                "松开 · 插入到下方"
            } else {
                "松开 · 插入到上方"
            };
            let w = (content_right - content_left).max(70.0);
            paint_drop_line(&p_all, ctx, content_left, y, w, label, &pal);
        }
    }

    // 悬停左缘控件：左侧「+」快捷按钮 + 右侧六点拖拽手柄。
    // 视觉位置由 `grip_anim` 驱动：悬停块切换时从旧块中心平滑滑到新块中心，
    // 块内移动鼠标（块很高也不变）时目标矩形不动，因此两个按钮保持静止。
    if st.drag.is_none() {
        let animating = st.grip_anim.advance(st.hover_grip, now);
        if animating {
            ctx.request_repaint();
        }
        if let Some(grip) = st.grip_anim.rect
            && st.grip_anim.alpha > 0.01
        {
            let t = st.grip_anim.alpha.clamp(0.0, 1.0);
            let hit_grip = st.hover_grip.unwrap_or(grip);
            let plus_rect = plus_hit_rect(hit_grip);
            let grip_rect = grip_hit_rect(hit_grip);
            let plus_hovered = pointer.is_some_and(|p| plus_rect.expand(1.0).contains(p));
            let grip_hovered = pointer.is_some_and(|p| grip_rect.expand(1.0).contains(p));
            // 视觉盒子：加号 13.5×26、六点手柄 12.5×24；两者之间约 2.5px，
            // 六点手柄与右侧光标圆点光晕之间约 3.4px，彼此不再贴在一起。
            let (plus_paint, grip_paint) = grip_visual_rects(grip);
            paint_plus(&p_all, plus_paint, t, plus_hovered, &pal);
            paint_grip(&p_all, grip_paint, t, grip_hovered, &pal);
        }
    }

    // 提示气泡
    if st.drag.is_none() && st.tip_open {
        if let (Some(grip), Some(hb)) = (st.hover_grip, st.hover) {
            let id = doc.block_id(hb).to_string();
            let t = ease(((now - st.tip_shown_at) / TIP_FADE_SECS).clamp(0.0, 1.0));
            let rect = paint_tip(&p_all, ctx, grip, &id, t, &pal, screen);
            st.tip_rect = Some(rect);
            if t < 1.0 {
                ctx.request_repaint();
            }
        }
    }

    // 跟手 Ghost 卡片
    if let Some(drag) = st.drag.as_ref() {
        if drag.moved {
            if let Some(rect) = paint_ghost(&p_all, ctx, doc, drag, now, &pal, screen) {
                st.tip_rect = None;
                let t = ease(((now - drag.drag_shown_at) / GHOST_FADE_SECS).clamp(0.0, 1.0));
                if t < 1.0 {
                    ctx.request_repaint();
                }
                let _ = rect;
            }
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    /// 左缘三件套的横向间距：加号、六点复制引用柄、空行光标标记点互不重叠。
    #[test]
    fn plus_grip_and_blank_dot_keep_clear_gaps() {
        let content_left = 200.0;
        let grip = Rect::from_min_size(
            Pos2::new(content_left - GRIP_LEFT_OFFSET, 40.0),
            Vec2::new(GRIP_RECT_W, GRIP_H),
        );
        let (plus, handle) = grip_visual_rects(grip);
        // 光标标记点圆心固定在 body_left - 16.6（保持不动），光晕半径 5.5。
        let dot_halo_left = content_left - 16.6 - 5.5;
        let plus_gap = handle.left() - plus.right();
        let dot_gap = dot_halo_left - handle.right();
        assert!(
            plus_gap >= 2.0,
            "加号与六点手柄应留出间隔：gap={plus_gap:.2}"
        );
        assert!(
            dot_gap >= 2.0,
            "六点手柄不应压到光标圆点光晕：gap={dot_gap:.2}"
        );
        // 加号与六点手柄都比上一版（12 / 11）略宽。
        assert!(plus.width() > 12.0 && handle.width() > 11.0);
        assert!(plus.left() < content_left - 53.0, "加号应继续左移");
    }
}

#[cfg(test)]
mod hover_center_tests {
    use super::*;

    /// 高块内移动鼠标时手柄必须固定在块左侧垂直中心，不再跟随鼠标上下跳。
    #[test]
    fn tall_block_grip_stays_at_block_vertical_center() {
        let viewport = Rect::from_min_size(Pos2::new(0.0, 20.0), Vec2::new(800.0, 700.0));
        let block = Rect::from_min_size(Pos2::new(120.0, 60.0), Vec2::new(560.0, 420.0));
        let content_left = 120.0;
        let (top_grip, _) = hover_geometry(block, viewport, content_left, None).expect("应有手柄");
        assert!(
            (top_grip.center().y - block.center().y).abs() < 1.0,
            "手柄中心应对齐块中心：grip={}, block={}",
            top_grip.center().y,
            block.center().y
        );
        // hover_geometry 本身已不接收鼠标 y，同块任意鼠标位置自然得到同一矩形；
        // 再确认短块也使用块中心而不是贴块顶。
        let short = Rect::from_min_size(Pos2::new(120.0, 300.0), Vec2::new(560.0, 24.0));
        let (short_grip, _) =
            hover_geometry(short, viewport, content_left, None).expect("应有手柄");
        assert!(
            (short_grip.center().y - short.center().y).abs() < 1.0,
            "短块手柄也应对齐块中心"
        );
    }

    /// 活动块传入光标矩形时，导轨高度与上下位置必须和光标严格一致，
    /// 而不是按紧凑块矩形内缩后短一截。
    #[test]
    fn active_caret_sets_rail_vertical_bounds() {
        let viewport = Rect::from_min_size(Pos2::new(0.0, 20.0), Vec2::new(800.0, 700.0));
        let block = Rect::from_min_size(Pos2::new(120.0, 60.0), Vec2::new(560.0, 18.0));
        let caret = Rect::from_min_max(Pos2::new(120.0, 54.0), Pos2::new(122.0, 76.0));
        let (_, rail) = hover_geometry(block, viewport, 120.0, Some(caret)).expect("应有手柄");
        let rail = rail.expect("活动块应有导轨");
        assert!(
            (rail.top() - caret.top()).abs() < 0.01
                && (rail.bottom() - caret.bottom()).abs() < 0.01,
            "导轨应与光标同高同位置：rail={rail:?}, caret={caret:?}"
        );
    }

    /// 活动中的紧凑空行（块矩形只有 9px 高）必须让加号与六点手柄的中心
    /// 对齐自定义光标中心（落字后的整行中心），不能取块矩形中心而偏高。
    #[test]
    fn active_caret_center_aligns_plus_and_grip() {
        let viewport = Rect::from_min_size(Pos2::new(0.0, 20.0), Vec2::new(800.0, 700.0));
        let blank = Rect::from_min_size(Pos2::new(120.0, 300.0), Vec2::new(560.0, 9.0));
        let caret_cy = blank.top() + 12.0;
        let caret = Rect::from_min_max(
            Pos2::new(120.0, caret_cy - 10.0),
            Pos2::new(122.0, caret_cy + 10.0),
        );
        let (grip, _) = hover_geometry(blank, viewport, 120.0, Some(caret)).expect("应有手柄");
        assert!(
            (grip.center().y - caret.center().y).abs() <= 0.51,
            "手柄中心应对齐光标中心：grip={}, caret={}",
            grip.center().y,
            caret.center().y
        );
        let (plus, handle) = grip_visual_rects(grip);
        assert!(
            (plus.center().y - caret.center().y).abs() <= 0.51
                && (handle.center().y - caret.center().y).abs() <= 0.51,
            "加号与六点手柄都应和光标中心对齐：plus={}, handle={}, caret={}",
            plus.center().y,
            handle.center().y,
            caret.center().y
        );
    }

    /// 首行块紧贴滚动视口上缘时，手柄仍要对齐块中心，不能被旧的
    /// `viewport.top()+8` 钳制往下推（新建标签页首行按钮偏低就是它导致的）。
    #[test]
    fn first_line_block_grip_aligns_with_block_center_at_viewport_top() {
        let viewport = Rect::from_min_size(Pos2::new(1.0, 168.0), Vec2::new(1270.0, 595.0));
        let line = Rect::from_min_size(Pos2::new(52.8, 168.0), Vec2::new(1143.0, 28.675));
        let (grip, _) = hover_geometry(line, viewport, 52.8, None).expect("应有手柄");
        assert!(
            (grip.center().y - line.center().y).abs() < 0.6,
            "首行手柄中心应贴着块中心：grip={}, block={}",
            grip.center().y,
            line.center().y
        );
        // 视觉盒最多允许比视口上缘多露出 1px，以换取首行光标中心严格对齐。
        let (plus, _) = grip_visual_rects(grip);
        assert!(
            plus.top() >= viewport.top() - 1.01,
            "加号盒最多溢出视口上缘 1px"
        );
        // 紧凑空块（9px）在首行时手柄中心应与空行光标中心
        // （block.top + blank_edit_height/2，默认 16×1.5/2 = 12px）对齐。
        let blank = Rect::from_min_size(Pos2::new(52.8, 168.0), Vec2::new(1143.0, 9.0));
        let (blank_grip, _) = hover_geometry(blank, viewport, 52.8, None).expect("应有手柄");
        let cursor_cy = blank.top() + 12.0;
        assert!(
            (blank_grip.center().y - cursor_cy).abs() < 1.0,
            "空白首行手柄中心应对齐光标中心：grip={}, cursor={}",
            blank_grip.center().y,
            cursor_cy
        );
    }
}
