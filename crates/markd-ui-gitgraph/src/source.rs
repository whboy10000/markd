//! ` ```gitgraph ` 围栏源码：既接受手工事件语法，也接受从仓库导入的 DAG 指令。

use super::model::*;
use std::collections::HashMap;

fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

struct Heads {
    by_name: Vec<(String, Option<usize>)>,
}

impl Heads {
    fn new() -> Self {
        Self {
            by_name: vec![("main".to_string(), None)],
        }
    }

    fn get(&self, name: &str) -> Option<usize> {
        self.by_name
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .and_then(|(_, c)| *c)
    }

    fn set(&mut self, name: &str, commit: Option<usize>) {
        if let Some(slot) = self
            .by_name
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            slot.1 = commit;
        } else {
            self.by_name.push((name.to_string(), commit));
        }
    }

    fn names(&self) -> Vec<String> {
        self.by_name.iter().map(|(n, _)| n.clone()).collect()
    }
}

/// 把源码解析成提交 DAG。未知行一律忽略：编辑器里写了一半的指令不该让整张图消失。
pub fn parse(code: &str) -> GitGraph {
    let mut graph = GitGraph::default();
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut heads = Heads::new();
    let mut current = "main".to_string();
    let mut pending_parents: Vec<(String, String)> = Vec::new();
    let mut pending_refs: Vec<(String, String, Option<(usize, usize)>)> = Vec::new();
    let mut pending_tags: Vec<(String, String)> = Vec::new();
    let mut manual_count = 0usize;
    // 被手工 commit/checkout/merge 推进过 tip 的分支名：这些分支需要重算
    // 相对远程同名分支的 ahead/behind，否则画布仍显示"同步"。
    let mut advanced_by_manual: std::collections::HashSet<String> =
        std::collections::HashSet::new();

    for raw in code.lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.eq_ignore_ascii_case("gitgraph")
            || line.starts_with('#')
            || line.starts_with("%%")
            || line.starts_with("```")
        {
            continue;
        }
        let lower = line.to_lowercase();

        // 仓库导入格式：@commit id|author|time|message
        if let Some(rest) = line.strip_prefix("@commit ") {
            let mut parts = rest.splitn(4, '|');
            let id = parts.next().unwrap_or("").trim().to_string();
            if id.is_empty() || ids.contains_key(&id) {
                continue;
            }
            let author = parts.next().unwrap_or("").trim().to_string();
            let time = parts.next().unwrap_or("").trim().to_string();
            let message = parts.next().unwrap_or("").trim().to_string();
            let idx = graph.commits.len();
            graph.commits.push(Commit {
                id: id.clone(),
                message,
                author,
                time,
                parents: Vec::new(),
            });
            ids.insert(id, idx);
            continue;
        }
        if let Some(rest) = lower.strip_prefix("@parent ") {
            let mut parts = rest.split_whitespace();
            if let (Some(child), Some(parent)) = (parts.next(), parts.next()) {
                pending_parents.push((child.to_string(), parent.to_string()));
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("@tag ") {
            let mut parts = rest.split_whitespace();
            if let (Some(id), Some(version)) = (parts.next(), parts.next()) {
                if let Some(&c) = ids.get(id) {
                    graph
                        .tags
                        .push((graph.commits[c].id.clone(), version.to_string()));
                } else {
                    pending_tags.push((id.to_string(), version.to_string()));
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("@branch ") {
            let mut parts = rest.split_whitespace();
            if let (Some(name), Some(id)) = (parts.next(), parts.next()) {
                // 必须同步推进 heads：后面的 checkout / commit / merge 都靠它找父提交。
                // 仓库导入后追加的手工事件正是这种情况。
                if let Some(&c) = ids.get(id) {
                    heads.set(name, Some(c));
                }
                // 可选第 3/4 段是 ahead/behind，必须随源码往返，
                // 否则重新 parse 后远程 ref 被当成同步，双车道会丢失。
                let delta = parts.next().and_then(|a| {
                    a.parse::<usize>().ok().map(|ahead| {
                        let behind = parts
                            .next()
                            .and_then(|b| b.parse::<usize>().ok())
                            .unwrap_or(0);
                        (ahead, behind)
                    })
                });
                pending_refs.push((name.to_string(), id.to_string(), delta));
            }
            continue;
        }
        if let Some(rest) = lower.strip_prefix("color ") {
            let mut parts = rest.split_whitespace();
            if let (Some(name), Some(hex)) = (parts.next(), parts.next())
                && let Some(rgb) = parse_hex(hex)
            {
                if let Some(slot) = graph
                    .colors
                    .iter_mut()
                    .find(|(n, _)| n.eq_ignore_ascii_case(name))
                {
                    slot.1 = rgb;
                } else {
                    graph.colors.push((name.to_string(), rgb));
                }
            }
            continue;
        }

        // 手工事件语法：branch / checkout / commit / merge。
        if lower.starts_with("branch ") {
            let name = line[7..]
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string();
            if name.is_empty() {
                continue;
            }
            let head = heads.get(&current);
            heads.set(&name, head);
            // 创建分支后即切换到它：编辑器里「建分支 → 接着提交」是连续动作，
            // 若停在 main，后续提交全落主干，新分支永远没有自己的提交线。
            current = name;
            continue;
        }
        if lower.starts_with("checkout ") {
            let name = line[9..].split_whitespace().next().unwrap_or("");
            let known = heads.get(name).is_some()
                || name.eq_ignore_ascii_case("main")
                || pending_refs
                    .iter()
                    .any(|(n, _, _)| n.eq_ignore_ascii_case(name));
            if known {
                current = name.to_string();
            }
            continue;
        }
        if lower.starts_with("merge ") {
            let rest = line[6..].trim();
            let (src, message) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            let mut parents = Vec::new();
            if let Some(h) = heads.get(&current) {
                parents.push(h);
            }
            if let Some(h) = heads.get(src) {
                if !parents.contains(&h) {
                    parents.push(h);
                }
            }
            let id = format!("edit{manual_count}");
            manual_count += 1;
            let idx = graph.commits.len();
            graph.commits.push(Commit {
                id: id.clone(),
                message: message.trim().trim_matches('"').to_string(),
                author: String::new(),
                time: String::new(),
                parents,
            });
            ids.insert(id, idx);
            heads.set(&current, Some(idx));
            continue;
        }
        if lower.starts_with("commit") {
            let mut parents = Vec::new();
            if let Some(h) = heads.get(&current) {
                parents.push(h);
            }
            // 手工提交支持四段：commit message|author|time|id
            // 与 @commit 的 | 分隔约定一致；缺省字段留空，id 缺省时自动生成 editN。
            let raw = line[6..].trim().trim_matches('"');
            let mut parts = raw.split('|');
            let msg = parts.next().unwrap_or("").trim().to_string();
            let author = parts.next().unwrap_or("").trim().to_string();
            let time = parts.next().unwrap_or("").trim().to_string();
            let custom_id = parts.next().unwrap_or("").trim().to_string();
            let id = if custom_id.is_empty() {
                let auto = format!("edit{manual_count}");
                manual_count += 1;
                auto
            } else {
                custom_id
            };
            let idx = graph.commits.len();
            graph.commits.push(Commit {
                id: id.clone(),
                message: msg,
                author,
                time,
                parents,
            });
            ids.insert(id, idx);
            heads.set(&current, Some(idx));
            advanced_by_manual.insert(current.clone());
        }
    }

    for (child, parent) in pending_parents {
        if let (Some(&c), Some(&p)) = (ids.get(&child), ids.get(&parent))
            && !graph.commits[c].parents.contains(&p)
        {
            graph.commits[c].parents.push(p);
        }
    }
    for (id, version) in pending_tags {
        if let Some(&c) = ids.get(&id) {
            graph.tags.push((graph.commits[c].id.clone(), version));
        }
    }
    for (name, id, delta) in pending_refs {
        if let Some(&c) = ids.get(&id) {
            let mut r = BranchRef::remote_ref_if(name.clone(), c);
            if let Some((ahead, behind)) = delta {
                r.ahead = ahead;
                r.behind = behind;
            }
            graph.refs.push(r);
            // 只在还没有头指针时补上；否则会把手工提交推进过的 dev/main 覆盖回导入值。
            if heads.get(&name).is_none() {
                heads.set(&name, Some(c));
            }
        }
    }
    for name in heads.names() {
        if let Some(c) = heads.get(&name) {
            // 手工 checkout/commit/merge 可能推进了导入时的引用，必须覆盖旧值，
            // 否则 dev/main 的「最新」标记会停在导入时的旧提交上。
            if let Some(r) = graph
                .refs
                .iter_mut()
                .find(|r| r.name.eq_ignore_ascii_case(&name))
            {
                r.commit = c;
            } else {
                graph.refs.push(BranchRef::remote_ref_if(name, c));
            }
        }
    }
    if graph.refs.is_empty()
        && let Some(last) = graph.commits.len().checked_sub(1)
    {
        graph.refs.push(BranchRef::local("main", last));
    }
    // 手工 commit 推进了本地分支 tip，但源码里 @branch 的 ahead/behind
    // 还是导入时的旧值（通常 0/0），layout 会因此误判为"同步"不分裂车道。
    // 对被手工推进过的分支，按 DAG 可达集重算相对远程同名分支的偏差。
    recompute_manual_deltas(&mut graph, &advanced_by_manual);
    graph.current_branch = current;
    graph
}

/// 从 tip 沿 first-parent 链回溯，收集祖先下标集合。
fn ancestors_first_parent(graph: &GitGraph, tip: usize) -> std::collections::HashSet<usize> {
    let mut set = std::collections::HashSet::new();
    let mut cursor = Some(tip);
    while let Some(i) = cursor {
        if i >= graph.commits.len() || !set.insert(i) {
            break;
        }
        cursor = graph.commits[i].parents.first().copied();
    }
    set
}

/// 对被手工推进过的本地分支，重算它相对远程同名分支的 ahead/behind。
/// 只更新"远程 ref 的 tip 仍指向旧提交"的情况：若远程也被手工推进，
/// 说明用户在画两端历史，不应强行套用本地单侧视角。
fn recompute_manual_deltas(graph: &mut GitGraph, advanced: &std::collections::HashSet<String>) {
    let local_names: Vec<String> = graph
        .refs
        .iter()
        .filter(|r| !r.is_remote && advanced.contains(&r.name))
        .map(|r| r.name.clone())
        .collect();
    for local_name in local_names {
        let remote_name = format!("origin/{local_name}");
        let (local_tip, remote_tip) = {
            let l = graph
                .refs
                .iter()
                .find(|r| r.name == local_name)
                .map(|r| r.commit);
            let r = graph
                .refs
                .iter()
                .find(|r| r.name == remote_name)
                .map(|r| r.commit);
            match (l, r) {
                (Some(l), Some(r)) => (l, r),
                _ => continue,
            }
        };
        let ahead_set = ancestors_first_parent(graph, local_tip);
        let behind_set = ancestors_first_parent(graph, remote_tip);
        let ahead = ahead_set.difference(&behind_set).count();
        let behind = behind_set.difference(&ahead_set).count();
        if let Some(r) = graph.refs.iter_mut().find(|r| r.name == local_name) {
            r.ahead = ahead;
            r.behind = behind;
        }
        if let Some(r) = graph.refs.iter_mut().find(|r| r.name == remote_name) {
            r.ahead = ahead;
            r.behind = behind;
        }
    }
}

/// 生成一个 8 位数字+小写字母的随机提交 ID。
/// 用系统时间做种子的简易伪随机（xorshift），无需额外依赖；
/// 画布里的 id 只是展示用标识，不参与真实 git 哈希计算。
pub fn random_commit_id() -> String {
    const CHARS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mut state = seed ^ (std::process::id() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut out = String::with_capacity(8);
    for _ in 0..8 {
        // xorshift64*
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let r = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
        out.push(CHARS[((r >> 33) as usize) % CHARS.len()] as char);
    }
    out
}

fn clean(s: &str) -> String {
    s.replace('|', " ").replace(['\r', '\n'], " ")
}

/// 把 DAG 写成可继续编辑的源码（仓库导入后落文档用的形状）。
pub fn to_source(graph: &GitGraph) -> String {
    let mut out = Vec::new();
    for c in &graph.commits {
        out.push(format!(
            "@commit {}|{}|{}|{}",
            clean(&c.id),
            clean(&c.author),
            clean(&c.time),
            clean(&c.message)
        ));
    }
    for c in &graph.commits {
        for &p in &c.parents {
            if let Some(parent) = graph.commits.get(p) {
                out.push(format!("@parent {} {}", clean(&c.id), clean(&parent.id)));
            }
        }
    }
    for r in &graph.refs {
        if let Some(c) = graph.commits.get(r.commit) {
            if r.ahead > 0 || r.behind > 0 {
                out.push(format!(
                    "@branch {} {} {} {}",
                    clean(&r.name),
                    clean(&c.id),
                    r.ahead,
                    r.behind
                ));
            } else {
                out.push(format!("@branch {} {}", clean(&r.name), clean(&c.id)));
            }
        }
    }
    for (id, version) in &graph.tags {
        out.push(format!("@tag {} {}", clean(id), clean(version)));
    }
    for (name, [red, green, blue]) in &graph.colors {
        out.push(format!("color {name} #{red:02X}{green:02X}{blue:02X}"));
    }
    if !graph.current_branch.is_empty() && !graph.current_branch.eq_ignore_ascii_case("main") {
        out.push(format!("checkout {}", clean(&graph.current_branch)));
    }
    out.join("\n")
}

#[cfg(test)]
mod canvas_ahead_tests {
    use super::*;

    #[test]
    fn manual_commit_after_import_should_make_local_ahead() {
        let src = "@commit 7257a1d|author|time|新提交\n\
                   @commit 26642a1|author|time|初始化仓库\n\
                   @parent 7257a1d 26642a1\n\
                   @branch main 7257a1d\n\
                   @branch origin/main 7257a1d\n\
                   commit 手工提交一\n\
                   commit 手工提交二";
        let g = parse(src);
        let main = g.refs.iter().find(|r| r.name == "main").unwrap();
        let remote = g.refs.iter().find(|r| r.name == "origin/main").unwrap();
        eprintln!(
            "CANVAS main commit={} ahead={} behind={}",
            main.commit, main.ahead, main.behind
        );
        eprintln!(
            "CANVAS remote commit={} ahead={} behind={}",
            remote.commit, remote.ahead, remote.behind
        );
        eprintln!(
            "CANVAS commits={:?}",
            g.commits
                .iter()
                .map(|c| (&c.id, &c.message))
                .collect::<Vec<_>>()
        );
        // main 的 tip 应被手工提交推进到最后一个 edit，且领先远程 2
        assert_ne!(main.commit, remote.commit, "main tip 应前进");
        assert_eq!(main.ahead, 2, "本地应领先远程2个手工提交");
        assert_eq!(
            remote.ahead, 2,
            "远程 ref 的 ahead 也应同步（repo.rs 惯例双方都写）"
        );
        let layout = crate::assign_lanes(&g);
        assert!(
            layout.lane_count >= 2,
            "本地领先时应分裂双车道，实际 lane_count={}",
            layout.lane_count
        );
        // 源码往返后 ahead 不能丢
        let src2 = to_source(&g);
        let g2 = parse(&src2);
        let main2 = g2.refs.iter().find(|r| r.name == "main").unwrap();
        assert_eq!(main2.ahead, 2, "序列化往返后 ahead 应保留");
    }
}

#[cfg(test)]
mod commit_fields_tests {
    use super::*;

    #[test]
    fn manual_commit_parses_all_four_fields() {
        let src = "commit 修复登录|张三|2026-12-11 10:30|a1B2c3D4";
        let g = parse(src);
        assert_eq!(g.commits.len(), 1);
        let c = &g.commits[0];
        assert_eq!(c.message, "修复登录");
        assert_eq!(c.author, "张三");
        assert_eq!(c.time, "2026-12-11 10:30");
        assert_eq!(c.id, "a1B2c3D4");
    }

    #[test]
    fn manual_commit_without_optional_fields_falls_back() {
        let src = "commit 仅说明\ncommit 带作者|李四";
        let g = parse(src);
        assert_eq!(g.commits.len(), 2);
        assert_eq!(g.commits[0].id, "edit0");
        assert!(g.commits[0].author.is_empty());
        assert_eq!(g.commits[1].id, "edit1");
        assert_eq!(g.commits[1].author, "李四");
    }

    #[test]
    fn manual_commit_fields_survive_source_roundtrip() {
        let g = parse("commit 消息|王五|2026-01-02|Zx9Yw8Vu");
        let src = to_source(&g);
        let g2 = parse(&src);
        // to_source 会输出 @commit 格式（含全部字段）
        let c = &g2.commits[0];
        assert_eq!(c.message, "消息");
        assert_eq!(c.author, "王五");
        assert_eq!(c.time, "2026-01-02");
        assert_eq!(c.id, "Zx9Yw8Vu");
    }
}

#[cfg(test)]
mod random_id_tests {
    use super::*;

    #[test]
    fn random_id_is_eight_alphanumeric_lowercase() {
        for _ in 0..20 {
            let id = random_commit_id();
            assert_eq!(id.len(), 8, "ID 应为8位：{id}");
            assert!(
                id.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'z').contains(&b)),
                "ID 只能是数字或小写字母：{id}"
            );
        }
    }
}
