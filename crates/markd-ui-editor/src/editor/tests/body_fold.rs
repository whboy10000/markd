//! 「折叠正文」核心状态机与 `BlockLayout` 折叠覆盖层回归。

use super::*;
use crate::editor::body_fold::{BodyFold, heading_level, is_heading, section_of};

fn doc_blocks() -> Vec<Block> {
    crate::ast::parse(
        "# 第一章 总则\n\n第一段正文内容。\n\n## 子节\n\n子节正文内容。\n\n### 细目\n\n细目正文。\n\n# 第二章 附录\n\n附录正文。\n",
    )
}

fn find_block(blocks: &[Block], needle: &str) -> usize {
    blocks
        .iter()
        .position(|b| b.plain().contains(needle))
        .unwrap_or_else(|| panic!("找不到块: {needle}"))
}

#[test]
fn section_collection_stops_at_same_or_higher_level_heading() {
    let blocks = doc_blocks();
    let h1 = find_block(&blocks, "第一章");
    let h2 = find_block(&blocks, "子节");
    let h3 = find_block(&blocks, "细目");
    let h1b = find_block(&blocks, "第二章");

    let (hs, body, end) = section_of(&blocks, h1);
    assert_eq!(hs, vec![h1, h2, h3], "父标题章节应包含各级子标题");
    assert!(body.contains(&find_block(&blocks, "第一段正文")));
    assert!(body.contains(&find_block(&blocks, "子节正文")));
    assert!(body.contains(&find_block(&blocks, "细目正文")));
    assert!(!body.iter().any(|&i| i > h1b), "不能越过下一个同级标题");
    assert_eq!(end, h1b);
    assert!(body.iter().all(|&i| heading_level(&blocks[i]).is_none()));

    let (hs2, body2, end2) = section_of(&blocks, h2);
    assert_eq!(hs2, vec![h2, h3]);
    assert!(body2.contains(&find_block(&blocks, "子节正文")));
    assert!(!body2.contains(&find_block(&blocks, "第一段正文")));
    assert_eq!(end2, h1b);
}

#[test]
fn global_fold_hides_non_heading_height_and_restores_after_expand() {
    let blocks = doc_blocks();
    let n = blocks.len();
    let mut layout = BlockLayout::default();
    layout.sync(n);
    for i in 0..n {
        layout.measure(i, 40.0, 1);
    }
    let natural_total = layout.total_height();

    let mut bf = BodyFold::default();
    bf.toggle_global(&blocks, 10.0);
    assert!(bf.titles_only);
    assert!(bf.pre_layout_sync_active(&blocks, &mut layout, 10.0));
    assert!(bf.is_animating());

    let t_end = 10.6;
    assert!(!bf.pre_layout_sync_active(&blocks, &mut layout, t_end));
    let order: Vec<usize> = (0..n).collect();
    bf.sync_visible_overrides(&order, &blocks, &mut layout, t_end);

    let heading_heights: f32 = blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| is_heading(b))
        .map(|(i, _)| layout.height_of(i))
        .sum();
    assert!(
        (layout.total_height() - heading_heights).abs() < 0.5,
        "折叠态总高应只剩标题高度：total={} 期望={}",
        layout.total_height(),
        heading_heights
    );
    for (i, b) in blocks.iter().enumerate() {
        if !is_heading(b) {
            assert_eq!(layout.height_of(i), 0.0, "非标题块折叠高度应为 0");
            assert_eq!(layout.natural_height(i), 40.0, "覆盖层不能污染自然块高");
        }
    }
    let h1b = find_block(&blocks, "第二章");
    let expected_top: f32 = (0..h1b).map(|i| layout.height_of(i)).sum();
    assert!((layout.top(h1b) - expected_top).abs() < 0.01);
    assert_eq!(expected_top, 3.0 * 40.0, "第二章前只有 3 个可见标题块");

    bf.toggle_global(&blocks, 20.0);
    assert!(!bf.titles_only);
    bf.pre_layout_sync_active(&blocks, &mut layout, 20.0);
    assert!(!bf.pre_layout_sync_active(&blocks, &mut layout, 20.6));
    bf.sync_visible_overrides(&order, &blocks, &mut layout, 20.6);
    assert!((layout.total_height() - natural_total).abs() < 0.5);
}

