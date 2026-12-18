//! 远程仓库操作与状态：fetch / pull / push / clone / remote，
//! 以及 ahead/behind 计算与「上次 fetch 时间」记录。
//!
//! 只用 git2（vendored libgit2），不 fork 外部 git 进程；凭据走默认回调
//! （SSH agent / git credential helper），与用户本机 git 配置一致。

use git2::{Cred, FetchOptions, PushOptions, RemoteCallbacks, Repository};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// 一条本地分支相对其远程跟踪分支的偏差。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackStatus {
    pub local: String,
    pub remote: String,
    pub ahead: usize,
    pub behind: usize,
    pub local_oid: git2::Oid,
    pub remote_oid: Option<git2::Oid>,
}

/// 一个远程的摘要（给「远程管理」弹窗展示）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteInfo {
    pub name: String,
    pub url: String,
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 读写 fetch 时间戳：放在仓库 .git 目录下，不污染工作区。
fn fetch_stamp_path(repo: &Repository) -> PathBuf {
    repo.path().join("markd_last_fetch")
}

pub fn last_fetch(repo: &Repository) -> Option<i64> {
    std::fs::read_to_string(fetch_stamp_path(repo))
        .ok()
        .and_then(|s| s.trim().parse().ok())
}

fn record_fetch(repo: &Repository) {
    let _ = std::fs::write(fetch_stamp_path(repo), now_secs().to_string());
}

fn callbacks<'a>() -> RemoteCallbacks<'a> {
    let mut cb = RemoteCallbacks::new();
    cb.credentials(|url, username_from_url, allowed| {
        if allowed.contains(git2::CredentialType::USERNAME) {
            return Cred::username(username_from_url.unwrap_or("git"));
        }
        if allowed.contains(git2::CredentialType::SSH_KEY) {
            let user = username_from_url.unwrap_or("git");
            return Cred::ssh_key_from_agent(user)
                .or_else(|_| Cred::ssh_key(user, None, Path::new("~/.ssh/id_ed25519"), None));
        }
        if allowed.contains(git2::CredentialType::USER_PASS_PLAINTEXT) {
            return Cred::userpass_plaintext("", "");
        }
        if allowed.contains(git2::CredentialType::DEFAULT) {
            return Cred::default();
        }
        Err(git2::Error::from_str(&format!("不支持的认证方式：{url}")))
    });
    cb
}

/// git fetch：拉取指定远程（默认 origin）的所有引用。
pub fn fetch(path: &Path, remote: &str) -> Result<String, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let mut handle = repo
        .find_remote(remote)
        .map_err(|e| format!("远程「{remote}」不存在：{e}"))?;
    let mut opts = FetchOptions::new();
    opts.remote_callbacks(callbacks());
    handle
        .fetch(&[] as &[&str], Some(&mut opts), None)
        .map_err(|e| format!("fetch 失败：{e}"))?;
    record_fetch(&repo);
    Ok(format!("已 fetch {remote}"))
}

/// git pull：fetch 后快进合并当前分支（只支持 fast-forward，避免自动生成合并提交）。
pub fn pull(path: &Path, remote: &str) -> Result<String, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let head = repo.head().map_err(|e| format!("读取 HEAD 失败：{e}"))?;
    let branch_name = head.shorthand().unwrap_or("main").to_string();
    let local_oid = head
        .peel_to_commit()
        .map_err(|e| format!("读取本地提交失败：{e}"))?
        .id();
    let refname = format!("refs/remotes/{remote}/{branch_name}");
    let upstream_oid = repo.find_reference(&refname).ok().and_then(|r| r.target());

    // 先 fetch（Pull 语义必须包含取回远端更新）。
    fetch(path, remote)?;

    let Some(remote_oid) =
        upstream_oid.or_else(|| repo.find_reference(&refname).ok().and_then(|r| r.target()))
    else {
        return Err(format!("远程没有分支 {remote}/{branch_name}，无法 pull"));
    };
    if remote_oid == local_oid {
        return Ok(format!("{branch_name} 已是最新"));
    }
    let (ahead, _behind) = repo
        .graph_ahead_behind(local_oid, remote_oid)
        .map_err(|e| format!("计算差异失败：{e}"))?;
    if ahead > 0 {
        return Err(format!(
            "本地领先 {ahead} 个提交，pull 需要变基或合并后再推送"
        ));
    }
    let mut head_ref = repo
        .find_reference(head.name().unwrap_or("HEAD"))
        .map_err(|e| format!("读取分支引用失败：{e}"))?;
    head_ref
        .set_target(remote_oid, "markd: fast-forward pull")
        .map_err(|e| format!("快进失败：{e}"))?;
    let mut index = repo.index().map_err(|e| format!("读取索引失败：{e}"))?;
    let tree = repo
        .find_commit(remote_oid)
        .and_then(|c| c.tree())
        .map_err(|e| format!("读取远程树失败：{e}"))?;
    index
        .read_tree(&tree)
        .map_err(|e| format!("更新索引失败：{e}"))?;
    index.write().map_err(|e| format!("写索引失败：{e}"))?;
    let _ = repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()));
    Ok(format!("已快进 {branch_name} → {remote}/{branch_name}"))
}

/// git push：把当前分支推到同名远程分支。
/// 列出本地分支名（供 push 弹窗选择）。
pub fn list_local_branches(path: &Path) -> Result<Vec<String>, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let mut out = Vec::new();
    for b in repo
        .branches(Some(git2::BranchType::Local))
        .map_err(|e| format!("列举分支失败：{e}"))?
    {
        if let Ok((branch, _)) = b
            && let Some(name) = branch.name().ok().flatten()
        {
            out.push(name.to_string());
        }
    }
    Ok(out)
}

/// 推送指定本地分支到指定远程分支名。
/// remote_branch 可与 local_branch 不同（改名推送）。
pub fn push_to(
    path: &Path,
    remote: &str,
    local_branch: &str,
    remote_branch: &str,
) -> Result<String, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let local_ref = format!("refs/heads/{local_branch}");
    let local_commit = repo
        .find_reference(&local_ref)
        .and_then(|r| r.peel_to_commit())
        .map_err(|e| format!("本地分支「{local_branch}」不存在：{e}"))?;
    // 偏离检查：仅当推到同名远程跟踪分支时才有意义（改名推送跳过）。
    if local_branch == remote_branch {
        let track_ref = format!("refs/remotes/{remote}/{remote_branch}");
        if let Ok(remote_ref) = repo.find_reference(&track_ref)
            && let Ok(remote_commit) = remote_ref.peel_to_commit()
            && local_commit.id() != remote_commit.id()
        {
            let (ahead, behind) = repo
                .graph_ahead_behind(local_commit.id(), remote_commit.id())
                .unwrap_or((0, 0));
            if behind > 0 {
                return Err(format!(
                    "本地落后远程 {behind} 个提交（领先 {ahead}），push 被拒绝；请先点「pull 快进」再 push"
                ));
            }
        }
    }
    let refspec = format!("{local_ref}:refs/heads/{remote_branch}");
    let mut opts = PushOptions::new();
    opts.remote_callbacks(callbacks());
    let mut handle = repo
        .find_remote(remote)
        .map_err(|e| format!("远程「{remote}」不存在：{e}"))?;
    handle
        .push(&[refspec.as_str()], Some(&mut opts))
        .map_err(|e| format!("push 失败：{e}"))?;
    Ok(format!("已 push {local_branch} → {remote}/{remote_branch}"))
}

/// push 当前 HEAD 分支到远程同名分支（兼容旧调用）。
pub fn push(path: &Path, remote: &str) -> Result<String, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let head = repo.head().map_err(|e| format!("读取 HEAD 失败：{e}"))?;
    let branch_name = head.shorthand().unwrap_or("main").to_string();
    push_to(path, remote, &branch_name, &branch_name)
}

