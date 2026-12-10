//! 截图式的提交历史表：左侧坐标/泳道图，右侧 Description / Date / Author / Commit 列。
//! 纯 Painter 绘制，并给每一行返回命中区域，供上层做点击详情。

use super::layout::{assign_lanes, lane_segments};
use super::model::CommitKind;
use super::paint::lane_color;
use super::source::parse;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use markd_core_theme::theme::Theme;

/// 车道标签过长时截断加省略号，避免一条长分支名占满整张表。
/// 完整名字仍可从左侧事件大纲读到。
pub fn short_lane_name(name: &str) -> String {
    if name.chars().count() <= 12 {
        return name.to_string();
    }
    let mut s: String = name.chars().take(11).collect();
    s.push('…');
    s
}

/// 根据各车道标签的渲染宽度算出间距：至少 36pt 保证节点不挤，
/// 最多 150pt 避免一条长名字撑爆画布。相邻标签留 20pt 空隙。
pub fn lane_gap_for_widths(widths: &[f32]) -> f32 {
    let max_w = widths.iter().copied().fold(0.0f32, f32::max);
    (max_w + 20.0).clamp(36.0, 150.0)
}

#[derive(Clone, Debug)]
pub struct CommitTableResponse {
    pub response: egui::Response,
    /// 被点击的提交在 `GitGraph::commits` 里的下标。
    pub clicked: Option<usize>,
    /// 当前悬停的提交下标。
    pub hovered: Option<usize>,
    /// 点击节点在屏幕上的位置，用来挂轻量信息卡。
    pub clicked_pos: Option<Pos2>,
}

/// 某条车道上要显示的本地 / 远程分支名。
/// 同步时远程 ref 不占独立车道，会并列显示在本地那条线上。
fn lane_branch_names(
    graph: &crate::model::GitGraph,
    layout: &crate::layout::Layout,
    lane: usize,
) -> (Option<String>, Option<String>) {
    let mut local = None;
    let mut local_commit: Option<usize> = None;
    let mut remote = None;
    for r in &graph.refs {
        let on_lane = if r.is_remote {
            // 远程有偏差时用 virtual_branches 借用的右侧车道；同步时跟本地同车道。
            layout
                .virtual_branches
                .iter()
                .find(|(n, _, _)| n == &r.name)
                .map(|(_, l, _)| *l == lane)
                .unwrap_or(layout.lanes.get(r.commit) == Some(&lane))
        } else {
            layout.lanes.get(r.commit) == Some(&lane)
        };
        if !on_lane {
            continue;
        }
        if r.is_remote {
            remote = Some(r.name.clone());
        } else if !r.name.eq_ignore_ascii_case("head") {
            // 一条 lane 上可能有多个历史分支的 ref（都在主干链上），
            // 只显示 tip 最新的那个作为该车道代表，避免标签张冠李戴。
            if local_commit.is_none_or(|c| r.commit >= c) {
                local = Some(r.name.clone());
                local_commit = Some(r.commit);
            }
        }
    }
    (local, remote)
}

fn dashed_line(p: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke, dash: f32, gap: f32) {
    let len = (b - a).length();
    if len <= 0.0 {
        return;
    }
    let dir = (b - a) / len;
    let mut t = 0.0;
    while t < len {
        let end = (t + dash).min(len);
        p.line_segment([a + dir * t, a + dir * end], stroke);
        t = end + gap;
    }
}

