//! 主编辑区右下角「回到开头」与右上角「前往结尾」的悬浮跳转按钮。
//!
//! 1:1 复刻参考页 `back-to-top-preview.html`（纯 egui 自绘，无 DOM/JS）：
//! - 38×38、圆角 12、145° 三色渐变面 + 顶部径向高光 + 悬停扫光 + 点击涟漪 + 亮边阴影；
//! - 右下 / 右上 150pt 感应区触发，`cubic-bezier(.34,1.56,.64,1)` 弹性出现 / 收起；
//! - 悬停上浮放大、箭头位移、提示气泡从右侧滑入（点击时切「正在回到开头 / 正在前往结尾」）；
//! - 点击后涟漪扩散 + 箭头跳动 0.58s，滚动交给编辑器的平滑滚动动画；
//! - 感应区光晕 118×118 圆角 32，1.8s 呼吸脉冲。
//!
//! 状态机对应参考页脚本：`visible` ≈ `reader.near-start / near-end` class，
//! `click_until` ≈ `is-clicking` + 720ms 点击窗口，隐藏定时器 ≈ `scheduleHide`。

use super::paint::{lerp_color, rounded_contour, submit_mesh};
use crate::editor::cubic_bezier_ease;
use crate::theme::Theme;

// ------------------------------------------------------------------ 尺寸（pt）

/// 按钮本体边长。比参考页的 46 收小一圈，悬浮在正文上更轻，不压住滚动条。
pub(super) const JUMP_BUTTON_SIZE: f32 = 38.0;
/// 按钮圆角（按 38pt 按钮等比收小）。
const RADIUS: f32 = 12.0;
/// 按钮右缘距编辑区卡片右缘：编辑区右侧还有悬浮滚动条，
/// 这里留出约 12pt 空隙（8pt 卡片内边距 + 8.3pt 滚动条 + 呼吸缝），
/// 让两个按钮都不再覆盖滚动条，鼠标可以正常点住滚动条上下拖动。
const EDGE_RIGHT: f32 = 28.0;
/// 右下按钮下缘距编辑区卡片下缘：尽量贴近右下角。
const EDGE_BOTTOM: f32 = 4.0;
/// 右上按钮上缘距编辑区卡片上缘：尽量贴近右上角。
const EDGE_TOP: f32 = 4.0;
/// 感应区：指针距右缘 / 下缘 / 上缘 150pt 以内（参考页 `HOT_ZONE=150`）。
const HOT_ZONE: f32 = 150.0;
/// 编辑区 CentralPanel Frame 的右 / 上 / 下内边距（见 `update.rs` 的 `inner_margin`），
/// 把 `ui.max_rect()` 换算成视觉上的编辑区卡片（参考页 `.reader`）。
const CARD_PAD: f32 = 8.0;
/// 图标尺寸（由参考页 21/46 等比缩到 38pt 按钮）。
const ICON_SIZE: f32 = 17.5;
/// 图标描边：viewBox 内 `stroke-width:2.1` 按 21/24 缩放。
const ICON_STROKE: f32 = 2.1 * ICON_SIZE / 24.0;
/// 感应区光晕尺寸（`.reader.near-start::after{width:118px;height:118px;border-radius:32px}`）。
const GLOW_SIZE: f32 = 118.0;
const GLOW_RADIUS: f32 = 32.0;

// ------------------------------------------------------------------ 节奏（秒）

const SHOW_OPACITY_SECS: f64 = 0.22;
const SHOW_TRANSFORM_SECS: f64 = 0.36;
const FACE_SECS: f64 = 0.24;
const PRESS_SECS: f64 = 0.12;
const SHINE_SECS: f64 = 0.72;
const RIPPLE_SECS: f64 = 0.58;
const ARROW_JUMP_SECS: f64 = 0.58;
const TIP_FADE_SECS: f64 = 0.20;
const TIP_SLIDE_SECS: f64 = 0.24;
const ZONE_PULSE_SECS: f64 = 1.80;
/// 离开感应区后延迟收起（`scheduleHide(item, 260)`）。
const ZONE_DELAY: f64 = 0.26;
/// 指针离开编辑区后延迟收起（`pointerleave → scheduleHide(item, 180)`）。
const READER_LEAVE_DELAY: f64 = 0.18;
/// 指针离开按钮后延迟收起（`pointerleave → scheduleHide(item, 220)`）。
const BTN_LEAVE_DELAY: f64 = 0.22;
/// 点击窗口（`clickTimer = 720ms`）：期间保持 is-clicking / 忙碌文案 / 点击图标。
const CLICK_WINDOW: f64 = 0.72;
/// 点击窗口结束时已到目标位置，则再延迟 420ms 收起（`scheduleHide(item, 420)`）。
const POST_CLICK_DELAY: f64 = 0.42;

/// `cubic-bezier(.34,1.56,.64,1)`：出现 / 收起的弹性回弹曲线（会过冲）。
const SPRING: (f32, f32, f32, f32) = (0.34, 1.56, 0.64, 1.0);
/// CSS `ease`。
const CSS_EASE: (f32, f32, f32, f32) = (0.25, 0.1, 0.25, 1.0);
/// CSS `ease-out`。
const CSS_EASE_OUT: (f32, f32, f32, f32) = (0.0, 0.0, 0.58, 1.0);
/// `cubic-bezier(.22,1,.36,1)`：箭头跳动 / 气泡滑入。
const OUT_QUINT: (f32, f32, f32, f32) = (0.22, 1.0, 0.36, 1.0);

// ------------------------------------------------------------------ 对外类型

/// 编辑区滚动信息（由 `MarkdApp` 从 `EditorState` 读入），用于点击收尾时判断 atTarget。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ScrollInfo {
    pub offset: f32,
    pub content_h: f32,
    pub viewport_h: f32,
}

/// 本帧按钮请求：点击「回到开头」/「前往结尾」后由 app 置位编辑器的滚动请求。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct JumpRequest {
    pub to_start: bool,
    pub to_end: bool,
}

/// 两个按钮的跨帧状态（挂在 `MarkdApp` 上）。
pub(super) struct JumpButtons {
    start: ButtonState,
    end: ButtonState,
    /// 上一帧指针是否在编辑区内（用于检测 pointerleave → 180ms 后收起）。
    was_in_reader: bool,
    /// 上一帧指针位置（对应参考页「指针在感应区内移动就 showButton、清掉 hideTimer」）。
    last_pointer: Option<egui::Pos2>,
    /// 最近一帧按钮本体（未变换）的屏幕矩形，测试用它定位与点击。
    pub(super) last_start_rect: egui::Rect,
    pub(super) last_end_rect: egui::Rect,
}

impl Default for JumpButtons {
    fn default() -> Self {
        Self {
            start: ButtonState::default(),
            end: ButtonState::default(),
            was_in_reader: false,
            last_pointer: None,
            last_start_rect: egui::Rect::NOTHING,
            last_end_rect: egui::Rect::NOTHING,
        }
    }
}

impl JumpButtons {
    /// 按钮处于可见或点击窗口内（`pointer-events: auto`）时为 true。
    pub(super) fn start_active(&self) -> bool {
        self.start.visible || self.start.click_until.is_some()
    }
    pub(super) fn end_active(&self) -> bool {
        self.end.visible || self.end.click_until.is_some()
    }
}

