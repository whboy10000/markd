//! Markd 统一拾色器小窗口。
//!
//! 顶部是可折叠的「拾色器」：饱和度/明度方块、色相条、Hex 与 R/G/B 输入框；
//! 下面是可折叠的「样本」：按「基本 / 凉爽 / 柔和 / 深色 / 春季 / 皮肤色调 / 秋季 / 丰富」
//! 分组的色板下拉列表，以及最近使用的颜色条。所有需要选色的地方都复用这里的
//! `panel` / `popup` / `color_button`，避免各写一套原生取色器。

use egui::{
    Align2, Color32, CursorIcon, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};
use markd_core_theme::theme::Theme;

/// 面板内容宽度（不含弹窗外边距）。
pub const PANEL_WIDTH: f32 = 234.0;

/// 样本色板：6 列 × 5 行，最后一格是「+」把当前色加入最近使用。
const GRID_ROWS: usize = 5;
const GRID_COLS: usize = 6;
const GRID_GAP: f32 = 3.0;
const TILE_H: f32 = 19.0;

pub const PALETTE_NAMES: [&str; 8] = [
    "基本",
    "凉爽",
    "柔和",
    "深色",
    "春季",
    "皮肤色调",
    "秋季",
    "丰富",
];

/// 八组样本色板，颜色取自设计稿像素采样。
pub const PALETTES: [[[u8; 3]; GRID_ROWS * GRID_COLS]; 8] = [
    // 基本（最后一格占位，由「+」按钮覆盖）
    [
        [55, 159, 243],
        [102, 253, 229],
        [123, 254, 62],
        [254, 255, 85],
        [251, 129, 123],
        [252, 117, 185],
        [17, 140, 254],
        [38, 226, 195],
        [83, 213, 43],
        [247, 222, 38],
        [252, 74, 61],
        [230, 67, 151],
        [13, 97, 173],
        [21, 154, 139],
        [33, 166, 1],
        [243, 174, 8],
        [229, 6, 14],
        [188, 15, 103],
        [6, 59, 109],
        [13, 107, 99],
        [14, 96, 1],
        [253, 129, 6],
        [164, 0, 3],
        [134, 0, 78],
        [255, 255, 255],
        [203, 203, 203],
        [128, 128, 128],
        [81, 81, 81],
        [0, 0, 0],
        [0, 0, 0],
    ],
    // 凉爽
    [
        [209, 231, 201],
        [198, 217, 221],
        [189, 208, 246],
        [197, 219, 239],
        [208, 199, 228],
        [228, 197, 211],
        [168, 208, 152],
        [146, 184, 189],
        [148, 179, 241],
        [143, 184, 226],
        [165, 147, 205],
        [202, 147, 176],
        [131, 186, 106],
        [101, 149, 159],
        [91, 138, 229],
        [93, 150, 212],
        [123, 101, 182],
        [179, 100, 143],
        [90, 155, 62],
        [56, 111, 123],
        [47, 96, 206],
        [49, 112, 186],
        [83, 56, 150],
        [148, 55, 102],
        [45, 101, 23],
        [18, 62, 73],
        [15, 61, 192],
        [14, 63, 129],
        [39, 15, 98],
        [0, 0, 0],
    ],
    // 柔和
    [
        [223, 168, 159],
        [240, 192, 193],
        [250, 223, 194],
        [255, 239, 193],
        [209, 231, 201],
        [198, 217, 221],
        [211, 105, 88],
        [227, 132, 136],
        [246, 192, 139],
        [255, 224, 136],
        [168, 208, 152],
        [146, 184, 189],
        [190, 45, 29],
        [214, 79, 84],
        [242, 163, 88],
        [255, 210, 84],
        [131, 186, 106],
        [101, 149, 159],
        [148, 12, 4],
        [190, 0, 5],
        [222, 126, 43],
        [237, 183, 39],
        [90, 155, 62],
        [56, 111, 123],
        [112, 21, 13],
        [133, 0, 2],
        [163, 75, 9],
        [177, 126, 4],
        [45, 101, 23],
        [0, 0, 0],
    ],
    // 深色
    [
        [166, 160, 142],
        [147, 143, 121],
        [125, 122, 104],
        [100, 95, 81],
        [77, 75, 62],
        [30, 29, 26],
        [176, 173, 160],
        [159, 153, 147],
        [132, 129, 123],
        [110, 108, 100],
        [78, 78, 73],
        [32, 32, 31],
        [198, 195, 187],
        [158, 159, 154],
        [127, 132, 127],
        [82, 89, 92],
        [53, 62, 64],
        [36, 43, 44],
        [201, 177, 169],
        [173, 148, 141],
        [120, 92, 89],
        [71, 48, 48],
        [56, 40, 39],
        [48, 36, 33],
        [172, 178, 170],
        [146, 152, 147],
        [118, 123, 121],
        [69, 71, 70],
        [57, 60, 56],
        [0, 0, 0],
    ],
    // 春季
    [
        [196, 140, 60],
        [51, 48, 43],
        [74, 39, 33],
        [168, 163, 127],
        [20, 86, 50],
        [174, 0, 23],
        [218, 176, 102],
        [80, 90, 83],
        [76, 54, 38],
        [179, 173, 145],
        [51, 140, 51],
        [197, 40, 53],
        [201, 171, 63],
        [106, 113, 104],
        [43, 48, 58],
        [178, 172, 147],
        [88, 172, 73],
        [245, 93, 86],
        [220, 188, 93],
        [141, 152, 150],
        [82, 79, 93],
        [178, 157, 138],
        [122, 192, 109],
        [208, 82, 64],
        [253, 251, 96],
        [200, 200, 200],
        [164, 156, 164],
        [191, 170, 155],
        [164, 210, 125],
        [0, 0, 0],
    ],
    // 皮肤色调
    [
        [201, 142, 128],
        [184, 122, 110],
        [167, 103, 93],
        [104, 57, 50],
        [81, 46, 39],
        [60, 35, 31],
        [197, 142, 124],
        [181, 124, 102],
        [160, 106, 85],
        [100, 59, 46],
        [80, 47, 37],
        [59, 36, 28],
        [195, 144, 121],
        [176, 123, 102],
        [158, 108, 83],
        [97, 62, 43],
        [78, 49, 34],
        [58, 37, 26],
        [191, 146, 116],
        [175, 127, 97],
        [155, 109, 81],
        [96, 62, 41],
        [78, 49, 34],
        [56, 38, 26],
        [187, 149, 114],
        [169, 130, 93],
        [151, 113, 80],
        [93, 65, 41],
        [74, 50, 31],
        [0, 0, 0],
    ],
    // 秋季
    [
        [103, 145, 143],
        [145, 165, 116],
        [242, 68, 42],
        [225, 149, 127],
        [155, 93, 41],
        [236, 232, 222],
        [14, 58, 64],
        [100, 125, 102],
        [223, 73, 32],
        [227, 101, 90],
        [61, 57, 39],
        [179, 127, 88],
        [56, 23, 9],
        [18, 78, 32],
        [164, 65, 23],
        [178, 22, 28],
        [54, 54, 47],
        [138, 74, 50],
        [49, 24, 63],
        [33, 41, 20],
        [186, 129, 78],
        [154, 0, 23],
        [19, 30, 35],
        [51, 25, 1],
        [36, 19, 45],
        [24, 29, 21],
        [234, 164, 21],
        [189, 0, 19],
        [19, 30, 35],
        [0, 0, 0],
    ],
    // 丰富
    [
        [24, 41, 28],
        [26, 67, 43],
        [34, 103, 55],
        [20, 55, 65],
        [24, 95, 114],
        [60, 163, 186],
        [27, 22, 33],
        [53, 41, 67],
        [93, 70, 119],
        [31, 38, 65],
        [40, 51, 91],
        [73, 108, 156],
        [45, 23, 29],
        [51, 38, 40],
        [71, 53, 53],
        [95, 27, 35],
        [107, 33, 35],
        [110, 52, 51],
        [79, 23, 36],
        [142, 35, 56],
        [223, 75, 97],
        [229, 62, 60],
        [245, 91, 92],
        [225, 116, 115],
        [106, 82, 60],
        [159, 126, 91],
        [193, 157, 115],
        [206, 146, 73],
        [244, 182, 83],
        [0, 0, 0],
    ],
];

