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
pub fn push(path: &Path, remote: &str) -> Result<String, String> {
    let repo = Repository::discover(path).map_err(|e| format!("找不到 Git 仓库：{e}"))?;
    let head = repo.head().map_err(|e| format!("读取 HEAD 失败：{e}"))?;
    let branch_name = head.shorthand().unwrap_or("main").to_string();
    let refspec = format!("refs/heads/{branch_name}:refs/heads/{branch_name}");
    let mut opts = PushOptions::new();
    opts.remote_callbacks(callbacks());
    let mut handle = repo
        .find_remote(remote)
        .map_err(|e| format!("远程「{remote}」不存在：{e}"))?;
    handle
        .push(&[refspec.as_str()], Some(&mut opts))
        .map_err(|e| format!("push 失败：{e}"))?;
    Ok(format!("已 push {branch_name} → {remote}/{branch_name}"))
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
    let count = repo
        .revwalk()
        .and_then(|mut w| {
            w.push_head()?;
            Ok(w.count())
        })
        .unwrap_or(0);
    Ok(format!("已克隆到 {}（{count} 个提交）", into.display()))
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
    repo.remote(name, url)
        .map_err(|e| format!("添加远程失败：{e}"))?;
    Ok(format!("已添加远程 {name} → {url}"))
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
