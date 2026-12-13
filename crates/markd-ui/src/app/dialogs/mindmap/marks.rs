use super::*;

/// 标记面板里的一个图标：progress>0 时画进度饼图，flag 为真时画白旗徽章，
/// badge 为真时画白字彩色圆，否则直接画 emoji。
struct MarkItem {
    symbol: &'static str,
    rgb: [u8; 3],
    badge: bool,
    /// 进度饼图的填充份数（1~8，8 为完成）。
    progress: u8,
    /// 是否画成彩色圆底 + 白色旗帜。
    flag: bool,
    /// Remix Icon 的 token；有值时画彩色矢量图标。
    ri: Option<&'static str>,
}

struct MarkGroup {
    title: &'static str,
    items: &'static [MarkItem],
}

const MC: [[u8; 3]; 8] = [
    [226, 64, 64],
    [240, 140, 50],
    [240, 200, 60],
    [70, 170, 100],
    [60, 120, 210],
    [140, 90, 200],
    [220, 90, 160],
    [120, 120, 130],
];

/// 进度 1/8 ~ 8/8 的取色，与参考图逐级对应。
const PROGRESS_COLORS: [[u8; 3]; 8] = [
    [243, 55, 79],
    [252, 73, 9],
    [252, 121, 9],
    [254, 173, 10],
    [108, 198, 0],
    [45, 196, 1],
    [19, 176, 44],
    [20, 176, 55],
];

macro_rules! badge_mark {
    ($s:literal, $c:expr) => {
        MarkItem {
            symbol: $s,
            rgb: $c,
            badge: true,
            progress: 0,
            flag: false,
            ri: None,
        }
    };
}
#[allow(unused_macros)]
macro_rules! plain_mark {
    ($s:literal) => {
        MarkItem {
            symbol: $s,
            rgb: MC[7],
            badge: false,
            progress: 0,
            flag: false,
            ri: None,
        }
    };
}
macro_rules! progress_mark {
    ($s:literal, $i:literal) => {
        MarkItem {
            symbol: $s,
            rgb: PROGRESS_COLORS[$i],
            badge: false,
            progress: ($i + 1) as u8,
            flag: false,
            ri: None,
        }
    };
}
/// Remix Icon 矢量图标：点击后写入 `ri:token`，节点里画彩色矢量图标。
macro_rules! ri_mark {
    ($t:literal) => {
        MarkItem {
            symbol: concat!("ri:", $t),
            rgb: [0, 0, 0],
            badge: false,
            progress: 0,
            flag: false,
            ri: Some($t),
        }
    };
}
/// 带指定颜色的 Remix Icon：写入 `ri:flag:f33c53`，节点里也显示这个颜色。
macro_rules! ri_color_mark {
    ($t:literal, $hex:literal, $c:expr) => {
        MarkItem {
            symbol: concat!("ri:", $t, ":", $hex),
            rgb: $c,
            badge: false,
            progress: 0,
            flag: false,
            ri: Some($t),
        }
    };
}
#[allow(unused_macros)]
macro_rules! flag_mark {
    ($c:expr) => {
        MarkItem {
            symbol: "⚑",
            rgb: $c,
            badge: false,
            progress: 0,
            flag: true,
            ri: None,
        }
    };
}

