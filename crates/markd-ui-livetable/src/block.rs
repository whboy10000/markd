//! 文章内嵌的活表渲染块：可直接编辑单元格、增删记录，KPI 与图形分析实时联动。

use crate::model::{
    Column, LT_LIMIT, TableSpec, Val, calc_values, cfg_kind, cus_compact, cus_fmt_num,
    cus_format_value, fmt_money, fmt_num, fmt_short_money, seed_rows, template_meta,
};
use crate::palette::{
    Pal, dev_tone, fin_color, prio_tone, task_tone, template_colors, tone_color, wl_tone,
};
use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke, Vec2,
};
use markd_core_theme::theme::Theme;
use serde_json::{Map, Value};
use std::collections::HashMap;

fn sep(ui: &mut egui::Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, color);
}

pub struct BlockOutcome {
    pub source: Option<String>,
    pub remove: bool,
}

#[derive(Clone)]
struct BlockState {
    source: String,
    spec: TableSpec,
    search: String,
    filter: String,
    expanded: bool,
}

impl BlockState {
    fn new(code: &str) -> Self {
        let spec = TableSpec::parse_document(code)
            .unwrap_or_else(|| TableSpec::new_from_template("task"));
        Self {
            source: code.trim().to_string(),
            spec,
            search: String::new(),
            filter: String::new(),
            expanded: false,
        }
    }
}

const TASK_STATUS: [&str; 3] = ["待办", "进行中", "已完成"];
const TASK_PRIO: [&str; 3] = ["高", "中", "低"];
const FIN_CATS: [&str; 6] = ["餐饮", "交通", "购物", "娱乐", "居住", "其他"];
const WL_TYPES: [&str; 5] = ["电影", "剧集", "动画", "纪录片", "游戏"];
const WL_STATUS: [&str; 3] = ["想看", "在看", "已看完"];
const DEV_STATUS: [&str; 3] = ["在线", "离线", "维护中"];

pub fn render_block(ui: &mut egui::Ui, theme: &Theme, idx: usize, code: &str) -> BlockOutcome {
    let pal = Pal::from_theme(theme);
    let temp_id = egui::Id::unique(("markd_livetable_block", idx));
    let mut st = ui
        .data_mut(|d| d.get_temp::<BlockState>(temp_id))
        .unwrap_or_else(|| BlockState::new(code));
    // 外部源码变了（撤销 / 重新打开）：以文档为准重建。
    if st.source != code.trim() {
        st = BlockState::new(code);
    }

    let mut dirty = false;
    let mut remove = false;

    let width = ui.available_width().min(1200.0);
    let (accent, accent2) = template_colors(&st.spec.template);
    let id = st.spec.template.clone();

    Frame::new()
        .fill(pal.paper)
        .stroke(Stroke::new(1.0, pal.line))
        .corner_radius(14)
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_width(width);
            // 顶部强调线
            let top = ui.cursor().min;
            ui.painter().rect_filled(
                egui::Rect::from_min_size(top, Vec2::new(width, 2.0)),
                CornerRadius {
                    nw: 14,
                    ne: 14,
                    sw: 0,
                    se: 0,
                },
                Pal::mix(accent, accent2, 0.45),
            );

            // ---------------- 头部 ----------------
            Frame::new()
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (ir, _) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), Sense::hover());
                        ui.painter().rect_filled(
                            ir,
                            8.0,
                            Pal::mix(pal.paper, accent, if pal.dark { 0.42 } else { 0.15 }),
                        );
                        ui.painter().text(
                            ir.center(),
                            Align2::CENTER_CENTER,
                            glyph(&id),
                            egui::FontId::proportional(14.0),
                            accent2,
                        );
                        ui.add_space(2.0);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(st.spec.display_title())
                                    .size(14.0)
                                    .strong()
                                    .color(pal.ink),
                            );
                            let kind = if id == "cus" {
                                format!("自定义活表 · {} 个字段", st.spec.columns.len())
                            } else if st.spec.extra_fields.is_empty() {
                                "活表 · 动态数据块".to_string()
                            } else {
                                format!(
                                    "活表 · 动态数据块 · +{} 扩展字段",
                                    st.spec.extra_fields.len()
                                )
                            };
                            ui.label(RichText::new(kind).size(10.0).color(pal.faint));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // 移除
                            if tool_icon(ui, "✕", &pal).clicked() {
                                remove = true;
                            }
                            ui.add_space(2.0);
                            // 新增
                            let add = ui.add(
                                egui::Button::new(
                                    RichText::new("＋ 新增").size(11.0).strong().color(accent),
                                )
                                .fill(Pal::mix(pal.paper, accent, 0.10))
                                .corner_radius(8)
                                .min_size(Vec2::new(62.0, 26.0)),
                            );
                            if add.clicked() {
                                let rec = default_record(&st.spec);
                                st.spec.rows.insert(0, rec);
                                st.expanded = true;
                                dirty = true;
                            }
                            if id == "cus" {
                                ui.add_space(2.0);
                                let b = ui.add(
                                    egui::Button::new(
                                        RichText::new("字段").size(11.0).color(pal.soft),
                                    )
                                    .fill(pal.pill)
                                    .corner_radius(8)
                                    .min_size(Vec2::new(46.0, 26.0)),
                                );
                                b.on_hover_text(
                                    "编辑表头字段、类型与计算列（在源码中修改 columns）",
                                );
                            }
                            ui.add_space(6.0);
                            // 可编辑条数
                            Frame::new()
                                .fill(pal.card)
                                .corner_radius(7)
                                .inner_margin(Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "可编辑 · {} 条",
                                            st.spec.rows.len()
                                        ))
                                        .size(10.0)
                                        .color(pal.soft),
                                    );
                                });
                            // LIVE
                            Frame::new()
                                .fill(Pal::mix(pal.paper, accent, 0.10))
                                .stroke(Stroke::new(1.0, Pal::mix(pal.line, accent, 0.3)))
                                .corner_radius(99)
                                .inner_margin(Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let (dr, _) = ui.allocate_exact_size(
                                            Vec2::new(6.0, 6.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().circle_filled(dr.center(), 2.5, accent);
                                        ui.label(
                                            RichText::new("LIVE")
                                                .size(9.0)
                                                .strong()
                                                .color(if pal.dark { accent2 } else { accent }),
                                        );
                                    });
                                });
                        });
                    });
                });
            sep(ui, pal.line);

            // ---------------- 主体 ----------------
            Frame::new()
                .inner_margin(Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    ui.set_width(width - 28.0);
                    // 搜索栏
                    let inner_w = width - 28.0;
                    let placeholder = search_placeholder(&id);
                    ui.horizontal(|ui| {
                        Frame::new()
                            .fill(pal.card)
                            .stroke(Stroke::new(1.0, pal.line))
                            .corner_radius(9)
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.set_width((inner_w - 150.0).max(160.0));
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("⌕").size(12.0).color(pal.faint));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut st.search)
                                            .hint_text(placeholder)
                                            .frame(egui::Frame::NONE)
                                            .desired_width(f32::INFINITY)
                                            .text_color(pal.ink)
                                            .font(egui::FontId::proportional(11.0)),
                                    );
                                });
                            });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let filtered = !st.search.trim().is_empty() || !st.filter.is_empty();
                            if filtered {
                                let c = ui.add(
                                    egui::Button::new(
                                        RichText::new("✕ 清除").size(10.5).color(pal.soft),
                                    )
                                    .fill(pal.pill)
                                    .corner_radius(7),
                                );
                                if c.clicked() {
                                    st.search.clear();
                                    st.filter.clear();
                                }
                            }
                            let matched = visible_indices(&st.spec, &st.search, &st.filter).len();
                            let unit = template_meta(&id).map(|m| m.unit).unwrap_or("条");
                            let note = if filtered {
                                format!("显示 {} / {} {}", matched, st.spec.rows.len(), unit)
                            } else {
                                format!("共 {} {}", st.spec.rows.len(), unit)
                            };
                            ui.label(RichText::new(note).size(10.0).color(pal.faint));
                        });
                    });
                    ui.add_space(9.0);

                    // KPI
                    let shown = visible_indices(&st.spec, &st.search, &st.filter);
                    let cards = kpi_cards(&st.spec, &shown);
                    let kcols = cards.len().clamp(1, 5);
                    let gap = 8.0;
                    let kw = (inner_w - gap * (kcols as f32 - 1.0)) / kcols as f32;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for c in &cards {
                            Frame::new()
                                .fill(pal.card)
                                .stroke(Stroke::new(1.0, pal.line))
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width((kw - 20.0).max(40.0));
                                    ui.set_min_height(46.0);
                                    ui.label(RichText::new(&c.label).size(9.5).color(pal.faint));
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        ui.label(
                                            RichText::new(&c.value)
                                                .size(15.0)
                                                .strong()
                                                .color(pal.ink),
                                        );
                                        if let Some(u) = &c.unit {
                                            ui.label(RichText::new(u).size(10.0).color(pal.faint));
                                        }
                                    });
                                    if let Some(p) = c.bar {
                                        let (r, _) = ui.allocate_exact_size(
                                            Vec2::new((kw - 20.0).max(40.0), 4.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            r,
                                            99.0,
                                            Pal::mix(pal.card, accent, 0.13),
                                        );
                                        let mut fill = r;
                                        fill.set_width(r.width() * (p / 100.0).clamp(0.0, 1.0));
                                        ui.painter().rect_filled(fill, 99.0, accent);
                                    }
                                });
                        }
                    });
                    ui.add_space(9.0);

                    // 菜谱份数
                    if id == "rct" {
                        servings_bar(ui, &mut st.spec, &pal, accent);
                        ui.add_space(8.0);
                    }

                    // 表格 + 右侧图表
                    let show_aside = inner_w >= 720.0;
                    let table_w = if show_aside { inner_w - 238.0 } else { inner_w };
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(table_w);
                            table_frame(ui, &mut st, &pal, &accent, table_w, &shown, &mut dirty);
                        });
                        if show_aside {
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.set_width(226.0);
                                let new_filter =
                                    viz_panel(ui, &st.spec, &shown, &pal, &accent, &accent2);
                                if let Some(f) = new_filter {
                                    if st.filter == f {
                                        st.filter.clear();
                                    } else {
                                        st.filter = f;
                                    }
                                }
                            });
                        }
                    });
                    ui.add_space(6.0);
                    // 底部
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("✦").size(10.0).color(accent));
                        ui.label(RichText::new(foot_hint(&id)).size(10.0).color(pal.faint));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if id == "dev" {
                                let b = ui.add(
                                    egui::Button::new(
                                        RichText::new("刷新负载").size(10.0).color(pal.soft),
                                    )
                                    .fill(pal.card)
                                    .stroke(Stroke::new(1.0, pal.line))
                                    .corner_radius(7),
                                );
                                if b.clicked() {
                                    let seed = ui.input(|i| i.time).to_bits();
                                    let mut x = seed
                                        ^ (st.spec.rows.len() as u64)
                                            .wrapping_mul(6364136223846793005);
                                    let mut next = || {
                                        x = x
                                            .wrapping_mul(6364136223846793005)
                                            .wrapping_add(1442695040888963407);
                                        ((x >> 33) % 100) as f64
                                    };
                                    for r in 0..st.spec.rows.len() {
                                        if st.spec.str_field(&st.spec.rows[r], "status") == "在线"
                                        {
                                            let cpu = 18.0 + next() * 0.64;
                                            let mem = 32.0 + next() * 0.53;
                                            st.spec.set_num(r, "cpu", cpu.round());
                                            st.spec.set_num(r, "mem", mem.round());
                                        }
                                    }
                                    dirty = true;
                                }
                            }
                            if st.spec.rows.len() > LT_LIMIT {
                                let label = if st.expanded {
                                    format!("收起，只看前 {} 条", LT_LIMIT)
                                } else {
                                    format!("展开全部 {} 条", st.spec.rows.len())
                                };
                                let b = ui.add(
                                    egui::Button::new(
                                        RichText::new(label).size(10.0).color(pal.soft),
                                    )
                                    .fill(pal.card)
                                    .stroke(Stroke::new(1.0, pal.line))
                                    .corner_radius(7),
                                );
                                if b.clicked() {
                                    st.expanded = !st.expanded;
                                }
                            }
                        });
                    });
                });
        });

    let source = if dirty {
        let src = st.spec.to_document();
        // 提前对齐本地源码快照：文档回写后下一帧 code 与它一致，不会重建状态丢焦点。
        st.source = src.clone();
        Some(src)
    } else {
        None
    };
    ui.data_mut(|d| d.insert_temp(temp_id, st));
    BlockOutcome { source, remove }
}