/// 面板配色：由应用主题推导，浅色/深色都协调。
#[derive(Clone, Copy, Debug)]
pub struct PickerColors {
    pub dark: bool,
    pub surface: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub field: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub divider: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub select: Color32,
    pub icon_bg: Color32,
}

impl PickerColors {
    pub fn from_theme(theme: &Theme) -> Self {
        let dark = theme.kind.is_dark();
        if dark {
            let surface = mix(theme.panel, Color32::from_rgb(18, 19, 20), 0.45);
            let control = mix(surface, Color32::WHITE, 0.10);
            Self {
                dark,
                surface,
                control,
                control_hover: mix(surface, Color32::WHITE, 0.17),
                field: mix(surface, Color32::WHITE, 0.07),
                text: Color32::from_rgb(236, 238, 240),
                muted: Color32::from_rgb(160, 164, 170),
                divider: mix(surface, Color32::WHITE, 0.08),
                border: mix(surface, Color32::WHITE, 0.05),
                accent: Color32::from_rgb(0x1a, 0x73, 0xe8),
                select: Color32::from_rgb(0x1a, 0x73, 0xe8),
                icon_bg: mix(surface, Color32::WHITE, 0.10),
            }
        } else {
            let surface = theme.bg;
            let control = mix(surface, Color32::BLACK, 0.07);
            Self {
                dark,
                surface,
                control,
                control_hover: mix(surface, Color32::BLACK, 0.12),
                field: mix(surface, Color32::BLACK, 0.05),
                text: theme.text,
                muted: theme.dim,
                divider: mix(surface, Color32::BLACK, 0.12),
                border: mix(surface, Color32::BLACK, 0.14),
                accent: Color32::from_rgb(0x1a, 0x73, 0xe8),
                select: Color32::from_rgb(0x1a, 0x73, 0xe8),
                icon_bg: mix(surface, Color32::BLACK, 0.06),
            }
        }
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// 拾色器返回事件。`changed` 表示颜色被修改；`eyedropper` 表示点了右上角取色器按钮。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PickerOutput {
    pub changed: bool,
    pub eyedropper: bool,
}

/// 拾色器弹窗外框。
pub fn frame(theme: &Theme) -> egui::Frame {
    let c = PickerColors::from_theme(theme);
    let shadow = egui::epaint::Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: if c.dark {
            Color32::from_rgba_unmultiplied(0, 0, 0, 120)
        } else {
            Color32::from_rgba_unmultiplied(20, 28, 50, 40)
        },
    };
    egui::Frame::new()
        .fill(c.surface)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(10))
        .shadow(shadow)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusField {
    None,
    Hex,
    R,
    G,
    B,
}

#[derive(Clone, Debug)]
struct State {
    h: f32,
    s: f32,
    v: f32,
    synced_rgb: [u8; 3],
    hex_buf: String,
    r_buf: String,
    g_buf: String,
    b_buf: String,
    picker_open: bool,
    swatch_open: bool,
    category: usize,
    category_open: bool,
    menu_open: bool,
    recent: Vec<[u8; 3]>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            h: 0.0,
            s: 0.0,
            v: 1.0,
            synced_rgb: [255, 255, 255],
            hex_buf: "FFFFFF".to_string(),
            r_buf: "255".to_string(),
            g_buf: "255".to_string(),
            b_buf: "255".to_string(),
            picker_open: true,
            swatch_open: true,
            category: 0,
            category_open: false,
            menu_open: false,
            recent: Vec::new(),
        }
    }
}

