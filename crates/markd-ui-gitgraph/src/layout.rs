//! 泳道分配：按拓扑序贪心复用父提交所在车道，侧支合并后释放车道。

use super::model::{BranchRef, Commit, GitGraph};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaneSegment {
    pub lane: usize,
    /// 段首 / 段尾在 `commits` 里的下标（父 → 子顺序）。
    pub start: usize,
    pub end: usize,
}

/// 一条泳道可能被多个先后分支复用；只在 first-parent 连续的地方合并成一段，
/// 保证「主干一条实线通到底」，又不会把两个不相干的分支误连起来。
pub fn lane_segments(graph: &GitGraph, layout: &Layout) -> Vec<LaneSegment> {
    let mut out = Vec::new();
    for lane in 0..layout.lane_count {
        let mut current: Option<LaneSegment> = None;
        for (i, commit) in graph.commits.iter().enumerate() {
            if layout.lanes[i] != lane {
                continue;
            }
            let continues = current
                .as_ref()
                .is_some_and(|seg| commit.parents.first() == Some(&seg.end));
            if let Some(seg) = current.as_mut()
                && continues
            {
                seg.end = i;
                continue;
            }
            if let Some(seg) = current.take() {
                out.push(seg);
            }
            current = Some(LaneSegment {
                lane,
                start: i,
                end: i,
            });
        }
        if let Some(seg) = current {
            out.push(seg);
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// 每个提交所在泳道下标。
    pub lanes: Vec<usize>,
    pub lane_count: usize,
    /// 还没有自己提交的分支：(分支名, 虚拟车道, 创建时所在的提交)。
    /// 这些分支的 ref 仍指向父分支的某个提交，但需要单独画一条延伸线。
    pub virtual_branches: Vec<(String, usize, usize)>,
}

/// git2 的 `Sort::TOPOLOGICAL` 是 children-before-parents，而泳道分配要求
/// 父节点先到达。这里做一次 DFS 后序归一化，并重映射 parents / refs 下标。
pub fn normalize_order(graph: &GitGraph) -> GitGraph {
    let n = graph.commits.len();
    let mut indegree = vec![0usize; n];
    let mut children = vec![Vec::<usize>::new(); n];
    for (i, commit) in graph.commits.iter().enumerate() {
        for &parent in &commit.parents {
            if parent < n {
                indegree[i] += 1;
                children[parent].push(i);
            }
        }
    }

    // Kahn 拓扑排序：所有父节点都排完后才考虑子节点；
    // 就绪集合里按提交时间（字符串 YYYY-MM-DD HH:MM 天然有序）取最早的一个，
    // 这样既不破坏 DAG，又让表格行序严格「下旧上新」。
    let mut ready: Vec<usize> = (0..n).filter(|&i| indegree[i] == 0).collect();
    let mut order: Vec<usize> = Vec::with_capacity(n);
    while let Some(pos) = ready
        .iter()
        .enumerate()
        .min_by(|&(_, a), &(_, b)| {
            graph.commits[*a]
                .time
                .cmp(&graph.commits[*b].time)
                .then_with(|| a.cmp(b))
        })
        .map(|(pos, _)| pos)
    {
        let i = ready.remove(pos);
        order.push(i);
        for &child in &children[i] {
            indegree[child] -= 1;
            if indegree[child] == 0 {
                ready.push(child);
            }
        }
    }
    // 有环的异常输入不能丢提交：剩下的按原序补上。
    for i in 0..n {
        if indegree[i] > 0 {
            order.push(i);
        }
    }

    let old_to_new: Vec<usize> =
        order
            .iter()
            .enumerate()
            .fold(vec![0usize; n], |mut acc, (new, &old)| {
                acc[old] = new;
                acc
            });
    let commits: Vec<Commit> = order
        .iter()
        .map(|&old| {
            let mut c = graph.commits[old].clone();
            c.parents = c
                .parents
                .iter()
                .filter_map(|&p| old_to_new.get(p).copied())
                .collect();
            c
        })
        .collect();
    let refs: Vec<BranchRef> = graph
        .refs
        .iter()
        .filter_map(|r| {
            old_to_new.get(r.commit).copied().map(|commit| BranchRef {
                name: r.name.clone(),
                commit,
                is_remote: r.is_remote,
                ahead: r.ahead,
                behind: r.behind,
            })
        })
        .collect();
    GitGraph {
        commits,
        refs,
        colors: graph.colors.clone(),
        tags: graph.tags.clone(),
        current_branch: graph.current_branch.clone(),
    }
}

/// 这是 Git 图布局的核心：提交按父节点优先的拓扑序到达，
/// 第一条父边继续沿用父节点车道；其余父边所在车道在合并提交后被释放，
/// 后续分支优先复用这些空车道，避免每开一条支线就永久加一行。
pub fn assign_lanes(graph: &GitGraph) -> Layout {
    let n = graph.commits.len();
    let mut commit_lane: Vec<Option<usize>> = vec![None; n];

    // 1. main 固定最左。先沿它的 first-parent 链铺 lane 0，并记录主干集合。
    let is_main =
        |name: &str| name.eq_ignore_ascii_case("main") || name.eq_ignore_ascii_case("master");
    let main_ref = graph
        .refs
        .iter()
        .find(|r| is_main(&r.name))
        .or_else(|| {
            graph
                .refs
                .iter()
                .find(|r| r.name.eq_ignore_ascii_case("head"))
        })
        .or_else(|| graph.refs.first());
    let mut on_main = vec![false; n];
    if let Some(r) = main_ref {
        let mut cursor = Some(r.commit);
        while let Some(i) = cursor {
            if i >= n || commit_lane[i].is_some() {
                break;
            }
            commit_lane[i] = Some(0);
            on_main[i] = true;
            cursor = graph.commits[i].parents.first().copied();
        }
    }

    // 2. 收集所有「支线」：活着的分支引用 + 合并提交的第二父链
    //    （后者覆盖分支合并后已删除引用的历史）。每条支线的创建时间取
    //    回溯到主干之前最老的那个提交，而不是后来追加的 tip 时间。
    struct Candidate {
        created_at: String,
        tip_time: String,
        priority: u8, // 0 = 有引用，1 = 仅从合并点推断
        chain: Vec<usize>,
        /// 有名字但没有独立提交的分支：只画一条虚拟延伸线。
        virtual_name: Option<String>,
        tip: usize,
    }
    fn chain_to_main(graph: &GitGraph, tip: usize, on_main: &[bool], n: usize) -> Vec<usize> {
        let mut chain = Vec::new();
        let mut cursor = Some(tip);
        while let Some(i) = cursor {
            if i >= n || on_main[i] {
                break;
            }
            chain.push(i);
            cursor = graph.commits[i].parents.first().copied();
        }
        chain
    }
    let mut candidates: Vec<Candidate> = Vec::new();
    for r in &graph.refs {
        if main_ref.is_some_and(|m| std::ptr::eq(m, r)) {
            continue;
        }
        // 只有「与本地同名分支同步」的远程 ref 才合并到本地车道并列显示。
        // 其余远程 ref（如 origin/feat/xxx 没有对应本地分支）必须自己占一条
        // 虚拟车道，否则所有远程标签会全叠在 lane 0。
        if r.is_remote && r.ahead == 0 && r.behind == 0 {
            let local_name = r
                .name
                .strip_prefix("origin/")
                .or_else(|| r.name.strip_prefix("upstream/"));
            let has_synced_local = local_name.is_some_and(|n| {
                graph
                    .refs
                    .iter()
                    .any(|l| !l.is_remote && l.name.eq_ignore_ascii_case(n))
            });
            if has_synced_local {
                continue;
            }
        }
        let chain = chain_to_main(graph, r.commit, &on_main, n);
        let tip_time = graph.commits[r.commit].time.clone();
        if chain.is_empty() {
            // HEAD 指向 main tip 不占车道；其它「刚建好还没提交」的分支要占一条。
            if !r.name.eq_ignore_ascii_case("head") {
                candidates.push(Candidate {
                    created_at: tip_time.clone(),
                    tip_time,
                    priority: 0,
                    chain: Vec::new(),
                    virtual_name: Some(r.name.clone()),
                    tip: r.commit,
                });
            }
            continue;
        }
        let created_at = graph.commits[*chain.last().unwrap()].time.clone();
        candidates.push(Candidate {
            created_at,
            tip_time,
            // 远程支线排在最后（右侧），本地分支优先占据靠左车道。
            priority: if r.is_remote { 2 } else { 0 },
            chain,
            virtual_name: None,
            tip: r.commit,
        });
    }
    for commit in &graph.commits {
        for &second in commit.parents.iter().skip(1) {
            let chain = chain_to_main(graph, second, &on_main, n);
            if chain.is_empty() {
                continue;
            }
            let created_at = graph.commits[*chain.last().unwrap()].time.clone();
            let tip_time = graph.commits[second].time.clone();
            candidates.push(Candidate {
                created_at,
                tip_time,
                priority: 1,
                chain,
                virtual_name: None,
                tip: second,
            });
        }
    }
    candidates.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.priority.cmp(&b.priority))
            .then_with(|| a.tip_time.cmp(&b.tip_time))
    });

    let mut lane_count = 1usize;
    let mut virtual_branches: Vec<(String, usize, usize)> = Vec::new();
    for cand in &candidates {
        if let Some(name) = &cand.virtual_name {
            let lane = lane_count;
            virtual_branches.push((name.clone(), lane, cand.tip));
            lane_count += 1;
            continue;
        }
        let remaining: Vec<usize> = cand
            .chain
            .iter()
            .copied()
            .filter(|&i| commit_lane[i].is_none())
            .collect();
        if remaining.is_empty() {
            continue; // 与已分配支线重叠（同一分支的引用 + 合并点）
        }
        let lane = lane_count;
        for i in remaining {
            commit_lane[i] = Some(lane);
        }
        lane_count += 1;
    }

    // 3. 已铺好的每条车道，其 tip 是该车道上下标最大的提交（表格里最新的一行）。
    let mut lanes: Vec<Option<usize>> = vec![None; lane_count];
    for (i, lane) in commit_lane.iter().enumerate() {
        if let Some(l) = lane {
            lanes[*l] = Some(i);
        }
    }

    // 4. 没有分支引用指到的提交（例如分支已删除的历史）沿用贪心分配。
    fn free_lane(lanes: &[Option<usize>]) -> usize {
        lanes
            .iter()
            .position(Option::is_none)
            .unwrap_or(lanes.len())
    }
    for i in 0..n {
        if commit_lane[i].is_some() {
            continue;
        }
        let lane = if let Some(&first_parent) = graph.commits[i].parents.first() {
            let parent_lane = commit_lane[first_parent].unwrap_or(0);
            if lanes.get(parent_lane) == Some(&Some(first_parent)) {
                parent_lane
            } else {
                free_lane(&lanes)
            }
        } else {
            free_lane(&lanes)
        };
        if lanes.len() <= lane {
            lanes.resize(lane + 1, None);
        }
        lanes[lane] = Some(i);
        commit_lane[i] = Some(lane);
        for &parent in &graph.commits[i].parents {
            let parent_lane = commit_lane[parent].unwrap_or(0);
            if parent_lane != lane && lanes.get(parent_lane) == Some(&Some(parent)) {
                lanes[parent_lane] = None;
            }
        }
    }

    Layout {
        lanes: commit_lane.into_iter().map(|l| l.unwrap_or(0)).collect(),
        lane_count: lanes.len().max(lane_count).max(1),
        virtual_branches,
    }
}