fn glyph(id: &str) -> &'static str {
    match id {
        "cus" => "▦",
        "task" => "✓",
        "fin" => "¥",
        "fit" => "◎",
        "wl" => "★",
        "dev" => "●",
        "cfg" => "⚙",
        "rct" => "◈",
        _ => "▦",
    }
}

fn search_placeholder(id: &str) -> &'static str {
    match id {
        "task" => "搜索任务 / 项目 / 负责人 / 状态…",
        "fin" => "搜索日期 / 分类 / 备注 / 金额…",
        "fit" => "搜索打卡项 / 日期 / 状态…",
        "wl" => "搜索名称 / 类型 / 状态 / 评分…",
        "dev" => "搜索设备 / IP / 状态…",
        "rct" => "搜索食材 / 单位…",
        "cfg" => "搜索配置项 / 默认值 / 说明…",
        _ => "搜索任意字段内容…",
    }
}

fn foot_hint(id: &str) -> &'static str {
    match id {
        "task" => "直接点击单元格编辑，统计与图表实时更新",
        "fin" => "点击分类图例可筛选，金额与分类实时参与聚合",
        "fit" => "点击复选框打卡，或直接修改项目、时长与日期",
        "wl" => "直接修改名称、类型、评分与状态，均分实时重算",
        "dev" => "可直接修改设备名称、IP、状态与负载数值",
        "cfg" => "直接编辑配置项、默认值与说明，点击开关切换默认开启状态",
        "rct" => "调整人份或编辑基础用量，换算结果与占比图即时更新",
        _ => "点击单元格编辑，计算列、合计、均值与图形实时更新",
    }
}

fn tool_icon(ui: &mut egui::Ui, text: &str, pal: &Pal) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).size(12.0).color(pal.faint))
            .frame(false)
            .min_size(Vec2::new(24.0, 24.0)),
    )
}

fn default_record(spec: &TableSpec) -> Map<String, Value> {
    let mut m = Map::new();
    match spec.template.as_str() {
        "task" => {
            m.insert("name".into(), "新任务".into());
            m.insert("project".into(), "未分类".into());
            m.insert("user".into(), "未分配".into());
            m.insert("hours".into(), 1.into());
            m.insert("priority".into(), "中".into());
            m.insert("status".into(), "待办".into());
            m.insert("due".into(), "2026-12-27".into());
        }
        "fin" => {
            m.insert("date".into(), "2026-12-24".into());
            m.insert("category".into(), "餐饮".into());
            m.insert("amount".into(), 0.into());
            m.insert("note".into(), "".into());
        }
        "fit" => {
            m.insert("date".into(), "2026-12-24".into());
            m.insert("name".into(), "新打卡项目".into());
            m.insert("duration".into(), 30.into());
            m.insert("done".into(), false.into());
        }
        "wl" => {
            m.insert("name".into(), "新条目".into());
            m.insert("type".into(), "电影".into());
            m.insert("rating".into(), 0.into());
            m.insert("status".into(), "想看".into());
        }
        "dev" => {
            m.insert("name".into(), "新设备".into());
            m.insert("ip".into(), "192.168.1.101".into());
            m.insert("status".into(), "在线".into());
            m.insert("cpu".into(), 12.into());
            m.insert("mem".into(), 28.into());
        }
        "cfg" => {
            m.insert("name".into(), "new.property".into());
            m.insert("value".into(), "—".into());
            m.insert("on".into(), false.into());
            m.insert("desc".into(), "".into());
        }
        "cus" => {
            let mut first_text = true;
            for c in &spec.columns {
                match c.ty.as_str() {
                    "text" => {
                        m.insert(c.key.clone(), if first_text { "新记录" } else { "" }.into());
                        first_text = false;
                    }
                    "number" => {
                        m.insert(c.key.clone(), 0.into());
                    }
                    "date" => {
                        m.insert(c.key.clone(), "2026-12-24".into());
                    }
                    "bool" => {
                        m.insert(c.key.clone(), false.into());
                    }
                    _ => {}
                }
            }
        }
        _ => {
            m.insert("name".into(), "新食材".into());
            m.insert("unit".into(), "g".into());
            m.insert("base".into(), 100.into());
        }
    }
    for f in &spec.extra_fields {
        m.insert(f.key.clone(), f.default.clone());
    }
    m
}