impl State {
    fn sync_from_rgb(&mut self, rgb: [u8; 3]) {
        let (h, s, v) = rgb_to_hsv(rgb);
        self.h = h;
        self.s = s;
        self.v = v;
        self.synced_rgb = rgb;
        self.hex_buf = format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
        self.r_buf = rgb[0].to_string();
        self.g_buf = rgb[1].to_string();
        self.b_buf = rgb[2].to_string();
    }

    fn set_rgb(&mut self, rgb: &mut [u8; 3], new_rgb: [u8; 3], skip: FocusField) {
        *rgb = new_rgb;
        let (h, s, v) = rgb_to_hsv(new_rgb);
        self.h = h;
        self.s = s;
        self.v = v;
        self.synced_rgb = new_rgb;
        let hex = format!("{:02X}{:02X}{:02X}", new_rgb[0], new_rgb[1], new_rgb[2]);
        if skip != FocusField::Hex {
            self.hex_buf = hex;
        }
        if skip != FocusField::R {
            self.r_buf = new_rgb[0].to_string();
        }
        if skip != FocusField::G {
            self.g_buf = new_rgb[1].to_string();
        }
        if skip != FocusField::B {
            self.b_buf = new_rgb[2].to_string();
        }
    }

    fn push_recent(&mut self, rgb: [u8; 3]) {
        self.recent.retain(|c| *c != rgb);
        self.recent.insert(0, rgb);
        self.recent.truncate(8);
    }
}

fn state_id(id: impl std::hash::Hash + std::fmt::Debug) -> Id {
    Id::unique(("markd_ui_color_picker", Id::unique(id)))
}

fn open_id(id: impl std::hash::Hash + std::fmt::Debug) -> Id {
    Id::unique(("markd_ui_color_picker_open", Id::unique(id)))
}

/// RGB → HSV（h ∈ [0,1)，s/v ∈ [0,1]）。
pub fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = rgb[0] as f32 / 255.0;
    let g = rgb[1] as f32 / 255.0;
    let b = rgb[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d <= f32::EPSILON {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let s = if max <= f32::EPSILON { 0.0 } else { d / max };
    (h.rem_euclid(1.0), s.clamp(0.0, 1.0), max.clamp(0.0, 1.0))
}

/// HSV → RGB。
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let sector = h.floor() as i32;
    let f = h - sector as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match sector {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
    ]
}

/// 画拾色器面板内容（宽 234）。调用方负责外层卡片/弹窗。
pub fn panel(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    theme: &Theme,
    rgb: &mut [u8; 3],
) -> PickerOutput {
    panel_impl(ui, id, theme, rgb, None, true)
}

/// 只画拾色器主体（不含顶部「拾色器」标题与取色器色环），
/// 供自带标题/预设行的设置类弹窗内嵌，避免出现两层标题或重复关闭按钮。
pub fn panel_body(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    theme: &Theme,
    rgb: &mut [u8; 3],
) -> PickerOutput {
    panel_impl(ui, id, theme, rgb, None, false)
}

/// 带透明度滑条的拾色器面板（仅 rgba 场景使用）。
pub fn panel_rgba(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    theme: &Theme,
    rgb: &mut [u8; 3],
    alpha: &mut u8,
) -> PickerOutput {
    panel_impl(ui, id, theme, rgb, Some(alpha), true)
}

