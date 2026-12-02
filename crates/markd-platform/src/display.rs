//! Author: aurelianus <aurelianus@126.com>

//! 逻辑 pt ↔ 物理长度换算。
//!
//! egui 的 1 pt 只在「屏幕恰好 96 pt/英寸」的假设下才等于 2.54/96 厘米；
//! Retina 屏、缩放档位不同的外接显示器上，同一个 pt 数画出来的物理宽度
//! 天差地别。要实现「物理上 X 厘米」这种按真尺子量的尺寸，必须向操作系统
//! 查询显示器真实的物理毫米数，再结合当前 `pixels_per_point` 折算成逻辑 pt。
//!
//! 换算关系：逻辑 pt 宽 = 物理像素宽 ÷ ppp；显示器物理宽度已知（毫米），
//! 于是 1 mm 的逻辑 pt 数 = (物理像素宽 ÷ ppp) ÷ 物理毫米宽。
//!
/// 拿不到物理尺寸时的兜底：按 96 pt/英寸（Windows 惯例）换算。
const FALLBACK_PT_PER_MM: f32 = 96.0 / 25.4;

/// 把 `cm` 厘米换算成当前主显示器上的逻辑 pt。
pub fn cm_to_pt(ctx: &egui::Context, cm: f32) -> f32 {
    cm * 10.0 * pt_per_mm(ctx.pixels_per_point())
}

/// 把 `cm` 厘米换算成**窗口所在显示器**上的逻辑 pt。
///
/// 与 [`cm_to_pt`] 的区别：后者固定查主显示器，窗口被拖到副屏时会用错屏幕的
/// 像素密度（双屏密度差很大时，物理宽度能差到 30%）。这里用 egui 报告的
/// `monitor_size`（窗口所在显示器的逻辑宽，单位 pt）匹配显示器：每块屏的
/// `px_wide / ppp` 应约等于它，据此挑出正确的那块，再用它的真实毫米宽换算。
pub fn cm_to_pt_for_window(ctx: &egui::Context, cm: f32) -> f32 {
    let ppp = ctx.pixels_per_point();
    let pt_per_mm = pt_per_mm_for_window_impl(ppp, || {
        ctx.input(|i| i.viewport().monitor_size.map(|s| s.x))
    });
    cm * 10.0 * pt_per_mm
}

#[cfg(target_os = "macos")]
fn pt_per_mm_for_window_impl(ppp: f32, monitor_w: impl FnOnce() -> Option<f32>) -> f32 {
    use core_graphics::display::CGDisplay;
    if !(ppp > 0.0) {
        return FALLBACK_PT_PER_MM;
    }
    let Some(monitor_w) = monitor_w() else {
        // egui 没报告 monitor_size（某些平台/无头环境），退回主屏口径。
        return pt_per_mm_impl(ppp);
    };
    // 找逻辑宽与 monitor_size 匹配的屏；ppp 相同时多屏的逻辑宽可能一样，
    // 那就退回主屏（那种情况下密度也相同，用哪块结果一致）。
    let display = CGDisplay::active_displays()
        .ok()
        .and_then(|ids| {
            ids.into_iter()
                .map(CGDisplay::new)
                .find(|d| {
                    let px = d.pixels_wide() as f32;
                    px > 0.0 && (px / ppp - monitor_w).abs() < 2.0
                })
        })
        .unwrap_or_else(CGDisplay::main);
    let width_mm = display.screen_size().width as f32;
    let px_wide = display.pixels_wide() as f32;
    if width_mm > 0.0 && px_wide > 0.0 {
        (px_wide / ppp) / width_mm
    } else {
        FALLBACK_PT_PER_MM
    }
}

#[cfg(not(target_os = "macos"))]
fn pt_per_mm_for_window_impl(ppp: f32, _monitor_w: impl FnOnce() -> Option<f32>) -> f32 {
    pt_per_mm_impl(ppp)
}

/// 当前主显示器上 1 物理毫米对应的逻辑 pt 数。
fn pt_per_mm(ppp: f32) -> f32 {
    pt_per_mm_impl(ppp)
}

#[cfg(target_os = "macos")]
fn pt_per_mm_impl(ppp: f32) -> f32 {
    use core_graphics::display::CGDisplay;
    if !(ppp > 0.0) {
        return FALLBACK_PT_PER_MM;
    }
    let display = CGDisplay::main();
    let width_mm = display.screen_size().width as f32;
    let px_wide = display.pixels_wide() as f32;
    if width_mm > 0.0 && px_wide > 0.0 {
        (px_wide / ppp) / width_mm
    } else {
        FALLBACK_PT_PER_MM
    }
}

#[cfg(not(target_os = "macos"))]
fn pt_per_mm_impl(_ppp: f32) -> f32 {
    FALLBACK_PT_PER_MM
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;

    /// 非 macOS 平台走 96 pt/英寸 兜底：5 cm 应换算出 ≈189 pt，
    /// 与 `markd-core` 里 `default_sidebar_width` 的口径一致。
    #[test]
    fn five_cm_maps_to_189pt_on_fallback() {
        let ctx = egui::Context::default();
        let pt = cm_to_pt(&ctx, 5.0);
        assert!((pt - 189.0).abs() < 0.5, "5 cm 应约等于 189 pt，实际 {pt}");
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    #[test]
    fn window_api_matches_main_when_no_monitor_size() {
        let ctx = egui::Context::default();
        let a = cm_to_pt(&ctx, 1.7);
        let b = cm_to_pt_for_window(&ctx, 1.7);
        eprintln!("[WIN] main={a:.3} window={b:.3} monitor={:?}", ctx.input(|i| i.viewport().monitor_size));
        assert!((a - b).abs() < 0.01, "无 monitor_size 时应退回主屏口径");
    }
}