/// 两个按钮的预定矩形（相对 `editor_inner`，与 [`show_jump_buttons`] 的几何完全一致），
/// 外扩 5pt 覆盖悬停上浮 / 放大后的实际占位。app 在调 `show_editor` 之前用它当
/// `EditorState::pointer_guard`，让编辑器基于几何的点击判定避开悬浮按钮。
pub(super) fn reserve_rects(editor_inner: egui::Rect) -> (egui::Rect, egui::Rect) {
    let reader = egui::Rect::from_min_max(
        egui::pos2(editor_inner.left(), editor_inner.top() - CARD_PAD),
        egui::pos2(
            editor_inner.right() + CARD_PAD,
            editor_inner.bottom() + CARD_PAD,
        ),
    );
    let start = egui::Rect::from_min_size(
        egui::pos2(
            reader.right() - EDGE_RIGHT - JUMP_BUTTON_SIZE,
            reader.bottom() - EDGE_BOTTOM - JUMP_BUTTON_SIZE,
        ),
        egui::vec2(JUMP_BUTTON_SIZE, JUMP_BUTTON_SIZE),
    );
    let end = egui::Rect::from_min_size(
        egui::pos2(
            reader.right() - EDGE_RIGHT - JUMP_BUTTON_SIZE,
            reader.top() + EDGE_TOP,
        ),
        egui::vec2(JUMP_BUTTON_SIZE, JUMP_BUTTON_SIZE),
    );
    (start.expand(5.0), end.expand(5.0))
}

#[cfg(test)]
impl JumpButtons {
    /// 测试用：两个按钮当前是否处于「显示（≡ reader.near-start / near-end class 在）」。
    pub(super) fn start_visible(&self) -> bool {
        self.start.visible
    }
    pub(super) fn end_visible(&self) -> bool {
        self.end.visible
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    ToStart,
    ToEnd,
}

impl Kind {
    fn id(self) -> u8 {
        match self {
            Kind::ToStart => 0,
            Kind::ToEnd => 1,
        }
    }
}

/// 参考页 CSS 变量在两套主题下的取值。
struct JumpPalette {
    /// `--glow`（感应区光晕）。
    glow: egui::Color32,
    /// `--line-strong`（气泡描边）。
    line_strong: egui::Color32,
    /// `--menu-bg`（气泡底色）。参考页叠加了 `backdrop-filter: blur(14px)`，
    /// egui 没有背景模糊，这里略提高不透明度（.96）保证压在正文上也清晰可读。
    menu_bg: egui::Color32,
    /// `--ink`（气泡文字）。
    ink: egui::Color32,
    /// `--primary`（悬停光环 `color-mix(primary 13%)`）。
    primary: egui::Color32,
}

impl JumpPalette {
    fn for_theme(theme: &Theme) -> Self {
        if theme.kind.is_dark() {
            Self {
                glow: egui::Color32::from_rgba_unmultiplied(139, 147, 255, 82), // rgba(139,147,255,.32)
                line_strong: egui::Color32::from_rgba_unmultiplied(255, 255, 255, 33), // .13
                menu_bg: egui::Color32::from_rgba_unmultiplied(27, 34, 56, 245),
                ink: egui::Color32::from_rgb(0xe7, 0xeb, 0xf5),
                primary: egui::Color32::from_rgb(0x8b, 0x93, 0xff),
            }
        } else {
            Self {
                glow: egui::Color32::from_rgba_unmultiplied(99, 102, 241, 56), // .22
                line_strong: egui::Color32::from_rgba_unmultiplied(20, 30, 60, 31), // .12
                menu_bg: egui::Color32::from_rgba_unmultiplied(255, 255, 255, 245),
                ink: egui::Color32::from_rgb(0x1b, 0x22, 0x33),
                primary: egui::Color32::from_rgb(0x63, 0x66, 0xf1),
            }
        }
    }
}

// ------------------------------------------------------------------ 动画原语

/// 0↔1 的过渡（记录起点 / 终点 / 起始时刻 / 基准时长）。
/// 同一段过渡里可分别按不同时长与缓动取值（如透明度 .22s ease、位移 .36s 弹簧）。
#[derive(Clone, Copy, Debug)]
struct Presence {
    from: f32,
    to: f32,
    start: f64,
    /// 捕获当前值时用的线性时长（= 该过渡里最长的那段）。
    dur: f64,
}

impl Presence {
    fn new(dur: f64) -> Self {
        Self {
            from: 0.0,
            to: 0.0,
            start: f64::NEG_INFINITY,
            dur,
        }
    }

    fn retarget(&mut self, to: f32, now: f64) {
        let to = to.clamp(0.0, 1.0);
        if (self.to - to).abs() < 1e-4 {
            return;
        }
        let p = ((now - self.start) / self.dur).clamp(0.0, 1.0) as f32;
        self.from = (self.from + (self.to - self.from) * p).clamp(0.0, 1.0);
        self.to = to;
        self.start = now;
    }

    fn eased(&self, now: f64, dur: f64, curve: (f32, f32, f32, f32)) -> f32 {
        let p = ((now - self.start) / dur).clamp(0.0, 1.0) as f32;
        self.from + (self.to - self.from) * cubic_bezier_ease(p, curve)
    }

    fn running(&self, now: f64) -> bool {
        now < self.start + self.dur
    }
}

/// 单段过渡（按下反馈 0.12s ease）。
#[derive(Clone, Copy, Debug)]
struct Tween {
    from: f32,
    to: f32,
    start: f64,
    dur: f64,
}

impl Tween {
    fn new(dur: f64) -> Self {
        Self {
            from: 0.0,
            to: 0.0,
            start: f64::NEG_INFINITY,
            dur,
        }
    }

    fn retarget(&mut self, to: f32, now: f64, dur: f64) {
        if (self.to - to).abs() < 1e-4 {
            return;
        }
        let p = ((now - self.start) / self.dur).clamp(0.0, 1.0) as f32;
        self.from += (self.to - self.from) * p;
        self.to = to;
        self.start = now;
        self.dur = dur;
    }

    fn value(&self, now: f64) -> f32 {
        let p = ((now - self.start) / self.dur).clamp(0.0, 1.0) as f32;
        self.from + (self.to - self.from) * cubic_bezier_ease(p, CSS_EASE)
    }

