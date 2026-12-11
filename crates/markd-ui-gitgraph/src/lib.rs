//! Markd 原生 Git 提交历史图（` ```gitgraph ` 围栏）。
//!
//! 纯 Rust + egui Painter：数据可以来自手工事件，也可以来自 `git2` 读取的本地仓库；
//! 二者统一成提交 DAG，再经贪心泳道分配后绘制，不依赖 Mermaid 的 gitGraph 渲染器。
//!
//! 手工语法：
//! ```text
//! commit 初始提交
//! branch develop
//! checkout develop
//! commit 功能开发
//! checkout main
//! merge develop 合并 develop
//! color develop #30AA4E
//! ```
//! 仓库导入后写成 DAG 指令：
//! ```text
//! @commit abc1234|张三|2026-12-08 19:00|修复登录
//! @parent abc1234 def5678
//! @branch main abc1234
//! ```

mod layout;
mod model;
mod paint;
mod rebase;
mod squash;
mod remote;
mod repo;
mod source;
mod table;

pub use layout::*;
pub use model::*;
pub use paint::*;
pub use rebase::*;
pub use squash::*;
pub use remote::*;
// 对外保留原名，render/app 侧不用跟着改调用点。
pub use paint::draw_graph as draw_gitgraph;
pub use repo::*;
pub use source::*;
pub use table::*;
// render 层同时重导出了 AST 的 parse，这里给 Git 图专属别名避免歧义。
pub use source::parse as parse_gitgraph;
pub use source::to_source as gitgraph_to_source;
pub use table::draw_commit_table as draw_gitgraph_table;

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Color32;
    use std::path::Path;

    #[test]
    fn manual_events_become_dag_with_merge_parents() {
        let g = parse(
            "commit 初始\nbranch develop\ncheckout develop\ncommit 功能\ncheckout main\nmerge develop 合并",
        );
        assert_eq!(g.commits.len(), 3);
        assert_eq!(g.commits[0].parents, Vec::<usize>::new());
        assert_eq!(g.commits[1].parents, vec![0]);
        assert_eq!(g.commits[2].parents, vec![0, 1]);
        assert_eq!(g.commits[2].kind(), CommitKind::Merge);
        assert_eq!(g.refs.len(), 2);
    }

    #[test]
    fn normalize_order_puts_parents_before_children() {
        let g = parse("@commit c1|a|t|child\n@commit c0|a|t|root\n@parent c1 c0");
        let ordered = normalize_order(&g);
        assert_eq!(ordered.commits[0].id, "c0");
        assert_eq!(ordered.commits[1].id, "c1");
        assert_eq!(ordered.commits[1].parents, vec![0]);
    }

    #[test]
    fn commit_table_renders_without_interaction() {
        use markd_core_theme::theme::ThemeKind;
        let theme = markd_core_theme::theme::Theme::get(ThemeKind::Light);
        let code = "@commit c0|a|t|A\n@commit c1|b|t|B\n@parent c1 c0\n@branch main c1";
        egui::__run_test_ui(|ui| {
            let resp = draw_gitgraph_table(ui, code, &theme, Some(1));
            assert!(resp.clicked.is_none());
        });
    }

    #[test]
    fn normalize_order_uses_time_within_topological_constraints() {
        let g = parse(
            "@commit c0|a|2026-01-01|A\n@commit c1|a|2026-01-05|C\n@commit c2|a|2026-01-03|B\n@parent c1 c0\n@parent c2 c0",
        );
        let ordered = normalize_order(&g);
        let ids: Vec<&str> = ordered.commits.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["c0", "c2", "c1"]);
    }

    #[test]
    fn old_branch_later_commit_keeps_its_original_lane() {
        let g = parse(
            "@commit c0|a|2026-01-01|root\n@commit c1|a|2026-01-02|main\n@commit c2|a|2026-01-03|a-first\n@commit c3|a|2026-01-04|b-first\n@commit c4|a|2026-02-01|a-later\n@parent c1 c0\n@parent c2 c1\n@parent c3 c1\n@parent c4 c2\n@branch main c1\n@branch a c4\n@branch b c3",
        );
        let layout = assign_lanes(&g);
        assert_eq!(
            layout.lanes,
            vec![0, 0, 1, 2, 1],
            "旧分支后续提交仍应在它创建时的车道"
        );
        assert_eq!(layout.lane_count, 3);
    }

    #[test]
    fn new_branch_gets_its_own_lane_instead_of_covering_main() {
        let g = parse(
            "@commit c0|a|t|A\n@commit c1|a|t|B\n@commit c2|a|t|C\n@parent c1 c0\n@parent c2 c1\n@branch main c1\n@branch feature c2",
        );
        let layout = assign_lanes(&g);
        assert_eq!(layout.lanes, vec![0, 0, 1]);
    }

    #[test]
    fn tag_directive_attaches_to_commit_and_roundtrips() {
        let g = parse("@commit aa|a|t|A\n@tag aa 2026.12.7.1");
        assert_eq!(g.tags, vec![("aa".to_string(), "2026.12.7.1".to_string())]);
        let back = parse(&to_source(&g));
        assert_eq!(back.tags, g.tags);
    }

    #[test]
    fn imported_repo_events_can_commit_and_merge_on_branches() {
        let g = parse(
            "@commit aa|lisi|t|A\n@commit bb|zhangsan|t|B\n@parent bb aa\n@branch main bb\n@branch dev aa\ncheckout dev\ncommit 新功能\ncheckout main\nmerge dev 合并 develop",
        );
        let dev_tip = g.ref_commit("dev").expect("dev ref 应存在");
        let main_tip = g.ref_commit("main").expect("main ref 应存在");
        assert_eq!(
            g.commits[dev_tip].parents,
            vec![0],
            "dev 提交应接在 dev 的 tip 上"
        );
        assert_eq!(
            g.commits[main_tip].parents,
            vec![1, dev_tip],
            "合并提交应同时指向 main tip 和 dev tip"
        );
        assert_eq!(g.current_branch, "main");
    }

    #[test]
    fn branch_without_commit_gets_virtual_lane() {
        let g = parse("@commit c0|a|t|A\n@branch main c0\n@branch feature c0");
        let layout = assign_lanes(&g);
        assert_eq!(layout.lane_count, 2);
        assert_eq!(layout.lanes, vec![0]);
        assert_eq!(layout.virtual_branches, vec![("feature".to_string(), 1, 0)]);
    }

    #[test]
    fn current_branch_survives_source_roundtrip() {
        let g = parse("commit A\nbranch dev\ncheckout dev");
        assert_eq!(g.current_branch, "dev");
        let src = to_source(&g);
        assert!(src.trim_end().ends_with("checkout dev"));
        let back = parse(&src);
        assert_eq!(back.current_branch, "dev");
        assert_eq!(back.ref_commit("dev"), Some(back.commits.len() - 1));
    }

    #[test]
    fn lane_segments_keep_main_continuous() {
        let g = parse(
            "@commit c0|a|t|root\n@commit c1|a|t|main\n@commit c2|a|t|feature\n@commit c3|a|t|merge\n@parent c1 c0\n@parent c2 c0\n@parent c3 c1\n@parent c3 c2",
        );
        let layout = assign_lanes(&g);
        let segs = lane_segments(&g, &layout);
        assert!(
            segs.iter()
                .any(|s| s.lane == 0 && s.start == 0 && s.end == 3),
            "主干应是一条从根到合并点的连续实线"
        );
        assert!(
            segs.iter()
                .any(|s| s.lane == 1 && s.start == 2 && s.end == 2),
            "侧支应单独占一条线"
        );
    }

    #[test]
    fn lane_allocator_reuses_freed_side_lane() {
        let g = parse(
            "@commit c0|a|t|root\n@commit c1|a|t|main\n@commit c2|a|t|feature\n@commit c3|a|t|merge\n@parent c1 c0\n@parent c2 c0\n@parent c3 c1\n@parent c3 c2",
        );
        let layout = assign_lanes(&g);
        assert_eq!(layout.lanes, vec![0, 0, 1, 0]);
        assert_eq!(layout.lane_count, 2);
    }

    #[test]
    fn dag_source_roundtrip_keeps_parents_and_refs() {
        let g = parse(
            "@commit aa|a|t|A\n@commit bb|b|t|B\n@parent bb aa\n@branch main bb\ncolor main #30AA4E",
        );
        let src = to_source(&g);
        let again = parse(&src);
        assert_eq!(again.commits.len(), 2);
        assert_eq!(again.commits[1].parents, vec![0]);
        assert_eq!(again.ref_commit("main"), Some(1));
        assert_eq!(
            color_of(&again, "main"),
            Color32::from_rgb(0x30, 0xAA, 0x4E)
        );
    }

    #[test]
    fn filters_commits_by_time_window() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        // 1970 之前 / 9999 之后都不可能有提交，闭区间必须返回空图。
        let before = load_repo_filtered(dir, 50, None, Some(0)).expect("仓库可读");
        assert!(before.commits.is_empty());
        let after = load_repo_filtered(dir, 50, Some(253402300799), None).expect("仓库可读");
        assert!(after.commits.is_empty());
    }

    #[test]
    fn deleted_branch_keeps_its_creation_lane() {
        let g = parse(
            "@commit c0|a|2026-01-01|root\n@commit c1|a|2026-01-02|main\n@commit c2|a|2026-01-03|old-first\n@commit c3|a|2026-01-05|new-first\n@commit c4|a|2026-01-06|merge-old\n@commit c5|a|2026-01-07|main-after\n@parent c1 c0\n@parent c2 c1\n@parent c4 c1\n@parent c4 c2\n@parent c5 c4\n@parent c3 c1\n@branch main c5\n@branch new c3",
        );
        let layout = assign_lanes(&g);
        assert_eq!(
            layout.lanes,
            vec![0, 0, 1, 2, 0, 0],
            "已删除引用的旧分支应仍按创建时间占 lane 1，而不是被新分支挤到 lane 2"
        );
    }

    #[test]
    fn manual_branches_get_separate_lanes_and_merge_returns_to_main() {
        let code = "commit 新提交\ncommit 新提交\ncommit 新提交\ncommit 新提交\ncommit 新提交\ncommit 新提交\nbranch a\ncommit 新提交\nbranch feature\ncommit 初始提交\nbranch develop\ncommit 功能开发\ncheckout main\nmerge develop 合并 develop";
        let g = parse(code);
        let layout = assign_lanes(&g);
        assert_eq!(
            layout.lanes,
            vec![0, 0, 0, 0, 0, 0, 1, 2, 3, 0],
            "每个手工分支应各占一条线，合并提交回到主干"
        );
        assert_eq!(layout.lane_count, 4);
    }

    #[test]
    fn loads_current_repository_history() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let g = load_repo(dir, 5).expect("当前 workspace 本身应是 Git 仓库");
        assert!(!g.commits.is_empty());
        assert!(!g.refs.is_empty());
        assert!(
            g.commits.iter().all(|c| c.id.len() == 7),
            "应显示 7 位短哈希"
        );
    }

    /// 建分支后紧接着的提交必须落在新分支自己的车道上，这样「最新」标记
    /// 切到该分支时才会画在分支线上，而不是停在 main 那条蓝色竖线上。
    #[test]
    fn new_branch_commits_get_their_own_lane_for_latest_marker() {
        let mut code = String::new();
        for _ in 0..6 {
            code.push_str("commit 新提交\n");
        }
        code.push_str("branch feature\n");
        for _ in 0..6 {
            code.push_str("commit 新提交\n");
        }
        code.push_str("checkout feature");
        let g = parse(&code);
        let layout = assign_lanes(&g);
        assert_eq!(g.current_branch, "feature");
        let tip = g.ref_commit("feature").expect("feature 应有引用");
        assert_eq!(
            layout.lanes[tip], 1,
            "feature 的 tip 应在独立车道，不能在 main 车道"
        );
        assert!(
            layout.lanes[..6].iter().all(|&l| l == 0),
            "建分支前的提交在 main"
        );
    }

    /// 导入仓库的长分支名（feature/hotfix 等）必须错开，不能挤成一团。
    #[test]
    fn long_branch_labels_get_wide_lane_gap() {
        // 截断：超长名字加省略号，短名保持原样。
        assert_eq!(short_lane_name("main"), "main");
        assert_eq!(short_lane_name("feature/pay"), "feature/pay");
        let long = short_lane_name("feature/hotfix/config/2026");
        assert!(long.ends_with('…'), "超长名字应以省略号结尾：{long}");
        assert!(long.chars().count() <= 12);

        // 间距：短名用最小 36pt，长名随最宽标签增大，且有上限。
        assert_eq!(lane_gap_for_widths(&[8.0, 10.0]), 36.0); // 下限
        let wide = lane_gap_for_widths(&[20.0, 72.0, 55.0]);
        assert!(wide >= 92.0, "最宽标签 72pt 时间距应 >= 92pt，实际 {wide}");
        assert!(lane_gap_for_widths(&[500.0]) <= 150.0, "间距必须有上限");
    }

    /// 同一帧画多张表（文档多个 gitgraph 块 / 弹窗预览）时 widget id 不能撞车，
    /// 否则 egui 会把整张表刷成 "Second use of widget ID" 红色乱码。
    #[test]
    fn multiple_tables_same_frame_have_no_id_clash() {
        use markd_core_theme::theme::{Theme, ThemeKind};
        let theme = Theme::get(ThemeKind::Light);
        let code = "commit c0\ncommit c1\nbranch dev\ncommit c2";
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 800.0),
            )),
            ..Default::default()
        };
        for times in [1, 2, 3] {
            let mut out = ctx.run_ui(input.clone(), |root| {
                let mut ui = egui::Ui::new(
                    root.ctx().clone(),
                    egui::Id::unique("multi_table_root"),
                    egui::UiBuilder::new(),
                );
                for _ in 0..times {
                    draw_gitgraph_table(&mut ui, code, &theme, None);
                }
            });
            out.textures_delta.clear();
            let clashes: Vec<String> = out
                .shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.text().contains("use of widget ID") => {
                        Some(t.galley.text().to_string())
                    }
                    _ => None,
                })
                .collect();
            assert!(
                clashes.is_empty(),
                "同帧画 {times} 张表不应有 widget id 冲突：{clashes:?}"
            );
        }
    }
}
