//! 变基与快进合并：在 DAG 上重接分支提交链，不依赖真实 git 进程。
//!
//! 用户场景：main 提交几次、feature 从 main 分出后也提交几次。变基把 feature
//! 独有的提交链接到 main 的 tip 之后，feature 成为一条直线，main 引用不动；
//! 随后把 feature 合并回 main 时，main 已是 feature 的祖先，走快进即可两者一致。

use std::collections::HashSet;

use super::layout::normalize_order;
use super::model::{BranchRef, GitGraph};

/// 变基结果。
pub struct RebaseResult {
    pub graph: GitGraph,
    /// 被重接的提交数量（0 表示无需变基，分支已基于目标 tip）。
    pub replayed: usize,
}

/// 沿 first-parent 从 `tip` 向上收集祖先下标（含 tip）。
fn first_parent_ancestors(graph: &GitGraph, tip: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut cursor = Some(tip);
    while let Some(i) = cursor {
        out.push(i);
        cursor = graph
            .commits
            .get(i)
            .and_then(|c| c.parents.first().copied());
    }
    out
}

/// 沿所有 parent 收集可达祖先（含起点），用于判断「X 是否是 Y 的祖先」。
fn ancestors_set(graph: &GitGraph, tip: usize) -> HashSet<usize> {
    let mut seen = HashSet::new();
    let mut stack = vec![tip];
    while let Some(i) = stack.pop() {
        if !seen.insert(i) {
            continue;
        }
        if let Some(c) = graph.commits.get(i) {
            stack.extend(c.parents.iter().copied());
        }
    }
    seen
}

/// 找 `branch` 与 `onto` 的最近共同祖先：沿 branch 的 first-parent 向上，
/// 第一个也出现在 onto 祖先集合里的提交。
fn merge_base(graph: &GitGraph, branch_tip: usize, onto_tip: usize) -> Option<usize> {
    let onto_ancestors = ancestors_set(graph, onto_tip);
    first_parent_ancestors(graph, branch_tip)
        .into_iter()
        .find(|i| onto_ancestors.contains(i))
}

/// 把 `branch` 变基到 `onto` 之上。
///
/// 只改写 branch 独有链的第一个提交的 first-parent：从分叉点改接到 onto 的 tip。
/// 其余提交的 parent 不变，链本身顺序也不变；最后归一化拓扑序。
/// branch 的引用仍指向链尾，onto 的引用保持不动。
pub fn rebase_graph(graph: &GitGraph, branch: &str, onto: &str) -> Result<RebaseResult, String> {
    if branch.eq_ignore_ascii_case(onto) {
        return Err("源分支与目标分支不能相同".to_string());
    }
    let branch_tip = graph
        .ref_commit(branch)
        .ok_or_else(|| format!("分支「{branch}」不存在"))?;
    let onto_tip = graph
        .ref_commit(onto)
        .ok_or_else(|| format!("目标分支「{onto}」不存在"))?;

    // onto 已经是 branch 的后代：branch 落在 onto 的历史上，没有可重放的提交。
    let onto_ancestors = ancestors_set(graph, onto_tip);
    if onto_ancestors.contains(&branch_tip) {
        return Ok(RebaseResult {
            graph: graph.clone(),
            replayed: 0,
        });
    }

    let base = merge_base(graph, branch_tip, onto_tip)
        .ok_or_else(|| format!("「{branch}」与「{onto}」没有共同祖先，无法变基"))?;

    // branch 独有链：从 tip 沿 first-parent 回溯到分叉点（不含分叉点），再翻正。
    let mut chain = Vec::new();
    let mut cursor = Some(branch_tip);
    while let Some(i) = cursor {
        if i == base {
            break;
        }
        chain.push(i);
        cursor = graph
            .commits
            .get(i)
            .and_then(|c| c.parents.first().copied());
    }
    chain.reverse();
    if chain.is_empty() {
        return Ok(RebaseResult {
            graph: graph.clone(),
            replayed: 0,
        });
    }

    let mut out = graph.clone();
    let first = chain[0];
    if out.commits[first].parents.is_empty() {
        return Err("分支首个提交没有父节点，无法变基".to_string());
    }
    // 分叉点就是链首原本的 first-parent；改接到 onto 的 tip。
    out.commits[first].parents[0] = onto_tip;

    Ok(RebaseResult {
        graph: normalize_order(&out),
        replayed: chain.len(),
    })
}

/// 判断 `ancestor` 分支的 tip 是否是 `branch` 分支 tip 的祖先。
/// 若为真，说明 `ancestor` 已经合并进 `branch`（合并提交会把 source
/// 作为第二父节点，因此 source tip 会进入当前分支的祖先集合）。
pub fn is_branch_ancestor(graph: &GitGraph, ancestor: &str, branch: &str) -> bool {
    let (Some(a), Some(b)) = (graph.ref_commit(ancestor), graph.ref_commit(branch)) else {
        return false;
    };
    ancestors_set(graph, b).contains(&a)
}