    fn running(&self, now: f64) -> bool {
        now < self.start + self.dur
    }
}

/// 单个按钮的状态。
struct ButtonState {
    /// 出现 / 收起（对应 class 切换，`.22s ease` 透明度 + `.36s` 弹簧位移缩放旋转）。
    presence: Presence,
    /// 逻辑可见（≈ `reader.near-start` / `near-end` class 是否在）。
    visible: bool,
    /// 计划收起时刻（对应 `hideTimer`）。
    hide_at: Option<f64>,
    /// 上一帧是否悬停（检测 pointerenter / pointerleave）。
    hovered: bool,
    /// 悬停进度（0→1，`.36s` 弹簧）。
    hover: Presence,
    /// 按下进度（0→1，`.12s`）。
    press: Tween,
    /// 点击窗口结束时刻（`is-clicking` + 忙碌文案 + 箭头跳动 + 涟漪）。
    click_until: Option<f64>,
    /// 箭头跳动动画起点（0.58s）。
    jump_start: Option<f64>,
    /// 涟漪：点击点相对按钮左上角的局部坐标 + 开始时刻。
    ripple: Option<(egui::Pos2, f64)>,
    /// 扫光动画开始时刻（悬停进入时触发，0.72s）。
    shine_start: Option<f64>,
    /// 感应区光晕脉冲起点（每次 zone class 从无到有时重置）。
    zone_start: f64,
    /// 气泡显示进度（悬停或点击窗口内为 1）。
    tip: Presence,
    /// 上一帧指针是否在本按钮的感应区内（进入感应区 / 区内移动才触发 show）。
    was_in_zone: bool,
}

impl Default for ButtonState {
    fn default() -> Self {
        Self {
            presence: Presence::new(SHOW_TRANSFORM_SECS),
            visible: false,
            hide_at: None,
            hovered: false,
            hover: Presence::new(SHOW_TRANSFORM_SECS),
            press: Tween::new(PRESS_SECS),
            click_until: None,
            jump_start: None,
            ripple: None,
            shine_start: None,
            zone_start: f64::NEG_INFINITY,
            tip: Presence::new(TIP_SLIDE_SECS),
            was_in_zone: false,
        }
    }
}

impl ButtonState {
    /// `showButton(item)`：清掉隐藏定时器并让按钮可见（弹性出现）。
    fn show(&mut self, now: f64) {
        self.hide_at = None;
        if !self.visible {
            self.visible = true;
            self.presence.retarget(1.0, now);
            self.zone_start = now;
        }
    }

    /// `scheduleHide(item, delay)`：延迟到点后再检查是否真的收起。
    fn schedule_hide(&mut self, now: f64, delay: f64) {
        self.hide_at = Some(now + delay);
    }

    /// 真正收起（移除 zone class）。
    fn hide(&mut self, now: f64) {
        self.visible = false;
        self.presence.retarget(0.0, now);
        self.ripple = None;
        self.jump_start = None;
        self.shine_start = None;
    }

    /// 由配置 / 右键菜单关闭：连点击窗口、悬停态和提示气泡一起清掉，
    /// 避免关掉后反应仍留着 `click_until` 导致按钮在感应区里继续可交互。
    fn force_hide(&mut self, now: f64) {
        self.hide(now);
        self.hide_at = None;
        self.click_until = None;
        self.hovered = false;
        self.was_in_zone = false;
        self.hover.retarget(0.0, now);
        self.press.retarget(0.0, now, PRESS_SECS);
        self.tip.retarget(0.0, now);
    }

    fn anims_running(&self, now: f64) -> bool {
        self.presence.running(now)
            || self.hover.running(now)
            || self.press.running(now)
            || self.tip.running(now)
            || self.click_until.is_some()
            || self.shine_start.is_some_and(|t| now < t + SHINE_SECS)
            || self.jump_start.is_some_and(|t| now < t + ARROW_JUMP_SECS)
            || self.ripple.is_some_and(|(_, t)| now < t + RIPPLE_SECS)
    }
}

// ------------------------------------------------------------------ 入口

/// 在主编辑区（`ui` 为 CentralPanel 的编辑区 Ui，`editor_inner` = `ui.max_rect()`）
/// 绘制两个悬浮跳转按钮并处理感应区 / 悬停 / 点击。
///
/// 返回本帧的点击请求（`to_start` → 平滑回到开头；`to_end` → 平滑前往结尾）。
pub(super) fn show_jump_buttons(
    ui: &egui::Ui,
    editor_inner: egui::Rect,
    scroll: ScrollInfo,
    theme: &Theme,
    show_start: &mut bool,
    show_end: &mut bool,
    state: &mut JumpButtons,
) -> (JumpRequest, bool) {
    let ctx = ui.ctx();
    let now = ctx.input(|i| i.time);
    let pointer = ctx.input(|i| i.pointer.hover_pos());

    // 编辑区卡片（参考页 `.reader`）：CentralPanel Frame 的右 / 上 / 下各 8pt 内边距之外。
    let reader = egui::Rect::from_min_max(
        egui::pos2(editor_inner.left(), editor_inner.top() - CARD_PAD),
        egui::pos2(
            editor_inner.right() + CARD_PAD,
            editor_inner.bottom() + CARD_PAD,
        ),
    );
    let base_start = egui::Rect::from_min_size(
        egui::pos2(
            reader.right() - EDGE_RIGHT - JUMP_BUTTON_SIZE,
            reader.bottom() - EDGE_BOTTOM - JUMP_BUTTON_SIZE,
        ),
        egui::vec2(JUMP_BUTTON_SIZE, JUMP_BUTTON_SIZE),
    );
    let base_end = egui::Rect::from_min_size(
        egui::pos2(
            reader.right() - EDGE_RIGHT - JUMP_BUTTON_SIZE,
            reader.top() + EDGE_TOP,
        ),
        egui::vec2(JUMP_BUTTON_SIZE, JUMP_BUTTON_SIZE),
    );
    state.last_start_rect = base_start;
    state.last_end_rect = base_end;

    // 感应区：参考页在 reader 的 pointermove 里按指针到右缘 / 下缘 / 上缘的距离判断。
    let in_reader = pointer.is_some_and(|p| reader.contains(p));
    let near_right = pointer.is_some_and(|p| p.x >= reader.right() - HOT_ZONE);
    let in_zone_start =
        in_reader && near_right && pointer.is_some_and(|p| p.y >= reader.bottom() - HOT_ZONE);
    let in_zone_end =
        in_reader && near_right && pointer.is_some_and(|p| p.y <= reader.top() + HOT_ZONE);
    let just_left_reader = state.was_in_reader && !in_reader;
    state.was_in_reader = in_reader;
    // 参考页的 showButton / scheduleHide 挂在 `pointermove` 上：指针不动时不会刷新 hideTimer
    // （否则点击到达目标后安排的 420ms 收起会被每帧的「仍在感应区」不断顶掉）。
    let pointer_moved = pointer != state.last_pointer;
    state.last_pointer = pointer;

    let pal = JumpPalette::for_theme(theme);
    let mut req = JumpRequest::default();
    let mut prefs_changed = false;
    let mut wake: Option<f64> = None;

    for kind in [Kind::ToStart, Kind::ToEnd] {
        let (st, base, in_zone, at_target, allowed) = match kind {
            Kind::ToStart => (
                &mut state.start,
                base_start,
                in_zone_start,
                scroll.offset <= 2.0,
                &mut *show_start,
            ),
            Kind::ToEnd => {
                let at_end = scroll.content_h <= scroll.viewport_h
                    || scroll.offset + scroll.viewport_h >= scroll.content_h - 2.0;
                (
                    &mut state.end,
                    base_end,
                    in_zone_end,
                    at_end,
                    &mut *show_end,
                )
            }
        };

        // 设置或右键菜单里关掉之后：连悬停 / 点击窗口一起清掉，不再响应感应区。
        if !*allowed {
            if st.visible || st.click_until.is_some() || st.hovered || st.hide_at.is_some() {
                st.force_hide(now);
            }
            continue;
        }
        let item_label = match kind {
            Kind::ToStart => "回到开头",
            Kind::ToEnd => "前往结尾",
        };

        // ---- 感应区事件（reader pointermove / pointerleave）----
        if in_reader && in_zone {
            if pointer_moved || !st.was_in_zone {
                st.show(now);
            }
        } else if in_reader {
            if pointer_moved || st.was_in_zone {
                st.schedule_hide(now, ZONE_DELAY);
            }
        } else if just_left_reader {
            st.schedule_hide(now, READER_LEAVE_DELAY);
        }
        st.was_in_zone = in_zone;

        // ---- 按钮交互（pointer-events: auto 只在 class 在或 is-clicking 时生效）----
        let clicking = st.click_until.is_some_and(|t| now < t);
        let interactive = st.visible || clicking;
        let (hovered, pressed, clicked) = if interactive {
            let resp = ui.interact(
                base,
                ui.scope_id().with(("markd_jump_btn", kind.id())),
                egui::Sense::click(),
            );
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            // 右键菜单：切换「默认显示」或直接隐藏此按钮（持久化到配置）。
            resp.context_menu(|ui| {
                ui.set_min_width(236.0);
                let mut checked = *allowed;
                if ui
                    .checkbox(&mut checked, format!("默认显示「{item_label}」按钮"))
                    .changed()
                {
                    *allowed = checked;
                    prefs_changed = true;
                    if !checked {
                        st.force_hide(now);
                    }
                    ui.close();
                }
                if ui.button(format!("隐藏「{item_label}」按钮")).clicked() {
                    *allowed = false;
                    prefs_changed = true;
                    st.force_hide(now);
                    ui.close();
                }
                ui.separator();
                ui.label(
                    egui::RichText::new("可在「设置 → 个性化」中重新开启")
                        .small()
                        .color(theme.dim),
                );
            });
            if !*allowed {
                st.force_hide(now);
                continue;
            }
            (
                resp.hovered(),
                resp.is_pointer_button_down_on(),
                resp.clicked(),
            )
        } else {
            (false, false, false)
        };

        // pointerenter → show + 触发扫光；pointerleave → 220ms 后收起
        if hovered && !st.hovered {
            st.show(now);
            st.shine_start = Some(now);
        } else if !hovered && st.hovered {
            st.schedule_hide(now, BTN_LEAVE_DELAY);
        }
        st.hovered = hovered;

        // click：涟漪 + 箭头跳动 + 忙碌文案 + 平滑滚动请求
        if clicked {
            let local = pointer
                .map(|p| p - base.min)
                .unwrap_or(egui::vec2(JUMP_BUTTON_SIZE * 0.5, JUMP_BUTTON_SIZE * 0.5));
            st.ripple = Some((
                egui::pos2(
                    local.x.clamp(0.0, JUMP_BUTTON_SIZE),
                    local.y.clamp(0.0, JUMP_BUTTON_SIZE),
                ),
                now,
            ));
            st.jump_start = Some(now);
            st.click_until = Some(now + CLICK_WINDOW);
            st.hide_at = None;
            st.show(now);
            match kind {
                Kind::ToStart => req.to_start = true,
                Kind::ToEnd => req.to_end = true,
            }
        }

        // clickTimer 到期：摘掉 is-clicking、忙碌文案回 idle；已到达目标则 420ms 后收起
        if let Some(t) = st.click_until {
            if now >= t {
                st.click_until = None;
                st.jump_start = None;
                if at_target {
                    st.schedule_hide(now, POST_CLICK_DELAY);
                }
            }
        }

        // hideTimer 到期：没悬停且不在点击窗口里 → 收起
        if let Some(t) = st.hide_at {
            if now >= t {
                st.hide_at = None;
                if !st.hovered && st.click_until.is_none() {
                    st.hide(now);
                }
            }
        }

        // 过渡目标
        st.hover.retarget(if hovered { 1.0 } else { 0.0 }, now);
        st.press
            .retarget(if pressed { 1.0 } else { 0.0 }, now, PRESS_SECS);
        let tip_target = if hovered || st.click_until.is_some() {
            1.0
        } else {
            0.0
        };
        st.tip.retarget(tip_target, now);

        // ---- 绘制 ----
        let busy = st.click_until.is_some();
        let tip_text = match (kind, busy) {
            (Kind::ToStart, true) => "正在回到开头",
            (Kind::ToStart, false) => "回到开头",
            (Kind::ToEnd, true) => "正在前往结尾",
            (Kind::ToEnd, false) => "前往结尾",
        };
        paint_button(ui, reader, base, kind, st, now, &pal, tip_text);

        // ---- 下一帧重绘调度 ----
        if let Some(t) = st.hide_at {
            wake = Some(wake.map_or(t, |w| w.min(t)));
        }
        if st.visible || st.anims_running(now) {
            let t = now + 1.0 / 60.0;
            wake = Some(wake.map_or(t, |w| w.min(t)));
        }
    }

    if let Some(t) = wake {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((t - now).max(0.0)));
    }
    (req, prefs_changed)
}