/// 把画布源码里尚未落盘的提交补写到磁盘仓库。
/// 画布模式下用户点「提交」只改源码（@commit 行），磁盘仓库没有对应提交；
/// 在 push 前调用本函数，把这些提交真实 commit 到当前分支，push 才有内容。
/// 返回补写的提交数；若画布与磁盘历史对不上（分叉/改写），返回错误让 UI 提示。
/// 记录已重放的手工事件数，路径 <git_dir>/markd_synced_events。
fn synced_events_path(repo: &Repository) -> std::path::PathBuf {
    repo.path().join("markd_synced_events")
}

fn read_synced_events(repo: &Repository) -> usize {
    std::fs::read_to_string(synced_events_path(repo))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

fn write_synced_events(repo: &Repository, count: usize) -> Result<(), String> {
    std::fs::write(synced_events_path(repo), count.to_string())
        .map_err(|e| format!("记录同步状态失败：{e}"))
}

/// 画布里的一条手工事件（按源码顺序）。
#[derive(Clone, Debug)]
enum CanvasEvent {
    Branch(String),
    Checkout(String),
    Commit(String),
}

/// 从源码提取手工事件：branch / checkout / commit（只取画布手工语法，
/// 不含 @commit 等仓库真实数据）。分支创建后 parse 会隐式 checkout，
/// 所以 branch 事件也要触发磁盘切换。
fn canvas_events(source: &str) -> Vec<CanvasEvent> {
    let mut out = Vec::new();
    for line in source.lines() {
        let t = line.trim();
        let lower = t.to_lowercase();
        if let Some(rest) = lower.strip_prefix("branch ") {
            let name = rest.split_whitespace().next().unwrap_or("").to_string();
            if !name.is_empty() {
                out.push(CanvasEvent::Branch(name));
            }
        } else if let Some(rest) = lower.strip_prefix("checkout ") {
            let name = rest.split_whitespace().next().unwrap_or("").to_string();
            if !name.is_empty() {
                out.push(CanvasEvent::Checkout(name));
            }
        } else if lower.starts_with("commit") {
            // 手工提交格式 commit message|author|time|id，落盘只需要 message。
            let raw = t[6..].trim().trim_matches('"');
            let msg = raw.split('|').next().unwrap_or("").trim().to_string();
            if !msg.is_empty() {
                out.push(CanvasEvent::Commit(msg));
            }
        }
    }
    out
}

/// 把画布源码里尚未落盘的手工事件重放到磁盘仓库：
/// branch → 创建并切换本地分支；checkout → 切换；commit → 真实提交。
/// 这样画布上创建的分支才会真实存在于磁盘，push 后不会"消失"。
/// 返回重放的事件数。
pub fn sync_pending_commits(path: &Path, source: &str) -> Result<usize, String> {
    let events = canvas_events(source);
    if events.is_empty() {
        return Ok(0);
    }
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    // 磁盘 HEAD 链的提交数：画布 reload 后，源码里的 @commit 行数会追上它。
    let disk_count = repo
        .head()
        .ok()
        .and_then(|h| h.peel_to_commit().ok())
        .and_then(|c| {
            let mut w = repo.revwalk().ok()?;
            w.push(c.id()).ok()?;
            Some(w.count())
        })
        .unwrap_or(0);
    let real_commit_lines = source
        .lines()
        .filter(|l| l.trim_start().starts_with("@commit "))
        .count();
    // 画布已 reload：真实 @commit 覆盖磁盘提交，手工事件是新一轮，sidecar 作废。
    let canvas_reloaded = real_commit_lines >= disk_count && disk_count > 0;
    let synced = if canvas_reloaded {
        0
    } else {
        read_synced_events(&repo)
    };
    if synced >= events.len() {
        return Ok(0);
    }
    let mut replayed = 0usize;
    for event in events.iter().skip(synced) {
        match event {
            CanvasEvent::Branch(name) => {
                create_and_checkout_branch(path, name)?;
            }
            CanvasEvent::Checkout(name) => {
                checkout_branch(path, name)?;
            }
            CanvasEvent::Commit(msg) => {
                commit_to_repo(path, msg)?;
            }
        }
        replayed += 1;
    }
    write_synced_events(&repo, synced + replayed)?;
    Ok(replayed)
}

/// 在磁盘仓库创建本地分支（若不存在），基于当前 HEAD，并切换过去。
pub fn create_and_checkout_branch(path: &Path, name: &str) -> Result<String, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let name = name.trim();
    if name.is_empty() {
        return Err("分支名不能为空".to_string());
    }
    let ref_name = format!("refs/heads/{name}");
    let target = repo.head().and_then(|h| h.peel_to_commit()).ok();
    if repo.find_reference(&ref_name).is_err() {
        if let Some(commit) = target {
            repo.branch(name, &commit, false)
                .map_err(|e| format!("创建分支「{name}」失败：{e}"))?;
        } else {
            return Ok(format!("分支「{name}」将在首次提交后建立"));
        }
    }
    repo.set_head(&ref_name)
        .map_err(|e| format!("切换到分支「{name}」失败：{e}"))?;
    Ok(format!("已切换到分支「{name}」"))
}

/// 切换到已存在的本地分支。
pub fn checkout_branch(path: &Path, name: &str) -> Result<String, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let ref_name = format!("refs/heads/{name}");
    if repo.find_reference(&ref_name).is_err() {
        return Err(format!("本地分支「{name}」不存在"));
    }
    repo.set_head(&ref_name)
        .map_err(|e| format!("切换到分支「{name}」失败：{e}"))?;
    Ok(format!("已切换到分支「{name}」"))
}

/// 在当前分支创建一个真实的本地提交（空提交，仅用于模拟历史）。
/// 仓库还没有提交（unborn HEAD）时也能工作：HEAD 指向的分支会被建立。
pub fn commit_to_repo(path: &Path, message: &str) -> Result<String, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let msg = message.trim();
    if msg.is_empty() {
        return Err("提交说明不能为空".to_string());
    }
    // 作者信息优先用仓库配置，回退到默认值。
    let sig = repo.signature().unwrap_or_else(|_| {
        git2::Signature::now("Markd 用户", "markd@example.com")
            .unwrap_or_else(|_| git2::Signature::now("Git User", "git@example.com").unwrap())
    });
    let tree_id = repo
        .index()
        .and_then(|mut i| i.write_tree())
        .map_err(|e| format!("写树失败：{e}"))?;
    let tree = repo
        .find_tree(tree_id)
        .map_err(|e| format!("读树失败：{e}"))?;
    let parents = match repo.head() {
        Ok(head) => match head.peel_to_commit() {
            Ok(c) => vec![c],
            Err(_) => Vec::new(),
        },
        Err(_) => Vec::new(),
    };
    let parent_refs: Vec<&git2::Commit> = parents.iter().collect();
    let oid = repo
        .commit(Some("HEAD"), &sig, &sig, msg, &tree, &parent_refs)
        .map_err(|e| format!("提交失败：{e}"))?;
    Ok(format!("已提交 {} {}", &oid.to_string()[..7], msg))
}