fn bezier(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2) -> Vec<Pos2> {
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

/// 画一张提交历史表；`selected` 是外部记住的选中提交下标。
pub fn draw_commit_table(
    ui: &mut egui::Ui,
    code: &str,
    theme: &Theme,
    selected: Option<usize>,
) -> CommitTableResponse {
    let graph = parse(code);
    let layout = assign_lanes(&graph);
    // 文档里的图表宽度可能只有几百像素，不能强制 760 引发横向溢出。
    let w = ui.available_width().max(320.0).min(1500.0);
    let header_h = 28.0;
    let row_h = 28.0;
    let h = if graph.commits.is_empty() {
        96.0
    } else {
        header_h + graph.commits.len() as f32 * row_h + 12.0
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter();
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return CommitTableResponse {
            response,
            clicked: None,
            hovered: None,
            clicked_pos: None,
        };
    }
    if graph.commits.is_empty() {
        for (i, line) in code.lines().enumerate() {
            p.text(
                rect.min + Vec2::new(8.0, 10.0 + i as f32 * 16.0),
                Align2::LEFT_TOP,
                line,
                FontId::proportional(12.0),
                theme.dim,
            );
        }
        return CommitTableResponse {
            response,
            clicked: None,
            hovered: None,
            clicked_pos: None,
        };
    }

    // 每条车道顶端的分支名。仓库导入后名字可能很长（feature/hotfix、feature/pay），
    // 必须按实际文字宽度决定车道间距，否则表头标签会互相重叠成一团。
    let lane_font = FontId::proportional(9.0);
    // 每条车道可能同时挂本地 + 远程两个标签（同步时并列），取其中最长者算宽度。
    let label_widths: Vec<f32> = (0..layout.lane_count)
        .map(|lane| {
            let (local, remote) = lane_branch_names(&graph, &layout, lane);
            [local, remote]
                .into_iter()
                .flatten()
                .map(|n| {
                    let short = short_lane_name(&n);
                    p.ctx()
                        .fonts_mut(|fonts| {
                            fonts.layout_no_wrap(short, lane_font.clone(), Color32::WHITE)
                        })
                        .size()
                        .x
                })
                .fold(0.0f32, f32::max)
        })
        .collect();
    let lane_gap = lane_gap_for_widths(&label_widths);

    // 一条车道一条竖线：主干固定在最左，支线依次向右展开。
    // 上限随可用宽度收缩，保证 Description 列至少还有 120pt。
    let graph_budget = (w - 104.0 - 92.0 - 76.0 - 120.0).max(130.0);
    let graph_w = (48.0 + layout.lane_count as f32 * lane_gap)
        .min(graph_budget)
        .max(130.0);
    // 实际间距可能因 graph_budget 被压缩，按最终 graph_w 重算，保证节点落在表内。
    let lane_gap = ((graph_w - 48.0) / layout.lane_count.max(1) as f32).clamp(30.0, lane_gap);
    let date_w = 104.0;
    let author_w = 92.0;
    let commit_w = 76.0;
    let desc_w = (w - graph_w - date_w - author_w - commit_w).max(120.0);
    let x_graph = rect.left();
    let x_desc = x_graph + graph_w;
    let x_date = x_desc + desc_w;
    let x_author = x_date + date_w;
    let x_commit = x_author + author_w;
    let header_bottom = rect.top() + header_h;

    // 表头。
    p.rect_filled(
        Rect::from_min_max(rect.min, Pos2::new(rect.right(), header_bottom)),
        0.0,
        theme.panel,
    );
    for (label, x, width) in [
        ("", x_graph, graph_w),
        ("Description", x_desc, desc_w),
        ("Date", x_date, date_w),
        ("Author", x_author, author_w),
        ("Commit", x_commit, commit_w),
    ] {
        p.text(
            Pos2::new(x + 10.0, rect.top() + header_h * 0.5),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.0),
            theme.dim,
        );
        if x > x_graph {
            p.line_segment(
                [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                Stroke::new(1.0, theme.border.gamma_multiply(0.6)),
            );
        }
        let _ = width;
    }
    // 每条线顶端标分支名：黄底胶囊。同步时本地 + 远程并列（上下两行），
    // 远程保留完整 origin/ 前缀；长名截断显示。
    let yellow_bg = Color32::from_rgb(0xF5, 0xD0, 0x4A);
    for lane in 0..layout.lane_count {
        let (local, remote) = lane_branch_names(&graph, &layout, lane);
        let entries: Vec<(String, Color32)> = [
            local.map(|n| (short_lane_name(&n), lane_color(&graph, &layout, lane))),
            remote.map(|n| (short_lane_name(&n), crate::model::remote_color())),
        ]
        .into_iter()
        .flatten()
        .collect();
        if entries.is_empty() {
            continue;
        }
        let cx = x_graph + 26.0 + lane as f32 * lane_gap;
        let row_h_label = (header_h - 4.0) / entries.len() as f32;
        for (i, (name, fg)) in entries.iter().enumerate() {
            let galley = p
                .ctx()
                .fonts_mut(|fonts| fonts.layout_no_wrap(name.clone(), lane_font.clone(), *fg));
            let badge = Rect::from_center_size(
                Pos2::new(cx, rect.top() + 2.0 + row_h_label * (i as f32 + 0.5)),
                egui::vec2(galley.size().x + 6.0, row_h_label.min(13.0)),
            );
            p.rect_filled(badge, egui::CornerRadius::same(3), yellow_bg);
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                name.clone(),
                lane_font.clone(),
                *fg,
            );
        }
    }

    // 左侧竖轴 + 每行刻度。
    let axis_x = x_graph + 10.0;
    p.line_segment(
        [
            Pos2::new(axis_x, header_bottom + 4.0),
            Pos2::new(axis_x, rect.bottom() - 6.0),
        ],
        Stroke::new(2.0, theme.accent),
    );
    // 时间向上：竖轴顶端画箭头，和手绘里的 ↑ 一致。
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(axis_x, header_bottom - 2.0),
            Pos2::new(axis_x - 4.5, header_bottom + 6.0),
            Pos2::new(axis_x + 4.5, header_bottom + 6.0),
        ],
        theme.accent,
        egui::Stroke::NONE,
    ));

    let n = graph.commits.len();
    let current_tip = graph.ref_commit(&graph.current_branch);
    let row_y = |row: usize| header_bottom + row as f32 * row_h + row_h * 0.5;
    let node_x = |lane: usize| x_graph + 26.0 + lane as f32 * lane_gap;
    let row_of = |commit: usize| n.saturating_sub(1).saturating_sub(commit);

    // main 从根到最新一条实线通到底；其它车道在创建点以上是实线、
    // 创建点以下（分支还不存在的时间段）画点状虚线，让单个提交的分支也有竖线。
    for seg in lane_segments(&graph, &layout) {
        let color = lane_color(&graph, &layout, seg.lane);
        let x = node_x(seg.lane);
        let fork_y = row_y(row_of(seg.start)); // 分叉点 / 该支线最早提交
        if seg.lane == 0 {
            let newest_y = row_y(row_of(seg.end));
            p.line_segment(
                [Pos2::new(x, newest_y), Pos2::new(x, fork_y)],
                Stroke::new(3.0, color),
            );
        } else {
            p.line_segment(
                [Pos2::new(x, header_bottom + 2.0), Pos2::new(x, fork_y)],
                Stroke::new(2.5, color),
            );
            dashed_line(
                p,
                Pos2::new(x, fork_y),
                Pos2::new(x, rect.bottom() - 6.0),
                Stroke::new(1.5, color.gamma_multiply(0.55)),
                4.0,
                4.0,
            );
        }
    }

    // 刚创建、还没有自己提交的分支：从它分叉出来的提交向右引一条线。
    // 远程跟踪分支用虚线 + 低饱和紫（黑白下也能靠线型区分），本地用实线。
    for (v_name, v_lane, fork) in &layout.virtual_branches {
        let is_remote = crate::model::is_remote_name(v_name);
        let color = if is_remote {
            crate::model::remote_color()
        } else {
            lane_color(&graph, &layout, *v_lane)
        };
        let x = node_x(*v_lane);
        let y = row_y(row_of(*fork));
        // 远程偏差标注 ↑N ↓M：让用户一眼看出本地领先/落后多少。
        if is_remote {
            if let Some(r) = graph.refs.iter().find(|r| r.is_remote && r.name == *v_name)
                && (r.ahead > 0 || r.behind > 0)
            {
                let mut marks = String::new();
                if r.ahead > 0 {
                    marks.push_str(&format!("↑{}", r.ahead));
                }
                if r.behind > 0 {
                    marks.push_str(&format!("↓{}", r.behind));
                }
                let mid_y = (header_bottom + 2.0 + y) * 0.5;
                p.text(
                    Pos2::new(x + 8.0, mid_y),
                    Align2::LEFT_CENTER,
                    marks,
                    FontId::proportional(10.0),
                    color,
                );
            }
        }
        if is_remote {
            dashed_line(
                p,
                Pos2::new(x, header_bottom + 2.0),
                Pos2::new(x, y),
                Stroke::new(2.0, color),
                5.0,
                3.0,
            );
        } else {
            p.line_segment(
                [
                    Pos2::new(x, header_bottom + 2.0),
                    Pos2::new(x, rect.bottom() - 6.0),
                ],
                Stroke::new(2.5, color),
            );
        }
        let from_x = node_x(layout.lanes[*fork]);
        let curve = bezier(
            Pos2::new(from_x, y),
            Pos2::new(from_x + 14.0, y - 4.0),
            Pos2::new(x - 14.0, y + 4.0),
            Pos2::new(x, y),
        );
        if is_remote {
            // 虚线曲线：对采样点逐段画短划，保证黑白下与本地实线可区分。
            for pair in curve.windows(2) {
                dashed_line(p, pair[0], pair[1], Stroke::new(2.0, color), 4.0, 2.0);
            }
            // 远程 tip：空心描边圆（本地是实心）。
            p.circle_stroke(Pos2::new(x, y), 4.0, Stroke::new(2.0, color));
        } else {
            p.add(egui::Shape::line(curve, Stroke::new(2.5, color)));
            p.circle_filled(Pos2::new(x, y), 4.0, theme.code_bg);
            p.circle_stroke(Pos2::new(x, y), 4.0, Stroke::new(2.0, color));
        }
    }

    // 只画跨车道的 fork / merge 曲线；同车道的线已由上面的连续实线覆盖。
    for (i, commit) in graph.commits.iter().enumerate() {
        let child_lane = layout.lanes[i];
        for &parent in &commit.parents {
            let parent_lane = layout.lanes[parent];
            let color = lane_color(&graph, &layout, parent_lane);
            let a = Pos2::new(node_x(parent_lane), row_y(row_of(parent)));
            let b = Pos2::new(node_x(child_lane), row_y(row_of(i)));
            if parent_lane != child_lane {
                // 分叉（父在左、子在右）向右鼓出；合并（父在右、子在左）
                // 向左收回主干。控制点方向相反，曲线才不会在两条车道间打结。
                let outward = if parent_lane < child_lane { 1.0 } else { -1.0 };
                let bow = 14.0 + (parent_lane.abs_diff(child_lane) as f32) * 5.0;
                p.add(egui::Shape::line(
                    bezier(
                        a,
                        Pos2::new(a.x + bow * outward, a.y - bow * 0.3),
                        Pos2::new(b.x - bow * outward, b.y + bow * 0.3),
                        b,
                    ),
                    Stroke::new(2.5, color),
                ));
            }
        }
    }

    let mut clicked = None;
    let mut hovered = None;
    let mut clicked_pos = None;
    for row in 0..n {
        let i = n - 1 - row; // 最新（children 在后）显示在最上面。
        let commit = &graph.commits[i];
        let y = row_y(row);
        let row_rect = Rect::from_min_max(
            Pos2::new(rect.left(), header_bottom + row as f32 * row_h),
            Pos2::new(rect.right(), header_bottom + (row + 1) as f32 * row_h),
        );
        let resp = ui.interact(
            row_rect,
            // 用 auto_id 而非 scope_id：同一帧多次调用本函数（文档多个块 / 弹窗预览）
            // 时 scope_id 相同会让相同 commit.id 的 interact 撞车，报 "Second use of
            // widget ID" 并把整张表刷成红色乱码。auto_id 随已添加控件递增，天然隔离。
            ui.auto_id_with(("git_table_commit", commit.id.clone())),
            Sense::click(),
        );
        if resp.clicked() {
            clicked = Some(i);
            clicked_pos = Some(Pos2::new(node_x(layout.lanes[i]), y));
        }
        if resp.hovered() {
            hovered = Some(i);
        }
        let is_selected = selected == Some(i);
        if is_selected {
            p.rect_filled(row_rect, 0.0, theme.accent.gamma_multiply(0.14));
            p.rect_filled(
                Rect::from_min_max(
                    row_rect.min,
                    Pos2::new(row_rect.min.x + 3.0, row_rect.max.y),
                ),
                0.0,
                theme.accent,
            );
        } else if resp.hovered() {
            p.rect_filled(row_rect, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }

        // 竖轴刻度 + 提交节点。
        p.line_segment(
            [Pos2::new(axis_x - 3.0, y), Pos2::new(axis_x + 3.0, y)],
            Stroke::new(1.0, theme.dim),
        );
        let lane = layout.lanes[i];
        let color = lane_color(&graph, &layout, lane);
        let c = Pos2::new(node_x(lane), y);
        if commit.kind() == CommitKind::Merge {
            p.circle_filled(c, 5.0, theme.code_bg);
            p.circle_stroke(c, 5.0, Stroke::new(2.5, color));
        } else {
            p.circle_filled(c, 5.0, color);
            p.circle_stroke(c, 5.0, Stroke::new(1.5, theme.code_bg));
        }
        // 远程 tip 且有偏差：在节点右侧画紫色空心小圆，表示远程停在这里。
        let remote_here = graph
            .refs
            .iter()
            .any(|r| r.is_remote && r.commit == i && (r.ahead > 0 || r.behind > 0));
        if remote_here {
            let rc = Pos2::new(c.x + 9.0, c.y);
            p.circle_stroke(rc, 3.5, Stroke::new(1.5, crate::model::remote_color()));
        }
        if current_tip == Some(i) {
            p.circle_stroke(c, 9.0, Stroke::new(2.0, theme.accent));
            // 带上分支名：main 与新分支指向同一提交时，光写「最新」分不清标记属于谁，
            // 用户切分支后会误以为标记还停在 main。
            p.text(
                Pos2::new(c.x + 9.0, y - 10.0),
                Align2::LEFT_CENTER,
                format!("最新 {}", graph.current_branch),
                FontId::proportional(9.0),
                theme.accent,
            );
        }
        // 小圆点默认只挂提交 ID，详细信息留给点击后的轻提示。
        p.text(
            Pos2::new(c.x + 9.0, y),
            Align2::LEFT_CENTER,
            &commit.id,
            FontId::monospace(9.0),
            theme.dim,
        );

        // Description 列：先画引用胶囊，再画提交说明。
        let mut cursor = x_desc + 10.0;
        let font = FontId::proportional(12.5);
        for (_, version) in graph.tags.iter().filter(|(id, _)| id == &commit.id) {
            let label = format!("标 {}", version);
            let galley = p.ctx().fonts_mut(|fonts| {
                fonts.layout_no_wrap(label.clone(), font.clone(), Color32::WHITE)
            });
            let badge = Rect::from_min_size(
                Pos2::new(cursor, y - (galley.size().y + 8.0) * 0.5),
                Vec2::new(galley.size().x + 12.0, galley.size().y + 8.0),
            );
            p.rect_filled(
                badge,
                egui::CornerRadius::same(3),
                Color32::from_rgb(37, 99, 235),
            );
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                &label,
                font.clone(),
                Color32::WHITE,
            );
            cursor = badge.right() + 6.0;
        }
        for r in graph.refs.iter().filter(|r| r.commit == i) {
            let is_current = r.name.eq_ignore_ascii_case(&graph.current_branch);
            let label = if is_current {
                format!("最新 {}", r.name)
            } else {
                r.name.clone()
            };
            let galley = p.ctx().fonts_mut(|fonts| {
                fonts.layout_no_wrap(label.clone(), font.clone(), Color32::WHITE)
            });
            let badge = Rect::from_min_size(
                Pos2::new(cursor, y - (galley.size().y + 8.0) * 0.5),
                Vec2::new(galley.size().x + 12.0, galley.size().y + 8.0),
            );
            p.rect_filled(
                badge,
                egui::CornerRadius::same(3),
                if is_current {
                    theme.accent
                } else {
                    Color32::from_rgb(37, 99, 235)
                },
            );
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                &label,
                font.clone(),
                Color32::WHITE,
            );
            cursor = badge.right() + 6.0;
        }
        p.text(
            Pos2::new(cursor, y),
            Align2::LEFT_CENTER,
            &commit.message,
            font,
            if is_selected {
                theme.accent
            } else {
                theme.text
            },
        );
        p.text(
            Pos2::new(x_date + 10.0, y),
            Align2::LEFT_CENTER,
            &commit.time,
            FontId::proportional(11.5),
            theme.dim,
        );
        p.text(
            Pos2::new(x_author + 10.0, y),
            Align2::LEFT_CENTER,
            &commit.author,
            FontId::proportional(11.5),
            theme.dim,
        );
        p.text(
            Pos2::new(x_commit + 10.0, y),
            Align2::LEFT_CENTER,
            &commit.id,
            FontId::monospace(11.5),
            theme.text,
        );
    }

    // 列分隔线画最后，避免被行高亮盖住。
    for x in [x_desc, x_date, x_author, x_commit] {
        p.line_segment(
            [Pos2::new(x, header_bottom), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0, theme.border.gamma_multiply(0.6)),
        );
    }
    let _ = layout;
    CommitTableResponse {
        response,
        clicked,
        hovered,
        clicked_pos,
    }
}