fn row_hay(
    spec: &TableSpec,
    r: &Map<String, Value>,
    calc: &HashMap<String, Result<Val, String>>,
) -> String {
    match spec.template.as_str() {
        "task" => format!(
            "{} {} {} {} {} {} {}",
            spec.str_field(r, "name"),
            spec.str_field(r, "project"),
            spec.str_field(r, "user"),
            spec.num_field(r, "hours"),
            spec.str_field(r, "priority"),
            spec.str_field(r, "status"),
            spec.str_field(r, "due")
        ),
        "fin" => format!(
            "{} {} {} {}",
            spec.str_field(r, "date"),
            spec.str_field(r, "category"),
            spec.str_field(r, "note"),
            spec.num_field(r, "amount")
        ),
        "fit" => format!(
            "{} {} {} {}",
            spec.str_field(r, "name"),
            spec.str_field(r, "date"),
            spec.num_field(r, "duration"),
            if spec.bool_field(r, "done") {
                "已完成 已打卡"
            } else {
                "待完成 未打卡"
            }
        ),
        "wl" => format!(
            "{} {} {} {}",
            spec.str_field(r, "name"),
            spec.str_field(r, "type"),
            spec.num_field(r, "rating"),
            spec.str_field(r, "status")
        ),
        "dev" => format!(
            "{} {} {} {} {}",
            spec.str_field(r, "name"),
            spec.str_field(r, "ip"),
            spec.str_field(r, "status"),
            spec.num_field(r, "cpu"),
            spec.num_field(r, "mem")
        ),
        "cfg" => format!(
            "{} {} {} {}",
            spec.str_field(r, "name"),
            spec.str_field(r, "desc"),
            spec.str_field(r, "value"),
            if spec.bool_field(r, "on") {
                "默认开启 开启"
            } else {
                "默认关闭 关闭"
            }
        ),
        "cus" => spec
            .columns
            .iter()
            .map(|c| {
                if c.ty == "calc" {
                    cus_format_value(c, calc.get(&c.key))
                } else if c.ty == "bool" {
                    if spec.bool_field(r, &c.key) {
                        "是".to_string()
                    } else {
                        "否".to_string()
                    }
                } else {
                    spec.str_field(r, &c.key)
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
        _ => format!(
            "{} {} {}",
            spec.str_field(r, "name"),
            spec.str_field(r, "unit"),
            spec.num_field(r, "base")
        ),
    }
}

fn row_matches(
    spec: &TableSpec,
    r: &Map<String, Value>,
    calc: &HashMap<String, Result<Val, String>>,
    q: &str,
    filter: &str,
) -> bool {
    if !filter.is_empty() {
        let ok = match spec.template.as_str() {
            "fin" => spec.str_field(r, "category") == filter,
            "fit" => {
                (if spec.bool_field(r, "done") {
                    "已打卡"
                } else {
                    "未打卡"
                }) == filter
            }
            "task" | "wl" | "dev" => spec.str_field(r, "status") == filter,
            "cfg" => {
                (filter == "on" && spec.bool_field(r, "on"))
                    || (filter == "off" && !spec.bool_field(r, "on"))
            }
            "cus" => {
                let parts: Vec<&str> = filter.split(':').collect();
                if parts.len() == 3 && parts[0] == "bool" {
                    spec.bool_field(r, parts[1]) == (parts[2] == "true")
                } else {
                    true
                }
            }
            _ => true,
        };
        if !ok {
            return false;
        }
    }
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let mut hay = row_hay(spec, r, calc);
    for f in &spec.extra_fields {
        let v = if f.ty == "bool" {
            if spec.bool_field(r, &f.key) {
                "是 已开启".to_string()
            } else {
                "否 未开启".to_string()
            }
        } else {
            spec.str_field(r, &f.key)
        };
        hay.push(' ');
        hay.push_str(&v);
    }
    hay.to_lowercase().contains(&q)
}

fn visible_indices(spec: &TableSpec, search: &str, filter: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, r) in spec.rows.iter().enumerate() {
        let calc = if spec.template == "cus" {
            calc_values(&spec.columns, r)
        } else {
            HashMap::new()
        };
        if row_matches(spec, r, &calc, search, filter) {
            out.push(i);
        }
    }
    out
}

struct Kpi {
    label: String,
    value: String,
    unit: Option<String>,
    bar: Option<f32>,
}

fn kpi_cards(spec: &TableSpec, shown: &[usize]) -> Vec<Kpi> {
    let rows: Vec<&Map<String, Value>> = shown.iter().filter_map(|i| spec.rows.get(*i)).collect();
    let mut out = Vec::new();
    let sum = |key: &str| rows.iter().map(|r| spec.num_field(r, key)).sum::<f64>();
    match spec.template.as_str() {
        "cus" => {
            out.push(Kpi {
                label: "记录数".into(),
                value: rows.len().to_string(),
                unit: Some("行".into()),
                bar: None,
            });
            let nums: Vec<&Column> = spec
                .columns
                .iter()
                .filter(|c| c.ty == "number" || c.ty == "calc")
                .collect();
            let bool_col = spec.columns.iter().find(|c| c.ty == "bool");
            if let Some(c0) = nums.first() {
                let vals: Vec<f64> = rows.iter().map(|r| cus_value(spec, r, c0)).collect();
                let s: f64 = vals.iter().sum();
                if out.len() < 4 {
                    out.push(Kpi {
                        label: format!("{}合计", c0.label),
                        value: cus_fmt_num(s, &c0.label),
                        unit: None,
                        bar: None,
                    });
                }
                if out.len() < 4 {
                    let avg = if rows.is_empty() {
                        0.0
                    } else {
                        s / rows.len() as f64
                    };
                    out.push(Kpi {
                        label: format!("{}均值", c0.label),
                        value: cus_fmt_num(avg, &c0.label),
                        unit: None,
                        bar: None,
                    });
                }
            }
            for c in nums.iter().skip(1) {
                if out.len() >= 4 {
                    break;
                }
                let s: f64 = rows.iter().map(|r| cus_value(spec, r, c)).sum();
                out.push(Kpi {
                    label: format!("{}合计", c.label),
                    value: cus_fmt_num(s, &c.label),
                    unit: None,
                    bar: None,
                });
            }
            if let Some(bc) = bool_col {
                if out.len() < 5 {
                    let t = rows.iter().filter(|r| spec.bool_field(r, &bc.key)).count();
                    let pct: f32 = if rows.is_empty() {
                        0.0
                    } else {
                        (t * 100 / rows.len()) as f32
                    };
                    out.push(Kpi {
                        label: format!("{}比例", bc.label),
                        value: pct.round().to_string(),
                        unit: Some("%".into()),
                        bar: Some(pct),
                    });
                }
            }
        }
        "task" => {
            let total = rows.len();
            let hours: f64 = sum("hours");
            let high = rows
                .iter()
                .filter(|r| spec.str_field(r, "priority") == "高")
                .count();
            let done = rows
                .iter()
                .filter(|r| spec.str_field(r, "status") == "已完成")
                .count();
            let rate = if total > 0 {
                (done * 100 / total) as f32
            } else {
                0.0
            };
            out.push(Kpi {
                label: "全部任务".into(),
                value: total.to_string(),
                unit: Some("项".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "总工时".into(),
                value: fmt_num(hours),
                unit: Some("h".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "高优先级".into(),
                value: high.to_string(),
                unit: Some("项".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "已完成".into(),
                value: done.to_string(),
                unit: Some("项".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "完成率".into(),
                value: format!("{}", rate.round()),
                unit: Some("%".into()),
                bar: Some(rate),
            });
        }
        "fin" => {
            let total: f64 = sum("amount");
            let food: f64 = rows
                .iter()
                .filter(|r| spec.str_field(r, "category") == "餐饮")
                .map(|r| spec.num_field(r, "amount"))
                .sum();
            let traffic: f64 = rows
                .iter()
                .filter(|r| spec.str_field(r, "category") == "交通")
                .map(|r| spec.num_field(r, "amount"))
                .sum();
            let n = rows.len();
            let avg = if n > 0 { total / n as f64 } else { 0.0 };
            out.push(Kpi {
                label: "总支出".into(),
                value: format!("¥{}", fmt_money(total)),
                unit: None,
                bar: None,
            });
            out.push(Kpi {
                label: "餐饮".into(),
                value: format!("¥{}", fmt_money(food)),
                unit: None,
                bar: None,
            });
            out.push(Kpi {
                label: "交通".into(),
                value: format!("¥{}", fmt_money(traffic)),
                unit: None,
                bar: None,
            });
            out.push(Kpi {
                label: "笔数".into(),
                value: n.to_string(),
                unit: Some("笔".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "笔均".into(),
                value: format!("¥{}", fmt_money(avg)),
                unit: None,
                bar: None,
            });
        }
        "fit" => {
            let total = rows.len();
            let duration: f64 = sum("duration");
            let done = rows.iter().filter(|r| spec.bool_field(r, "done")).count();
            let rate = if total > 0 {
                (done * 100 / total) as f32
            } else {
                0.0
            };
            out.push(Kpi {
                label: "打卡项目".into(),
                value: total.to_string(),
                unit: Some("项".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "累计时长".into(),
                value: fmt_num(duration),
                unit: Some("分钟".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "已打卡".into(),
                value: done.to_string(),
                unit: Some("项".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "完成率".into(),
                value: format!("{}", rate.round()),
                unit: Some("%".into()),
                bar: Some(rate),
            });
        }
        "wl" => {
            let total = rows.len();
            let done = rows
                .iter()
                .filter(|r| spec.str_field(r, "status") == "已看完")
                .count();
            let doing = rows
                .iter()
                .filter(|r| spec.str_field(r, "status") == "在看")
                .count();
            let want = rows
                .iter()
                .filter(|r| spec.str_field(r, "status") == "想看")
                .count();
            let rated: Vec<f64> = rows
                .iter()
                .map(|r| spec.num_field(r, "rating"))
                .filter(|v| *v > 0.0)
                .collect();
            let avg = if rated.is_empty() {
                0.0
            } else {
                rated.iter().sum::<f64>() / rated.len() as f64
            };
            out.push(Kpi {
                label: "全部条目".into(),
                value: total.to_string(),
                unit: Some("部".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "已看完".into(),
                value: done.to_string(),
                unit: Some("部".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "在看".into(),
                value: doing.to_string(),
                unit: Some("部".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "想看".into(),
                value: want.to_string(),
                unit: Some("部".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "平均评分".into(),
                value: if rated.is_empty() {
                    "—".into()
                } else {
                    format!("{:.1}", avg)
                },
                unit: Some(if rated.is_empty() {
                    "".into()
                } else {
                    "/ 10".into()
                }),
                bar: None,
            });
        }
        "dev" => {
            let total = rows.len();
            let online = rows
                .iter()
                .filter(|r| spec.str_field(r, "status") == "在线")
                .count();
            let offline = rows
                .iter()
                .filter(|r| spec.str_field(r, "status") == "离线")
                .count();
            let avg_cpu = if total > 0 {
                sum("cpu") / total as f64
            } else {
                0.0
            };
            let avg_mem = if total > 0 {
                sum("mem") / total as f64
            } else {
                0.0
            };
            out.push(Kpi {
                label: "设备总数".into(),
                value: total.to_string(),
                unit: Some("台".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "在线".into(),
                value: online.to_string(),
                unit: Some("台".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "离线".into(),
                value: offline.to_string(),
                unit: Some("台".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "平均 CPU".into(),
                value: fmt_num(avg_cpu),
                unit: Some("%".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "平均内存".into(),
                value: fmt_num(avg_mem),
                unit: Some("%".into()),
                bar: None,
            });
        }
        "cfg" => {
            let total = rows.len();
            let on = rows.iter().filter(|r| spec.bool_field(r, "on")).count();
            let bool_n = rows
                .iter()
                .filter(|r| cfg_kind(r.get("value").unwrap_or(&Value::Null)) == "bool")
                .count();
            let rate = if total > 0 {
                (on * 100 / total) as f32
            } else {
                0.0
            };
            out.push(Kpi {
                label: "配置项".into(),
                value: total.to_string(),
                unit: Some("项".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "默认开启".into(),
                value: on.to_string(),
                unit: Some("项".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "默认关闭".into(),
                value: (total - on).to_string(),
                unit: Some("项".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "布尔型".into(),
                value: bool_n.to_string(),
                unit: Some("项".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "开启占比".into(),
                value: format!("{}", rate.round()),
                unit: Some("%".into()),
                bar: Some(rate),
            });
        }
        _ => {
            let servings = spec.servings.clamp(1.0, 8.0);
            let factor = servings as f64 / 2.0;
            let total_w: f64 = rows
                .iter()
                .map(|r| {
                    let b = spec.num_field(r, "base");
                    if spec.str_field(r, "unit").trim() == "个" {
                        b * factor * 50.0
                    } else {
                        b * factor
                    }
                })
                .sum();
            out.push(Kpi {
                label: "食材种类".into(),
                value: rows.len().to_string(),
                unit: Some("种".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "总用量约".into(),
                value: fmt_num(total_w),
                unit: Some("g".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "当前份数".into(),
                value: format!("{}", servings as i32),
                unit: Some("人份".into()),
                bar: None,
            });
            out.push(Kpi {
                label: "换算倍率".into(),
                value: format!("×{:.1}", factor),
                unit: None,
                bar: None,
            });
            out.push(Kpi {
                label: "准备时长".into(),
                value: "25".into(),
                unit: Some("分钟".into()),
                bar: None,
            });
        }
    }
    out
}

fn cus_value(spec: &TableSpec, r: &Map<String, Value>, c: &Column) -> f64 {
    if c.ty == "calc" {
        let calc = calc_values(&spec.columns, r);
        calc.get(&c.key)
            .and_then(|v| v.as_ref().ok())
            .map(|v| v.num())
            .unwrap_or(0.0)
    } else {
        spec.num_field(r, &c.key)
    }
}

fn servings_bar(ui: &mut egui::Ui, spec: &mut TableSpec, pal: &Pal, accent: Color32) {
    Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.line))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("用餐人数 · 基础配方按 2 人份")
                            .size(9.5)
                            .color(pal.faint),
                    );
                    ui.label(
                        RichText::new("调整人数，食材用量自动换算")
                            .size(11.5)
                            .strong()
                            .color(pal.ink),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut n = spec.servings.round().clamp(1.0, 8.0);
                    if ui
                        .add_enabled(
                            n < 8.0,
                            egui::Button::new("＋").min_size(Vec2::new(26.0, 24.0)),
                        )
                        .clicked()
                    {
                        n += 1.0;
                    }
                    ui.label(
                        RichText::new(format!("{} 人份", n as i32))
                            .size(11.0)
                            .strong()
                            .color(pal.ink),
                    );
                    if ui
                        .add_enabled(
                            n > 1.0,
                            egui::Button::new("－").min_size(Vec2::new(26.0, 24.0)),
                        )
                        .clicked()
                    {
                        n -= 1.0;
                    }
                    spec.servings = n;
                    ui.label(
                        RichText::new(format!("换算 ×{:.1}", n / 2.0))
                            .size(10.0)
                            .color(accent),
                    );
                });
            });
        });
}

fn grid_weights(id: &str) -> Vec<f32> {
    match id {
        "task" => vec![2.4, 0.9, 0.65, 0.8, 0.25],
        "fin" => vec![0.75, 0.85, 1.8, 1.0, 0.25],
        "fit" => vec![2.2, 0.75, 0.9, 0.25],
        "wl" => vec![2.0, 0.75, 0.7, 0.8, 0.25],
        "dev" => vec![2.0, 0.8, 1.6, 0.25],
        "cfg" => vec![2.0, 0.85, 0.75, 0.25],
        "rct" => vec![1.8, 0.7, 0.85, 0.9, 0.25],
        _ => Vec::new(),
    }
}

fn cell_widths(id: &str, spec: &TableSpec, table_w: f32) -> Vec<f32> {
    if id == "cus" {
        let mut ws: Vec<f32> = spec
            .columns
            .iter()
            .map(|c| match c.ty.as_str() {
                "number" => 58.0,
                "date" => 88.0,
                "bool" => 46.0,
                "calc" => 68.0,
                _ => 112.0,
            })
            .collect();
        ws.push(24.0);
        let sum: f32 = ws.iter().sum::<f32>() + 8.0 * (ws.len().saturating_sub(1)) as f32;
        if sum < table_w {
            let extra = table_w - sum;
            if let Some(first) = spec.columns.iter().position(|c| c.ty == "text") {
                ws[first] += extra;
            } else {
                ws[0] += extra;
            }
        }
        return ws;
    }
    let weights = grid_weights(id);
    let sum: f32 = weights.iter().sum();
    let gaps = 8.0 * (weights.len().saturating_sub(1)) as f32;
    let avail = (table_w - 22.0 - gaps).max(120.0);
    weights
        .iter()
        .map(|w| (avail * w / sum).max(20.0))
        .collect()
}

fn table_frame(
    ui: &mut egui::Ui,
    st: &mut BlockState,
    pal: &Pal,
    accent: &Color32,
    table_w: f32,
    shown: &[usize],
    dirty: &mut bool,
) {
    let id = st.spec.template.clone();
    let widths = cell_widths(&id, &st.spec, table_w);
    Frame::new()
        .fill(pal.paper)
        .stroke(Stroke::new(1.0, pal.line))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(11, 4))
        .show(ui, |ui| {
            ui.set_width(table_w - 22.0);
            // 表头
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let heads: Vec<String> = if id == "cus" {
                    st.spec
                        .columns
                        .iter()
                        .map(|c| {
                            if c.ty == "calc" {
                                format!("{} ƒx", c.label)
                            } else {
                                c.label.clone()
                            }
                        })
                        .collect()
                } else {
                    match id.as_str() {
                        "task" => vec![
                            "任务 / 项目 · 截止 · 工时".into(),
                            "负责人".into(),
                            "优先级".into(),
                            "状态".into(),
                            "".into(),
                        ],
                        "fin" => vec![
                            "日期".into(),
                            "分类".into(),
                            "备注".into(),
                            "金额".into(),
                            "".into(),
                        ],
                        "fit" => vec![
                            "打卡项 / 日期".into(),
                            "时长".into(),
                            "状态".into(),
                            "".into(),
                        ],
                        "wl" => vec![
                            "名称".into(),
                            "类型".into(),
                            "评分".into(),
                            "状态".into(),
                            "".into(),
                        ],
                        "dev" => vec![
                            "设备 / IP".into(),
                            "状态".into(),
                            "资源占用（CPU / MEM）".into(),
                            "".into(),
                        ],
                        "cfg" => vec![
                            "配置项 / 说明".into(),
                            "默认值".into(),
                            "默认开启".into(),
                            "".into(),
                        ],
                        "rct" => vec![
                            "食材".into(),
                            "单位".into(),
                            "基础用量".into(),
                            "换算后".into(),
                            "".into(),
                        ],
                        _ => vec![],
                    }
                };
                for (i, h) in heads.iter().enumerate() {
                    let w = widths.get(i).copied().unwrap_or(60.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(w, 26.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.label(RichText::new(h).size(9.5).strong().color(pal.faint));
                        },
                    );
                }
            });
            sep(ui, pal.line);

            let mut delete_row: Option<usize> = None;
            let mut toggle_cell: Option<(usize, String)> = None;
            let limit = if st.expanded { usize::MAX } else { LT_LIMIT };
            let mut drawn = 0usize;
            for i in 0..st.spec.rows.len() {
                if !shown.contains(&i) {
                    continue;
                }
                if drawn >= limit {
                    break;
                }
                drawn += 1;
                let row = st.spec.rows[i].clone();
                let calc = if id == "cus" {
                    calc_values(&st.spec.columns, &row)
                } else {
                    HashMap::new()
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    match id.as_str() {
                        "task" => row_task(
                            ui,
                            &mut st.spec,
                            i,
                            &widths,
                            pal,
                            dirty,
                            &mut delete_row,
                            &mut toggle_cell,
                        ),
                        "fin" => row_fin(
                            ui,
                            &mut st.spec,
                            i,
                            &widths,
                            pal,
                            dirty,
                            &mut delete_row,
                            &mut toggle_cell,
                        ),
                        "fit" => row_fit(
                            ui,
                            &mut st.spec,
                            i,
                            &widths,
                            pal,
                            dirty,
                            &mut delete_row,
                            &mut toggle_cell,
                        ),
                        "wl" => row_wl(
                            ui,
                            &mut st.spec,
                            i,
                            &widths,
                            pal,
                            dirty,
                            &mut delete_row,
                            &mut toggle_cell,
                        ),
                        "dev" => row_dev(
                            ui,
                            &mut st.spec,
                            i,
                            &widths,
                            pal,
                            dirty,
                            &mut delete_row,
                            &mut toggle_cell,
                        ),
                        "cfg" => row_cfg(
                            ui,
                            &mut st.spec,
                            i,
                            &widths,
                            pal,
                            dirty,
                            &mut delete_row,
                            &mut toggle_cell,
                        ),
                        "rct" => row_rct(
                            ui,
                            &mut st.spec,
                            i,
                            &widths,
                            pal,
                            dirty,
                            &mut delete_row,
                            &mut toggle_cell,
                        ),
                        _ => row_cus(
                            ui,
                            &mut st.spec,
                            i,
                            &widths,
                            pal,
                            &calc,
                            dirty,
                            &mut delete_row,
                            &mut toggle_cell,
                        ),
                    }
                });
                sep(ui, Pal::mix(pal.line, pal.paper, 0.35));
            }
            if st.spec.rows.is_empty() {
                ui.add_space(18.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("还没有数据，点击右上角「新增」添加第一条记录")
                            .size(11.0)
                            .color(pal.faint),
                    );
                });
                ui.add_space(18.0);
            } else if shown.is_empty() {
                ui.add_space(18.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("没有找到匹配的记录，换个关键词试试")
                            .size(11.0)
                            .color(pal.faint),
                    );
                });
                ui.add_space(18.0);
            }
            if let Some(i) = delete_row {
                if i < st.spec.rows.len() {
                    st.spec.rows.remove(i);
                    *dirty = true;
                }
            }
            if let Some((i, key)) = toggle_cell {
                let cur = st
                    .spec
                    .bool_field(st.spec.rows.get(i).unwrap_or(&Map::new()), &key);
                st.spec.set_bool(i, &key, !cur);
                *dirty = true;
            }
            let _ = accent;
        });
}

fn cell(ui: &mut egui::Ui, w: f32, h: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(w, h), Layout::left_to_right(Align::Center), add);
}

fn text_inp(
    ui: &mut egui::Ui,
    val: &mut String,
    w: f32,
    hint: &str,
    pal: &Pal,
    mono: bool,
) -> bool {
    let mut te = egui::TextEdit::singleline(val)
        .hint_text(RichText::new(hint).size(10.5).color(pal.faint))
        .frame(egui::Frame::NONE)
        .desired_width(w)
        .text_color(pal.ink)
        .font(if mono {
            egui::FontId::monospace(10.5)
        } else {
            egui::FontId::proportional(11.0)
        });
    te = te.margin(Margin::symmetric(2, 2));
    ui.add(te).changed()
}

fn pill(ui: &mut egui::Ui, val: &str, tone: &str, cat_color: Option<Color32>, pal: &Pal) -> bool {
    let (fg, bg) = if let Some(c) = cat_color {
        (c, Pal::mix(pal.paper, c, if pal.dark { 0.3 } else { 0.14 }))
    } else {
        tone_color(tone, pal.dark)
    };
    let r = ui.add(
        egui::Button::new(
            RichText::new(format!("{} ▾", val))
                .size(10.5)
                .strong()
                .color(fg),
        )
        .fill(bg)
        .stroke(Stroke::NONE)
        .corner_radius(7)
        .min_size(Vec2::new(44.0, 22.0)),
    );
    r.clicked()
}

fn cycle_str(cur: &str, opts: &[&str]) -> String {
    let idx = opts.iter().position(|o| *o == cur).unwrap_or(0);
    opts[(idx + 1) % opts.len()].to_string()
}

fn del_btn(ui: &mut egui::Ui, pal: &Pal) -> bool {
    ui.add(
        egui::Button::new(RichText::new("🗑").size(11.0).color(pal.faint))
            .frame(false)
            .min_size(Vec2::new(22.0, 22.0)),
    )
    .clicked()
}

#[allow(clippy::too_many_arguments)]
fn row_task(
    ui: &mut egui::Ui,
    spec: &mut TableSpec,
    i: usize,
    w: &[f32],
    pal: &Pal,
    dirty: &mut bool,
    del: &mut Option<usize>,
    _tog: &mut Option<(usize, String)>,
) {
    let _ = spec.str_field(&spec.rows[i], "status");
    let mut name = spec.str_field(&spec.rows[i], "name");
    let mut project = spec.str_field(&spec.rows[i], "project");
    let mut due = spec.str_field(&spec.rows[i], "due");
    let mut hours = spec.str_field(&spec.rows[i], "hours");
    let mut user = spec.str_field(&spec.rows[i], "user");
    let priority = spec.str_field(&spec.rows[i], "priority");
    let status = spec.str_field(&spec.rows[i], "status");
    let mut ch = false;
    cell(ui, w[0], 40.0, |ui| {
        ui.vertical(|ui| {
            ch |= text_inp(ui, &mut name, w[0] - 4.0, "任务名称", pal, false);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ch |= text_inp(
                    ui,
                    &mut project,
                    (w[0] * 0.34).max(50.0),
                    "项目",
                    pal,
                    false,
                );
                ui.label(RichText::new("·").size(9.0).color(pal.faint));
                ch |= text_inp(ui, &mut due, 78.0, "日期", pal, false);
                ch |= text_inp(ui, &mut hours, 30.0, "0", pal, false);
                ui.label(RichText::new("h").size(9.0).color(pal.faint));
            });
        });
    });
    cell(ui, w[1], 40.0, |ui| {
        ch |= text_inp(ui, &mut user, w[1] - 4.0, "负责人", pal, false);
    });
    cell(ui, w[2], 40.0, |ui| {
        if pill(ui, &priority, prio_tone(&priority), None, pal) {
            let nv = cycle_str(&priority, &TASK_PRIO);
            spec.set_str(i, "priority", nv);
            *dirty = true;
        }
    });
    cell(ui, w[3], 40.0, |ui| {
        if pill(ui, &status, task_tone(&status), None, pal) {
            let nv = cycle_str(&status, &TASK_STATUS);
            spec.set_str(i, "status", nv);
            *dirty = true;
        }
    });
    cell(ui, w[4], 40.0, |ui| {
        if del_btn(ui, pal) {
            *del = Some(i);
        }
    });
    if ch {
        spec.rows[i].insert("name".into(), Value::String(name));
        spec.rows[i].insert("project".into(), Value::String(project));
        spec.rows[i].insert("due".into(), Value::String(due));
        spec.rows[i].insert(
            "hours".into(),
            Value::from(hours.parse::<f64>().unwrap_or(0.0)),
        );
        spec.rows[i].insert("user".into(), Value::String(user));
        *dirty = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn row_fin(
    ui: &mut egui::Ui,
    spec: &mut TableSpec,
    i: usize,
    w: &[f32],
    pal: &Pal,
    dirty: &mut bool,
    del: &mut Option<usize>,
    _tog: &mut Option<(usize, String)>,
) {
    let mut date = spec.str_field(&spec.rows[i], "date");
    let cat = spec.str_field(&spec.rows[i], "category");
    let mut note = spec.str_field(&spec.rows[i], "note");
    let mut amount = spec.str_field(&spec.rows[i], "amount");
    let mut ch = false;
    cell(ui, w[0], 36.0, |ui| {
        ch |= text_inp(ui, &mut date, w[0] - 2.0, "YYYY-MM-DD", pal, false);
    });
    cell(ui, w[1], 36.0, |ui| {
        if pill(ui, &cat, "", Some(fin_color(&cat)), pal) {
            spec.set_str(i, "category", cycle_str(&cat, &FIN_CATS));
            *dirty = true;
        }
    });
    cell(ui, w[2], 36.0, |ui| {
        ch |= text_inp(ui, &mut note, w[2] - 4.0, "备注", pal, false);
    });
    cell(ui, w[3], 36.0, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new("¥").size(10.5).color(pal.faint));
            ch |= text_inp(ui, &mut amount, w[3] - 18.0, "0.00", pal, false);
        });
    });
    cell(ui, w[4], 36.0, |ui| {
        if del_btn(ui, pal) {
            *del = Some(i);
        }
    });
    if ch {
        spec.rows[i].insert("date".into(), Value::String(date));
        spec.rows[i].insert("note".into(), Value::String(note));
        spec.rows[i].insert(
            "amount".into(),
            Value::from(amount.parse::<f64>().unwrap_or(0.0)),
        );
        *dirty = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn row_fit(
    ui: &mut egui::Ui,
    spec: &mut TableSpec,
    i: usize,
    w: &[f32],
    pal: &Pal,
    dirty: &mut bool,
    del: &mut Option<usize>,
    _tog: &mut Option<(usize, String)>,
) {
    let done = spec.bool_field(&spec.rows[i], "done");
    let mut name = spec.str_field(&spec.rows[i], "name");
    let mut date = spec.str_field(&spec.rows[i], "date");
    let mut duration = spec.str_field(&spec.rows[i], "duration");
    let mut ch = false;
    cell(ui, w[0], 40.0, |ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let r = ui.add(
            egui::Button::new(
                RichText::new(if done { "✓" } else { "" })
                    .size(11.0)
                    .strong()
                    .color(if done { Color32::WHITE } else { pal.faint }),
            )
            .fill(if done { pal.accent } else { pal.paper })
            .stroke(Stroke::new(1.0, if done { pal.accent } else { pal.line }))
            .corner_radius(7)
            .min_size(Vec2::new(22.0, 22.0)),
        );
        if r.clicked() {
            spec.set_bool(i, "done", !done);
            *dirty = true;
        }
        ui.vertical(|ui| {
            ch |= text_inp(ui, &mut name, w[0] - 36.0, "打卡项目", pal, false);
            ch |= text_inp(ui, &mut date, 96.0, "YYYY-MM-DD", pal, false);
        });
    });
    cell(ui, w[1], 40.0, |ui| {
        ch |= text_inp(ui, &mut duration, w[1] - 22.0, "时长", pal, false);
        ui.label(RichText::new("分").size(9.5).color(pal.faint));
    });
    cell(ui, w[2], 40.0, |ui| {
        let st = if done { "已完成" } else { "待完成" };
        if pill(ui, st, if done { "green" } else { "gray" }, None, pal) {
            spec.set_bool(i, "done", !done);
            *dirty = true;
        }
    });
    cell(ui, w[3], 40.0, |ui| {
        if del_btn(ui, pal) {
            *del = Some(i);
        }
    });
    if ch {
        spec.rows[i].insert("name".into(), Value::String(name));
        spec.rows[i].insert("date".into(), Value::String(date));
        spec.rows[i].insert(
            "duration".into(),
            Value::from(duration.parse::<f64>().unwrap_or(0.0)),
        );
        *dirty = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn row_wl(
    ui: &mut egui::Ui,
    spec: &mut TableSpec,
    i: usize,
    w: &[f32],
    pal: &Pal,
    dirty: &mut bool,
    del: &mut Option<usize>,
    _tog: &mut Option<(usize, String)>,
) {
    let mut name = spec.str_field(&spec.rows[i], "name");
    let ty = spec.str_field(&spec.rows[i], "type");
    let mut rating = spec.str_field(&spec.rows[i], "rating");
    let status = spec.str_field(&spec.rows[i], "status");
    let mut ch = false;
    cell(ui, w[0], 36.0, |ui| {
        ch |= text_inp(ui, &mut name, w[0] - 4.0, "名称", pal, false);
    });
    cell(ui, w[1], 36.0, |ui| {
        if pill(ui, &ty, "plain", None, pal) {
            spec.set_str(i, "type", cycle_str(&ty, &WL_TYPES));
            *dirty = true;
        }
    });
    cell(ui, w[2], 36.0, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.label(RichText::new("★").size(10.0).color(
            if spec.num_field(&spec.rows[i], "rating") > 0.0 {
                pal.accent
            } else {
                pal.faint
            },
        ));
        ch |= text_inp(ui, &mut rating, w[2] - 16.0, "0", pal, false);
    });
    cell(ui, w[3], 36.0, |ui| {
        if pill(ui, &status, wl_tone(&status), None, pal) {
            spec.set_str(i, "status", cycle_str(&status, &WL_STATUS));
            *dirty = true;
        }
    });
    cell(ui, w[4], 36.0, |ui| {
        if del_btn(ui, pal) {
            *del = Some(i);
        }
    });
    if ch {
        spec.rows[i].insert("name".into(), Value::String(name));
        spec.rows[i].insert(
            "rating".into(),
            Value::from(rating.parse::<f64>().unwrap_or(0.0)),
        );
        *dirty = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn row_dev(
    ui: &mut egui::Ui,
    spec: &mut TableSpec,
    i: usize,
    w: &[f32],
    pal: &Pal,
    dirty: &mut bool,
    del: &mut Option<usize>,
    _tog: &mut Option<(usize, String)>,
) {
    let mut name = spec.str_field(&spec.rows[i], "name");
    let mut ip = spec.str_field(&spec.rows[i], "ip");
    let status = spec.str_field(&spec.rows[i], "status");
    let mut cpu = spec.str_field(&spec.rows[i], "cpu");
    let mut mem = spec.str_field(&spec.rows[i], "mem");
    let mut ch = false;
    let offline = status == "离线";
    cell(ui, w[0], 40.0, |ui| {
        ui.vertical(|ui| {
            ch |= text_inp(ui, &mut name, w[0] - 4.0, "设备名称", pal, false);
            ch |= text_inp(ui, &mut ip, w[0] - 4.0, "IP / 序列号", pal, true);
        });
    });
    cell(ui, w[1], 40.0, |ui| {
        if pill(ui, &status, dev_tone(&status), None, pal) {
            let nv = cycle_str(&status, &DEV_STATUS);
            let off = nv == "离线";
            spec.set_str(i, "status", nv);
            if off {
                spec.set_num(i, "cpu", 0.0);
                spec.set_num(i, "mem", 0.0);
            }
            *dirty = true;
        }
    });
    cell(ui, w[2], 40.0, |ui| {
        ui.vertical(|ui| {
            for (label, val, key) in [("CPU", &mut cpu, "cpu"), ("MEM", &mut mem, "mem")] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).size(9.0).strong().color(pal.faint));
                    ch |= text_inp(ui, val, 30.0, "0", pal, false);
                    ui.label(RichText::new("%").size(9.0).color(pal.faint));
                    let pct = val.parse::<f32>().unwrap_or(0.0).clamp(0.0, 100.0);
                    let (r, _) = ui.allocate_exact_size(
                        Vec2::new((w[2] - 82.0).max(36.0), 5.0),
                        Sense::hover(),
                    );
                    ui.painter().rect_filled(r, 99.0, pal.pill);
                    let mut f = r;
                    f.set_width(r.width() * pct / 100.0);
                    ui.painter().rect_filled(
                        f,
                        99.0,
                        if pct >= 80.0 {
                            Color32::from_rgb(192, 38, 211)
                        } else {
                            pal.accent
                        },
                    );
                    let _ = key;
                });
            }
        });
    });
    cell(ui, w[3], 40.0, |ui| {
        if del_btn(ui, pal) {
            *del = Some(i);
        }
    });
    let _ = offline;
    if ch {
        spec.rows[i].insert("name".into(), Value::String(name));
        spec.rows[i].insert("ip".into(), Value::String(ip));
        spec.rows[i].insert(
            "cpu".into(),
            Value::from(cpu.parse::<f64>().unwrap_or(0.0).clamp(0.0, 100.0)),
        );
        spec.rows[i].insert(
            "mem".into(),
            Value::from(mem.parse::<f64>().unwrap_or(0.0).clamp(0.0, 100.0)),
        );
        *dirty = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn row_cfg(
    ui: &mut egui::Ui,
    spec: &mut TableSpec,
    i: usize,
    w: &[f32],
    pal: &Pal,
    dirty: &mut bool,
    del: &mut Option<usize>,
    _tog: &mut Option<(usize, String)>,
) {
    let mut name = spec.str_field(&spec.rows[i], "name");
    let mut desc = spec.str_field(&spec.rows[i], "desc");
    let mut value = spec.str_field(&spec.rows[i], "value");
    let on = spec.bool_field(&spec.rows[i], "on");
    let mut ch = false;
    cell(ui, w[0], 40.0, |ui| {
        ui.vertical(|ui| {
            ch |= text_inp(
                ui,
                &mut name,
                w[0] - 4.0,
                "配置项，如 server.port",
                pal,
                true,
            );
            ch |= text_inp(ui, &mut desc, w[0] - 4.0, "说明 / 所属模块", pal, false);
        });
    });
    cell(ui, w[1], 40.0, |ui| {
        ch |= text_inp(ui, &mut value, w[1] - 4.0, "默认值", pal, true);
    });
    cell(ui, w[2], 40.0, |ui| {
        let r = ui.add(
            egui::Button::new(
                RichText::new(if on { "开启" } else { "关闭" })
                    .size(10.5)
                    .strong()
                    .color(if on { Color32::WHITE } else { pal.faint }),
            )
            .fill(if on { pal.accent } else { pal.pill })
            .corner_radius(99)
            .min_size(Vec2::new(48.0, 23.0)),
        );
        if r.clicked() {
            spec.set_bool(i, "on", !on);
            *dirty = true;
        }
    });
    cell(ui, w[3], 40.0, |ui| {
        if del_btn(ui, pal) {
            *del = Some(i);
        }
    });
    if ch {
        spec.rows[i].insert("name".into(), Value::String(name));
        spec.rows[i].insert("desc".into(), Value::String(desc));
        spec.rows[i].insert("value".into(), Value::String(value));
        *dirty = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn row_rct(
    ui: &mut egui::Ui,
    spec: &mut TableSpec,
    i: usize,
    w: &[f32],
    pal: &Pal,
    dirty: &mut bool,
    del: &mut Option<usize>,
    _tog: &mut Option<(usize, String)>,
) {
    let mut name = spec.str_field(&spec.rows[i], "name");
    let mut unit = spec.str_field(&spec.rows[i], "unit");
    let mut base = spec.str_field(&spec.rows[i], "base");
    let mut ch = false;
    let factor = spec.servings.clamp(1.0, 8.0) as f64 / 2.0;
    cell(ui, w[0], 36.0, |ui| {
        ch |= text_inp(ui, &mut name, w[0] - 4.0, "食材名称", pal, false);
    });
    cell(ui, w[1], 36.0, |ui| {
        ch |= text_inp(ui, &mut unit, w[1] - 4.0, "单位", pal, false);
    });
    cell(ui, w[2], 36.0, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ch |= text_inp(ui, &mut base, w[2] - 6.0, "0", pal, false);
        });
    });
    cell(ui, w[3], 36.0, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let b = base.parse::<f64>().unwrap_or(0.0);
            let u = if unit.trim().is_empty() {
                "g"
            } else {
                unit.trim()
            };
            ui.label(
                RichText::new(format!("{} {}", fmt_num(b * factor), u))
                    .size(10.5)
                    .strong()
                    .color(pal.soft),
            );
        });
    });
    cell(ui, w[4], 36.0, |ui| {
        if del_btn(ui, pal) {
            *del = Some(i);
        }
    });
    if ch {
        spec.rows[i].insert("name".into(), Value::String(name));
        spec.rows[i].insert(
            "unit".into(),
            Value::String(if unit.trim().is_empty() {
                "g".into()
            } else {
                unit
            }),
        );
        spec.rows[i].insert(
            "base".into(),
            Value::from(base.parse::<f64>().unwrap_or(0.0).max(0.0)),
        );
        *dirty = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn row_cus(
    ui: &mut egui::Ui,
    spec: &mut TableSpec,
    i: usize,
    w: &[f32],
    pal: &Pal,
    calc: &HashMap<String, Result<Val, String>>,
    dirty: &mut bool,
    del: &mut Option<usize>,
    tog: &mut Option<(usize, String)>,
) {
    let mut edits: Vec<(String, Value)> = Vec::new();
    let row = spec.rows[i].clone();
    for (ci, c) in spec.columns.iter().enumerate() {
        let cw = w.get(ci).copied().unwrap_or(70.0);
        match c.ty.as_str() {
            "calc" => {
                let v = calc.get(&c.key);
                let err = matches!(v, Some(Err(_)));
                let disp = cus_format_value(c, v);
                cell(ui, cw, 36.0, |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let t = ui.label(RichText::new(disp).size(11.0).strong().color(if err {
                            Color32::from_rgb(200, 50, 80)
                        } else {
                            pal.soft
                        }));
                        if err {
                            t.on_hover_text("公式错误");
                        } else {
                            t.on_hover_text(format!("公式：{}", c.formula));
                        }
                    });
                });
            }
            "bool" => {
                let on = spec.bool_field(&row, &c.key);
                cell(ui, cw, 36.0, |ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let b = ui.add(
                            egui::Button::new(
                                RichText::new(if on { "是" } else { "否" })
                                    .size(10.5)
                                    .strong()
                                    .color(if on { Color32::WHITE } else { pal.faint }),
                            )
                            .fill(if on { pal.accent } else { pal.pill })
                            .corner_radius(7)
                            .min_size(Vec2::new(36.0, 22.0)),
                        );
                        if b.clicked() {
                            *tog = Some((i, c.key.clone()));
                        }
                    });
                });
            }
            _ => {
                let mut s = spec.str_field(&row, &c.key);
                cell(ui, cw, 36.0, |ui| {
                    if c.ty == "number" {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if text_inp(ui, &mut s, cw - 4.0, "0", pal, false) {
                                edits.push((
                                    c.key.clone(),
                                    Value::from(s.parse::<f64>().unwrap_or(0.0)),
                                ));
                            }
                        });
                    } else if text_inp(ui, &mut s, cw - 4.0, &c.label, pal, c.ty == "date") {
                        edits.push((c.key.clone(), Value::String(s.clone())));
                    }
                });
            }
        }
    }
    let last = w.last().copied().unwrap_or(24.0);
    cell(ui, last, 36.0, |ui| {
        if del_btn(ui, pal) {
            *del = Some(i);
        }
    });
    if !edits.is_empty() {
        if let Some(r) = spec.rows.get_mut(i) {
            for (k, v) in edits {
                r.insert(k, v);
            }
        }
        *dirty = true;
        let _ = (dirty, spec, i, pal);
    }
}

