//! 用 git2（libgit2）只读本地仓库：提交、父关系、分支引用、作者与时间。

use super::layout::normalize_order;
use super::model::{BranchRef, Commit, GitGraph};
use chrono::DateTime;
use git2::{BranchType, Repository, Sort};
use std::path::Path;

/// 从 path 开始向上发现 .git，读取最多 limit 个提交（不过滤时间）。
pub fn load_repo(path: &Path, limit: usize) -> Result<GitGraph, String> {
    load_repo_filtered(path, limit, None, None)
}

/// 带时间窗的读取：since / until 是 Unix 秒，闭区间；None 表示不限。
///
/// 过滤发生在解析提交时而不是绘制后：被排除的提交不会进入 DAG，
/// 因此父边和分支引用都自然落空，不会出现指向不存在节点的悬空连线。
pub fn load_repo_filtered(
    path: &Path,
    limit: usize,
    since: Option<i64>,
    until: Option<i64>,
) -> Result<GitGraph, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let mut walk = repo.revwalk().map_err(|e| format!("无法遍历提交：{e}"))?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)
        .map_err(|e| format!("排序失败：{e}"))?;

    let mut pushed = false;
    let branches = repo
        .branches(Some(BranchType::Local))
        .map_err(|e| format!("读取分支失败：{e}"))?;
    for branch in branches {
        let (branch, _) = branch.map_err(|e| format!("读取分支失败：{e}"))?;
        if let Some(oid) = branch.get().target() {
            walk.push(oid).map_err(|e| format!("遍历分支失败：{e}"))?;
            pushed = true;
        }
    }
    // 远程跟踪分支的 tip 也要进 revwalk，否则「本地落后」时远程独有的提交画不出来。
    for (_, _, oid) in super::remote::remote_refs(&repo) {
        let _ = walk.push(oid);
        pushed = true;
    }
    if !pushed {
        walk.push_head()
            .map_err(|e| format!("仓库还没有提交：{e}"))?;
    }

    let mut graph = GitGraph::default();
    let mut index_by_oid = std::collections::HashMap::new();
    let mut oid_by_index: Vec<git2::Oid> = Vec::new();
    for oid in walk {
        let oid = oid.map_err(|e| format!("遍历提交失败：{e}"))?;
        let commit = repo
            .find_commit(oid)
            .map_err(|e| format!("读取提交失败：{e}"))?;
        let seconds = commit.time().seconds();
        if since.is_some_and(|s| seconds < s) || until.is_some_and(|u| seconds > u) {
            continue;
        }
        if graph.commits.len() >= limit {
            break;
        }
        let idx = graph.commits.len();
        let id = oid.to_string();
        let short = id.chars().take(7).collect::<String>();
        let time = DateTime::from_timestamp(commit.time().seconds(), 0)
            .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_default();
        graph.commits.push(Commit {
            id: short,
            message: commit.summary().unwrap_or("").to_string(),
            author: commit.author().name().unwrap_or("").to_string(),
            time,
            parents: Vec::new(),
        });
        index_by_oid.insert(oid, idx);
        oid_by_index.push(oid);
    }

    // 父节点可能排在更前面（TOPOLOGICAL 保证），也可能因 limit 被截断；后者直接跳过。
    for (idx, commit) in graph.commits.iter_mut().enumerate() {
        let full = repo
            .find_commit(oid_by_index[idx])
            .map_err(|e| format!("读取父提交失败：{e}"))?;
        for parent in full.parents() {
            if let Some(&p) = index_by_oid.get(&parent.id()) {
                commit.parents.push(p);
            }
        }
    }

    if let Ok(head) = repo.head()
        && let Some(oid) = head.target()
        && let Some(&idx) = index_by_oid.get(&oid)
    {
        graph.refs.push(BranchRef::local("HEAD", idx));
    }
    let branches = repo
        .branches(Some(BranchType::Local))
        .map_err(|e| format!("读取分支失败：{e}"))?;
    for branch in branches {
        let (branch, _) = branch.map_err(|e| format!("读取分支失败：{e}"))?;
        let name = branch.name().ok().flatten().unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        if let Some(oid) = branch.get().target()
            && let Some(&idx) = index_by_oid.get(&oid)
        {
            graph.refs.push(BranchRef::local(name, idx));
        }
    }

    // 远程跟踪分支：保留完整 origin/main 前缀，并把 ahead/behind 挂在本地 ref 上，
    // 供布局层判断「合并显示」还是「分裂成两条车道」。
    let mut remote_tips: Vec<(String, usize)> = Vec::new();
    for (_, short, oid) in super::remote::remote_refs(&repo) {
        if let Some(&idx) = index_by_oid.get(&oid) {
            remote_tips.push((short, idx));
        }
    }
    for (remote_name, remote_idx) in &remote_tips {
        // 同名本地分支 main ↔ origin/main 计算偏差，同时写到双方 ref，
        // 布局层据此决定「合并显示」还是「分裂双车道」。
        let local_name = remote_name
            .strip_prefix("origin/")
            .or_else(|| remote_name.strip_prefix("upstream/"))
            .unwrap_or(remote_name);
        let delta = graph
            .refs
            .iter()
            .find(|r| !r.is_remote && r.name.eq_ignore_ascii_case(local_name))
            .and_then(|local| {
                let local_oid = {
                    let short = &graph.commits[local.commit].id;
                    oid_by_index
                        .iter()
                        .find(|o| o.to_string().starts_with(short))
                        .copied()
                };
                let remote_oid = oid_by_index.get(*remote_idx).copied();
                match (local_oid, remote_oid) {
                    (Some(l), Some(r)) => repo.graph_ahead_behind(l, r).ok(),
                    _ => None,
                }
            });
        let mut remote_ref = BranchRef::remote(remote_name.clone(), *remote_idx);
        if let Some((ahead, behind)) = delta {
            remote_ref.ahead = ahead;
            remote_ref.behind = behind;
            if let Some(local) = graph
                .refs
                .iter_mut()
                .find(|r| !r.is_remote && r.name.eq_ignore_ascii_case(local_name))
            {
                local.ahead = ahead;
                local.behind = behind;
            }
        }
        graph.refs.push(remote_ref);
    }
    Ok(normalize_order(&graph))
}

#[cfg(test)]
mod remote_tests {
    use super::*;

    #[test]
    fn load_repo_includes_remote_refs_with_ahead_behind() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let g = load_repo(dir, 50).expect("应能读取仓库");
        let remotes: Vec<&BranchRef> = g.refs.iter().filter(|r| r.is_remote).collect();
        eprintln!(
            "DIAG remotes={:?}",
            remotes
                .iter()
                .map(|r| (&r.name, r.commit, r.ahead, r.behind))
                .collect::<Vec<_>>()
        );
        assert!(!remotes.is_empty(), "应读到远程跟踪分支");
        assert!(
            remotes.iter().all(|r| r.name.contains('/')),
            "远程 ref 名应保留 origin/ 前缀"
        );
    }
}
