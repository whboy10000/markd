use egui::Color32;
use markd_core_theme::theme::{Theme, ThemeKind};

#[derive(Clone, Copy)]
pub struct Pal {
    pub dark: bool,
    pub paper: Color32,
    pub ink: Color32,
    pub soft: Color32,
    pub faint: Color32,
    pub line: Color32,
    pub pill: Color32,
    pub card: Color32,
    pub accent: Color32,
    pub accent2: Color32,
    pub on_accent: Color32,
}

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

impl Pal {
    pub fn from_theme(t: &Theme) -> Self {
        let dark = matches!(t.kind, ThemeKind::Dark);
        if dark {
            Self {
                dark,
                paper: rgb(31, 28, 43),
                ink: rgb(240, 236, 252),
                soft: rgb(190, 181, 214),
                faint: rgb(142, 133, 171),
                line: rgb(62, 55, 84),
                pill: rgb(52, 46, 72),
                card: rgb(38, 34, 53),
                accent: rgb(139, 92, 246),
                accent2: rgb(196, 181, 253),
                on_accent: Color32::WHITE,
            }
        } else {
            Self {
                dark,
                paper: rgb(255, 255, 255),
                ink: rgb(36, 30, 58),
                soft: rgb(88, 80, 118),
                faint: rgb(140, 132, 168),
                line: rgb(232, 228, 242),
                pill: rgb(243, 240, 250),
                card: rgb(251, 250, 254),
                accent: t.accent,
                accent2: rgb(167, 139, 250),
                on_accent: Color32::WHITE,
            }
        }
    }

    pub fn mix(a: Color32, b: Color32, k: f32) -> Color32 {
        let k = k.clamp(0.0, 1.0);
        let f = |x: u8, y: u8| (x as f32 * (1.0 - k) + y as f32 * k).round() as u8;
        Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), 255)
    }

    pub fn accent_tint(&self, a: Color32, k: f32) -> Color32 {
        if self.dark {
            Self::mix(self.paper, a, k.min(0.35))
        } else {
            Self::mix(self.paper, a, k.min(0.18))
        }
    }
}

/// 模板强调色（参考页 LT_META 的 accent / accent2）。
pub fn template_colors(id: &str) -> (Color32, Color32) {
    match id {
        "cus" => (rgb(109, 40, 217), rgb(167, 139, 250)),
        "task" => (rgb(91, 33, 182), rgb(139, 92, 246)),
        "fin" => (rgb(124, 58, 237), rgb(192, 132, 252)),
        "fit" => (rgb(147, 51, 234), rgb(216, 180, 254)),
        "wl" => (rgb(162, 28, 175), rgb(232, 121, 249)),
        "dev" => (rgb(76, 29, 149), rgb(124, 58, 237)),
        "cfg" => (rgb(107, 33, 168), rgb(167, 139, 250)),
        "rct" => (rgb(139, 92, 246), rgb(221, 214, 254)),
        _ => (rgb(109, 40, 217), rgb(167, 139, 250)),
    }
}

/// 状态/优先级色调（参考页 LT_TONE / LT_PRIO / LT_FIN_COLOR）。
pub fn tone_color(tone: &str, dark: bool) -> (Color32, Color32) {
    match tone {
        "red" => {
            if dark {
                (
                    rgb(240, 171, 252),
                    Color32::from_rgba_unmultiplied(162, 28, 175, 56),
                )
            } else {
                (
                    rgb(162, 28, 175),
                    Color32::from_rgba_unmultiplied(162, 28, 175, 26),
                )
            }
        }
        "amber" => {
            if dark {
                (
                    rgb(196, 181, 253),
                    Color32::from_rgba_unmultiplied(124, 58, 237, 56),
                )
            } else {
                (
                    rgb(124, 58, 237),
                    Color32::from_rgba_unmultiplied(124, 58, 237, 26),
                )
            }
        }
        "sky" => {
            if dark {
                (
                    rgb(216, 180, 254),
                    Color32::from_rgba_unmultiplied(109, 40, 217, 66),
                )
            } else {
                (
                    rgb(109, 40, 217),
                    Color32::from_rgba_unmultiplied(109, 40, 217, 23),
                )
            }
        }
        "green" => {
            if dark {
                (
                    rgb(221, 214, 254),
                    Color32::from_rgba_unmultiplied(91, 33, 182, 76),
                )
            } else {
                (
                    rgb(91, 33, 182),
                    Color32::from_rgba_unmultiplied(91, 33, 182, 26),
                )
            }
        }
        "pink" => {
            if dark {
                (
                    rgb(245, 208, 254),
                    Color32::from_rgba_unmultiplied(192, 38, 211, 56),
                )
            } else {
                (
                    rgb(192, 38, 211),
                    Color32::from_rgba_unmultiplied(192, 38, 211, 26),
                )
            }
        }
        _ => {
            if dark {
                (
                    rgb(203, 196, 224),
                    Color32::from_rgba_unmultiplied(148, 139, 176, 46),
                )
            } else {
                (
                    rgb(111, 103, 138),
                    Color32::from_rgba_unmultiplied(126, 114, 160, 31),
                )
            }
        }
    }
}

pub fn fin_color(cat: &str) -> Color32 {
    match cat {
        "餐饮" => rgb(147, 51, 234),
        "交通" => rgb(192, 132, 252),
        "购物" => rgb(109, 40, 217),
        "娱乐" => rgb(168, 85, 247),
        "居住" => rgb(76, 29, 149),
        _ => rgb(184, 166, 245),
    }
}

pub fn task_tone(v: &str) -> &'static str {
    match v {
        "待办" => "amber",
        "进行中" => "sky",
        "已完成" => "green",
        _ => "gray",
    }
}
pub fn prio_tone(v: &str) -> &'static str {
    match v {
        "高" => "red",
        "中" => "amber",
        "低" => "gray",
        _ => "gray",
    }
}
pub fn wl_tone(v: &str) -> &'static str {
    match v {
        "想看" => "amber",
        "在看" => "sky",
        "已看完" => "green",
        _ => "gray",
    }
}
pub fn dev_tone(v: &str) -> &'static str {
    match v {
        "在线" => "green",
        "离线" => "red",
        "维护中" => "amber",
        _ => "gray",
    }
}