fn panel_impl(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    theme: &Theme,
    rgb: &mut [u8; 3],
    mut alpha: Option<&mut u8>,
    show_header: bool,
) -> PickerOutput {
    let c = PickerColors::from_theme(theme);
    let sid = state_id(id);
    let mut st = ui
        .ctx()
        .data(|d| d.get_temp::<State>(sid))
        .unwrap_or_default();
    if st.synced_rgb != *rgb {
        st.sync_from_rgb(*rgb);
    }
    let mut out = PickerOutput::default();
    let mut focus = FocusField::None;

    ui.set_width(PANEL_WIDTH);
    ui.spacing_mut().item_spacing = Vec2::ZERO;

    // ---------- 拾色器标题 ----------
    let chev = |p: &egui::Painter, center: Pos2, open: bool, color: Color32| {
        let s = if open { 1.0 } else { -1.0 };
        let st = Stroke::new(1.5, color);
        p.line_segment(
            [
                center + Vec2::new(-4.2, -2.0 * s),
                center + Vec2::new(0.0, 2.2 * s),
            ],
            st,
        );
        p.line_segment(
            [
                center + Vec2::new(0.0, 2.2 * s),
                center + Vec2::new(4.2, -2.0 * s),
            ],
            st,
        );
    };
    if show_header {
        let (header, header_resp) =
            ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, 26.0), Sense::click());
        let p = ui.painter();
        chev(
            p,
            Pos2::new(header.left() + 5.0, header.center().y),
            st.picker_open,
            c.text,
        );
        p.text(
            Pos2::new(header.left() + 16.0, header.center().y),
            Align2::LEFT_CENTER,
            "拾色器",
            FontId::proportional(13.0),
            c.text,
        );
        // 右上角色环按钮（取色器）
        let wheel_rect = Rect::from_center_size(
            Pos2::new(header.right() - 13.0, header.center().y),
            Vec2::splat(26.0),
        );
        let wheel_resp = ui.interact(wheel_rect, sid.with("wheel"), Sense::click());
        let wheel_bg = if wheel_resp.hovered() {
            c.control_hover
        } else {
            c.icon_bg
        };
        ui.painter().rect_filled(wheel_rect, 6.0, wheel_bg);
        paint_color_wheel(ui.painter(), wheel_rect.center(), 8.2);
        if wheel_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if wheel_resp.clicked() {
            out.eyedropper = true;
        }
        if header_resp.clicked()
            && !wheel_rect.contains(header_resp.interact_pointer_pos().unwrap_or(Pos2::ZERO))
        {
            st.picker_open = !st.picker_open;
        }
    }

    if !show_header || st.picker_open {
        ui.add_space(4.0);
        // ---------- 饱和度 / 明度方块 ----------
        let sv_w = PANEL_WIDTH;
        let sv_h = 208.0;
        let (sv_rect, sv_resp) =
            ui.allocate_exact_size(Vec2::new(sv_w, sv_h), Sense::click_and_drag());
        paint_sv(ui.painter(), sv_rect, st.h);
        if sv_resp.is_pointer_button_down_on() || sv_resp.dragged() {
            if let Some(pos) = sv_resp.interact_pointer_pos() {
                st.s = ((pos.x - sv_rect.left()) / sv_rect.width()).clamp(0.0, 1.0);
                st.v = 1.0 - ((pos.y - sv_rect.top()) / sv_rect.height()).clamp(0.0, 1.0);
                let new_rgb = hsv_to_rgb(st.h, st.s, st.v);
                if new_rgb != *rgb {
                    st.set_rgb_atomic(rgb, new_rgb);
                    out.changed = true;
                }
            }
        }
        // 选中圆点
        let sel = Pos2::new(
            sv_rect.left() + st.s * sv_rect.width(),
            sv_rect.top() + (1.0 - st.v) * sv_rect.height(),
        );
        let p = ui.painter().with_clip_rect(sv_rect.expand(8.0));
        p.circle_filled(sel, 7.0, Color32::from_rgba_unmultiplied(0, 0, 0, 70));
        p.circle_filled(sel, 6.0, Color32::from_rgb(250, 250, 250));
        p.circle_stroke(
            sel,
            6.5,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 90)),
        );

        ui.add_space(8.0);
        // ---------- 色相条 ----------
        let (hue_rect, hue_resp) =
            ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, 16.0), Sense::click_and_drag());
        ui.painter().rect_filled(hue_rect, 3.0, c.control);
        paint_hue(ui.painter(), hue_rect);
        if hue_resp.is_pointer_button_down_on() || hue_resp.dragged() {
            if let Some(pos) = hue_resp.interact_pointer_pos() {
                st.h = ((pos.x - hue_rect.left()) / hue_rect.width()).clamp(0.0, 1.0);
                let new_rgb = hsv_to_rgb(st.h, st.s, st.v);
                if new_rgb != *rgb {
                    st.set_rgb_atomic(rgb, new_rgb);
                    out.changed = true;
                }
            }
        }
        let hx = hue_rect.left() + st.h * hue_rect.width();
        let marker = Rect::from_center_size(
            Pos2::new(
                hx.clamp(hue_rect.left() + 4.0, hue_rect.right() - 4.0),
                hue_rect.center().y,
            ),
            Vec2::new(8.0, 20.0),
        );
        ui.painter().rect_filled(
            marker.expand(1.0),
            3.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, 80),
        );
        ui.painter()
            .rect_filled(marker, 2.5, Color32::from_rgb(250, 250, 250));
        ui.painter().rect_stroke(
            marker,
            2.5,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 60)),
            StrokeKind::Inside,
        );

        ui.add_space(10.0);
        // ---------- Hex / R / G / B 输入 ----------
        let gap = 5.0;
        let hex_w = 104.0;
        let ch_w = (PANEL_WIDTH - hex_w - gap * 3.0) / 3.0;
        let field_h = 21.0;
        let (row_rect, _) = ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, field_h), Sense::hover());
        let hex_rect = Rect::from_min_size(row_rect.min, Vec2::new(hex_w, field_h));
        let r_rect = Rect::from_min_size(
            Pos2::new(hex_rect.right() + gap, row_rect.top()),
            Vec2::new(ch_w, field_h),
        );
        let g_rect = Rect::from_min_size(
            Pos2::new(r_rect.right() + gap, row_rect.top()),
            Vec2::new(ch_w, field_h),
        );
        let b_rect = Rect::from_min_size(
            Pos2::new(g_rect.right() + gap, row_rect.top()),
            Vec2::new(ch_w, field_h),
        );

        let mut changed_rgb: Option<[u8; 3]> = None;
        let mut text_field =
            |ui: &mut Ui, rect: Rect, buf: &mut String, kind: FocusField, limit: usize| -> bool {
                ui.painter().rect_filled(rect, 3.0, c.field);
                ui.painter()
                    .rect_stroke(rect, 3.0, Stroke::new(1.0, c.border), StrokeKind::Inside);
                let edit = egui::TextEdit::singleline(buf)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::symmetric(2, 2))
                    .align(Align2::CENTER_CENTER)
                    .char_limit(limit)
                    .font(FontId::monospace(11.5))
                    .text_color(c.text);
                let resp = ui.put(rect.shrink2(Vec2::new(1.0, 1.0)), edit);
                if resp.has_focus() {
                    focus = kind;
                }
                resp.changed()
            };

        if text_field(ui, hex_rect, &mut st.hex_buf, FocusField::Hex, 7) {
            let raw = st.hex_buf.trim().trim_start_matches('#');
            if raw.len() == 6 && raw.chars().all(|ch| ch.is_ascii_hexdigit()) {
                let byte = |i: usize| u8::from_str_radix(&raw[i..i + 2], 16).ok();
                if let (Some(r), Some(g), Some(b)) = (byte(0), byte(2), byte(4)) {
                    changed_rgb = Some([r, g, b]);
                }
            }
        }
        if text_field(ui, r_rect, &mut st.r_buf, FocusField::R, 3) {
            if let Ok(v) = st.r_buf.trim().parse::<u16>() {
                let mut next = *rgb;
                next[0] = v.min(255) as u8;
                changed_rgb = Some(next);
            }
        }
        if text_field(ui, g_rect, &mut st.g_buf, FocusField::G, 3) {
            if let Ok(v) = st.g_buf.trim().parse::<u16>() {
                let mut next = *rgb;
                next[1] = v.min(255) as u8;
                changed_rgb = Some(next);
            }
        }
        if text_field(ui, b_rect, &mut st.b_buf, FocusField::B, 3) {
            if let Ok(v) = st.b_buf.trim().parse::<u16>() {
                let mut next = *rgb;
                next[2] = v.min(255) as u8;
                changed_rgb = Some(next);
            }
        }
        if let Some(next) = changed_rgb {
            if next != *rgb {
                st.set_rgb(rgb, next, focus);
                out.changed = true;
            }
        }

        // 输入框下方的小标签 # R G B
        ui.add_space(3.0);
        let (labels_rect, _) = ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, 13.0), Sense::hover());
        let lp = ui.painter();
        let lfont = FontId::proportional(10.5);
        let draw_label = |r: Rect, text: &str| {
            lp.text(
                Pos2::new(r.center().x, labels_rect.center().y),
                Align2::CENTER_CENTER,
                text,
                lfont.clone(),
                c.muted,
            );
        };
        draw_label(hex_rect, "#");
        draw_label(r_rect, "R");
        draw_label(g_rect, "G");
        draw_label(b_rect, "B");

        // 失焦后把未完成/非法输入恢复成当前颜色的规范写法（聚焦中的字段保留用户输入）
        if focus != FocusField::Hex {
            let raw = st.hex_buf.trim().trim_start_matches('#');
            if !(raw.len() == 6 && raw.chars().all(|ch| ch.is_ascii_hexdigit())) {
                st.hex_buf = format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
            }
        }
        if focus != FocusField::R && st.r_buf.trim().parse::<u16>().ok() != Some(rgb[0] as u16) {
            st.r_buf = rgb[0].to_string();
        }
        if focus != FocusField::G && st.g_buf.trim().parse::<u16>().ok() != Some(rgb[1] as u16) {
            st.g_buf = rgb[1].to_string();
        }
        if focus != FocusField::B && st.b_buf.trim().parse::<u16>().ok() != Some(rgb[2] as u16) {
            st.b_buf = rgb[2].to_string();
        }
    }

    // ---------- 分割线 ----------
    ui.add_space(8.0);
    let (div, _) = ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, 1.0), Sense::hover());
    ui.painter().rect_filled(div, 0.0, c.divider);
    ui.add_space(7.0);

    // ---------- 样本标题 ----------
    let (sh, sh_resp) = ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, 18.0), Sense::click());
    chev(
        ui.painter(),
        Pos2::new(sh.left() + 5.0, sh.center().y),
        st.swatch_open,
        c.text,
    );
    ui.painter().text(
        Pos2::new(sh.left() + 16.0, sh.center().y),
        Align2::LEFT_CENTER,
        "样本",
        FontId::proportional(13.0),
        c.text,
    );
    if sh_resp.clicked() {
        st.swatch_open = !st.swatch_open;
        st.category_open = false;
        st.menu_open = false;
    }

    if st.swatch_open {
        ui.add_space(5.0);
        // ---------- 分类下拉 ----------
        let ell_w = 24.0;
        let sel_w = PANEL_WIDTH - ell_w - 6.0;
        let (sel_rect, sel_resp) = ui.allocate_exact_size(Vec2::new(sel_w, 24.0), Sense::click());
        let sel_bg = if sel_resp.hovered() {
            c.control_hover
        } else {
            c.control
        };
        ui.painter().rect_filled(sel_rect, 5.0, sel_bg);
        ui.painter().text(
            Pos2::new(sel_rect.left() + 9.0, sel_rect.center().y),
            Align2::LEFT_CENTER,
            PALETTE_NAMES[st.category],
            FontId::proportional(12.5),
            c.text,
        );
        // 右侧蓝色上下箭头按钮
        let arrow_rect = Rect::from_center_size(
            Pos2::new(sel_rect.right() - 13.0, sel_rect.center().y),
            Vec2::new(20.0, 20.0),
        );
        ui.painter().rect_filled(arrow_rect, 4.0, c.accent);
        let ac = arrow_rect.center();
        let ast = Stroke::new(1.5, Color32::WHITE);
        ui.painter()
            .line_segment([ac + Vec2::new(-3.0, -1.5), ac + Vec2::new(0.0, -4.5)], ast);
        ui.painter()
            .line_segment([ac + Vec2::new(0.0, -4.5), ac + Vec2::new(3.0, -1.5)], ast);
        ui.painter()
            .line_segment([ac + Vec2::new(-3.0, 1.5), ac + Vec2::new(0.0, 4.5)], ast);
        ui.painter()
            .line_segment([ac + Vec2::new(0.0, 4.5), ac + Vec2::new(3.0, 1.5)], ast);
        if sel_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if sel_resp.clicked() {
            st.category_open = !st.category_open;
            st.menu_open = false;
        }
        // 省略号圆按钮
        let ell_rect = Rect::from_min_size(
            Pos2::new(sel_rect.right() + 6.0, sel_rect.top()),
            Vec2::new(ell_w, 24.0),
        );
        let ell_resp = ui.interact(ell_rect, sid.with("ellipsis"), Sense::click());
        ui.painter().rect_filled(
            ell_rect,
            5.0,
            if ell_resp.hovered() {
                c.control_hover
            } else {
                c.control
            },
        );
        for dx in [-5.0, 0.0, 5.0] {
            ui.painter().circle_filled(
                Pos2::new(ell_rect.center().x + dx, ell_rect.center().y),
                1.35,
                c.muted,
            );
        }
        if ell_resp.clicked() {
            st.menu_open = !st.menu_open;
            st.category_open = false;
        }

        ui.add_space(6.0);
        // 分类下拉列表（深色卡片，选中项蓝底 + 勾）
        if st.category_open {
            let row_h = 27.0;
            let list_h = row_h * PALETTE_NAMES.len() as f32 + 8.0;
            let (list_rect, _) =
                ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, list_h), Sense::hover());
            ui.painter().rect_filled(list_rect, 6.0, c.control);
            ui.painter().rect_stroke(
                list_rect,
                6.0,
                Stroke::new(1.0, c.border),
                StrokeKind::Inside,
            );
            for (i, name) in PALETTE_NAMES.iter().enumerate() {
                let r = Rect::from_min_size(
                    Pos2::new(
                        list_rect.left() + 2.0,
                        list_rect.top() + 4.0 + i as f32 * row_h,
                    ),
                    Vec2::new(list_rect.width() - 4.0, row_h - 2.0),
                );
                let resp = ui.interact(r, sid.with(("cat_item", i)), Sense::click());
                let on = i == st.category;
                if on {
                    ui.painter().rect_filled(r, 4.0, c.select);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, 4.0, c.control_hover);
                }
                if on {
                    let cc = Pos2::new(r.left() + 11.0, r.center().y);
                    let stk = Stroke::new(1.8, Color32::WHITE);
                    ui.painter()
                        .line_segment([cc + Vec2::new(-4.0, 0.0), cc + Vec2::new(-1.2, 2.8)], stk);
                    ui.painter()
                        .line_segment([cc + Vec2::new(-1.2, 2.8), cc + Vec2::new(4.2, -3.0)], stk);
                }
                ui.painter().text(
                    Pos2::new(r.left() + 24.0, r.center().y),
                    Align2::LEFT_CENTER,
                    *name,
                    FontId::proportional(12.5),
                    Color32::WHITE,
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    st.category = i;
                    st.category_open = false;
                }
            }
            ui.add_space(6.0);
        }
        if st.menu_open {
            let (mr, mresp) = ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, 26.0), Sense::click());
            ui.painter().rect_filled(
                mr,
                5.0,
                if mresp.hovered() {
                    c.control_hover
                } else {
                    c.control
                },
            );
            ui.painter().text(
                Pos2::new(mr.left() + 9.0, mr.center().y),
                Align2::LEFT_CENTER,
                "清除最近使用颜色",
                FontId::proportional(12.0),
                c.text,
            );
            if mresp.clicked() {
                st.recent.clear();
                st.menu_open = false;
            }
            ui.add_space(6.0);
        }

        // ---------- 样本色块 ----------
        let palette = PALETTES[st.category];
        let gap = GRID_GAP;
        let cell_w = (PANEL_WIDTH - gap * (GRID_COLS as f32 - 1.0)) / GRID_COLS as f32;
        for row in 0..GRID_ROWS {
            let (row_rect, _) =
                ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, TILE_H), Sense::hover());
            for col in 0..GRID_COLS {
                let rect = Rect::from_min_size(
                    Pos2::new(
                        row_rect.left() + col as f32 * (cell_w + gap),
                        row_rect.top(),
                    ),
                    Vec2::new(cell_w, TILE_H),
                );
                if row == GRID_ROWS - 1 && col == GRID_COLS - 1 {
                    // 最后一格「+」：把当前色加入最近使用
                    let resp = ui.interact(rect, sid.with("add_recent"), Sense::click());
                    let bg = if resp.hovered() {
                        c.control_hover
                    } else {
                        c.control
                    };
                    ui.painter().rect_filled(rect, 2.5, bg);
                    let center = rect.center();
                    let plus = Stroke::new(1.7, c.text);
                    ui.painter().line_segment(
                        [center + Vec2::new(-5.0, 0.0), center + Vec2::new(5.0, 0.0)],
                        plus,
                    );
                    ui.painter().line_segment(
                        [center + Vec2::new(0.0, -5.0), center + Vec2::new(0.0, 5.0)],
                        plus,
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        st.push_recent(*rgb);
                    }
                } else {
                    let col_rgb = palette[row * GRID_COLS + col];
                    let color = Color32::from_rgb(col_rgb[0], col_rgb[1], col_rgb[2]);
                    let resp = ui.interact(rect, sid.with(("sw", row, col)), Sense::click());
                    ui.painter().rect_filled(rect, 2.5, color);
                    ui.painter().rect_stroke(
                        rect,
                        2.5,
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(120, 120, 120, 55)),
                        StrokeKind::Inside,
                    );
                    if *rgb == col_rgb {
                        ui.painter().rect_stroke(
                            rect.expand(0.5),
                            2.5,
                            Stroke::new(1.6, c.accent),
                            StrokeKind::Inside,
                        );
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        ui.painter().rect_stroke(
                            rect,
                            2.5,
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 110)),
                            StrokeKind::Inside,
                        );
                    }
                    if resp.clicked() {
                        if *rgb != col_rgb {
                            st.set_rgb(rgb, col_rgb, FocusField::None);
                            out.changed = true;
                        }
                        st.push_recent(col_rgb);
                    }
                }
            }
            ui.add_space(1.0);
        }

        // ---------- 最近使用色条 ----------
        ui.add_space(9.0);
        let (div2, _) = ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, 1.0), Sense::hover());
        ui.painter().rect_filled(div2, 0.0, c.divider);
        ui.add_space(8.0);
        let recent_gap = 2.0;
        let rw = (PANEL_WIDTH - recent_gap * 7.0) / 8.0;
        let (recent_rect, _) = ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, 16.0), Sense::hover());
        for i in 0..8 {
            let rect = Rect::from_min_size(
                Pos2::new(
                    recent_rect.left() + i as f32 * (rw + recent_gap),
                    recent_rect.top(),
                ),
                Vec2::new(rw, 16.0),
            );
            match st.recent.get(i).copied() {
                Some(rgbv) => {
                    let resp = ui.interact(rect, sid.with(("recent", i)), Sense::click());
                    ui.painter().rect_filled(
                        rect,
                        2.0,
                        Color32::from_rgb(rgbv[0], rgbv[1], rgbv[2]),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        ui.painter().rect_stroke(
                            rect,
                            2.0,
                            Stroke::new(1.0, c.accent),
                            StrokeKind::Inside,
                        );
                    }
                    if resp.clicked() && *rgb != rgbv {
                        st.set_rgb(rgb, rgbv, FocusField::None);
                        out.changed = true;
                    }
                }
                None => {
                    ui.painter().rect_filled(rect, 2.0, c.control);
                }
            }
        }
    }

    // ---------- 可选透明度 ----------
    if let Some(a) = alpha.as_deref_mut() {
        ui.add_space(8.0);
        let (ar, _) = ui.allocate_exact_size(Vec2::new(PANEL_WIDTH, 20.0), Sense::hover());
        ui.painter().text(
            Pos2::new(ar.left(), ar.center().y),
            Align2::LEFT_CENTER,
            "不透明度",
            FontId::proportional(11.5),
            c.muted,
        );
        let slider_rect = Rect::from_min_max(
            Pos2::new(ar.left() + 58.0, ar.top() + 2.0),
            Pos2::new(ar.right() - 30.0, ar.bottom() - 2.0),
        );
        let resp = ui.interact(slider_rect, sid.with("alpha"), Sense::click_and_drag());
        if resp.is_pointer_button_down_on() || resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = ((pos.x - slider_rect.left()) / slider_rect.width()).clamp(0.0, 1.0);
                let new_a = (t * 255.0).round() as u8;
                if new_a != *a {
                    *a = new_a;
                    out.changed = true;
                }
            }
        }
        ui.painter().rect_filled(slider_rect, 4.0, c.control);
        let fill_w = slider_rect.width() * (*a as f32 / 255.0);
        ui.painter().rect_filled(
            Rect::from_min_size(
                slider_rect.min,
                Vec2::new(fill_w.max(0.0), slider_rect.height()),
            ),
            4.0,
            c.accent,
        );
        let knob = Pos2::new(slider_rect.left() + fill_w, slider_rect.center().y);
        ui.painter().circle_filled(knob, 5.5, Color32::WHITE);
        ui.painter().text(
            Pos2::new(ar.right(), ar.center().y),
            Align2::RIGHT_CENTER,
            format!("{}%", ((*a as f32 / 255.0) * 100.0).round() as i32),
            FontId::proportional(11.0),
            c.text,
        );
    }

    ui.ctx().data_mut(|d| d.insert_temp(sid, st));
    out
}