// ------------------------------------------------------------------ 绘制：按钮

/// 平面变换：绕 `center` 旋转 / 缩放后平移（对应 CSS `translateY() scale() rotate()`）。
#[derive(Clone, Copy)]
struct Xf {
    center: egui::Pos2,
    offset: egui::Vec2,
    scale: f32,
    rot: f32,
}

impl Xf {
    fn point(&self, p: egui::Pos2) -> egui::Pos2 {
        let d = (p - self.center) * self.scale;
        let (s, c) = self.rot.sin_cos();
        self.center + egui::vec2(d.x * c - d.y * s, d.x * s + d.y * c) + self.offset
    }
}

/// `f` 为按钮本体局部坐标（未变换），`opacity` 是出现动画的整体透明度。
fn paint_button(
    ui: &egui::Ui,
    reader: egui::Rect,
    base: egui::Rect,
    kind: Kind,
    st: &ButtonState,
    now: f64,
    pal: &JumpPalette,
    tip_text: &str,
) {
    // 阴影 / 光晕会超出编辑区内边距 8pt，但参考页 `.reader{overflow:hidden}` 把它裁在
    // 编辑区卡片内，这里用同样的裁剪范围（并集保底，避免裁掉 Ui 自身区域）。
    let painter = ui.painter().with_clip_rect(ui.clip_rect().union(reader));

    // 1) 感应区光晕：`.reader.near-start::after` / `.reader.near-end::before`
    if st.visible {
        paint_zone_glow(&painter, reader, kind, st, now, pal);
    }

    // 2) 出现 / 收起的整体透明度
    let opacity = st
        .presence
        .eased(now, SHOW_OPACITY_SECS, CSS_EASE)
        .clamp(0.0, 1.0);

    // 3) 提示气泡（父元素 opacity 会乘到子元素上）
    paint_tip(&painter, base, st, now, pal, opacity, tip_text);

    if opacity <= 0.002 {
        return;
    }

    // ---- transform：出现弹簧 + 悬停上浮放大 + 按下缩小 ----
    let pf = st.presence.eased(now, SHOW_TRANSFORM_SECS, SPRING);
    let hover_tf = st.hover.eased(now, SHOW_TRANSFORM_SECS, SPRING);
    let press_t = st.press.value(now).clamp(0.0, 1.0);
    let hover_glow = st.hover.eased(now, FACE_SECS, CSS_EASE).clamp(0.0, 1.0);

    // to-start 隐藏态 translateY(16px) rotate(-8deg)；to-end translateY(-16px) rotate(8deg)
    let dir = match kind {
        Kind::ToStart => 1.0_f32,
        Kind::ToEnd => -1.0_f32,
    };
    let hidden_ty = dir * 16.0 * (1.0 - pf);
    let rot = -dir * 8.0_f32.to_radians() * (1.0 - pf);
    let base_scale = 0.78 + 0.22 * pf;
    // hover：translateY(-3px) scale(1.06)；active：translateY(0) scale(.91)
    let hov_ty = -3.0 * hover_tf * (1.0 - press_t);
    let hov_scale = (1.0 + 0.06 * hover_tf) * (1.0 - press_t) + 0.91 * press_t;
    let xf = Xf {
        center: base.center(),
        offset: egui::vec2(0.0, hidden_ty + hov_ty),
        scale: base_scale * hov_scale,
        rot,
    };

    // ---- 按钮面渐变（hover 时 filter: saturate(1.08) brightness(1.04)）----
    let sat = 1.0 + 0.08 * hover_glow;
    let bright = 1.0 + 0.04 * hover_glow;
    let c0 = with_opacity(
        adjust_color(egui::Color32::from_rgb(0x85, 0x8b, 0xff), sat, bright),
        opacity,
    );
    let c1 = with_opacity(
        adjust_color(egui::Color32::from_rgb(0x63, 0x66, 0xf1), sat, bright),
        opacity,
    );
    let c2 = with_opacity(
        adjust_color(egui::Color32::from_rgb(0x8b, 0x5c, 0xf6), sat, bright),
        opacity,
    );
    // linear-gradient(145deg, c0 0%, c1 48%, c2 100%)
    let ang = 145.0_f32.to_radians();
    let gdir = egui::vec2(ang.sin(), -ang.cos());
    let glen = JUMP_BUTTON_SIZE * (gdir.x.abs() + gdir.y.abs());
    let grad_at = |p: egui::Pos2| -> egui::Color32 {
        let t = (0.5 + (p - base.center()).dot(gdir) / glen).clamp(0.0, 1.0);
        if t <= 0.48 {
            lerp_color(c0, c1, t / 0.48)
        } else {
            lerp_color(c1, c2, (t - 0.48) / 0.52)
        }
    };

    // 外阴影 + 悬停光环（垫在按钮面下面）
    paint_face_shadow(&painter, base, &xf, hover_glow, opacity, pal);

    // 渐变按钮面
    paint_face(&painter, base, RADIUS, &xf, grad_at);

    // `.bt-face::after`：radial-gradient(120% 80% at 20% 0%, rgba(255,255,255,.28), transparent 58%)
    paint_radial_grid(
        &painter,
        base,
        RADIUS,
        egui::pos2(base.left() + 0.20 * JUMP_BUTTON_SIZE, base.top()),
        1.20 * JUMP_BUTTON_SIZE,
        0.80 * JUMP_BUTTON_SIZE,
        0.58,
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 71),
        opacity,
        12,
        |p| xf.point(p),
    );

    // 悬停扫光 `.bt-shine`（btShine .72s ease，-180% → 360%）
    if let Some(t0) = st.shine_start {
        let p = ((now - t0) / SHINE_SECS) as f32;
        if p < 1.0 {
            let e = cubic_bezier_ease(p.clamp(0.0, 1.0), CSS_EASE);
            let frac = -1.80 + 5.40 * e; // translateX 的倍数（相对自身宽 38%）
            paint_shine(&painter, base, &xf, frac * 0.38 * JUMP_BUTTON_SIZE, opacity);
        }
    }

    // 点击涟漪 `.bt-ripple`（18×18 白点 scale 0→3.2、opacity→0，.58s ease-out）
    if let Some((local, t0)) = st.ripple {
        let p = ((now - t0) / RIPPLE_SECS) as f32;
        if p < 1.0 {
            let e = cubic_bezier_ease(p.clamp(0.0, 1.0), CSS_EASE_OUT);
            let radius = 9.0 * 3.2 * e;
            let alpha = (1.0 - e) * 0.52 * opacity;
            if radius > 0.1 && alpha > 0.002 {
                let clip = rounded_contour(base, RADIUS);
                let poly = clip_convex(&circle_poly(local, radius), &clip);
                let fill = egui::Color32::from_rgba_unmultiplied(
                    255,
                    255,
                    255,
                    (alpha * 255.0).round() as u8,
                );
                paint_poly(&painter, &poly, |p| xf.point(p), |_| fill);
            }
        }
    }

    // 图标 `.bt-icon`（z-index 2，箭头部分带悬停 / 跳动位移）
    paint_icon(&painter, base, kind, &xf, now, st, hover_tf, opacity);

    // 内高光与 1pt 半透明描边（`inset 0 1px 0`、`inset 0 -1px 0`、`border:1px solid rgba(255,255,255,.24)`）
    paint_face_edges(&painter, base, &xf, hover_glow, opacity);
}