const MARK_GROUPS: &[MarkGroup] = &[
    MarkGroup {
        title: "进度",
        items: &[
            progress_mark!("⅛", 0),
            progress_mark!("¼", 1),
            progress_mark!("⅜", 2),
            progress_mark!("½", 3),
            progress_mark!("⅝", 4),
            progress_mark!("¾", 5),
            progress_mark!("⅞", 6),
            progress_mark!("✓", 7),
        ],
    },
    MarkGroup {
        title: "优先级",
        items: &[
            badge_mark!("①", MC[0]),
            badge_mark!("②", MC[1]),
            badge_mark!("③", MC[2]),
            badge_mark!("④", MC[3]),
            badge_mark!("⑤", MC[4]),
            badge_mark!("⑥", MC[5]),
            badge_mark!("⑦", MC[6]),
            badge_mark!("⑧", MC[7]),
            badge_mark!("⑨", MC[0]),
            badge_mark!("⑩", MC[1]),
            badge_mark!("⑪", MC[2]),
            badge_mark!("⑫", MC[3]),
            badge_mark!("⑬", MC[4]),
            badge_mark!("⑭", MC[5]),
            badge_mark!("⑮", MC[6]),
            badge_mark!("⑯", MC[7]),
        ],
    },
    MarkGroup {
        title: "任务",
        items: &[
            ri_mark!("circle"),
            ri_mark!("checkbox"),
            ri_mark!("checkbox-circle"),
            ri_mark!("dot"),
            ri_mark!("check"),
            ri_mark!("close"),
        ],
    },
    MarkGroup {
        title: "旗帜",
        items: &[
            ri_color_mark!("flag", "f33c53", [243, 60, 83]),
            ri_color_mark!("flag", "fd6f2d", [253, 111, 45]),
            ri_color_mark!("flag", "fda80c", [253, 168, 12]),
            ri_color_mark!("flag", "26b647", [38, 182, 71]),
            ri_color_mark!("flag", "10b9a8", [16, 185, 168]),
            ri_color_mark!("flag", "1b78f1", [27, 120, 241]),
            ri_color_mark!("flag", "8439fe", [132, 57, 254]),
            ri_color_mark!("flag", "59698b", [89, 105, 139]),
        ],
    },
    MarkGroup {
        title: "星星",
        items: &[
            ri_color_mark!("star", "f33c53", [243, 60, 83]),
            ri_color_mark!("star", "fd6f2d", [253, 111, 45]),
            ri_color_mark!("star", "fda80c", [253, 168, 12]),
            ri_color_mark!("star", "26b647", [38, 182, 71]),
            ri_color_mark!("star", "10b9a8", [16, 185, 168]),
            ri_color_mark!("star", "1b78f1", [27, 120, 241]),
            ri_color_mark!("star", "8439fe", [132, 57, 254]),
            ri_color_mark!("star", "59698b", [89, 105, 139]),
            ri_color_mark!("heart", "f33c53", [243, 60, 83]),
            ri_color_mark!("heart", "fd6f2d", [253, 111, 45]),
            ri_color_mark!("heart", "fda80c", [253, 168, 12]),
            ri_color_mark!("heart", "26b647", [38, 182, 71]),
            ri_color_mark!("heart", "10b9a8", [16, 185, 168]),
            ri_color_mark!("heart", "1b78f1", [27, 120, 241]),
            ri_color_mark!("heart", "8439fe", [132, 57, 254]),
            ri_color_mark!("heart", "59698b", [89, 105, 139]),
            ri_color_mark!("bookmark", "f33c53", [243, 60, 83]),
            ri_color_mark!("bookmark", "fd6f2d", [253, 111, 45]),
            ri_color_mark!("bookmark", "fda80c", [253, 168, 12]),
            ri_color_mark!("bookmark", "26b647", [38, 182, 71]),
            ri_color_mark!("bookmark", "10b9a8", [16, 185, 168]),
            ri_color_mark!("bookmark", "1b78f1", [27, 120, 241]),
            ri_color_mark!("bookmark", "8439fe", [132, 57, 254]),
            ri_color_mark!("bookmark", "59698b", [89, 105, 139]),
        ],
    },
    MarkGroup {
        title: "符号",
        items: &[
            ri_mark!("pushpin"),
            ri_mark!("check"),
            ri_mark!("close"),
            ri_mark!("alert"),
            ri_mark!("question"),
            ri_mark!("info"),
            ri_mark!("lightbulb"),
            ri_mark!("rocket"),
            ri_mark!("mail"),
            ri_mark!("lock"),
            ri_mark!("unlock"),
            ri_mark!("settings"),
            ri_mark!("user"),
            ri_mark!("users"),
            ri_mark!("smartphone"),
            ri_mark!("thumb-up"),
            ri_mark!("thumb-down"),
            ri_mark!("key"),
            ri_mark!("shield"),
            ri_mark!("briefcase"),
            ri_mark!("pencil"),
            ri_mark!("file-copy"),
            ri_mark!("image"),
            ri_mark!("calendar"),
            ri_mark!("time"),
            ri_mark!("trending-up"),
            ri_mark!("trending-down"),
        ],
    },
    MarkGroup {
        title: "箭头",
        items: &[
            ri_mark!("arrow-up"),
            ri_mark!("arrow-right"),
            ri_mark!("arrow-down"),
            ri_mark!("arrow-left"),
            ri_mark!("arrow-up-right"),
            ri_mark!("arrow-down-right"),
            ri_mark!("arrow-down-left"),
            ri_mark!("arrow-up-left"),
        ],
    },
    MarkGroup {
        title: "时间 · 月份",
        items: &[
            badge_mark!("Jan", MC[4]),
            badge_mark!("Feb", MC[4]),
            badge_mark!("Mar", MC[4]),
            badge_mark!("Apr", MC[4]),
            badge_mark!("May", MC[4]),
            badge_mark!("Jun", MC[4]),
            badge_mark!("Jul", MC[4]),
            badge_mark!("Aug", MC[4]),
            badge_mark!("Sep", MC[4]),
            badge_mark!("Oct", MC[4]),
            badge_mark!("Nov", MC[4]),
            badge_mark!("Dec", MC[4]),
        ],
    },
    MarkGroup {
        title: "时间 · 星期",
        items: &[
            badge_mark!("Sun", MC[7]),
            badge_mark!("Mon", MC[7]),
            badge_mark!("Tue", MC[7]),
            badge_mark!("Wed", MC[7]),
            badge_mark!("Thu", MC[7]),
            badge_mark!("Fri", MC[7]),
            badge_mark!("Sat", MC[7]),
        ],
    },
    MarkGroup {
        title: "符号（其他）",
        items: &[
            ri_mark!("dot"),
            ri_mark!("circle"),
            ri_mark!("checkbox"),
            ri_mark!("star"),
        ],
    },
];

