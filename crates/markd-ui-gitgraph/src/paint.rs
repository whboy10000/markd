//! 纯 egui Painter 绘制：泳道基准线、父子连线、提交节点与信息标签。

use super::layout::{Layout, assign_lanes};
use super::model::{CommitKind, GitGraph, PALETTE, color_of, rgb};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use markd_core_theme::theme::Theme;

fn lane_ref_name<'a>(graph: &'a GitGraph, layout: &'a Layout, lane: usize) -> Option<&'a str> {
    if let Some((name, _, _)) = layout.virtual_branches.iter().find(|(_, l, _)| *l == lane) {
        return Some(name.as_str());
    }
    graph
        .refs
        .iter()
        .find(|r| layout.lanes.get(r.commit) == Some(&lane))
        .map(|r| r.name.as_str())
}

pub(crate) fn lane_color(graph: &GitGraph, layout: &Layout, lane: usize) -> Color32 {
    lane_ref_name(graph, layout, lane)
        .map(|name| color_of(graph, name))
        .unwrap_or_else(|| rgb(PALETTE[lane % PALETTE.len()]))
}

fn curve(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2) -> Vec<Pos2> {
    (0..=10)
        .map(|i| {
            let t = i as f32 / 10.0;
            let u = 1.0 - t;
            Pos2::new(
                u * u * u * p0.x
                    + 3.0 * u * u * t * p1.x
                    + 3.0 * u * t * t * p2.x
                    + t * t * t * p3.x,
                u * u * u * p0.y
                    + 3.0 * u * u * t * p1.y
                    + 3.0 * u * t * t * p2.y
                    + t * t * t * p3.y,
            )
        })
        .collect()
}

pub fn draw_graph(ui: &mut egui::Ui, code: &str, theme: &Theme) -> egui::Response {
    let graph = super::source::parse(code);
    let layout = assign_lanes(&graph);
    let w = ui.available_width().max(320.0).min(1200.0);
    let lane_h = 62.0;
    let h = (layout.lane_count as f32 * lane_h + 46.0).max(96.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let p = ui.painter();
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return resp;
    }
    if graph.commits.is_empty() {
        for (i, line) in code.lines().enumerate() {
            p.text(
                rect.min + Vec2::new(6.0, 12.0 + i as f32 * 16.0),
                Align2::LEFT_TOP,
                line,
                FontId::proportional(12.0),
                theme.dim,
            );
        }
        return resp;
    }

    let pad_l = 104.0;
    let seg = (w - pad_l - 56.0) / (graph.commits.len() as f32 + 1.0);
    let x_of = |i: usize| rect.min.x + pad_l + i as f32 * seg;
    let y_of = |lane: usize| rect.min.y + 26.0 + lane as f32 * lane_h;

    // 车道基准虚线。
    let guide = theme.dim.gamma_multiply(0.55);
    for lane in 0..layout.lane_count {
        let y = y_of(lane);
        let mut x = rect.min.x + pad_l - 14.0;
        while x < rect.max.x - 12.0 {
            let x2 = (x + 3.0).min(rect.max.x - 12.0);
            p.line_segment([Pos2::new(x, y), Pos2::new(x2, y)], Stroke::new(1.0, guide));
            x += 8.0;
        }
    }

    // 每条父子边：同车道直线，跨车道走一段三次贝塞尔。
    for (i, commit) in graph.commits.iter().enumerate() {
        let lane_to = layout.lanes[i];
        for &parent in &commit.parents {
            let lane_from = layout.lanes[parent];
            let color = lane_color(&graph, &layout, lane_from);
            let stroke = Stroke::new(3.5, color);
            let a = Pos2::new(x_of(parent), y_of(lane_from));
            let b = Pos2::new(x_of(i), y_of(lane_to));
            if lane_from == lane_to {
                p.line_segment([a, b], stroke);
            } else {
                let bend = (b.x - a.x) * 0.55;
                p.add(egui::Shape::line(
                    curve(
                        a,
                        Pos2::new(a.x + bend, a.y),
                        Pos2::new(b.x - bend * 0.35, b.y),
                        b,
                    ),
                    stroke,
                ));
            }
        }
    }

    // 节点 + 斜向提交摘要 + 一行元信息。
    let label_font = FontId::proportional(12.0);
    let meta_font = FontId::proportional(10.0);
    for (i, commit) in graph.commits.iter().enumerate() {
        let lane = layout.lanes[i];
        let color = lane_color(&graph, &layout, lane);
        let c = Pos2::new(x_of(i), y_of(lane));
        if commit.kind() == CommitKind::Merge {
            p.circle_filled(c, 7.0, theme.code_bg);
            p.circle_stroke(c, 7.0, Stroke::new(3.0, color));
        } else {
            p.circle_filled(c, 7.0, color);
            p.circle_stroke(c, 7.0, Stroke::new(2.0, theme.code_bg));
        }
        if !commit.message.is_empty() {
            let galley = p.ctx().fonts_mut(|fonts| {
                fonts.layout_job(egui::text::LayoutJob::simple_singleline(
                    commit.message.clone(),
                    label_font.clone(),
                    theme.text,
                ))
            });
            p.add(egui::epaint::TextShape {
                pos: Pos2::new(c.x - 30.0, c.y + 22.0),
                galley,
                underline: Stroke::NONE,
                fallback_color: theme.text,
                override_text_color: None,
                opacity_factor: 1.0,
                angle: -std::f32::consts::FRAC_PI_4,
            });
        }
        let meta = [
            commit.id.as_str(),
            commit.author.as_str(),
            commit.time.as_str(),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        if !meta.is_empty() {
            p.text(
                Pos2::new(c.x - 34.0, c.y + 36.0),
                Align2::LEFT_TOP,
                meta,
                meta_font.clone(),
                theme.dim,
            );
        }
    }

    // 左侧分支徽章：同一泳道有多个引用时合并显示。
    for lane in 0..layout.lane_count {
        let names: Vec<&str> = graph
            .refs
            .iter()
            .filter(|r| layout.lanes.get(r.commit) == Some(&lane))
            .map(|r| r.name.as_str())
            .collect();
        let label = if names.is_empty() {
            format!("lane {lane}")
        } else {
            names.join("/")
        };
        let galley = p.ctx().fonts_mut(|fonts| {
            fonts.layout_job(egui::text::LayoutJob::simple_singleline(
                label.clone(),
                FontId::proportional(13.0),
                Color32::WHITE,
            ))
        });
        let badge = Rect::from_min_size(
            Pos2::new(
                rect.min.x + 6.0,
                y_of(lane) - (galley.rect.height() + 10.0) / 2.0,
            ),
            Vec2::new(galley.rect.width() + 16.0, galley.rect.height() + 10.0),
        );
        p.rect_filled(
            badge,
            egui::CornerRadius::same(5),
            lane_color(&graph, &layout, lane),
        );
        p.text(
            badge.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
            Color32::WHITE,
        );
    }

    resp
}