/// 感应区光晕：118×118 圆角 32，`radial-gradient(circle at 78% 78%/22%, var(--glow), transparent 68%)`，
/// 1.8s ease-in-out 无限脉冲（opacity .28↔.62，scale .96↔1.04）。
fn paint_zone_glow(
    painter: &egui::Painter,
    reader: egui::Rect,
    kind: Kind,
    st: &ButtonState,
    now: f64,
    pal: &JumpPalette,
) {
    let p = ((now - st.zone_start) / ZONE_PULSE_SECS).rem_euclid(1.0) as f32;
    let ease = 0.5 - 0.5 * (std::f32::consts::TAU * p).cos();
    let strength = 0.28 + 0.34 * ease;
    let s = 0.96 + 0.08 * ease;
    let raw = match kind {
        Kind::ToStart => egui::Rect::from_min_size(
            egui::pos2(
                reader.right() - (EDGE_RIGHT + 6.0) - GLOW_SIZE,
                reader.bottom() - 8.0 - GLOW_SIZE,
            ),
            egui::vec2(GLOW_SIZE, GLOW_SIZE),
        ),
        Kind::ToEnd => egui::Rect::from_min_size(
            egui::pos2(
                reader.right() - (EDGE_RIGHT + 6.0) - GLOW_SIZE,
                reader.top() + 8.0,
            ),
            egui::vec2(GLOW_SIZE, GLOW_SIZE),
        ),
    };
    let rect = egui::Rect::from_center_size(raw.center(), raw.size() * s);
    let center = match kind {
        Kind::ToStart => egui::pos2(
            rect.left() + 0.78 * rect.width(),
            rect.top() + 0.78 * rect.height(),
        ),
        Kind::ToEnd => egui::pos2(
            rect.left() + 0.78 * rect.width(),
            rect.top() + 0.22 * rect.height(),
        ),
    };
    // circle → 默认 farthest-corner：到最远角（左 / 下）的距离 = 0.78√2 · 边长
    let far = rect.width() * 0.78 * std::f32::consts::SQRT_2;
    paint_radial_grid(
        painter,
        rect,
        GLOW_RADIUS * s,
        center,
        far,
        far,
        0.68,
        pal.glow,
        strength,
        16,
        |p| p,
    );
}

