//! 活表模板选择弹窗、模板调整弹窗、自定义字段配置弹窗。

use crate::model::{
    Column, ExtraField, LT_LIMIT, TableSpec, all_templates, cus_presets, preset_columns,
    preset_rows, rows_from_preset, validate_schema,
};
use crate::palette::{Pal, template_colors};
use egui::{Align2, Color32, CornerRadius, Frame, Margin, RichText, Stroke, Vec2};
use markd_core_theme::theme::Theme;
use serde_json::{Map, Value, json};

#[derive(Clone, Debug, Default)]
pub struct AdjField {
    pub label: String,
    pub ty: String,
    pub default: String,
}

#[derive(Clone, Debug)]
pub struct AdjustState {
    pub id: String,
    pub title: String,
    pub fields: Vec<AdjField>,
}

#[derive(Clone, Debug)]
pub struct CusDraftField {
    pub key: String,
    pub label: String,
    pub ty: String,
    pub formula: String,
}

#[derive(Clone, Debug)]
pub struct CusDraft {
    pub title: String,
    pub fields: Vec<CusDraftField>,
    pub preset: String,
    pub errors: Vec<String>,
}

fn sep(ui: &mut egui::Ui, color: egui::Color32) {
    let (r, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, color);
}

#[derive(Clone, Debug)]
pub struct PickerState {
    pub open: bool,
    pub cat: String,
    pub q: String,
    /// 点击卡片后的短暂「选中」动效：(模板 id, 到期时间秒)。
    pub choosing: Option<(String, f64)>,
    pub adjust: Option<AdjustState>,
    pub cus: Option<CusDraft>,
}

impl Default for PickerState {
    fn default() -> Self {
        Self {
            open: false,
            cat: "all".into(),
            q: String::new(),
            choosing: None,
            adjust: None,
            cus: None,
        }
    }
}

const CATS: [(&str, &str, &str); 5] = [
    ("all", "全部模板", "全部 8 个模板"),
    ("custom", "自定义", "自由定义字段与公式"),
    ("eff", "效率管理", "任务与清单"),
    ("life", "生活记录", "记账 / 打卡 / 菜谱"),
    ("dev", "开发运维", "设备与配置"),
];

fn cat_name(cat: &str) -> &'static str {
    CATS.iter()
        .find(|(id, ..)| *id == cat)
        .map(|(_, n, _)| *n)
        .unwrap_or("全部模板")
}

impl PickerState {
    pub fn open(&mut self) {
        self.open = true;
        self.cat = "all".into();
        self.q.clear();
        self.choosing = None;
        self.adjust = None;
        self.cus = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.choosing = None;
        self.adjust = None;
        self.cus = None;
    }