#[cfg(test)]
mod remote_visual_tests {
    use super::*;
    use crate::model::{BranchRef, Commit, GitGraph};

    fn c(id: &str, parents: &[usize]) -> Commit {
        Commit {
            id: id.to_string(),
            message: id.to_string(),
            author: String::new(),
            time: String::new(),
            parents: parents.to_vec(),
        }
    }

    /// 同步时本地与远程共线，标签函数应同时返回两个名字（并列显示）。
    #[test]
    fn synced_lane_shows_both_local_and_remote_names() {
        let mut g = GitGraph::default();
        g.commits = vec![c("c0", &[]), c("c1", &[0])];
        g.refs = vec![
            BranchRef::local("main", 1),
            BranchRef::remote("origin/main", 1),
        ];
        let layout = crate::layout::assign_lanes(&g);
        let (local, remote) = lane_branch_names(&g, &layout, 0);
        assert_eq!(local.as_deref(), Some("main"));
        assert_eq!(remote.as_deref(), Some("origin/main"));
    }

    #[test]
    fn remote_color_is_distinct_from_local_palette() {
        let rc = crate::model::remote_color();
        for c in crate::model::PALETTE {
            assert_ne!(rc, crate::model::rgb(c), "远程色不能和本地调色板撞色");
        }
    }
}