// helper so `set_rgb` can be called when SV/hue dragging keeps typed buffers intact.
impl State {
    /// SV / 色相条拖动时只同步 RGB 与显示文本，保留当前拖动的 H/S/V
    /// （否则拖到纯黑或灰色时色相/饱和度会被重新推算丢掉，颜色会跳变）。
    fn set_rgb_atomic(&mut self, rgb: &mut [u8; 3], new_rgb: [u8; 3]) {
        *rgb = new_rgb;
        self.synced_rgb = new_rgb;
        self.hex_buf = format!("{:02X}{:02X}{:02X}", new_rgb[0], new_rgb[1], new_rgb[2]);
        self.r_buf = new_rgb[0].to_string();
        self.g_buf = new_rgb[1].to_string();
        self.b_buf = new_rgb[2].to_string();
    }
}

fn paint_color_wheel(p: &egui::Painter, center: Pos2, radius: f32) {
    let segments = 24usize;
    for i in 0..segments {
        let a0 = i as f32 / segments as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / segments as f32 * std::f32::consts::TAU + 0.015;
        let rgb = hsv_to_rgb(i as f32 / segments as f32, 1.0, 1.0);
        let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        let p1 = center + Vec2::new(a0.cos(), a0.sin()) * radius;
        let p2 = center + Vec2::new(a1.cos(), a1.sin()) * radius;
        let p0 = center + Vec2::new(a0.cos(), a0.sin()) * radius * 0.58;
        let p3 = center + Vec2::new(a1.cos(), a1.sin()) * radius * 0.58;
        p.add(Shape::convex_polygon(vec![p0, p1, p2, p3], c, Stroke::NONE));
    }
    p.circle_filled(center, radius * 0.55, Color32::from_rgb(245, 245, 245));
    p.circle_filled(center, radius * 0.42, Color32::from_rgb(210, 210, 210));
}