fn viz_panel(
    ui: &mut egui::Ui,
    spec: &TableSpec,
    shown: &[usize],
    pal: &Pal,
    accent: &Color32,
    accent2: &Color32,
) -> Option<String> {
    let mut filter_click: Option<String> = None;
    let rows: Vec<&Map<String, Value>> = shown.iter().filter_map(|i| spec.rows.get(*i)).collect();
    let id = spec.template.as_str();
    let (title, chip) = match id {
        "task" => (
            "任务概览",
            format!(
                "{}h 总工时",
                fmt_num(rows.iter().map(|r| spec.num_field(r, "hours")).sum())
            ),
        ),
        "fin" => ("支出结构", format!("{} 笔 · 点击分类筛选", rows.len())),
        "fit" => (
            "打卡节奏",
            format!(
                "完成 {}/{}",
                rows.iter().filter(|r| spec.bool_field(r, "done")).count(),
                rows.len()
            ),
        ),
        "wl" => ("清单画像", format!("{} 条", rows.len())),
        "dev" => (
            "负载监测",
            format!(
                "{} 台在线",
                rows.iter()
                    .filter(|r| spec.str_field(r, "status") == "在线")
                    .count()
            ),
        ),
        "cfg" => (
            "配置概览",
            format!(
                "{} 项开启",
                rows.iter().filter(|r| spec.bool_field(r, "on")).count()
            ),
        ),
        "rct" => ("食材构成", format!("{} 人份", spec.servings as i32)),
        _ => ("数据概览", format!("{} 行 · 实时计算", rows.len())),
    };
    Frame::new()
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.line))
        .corner_radius(12)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(202.0);
            ui.horizontal(|ui| {
                let (dr, _) = ui.allocate_exact_size(Vec2::new(6.0, 6.0), Sense::hover());
                ui.painter().circle_filled(dr.center(), 2.5, *accent);
                ui.label(RichText::new(title).size(11.5).strong().color(pal.ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(chip).size(9.0).color(pal.faint));
                });
            });
            ui.add_space(8.0);
            if rows.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("暂无数据").size(11.0).color(pal.faint));
                    ui.label(
                        RichText::new("新增或调整筛选后查看图形分析")
                            .size(9.5)
                            .color(pal.faint),
                    );
                });
                return;
            }
            match id {
                "task" => {
                    let done = rows
                        .iter()
                        .filter(|r| spec.str_field(r, "status") == "已完成")
                        .count();
                    let rate = if rows.is_empty() {
                        0.0
                    } else {
                        done as f32 / rows.len() as f32
                    };
                    ring(
                        ui,
                        rate,
                        &format!("{}%", (rate * 100.0).round() as i32),
                        "完成率",
                        pal,
                        *accent,
                        *accent2,
                    );
                    ui.add_space(4.0);
                    for st in TASK_STATUS {
                        let n = rows
                            .iter()
                            .filter(|r| spec.str_field(r, "status") == st)
                            .count();
                        if legend_btn(
                            ui,
                            st,
                            n,
                            tone_color(task_tone(st), pal.dark).0,
                            &spec.template,
                            pal,
                        ) {
                            filter_click = Some(st.to_string());
                        }
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("项目工时")
                            .size(9.5)
                            .strong()
                            .color(pal.faint),
                    );
                    let mut pm: Vec<(String, f64)> = Vec::new();
                    for r in &rows {
                        let p = spec.str_field(r, "project");
                        let h = spec.num_field(r, "hours");
                        if let Some(e) = pm.iter_mut().find(|(n, _)| *n == p) {
                            e.1 += h;
                        } else {
                            pm.push((p, h));
                        }
                    }
                    pm.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                    pm.truncate(4);
                    let max = pm.iter().map(|(_, h)| *h).fold(1.0f64, f64::max);
                    for (name, h) in &pm {
                        hbar(
                            ui,
                            name,
                            (*h / max) as f32,
                            &format!("{}h", fmt_num(*h)),
                            pal,
                            *accent,
                            *accent2,
                        );
                    }
                }
                "fin" => {
                    let total: f64 = rows.iter().map(|r| spec.num_field(r, "amount")).sum();
                    ring(
                        ui,
                        1.0,
                        &format!("¥{}", fmt_money(total)),
                        "总支出",
                        pal,
                        *accent,
                        *accent2,
                    );
                    ui.add_space(6.0);
                    let mut cats: Vec<(String, f64)> = Vec::new();
                    for r in &rows {
                        let c = spec.str_field(r, "category");
                        let a = spec.num_field(r, "amount");
                        if let Some(e) = cats.iter_mut().find(|(n, _)| *n == c) {
                            e.1 += a;
                        } else {
                            cats.push((c, a));
                        }
                    }
                    cats.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                    for (cat, val) in cats {
                        let pct = if total > 0.0 {
                            (val / total * 100.0).round() as i32
                        } else {
                            0
                        };
                        let r = ui.add(
                            egui::Button::new(
                                RichText::new(format!(
                                    "● {}   ¥{}   {}%",
                                    cat,
                                    fmt_short_money(val),
                                    pct
                                ))
                                .size(10.0)
                                .color(
                                    if spec_filter_eq(ui, &cat) {
                                        pal.accent
                                    } else {
                                        pal.soft
                                    },
                                ),
                            )
                            .fill(Color32::TRANSPARENT)
                            .frame(false),
                        );
                        let _ = r.clicked().then(|| filter_click = Some(cat.clone()));
                    }
                }
                "fit" => {
                    let done = rows.iter().filter(|r| spec.bool_field(r, "done")).count();
                    let rate = if rows.is_empty() {
                        0.0
                    } else {
                        done as f32 / rows.len() as f32
                    };
                    ring(
                        ui,
                        rate,
                        &format!("{}%", (rate * 100.0).round() as i32),
                        "完成率",
                        pal,
                        *accent,
                        *accent2,
                    );
                    ui.add_space(6.0);
                    let total_min: f64 = rows.iter().map(|r| spec.num_field(r, "duration")).sum();
                    ui.label(
                        RichText::new(format!(
                            "累计 {} 分钟 · 日均 {} 分钟",
                            fmt_num(total_min),
                            fmt_num(total_min / rows.len().max(1) as f64)
                        ))
                        .size(10.0)
                        .color(pal.soft),
                    );
                    ui.label(
                        RichText::new(format!("连续打卡 {} 天", fit_streak(spec, &rows)))
                            .size(10.0)
                            .color(pal.soft),
                    );
                }
                "wl" => {
                    let rated: Vec<f64> = rows
                        .iter()
                        .map(|r| spec.num_field(r, "rating"))
                        .filter(|v| *v > 0.0)
                        .collect();
                    let avg = if rated.is_empty() {
                        0.0
                    } else {
                        rated.iter().sum::<f64>() / rated.len() as f64
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if rated.is_empty() {
                                "—".into()
                            } else {
                                format!("{:.1}", avg)
                            })
                            .size(24.0)
                            .strong()
                            .color(pal.ink),
                        );
                        ui.label(RichText::new("/ 10").size(10.0).color(pal.faint));
                    });
                    ui.label(
                        RichText::new(format!("平均评分 · {} 条", rated.len()))
                            .size(9.5)
                            .color(pal.faint),
                    );
                    ui.add_space(6.0);
                    for st in WL_STATUS {
                        let n = rows
                            .iter()
                            .filter(|r| spec.str_field(r, "status") == st)
                            .count();
                        if legend_btn(
                            ui,
                            st,
                            n,
                            tone_color(wl_tone(st), pal.dark).0,
                            &spec.template,
                            pal,
                        ) {
                            filter_click = Some(st.to_string());
                        }
                    }
                }
                "dev" => {
                    let avg_cpu = rows.iter().map(|r| spec.num_field(r, "cpu")).sum::<f64>()
                        / rows.len() as f64;
                    let avg_mem = rows.iter().map(|r| spec.num_field(r, "mem")).sum::<f64>()
                        / rows.len() as f64;
                    ui.horizontal(|ui| {
                        gauge_small(ui, avg_cpu as f32, "CPU", pal, *accent);
                        ui.add_space(4.0);
                        gauge_small(ui, avg_mem as f32, "内存", pal, *accent2);
                    });
                    ui.add_space(6.0);
                    for st in DEV_STATUS {
                        let n = rows
                            .iter()
                            .filter(|r| spec.str_field(r, "status") == st)
                            .count();
                        if legend_btn(
                            ui,
                            st,
                            n,
                            tone_color(dev_tone(st), pal.dark).0,
                            &spec.template,
                            pal,
                        ) {
                            filter_click = Some(st.to_string());
                        }
                    }
                }
                "cfg" => {
                    let on = rows.iter().filter(|r| spec.bool_field(r, "on")).count();
                    let rate = on as f32 / rows.len() as f32;
                    ring(
                        ui,
                        rate,
                        &format!("{}%", (rate * 100.0).round() as i32),
                        "开启占比",
                        pal,
                        *accent,
                        *accent2,
                    );
                    ui.add_space(4.0);
                    if legend_btn(
                        ui,
                        "默认开启",
                        on,
                        Color32::from_rgb(107, 33, 168),
                        "cfg",
                        pal,
                    ) {
                        filter_click = Some("on".into());
                    }
                    if legend_btn(
                        ui,
                        "默认关闭",
                        rows.len() - on,
                        Color32::from_rgb(196, 181, 253),
                        "cfg",
                        pal,
                    ) {
                        filter_click = Some("off".into());
                    }
                }
                "rct" => {
                    let factor = spec.servings.clamp(1.0, 8.0) as f64 / 2.0;
                    let mut data: Vec<(String, f64)> = rows
                        .iter()
                        .map(|r| {
                            let b = spec.num_field(r, "base");
                            let w = if spec.str_field(r, "unit").trim() == "个" {
                                b * factor * 50.0
                            } else {
                                b * factor
                            };
                            (spec.str_field(r, "name"), w)
                        })
                        .collect();
                    data.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                    data.truncate(6);
                    let max = data.iter().map(|(_, w)| *w).fold(1.0f64, f64::max);
                    for (name, w) in &data {
                        hbar(
                            ui,
                            name,
                            (*w / max) as f32,
                            &format!("{}g", fmt_num(*w)),
                            pal,
                            *accent,
                            *accent2,
                        );
                    }
                }
                _ => {
                    let bool_col = spec.columns.iter().find(|c| c.ty == "bool");
                    if let Some(bc) = bool_col {
                        let yes = rows.iter().filter(|r| spec.bool_field(r, &bc.key)).count();
                        let rate = yes as f32 / rows.len() as f32;
                        ring(
                            ui,
                            rate,
                            &format!("{}%", (rate * 100.0).round() as i32),
                            &format!("{} · 是", bc.label),
                            pal,
                            *accent,
                            *accent2,
                        );
                        ui.add_space(4.0);
                        if legend_btn(ui, "是", yes, Color32::from_rgb(124, 58, 237), "cus", pal) {
                            filter_click = Some(format!("bool:{}:true", bc.key));
                        }
                        if legend_btn(
                            ui,
                            "否",
                            rows.len() - yes,
                            Color32::from_rgb(196, 181, 253),
                            "cus",
                            pal,
                        ) {
                            filter_click = Some(format!("bool:{}:false", bc.key));
                        }
                    }
                    let nums: Vec<&Column> = spec
                        .columns
                        .iter()
                        .filter(|c| c.ty == "number" || c.ty == "calc")
                        .collect();
                    if let Some(nc) = nums.iter().max_by(|a, b| {
                        let sa: f64 = rows
                            .iter()
                            .map(|r| cus_value(spec, r, a))
                            .sum::<f64>()
                            .abs();
                        let sb: f64 = rows
                            .iter()
                            .map(|r| cus_value(spec, r, b))
                            .sum::<f64>()
                            .abs();
                        sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
                    }) {
                        let label_col = spec.columns.iter().find(|c| c.ty == "text");
                        let mut items: Vec<(String, f64)> = rows
                            .iter()
                            .enumerate()
                            .map(|(k, r)| {
                                (
                                    label_col
                                        .map(|l| spec.str_field(r, &l.key))
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or_else(|| format!("记录 {}", k + 1)),
                                    cus_value(spec, r, nc),
                                )
                            })
                            .collect();
                        items.sort_by(|a, b| {
                            b.1.abs()
                                .partial_cmp(&a.1.abs())
                                .unwrap_or(std::cmp::Ordering::Equal)
                        });
                        items.truncate(4);
                        let max = items.iter().map(|(_, v)| v.abs()).fold(1.0f64, f64::max);
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("{}排行", nc.label))
                                .size(9.5)
                                .strong()
                                .color(pal.faint),
                        );
                        for (name, v) in &items {
                            hbar(
                                ui,
                                name,
                                (v.abs() / max) as f32,
                                &cus_compact(*v, &nc.label),
                                pal,
                                *accent,
                                *accent2,
                            );
                        }
                        let total: f64 = rows.iter().map(|r| cus_value(spec, r, nc)).sum();
                        ui.label(
                            RichText::new(format!(
                                "合计 {} · 均值 {}",
                                cus_compact(total, &nc.label),
                                cus_fmt_num(total / rows.len() as f64, &nc.label)
                            ))
                            .size(9.5)
                            .color(pal.faint),
                        );
                    }
                }
            }
        });
    filter_click
}