    /// 渲染所有活表弹窗；返回需要插入到文档里的围栏源码。
    pub fn show(&mut self, ctx: &egui::Context, theme: &Theme) -> Option<String> {
        if !self.open {
            return None;
        }
        if let Some((id, deadline)) = self.choosing.clone() {
            let now = ctx.input(|i| i.time);
            if now >= deadline {
                self.close();
                return Some(TableSpec::new_from_template(&id).to_fence());
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        let pal = Pal::from_theme(theme);
        let mut out = None;
        if self.adjust.is_some() {
            out = self.show_adjust(ctx, &pal);
        } else if self.cus.is_some() {
            out = self.show_cus(ctx, &pal);
        } else {
            out = self.show_picker(ctx, &pal);
        }
        out
    }

    fn show_picker(&mut self, ctx: &egui::Context, pal: &Pal) -> Option<String> {
        let mut out = None;
        let mut close = false;
        let mut open_adj: Option<AdjustState> = None;
        let mut open_cus = false;
        let mut picked: Option<&'static str> = None;
        let screen = ctx.content_rect();
        // 半透明遮罩
        let mut mask_clicked = false;
        egui::Area::new(egui::Id::new("live_mask"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    r,
                    0.0,
                    Color32::from_black_alpha(if pal.dark { 130 } else { 70 }),
                );
                mask_clicked = resp.clicked();
            });

        let frame = Frame::NONE
            .fill(pal.paper)
            .stroke(Stroke::new(1.0, pal.line))
            .corner_radius(CornerRadius::same(18))
            .inner_margin(Margin::same(0));
        let resp = egui::Window::new("live_picker")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size(Vec2::new(900.0, 620.0))
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(frame)
            .show(ctx, |ui| {
                // 顶部渐变装饰条
                let head_rect = egui::Rect::from_min_size(ui.cursor().min, Vec2::new(900.0, 78.0));
                ui.painter().rect_filled(head_rect, CornerRadius { nw: 18, ne: 18, sw: 0, se: 0 }, Pal::mix(pal.paper, pal.accent, 0.085));
                ui.allocate_ui_with_layout(head_rect.size(), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    ui.set_width(900.0);
                    ui.horizontal(|ui| {
                        ui.add_space(22.0);
                        ui.add_space(4.0);
                        // logo
                        let (r, _) = ui.allocate_exact_size(Vec2::new(36.0, 36.0), egui::Sense::hover());
                        let c = r.center();
                        ui.painter().circle_filled(c, 18.0, Pal::mix(pal.accent, pal.accent2, 0.35));
                        ui.painter().text(c, Align2::CENTER_CENTER, "▦", egui::FontId::proportional(19.0), Color32::WHITE);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("插入活表").size(19.0).strong().color(pal.ink));
                                ui.label(RichText::new("LIVE TABLE").size(10.0).strong().color(pal.accent));
                            });
                            ui.label(RichText::new("动态数据块模板库 · 点击卡片直接插入，点「调整」可先改标题或追加字段").size(11.0).color(pal.faint));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(16.0);
                            let x = ui.add(egui::Button::new(RichText::new("✕").size(15.0).color(pal.soft)).frame(false).min_size(Vec2::new(28.0, 28.0)));
                            if x.clicked() {
                                close = true;
                            }
                            ui.add_space(8.0);
                            let pill = Frame::new().fill(Pal::mix(pal.paper, pal.accent, 0.12)).corner_radius(99).inner_margin(Margin::symmetric(11, 5))
                                .show(ui, |ui| {
                                    ui.label(RichText::new("8 个模板 · 含自定义表格").size(10.5).strong().color(pal.accent));
                                });
                            ui.add_space(8.0);
                        });
                    });
                });
                ui.advance_cursor_after_rect(head_rect);
                sep(ui, pal.line);

                // 主体
                ui.horizontal_top(|ui| {
                    // 左侧分类栏
                    Frame::new().fill(Pal::mix(pal.paper, pal.card, 0.6)).inner_margin(Margin::symmetric(14, 16)).show(ui, |ui| {
                        ui.set_width(184.0);
                        ui.set_min_height(480.0);
                        ui.label(RichText::new("模板分类  CATEGORIES").size(9.5).strong().color(pal.faint));
                        ui.add_space(8.0);
                        for (id, name, desc) in CATS {
                            let active = self.cat == id;
                            let count = if id == "all" { 8 } else { all_templates().iter().filter(|m| m.cat == id).count() };
                            let fill = if active { Pal::mix(pal.paper, pal.accent, 0.13) } else { Color32::TRANSPARENT };
                            let text = if active { pal.accent } else { pal.soft };
                            let r = Frame::new().fill(fill).corner_radius(10).inner_margin(Margin::symmetric(9, 7)).show(ui, |ui| {
                                ui.set_min_width(152.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(name).size(12.0).strong().color(text));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(RichText::new(format!("{}", count)).size(10.0).color(pal.faint));
                                    });
                                });
                                ui.label(RichText::new(desc).size(9.5).color(pal.faint));
                            });
                            let resp = ui.interact(r.response.rect, ui.id().with(("ltcat", id)), egui::Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                self.cat = id.into();
                                self.q.clear();
                            }
                            ui.add_space(4.0);
                        }
                        ui.add_space(12.0);
                        // 提示卡
                        Frame::new()
                            .fill(Pal::mix(pal.paper, pal.accent, 0.07))
                            .stroke(Stroke::new(1.0, Pal::mix(pal.line, pal.accent, 0.35)))
                            .corner_radius(12)
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(138.0);
                                ui.label(RichText::new("活表 · 动态数据块").size(11.5).strong().color(pal.accent));
                                ui.add_space(4.0);
                                let tips = [
                                    "插入后仍属于文章，可直接编辑单元格、增删记录。",
                                    "自定义表格可配置表头类型与计算列，并随文档保存。",
                                ];
                                for t in tips {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new("•").size(10.0).color(pal.accent));
                                        ui.label(RichText::new(t).size(9.5).color(pal.soft));
                                    });
                                    ui.add_space(3.0);
                                }
                            });
                    });
                    ui.add_space(14.0);
                    // 右侧主区域
                    ui.vertical(|ui| {
                        ui.set_width(650.0);
                        ui.add_space(12.0);
                        let q = self.q.trim().to_lowercase();
                        let list: Vec<_> = all_templates()
                            .into_iter()
                            .filter(|m| self.cat == "all" || m.cat == self.cat)
                            .filter(|m| {
                                if q.is_empty() {
                                    return true;
                                }
                                let hay = format!("{} {} {} {}", m.name, m.desc, cat_name(m.cat), m.tags).to_lowercase();
                                q.split_whitespace().all(|t| hay.contains(t))
                            })
                            .collect();
                        ui.horizontal(|ui| {
                            if q.is_empty() {
                                ui.label(RichText::new(cat_name(&self.cat)).size(15.0).strong().color(pal.ink));
                                ui.label(RichText::new(format!("{} 个模板", list.len())).size(10.5).color(pal.faint));
                            } else {
                                ui.label(RichText::new(format!("搜索 “{}”", self.q.trim())).size(15.0).strong().color(pal.ink));
                                ui.label(RichText::new(format!("{} 个结果", list.len())).size(10.5).color(pal.faint));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                // 搜索框
                                let sr = Frame::new()
                                    .fill(pal.paper)
                                    .stroke(Stroke::new(1.0, pal.line))
                                    .corner_radius(10)
                                    .inner_margin(Margin::symmetric(9, 5))
                                    .show(ui, |ui| {
                                        ui.set_width(220.0);
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("⌕").size(13.0).color(pal.faint));
                                            let te = egui::TextEdit::singleline(&mut self.q)
                                                .hint_text("搜索模板 / 场景...")
                                                .frame(egui::Frame::NONE)
                                                .desired_width(160.0)
                                                .text_color(pal.ink)
                                                .font(egui::FontId::proportional(11.5));
                                            ui.add(te);
                                            if !self.q.is_empty() {
                                                if ui.add(egui::Button::new(RichText::new("✕").size(10.0).color(pal.faint)).frame(false)).clicked() {
                                                    self.q.clear();
                                                }
                                            }
                                        });
                                    });
                                let _ = sr;
                            });
                        });
                        ui.label(RichText::new(format!("{} · {}", cat_name(&self.cat), match self.cat.as_str() {
                            "custom" => "自由定义字段与计算列",
                            "eff" => "任务与清单，效率提升",
                            "life" => "记录生活里的每一笔",
                            "dev" => "设备与配置速查",
                            _ => "全部活表模板",
                        })).size(10.5).color(pal.faint));
                        ui.add_space(10.0);

                        egui::ScrollArea::vertical().id_salt(("live_cards_scroll", self.cat.clone(), self.q.clone())).max_height(450.0).show(ui, |ui| {
                            if list.is_empty() {
                                ui.add_space(60.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(RichText::new("没有找到匹配的模板").size(14.0).strong().color(pal.soft));
                                    ui.add_space(6.0);
                                    ui.label(RichText::new("换个关键词试试，或清空搜索查看全部模板").size(11.0).color(pal.faint));
                                    ui.add_space(10.0);
                                    if ui.add(egui::Button::new(RichText::new("清空搜索").size(11.5).color(pal.accent)).corner_radius(8)).clicked() {
                                        self.q.clear();
                                    }
                                });
                                return;
                            }
                            let card_w = 308.0;
                            let mut idx = 0usize;
                            while idx < list.len() {
                                ui.horizontal(|ui| {
                                    for card in list.iter().skip(idx).take(2) {
                                        let id = card.id;
                                        let (accent, accent2) = template_colors(id);
                                        let hover_id = ui.id().with(("ltcard", id));
                                        let frame = Frame::new()
                                            .fill(pal.paper)
                                            .stroke(Stroke::new(1.0, pal.line))
                                            .corner_radius(14)
                                            .inner_margin(Margin::same(13));
                                        let cr = ui.scope_builder(
                                            egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(ui.cursor().min, Vec2::new(card_w, 214.0))),
                                            |ui| {
                                                frame.show(ui, |ui| {
                                                    ui.set_width(card_w - 26.0);
                                                    ui.set_min_height(190.0);
                                                    // 顶部
                                                    ui.horizontal(|ui| {
                                                        let (ir, _) = ui.allocate_exact_size(Vec2::new(30.0, 30.0), egui::Sense::hover());
                                                        let c = ir.center();
                                                        ui.painter().rect_filled(ir, 9.0, Pal::mix(pal.paper, accent, if pal.dark { 0.42 } else { 0.16 }));
                                                        ui.painter().text(c, Align2::CENTER_CENTER, template_glyph(id), egui::FontId::proportional(15.0), if pal.dark { accent2 } else { accent });
                                                        ui.add_space(4.0);
                                                        ui.vertical(|ui| {
                                                            ui.label(RichText::new(card.name).size(13.5).strong().color(pal.ink));
                                                            let sub = if id == "cus" { "自定义 · 5 种字段类型".to_string() } else { format!("{} · {} 个示例字段", cat_name(card.cat), fields_count(id)) };
                                                            ui.label(RichText::new(sub).size(9.5).color(pal.faint));
                                                        });
                                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new("＋").size(15.0).color(pal.accent));
                                                        });
                                                    });
                                                    ui.add_space(7.0);
                                                    ui.label(RichText::new(card.desc).size(10.5).color(pal.soft));
                                                    ui.add_space(8.0);
                                                    // mini 预览
                                                    Frame::new().fill(pal.card).stroke(Stroke::new(1.0, pal.line)).corner_radius(8).inner_margin(Margin::symmetric(9, 7)).show(ui, |ui| {
                                                        ui.set_width(card_w - 48.0);
                                                        mini_preview(ui, id, pal);
                                                    });
                                                    ui.add_space(8.0);
                                                    ui.horizontal(|ui| {
                                                        let meta = if id == "cus" { "自由定义字段 · 6 个示例字段".to_string() } else { format!("示例数据 · {} {}", crate::model::seed_rows(id).len(), card.unit) };
                                                        ui.label(RichText::new(meta).size(9.5).color(pal.faint));
                                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            if id != "cus" {
                                                                let adj = ui.add(egui::Button::new(RichText::new("调整").size(10.5).color(pal.soft)).fill(pal.pill).corner_radius(7).min_size(Vec2::new(42.0, 23.0)));
                                                                if adj.clicked() {
                                                                    open_adj = Some(AdjustState { id: id.to_string(), title: String::new(), fields: Vec::new() });
                                                                }
                                                            }
                                                            ui.label(RichText::new(if id == "cus" { "配置并插入 →" } else { "插入 →" }).size(10.5).strong().color(pal.accent));
                                                        });
                                                    });
                                                });
                                            },
                                        );
                                        let resp = ui.interact(cr.response.rect, hover_id, egui::Sense::click());
                                        if resp.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                            ui.painter().rect_stroke(cr.response.rect, 14.0, Stroke::new(1.0, Pal::mix(pal.line, accent, 0.6)), egui::StrokeKind::Inside);
                                        }
                                        if resp.clicked() {
                                            picked = Some(id);
                                        }
                                        ui.add_space(10.0);
                                    }
                                });
                                idx += 2;
                            }
                        });
                    });
                });
                ui.add_space(2.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add_space(18.0);
                    ui.label(RichText::new("点击卡片即可插入 · 点「调整」可在插入前追加字段 · 「自定义表格」会先打开字段配置").size(10.0).color(pal.faint));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(16.0);
                        ui.label(RichText::new("Esc 关闭").size(10.0).color(pal.faint));
                    });
                });
                ui.add_space(8.0);
            });

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if !self.q.is_empty() {
                self.q.clear();
            } else {
                close = true;
            }
        }
        if mask_clicked {
            close = true;
        }
        let _ = resp;

        if close {
            self.close();
            return None;
        }
        if let Some(adj) = open_adj {
            self.adjust = Some(adj);
            return None;
        }
        if let Some(id) = picked {
            if id == "cus" {
                let cols = preset_columns("budget");
                self.cus = Some(CusDraft {
                    title: "预算管理".into(),
                    preset: "budget".into(),
                    fields: cols
                        .into_iter()
                        .map(|c| CusDraftField {
                            key: c.key,
                            label: c.label,
                            ty: c.ty,
                            formula: c.formula,
                        })
                        .collect(),
                    errors: Vec::new(),
                });
            } else if self.choosing.is_none() {
                let now = ctx.input(|i| i.time);
                self.choosing = Some((id.to_string(), now + 0.18));
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
            }
        }
        if let Some((_, deadline)) = self.choosing.clone() {
            let now = ctx.input(|i| i.time);
            let alpha = ((deadline - now) / 0.18).clamp(0.0, 1.0);
            let screen = ctx.content_rect();
            egui::Area::new(egui::Id::new("live_choosing_mask"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let (r, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                    ui.painter().rect_filled(
                        r,
                        0.0,
                        Color32::from_black_alpha((alpha * 28.0) as u8),
                    );
                });
        }
        out
    }

    fn show_adjust(&mut self, ctx: &egui::Context, pal: &Pal) -> Option<String> {
        let mut out = None;
        let mut done = false;
        let mut cancel = false;
        let Some(adj) = self.adjust.as_mut() else {
            return None;
        };
        let meta = crate::model::template_meta(&adj.id);
        let (accent, _) = template_colors(&adj.id);
        let frame = Frame::NONE
            .fill(pal.paper)
            .stroke(Stroke::new(1.0, pal.line))
            .corner_radius(18)
            .inner_margin(Margin::same(20));
        egui::Window::new("live_adjust")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size(Vec2::new(520.0, 500.0))
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if adj.id == "cus" {
                            "调整自定义表格"
                        } else {
                            "调整模板"
                        })
                        .size(17.0)
                        .strong()
                        .color(pal.ink),
                    );
                    ui.label(
                        RichText::new("ADJUST TEMPLATE")
                            .size(9.0)
                            .strong()
                            .color(pal.faint),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("✕").size(14.0).color(pal.soft))
                                    .frame(false),
                            )
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                });
                ui.label(
                    RichText::new(format!(
                        "{} · 可在插入前修改标题，或追加自定义字段",
                        meta.as_ref().map(|m| m.name).unwrap_or("活表")
                    ))
                    .size(10.5)
                    .color(pal.faint),
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new("表格标题")
                        .size(11.0)
                        .strong()
                        .color(pal.soft),
                );
                ui.add_space(3.0);
                let hint = meta
                    .as_ref()
                    .map(|m| m.name.to_string())
                    .unwrap_or_default();
                Frame::new()
                    .fill(pal.card)
                    .stroke(Stroke::new(1.0, pal.line))
                    .corner_radius(9)
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut adj.title)
                                .hint_text(hint)
                                .frame(egui::Frame::NONE)
                                .desired_width(f32::INFINITY)
                                .text_color(pal.ink),
                        );
                    });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("追加扩展字段")
                            .size(11.5)
                            .strong()
                            .color(pal.ink),
                    );
                    ui.label(
                        RichText::new(format!("已追加 {} 个", adj.fields.len()))
                            .size(10.0)
                            .color(pal.faint),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("＋ 添加字段").size(10.5).color(pal.accent),
                                )
                                .fill(Pal::mix(pal.paper, pal.accent, 0.1))
                                .corner_radius(8),
                            )
                            .clicked()
                        {
                            adj.fields.push(AdjField {
                                label: String::new(),
                                ty: "text".into(),
                                default: String::new(),
                            });
                        }
                    });
                });
                ui.add_space(4.0);
                let mut remove: Option<usize> = None;
                egui::ScrollArea::vertical()
                    .id_salt("adj_fields")
                    .max_height(230.0)
                    .show(ui, |ui| {
                        if adj.fields.is_empty() {
                            ui.add_space(14.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("还没有扩展字段").size(11.0).color(pal.faint),
                                );
                                ui.label(
                                    RichText::new("点击右上角「添加字段」为每条记录追加自定义列")
                                        .size(10.0)
                                        .color(pal.faint),
                                );
                            });
                        }
                        for (i, f) in adj.fields.iter_mut().enumerate() {
                            Frame::new()
                                .fill(pal.card)
                                .stroke(Stroke::new(1.0, pal.line))
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(9, 7))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!("{}", i + 1))
                                                .size(10.0)
                                                .color(pal.faint),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut f.label)
                                                .hint_text("字段名")
                                                .frame(egui::Frame::NONE)
                                                .desired_width(130.0)
                                                .text_color(pal.ink),
                                        );
                                        type_combo(ui, ui.id().with(("adjty", i)), &mut f.ty, pal);
                                        ui.add(
                                            egui::TextEdit::singleline(&mut f.default)
                                                .hint_text("默认值")
                                                .frame(egui::Frame::NONE)
                                                .desired_width(100.0)
                                                .text_color(pal.ink),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("✕")
                                                                .size(11.0)
                                                                .color(pal.faint),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    remove = Some(i);
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });
                if let Some(i) = remove {
                    adj.fields.remove(i);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("插入活表")
                                        .size(12.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(accent)
                                .corner_radius(9)
                                .min_size(Vec2::new(92.0, 32.0)),
                            )
                            .clicked()
                        {
                            let mut spec = TableSpec::new_from_template(&adj.id);
                            spec.title = adj.title.trim().to_string();
                            for (k, f) in adj.fields.iter().enumerate() {
                                if f.label.trim().is_empty() {
                                    continue;
                                }
                                let key = format!("e{}", k + 1);
                                let default = match f.ty.as_str() {
                                    "number" => {
                                        Value::from(f.default.trim().parse::<f64>().unwrap_or(0.0))
                                    }
                                    "bool" => json!(matches!(
                                        f.default.trim(),
                                        "true" | "1" | "是" | "开启"
                                    )),
                                    _ => Value::String(f.default.clone()),
                                };
                                spec.extra_fields.push(ExtraField {
                                    key: key.clone(),
                                    label: f.label.trim().to_string(),
                                    ty: f.ty.clone(),
                                    default: default.clone(),
                                });
                                for row in spec.rows.iter_mut() {
                                    row.insert(key.clone(), default.clone());
                                }
                            }
                            out = Some(spec.to_fence());
                            done = true;
                        }
                        ui.add_space(6.0);
                        if ui
                            .add(
                                egui::Button::new(RichText::new("取消").size(12.0).color(pal.soft))
                                    .fill(pal.pill)
                                    .corner_radius(9)
                                    .min_size(Vec2::new(58.0, 32.0)),
                            )
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                });
            });
        if done || cancel {
            self.adjust = None;
            if done {
                self.close();
            }
        }
        let _ = LT_LIMIT;
        out
    }

    fn show_cus(&mut self, ctx: &egui::Context, pal: &Pal) -> Option<String> {
        let mut out = None;
        let mut done = false;
        let mut cancel = false;
        let Some(cus) = self.cus.as_mut() else {
            return None;
        };
        let frame = Frame::NONE
            .fill(pal.paper)
            .stroke(Stroke::new(1.0, pal.line))
            .corner_radius(18)
            .inner_margin(Margin::same(20));
        egui::Window::new("live_cus")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size(Vec2::new(620.0, 580.0))
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("自定义表格")
                            .size(17.0)
                            .strong()
                            .color(pal.ink),
                    );
                    ui.label(
                        RichText::new("CUSTOM LIVE TABLE")
                            .size(9.0)
                            .strong()
                            .color(pal.faint),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("✕").size(14.0).color(pal.soft))
                                    .frame(false),
                            )
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                });
                ui.label(
                    RichText::new("自由定义表头字段、类型与计算列，插入后直接显示示例数据")
                        .size(10.5)
                        .color(pal.faint),
                );
                ui.add_space(10.0);
                ui.label(
                    RichText::new("从预设开始")
                        .size(11.0)
                        .strong()
                        .color(pal.soft),
                );
                ui.add_space(4.0);
                let presets = cus_presets();
                let mut apply_preset: Option<String> = None;
                ui.horizontal(|ui| {
                    for p in &presets {
                        let active = cus.preset == p.id;
                        let fill = if active {
                            Pal::mix(pal.paper, pal.accent, 0.14)
                        } else {
                            pal.card
                        };
                        let stroke = Stroke::new(1.0, if active { pal.accent } else { pal.line });
                        let r = Frame::new()
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(10)
                            .inner_margin(Margin::symmetric(11, 7))
                            .show(ui, |ui| {
                                ui.set_width(166.0);
                                ui.label(
                                    RichText::new(p.name).size(12.0).strong().color(if active {
                                        pal.accent
                                    } else {
                                        pal.ink
                                    }),
                                );
                                ui.label(RichText::new(p.desc).size(9.5).color(pal.faint));
                            });
                        let resp = ui.interact(
                            r.response.rect,
                            ui.id().with(("cusp", p.id)),
                            egui::Sense::click(),
                        );
                        if resp.clicked() {
                            apply_preset = Some(p.id.to_string());
                        }
                        ui.add_space(6.0);
                    }
                });
                if let Some(pid) = apply_preset {
                    cus.preset = pid.clone();
                    let p = presets.iter().find(|p| p.id == pid);
                    if let Some(p) = p {
                        cus.title = p.title.to_string();
                        cus.fields = p
                            .labels
                            .iter()
                            .enumerate()
                            .map(|(i, (label, ty, formula))| CusDraftField {
                                key: format!("c{}", i + 1),
                                label: (*label).to_string(),
                                ty: (*ty).to_string(),
                                formula: (*formula).to_string(),
                            })
                            .collect();
                    }
                    cus.errors.clear();
                }
                ui.add_space(10.0);
                ui.label(
                    RichText::new("表格标题")
                        .size(11.0)
                        .strong()
                        .color(pal.soft),
                );
                ui.add_space(3.0);
                Frame::new()
                    .fill(pal.card)
                    .stroke(Stroke::new(1.0, pal.line))
                    .corner_radius(9)
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut cus.title)
                                .hint_text("表格标题")
                                .frame(egui::Frame::NONE)
                                .desired_width(f32::INFINITY)
                                .text_color(pal.ink),
                        );
                    });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("字段列表").size(11.5).strong().color(pal.ink));
                    ui.label(
                        RichText::new(format!("{} 个字段", cus.fields.len()))
                            .size(10.0)
                            .color(pal.faint),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("＋ 添加字段").size(10.5).color(pal.accent),
                                )
                                .fill(Pal::mix(pal.paper, pal.accent, 0.1))
                                .corner_radius(8),
                            )
                            .clicked()
                        {
                            let n = cus.fields.len() + 1;
                            cus.fields.push(CusDraftField {
                                key: format!("c{}", n),
                                label: String::new(),
                                ty: "text".into(),
                                formula: String::new(),
                            });
                        }
                    });
                });
                ui.add_space(4.0);
                let mut remove: Option<usize> = None;
                egui::ScrollArea::vertical()
                    .id_salt("cus_fields")
                    .max_height(235.0)
                    .show(ui, |ui| {
                        for (i, f) in cus.fields.iter_mut().enumerate() {
                            Frame::new()
                                .fill(pal.card)
                                .stroke(Stroke::new(1.0, pal.line))
                                .corner_radius(10)
                                .inner_margin(Margin::symmetric(9, 6))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(cus_type_label_short(&f.ty))
                                                .size(9.5)
                                                .strong()
                                                .color(pal.accent),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut f.label)
                                                .hint_text("字段名")
                                                .frame(egui::Frame::NONE)
                                                .desired_width(140.0)
                                                .text_color(pal.ink),
                                        );
                                        type_combo(ui, ui.id().with(("custy", i)), &mut f.ty, pal);
                                        if f.ty == "calc" {
                                            ui.add(
                                                egui::TextEdit::singleline(&mut f.formula)
                                                    .hint_text("公式，如 {预算} - {支出}")
                                                    .frame(egui::Frame::NONE)
                                                    .desired_width(170.0)
                                                    .text_color(pal.ink),
                                            );
                                        } else {
                                            ui.add_space(172.0);
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("✕")
                                                                .size(11.0)
                                                                .color(pal.faint),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    remove = Some(i);
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });
                if let Some(i) = remove {
                    cus.fields.remove(i);
                    for (k, f) in cus.fields.iter_mut().enumerate() {
                        f.key = format!("c{}", k + 1);
                    }
                }
                if !cus.errors.is_empty() {
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(220, 38, 38, 22))
                        .stroke(Stroke::new(
                            1.0,
                            Color32::from_rgba_unmultiplied(220, 38, 38, 70),
                        ))
                        .corner_radius(8)
                        .inner_margin(Margin::symmetric(9, 6))
                        .show(ui, |ui| {
                            for e in &cus.errors {
                                ui.label(
                                    RichText::new(format!("• {}", e))
                                        .size(10.5)
                                        .color(Color32::from_rgb(200, 50, 80)),
                                );
                            }
                        });
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("插入活表")
                                        .size(12.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(pal.accent)
                                .corner_radius(9)
                                .min_size(Vec2::new(92.0, 32.0)),
                            )
                            .clicked()
                        {
                            let cols: Vec<Column> = cus
                                .fields
                                .iter()
                                .enumerate()
                                .map(|(i, f)| Column {
                                    key: format!("c{}", i + 1),
                                    label: f.label.trim().to_string(),
                                    ty: f.ty.clone(),
                                    formula: f.formula.trim().to_string(),
                                })
                                .collect();
                            let errs = validate_schema(&cus.title, &cols);
                            if !errs.is_empty() {
                                cus.errors = errs;
                            } else {
                                let mut spec = TableSpec {
                                    template: "cus".into(),
                                    title: cus.title.trim().to_string(),
                                    servings: 2.0,
                                    columns: cols.clone(),
                                    extra_fields: Vec::new(),
                                    rows: Vec::new(),
                                };
                                let preset = cus_presets().into_iter().find(|p| p.id == cus.preset);
                                let rows = if let Some(p) = preset {
                                    if p.labels.len() == cols.len() {
                                        let mut rs = preset_rows(p.id);
                                        // 重新按列 key 对齐
                                        for (i, r) in rs.iter_mut().enumerate() {
                                            let _ = i;
                                            for c in &cols {
                                                r.entry(c.key.clone()).or_insert(Value::Null);
                                            }
                                        }
                                        rs
                                    } else {
                                        Vec::new()
                                    }
                                } else {
                                    Vec::new()
                                };
                                spec.rows = rows;
                                out = Some(spec.to_fence());
                                done = true;
                            }
                        }
                        ui.add_space(6.0);
                        if ui
                            .add(
                                egui::Button::new(RichText::new("取消").size(12.0).color(pal.soft))
                                    .fill(pal.pill)
                                    .corner_radius(9)
                                    .min_size(Vec2::new(58.0, 32.0)),
                            )
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                });
            });
        if done || cancel {
            self.cus = None;
            if done {
                self.close();
            }
        }
        out
    }
}