/// 阴影：基础 `0 14px 28px -11px rgba(79,70,229,.68)`，悬停 `0 19px 36px -12px rgba(99,102,241,.78)`
/// + 5px 光环 `color-mix(primary 13%)`。
fn paint_face_shadow(
    painter: &egui::Painter,
    base: egui::Rect,
    xf: &Xf,
    hover_glow: f32,
    opacity: f32,
    pal: &JumpPalette,
) {
    let hg = hover_glow.clamp(0.0, 1.0);
    let size_k = JUMP_BUTTON_SIZE / 46.0;
    let c = base.center() + xf.offset;
    let size = base.size() * xf.scale;
    let off_y = lerp(14.0, 19.0, hg) * size_k * xf.scale;
    let spread_base = lerp(11.0, 12.0, hg) * size_k;
    let spread = spread_base * xf.scale;
    let blur = lerp(28.0, 36.0, hg) * size_k * xf.scale;
    let col = lerp_color(
        egui::Color32::from_rgba_unmultiplied(79, 70, 229, 173), // .68
        egui::Color32::from_rgba_unmultiplied(99, 102, 241, 199), // .78
        hg,
    );
    let col = with_opacity(col, opacity);
    let rect = egui::Rect::from_center_size(c + egui::vec2(0.0, off_y), size).shrink(spread);
    let radius = ((RADIUS - spread_base).max(0.0) * xf.scale)
        .round()
        .clamp(0.0, 255.0) as u8;
    if rect.width() > 1.0 && rect.height() > 1.0 {
        let mut shape =
            egui::epaint::RectShape::filled(rect, egui::CornerRadius::same(radius), col);
        shape.blur_width = blur;
        painter.add(egui::Shape::Rect(shape));
    }

    // hover：box-shadow 0 0 0 5px color-mix(in srgb, var(--primary) 13%, transparent)
    if hg > 0.01 {
        let w = 5.0 / xf.scale.max(0.01);
        let outer = rounded_contour(base.expand(w), RADIUS + w);
        let inner = rounded_contour(base, RADIUS);
        let [r, g, b, _] = pal.primary.to_srgba_unmultiplied();
        let col = egui::Color32::from_rgba_unmultiplied(
            r,
            g,
            b,
            (0.13 * hg * opacity * 255.0).round() as u8,
        );
        paint_ring(painter, &outer, &inner, col, |p| xf.point(p));
    }
}

/// 扫光：`linear-gradient(100deg, transparent, rgba(255,255,255,.42), transparent)`，
/// 绝对定位 top:-30% bottom:-30% width:38% left:0，`skewX(-18deg)` 后相对自身宽度平移 `tx`。
fn paint_shine(painter: &egui::Painter, base: egui::Rect, xf: &Xf, tx: f32, opacity: f32) {
    let w_s = 0.38 * JUMP_BUTTON_SIZE;
    let h_s = 1.60 * JUMP_BUTTON_SIZE;
    let left = base.left();
    let top = base.top() - 0.30 * JUMP_BUTTON_SIZE;
    let es_center = egui::pos2(left + w_s * 0.5, top + h_s * 0.5);
    let k = 18.0_f32.to_radians().tan();
    // 元素坐标 → 按钮局部坐标：绕元素中心 skewX(-18deg)，再 translateX(tx)
    let to_local = |p: egui::Pos2| -> egui::Pos2 {
        let d = p - es_center;
        egui::pos2(es_center.x + d.x - k * d.y + tx, es_center.y + d.y)
    };
    let corners = [
        egui::pos2(left, top),
        egui::pos2(left + w_s, top),
        egui::pos2(left + w_s, top + h_s),
        egui::pos2(left, top + h_s),
    ];
    let quad: Vec<egui::Pos2> = corners.iter().map(|&p| to_local(p)).collect();
    let clip = rounded_contour(base, RADIUS);
    let poly = clip_convex(&quad, &clip);
    if poly.len() < 3 {
        return;
    }
    let ang = 100.0_f32.to_radians();
    let gdir = egui::vec2(ang.sin(), -ang.cos());
    let glen = w_s * gdir.x.abs() + h_s * gdir.y.abs();
    let col_at = |p_local: egui::Pos2| -> egui::Color32 {
        // 逆变换回元素坐标，按渐变方向取 0 → .42 → 0 的透明度
        let d = p_local - es_center;
        let p_elem = egui::pos2(es_center.x + d.x + k * d.y - tx, es_center.y + d.y);
        let t = (0.5 + (p_elem - es_center).dot(gdir) / glen).clamp(0.0, 1.0);
        let a = if t <= 0.5 { t / 0.5 } else { (1.0 - t) / 0.5 } * 0.42 * opacity;
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, (a * 255.0).round() as u8)
    };
    paint_poly(painter, &poly, |p| xf.point(p), col_at);
}

/// 图标（viewBox 24、21×21、白色圆角描边、`overflow:visible`）。
/// 箭头（`.bt-arrow`）在悬停时上 / 下移 1.4pt，点击时按 btArrowJumpUp / Down 跳动 0.58s。
fn paint_icon(
    painter: &egui::Painter,
    base: egui::Rect,
    kind: Kind,
    xf: &Xf,
    now: f64,
    st: &ButtonState,
    hover_tf: f32,
    opacity: f32,
) {
    let color =
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, (opacity * 255.0).round() as u8);
    let w = ICON_STROKE * xf.scale;
    let s = ICON_SIZE / 24.0;
    let c = base.center();
    let map = |x: f32, y: f32, dy: f32| -> egui::Pos2 {
        let local = egui::pos2(c.x + (x - 12.0) * s, c.y + (y - 12.0) * s + dy);
        xf.point(local)
    };
    let dy = arrow_offset(kind, now, st, hover_tf);
    match kind {
        Kind::ToStart => {
            // M5 4.5h14
            paint_round_stroke(
                painter,
                &[map(5.0, 4.5, 0.0), map(19.0, 4.5, 0.0)],
                w,
                color,
            );
            // M12 19.5V8 + m6.8 13.2 5.2-5.2 5.2 5.2
            paint_round_stroke(
                painter,
                &[map(12.0, 19.5, dy), map(12.0, 8.0, dy)],
                w,
                color,
            );
            paint_round_stroke(
                painter,
                &[map(6.8, 13.2, dy), map(12.0, 8.0, dy), map(17.2, 13.2, dy)],
                w,
                color,
            );
        }
        Kind::ToEnd => {
            // M5 19.5h14
            paint_round_stroke(
                painter,
                &[map(5.0, 19.5, 0.0), map(19.0, 19.5, 0.0)],
                w,
                color,
            );
            // M12 4.5V16 + m6.8 10.8 5.2 5.2 5.2-5.2
            paint_round_stroke(
                painter,
                &[map(12.0, 4.5, dy), map(12.0, 16.0, dy)],
                w,
                color,
            );
            paint_round_stroke(
                painter,
                &[map(6.8, 10.8, dy), map(12.0, 16.0, dy), map(17.2, 10.8, dy)],
                w,
                color,
            );
        }
    }
}

/// 箭头纵向位移：跳动动画（0% →0、38% →±4.2、68% →∓0.8、100% →0，每段 OUT_QUINT 缓动）
/// 优先，否则为悬停位移（to-start -1.4pt，to-end +1.4pt）。
fn arrow_offset(kind: Kind, now: f64, st: &ButtonState, hover_tf: f32) -> f32 {
    if let Some(t0) = st.jump_start {
        let p = ((now - t0) / ARROW_JUMP_SECS) as f32;
        if p < 1.0 {
            let (v1, v2) = match kind {
                Kind::ToStart => (-4.2_f32, 0.8_f32),
                Kind::ToEnd => (4.2_f32, -0.8_f32),
            };
            return if p < 0.38 {
                v1 * cubic_bezier_ease(p / 0.38, OUT_QUINT)
            } else if p < 0.68 {
                let e = cubic_bezier_ease((p - 0.38) / 0.30, OUT_QUINT);
                v1 + (v2 - v1) * e
            } else {
                let e = cubic_bezier_ease((p - 0.68) / 0.32, OUT_QUINT);
                v2 * (1.0 - e)
            };
        }
    }
    hover_tf
        * match kind {
            Kind::ToStart => -1.4,
            Kind::ToEnd => 1.4,
        }
}