#[test]
fn section_toggle_opens_subtree_and_reverses_smoothly() {
    let blocks = doc_blocks();
    let n = blocks.len();
    let h1 = find_block(&blocks, "第一章");
    let h2 = find_block(&blocks, "子节");
    let p1 = find_block(&blocks, "第一段正文");
    let p2 = find_block(&blocks, "子节正文");
    let p_next = find_block(&blocks, "附录正文");

    let mut bf = BodyFold::default();
    let mut layout = BlockLayout::default();
    layout.sync(n);
    for i in 0..n {
        layout.measure(i, 50.0, 1);
    }
    bf.toggle_global(&blocks, 0.0);
    bf.pre_layout_sync_active(&blocks, &mut layout, 0.6);
    let order: Vec<usize> = (0..n).collect();
    bf.sync_visible_overrides(&order, &blocks, &mut layout, 0.6);

    assert!(bf.toggle_section(h1, &blocks, 1.0));
    // 中途 0.12s 查看动画正在推进（0 < p < 1）。
    bf.pre_layout_sync_active(&blocks, &mut layout, 1.12);
    bf.sync_visible_overrides(&order, &blocks, &mut layout, 1.12);
    let p_mid = bf.progress(p1, 1.12);
    assert!(
        p_mid > 0.0 && p_mid < 1.0,
        "动画途中开度应在 0 与 1 之间：{p_mid}"
    );

    bf.pre_layout_sync_active(&blocks, &mut layout, 1.5);
    bf.sync_visible_overrides(&order, &blocks, &mut layout, 1.5);
    assert!(!bf.pre_layout_sync_active(&blocks, &mut layout, 1.5));
    assert!((bf.progress(p1, 1.5) - 1.0).abs() < 1e-4);
    assert!(
        (bf.progress(p2, 1.5) - 1.0).abs() < 1e-4,
        "子节正文随父标题一起展开"
    );
    assert_eq!(bf.progress(p_next, 1.5), 0.0, "第二章正文不应被第一章带出");
    assert!(
        bf.is_section_open_view(h2),
        "展开章节内的子标题也应呈展开视觉态"
    );

    // 再次点击关闭：进度必须从当前值平滑回落而不是跳回 1 或瞬变 0。
    assert!(bf.toggle_section(h1, &blocks, 2.0));
    assert!(!bf.is_section_open_view(h1));
    let p_at = bf.progress(p1, 2.0);
    assert!((p_at - 1.0).abs() < 1e-3);
    bf.pre_layout_sync_active(&blocks, &mut layout, 2.6);
    bf.sync_visible_overrides(&order, &blocks, &mut layout, 2.6);
    assert_eq!(bf.progress(p1, 2.6), 0.0, "再次点击后该节重新折叠");
    assert!(!bf.is_section_open_view(h2));
}

#[test]
fn layout_fold_override_splice_and_clear_stay_consistent() {
    let mut layout = BlockLayout::default();
    layout.sync(5);
    for i in 0..5 {
        layout.measure(i, 20.0, 1);
    }
    layout.set_fold_override(1, Some(0.0));
    layout.set_fold_override(3, Some(10.0));
    assert_eq!(layout.total_height(), 70.0, "5×20 - 20 - 10 = 70");
    assert_eq!(layout.top(2), 20.0);

    layout.sync(7);
    assert_eq!(layout.fold_override_len_for_test(), layout.len_for_test());
    layout.clear_fold_overrides();
    assert!(layout.total_height() > 0.0);
}

#[test]
fn nested_child_section_can_collapse_while_parent_stays_open() {
    let md =
        "# 第一章 概述\n\n父节正文。\n\n## 1.1 子目标\n\n子节正文。\n\n# 第二章\n\n第二章正文。\n";
    let blocks = crate::ast::parse(md);
    let find_h = |needle: &str| {
        blocks
            .iter()
            .position(|b| is_heading(b) && b.plain().contains(needle))
            .unwrap()
    };
    let find_body = |needle: &str| {
        blocks
            .iter()
            .position(|b| !is_heading(b) && b.plain().contains(needle))
            .unwrap()
    };
    let (h1, h2) = (find_h("第一章"), find_h("1.1"));
    let (p1, p2) = (find_body("父节正文"), find_body("子节正文"));
    let mut bf = BodyFold::default();
    let mut layout = BlockLayout::default();
    bf.toggle_global(&blocks, 0.0);
    bf.pre_layout_sync_active(&blocks, &mut layout, 1.0);

    // 展开第一章：父子正文均展开，两个标题均为 section-open 视觉态。
    assert!(bf.toggle_section(h1, &blocks, 1.1));
    bf.pre_layout_sync_active(&blocks, &mut layout, 2.0);
    assert_eq!(bf.progress(p1, 2.0), 1.0);
    assert_eq!(bf.progress(p2, 2.0), 1.0);
    assert!(bf.is_section_open_view(h1) && bf.is_section_open_view(h2));

    // 父开状态下点击子标题 1.1：只收起 1.1 的正文并去掉 1.1 的 section-open，父节直属正文保持展开。
    assert!(bf.toggle_section(h2, &blocks, 2.1));
    bf.pre_layout_sync_active(&blocks, &mut layout, 3.0);
    assert_eq!(bf.progress(p1, 3.0), 1.0);
    assert_eq!(bf.progress(p2, 3.0), 0.0);
    assert!(bf.is_section_open_view(h1));
    assert!(!bf.is_section_open_view(h2));

    // 再点 1.1 重新展开；最后收起父节第一章时整棵子树正文全部收起。
    assert!(bf.toggle_section(h2, &blocks, 3.1));
    bf.pre_layout_sync_active(&blocks, &mut layout, 4.0);
    assert_eq!(bf.progress(p2, 4.0), 1.0);
    assert!(bf.toggle_section(h1, &blocks, 4.1));
    bf.pre_layout_sync_active(&blocks, &mut layout, 5.0);
    assert_eq!(bf.progress(p1, 5.0), 0.0);
    assert_eq!(bf.progress(p2, 5.0), 0.0);
}