fn spec_filter_eq(ui: &egui::Ui, _cat: &str) -> bool {
    let _ = ui;
    false
}

fn ring(
    ui: &mut egui::Ui,
    frac: f32,
    center_text: &str,
    label: &str,
    pal: &Pal,
    accent: Color32,
    accent2: Color32,
) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(88.0, 88.0), Sense::hover());
    let c = r.center();
    let rad = 34.0;
    let sw = 8.5;
    ui.painter()
        .circle_stroke(c, rad, Stroke::new(sw, pal.pill));
    let n = 64usize;
    let mut pts = Vec::new();
    let frac = frac.clamp(0.0, 1.0);
    for k in 0..=((n as f32 * frac) as usize) {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * k as f32 / n as f32;
        pts.push(c + Vec2::new(a.cos(), a.sin()) * rad);
    }
    if pts.len() >= 2 {
        let color = Pal::mix(accent, accent2, 0.35);
        for w in pts.windows(2) {
            ui.painter()
                .line_segment([w[0], w[1]], Stroke::new(sw, color));
        }
    }
    ui.painter().text(
        c - Vec2::new(0.0, 5.0),
        Align2::CENTER_CENTER,
        center_text,
        egui::FontId::proportional(13.0),
        pal.ink,
    );
    ui.painter().text(
        c + Vec2::new(0.0, 10.0),
        Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(8.5),
        pal.faint,
    );
}