fn cus_type_label_short(ty: &str) -> &'static str {
    match ty {
        "text" => "文本",
        "number" => "数值",
        "date" => "日期",
        "bool" => "布尔",
        "calc" => "fx",
        _ => "文本",
    }
}

fn type_combo(ui: &mut egui::Ui, id: egui::Id, val: &mut String, pal: &Pal) {
    let opts = [
        ("text", "字符串"),
        ("number", "浮点数"),
        ("date", "日期"),
        ("bool", "布尔"),
        ("calc", "计算列"),
    ];
    let current = opts
        .iter()
        .find(|(k, _)| *k == val)
        .map(|(_, l)| *l)
        .unwrap_or("字符串");
    let mut changed: Option<String> = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(RichText::new(current).size(10.5).color(pal.soft))
        .width(64.0)
        .show_ui(ui, |ui| {
            for (k, l) in opts {
                if ui
                    .selectable_label(val == k, RichText::new(l).size(10.5))
                    .clicked()
                {
                    changed = Some(k.to_string());
                }
            }
        });
    if let Some(c) = changed {
        *val = c;
    }
}

fn template_glyph(id: &str) -> &'static str {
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

fn fields_count(id: &str) -> usize {
    match id {
        "task" => 7,
        "fin" => 4,
        "fit" => 4,
        "wl" => 4,
        "dev" => 5,
        "cfg" => 4,
        "rct" => 3,
        _ => 5,
    }
}

