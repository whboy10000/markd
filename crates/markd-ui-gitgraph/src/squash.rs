//! 提交压缩（squash）：把某分支 tip 上最近 N 个连续提交合成一个。
//!
//! 与 rebase 一样是纯 DAG 操作，不依赖真实 git 进程。关键点是
//! **全局下标重映射**：被压缩掉的下标全部指向新提交，其他提交的下标
//! 平移；所有 parent / ref / tag 都经过映射重写，保证 DAG 不出现悬空引用。

use super::layout::normalize_order;
use super::model::{Commit, GitGraph};

/// 压缩结果。
pub struct SquashResult {
    pub graph: GitGraph,
    /// 实际被压缩的提交数（1 表示只有一个，通常无意义）。
    pub squashed: usize,
}

/// 沿 first-parent 从 tip 向上收集 ancestors（含 tip），按"从新到旧"排列。
fn first_parent_chain(graph: &GitGraph, tip: usize) -> Vec<usize> {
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

/// 把 `branch` 分支最近的 `count` 个连续提交压缩成一个。
///
/// - `message`：新提交的说明；空串时沿用最旧那个被压缩提交的说明。
/// - 新提交的 author/time 取被压缩链里**最新**的提交（tip），
///   语义上"这一坨的最终成果"由最后一次提交代表。
/// - 合并提交的第二父节点会被接到新提交上，不丢失合并进来的历史。
pub fn squash_commits(
    graph: &GitGraph,
    branch: &str,
    count: usize,
    message: &str,
) -> Result<SquashResult, String> {
    if count < 2 {
        return Err("压缩至少需要 2 个提交".to_string());
    }
    let tip = graph
        .ref_commit(branch)
        .ok_or_else(|| format!("分支「{branch}」不存在"))?;
    let chain_newest_first = first_parent_chain(graph, tip);
    if chain_newest_first.len() < count {
        return Err(format!(
            "「{branch}」只有 {} 个提交，无法压缩 {count} 个",
            chain_newest_first.len()
        ));
    }
    // 取最近的 count 个，翻正成"从旧到新"；压缩链之外的最旧父节点作为新提交的 parent。
    let mut group: Vec<usize> = chain_newest_first[..count].to_vec();
    group.reverse();
    let group_set: std::collections::HashSet<usize> = group.iter().copied().collect();
    let oldest = group[0];
    let newest = group[group.len() - 1];
    let base_parent = graph.commits[oldest].parents.first().copied();

    // 新提交 id：找一个不冲突的 squashN。
    let mut n = 1usize;
    loop {
        let id = format!("squash{n}");
        if graph.id_index(&id).is_none() {
            break;
        }
        n += 1;
    }
    let new_id = format!("squash{n}");

    // 收集被压缩链里除 first-parent 之外的所有父节点（合并提交的第二父），
    // 它们要挂到新提交上，否则合并进来的分支会失去子节点。
    let mut extra_parents: Vec<usize> = Vec::new();
    for &i in &group {
        for &p in graph.commits[i].parents.iter().skip(1) {
            if !group_set.contains(&p) && !extra_parents.contains(&p) {
                extra_parents.push(p);
            }
        }
    }
    let mut new_parents: Vec<usize> = Vec::new();
    if let Some(bp) = base_parent {
        new_parents.push(bp);
    }
    for p in extra_parents {
        if !new_parents.contains(&p) {
            new_parents.push(p);
        }
    }
    let newest_commit = &graph.commits[newest];
    let new_commit = Commit {
        id: new_id.clone(),
        message: if message.trim().is_empty() {
            graph.commits[oldest].message.clone()
        } else {
            message.trim().to_string()
        },
        author: newest_commit.author.clone(),
        time: newest_commit.time.clone(),
        parents: new_parents,
    };

    // 构造旧下标 → 新下标的映射。
    // 策略：按原顺序遍历，跳过被压缩的下标；在压缩链最旧位置插入新提交；
    // 被压缩的所有下标都映射到新提交的新下标。
    let mut remap: Vec<usize> = vec![0; graph.commits.len()];
    let mut out_commits: Vec<Commit> = Vec::new();
    // 新提交放在压缩链最旧提交的位置（保持大致时序）。
    let insert_at = oldest;
    let mut new_index = usize::MAX;
    for i in 0..graph.commits.len() {
        if i == insert_at {
            new_index = out_commits.len();
            out_commits.push(new_commit.clone());
        }
        if group_set.contains(&i) {
            remap[i] = new_index;
        } else {
            remap[i] = out_commits.len();
            out_commits.push(graph.commits[i].clone());
        }
    }

    // 重写所有 parent（映射到新下标；压缩掉的父自然指向新提交，需要去重）。
    for c in &mut out_commits {
        let mut mapped: Vec<usize> = Vec::new();
        for &p in &c.parents {
            if p < remap.len() {
                let m = remap[p];
                if !mapped.contains(&m) {
                    mapped.push(m);
                }
            }
        }
        // 提交不能是自己的父节点（压缩链内部互相引用被重定向到自身）。
        c.parents = mapped;
    }
    // 新提交自身：若映射后 parent 含自己则移除（根压缩场景）。
    if let Some(c) = out_commits.get_mut(new_index) {
        c.parents.retain(|&p| p != new_index);
    }

    // 重写 refs：指向被压缩提交的都指向新提交，其余按映射平移。
    let mut out_refs = graph.refs.clone();
    for r in &mut out_refs {
        if r.commit < remap.len() {
            r.commit = remap[r.commit];
        }
    }
    // 重写 tags：tag 存的是提交 id，被压缩的 id 换成新 id。
    let compressed_ids: std::collections::HashSet<&str> = group
        .iter()
        .map(|&i| graph.commits[i].id.as_str())
        .collect();
    let mut out_tags = graph.tags.clone();
    for (id, _) in &mut out_tags {
        if compressed_ids.contains(id.as_str()) {
            *id = new_id.clone();
        }
    }

    let mut out = GitGraph {
        commits: out_commits,
        refs: out_refs,
        colors: graph.colors.clone(),
        tags: out_tags,
        current_branch: graph.current_branch.clone(),
    };
    // normalize_order 会重排数组，所以要在它之后再做一次"新提交下标"的定位；
    // 但 ref 已用旧数组下标重写，normalize 内部会按父子关系重排且保持 ref 的语义
    // （ref 存的是下标，normalize 会重映射——见该函数实现）。
    out = normalize_order(&out);
    Ok(SquashResult {
        graph: out,
        squashed: count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BranchRef;

    fn c(id: &str, parents: &[usize]) -> Commit {
        Commit {
            id: id.to_string(),
            message: format!("msg-{id}"),
            author: "author".to_string(),
            time: "2026-01-01 00:00".to_string(),
            parents: parents.to_vec(),
        }
    }

    #[test]
    fn squash_last_two_on_linear_chain() {
        let mut g = GitGraph::default();
        g.commits = vec![c("a", &[]), c("b", &[0]), c("c", &[1]), c("d", &[2])];
        g.refs = vec![BranchRef::local("main", 3)];
        let r = squash_commits(&g, "main", 2, "合并C和D").unwrap();
        assert_eq!(r.squashed, 2);
        // 4 个提交压缩 2 个 → 3 个提交
        assert_eq!(r.graph.commits.len(), 3);
        let main_tip = r.graph.ref_commit("main").unwrap();
        let tip = &r.graph.commits[main_tip];
        assert_eq!(tip.message, "合并C和D");
        assert_eq!(tip.parents.len(), 1);
        let parent = &r.graph.commits[tip.parents[0]];
        assert_eq!(parent.id, "b", "压缩后的提交应接在 b 上");
    }

    #[test]
    fn squash_rejects_single_and_too_many() {
        let mut g = GitGraph::default();
        g.commits = vec![c("a", &[]), c("b", &[0])];
        g.refs = vec![BranchRef::local("main", 1)];
        assert!(squash_commits(&g, "main", 1, "x").is_err());
        assert!(squash_commits(&g, "main", 3, "x").is_err());
        assert!(squash_commits(&g, "nope", 2, "x").is_err());
    }

    #[test]
    fn squash_updates_refs_and_tags() {
        let mut g = GitGraph::default();
        g.commits = vec![c("a", &[]), c("b", &[0]), c("c", &[1])];
        g.refs = vec![BranchRef::local("main", 2), BranchRef::local("dev", 1)];
        g.tags = vec![("c".to_string(), "v1".to_string())];
        let r = squash_commits(&g, "main", 2, "squashed").unwrap();
        let main_tip = r.graph.ref_commit("main").unwrap();
        let dev_tip = r.graph.ref_commit("dev").unwrap();
        // dev 原本指向 b，b 被压缩掉了，dev 应改指向包含 b 内容的新提交，
        // 不能留下悬空引用。
        assert_eq!(r.graph.commits[dev_tip].message, "squashed");
        // tag 原本指向 c（被压缩），应改指向新提交
        assert!(r.graph.tags.iter().any(|(id, v)| v == "v1"
            && r.graph.commits[r.graph.id_index(id).unwrap()].message == "squashed"));
        assert_eq!(r.graph.commits[main_tip].message, "squashed");
    }

    #[test]
    fn squash_root_commits_keeps_no_parent() {
        let mut g = GitGraph::default();
        g.commits = vec![c("a", &[]), c("b", &[0])];
        g.refs = vec![BranchRef::local("main", 1)];
        let r = squash_commits(&g, "main", 2, "root squash").unwrap();
        let tip = r.graph.ref_commit("main").unwrap();
        assert_eq!(r.graph.commits[tip].message, "root squash");
        assert!(
            r.graph.commits[tip].parents.is_empty(),
            "压缩根提交后不应有父"
        );
    }
}