fn paint_sv(p: &egui::Painter, rect: Rect, h: f32) {
    let n = 16usize;
    let mut mesh = egui::Mesh::default();
    for y in 0..=n {
        let v = 1.0 - y as f32 / n as f32;
        for x in 0..=n {
            let s = x as f32 / n as f32;
            let rgb = hsv_to_rgb(h, s, v);
            mesh.vertices.push(egui::epaint::Vertex {
                pos: Pos2::new(
                    rect.left() + rect.width() * s,
                    rect.top() + rect.height() * (1.0 - v),
                ),
                uv: egui::epaint::WHITE_UV,
                color: Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
            });
        }
    }
    let stride = n + 1;
    for y in 0..n {
        for x in 0..n {
            let i = (y * stride + x) as u32;
            let j = i + stride as u32;
            mesh.indices
                .extend_from_slice(&[i, i + 1, j, i + 1, j + 1, j]);
        }
    }
    p.add(Shape::mesh(mesh));
}

fn paint_hue(p: &egui::Painter, rect: Rect) {
    let n = 48usize;
    let mut mesh = egui::Mesh::default();
    for x in 0..=n {
        let h = x as f32 / n as f32;
        let rgb = hsv_to_rgb(h, 1.0, 1.0);
        let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        let pos = Pos2::new(rect.left() + rect.width() * h, rect.top());
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv: egui::epaint::WHITE_UV,
            color: c,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(pos.x, rect.bottom()),
            uv: egui::epaint::WHITE_UV,
            color: c,
        });
    }
    for x in 0..n {
        let i = (x * 2) as u32;
        mesh.indices
            .extend_from_slice(&[i, i + 1, i + 2, i + 1, i + 3, i + 2]);
    }
    p.add(Shape::mesh(mesh));
    p.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 50)),
        StrokeKind::Inside,
    );
}