/// 标记分组：点击某个图标即返回符号，用于给选中节点加前缀。
/// 画一个进度饼图：彩色外环 + 从 12 点顺时针填充的扇形；满格时画实心圆和白色对勾。
fn paint_progress_mark(
    painter: &egui::Painter,
    center: egui::Pos2,
    eighths: u8,
    color: egui::Color32,
) {
    if eighths >= 8 {
        painter.circle_filled(center, 13.0, color);
        let stroke = egui::Stroke::new(2.2, egui::Color32::WHITE);
        painter.line_segment(
            [
                egui::pos2(center.x - 4.6, center.y + 0.4),
                egui::pos2(center.x - 1.2, center.y + 3.8),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::pos2(center.x - 1.2, center.y + 3.8),
                egui::pos2(center.x + 4.8, center.y - 3.4),
            ],
            stroke,
        );
        return;
    }
    let frac = eighths as f32 / 8.0;
    let radius = 10.5;
    let steps = ((frac * 48.0).ceil() as usize).max(2);
    let start = -std::f32::consts::FRAC_PI_2;
    let mut mesh = egui::Mesh::default();
    let vertex = |pos: egui::Pos2| egui::epaint::Vertex {
        pos,
        uv: egui::epaint::WHITE_UV,
        color,
    };
    mesh.vertices.push(vertex(center));
    for i in 0..=steps {
        let angle = start + frac * std::f32::consts::TAU * i as f32 / steps as f32;
        mesh.vertices.push(vertex(
            center + egui::vec2(angle.cos(), angle.sin()) * radius,
        ));
    }
    for i in 0..steps as u32 {
        mesh.add_triangle(0, 1 + i, 2 + i);
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.circle_stroke(center, 12.0, egui::Stroke::new(2.0, color));
}

/// 画一个旗帜徽章：彩色圆底 + 白色旗杆和带波浪的旗面。
fn paint_flag_mark(painter: &egui::Painter, center: egui::Pos2, color: egui::Color32) {
    painter.circle_filled(center, 13.0, color);
    let white = egui::Color32::WHITE;
    let pole_x = center.x - 4.0;
    painter.line_segment(
        [
            egui::pos2(pole_x, center.y - 7.5),
            egui::pos2(pole_x, center.y + 7.0),
        ],
        egui::Stroke::new(1.7, white),
    );
    // 旗面：右边略上扬，底边中间下凹，形成波浪形。
    let x0 = center.x - 3.0;
    let x1 = center.x + 7.2;
    let top = center.y - 6.6;
    let bottom = center.y + 1.0;
    let steps = 8u32;
    let mut mesh = egui::Mesh::default();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = x0 + (x1 - x0) * t;
        let wave = (t * std::f32::consts::PI).sin() * 1.9;
        let top_y = top - t * 0.8;
        let bottom_y = bottom + wave;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: egui::pos2(x, top_y),
            uv: egui::epaint::WHITE_UV,
            color: white,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: egui::pos2(x, bottom_y),
            uv: egui::epaint::WHITE_UV,
            color: white,
        });
    }
    for i in 0..steps {
        let a = i * 2;
        mesh.add_triangle(a, a + 1, a + 2);
        mesh.add_triangle(a + 1, a + 3, a + 2);
    }
    painter.add(egui::Shape::mesh(mesh));
}