/// 快进合并：若 `onto` 的 tip 是 `source` tip 的祖先，把 onto 引用直接移到 source tip。
/// 返回 None 表示不能快进（需要生成真正的合并提交）。
pub fn fast_forward_merge(graph: &GitGraph, source: &str, onto: &str) -> Option<GitGraph> {
    let source_tip = graph.ref_commit(source)?;
    let onto_tip = graph.ref_commit(onto)?;
    if !ancestors_set(graph, source_tip).contains(&onto_tip) {
        return None;
    }
    if source_tip == onto_tip {
        return Some(graph.clone());
    }
    let mut out = graph.clone();
    if let Some(r) = out
        .refs
        .iter_mut()
        .find(|r| r.name.eq_ignore_ascii_case(onto))
    {
        r.commit = source_tip;
    } else {
        out.refs
            .push(BranchRef::local(onto.to_string(), source_tip));
    }
    // 变基后 onto 不再是 current_branch 时也保持当前分支不变——快进只动引用。
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    /// 用户场景：main 两次、feature 两次、main 又两次。
    fn split_history() -> GitGraph {
        parse(
            "commit c0\ncommit c1\nbranch feature\ncommit f1\ncommit f2\ncheckout main\ncommit c2\ncommit c3",
        )
    }

    #[test]
    fn rebase_puts_feature_commits_on_main_tip() {
        let g = split_history();
        let main_tip = g.ref_commit("main").unwrap();
        let feature_tip = g.ref_commit("feature").unwrap();
        assert_eq!(g.commits.len(), 6);
        assert_eq!(g.commits[main_tip].message, "c3");
        assert_eq!(g.commits[feature_tip].message, "f2");

        let result = rebase_graph(&g, "feature", "main").expect("应变基成功");
        assert_eq!(result.replayed, 2);
        let r = result.graph;
        // main 引用仍指向原来的提交，且该提交的说明不变。
        assert_eq!(
            r.ref_commit("main"),
            Some(r.id_index(&g.commits[main_tip].id).unwrap())
        );
        // feature 仍指向 f2，但 f2 的父链要一路走到 main 的 tip。
        let f2 = r.ref_commit("feature").unwrap();
        let f1 = r.commits[f2].parents[0];
        assert_eq!(r.commits[f1].parents[0], r.ref_commit("main").unwrap());
        assert_eq!(r.commits[f1].message, "f1");
        assert_eq!(r.commits[f2].message, "f2");
    }

    #[test]
    fn rebase_then_fast_forward_makes_branches_identical() {
        let g = split_history();
        let rebased = rebase_graph(&g, "feature", "main").unwrap().graph;
        // 变基后 main 是 feature 的祖先，可以快进。
        let merged = fast_forward_merge(&rebased, "feature", "main").expect("应可快进");
        assert_eq!(
            merged.ref_commit("main"),
            merged.ref_commit("feature"),
            "快进后两个分支应指向同一提交"
        );
    }

    #[test]
    fn rebase_is_noop_when_branch_already_on_target() {
        let g = parse("commit c0\ncommit c1\ncommit c2");
        let r = rebase_graph(&g, "main", "main");
        assert!(r.is_err(), "同一分支应报错");
        // feature 不存在时报错
        assert!(rebase_graph(&g, "feature", "main").is_err());
    }

    #[test]
    fn rebase_noop_when_no_unique_commits() {
        // 还在分叉点、没有自己的提交：无需变基。
        let g = parse("commit c0\nbranch feature\ncheckout main\ncommit c1");
        let r = rebase_graph(&g, "feature", "main").unwrap();
        assert_eq!(r.replayed, 0);
        assert_eq!(r.graph, g);
    }
}

#[cfg(test)]
mod merge_ancestor_tests {
    use super::*;
    use crate::parse;

    #[test]
    fn merged_branch_is_detected_as_ancestor() {
        let src = "commit c0\nbranch feature\ncommit f1\ncheckout main\ncommit c1";
        let g = parse(src);
        assert!(
            !is_branch_ancestor(&g, "feature", "main"),
            "合并前应不是祖先"
        );
    }

    #[test]
    fn after_merge_source_becomes_ancestor_of_current() {
        let src =
            "commit c0\nbranch feature\ncommit f1\ncheckout main\ncommit c1\nmerge feature 合并";
        let g = parse(src);
        assert!(
            is_branch_ancestor(&g, "feature", "main"),
            "合并后 feature 应成为 main 的祖先"
        );
    }
}