/// 拾色器完整面板（含标题）加弹窗内边距后的估计高度。
pub const POPUP_HEIGHT: f32 = 536.0;

/// 计算弹窗左上角：优先贴在按钮下方，放不下翻到上方；上下都放不下时
/// 夹在屏幕内（宁可盖住按钮也要保证色板完整可见，设置窗口只有 600 高）。
pub fn anchored_pos(button: &egui::Response, size: Vec2, gap: f32) -> Pos2 {
    let screen = button.ctx.content_rect();
    let below_y = button.rect.bottom() + gap;
    let above_y = button.rect.top() - gap - size.y;
    let margin = 6.0;
    let y = if below_y + size.y <= screen.bottom() - margin {
        below_y
    } else if above_y >= screen.top() + margin {
        above_y
    } else {
        (screen.bottom() - margin - size.y).max(screen.top() + margin)
    };
    let x = button.rect.left().clamp(
        screen.left() + margin,
        (screen.right() - margin - size.x).max(screen.left() + margin),
    );
    Pos2::new(x, y)
}

/// 在按钮下方弹出拾色器小窗口。`open` 由调用方/弹出层状态驱动，外部点击后会被置回 `false`。
pub fn popup(
    button: &egui::Response,
    open: &mut bool,
    id: impl std::hash::Hash + std::fmt::Debug,
    theme: &Theme,
    rgb: &mut [u8; 3],
) -> PickerOutput {
    let mut out = PickerOutput::default();
    if !*open {
        return out;
    }
    let pos = anchored_pos(button, Vec2::new(PANEL_WIDTH + 20.0, POPUP_HEIGHT), 5.0);
    egui::Popup::from_response(button)
        .open_bool(open)
        .at_position(pos)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(PANEL_WIDTH)
        .gap(5.0)
        .frame(frame(theme))
        .show(|ui| {
            out = panel(ui, id, theme, rgb);
        });
    out
}