/// git clone：克隆 URL 到指定目录。
pub fn clone(source: &str, into: &Path) -> Result<String, String> {
    let source = source.trim();
    if source.is_empty() {
        return Err("仓库地址不能为空".to_string());
    }
    // 本地路径（含 ~）转成绝对路径；git2 对本地路径 clone 也要求目标不存在或为空。
    let source_url = {
        let p = std::path::Path::new(source);
        let expanded = if let Some(rest) = source.strip_prefix("~/") {
            std::env::var_os("HOME")
                .map(|h| std::path::PathBuf::from(h).join(rest))
                .unwrap_or_else(|| p.to_path_buf())
        } else {
            p.to_path_buf()
        };
        if expanded.exists() {
            let abs = if expanded.is_absolute() {
                expanded
            } else {
                std::env::current_dir()
                    .map_err(|e| format!("读取当前目录失败：{e}"))?
                    .join(&expanded)
            };
            // 本地路径优先用绝对路径，避免相对路径在不同工作目录下解析不一致。
            abs.to_string_lossy().to_string()
        } else {
            source.to_string()
        }
    };
    if into.exists() {
        let empty = std::fs::read_dir(into)
            .map(|mut d| d.next().is_none())
            .unwrap_or(false);
        if !empty {
            return Err(format!(
                "目标目录「{}」已存在且不为空，请换一个空目录",
                into.display()
            ));
        }
    } else {
        std::fs::create_dir_all(into).map_err(|e| format!("创建目标目录失败：{e}"))?;
    }
    let repo = Repository::clone(&source_url, into).map_err(|e| format!("clone 失败：{e}"))?;
    // 远程 HEAD 指向不存在的分支时 clone 不会建本地分支，补建以便本地+远程并列显示。
    let created = ensure_local_branches(&repo).unwrap_or_default();
    let count = repo
        .revwalk()
        .and_then(|mut w| {
            w.push_head()?;
            Ok(w.count())
        })
        .unwrap_or(0);
    let branch_note = if created.is_empty() {
        String::new()
    } else {
        format!("，已建立本地分支：{}", created.join("、"))
    };
    Ok(format!(
        "已克隆到 {}（{count} 个提交{branch_note}）",
        into.display()
    ))
}

/// 列出所有远程及其 URL。
pub fn list_remotes(path: &Path) -> Result<Vec<RemoteInfo>, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let names = repo.remotes().map_err(|e| format!("读取远程失败：{e}"))?;
    let mut out = Vec::new();
    for name in names.iter().flatten() {
        if let Ok(r) = repo.find_remote(name) {
            out.push(RemoteInfo {
                name: name.to_string(),
                url: r.url().unwrap_or("").to_string(),
            });
        }
    }
    Ok(out)
}

/// 添加远程（git remote add）。
pub fn add_remote(path: &Path, name: &str, url: &str) -> Result<String, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    // 已存在同名远程时更新 URL，而不是报错。
    if repo.find_remote(name).is_ok() {
        repo.remote_set_url(name, url)
            .map_err(|e| format!("更新远程地址失败：{e}"))?;
    } else {
        repo.remote(name, url)
            .map_err(|e| format!("添加远程失败：{e}"))?;
    }
    // 关联后立即 fetch：让 refs/remotes/* 出现，画布才能显示远程分支名称。
    // fetch 失败（如远程不可达）不影响关联本身，只提示，不回滚。
    let mut handle = repo
        .find_remote(name)
        .map_err(|e| format!("找不到远程「{name}」：{e}"))?;
    let mut opts = FetchOptions::new();
    opts.remote_callbacks(callbacks());
    let fetch_note = match handle.fetch(&[] as &[&str], Some(&mut opts), None) {
        Ok(_) => {
            record_fetch(&repo);
            // 本地当前分支若是 unborn（刚 init 还没提交），指向远程同名分支，
            // 建立共同祖先。否则后续画布提交落盘会形成与远程无关的独立历史，
            // push 时变成无共同祖先的分叉，既不能快进也看不出"落后"。
            let adopted = adopt_remote_head(&repo, name);
            let n = remote_refs(&repo).len();
            let adopt_note = match adopted {
                Some(branch) => format!("，本地 {branch} 已基于远程同名分支"),
                None => String::new(),
            };
            format!("，已拉取远程引用（{n} 个分支）{adopt_note}")
        }
        Err(e) => format!("（关联成功，但拉取失败：{e}）"),
    };
    Ok(format!("已关联远程 {name} → {url}{fetch_note}"))
}

/// 本地 HEAD 分支若 unborn（refs/heads/<branch> 不存在）且远程有同名分支，
/// 创建本地分支指向远程提交（建立共同祖先）。返回被建立的分支名。
fn adopt_remote_head(repo: &Repository, remote: &str) -> Option<String> {
    // unborn HEAD 时 repo.head() 会失败（没有目标 commit），
    // 所以要直接读 HEAD 符号引用拿分支名。
    let head_ref = repo.find_reference("HEAD").ok()?;
    let head_target = head_ref.symbolic_target()?;
    let branch = head_target.strip_prefix("refs/heads/")?.to_string();
    let local_ref = format!("refs/heads/{branch}");
    if repo.find_reference(&local_ref).is_ok() {
        return None; // 本地分支已有提交，不动
    }
    let remote_ref = format!("refs/remotes/{remote}/{branch}");
    let target = repo
        .find_reference(&remote_ref)
        .ok()?
        .peel_to_commit()
        .ok()?;
    repo.reference(
        &local_ref,
        target.id(),
        false,
        "基于远程同名分支建立本地分支",
    )
    .ok()?;
    Some(branch)
}

/// 空仓库（本地+远程都还没提交）的画布源码：
/// 用一个虚拟的"初始化仓库"节点同时挂本地与远程标记，
/// 让用户一眼看出两端已就位并关联。
pub fn empty_repo_source(local_branch: &str, remote: &str, remote_branch: &str) -> String {
    let local = if local_branch.trim().is_empty() {
        "main"
    } else {
        local_branch.trim()
    };
    let remote_ref = format!("{remote}/{remote_branch}");
    format!("commit 初始化仓库\n@branch {local} edit0\n@branch {remote_ref} edit0")
}

/// 在指定目录初始化一个裸仓库（git init --bare），作为远程仓库。
/// 目录不存在则创建；已存在且非空或已是仓库则报错，避免误覆盖。
/// HEAD 指向 main，与本地默认分支一致。
pub fn init_bare_repo(dir: &Path) -> Result<String, String> {
    let path = if dir.is_absolute() {
        dir.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("读取当前目录失败：{e}"))?
            .join(dir)
    };
    if path.exists() {
        let empty = std::fs::read_dir(&path)
            .map(|mut d| d.next().is_none())
            .unwrap_or(false);
        if !empty {
            return Err(format!(
                "目录「{}」非空，不能初始化远程仓库",
                path.display()
            ));
        }
    } else {
        std::fs::create_dir_all(&path).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    let repo = Repository::init_bare(&path).map_err(|e| format!("初始化远程仓库失败：{e}"))?;
    let _ = repo.set_head("refs/heads/main");
    Ok(format!(
        "已初始化远程仓库（裸仓库）：{}（默认分支 main）",
        path.display()
    ))
}

/// 在指定目录初始化一个真实的本地 Git 仓库（git init）。
/// 目录不存在则创建；已是仓库则直接复用（幂等）。
pub fn init_repo(dir: &Path) -> Result<String, String> {
    let path = if dir.is_absolute() {
        dir.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("读取当前目录失败：{e}"))?
            .join(dir)
    };
    if !path.exists() {
        std::fs::create_dir_all(&path).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    match Repository::open(&path) {
        Ok(_) => Ok(format!("目录「{}」已是 Git 仓库", path.display())),
        Err(_) => {
            let repo = Repository::init(&path).map_err(|e| format!("初始化仓库失败：{e}"))?;
            // 统一用 main 作为默认分支，与主流远程默认分支一致，
            // 否则本地 master 与远程 main 对不上，push/fetch 看起来"没反应"。
            let _ = repo.set_head("refs/heads/main");
            Ok(format!(
                "已初始化本地仓库：{}（默认分支 main）",
                path.display()
            ))
        }
    }
}