pub(crate) fn mind_mark_groups(ui: &mut egui::Ui, theme: &Theme) -> Option<String> {
    let mut picked = None;
    for group in MARK_GROUPS {
        ui.add_space(8.0);
        ui.label(egui::RichText::new(group.title).size(14.0).strong());
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            for item in group.items {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
                if let Some(token) = item.ri {
                    if let Some(icon) = crate::render::ri_icon(token) {
                        // 带颜色后缀的标记用面板自己的颜色，否则用图标默认色。
                        let rgb = if item.rgb == [0, 0, 0] {
                            icon.rgb
                        } else {
                            item.rgb
                        };
                        let color = egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                        // 浅色圆底 + 彩色矢量图标，颜色由图标自带。
                        let pale = egui::Color32::from_rgb(
                            (color.r() as u32 * 25 / 100 + 255 * 75 / 100) as u8,
                            (color.g() as u32 * 25 / 100 + 255 * 75 / 100) as u8,
                            (color.b() as u32 * 25 / 100 + 255 * 75 / 100) as u8,
                        );
                        ui.painter().circle_filled(rect.center(), 13.0, pale);
                        let polys = crate::render::parse_ri_path(icon.path);
                        let scaled = crate::render::scale_ri(&polys, rect.center(), 17.0);
                        for poly in scaled {
                            if poly.len() >= 3 {
                                ui.painter().add(egui::Shape::convex_polygon(
                                    poly,
                                    color,
                                    egui::Stroke::NONE,
                                ));
                            }
                        }
                    }
                } else if item.progress > 0 {
                    let color = egui::Color32::from_rgb(item.rgb[0], item.rgb[1], item.rgb[2]);
                    paint_progress_mark(ui.painter(), rect.center(), item.progress, color);
                } else if item.flag {
                    let color = egui::Color32::from_rgb(item.rgb[0], item.rgb[1], item.rgb[2]);
                    paint_flag_mark(ui.painter(), rect.center(), color);
                } else if item.badge {
                    let color = egui::Color32::from_rgb(item.rgb[0], item.rgb[1], item.rgb[2]);
                    ui.painter().circle_filled(rect.center(), 13.0, color);
                    // 字体没有 emoji / 符号型 emoji 的字形，直接画会乱码。
                    // 有字形就照常画白字，没有则用白色小圆点代替。
                    if crate::render::symbol_has_glyph(item.symbol) {
                        let ascii = item.symbol.chars().all(|c| c.is_ascii());
                        let size = if ascii && item.symbol.len() > 1 {
                            9.5
                        } else {
                            13.0
                        };
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            item.symbol,
                            egui::FontId::proportional(size),
                            egui::Color32::WHITE,
                        );
                    } else {
                        ui.painter()
                            .circle_filled(rect.center(), 4.5, egui::Color32::WHITE);
                    }
                } else if crate::render::symbol_has_glyph(item.symbol) {
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        item.symbol,
                        egui::FontId::proportional(19.0),
                        theme.text,
                    );
                } else {
                    // 无字形的 emoji：画成彩色圆点，避免乱码方块。
                    let color = egui::Color32::from_rgb(item.rgb[0], item.rgb[1], item.rgb[2]);
                    ui.painter().circle_filled(rect.center(), 11.0, color);
                    ui.painter()
                        .circle_filled(rect.center(), 4.0, egui::Color32::WHITE);
                }
                if resp.hovered() {
                    ui.painter().circle_stroke(
                        rect.center(),
                        14.0,
                        egui::Stroke::new(2.0, theme.accent),
                    );
                }
                if resp.clicked() {
                    picked = Some(item.symbol.to_string());
                }
            }
        });
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(title: &str) -> &'static [MarkItem] {
        MARK_GROUPS
            .iter()
            .find(|g| g.title == title)
            .map(|g| g.items)
            .unwrap_or_else(|| panic!("找不到分组 {title}"))
    }

    #[test]
    fn flag_group_has_eight_distinct_colors() {
        let items = group("旗帜");
        assert_eq!(items.len(), 8, "旗帜应有 8 个图标正好一行");
        let mut colors = std::collections::HashSet::new();
        for item in items {
            assert!(item.ri.is_some(), "旗帜应使用 ri 矢量图标");
            assert!(colors.insert(item.rgb), "旗帜颜色重复：{:?}", item.rgb);
            assert!(
                crate::render::ri_icon(item.ri.unwrap()).is_some(),
                "图标 token 应能查表"
            );
        }
        assert_eq!(colors.len(), 8);
    }

    #[test]
    fn star_group_has_eight_each_of_star_heart_bookmark() {
        let items = group("星星");
        assert_eq!(items.len(), 24, "星星/爱心/书签各 8 个");
        for (name, start) in [("星星", 0usize), ("爱心", 8), ("书签", 16)] {
            let slice = &items[start..start + 8];
            let mut colors = std::collections::HashSet::new();
            let mut tokens = std::collections::HashSet::new();
            for item in slice {
                assert!(colors.insert(item.rgb), "{name} 颜色重复");
                tokens.insert(item.ri.unwrap());
            }
            assert_eq!(colors.len(), 8, "{name} 应有 8 种颜色");
            assert_eq!(tokens.len(), 1, "{name} 应全是同一种图标");
            let token = *tokens.iter().next().unwrap();
            assert_eq!(
                token,
                match name {
                    "星星" => "star",
                    "爱心" => "heart",
                    _ => "bookmark",
                }
            );
        }
    }
}