/// 通用色块按钮：点击展开统一拾色器小窗口，返回按钮响应与颜色是否变化。
pub struct ColorButtonOutput {
    pub response: egui::Response,
    pub changed: bool,
}

pub fn color_button(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug + Copy,
    theme: &Theme,
    rgb: &mut [u8; 3],
) -> ColorButtonOutput {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0, 22.0), Sense::click());
    paint_color_button(
        ui,
        rect,
        &resp,
        theme,
        Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
    );
    let oid = open_id(id);
    let mut open = ui.ctx().data(|d| d.get_temp::<bool>(oid).unwrap_or(false));
    if resp.clicked() {
        open = !open;
    }
    let out = popup(&resp, &mut open, id, theme, rgb);
    ui.ctx().data_mut(|d| d.insert_temp(oid, open));
    ColorButtonOutput {
        response: resp,
        changed: out.changed,
    }
}

/// RGBA 色块按钮：保留原 alpha（可在拾色器底部单独调节不透明度）。
pub fn color_button_rgba(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug + Copy,
    theme: &Theme,
    color: &mut Color32,
) -> ColorButtonOutput {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0, 22.0), Sense::click());
    paint_color_button(ui, rect, &resp, theme, *color);
    let oid = open_id(id);
    let mut open = ui.ctx().data(|d| d.get_temp::<bool>(oid).unwrap_or(false));
    if resp.clicked() {
        open = !open;
    }
    let mut changed = false;
    if open {
        let [mut r, mut g, mut b, mut a] = color.to_array();
        let mut rgb = [r, g, b];
        let pos = anchored_pos(
            &resp,
            Vec2::new(PANEL_WIDTH + 20.0, POPUP_HEIGHT + 42.0),
            5.0,
        );
        egui::Popup::from_response(&resp)
            .open_bool(&mut open)
            .at_position(pos)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(PANEL_WIDTH)
            .gap(5.0)
            .frame(frame(theme))
            .show(|ui| {
                let out = panel_rgba(ui, id, theme, &mut rgb, &mut a);
                changed = out.changed;
            });
        r = rgb[0];
        g = rgb[1];
        b = rgb[2];
        let next = Color32::from_rgba_unmultiplied(r, g, b, a);
        if next != *color {
            *color = next;
            changed = true;
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(oid, open));
    ColorButtonOutput {
        response: resp,
        changed,
    }
}

fn paint_color_button(ui: &Ui, rect: Rect, resp: &egui::Response, theme: &Theme, color: Color32) {
    let c = PickerColors::from_theme(theme);
    let stroke = if resp.hovered() || resp.has_focus() {
        Stroke::new(1.5, c.accent)
    } else {
        Stroke::new(1.0, mix(theme.border, theme.text, 0.18))
    };
    // 透明底棋盘格，再叠颜色，便于看出 alpha
    let a = color.a();
    if a < 255 {
        let cell = 5.0;
        let mut y = rect.top();
        let mut row = 0;
        while y < rect.bottom() {
            let mut x = rect.left();
            let mut col = 0;
            while x < rect.right() {
                let r = Rect::from_min_max(
                    Pos2::new(x, y),
                    Pos2::new((x + cell).min(rect.right()), (y + cell).min(rect.bottom())),
                );
                let g = if (row + col) % 2 == 0 { 235 } else { 205 };
                ui.painter().rect_filled(r, 0.0, Color32::from_gray(g));
                x += cell;
                col += 1;
            }
            y += cell;
            row += 1;
        }
    }
    ui.painter().rect_filled(rect, 4.0, color);
    ui.painter()
        .rect_stroke(rect, 4.0, stroke, StrokeKind::Inside);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_roundtrip_is_stable_for_primary_and_gray() {
        for rgb in [
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
            [255, 255, 255],
            [0, 0, 0],
            [128, 128, 128],
            [55, 159, 243],
            [252, 117, 185],
        ] {
            let (h, s, v) = rgb_to_hsv(rgb);
            let back = hsv_to_rgb(h, s, v);
            for i in 0..3 {
                assert!(
                    (back[i] as i16 - rgb[i] as i16).abs() <= 1,
                    "{rgb:?} -> {back:?}"
                );
            }
        }
    }

    #[test]
    fn eight_palettes_are_complete() {
        assert_eq!(PALETTES.len(), PALETTE_NAMES.len());
        for p in PALETTES {
            assert_eq!(p.len(), GRID_ROWS * GRID_COLS);
        }
    }
}