/// 确保拉取下来的仓库有本地分支，与远程跟踪分支并列显示。
/// 远程 HEAD 指向不存在的分支时，clone 只会有远程引用而没有本地分支，
/// 导致图上只有 origin/main 没有 main。这里为每个远程跟踪分支补建同名
/// 本地分支，并把 HEAD 指向 main/master。返回新建的本地分支名。
pub fn ensure_local_branches(repo: &Repository) -> Result<Vec<String>, String> {
    let remote_refs = remote_refs(repo);
    if remote_refs.is_empty() {
        return Ok(Vec::new());
    }
    let mut created = Vec::new();
    for (_, short, oid) in &remote_refs {
        let local_name = short
            .strip_prefix("origin/")
            .or_else(|| short.strip_prefix("upstream/"))
            .unwrap_or(short);
        if local_name.is_empty() || local_name == "HEAD" {
            continue;
        }
        // 本地已有同名且指向有效提交的分支就不动（不覆盖用户分支）。
        if let Ok(b) = repo.find_branch(local_name, git2::BranchType::Local)
            && b.get().target().is_some()
        {
            continue;
        }
        if let Ok(commit) = repo.find_commit(*oid) {
            if repo.branch(local_name, &commit, false).is_ok() {
                created.push(local_name.to_string());
            }
        }
    }
    // 修掉指向不存在提交的空壳本地分支（远程 HEAD 损坏时 clone 会留下）。
    if let Ok(branches) = repo.branches(Some(git2::BranchType::Local)) {
        let broken: Vec<String> = branches
            .flatten()
            .filter_map(|(b, _)| {
                let name = b.name().ok().flatten().unwrap_or("").to_string();
                if !name.is_empty() && b.get().target().is_none() {
                    Some(name)
                } else {
                    None
                }
            })
            .collect();
        for name in broken {
            if let Ok(mut b) = repo.find_branch(&name, git2::BranchType::Local) {
                let _ = b.delete();
            }
        }
    }
    // HEAD 指向 main / master（优先 main）。
    for name in ["main", "master"] {
        if repo.find_reference(&format!("refs/heads/{name}")).is_ok() {
            let _ = repo.set_head(&format!("refs/heads/{name}"));
            break;
        }
    }
    Ok(created)
}

/// 关联远程并拉取：目标不是仓库则 clone（下载全部内容），
/// 已是仓库则添加 remote + fetch。返回操作摘要。
pub fn link_and_pull(source: &str, local: &Path, name: &str) -> Result<String, String> {
    let source = source.trim();
    if source.is_empty() {
        return Err("远程地址不能为空".to_string());
    }
    let is_repo = local.join(".git").exists() || Repository::discover(local).is_ok();
    if !is_repo {
        // 目标不是仓库：直接把它当 clone 源，下载远程全部内容到本地。
        let msg = clone(source, local)?;
        return Ok(format!("已从远程下载到本地：{msg}"));
    }
    // 已是仓库：添加/更新远程引用后 fetch。
    let repo = Repository::discover(local).map_err(|e| format!("打不开仓库：{e}"))?;
    if repo.find_remote(name).is_err() {
        repo.remote(name, source)
            .map_err(|e| format!("添加远程失败：{e}"))?;
    }
    let mut handle = repo
        .find_remote(name)
        .map_err(|e| format!("找不到远程「{name}」：{e}"))?;
    let mut opts = FetchOptions::new();
    opts.remote_callbacks(callbacks());
    handle
        .fetch(&[] as &[&str], Some(&mut opts), None)
        .map_err(|e| format!("fetch 失败：{e}"))?;
    record_fetch(&repo);
    let created = ensure_local_branches(&repo).unwrap_or_default();
    let note = if created.is_empty() {
        String::new()
    } else {
        format!("，已建立本地分支：{}", created.join("、"))
    };
    Ok(format!("已关联远程 {name} 并 fetch：{source}{note}"))
}

/// 计算每条本地分支相对远程跟踪分支的 ahead/behind。
pub fn track_statuses(path: &Path, remote: &str) -> Result<Vec<TrackStatus>, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let mut out = Vec::new();
    let branches = repo
        .branches(Some(git2::BranchType::Local))
        .map_err(|e| format!("读取分支失败：{e}"))?;
    for item in branches {
        let (branch, _) = item.map_err(|e| format!("读取分支失败：{e}"))?;
        let name = branch.name().ok().flatten().unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        let Some(local_oid) = branch.get().target() else {
            continue;
        };
        let remote_name = format!("{remote}/{name}");
        let remote_oid = repo
            .find_reference(&format!("refs/remotes/{remote_name}"))
            .ok()
            .and_then(|r| r.target());
        let (ahead, behind) = match remote_oid {
            Some(oid) => repo.graph_ahead_behind(local_oid, oid).unwrap_or((0, 0)),
            None => (0, 0),
        };
        out.push(TrackStatus {
            local: name,
            remote: remote_name,
            ahead,
            behind,
            local_oid,
            remote_oid,
        });
    }
    Ok(out)
}

/// 读取远程跟踪分支的引用列表，给 load_repo_filtered 用。
/// 返回 (完整引用名 refs/remotes/origin/main, 短名 origin/main, oid)。
pub fn remote_refs(repo: &Repository) -> Vec<(String, String, git2::Oid)> {
    let mut out = Vec::new();
    let Ok(refs) = repo.references() else {
        return out;
    };
    for r in refs.flatten() {
        let Some(name) = r.name() else {
            continue;
        };
        if !name.starts_with("refs/remotes/") || name.ends_with("/HEAD") {
            continue; // origin/HEAD 是符号引用，不渲染成独立节点
        }
        if let Some(oid) = r.target() {
            let short = name.trim_start_matches("refs/remotes/").to_string();
            out.push((name.to_string(), short, oid));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_refs_are_collectable_and_skip_symbolic_head() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let repo = Repository::discover(dir).expect("workspace 应是 git 仓库");
        let refs = remote_refs(&repo);
        assert!(
            refs.iter().all(|(full, _, _)| !full.ends_with("/HEAD")),
            "符号引用 origin/HEAD 不应出现在结果里"
        );
        assert!(
            refs.iter()
                .all(|(_, short, _)| short.starts_with("origin/")),
            "短名应保留 origin/ 前缀"
        );
    }

    #[test]
    fn list_remotes_on_workspace() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let remotes = list_remotes(dir).expect("应能读取远程");
        assert!(
            remotes.iter().any(|r| r.name == "origin"),
            "workspace 应有 origin 远程：{remotes:?}"
        );
    }
}

/// 把上次 fetch 时间格式化成界面文字。
pub fn last_fetch_label(path: &Path) -> String {
    let Ok(repo) = Repository::discover(path) else {
        return "未导入仓库".to_string();
    };
    match last_fetch(&repo) {
        Some(ts) => {
            let ago = now_secs() - ts;
            if ago < 60 {
                format!("上次 fetch：{ago} 秒前")
            } else if ago < 3600 {
                format!("上次 fetch：{} 分钟前", ago / 60)
            } else if ago < 86400 {
                format!("上次 fetch：{} 小时前", ago / 3600)
            } else {
                format!("上次 fetch：{} 天前", ago / 86400)
            }
        }
        None => "从未 fetch（数据来自本地仓库）".to_string(),
    }
}

#[cfg(test)]
mod clone_tests {
    use super::*;

