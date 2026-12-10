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
            let id = format!("edit{manual_count}");
            manual_count += 1;
            let idx = graph.commits.len();
            graph.commits.push(Commit {
                id: id.clone(),
                message: line[6..].trim().trim_matches('"').to_string(),
                author: String::new(),
                time: String::new(),
                parents,
            });
            ids.insert(id, idx);
            heads.set(&current, Some(idx));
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
    graph.current_branch = current;
    graph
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