#[cfg(test)]
mod remote_lane_tests {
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

    /// 同步（ahead=0 behind=0）：远程 ref 与本地共用节点，不能独立占车道。
    #[test]
    fn synced_remote_shares_lane_with_local() {
        let mut g = GitGraph::default();
        g.commits = vec![c("c0", &[]), c("c1", &[0])];
        g.refs = vec![
            BranchRef::local("main", 1),
            BranchRef::remote("origin/main", 1), // 同节点 = 同步
        ];
        let layout = assign_lanes(&g);
        assert_eq!(layout.lane_count, 1, "同步时远程不应多占一条车道");
    }

    /// 本地领先：远程停在后一个节点，本地继续 → 远程应借用右侧车道。
    #[test]
    fn ahead_remote_splits_to_second_lane() {
        let mut g = GitGraph::default();
        g.commits = vec![c("c0", &[]), c("c1", &[0]), c("c2", &[1])];
        let mut local = BranchRef::local("main", 2);
        local.ahead = 1;
        let mut remote = BranchRef::remote("origin/main", 1);
        remote.ahead = 1; // repo.rs 会把偏差同时写到双方
        g.refs = vec![local, remote];
        let layout = assign_lanes(&g);
        assert_eq!(layout.lane_count, 2, "有偏差时应分裂出两条车道");
        assert!(
            layout
                .virtual_branches
                .iter()
                .any(|(n, _, tip)| n == "origin/main" && *tip == 1),
            "远程 tip 应作为右侧虚拟车道显形：{:?}",
            layout.virtual_branches
        );
    }
}

#[cfg(test)]
mod empty_marker_tests {
    use super::*;
    use crate::{empty_repo_source, parse};

    /// 两个空仓库关联后，画布应显示本地与远程双标记（共用一条车道）。
    #[test]
    fn empty_repo_shows_both_local_and_remote_markers() {
        let src = empty_repo_source("main", "origin", "main");
        let g = parse(&src);
        assert_eq!(g.commits.len(), 1, "一个虚拟初始化节点");
        assert!(g.refs.iter().any(|r| r.name == "main" && !r.is_remote));
        assert!(
            g.refs
                .iter()
                .any(|r| r.name == "origin/main" && r.is_remote)
        );
        let layout = assign_lanes(&g);
        let names = crate::table::lane_branch_names(&g, &layout, 0);
        assert_eq!(names.0.as_deref(), Some("main"));
        assert_eq!(names.1.as_deref(), Some("origin/main"));
    }
}