/// 按钮面的内高光（上白 / 下暗）与 1pt 半透明描边。
fn paint_face_edges(
    painter: &egui::Painter,
    base: egui::Rect,
    xf: &Xf,
    hover_glow: f32,
    opacity: f32,
) {
    // inset 0 1px 0 rgba(255,255,255,.36)（悬停 .42）
    let top_a = lerp(0.36, 0.42, hover_glow.clamp(0.0, 1.0));
    let top_col = egui::Color32::from_rgba_unmultiplied(
        255,
        255,
        255,
        (top_a * opacity * 255.0).round() as u8,
    );
    let inset = RADIUS + 3.0;
    paint_poly(
        painter,
        &egui::Rect::from_min_max(
            egui::pos2(base.left() + inset, base.top()),
            egui::pos2(base.right() - inset, base.top() + 1.0),
        )
        .to_vec_points(),
        |p| xf.point(p),
        |_| top_col,
    );
    // inset 0 -1px 0 rgba(30,27,75,.16)
    let bottom_col =
        egui::Color32::from_rgba_unmultiplied(30, 27, 75, (0.16 * opacity * 255.0).round() as u8);
    paint_poly(
        painter,
        &egui::Rect::from_min_max(
            egui::pos2(base.left() + inset, base.bottom() - 1.0),
            egui::pos2(base.right() - inset, base.bottom()),
        )
        .to_vec_points(),
        |p| xf.point(p),
        |_| bottom_col,
    );
    // border:1px solid rgba(255,255,255,.24)
    let border_col = egui::Color32::from_rgba_unmultiplied(
        255,
        255,
        255,
        (0.24 * opacity * 255.0).round() as u8,
    );
    let outer = rounded_contour(base, RADIUS);
    let inner = rounded_contour(base.shrink(1.0), RADIUS - 1.0);
    paint_ring(painter, &outer, &inner, border_col, |p| xf.point(p));
}

/// 取矩形四角（顺时针，从左上开始）。
trait RectPoints {
    fn to_vec_points(self) -> [egui::Pos2; 4];
}

impl RectPoints for egui::Rect {
    fn to_vec_points(self) -> [egui::Pos2; 4] {
        [
            self.left_top(),
            self.right_top(),
            self.right_bottom(),
            self.left_bottom(),
        ]
    }
}

// ------------------------------------------------------------------ 绘制：提示气泡

/// `.bt-tip`：按钮左侧 12px，垂直居中；悬停 / 点击时从右滑入（translate 8px → 0）淡入。
/// 箭头为 7×7 旋转 45° 的小方块贴右侧（`.bt-tip::after`）。
fn paint_tip(
    painter: &egui::Painter,
    base: egui::Rect,
    st: &ButtonState,
    now: f64,
    pal: &JumpPalette,
    opacity: f32,
    text: &str,
) {
    let shown = st.tip.eased(now, TIP_FADE_SECS, CSS_EASE).clamp(0.0, 1.0) * opacity;
    if shown <= 0.01 {
        return;
    }
    let slide = st.tip.eased(now, TIP_SLIDE_SECS, OUT_QUINT);
    let font = egui::FontId::new(11.5, egui::FontFamily::Name("markd-bold".into()));
    let [ir, ig, ib, _] = pal.ink.to_srgba_unmultiplied();
    let text_color =
        egui::Color32::from_rgba_unmultiplied(ir, ig, ib, (shown * 255.0).round() as u8);
    let galley = painter.layout_no_wrap(text.to_string(), font, text_color);
    let pad_x = 11.0;
    let pad_y = 8.0;
    let border = 1.0;
    let w = galley.size().x + 2.0 * (pad_x + border);
    let h = galley.size().y + 2.0 * (pad_y + border);
    // right: calc(100% + 12px)，transform: translate(8px, -50%) → translate(0, -50%)
    let right = base.left() - 12.0 + 8.0 * (1.0 - slide);
    let cy = base.center().y;
    let tip_rect = egui::Rect::from_min_max(
        egui::pos2(right - w, cy - h * 0.5),
        egui::pos2(right, cy + h * 0.5),
    );

    // box-shadow: 0 12px 28px -14px rgba(20,30,60,.42)
    let shadow =
        egui::Rect::from_center_size(tip_rect.center() + egui::vec2(0.0, 12.0), tip_rect.size())
            .shrink(14.0);
    if shadow.width() > 1.0 && shadow.height() > 1.0 {
        let col =
            egui::Color32::from_rgba_unmultiplied(20, 30, 60, (0.42 * shown * 255.0).round() as u8);
        let mut shape = egui::epaint::RectShape::filled(shadow, egui::CornerRadius::same(0), col);
        shape.blur_width = 28.0;
        painter.add(egui::Shape::Rect(shape));
    }

    // 气泡底 + 1px 描边
    let fill = with_opacity(pal.menu_bg, shown);
    let contour = rounded_contour(tip_rect, 11.0);
    paint_poly(painter, &contour, |p| p, |_| fill);
    let inner = rounded_contour(tip_rect.shrink(border), 10.0);
    paint_ring(
        painter,
        &contour,
        &inner,
        with_opacity(pal.line_strong, shown),
        |p| p,
    );

    // 文字（line-height:1 居中）
    let text_pos = egui::pos2(
        tip_rect.center().x - galley.size().x * 0.5,
        tip_rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(text_pos, galley, text_color);

    // ::after 小箭头：7×7 旋转 45°，挂在气泡右缘（translate(-4px,-50%)）
    let cx = tip_rect.right() - 0.5;
    let d = 7.0 * 0.5 * std::f32::consts::SQRT_2;
    let arrow = [
        egui::pos2(cx, cy - d),
        egui::pos2(cx + d, cy),
        egui::pos2(cx, cy + d),
        egui::pos2(cx - d, cy),
    ];
    paint_poly(painter, &arrow, |p| p, |_| fill);
    let stroke = egui::Stroke::new(1.0, with_opacity(pal.line_strong, shown));
    painter.line_segment([arrow[0], arrow[1]], stroke);
    painter.line_segment([arrow[1], arrow[2]], stroke);
}

// ------------------------------------------------------------------ 几何 / 网格辅助

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 按 `opacity`（0..1）缩放颜色透明度（含预乘通道）。
fn with_opacity(c: egui::Color32, opacity: f32) -> egui::Color32 {
    let k = opacity.clamp(0.0, 1.0);
    if k >= 0.999 {
        return c;
    }
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    egui::Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * k).round().clamp(0.0, 255.0) as u8)
}