fn mini_preview(ui: &mut egui::Ui, id: &str, pal: &Pal) {
    let rows = crate::model::seed_rows(id);
    let lines: Vec<(String, String)> = match id {
        "task" => rows
            .iter()
            .take(2)
            .map(|r| {
                (
                    r.get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    "进行中".to_string(),
                )
            })
            .collect(),
        "fin" => rows
            .iter()
            .take(2)
            .map(|r| {
                (
                    r.get("note")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    format!(
                        "¥{:.2}",
                        r.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0)
                    ),
                )
            })
            .collect(),
        "fit" => rows
            .iter()
            .take(2)
            .map(|r| {
                (
                    r.get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    format!(
                        "{} 分钟",
                        r.get("duration").and_then(|v| v.as_u64()).unwrap_or(0)
                    ),
                )
            })
            .collect(),
        "wl" => rows
            .iter()
            .take(2)
            .map(|r| {
                (
                    r.get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    format!(
                        "{} 分",
                        r.get("rating").and_then(|v| v.as_f64()).unwrap_or(0.0)
                    ),
                )
            })
            .collect(),
        "dev" => rows
            .iter()
            .take(2)
            .map(|r| {
                (
                    r.get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    format!(
                        "CPU {}%",
                        r.get("cpu").and_then(|v| v.as_u64()).unwrap_or(0)
                    ),
                )
            })
            .collect(),
        "cfg" => rows
            .iter()
            .take(2)
            .map(|r| {
                (
                    r.get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    r.get("value")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                )
            })
            .collect(),
        "rct" => rows
            .iter()
            .take(2)
            .map(|r| {
                (
                    r.get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    format!(
                        "{} {}",
                        r.get("base").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        r.get("unit").and_then(|v| v.as_str()).unwrap_or("")
                    ),
                )
            })
            .collect(),
        _ => vec![
            ("项目".into(), "预算 / 支出".into()),
            ("年度服务器续费".into(), "¥8,000 / ¥6,120".into()),
        ],
    };
    for (i, (a, b)) in lines.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if i == 0 { "▸" } else { " " })
                    .size(8.5)
                    .color(pal.accent),
            );
            ui.label(RichText::new(a).size(9.5).strong().color(if i == 0 {
                pal.soft
            } else {
                pal.ink
            }));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(b).size(9.0).color(pal.faint));
            });
        });
    }
    let _ = rows_from_preset;
    let _ = Map::<String, Value>::new();
}