    /// 本地路径 clone + 目标目录校验：空源报错、非空目标给清晰提示而非卡住。
    #[test]
    fn clone_local_path_and_target_validation() {
        let src = "/Users/whboy/Desktop/testgitgraph-origin.git";
        if !std::path::Path::new(src).exists() {
            return; // 测试仓库不在时跳过（CI 环境）
        }
        let dst = std::path::Path::new("/tmp/markd_clone_test");
        let _ = std::fs::remove_dir_all(dst);
        assert!(clone("", dst).is_err(), "空源应报错");
        let r = clone(src, dst);
        assert!(r.is_ok(), "本地路径 clone 应成功：{r:?}");
        assert!(dst.join(".git").exists());
        let r2 = clone(src, dst);
        assert!(r2.is_err());
        assert!(r2.unwrap_err().contains("不为空"), "非空目标应给清晰错误");
        let _ = std::fs::remove_dir_all(dst);
    }
}

#[cfg(test)]
mod link_pull_tests {
    use super::*;

    /// 用户场景：Git Init 后的空画布，填远程地址 + 本地目录，
    /// 「关联并拉取」应把远程内容下载到本地，并能读到提交与远程引用。
    #[test]
    fn link_pull_downloads_remote_content() {
        let src = "/Users/whboy/Desktop/testgitgraph-origin.git";
        if !std::path::Path::new(src).exists() {
            return;
        }
        let dst = std::path::Path::new("/tmp/markd_link_pull_test");
        let _ = std::fs::remove_dir_all(dst);

        let msg = link_and_pull(src, dst, "origin").expect("应能关联并拉取");
        assert!(msg.contains("下载"), "新目录应走 clone 分支：{msg}");
        assert!(dst.join(".git").exists());

        // 拉取后图里应有远程跟踪分支（裸仓库推送过来的分支）。
        let repo = Repository::discover(dst).unwrap();
        let refs = remote_refs(&repo);
        assert!(!refs.is_empty(), "拉取后应有远程跟踪分支");

        // 对已存在的仓库再次关联：走 add remote + fetch 分支。
        let msg2 = link_and_pull(src, dst, "origin").expect("再次关联应成功");
        assert!(msg2.contains("fetch"), "已有仓库应走 fetch：{msg2}");
        assert!(last_fetch(&repo).is_some(), "fetch 后应记录时间");

        let _ = std::fs::remove_dir_all(dst);
    }
}

#[cfg(test)]
mod init_repo_tests {
    use super::*;