fn gauge_small(ui: &mut egui::Ui, pct: f32, label: &str, pal: &Pal, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(92.0, 78.0), Sense::hover());
    let c = r.center() - Vec2::new(0.0, 4.0);
    let rad = 26.0;
    ui.painter()
        .circle_stroke(c, rad, Stroke::new(7.0, pal.pill));
    let pct = pct.clamp(0.0, 100.0);
    let n = 40usize;
    let mut prev: Option<egui::Pos2> = None;
    for k in 0..=n {
        let a = -std::f32::consts::FRAC_PI_2
            + std::f32::consts::TAU * (k as f32 / n as f32) * pct / 100.0;
        let p = c + Vec2::new(a.cos(), a.sin()) * rad;
        if let Some(pp) = prev {
            ui.painter().line_segment([pp, p], Stroke::new(7.0, color));
        }
        prev = Some(p);
    }
    ui.painter().text(
        c,
        Align2::CENTER_CENTER,
        format!("{}%", pct.round() as i32),
        egui::FontId::proportional(11.0),
        pal.ink,
    );
    ui.painter().text(
        r.center() + Vec2::new(0.0, 24.0),
        Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(9.0),
        pal.faint,
    );
}

fn legend_btn(
    ui: &mut egui::Ui,
    label: &str,
    n: usize,
    color: Color32,
    _tpl: &str,
    pal: &Pal,
) -> bool {
    let r = ui.add(
        egui::Button::new(
            RichText::new(format!("● {}  {}", label, n))
                .size(9.5)
                .color(pal.soft),
        )
        .fill(Color32::TRANSPARENT)
        .frame(false)
        .stroke(Stroke::NONE),
    );
    ui.painter()
        .circle_filled(r.rect.left_center() + Vec2::new(3.0, 0.0), 3.0, color);
    r.clicked()
}

