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
        }
    };
}
macro_rules! plain_mark {
    ($s:literal) => {
        MarkItem {
            symbol: $s,
            rgb: MC[7],
            badge: false,
            progress: 0,
            flag: false,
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
        }
    };
}
macro_rules! flag_mark {
    ($c:expr) => {
        MarkItem {
            symbol: "⚑",
            rgb: $c,
            badge: false,
            progress: 0,
            flag: true,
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
            badge_mark!("○", MC[4]),
            badge_mark!("◔", MC[4]),
            badge_mark!("◑", MC[4]),
            badge_mark!("◕", MC[4]),
            badge_mark!("●", MC[4]),
            badge_mark!("✔", MC[3]),
        ],
    },
    MarkGroup {
        title: "旗帜",
        items: &[
            flag_mark!([0xF3, 0x3C, 0x53]),
            flag_mark!([0xFD, 0x6F, 0x2D]),
            flag_mark!([0xFD, 0xA8, 0x0C]),
            flag_mark!([0x26, 0xB6, 0x47]),
            flag_mark!([0x1B, 0x78, 0xF1]),
            flag_mark!([0x84, 0x39, 0xFE]),
            flag_mark!([0xD1, 0x31, 0xAF]),
            flag_mark!([0x59, 0x69, 0x8B]),
        ],
    },
    MarkGroup {
        title: "星星",
        items: &[
            badge_mark!("★", [0xF3, 0x3C, 0x53]),
            badge_mark!("★", [0xFD, 0x6F, 0x2D]),
            badge_mark!("★", [0xFD, 0xA8, 0x0C]),
            badge_mark!("★", [0x26, 0xB6, 0x47]),
            badge_mark!("★", [0x1B, 0x78, 0xF1]),
            badge_mark!("★", [0x84, 0x39, 0xFE]),
            badge_mark!("★", [0xD1, 0x31, 0xAF]),
            badge_mark!("★", [0x59, 0x69, 0x8C]),
        ],
    },
    MarkGroup {
        title: "符号",
        items: &[
            badge_mark!("✔", [0x26, 0xB6, 0x47]),
            badge_mark!("✖", [0xF3, 0x3C, 0x53]),
            badge_mark!("📋", [0x85, 0x3A, 0xFE]),
            badge_mark!("🕓", [0x1B, 0x78, 0xF1]),
            badge_mark!("⚠", [0xF3, 0x3C, 0x53]),
            badge_mark!("ℹ", [0x6D, 0xC6, 0x02]),
            badge_mark!("❓", [0x6A, 0x4C, 0xD1]),
            badge_mark!("💡", [0xFD, 0x6F, 0x2D]),
            badge_mark!("◑", [0xD1, 0x31, 0xAF]),
            badge_mark!("👥", [0x1B, 0x79, 0xF1]),
            badge_mark!("🔒", [0x6A, 0x4D, 0xD1]),
            badge_mark!("🔓", [0x28, 0xB6, 0x48]),
            badge_mark!("✉", [0x85, 0x39, 0xFE]),
            badge_mark!("📎", [0x1C, 0x79, 0xF1]),
            badge_mark!("⚙", [0xFD, 0x70, 0x2E]),
            badge_mark!("👤", [0x4A, 0x76, 0xE1]),
            badge_mark!("📱", [0x10, 0x41, 0xE5]),
            badge_mark!("📲", [0xD1, 0x32, 0xAF]),
            badge_mark!("👍", [0x26, 0xB6, 0x47]),
            badge_mark!("👎", [0x1B, 0x78, 0xF1]),
            badge_mark!("🔑", [0x6A, 0x4C, 0xD1]),
            badge_mark!("❤", [0xF3, 0x3C, 0x53]),
            badge_mark!("🛡", [0x10, 0x41, 0xE5]),
            badge_mark!("💼", [0xFD, 0x6F, 0x2D]),
            badge_mark!("✏", [0x4A, 0x76, 0xE1]),
            badge_mark!("📠", [0x69, 0x4C, 0xD1]),
            badge_mark!("📉", [0x26, 0xB6, 0x47]),
            badge_mark!("📈", [0xF3, 0x3C, 0x53]),
        ],
    },
    MarkGroup {
        title: "表情",
        items: &[
            plain_mark!("😀"),
            plain_mark!("😢"),
            plain_mark!("😂"),
            plain_mark!("😮"),
            plain_mark!("😆"),
            plain_mark!("😡"),
            plain_mark!("😭"),
            plain_mark!("😏"),
            plain_mark!("🤔"),
            plain_mark!("😺"),
            plain_mark!("💩"),
            plain_mark!("🙃"),
        ],
    },
    MarkGroup {
        title: "箭头",
        items: &[
            badge_mark!("↑", MC[1]),
            badge_mark!("→", MC[1]),
            badge_mark!("↓", MC[1]),
            badge_mark!("←", MC[1]),
            badge_mark!("↗", MC[1]),
            badge_mark!("↘", MC[1]),
            badge_mark!("↙", MC[1]),
            badge_mark!("↖", MC[1]),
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
            plain_mark!("✅"),
            plain_mark!("❌"),
            plain_mark!("📅"),
            plain_mark!("🕐"),
            plain_mark!("⚠️"),
            plain_mark!("ℹ️"),
            plain_mark!("⁉️"),
            plain_mark!("🔔"),
            plain_mark!("🧭"),
            plain_mark!("🏠"),
            plain_mark!("🔒"),
            plain_mark!("🔓"),
            plain_mark!("✉️"),
            plain_mark!("🔗"),
            plain_mark!("⚙️"),
            plain_mark!("📄"),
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
        mesh.vertices
            .push(vertex(center + egui::vec2(angle.cos(), angle.sin()) * radius));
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
                if item.progress > 0 {
                    let color =
                        egui::Color32::from_rgb(item.rgb[0], item.rgb[1], item.rgb[2]);
                    paint_progress_mark(ui.painter(), rect.center(), item.progress, color);
                } else if item.flag {
                    let color =
                        egui::Color32::from_rgb(item.rgb[0], item.rgb[1], item.rgb[2]);
                    paint_flag_mark(ui.painter(), rect.center(), color);
                } else if item.badge {
                    let color =
                        egui::Color32::from_rgb(item.rgb[0], item.rgb[1], item.rgb[2]);
                    ui.painter().circle_filled(rect.center(), 13.0, color);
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
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        item.symbol,
                        egui::FontId::proportional(19.0),
                        theme.text,
                    );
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