    /// Git Init 弹窗的核心：在输入目录创建真实仓库，可重复调用（幂等）。
    #[test]
    fn init_repo_creates_and_reuses_repository() {
        let dir = std::path::Path::new("/tmp/markd_init_repo_test");
        let _ = std::fs::remove_dir_all(dir);
        let msg = init_repo(dir).expect("应能初始化");
        assert!(msg.contains("已初始化"), "{msg}");
        assert!(dir.join(".git").exists());
        let msg2 = init_repo(dir).expect("重复初始化应幂等");
        assert!(msg2.contains("已是"), "{msg2}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 完整用户流程：init 空仓库 → 关联远程 → fetch → 读到远程分支。
    #[test]
    fn init_then_link_and_pull() {
        let src = "/Users/whboy/Desktop/testgitgraph-origin.git";
        if !std::path::Path::new(src).exists() {
            return;
        }
        let local = std::path::Path::new("/tmp/markd_init_then_pull_test");
        let _ = std::fs::remove_dir_all(local);
        init_repo(local).unwrap();
        let msg = link_and_pull(src, local, "origin").expect("应能关联并拉取");
        assert!(msg.contains("fetch"), "{msg}");
        let repo = Repository::discover(local).unwrap();
        assert!(!remote_refs(&repo).is_empty(), "fetch 后应有远程跟踪分支");
        let _ = std::fs::remove_dir_all(local);
    }
}

#[cfg(test)]
mod local_branch_restore_tests {
    use super::*;

    /// 远程 HEAD 指向不存在的分支时，clone 后应自动补建本地分支，
    /// 让图上同时显示本地 main 和远程 origin/main。
    #[test]
    fn clone_from_broken_head_restores_local_branch() {
        let src = std::path::Path::new("/tmp/markd_broken_head.git");
        let work = std::path::Path::new("/tmp/markd_broken_head_work");
        let _ = std::fs::remove_dir_all(src);
        let _ = std::fs::remove_dir_all(work);

        // 建一个只有 main 分支、HEAD 却指向 master 的裸仓库（模拟用户遇到的情况）。
        let seed = std::path::Path::new("/tmp/markd_broken_seed");
        let _ = std::fs::remove_dir_all(seed);
        {
            let repo = Repository::init(seed).unwrap();
            let sig = git2::Signature::now("t", "t@t").unwrap();
            let tree_id = repo.index().map(|mut i| i.write_tree().unwrap()).unwrap();
            let tree = repo.find_tree(tree_id).unwrap();
            let commit = repo
                .commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
                .unwrap();
            repo.branch("main", &repo.find_commit(commit).unwrap(), false)
                .unwrap();
        }
        std::process::Command::new("git")
            .args(["clone", "--bare", "-q"])
            .arg(seed)
            .arg(src)
            .status()
            .ok();
        // 制造损坏的 HEAD。
        std::fs::write(src.join("HEAD"), "ref: refs/heads/master\n").unwrap();

        let msg = clone(src.to_str().unwrap(), work).expect("clone 应成功");
        assert!(msg.contains("已建立本地分支"), "应补建本地分支：{msg}");
        let cloned = Repository::discover(work).unwrap();
        let branches: Vec<String> = cloned
            .branches(Some(git2::BranchType::Local))
            .unwrap()
            .filter_map(|b| {
                b.ok()
                    .and_then(|(b, _)| b.name().ok().flatten().map(|s| s.to_string()))
            })
            .collect();
        assert!(
            branches.iter().any(|b| b == "main"),
            "应有本地 main：{branches:?}"
        );
        assert!(!remote_refs(&cloned).is_empty(), "应保留远程跟踪分支");

        let _ = std::fs::remove_dir_all(src);
        let _ = std::fs::remove_dir_all(work);
        let _ = std::fs::remove_dir_all(seed);
    }
}

#[cfg(test)]
mod commit_push_tests {
    use super::*;

    /// 用户场景：Git Init 建空仓库 → 关联远程 → 在界面提交 → push。
    /// 验证提交真实写入磁盘、push 更新远程、状态恢复同步。
    #[test]
    fn commit_then_push_updates_remote() {
        let root = "/tmp/markd_commit_push_e2e";
        let _ = std::fs::remove_dir_all(root);
        let bare = std::path::Path::new(root).join("origin.git");
        let local = std::path::Path::new(root).join("local");

        let origin_repo = git2::Repository::init_bare(&bare).unwrap();
        let _ = origin_repo.set_head("refs/heads/main");

        init_repo(&local).unwrap();
        let repo = Repository::discover(&local).unwrap();
        let head_ref = repo.find_reference("HEAD").unwrap();
        assert_eq!(head_ref.symbolic_target().unwrap(), "refs/heads/main");
        add_remote(&local, "origin", bare.to_str().unwrap()).unwrap();

        for i in 1..=3 {
            commit_to_repo(&local, &format!("本地提交{i}")).expect("commit");
        }
        let repo = Repository::discover(&local).unwrap();
        let count = repo
            .revwalk()
            .and_then(|mut w| {
                w.push_head()?;
                Ok(w.count())
            })
            .unwrap_or(0);
        assert_eq!(count, 3, "本地应有3个提交");

        push(&local, "origin").expect("push");
        let origin_repo = Repository::open_bare(&bare).unwrap();
        let remote_count = origin_repo
            .find_reference("refs/heads/main")
            .and_then(|r| r.peel_to_commit())
            .map(|c| c.id())
            .ok()
            .and_then(|oid| {
                let mut w = origin_repo.revwalk().ok()?;
                w.push(oid).ok()?;
                Some(w.count())
            })
            .unwrap_or(0);
        assert_eq!(remote_count, 3, "远程应收到3个提交");

        let st = track_statuses(&local, "origin").unwrap();
        assert!(
            st.iter()
                .any(|s| s.local == "main" && s.ahead == 0 && s.behind == 0)
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod canvas_sync_tests {
    use super::*;

    /// 画布模式提交的 commit 只在源码里；push 前应先补写到磁盘，
    /// 否则推空仓库、画布也不刷新。验证补写、push 与幂等。
    #[test]
    fn canvas_commits_sync_on_push() {
        let root = "/tmp/markd_canvas_push_e2e";
        let _ = std::fs::remove_dir_all(root);
        let bare = std::path::Path::new(root).join("origin.git");
        let local = std::path::Path::new(root).join("local");
        let origin_repo = git2::Repository::init_bare(&bare).unwrap();
        let _ = origin_repo.set_head("refs/heads/main");
        init_repo(&local).unwrap();
        add_remote(&local, "origin", bare.to_str().unwrap()).unwrap();

        let source = "commit 初始化仓库\ncommit 画布提交一\ncommit 画布提交二\ncommit 画布提交三";
        let n = sync_pending_commits(&local, source).expect("sync");
        assert_eq!(n, 4, "应补写4个提交");
        let repo = Repository::discover(&local).unwrap();
        let count = repo
            .revwalk()
            .and_then(|mut w| {
                w.push_head()?;
                Ok(w.count())
            })
            .unwrap_or(0);
        assert_eq!(count, 4);

        push(&local, "origin").expect("push");
        let origin_repo = Repository::open_bare(&bare).unwrap();
        let remote_count = origin_repo
            .find_reference("refs/heads/main")
            .and_then(|r| r.peel_to_commit())
            .map(|c| c.id())
            .ok()
            .and_then(|oid| {
                let mut w = origin_repo.revwalk().ok()?;
                w.push(oid).ok()?;
                Some(w.count())
            })
            .unwrap_or(0);
        assert_eq!(remote_count, 4, "远程应收到4个提交");

        // 再次同步应幂等
        assert_eq!(sync_pending_commits(&local, source).unwrap(), 0);
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod add_remote_tests {
    use super::*;

    /// 关联远程后应自动 fetch，让远程引用出现在画布（否则用户看不到关联效果）。
    #[test]
    fn add_remote_fetches_and_graph_shows_remote() {
        let src = "/Users/whboy/temp_test/model/remote";
        if !std::path::Path::new(src).exists() {
            return;
        }
        let root = "/tmp/markd_addremote_e2e";
        let _ = std::fs::remove_dir_all(root);
        let local = std::path::Path::new(root).join("local");
        init_repo(&local).unwrap();

        let msg = add_remote(&local, "origin", src).expect("add_remote");
        assert!(msg.contains("已拉取远程引用"), "应自动 fetch：{msg}");
        assert!(!remote_refs(&Repository::discover(&local).unwrap()).is_empty());

        // 有提交与空仓库两种情况下，画布都应包含远程分支名
        for dir in [&local, std::path::Path::new(root).join("empty").as_path()] {
            if dir != &local {
                init_repo(dir).unwrap();
                add_remote(dir, "origin", src).unwrap();
            }
            let g = crate::load_repo(dir, 200).unwrap();
            let remote_names: Vec<&str> = g
                .refs
                .iter()
                .filter(|r| r.is_remote)
                .map(|r| r.name.as_str())
                .collect();
            assert!(
                remote_names.iter().any(|n| n.contains("origin/main")),
                "画布应显示 origin/main：{remote_names:?}"
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod mixed_sync_tests {
    use super::*;

    /// 用户截图的场景：画布里既有仓库真实提交（含远程分支引用），
    /// 又有手工画的 editN 提交。同步时只能落盘 editN，不能被真实提交干扰。
    #[test]
    fn sync_only_edit_commits_with_remote_refs_present() {
        let root = "/tmp/markd_mixed_sync_e2e";
        let _ = std::fs::remove_dir_all(root);
        let bare = std::path::Path::new(root).join("origin.git");
        let local = std::path::Path::new(root).join("local");
        let seed = std::path::Path::new(root).join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        {
            let sr = Repository::init(&seed).unwrap();
            let sig = git2::Signature::now("t", "t@t").unwrap();
            let tid = sr.index().map(|mut i| i.write_tree().unwrap()).unwrap();
            let tree = sr.find_tree(tid).unwrap();
            let c1 = sr
                .commit(Some("HEAD"), &sig, &sig, "真实提交A", &tree, &[])
                .unwrap();
            sr.branch("main", &sr.find_commit(c1).unwrap(), false)
                .unwrap();
        }
        std::process::Command::new("git")
            .args(["clone", "--bare", "-q"])
            .arg(&seed)
            .arg(&bare)
            .status()
            .ok();
        let _ = git2::Repository::open_bare(&bare)
            .unwrap()
            .set_head("refs/heads/main");
        clone(bare.to_str().unwrap(), &local).unwrap();

        // 画布源码：真实 @commit + 远程分支 ref（带 ahead/behind）+ 3 个手工提交
        let source = "@commit 1ee5689|t|time|真实提交A\n@branch main 1ee5689\n@branch origin/main 1ee5689 8 4\ncommit 新提交1\ncommit 新提交2\ncommit 新提交3";
        assert_eq!(sync_pending_commits(&local, source).unwrap(), 3);
        let repo = Repository::discover(&local).unwrap();
        let count = repo
            .revwalk()
            .and_then(|mut w| {
                w.push_head()?;
                Ok(w.count())
            })
            .unwrap_or(0);
        assert_eq!(count, 4, "1 真实 + 3 手工 = 4");
        assert_eq!(sync_pending_commits(&local, source).unwrap(), 0, "应幂等");
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod push_behind_tests {
    use super::*;

    /// 本地落后远程时 push 应给出清晰提示（而非静默失败）。
    #[test]
    fn push_when_behind_gives_clear_hint() {
        let root = "/tmp/markd_push_behind_e2e";
        let _ = std::fs::remove_dir_all(root);
        let bare = std::path::Path::new(root).join("origin.git");
        let a = std::path::Path::new(root).join("a");
        let b = std::path::Path::new(root).join("b");
        let seed = std::path::Path::new(root).join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        {
            let sr = Repository::init(&seed).unwrap();
            let sig = git2::Signature::now("t", "t@t").unwrap();
            let tid = sr.index().map(|mut i| i.write_tree().unwrap()).unwrap();
            let tree = sr.find_tree(tid).unwrap();
            let c = sr
                .commit(Some("HEAD"), &sig, &sig, "base", &tree, &[])
                .unwrap();
            sr.branch("main", &sr.find_commit(c).unwrap(), false)
                .unwrap();
        }
        std::process::Command::new("git")
            .args(["clone", "--bare", "-q"])
            .arg(&seed)
            .arg(&bare)
            .status()
            .ok();
        let _ = git2::Repository::open_bare(&bare)
            .unwrap()
            .set_head("refs/heads/main");
        clone(bare.to_str().unwrap(), &a).unwrap();
        clone(bare.to_str().unwrap(), &b).unwrap();
        commit_to_repo(&b, "远程新提交").unwrap();
        push(&b, "origin").unwrap();
        fetch(&a, "origin").unwrap();
        let err = push(&a, "origin").unwrap_err();
        assert!(
            err.contains("落后") && err.contains("pull"),
            "应提示先 pull：{err}"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod adopt_head_tests {
    use super::*;

    /// 用户场景：init 空仓库 → 关联远程 → 画布画提交 → push。
    /// 关联时本地 main 是 unborn，必须指向 origin/main 建立共同祖先，
    /// 否则画布提交落盘后与远程无共同祖先，push 永远被拒。
    #[test]
    fn init_addremote_canvas_push_full_flow() {
        let root = "/tmp/markd_adopt_e2e";
        let _ = std::fs::remove_dir_all(root);
        let bare = std::path::Path::new(root).join("origin.git");
        let local = std::path::Path::new(root).join("local");
        // 造一个带 main 分支的裸仓库（隔离，不碰用户数据）
        let seed = std::path::Path::new(root).join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        {
            let sr = Repository::init(&seed).unwrap();
            let sig = git2::Signature::now("t", "t@t").unwrap();
            let tid = sr.index().map(|mut i| i.write_tree().unwrap()).unwrap();
            let tree = sr.find_tree(tid).unwrap();
            let c = sr
                .commit(Some("HEAD"), &sig, &sig, "远程基础提交", &tree, &[])
                .unwrap();
            sr.branch("main", &sr.find_commit(c).unwrap(), false)
                .unwrap();
        }
        std::process::Command::new("git")
            .args(["clone", "--bare", "-q"])
            .arg(&seed)
            .arg(&bare)
            .status()
            .ok();
        let _ = git2::Repository::open_bare(&bare)
            .unwrap()
            .set_head("refs/heads/main");

        init_repo(&local).unwrap();
        let msg = add_remote(&local, "origin", bare.to_str().unwrap()).unwrap();
        assert!(
            msg.contains("本地 main 已基于远程同名分支"),
            "应建立共同祖先：{msg}"
        );

        let repo = Repository::discover(&local).unwrap();
        let local_main = repo
            .find_reference("refs/heads/main")
            .and_then(|r| r.peel_to_commit())
            .ok();
        let origin_main = repo
            .find_reference("refs/remotes/origin/main")
            .and_then(|r| r.peel_to_commit())
            .ok();
        assert!(local_main.is_some());
        assert_eq!(local_main.unwrap().id(), origin_main.unwrap().id());

        let source = "commit 画布提交一\ncommit 画布提交二";
        assert_eq!(sync_pending_commits(&local, source).unwrap(), 2);
        assert!(push(&local, "origin").is_ok(), "有共同祖先后应能快进 push");
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod init_bare_tests {
    use super::*;

    /// 用户场景：本地 init 空仓库 + 远程 init 裸仓库 → 关联 → 提交同步。
    #[test]
    fn init_local_remote_and_sync() {
        let root = "/tmp/markd_initbare_e2e";
        let _ = std::fs::remove_dir_all(root);
        let local = std::path::Path::new(root).join("local");
        let bare = std::path::Path::new(root).join("remote.git");

        assert!(init_repo(&local).unwrap().contains("默认分支 main"));
        assert!(init_bare_repo(&bare).unwrap().contains("裸仓库"));
        assert!(git2::Repository::open_bare(&bare).is_ok());
        add_remote(&local, "origin", bare.to_str().unwrap()).unwrap();

        // 远程是空的，没有 origin/main 可 adopt，本地 main 保持 unborn
        let repo = Repository::discover(&local).unwrap();
        assert!(repo.head().is_err(), "本地 main 应仍是 unborn");

        let source = "commit 第一次提交\ncommit 第二次提交";
        assert_eq!(sync_pending_commits(&local, source).unwrap(), 2);
        assert!(push(&local, "origin").is_ok());

        let br = Repository::open_bare(&bare).unwrap();
        let cnt = br
            .find_reference("refs/heads/main")
            .and_then(|r| r.peel_to_commit())
            .map(|c| c.id())
            .ok()
            .and_then(|oid| {
                let mut w = br.revwalk().ok()?;
                w.push(oid).ok()?;
                Some(w.count())
            })
            .unwrap_or(0);
        assert_eq!(cnt, 2, "远程应收到2个提交");

        assert!(init_bare_repo(&bare).is_err(), "非空目录应报错");
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod dup_msg_sync_tests {
    use super::*;

    #[test]
    fn duplicate_messages_do_not_skip_sync() {
        let root = "/tmp/markd_dupmsg_e2e";
        let _ = std::fs::remove_dir_all(root);
        let bare = std::path::Path::new(root).join("origin.git");
        let local = std::path::Path::new(root).join("local");
        let seed = std::path::Path::new(root).join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        {
            let sr = Repository::init(&seed).unwrap();
            let sig = git2::Signature::now("t", "t@t").unwrap();
            let tid = sr.index().map(|mut i| i.write_tree().unwrap()).unwrap();
            let tree = sr.find_tree(tid).unwrap();
            let c = sr
                .commit(Some("HEAD"), &sig, &sig, "AAAA", &tree, &[])
                .unwrap();
            sr.branch("main", &sr.find_commit(c).unwrap(), false)
                .unwrap();
        }
        std::process::Command::new("git")
            .args(["clone", "--bare", "-q"])
            .arg(&seed)
            .arg(&bare)
            .status()
            .ok();
        let _ = git2::Repository::open_bare(&bare)
            .unwrap()
            .set_head("refs/heads/main");
        clone(bare.to_str().unwrap(), &local).unwrap();

        // 磁盘 HEAD 已是 "AAAA"；画布上再画两条同名 "AAAA"
        let source = "commit AAAA\ncommit AAAA";
        let n = sync_pending_commits(&local, source).expect("sync");
        let repo = Repository::discover(&local).unwrap();
        let count = repo
            .revwalk()
            .and_then(|mut w| {
                w.push_head()?;
                Ok(w.count())
            })
            .unwrap_or(0);
        assert_eq!(n, 2, "同名提交不能被误判为已同步");
        assert_eq!(count, 3);
        // 幂等：同样源码再同步一次不应重复提交
        assert_eq!(
            sync_pending_commits(&local, source).unwrap(),
            0,
            "重复同步应幂等"
        );
        let repo2 = Repository::discover(&local).unwrap();
        let count2 = repo2
            .revwalk()
            .and_then(|mut w| {
                w.push_head()?;
                Ok(w.count())
            })
            .unwrap_or(0);
        assert_eq!(count2, 3, "幂等后提交数不变");
        // 追加：再加一条同名 AAAA，只同步新增的那条
        let source2 = "commit AAAA\ncommit AAAA\ncommit AAAA";
        assert_eq!(
            sync_pending_commits(&local, source2).unwrap(),
            1,
            "只同步新增1条"
        );
        let repo3 = Repository::discover(&local).unwrap();
        let count3 = repo3
            .revwalk()
            .and_then(|mut w| {
                w.push_head()?;
                Ok(w.count())
            })
            .unwrap_or(0);
        assert_eq!(count3, 4);
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod sync_idempotence_tests {
    use super::*;

    #[test]
    fn after_reload_new_duplicate_commits_are_synced() {
        let root = "/tmp/markd_reload_dup_e2e";
        let _ = std::fs::remove_dir_all(root);
        let bare = std::path::Path::new(root).join("origin.git");
        let local = std::path::Path::new(root).join("local");
        let seed = std::path::Path::new(root).join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        {
            let sr = Repository::init(&seed).unwrap();
            let sig = git2::Signature::now("t", "t@t").unwrap();
            let tid = sr.index().map(|mut i| i.write_tree().unwrap()).unwrap();
            let tree = sr.find_tree(tid).unwrap();
            let c = sr
                .commit(Some("HEAD"), &sig, &sig, "AAAA", &tree, &[])
                .unwrap();
            sr.branch("main", &sr.find_commit(c).unwrap(), false)
                .unwrap();
        }
        std::process::Command::new("git")
            .args(["clone", "--bare", "-q"])
            .arg(&seed)
            .arg(&bare)
            .status()
            .ok();
        let _ = git2::Repository::open_bare(&bare)
            .unwrap()
            .set_head("refs/heads/main");
        clone(bare.to_str().unwrap(), &local).unwrap();

        // 第一次：画2条AAAA并同步（sidecar 记录 [AAAA,AAAA]）
        assert_eq!(
            sync_pending_commits(&local, "commit AAAA\ncommit AAAA").unwrap(),
            2
        );
        // 模拟 reload：源码变成仓库真实提交（editN 消失，换成哈希）
        let reloaded = crate::load_repo(&local, 200).unwrap();
        let reloaded_src = crate::gitgraph_to_source(&reloaded);
        // 用户在新画布上又画2条同名AAAA
        let new_src = format!("{}\ncommit AAAA\ncommit AAAA", reloaded_src);
        let n = sync_pending_commits(&local, &new_src).expect("sync after reload");
        assert_eq!(n, 2, "reload 后新画的同名提交必须同步");
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod repeated_push_tests {
    use super::*;

    #[test]
    fn repeated_push_with_canvas_edits_stays_consistent() {
        let root = "/tmp/markd_repeat_push_e2e";
        let _ = std::fs::remove_dir_all(root);
        let bare = std::path::Path::new(root).join("origin.git");
        let local = std::path::Path::new(root).join("local");
        let seed = std::path::Path::new(root).join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        {
            let sr = Repository::init(&seed).unwrap();
            let sig = git2::Signature::now("t", "t@t").unwrap();
            let tid = sr.index().map(|mut i| i.write_tree().unwrap()).unwrap();
            let tree = sr.find_tree(tid).unwrap();
            let c = sr
                .commit(Some("HEAD"), &sig, &sig, "初始提交", &tree, &[])
                .unwrap();
            sr.branch("main", &sr.find_commit(c).unwrap(), false)
                .unwrap();
        }
        std::process::Command::new("git")
            .args(["clone", "--bare", "-q"])
            .arg(&seed)
            .arg(&bare)
            .status()
            .ok();
        let _ = git2::Repository::open_bare(&bare)
            .unwrap()
            .set_head("refs/heads/main");
        clone(bare.to_str().unwrap(), &local).unwrap();
        // reload 后的画布源码（含真实 @commit）
        let base_src = crate::gitgraph_to_source(&crate::load_repo(&local, 200).unwrap());

        // 场景：领先4个提交（两条同名 AAAA + 两条新提交）
        let src4 = format!(
            "{}\ncommit AAAA\ncommit AAAA\ncommit 新提交\ncommit 新提交",
            base_src
        );
        assert_eq!(sync_pending_commits(&local, &src4).unwrap(), 4);
        assert!(push(&local, "origin").is_ok());
        let br = Repository::open_bare(&bare).unwrap();
        let c1 = br
            .find_reference("refs/heads/main")
            .and_then(|r| r.peel_to_commit())
            .map(|c| {
                let mut w = br.revwalk().unwrap();
                w.push(c.id()).unwrap();
                w.count()
            })
            .unwrap_or(0);
        assert_eq!(c1, 5, "远程应有 1+4=5 个提交");

        // 再次点 push（同源码，画布未 reload）→ 应幂等，不重复提交
        assert_eq!(sync_pending_commits(&local, &src4).unwrap(), 0);
        assert!(push(&local, "origin").is_ok());
        let br = Repository::open_bare(&bare).unwrap();
        let c2 = br
            .find_reference("refs/heads/main")
            .and_then(|r| r.peel_to_commit())
            .map(|c| {
                let mut w = br.revwalk().unwrap();
                w.push(c.id()).unwrap();
                w.count()
            })
            .unwrap_or(0);
        assert_eq!(c2, 5, "重复 push 不应增加提交");

        // reload 画布，再画2个同名提交，再 push
        let base_src2 = crate::gitgraph_to_source(&crate::load_repo(&local, 200).unwrap());
        let src6 = format!("{}\ncommit AAAA\ncommit AAAA", base_src2);
        assert_eq!(sync_pending_commits(&local, &src6).unwrap(), 2);
        assert!(push(&local, "origin").is_ok());
        let br = Repository::open_bare(&bare).unwrap();
        let c3 = br
            .find_reference("refs/heads/main")
            .and_then(|r| r.peel_to_commit())
            .map(|c| {
                let mut w = br.revwalk().unwrap();
                w.push(c.id()).unwrap();
                w.count()
            })
            .unwrap_or(0);
        assert_eq!(c3, 7, "reload 后新画2条应推上去，共7个提交");
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod branch_sync_tests {
    use super::*;

    #[test]
    fn canvas_created_branch_survives_push() {
        let root = "/tmp/markd_branch_sync_e2e";
        let _ = std::fs::remove_dir_all(root);
        let bare = std::path::Path::new(root).join("origin.git");
        let local = std::path::Path::new(root).join("local");
        let seed = std::path::Path::new(root).join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        {
            let sr = Repository::init(&seed).unwrap();
            let sig = git2::Signature::now("t", "t@t").unwrap();
            let tid = sr.index().map(|mut i| i.write_tree().unwrap()).unwrap();
            let tree = sr.find_tree(tid).unwrap();
            let c = sr
                .commit(Some("HEAD"), &sig, &sig, "基础", &tree, &[])
                .unwrap();
            sr.branch("main", &sr.find_commit(c).unwrap(), false)
                .unwrap();
        }
        std::process::Command::new("git")
            .args(["clone", "--bare", "-q"])
            .arg(&seed)
            .arg(&bare)
            .status()
            .ok();
        let _ = git2::Repository::open_bare(&bare)
            .unwrap()
            .set_head("refs/heads/main");
        clone(bare.to_str().unwrap(), &local).unwrap();

        // 画布：在 main 上建 feature 分支并切换，再提交两个
        let src = "branch feature\ncommit 功能一\ncommit 功能二";
        let _n = sync_pending_commits(&local, src).expect("sync");

        // 磁盘上应有 feature 分支，且 HEAD 指向它
        let repo = Repository::discover(&local).unwrap();
        let branches = list_local_branches(&local).unwrap();
        assert!(
            branches.iter().any(|b| b == "feature"),
            "feature 分支应在磁盘存在"
        );
        let head = repo.head().unwrap().shorthand().unwrap().to_string();
        assert_eq!(head, "feature", "HEAD 应在 feature");

        // push feature 到远程
        assert!(push_to(&local, "origin", "feature", "feature").is_ok());
        let br = Repository::open_bare(&bare).unwrap();
        assert!(
            br.find_reference("refs/heads/feature").is_ok(),
            "远程应有 feature"
        );

        // 幂等：再同步一次不应重复
        assert_eq!(sync_pending_commits(&local, src).unwrap(), 0);
        let _ = std::fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod empty_repo_push_tests {
    use super::*;

    #[test]
    fn empty_repo_canvas_source_can_sync_and_push() {
        let root = "/tmp/markd_empty_push_e2e";
        let _ = std::fs::remove_dir_all(root);
        let bare = std::path::Path::new(root).join("origin.git");
        let local = std::path::Path::new(root).join("local");
        init_repo(&local).unwrap();
        init_bare_repo(&bare).unwrap();
        add_remote(&local, "origin", bare.to_str().unwrap()).unwrap();
        // 画布上的双标记空源码 + 用户新画的提交
        let src = format!(
            "{}\ncommit 新提交",
            empty_repo_source("main", "origin", "main")
        );
        let _n = sync_pending_commits(&local, &src).expect("sync");
        // 磁盘 main 应已建立（含初始化仓库 + 新提交）
        let branches = list_local_branches(&local).unwrap();
        assert!(branches.iter().any(|b| b == "main"));
        // push main
        let r = push_to(&local, "origin", "main", "main");
        assert!(r.is_ok());
        let _ = std::fs::remove_dir_all(root);
    }
}