fn hbar(ui: &mut egui::Ui, label: &str, pct: f32, val: &str, pal: &Pal, c1: Color32, c2: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let w = ui.available_width();
        ui.allocate_ui_with_layout(
            Vec2::new(58.0, 16.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let short: String = label.chars().take(4).collect();
                ui.label(RichText::new(short).size(9.0).color(pal.soft));
            },
        );
        let (r, _) = ui.allocate_exact_size(Vec2::new((w - 112.0).max(30.0), 6.0), Sense::hover());
        ui.painter().rect_filled(r, 99.0, pal.pill);
        let mut f = r;
        f.set_width(r.width() * (4.0f32.max(pct * 100.0) / 100.0).clamp(0.0, 1.0));
        ui.painter().rect_filled(f, 99.0, Pal::mix(c1, c2, 0.35));
        ui.allocate_ui_with_layout(
            Vec2::new(44.0, 16.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.label(RichText::new(val).size(8.5).color(pal.faint));
            },
        );
    });
}

fn fit_streak(spec: &TableSpec, rows: &[&Map<String, Value>]) -> usize {
    let mut dates: Vec<String> = rows
        .iter()
        .filter(|r| spec.bool_field(r, "done"))
        .map(|r| spec.str_field(r, "date"))
        .filter(|s| !s.is_empty())
        .collect();
    dates.sort();
    dates.dedup();
    if dates.len() <= 1 {
        return dates.len();
    }
    let day = |s: &str| -> i64 {
        let d: Vec<i64> = s.split('-').filter_map(|p| p.parse().ok()).collect();
        if d.len() < 3 {
            return 0;
        }
        let (mut y, m, dd) = (d[0], d[1], d[2]);
        y -= if m <= 2 { 1 } else { 0 };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = if m > 2 { m - 3 } else { m + 9 };
        let doy = (153 * mp + 2) / 5 + dd - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    };
    let mut best = 1usize;
    let mut cur = 1usize;
    for i in 1..dates.len() {
        let diff = day(&dates[i]) - day(&dates[i - 1]);
        if diff == 1 {
            cur += 1;
            best = best.max(cur);
        } else if diff > 1 {
            cur = 1;
        }
    }
    best
}

// 静默未使用警告（保留接口便于后续扩展）
#[allow(dead_code)]
fn _touch(_: Option<Val>) {
    let _ = seed_rows("task");
}