/// CSS `filter: saturate(s) brightness(b)` 近似（在 sRGB 通道上按亮度做饱和度缩放）。
fn adjust_color(c: egui::Color32, sat: f32, bright: f32) -> egui::Color32 {
    if (sat - 1.0).abs() < 1e-4 && (bright - 1.0).abs() < 1e-4 {
        return c;
    }
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let f = |v: f32| {
        let v = (lum + (v - lum) * sat) * bright;
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    egui::Color32::from_rgba_unmultiplied(f(r), f(g), f(b), a)
}

/// 渐变填充圆角矩形：三角扇以中心为顶点，颜色按顶点取（线性渐变在三角形上线性插值，精确）。
fn paint_face(
    painter: &egui::Painter,
    base: egui::Rect,
    radius: f32,
    xf: &Xf,
    color_at: impl Fn(egui::Pos2) -> egui::Color32,
) {
    let pts = rounded_contour(base, radius);
    let mut mesh = egui::Mesh::default();
    let c = base.center();
    mesh.vertices
        .push(egui::epaint::Vertex::untextured(xf.point(c), color_at(c)));
    for &p in &pts {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(xf.point(p), color_at(p)));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    submit_mesh(painter, mesh);
}

/// 凸多边形三角扇（顶点颜色由 `color_at` 给出，坐标由 `map` 映射）。
fn paint_poly(
    painter: &egui::Painter,
    poly: &[egui::Pos2],
    map: impl Fn(egui::Pos2) -> egui::Pos2,
    color_at: impl Fn(egui::Pos2) -> egui::Color32,
) {
    if poly.len() < 3 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for &p in poly {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(map(p), color_at(p)));
    }
    for i in 1..poly.len() - 1 {
        mesh.indices
            .extend_from_slice(&[0, i as u32, (i + 1) as u32]);
    }
    submit_mesh(painter, mesh);
}

/// 环带（外轮廓与等点数内轮廓之间），用于 1pt 描边 / 悬停光环。
fn paint_ring(
    painter: &egui::Painter,
    outer: &[egui::Pos2],
    inner: &[egui::Pos2],
    color: egui::Color32,
    map: impl Fn(egui::Pos2) -> egui::Pos2,
) {
    let n = outer.len();
    if n != inner.len() || n < 3 || color.a() == 0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for &p in outer.iter().chain(inner.iter()) {
        mesh.vertices
            .push(egui::epaint::Vertex::untextured(map(p), color));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let (o0, o1) = (i as u32, j as u32);
        let (i0, i1) = ((n + i) as u32, (n + j) as u32);
        mesh.indices.extend_from_slice(&[o0, i0, o1, o1, i0, i1]);
    }
    submit_mesh(painter, mesh);
}

/// 径向渐变：圆角矩形内按 `center` / (`rx`,`ry`) 做 0→`stop` 的线性淡出。
/// 用网格逐格裁剪到圆角轮廓（渐变在格点取值，跨格线性插值）。
#[allow(clippy::too_many_arguments)]
fn paint_radial_grid(
    painter: &egui::Painter,
    lrect: egui::Rect,
    radius: f32,
    center: egui::Pos2,
    rx: f32,
    ry: f32,
    stop: f32,
    color: egui::Color32,
    strength: f32,
    n: usize,
    map: impl Fn(egui::Pos2) -> egui::Pos2,
) {
    if strength <= 0.002 || rx <= 0.0 || ry <= 0.0 {
        return;
    }
    let [r, g, b, a0] = color.to_srgba_unmultiplied();
    let col_at = |p: egui::Pos2| -> egui::Color32 {
        let dx = (p.x - center.x) / rx;
        let dy = (p.y - center.y) / ry;
        let rr = (dx * dx + dy * dy).sqrt();
        let a = (1.0 - rr / stop).clamp(0.0, 1.0) * strength;
        let alpha = ((a0 as f32 / 255.0) * a * 255.0).round().clamp(0.0, 255.0) as u8;
        egui::Color32::from_rgba_unmultiplied(r, g, b, alpha)
    };
    let clip = rounded_contour(lrect, radius);
    let cw = lrect.width() / n as f32;
    let ch = lrect.height() / n as f32;
    let mut mesh = egui::Mesh::default();
    for iy in 0..n {
        for ix in 0..n {
            let x0 = lrect.left() + ix as f32 * cw;
            let y0 = lrect.top() + iy as f32 * ch;
            let corners = [
                egui::pos2(x0, y0),
                egui::pos2(x0 + cw, y0),
                egui::pos2(x0 + cw, y0 + ch),
                egui::pos2(x0, y0 + ch),
            ];
            if corners.iter().all(|&c| col_at(c).a() == 0) {
                continue;
            }
            let poly = clip_convex(&corners, &clip);
            if poly.len() < 3 {
                continue;
            }
            let base_idx = mesh.vertices.len() as u32;
            for &p in &poly {
                mesh.vertices
                    .push(egui::epaint::Vertex::untextured(map(p), col_at(p)));
            }
            for k in 1..poly.len() - 1 {
                mesh.indices.extend_from_slice(&[
                    base_idx,
                    base_idx + k as u32,
                    base_idx + k as u32 + 1,
                ]);
            }
        }
    }
    if !mesh.vertices.is_empty() {
        submit_mesh(painter, mesh);
    }
}

/// Sutherland–Hodgman 凸多边形裁剪（`clip` 为凸多边形，方向任意；`subject` 也可为凸多边形）。
fn clip_convex(subject: &[egui::Pos2], clip: &[egui::Pos2]) -> Vec<egui::Pos2> {
    if subject.is_empty() || clip.len() < 3 {
        return Vec::new();
    }
    let area2: f32 = (0..clip.len())
        .map(|i| {
            let a = clip[i];
            let b = clip[(i + 1) % clip.len()];
            a.x * b.y - b.x * a.y
        })
        .sum();
    let sign = if area2 >= 0.0 { 1.0 } else { -1.0 };
    let side = |a: egui::Pos2, b: egui::Pos2, p: egui::Pos2| -> f32 {
        ((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)) * sign
    };
    let mut out: Vec<egui::Pos2> = subject.to_vec();
    for i in 0..clip.len() {
        if out.is_empty() {
            break;
        }
        let a = clip[i];
        let b = clip[(i + 1) % clip.len()];
        let input = std::mem::take(&mut out);
        let mut next = Vec::with_capacity(input.len() + 2);
        for j in 0..input.len() {
            let p = input[j];
            let q = input[(j + 1) % input.len()];
            let dp = side(a, b, p);
            let dq = side(a, b, q);
            if dp >= 0.0 {
                next.push(p);
            }
            if (dp >= 0.0) != (dq >= 0.0) {
                let t = dp / (dp - dq);
                next.push(egui::pos2(p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t));
            }
        }
        out = next;
    }
    out
}

fn circle_poly(center: egui::Pos2, radius: f32) -> Vec<egui::Pos2> {
    const N: usize = 36;
    (0..N)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / N as f32;
            egui::pos2(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect()
}

/// 圆头圆角折线（SVG `stroke-linecap:round; stroke-linejoin:round` 的等价画法）。
fn paint_round_stroke(
    painter: &egui::Painter,
    pts: &[egui::Pos2],
    width: f32,
    color: egui::Color32,
) {
    let stroke = egui::Stroke::new(width, color);
    for w in pts.windows(2) {
        painter.line_segment([w[0], w[1]], stroke);
    }
    for &p in pts {
        painter.circle_filled(p, width * 0.5, color);
    }
}
