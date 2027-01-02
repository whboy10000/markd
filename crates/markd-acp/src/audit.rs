//! 智能体审计日志（P2-D）。
//!
//! 只追加 JSON Lines 到 `~/.markd/agent/audit.jsonl`，权限 0600；单文件约 2 MB
//! 自动轮转并保留 3 个历史文件（`audit.jsonl.1` ~ `.3`）。写入失败返回错误但调用方
//! 应自行忽略，不能影响工具调用本身。日志只保存元数据，禁止写入密钥、环境变量值、
//! 系统提示词、用户完整请求、文档全文或 MCP 返回正文；所有文本字段在落盘前统一脱敏。

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// 审计日志文件名。
pub const AUDIT_FILE_NAME: &str = "audit.jsonl";
/// 单个日志文件的大小上限（2 MB）。
pub const MAX_AUDIT_BYTES: u64 = 2 * 1024 * 1024;
/// 轮转保留的历史文件数量。
pub const KEEP_ROTATED: usize = 3;

/// 默认审计日志路径：`~/.markd/agent/audit.jsonl`。
pub fn default_audit_log_path() -> PathBuf {
    crate::markd_ai::home_dir().join(AUDIT_FILE_NAME)
}

/// 一条审计事件。只存元数据，不存正文/密钥。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct AuditEvent {
    #[serde(default)]
    pub ts: String,
    /// tool_call / permission / proposal / write / shell / mcp / memory / index
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(default)]
    pub result: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_chars: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted_chars: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connector: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

impl AuditEvent {
    pub fn tool(mut self, tool: impl Into<String>) -> Self {
        self.tool = Some(tool.into());
        self
    }
    pub fn action(mut self, action: impl Into<String>) -> Self {
        self.action = Some(action.into());
        self
    }
    pub fn target(mut self, target: impl Into<String>) -> Self {
        self.target = Some(target.into());
        self
    }
    pub fn group_id(mut self, group_id: impl Into<String>) -> Self {
        self.group_id = Some(group_id.into());
        self
    }
    pub fn session_id(mut self, session_id: impl Into<String>) -> Self {
        self.session_id = Some(session_id.into());
        self
    }
    pub fn error(mut self, error: impl Into<String>) -> Self {
        self.error = Some(error.into());
        self
    }
    pub fn command(mut self, command: impl Into<String>) -> Self {
        self.command = Some(command.into());
        self
    }
    pub fn tool_call(self, result: &str) -> Self {
        self.with_kind("tool_call").with_result(result)
    }
    pub fn with_kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = kind.into();
        self
    }
    pub fn with_result(mut self, result: impl Into<String>) -> Self {
        self.result = result.into();
        self
    }
}

/// 创建一条带当前本地时间戳的事件（默认 result=ok）。
pub fn event(kind: &str, result: &str) -> AuditEvent {
    AuditEvent {
        ts: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        kind: kind.to_string(),
        result: result.to_string(),
        ..Default::default()
    }
}

fn has_sensitive_marker(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    [
        "api_key",
        "apikey",
        "api-key",
        "access_key",
        "private_key",
        "secret",
        "password",
        "passwd",
        "authorization",
        "bearer",
        "cookie",
    ]
    .iter()
    .any(|m| lower.contains(m))
        || lower.contains("token")
        || lower.starts_with("sk-")
        || lower.starts_with("ghp_")
        || lower.starts_with("xoxb-")
        || (lower.contains('=') && (lower.contains("key") || lower.contains("auth")))
}

/// 对命令/错误等自由文本做脱敏：去掉换行、裁剪长度、掩码密钥类片段。
pub fn sanitize_text(input: &str, max_chars: usize) -> String {
    let flat: String = input
        .chars()
        .map(|c| {
            if c == '\n' || c == '\r' || c == '\t' {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut out: Vec<String> = Vec::new();
    let mut redact_next = false;
    for raw in flat.split_whitespace() {
        let word = if redact_next {
            redact_next = false;
            "***".to_string()
        } else if has_sensitive_marker(raw) {
            if raw.eq_ignore_ascii_case("bearer") || raw.to_ascii_lowercase() == "authorization" {
                redact_next = true;
                raw.to_string()
            } else if let Some(eq) = raw.find('=') {
                format!("{}=***", &raw[..eq])
            } else if let Some(colon) = raw.find(':') {
                format!("{}:***", &raw[..colon])
            } else {
                "***".to_string()
            }
        } else {
            raw.to_string()
        };
        out.push(word);
    }
    let joined = out.join(" ");
    let count = joined.chars().count();
    if count > max_chars {
        let mut clipped: String = joined.chars().take(max_chars).collect();
        clipped.push('…');
        clipped
    } else {
        joined
    }
}

fn clip_text(input: &str, max_chars: usize) -> String {
    let flat: String = input
        .chars()
        .map(|c| {
            if c == '\n' || c == '\r' || c == '\t' {
                ' '
            } else {
                c
            }
        })
        .collect();
    let count = flat.chars().count();
    if count > max_chars {
        let mut clipped: String = flat.chars().take(max_chars).collect();
        clipped.push('…');
        clipped
    } else {
        flat
    }
}

/// 把绝对路径转为工作区相对路径；无法相对化时仅保留文件名（隐私要求）。
pub fn relative_target(root: Option<&Path>, target: &str) -> String {
    let target = target.trim();
    if target.is_empty() {
        return String::new();
    }
    let path = Path::new(target);
    if let Some(root) = root {
        let root_c = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let cand_c = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Ok(rel) = cand_c.strip_prefix(&root_c) {
            return clip_text(&rel.to_string_lossy().replace('\\', "/"), 240);
        }
        if let Ok(rel) = path.strip_prefix(root) {
            return clip_text(&rel.to_string_lossy().replace('\\', "/"), 240);
        }
    }
    if path.is_absolute() {
        if let Some(name) = path.file_name() {
            return clip_text(&name.to_string_lossy(), 240);
        }
        return "[external]".to_string();
    }
    clip_text(&target.replace('\\', "/"), 240)
}

fn sanitize_event(event: &AuditEvent) -> AuditEvent {
    let clean_str = |s: &Option<String>, max: usize| -> Option<String> {
        s.as_deref()
            .map(|v| sanitize_text(v, max))
            .filter(|v| !v.is_empty() && v != "***")
    };
    AuditEvent {
        ts: if event.ts.trim().is_empty() {
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
        } else {
            sanitize_text(&event.ts, 32)
        },
        kind: sanitize_text(&event.kind, 32),
        session_id: clean_str(&event.session_id, 80),
        agent: clean_str(&event.agent, 80),
        tool: clean_str(&event.tool, 120),
        action: clean_str(&event.action, 80),
        target: event
            .target
            .as_deref()
            .map(|t| {
                let t = t.trim();
                let p = Path::new(t);
                if p.is_absolute() {
                    p.file_name()
                        .map(|n| clip_text(&n.to_string_lossy(), 240))
                        .unwrap_or_else(|| "[external]".to_string())
                } else {
                    clip_text(t, 240)
                }
            })
            .filter(|t| !t.is_empty()),
        group_id: clean_str(&event.group_id, 80),
        result: if event.result.trim().is_empty() {
            "ok".to_string()
        } else {
            sanitize_text(&event.result, 32)
        },
        added_chars: event.added_chars,
        deleted_chars: event.deleted_chars,
        backup_id: clean_str(&event.backup_id, 80),
        error: clean_str(&event.error, 300),
        duration_ms: event.duration_ms,
        decision: clean_str(&event.decision, 80),
        source: clean_str(&event.source, 80),
        command: clean_str(&event.command, 240),
        cwd: clean_str(&event.cwd, 200),
        exit_code: event.exit_code,
        connector: clean_str(&event.connector, 120),
        scope: clean_str(&event.scope, 40),
    }
}

fn rotated_path(path: &Path, index: usize) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| AUDIT_FILE_NAME.to_string());
    path.with_file_name(format!("{name}.{index}"))
}

fn all_log_files(path: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for idx in (1..=KEEP_ROTATED).rev() {
        let p = rotated_path(path, idx);
        if p.is_file() {
            files.push(p);
        }
    }
    if path.is_file() {
        files.push(path.to_path_buf());
    }
    files
}

fn set_private_permissions(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("设置审计日志权限失败：{e}"))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn rotate_if_needed(path: &Path) -> Result<(), String> {
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size < MAX_AUDIT_BYTES {
        return Ok(());
    }
    let oldest = rotated_path(path, KEEP_ROTATED);
    if oldest.exists() {
        let _ = fs::remove_file(&oldest);
    }
    for idx in (1..KEEP_ROTATED).rev() {
        let from = rotated_path(path, idx);
        if from.exists() {
            let to = rotated_path(path, idx + 1);
            let _ = fs::rename(&from, &to);
        }
    }
    if path.exists() {
        let first = rotated_path(path, 1);
        let _ = fs::rename(path, &first);
        let _ = set_private_permissions(&first);
    }
    Ok(())
}

/// 追加一条审计事件。失败返回错误（调用方不应让业务调用因此失败）。
pub fn append_audit_event(path: &Path, event: &AuditEvent) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建审计日志目录失败：{e}"))?;
    }
    rotate_if_needed(path)?;
    let clean = sanitize_event(event);
    let line = serde_json::to_string(&clean).map_err(|e| format!("序列化审计事件失败：{e}"))?;
    let mut opts = OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(path)
        .map_err(|e| format!("打开审计日志失败：{e}"))?;
    let _ = set_private_permissions(path);
    writeln!(file, "{line}").map_err(|e| format!("写入审计日志失败：{e}"))?;
    file.flush().map_err(|e| format!("刷新审计日志失败：{e}"))?;
    Ok(())
}

/// 读取最近 `limit` 条事件（最新在前）；损坏行会被跳过。
pub fn read_recent(path: &Path, limit: usize) -> Vec<AuditEvent> {
    if limit == 0 {
        return Vec::new();
    }
    let mut events = Vec::new();
    for file in all_log_files(path) {
        let Ok(content) = fs::read_to_string(&file) else {
            continue;
        };
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match serde_json::from_str::<AuditEvent>(line) {
                Ok(ev) => events.push(ev),
                Err(_) => continue,
            }
        }
    }
    let skip = events.len().saturating_sub(limit);
    let mut recent: Vec<AuditEvent> = events.into_iter().skip(skip).collect();
    recent.reverse();
    recent
}

/// 清空当前日志与全部轮转历史文件。
pub fn clear_audit(path: &Path) -> Result<(), String> {
    for idx in 1..=KEEP_ROTATED {
        let p = rotated_path(path, idx);
        if p.exists() {
            fs::remove_file(&p).map_err(|e| format!("删除历史审计日志失败：{e}"))?;
        }
    }
    if path.exists() {
        fs::remove_file(path).map_err(|e| format!("清空审计日志失败：{e}"))?;
    }
    Ok(())
}

/// 当前日志文件大小（字节，不含轮转历史）。
pub fn audit_log_size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// 导出当前 JSONL（含轮转历史按时间顺序合并）到目标路径。
pub fn export_audit_jsonl(path: &Path, destination: &Path) -> Result<usize, String> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建导出目录失败：{e}"))?;
    }
    let mut out = String::new();
    let mut count = 0usize;
    for file in all_log_files(path) {
        if let Ok(content) = fs::read_to_string(&file) {
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if serde_json::from_str::<AuditEvent>(trimmed).is_ok() {
                    out.push_str(trimmed);
                    out.push('\n');
                    count += 1;
                }
            }
        }
    }
    fs::write(destination, out).map_err(|e| format!("写入导出文件失败：{e}"))?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "markd-audit-{tag}-{}-{}.jsonl",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn append_read_and_permissions_roundtrip() {
        let path = temp_path("basic");
        let ev = event("write", "ok")
            .tool("markd_apply_workspace_changeset")
            .action("proposal_accepted")
            .target("docs/算法/冒泡排序.md")
            .group_id("wp-1");
        append_audit_event(&path, &ev).unwrap();
        append_audit_event(&path, &event("permission", "ok").action("deny")).unwrap();
        let recent = read_recent(&path, 10);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].kind, "permission");
        assert_eq!(recent[1].target.as_deref(), Some("docs/算法/冒泡排序.md"));
        assert_eq!(recent[1].group_id.as_deref(), Some("wp-1"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "审计日志权限应为 0600");
        }
        clear_audit(&path).unwrap();
        assert!(read_recent(&path, 10).is_empty());
    }

    #[test]
    fn secrets_and_long_content_are_redacted() {
        let path = temp_path("redact");
        let ev = event("tool_call", "error")
            .tool("shell")
            .command("curl -H 'Authorization: Bearer sk-secret-token' --env API_KEY=abc123 echo token=xyz")
            .error("api_key=secret_value failed with token sk-1234567890")
            .target("/Users/someone/private/private/notes.md");
        append_audit_event(&path, &ev).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("sk-secret-token"));
        assert!(!raw.contains("abc123"));
        assert!(!raw.contains("secret_value"));
        assert!(!raw.contains("sk-1234567890"));
        assert!(!raw.contains("token=xyz"));
        assert!(
            !raw.contains("/Users/someone"),
            "不应记录外部绝对路径：{raw}"
        );
        assert!(
            !raw.contains("private/notes"),
            "外部路径只保留文件名：{raw}"
        );
        let ev = read_recent(&path, 1).remove(0);
        let cmd = ev.command.unwrap_or_default();
        assert!(cmd.contains("***"), "{cmd}");
        clear_audit(&path).unwrap();
    }

    #[test]
    fn rotation_keeps_three_histories_and_skips_corrupt_lines() {
        let path = temp_path("rotate");
        // 先把当前文件撑到 2 MB 以上，下一次追加应触发轮转。
        fs::write(&path, "x".repeat(MAX_AUDIT_BYTES as usize + 10)).unwrap();
        append_audit_event(&path, &event("tool_call", "ok").tool("first")).unwrap();
        assert!(path.exists());
        assert!(rotated_path(&path, 1).exists(), "应产生 .1 轮转文件");
        assert!(fs::metadata(&path).unwrap().len() < MAX_AUDIT_BYTES);
        // 再触发多轮，确认最多保留 3 个历史文件。
        for round in 0..4 {
            fs::write(&path, "y".repeat(MAX_AUDIT_BYTES as usize + 10)).unwrap();
            append_audit_event(
                &path,
                &event("tool_call", "ok").tool(format!("round_{round}")),
            )
            .unwrap();
        }
        assert!(!rotated_path(&path, 4).exists(), "最多保留 3 个历史文件");
        // 追加损坏行，read_recent 应跳过。
        {
            let mut f = OpenOptions::new().append(true).open(&path).unwrap();
            writeln!(f, "{{not-json").unwrap();
        }
        let recent = read_recent(&path, 500);
        assert!(!recent.is_empty());
        assert!(recent.iter().all(|e| e.kind == "tool_call"));
        clear_audit(&path).unwrap();
        for idx in 1..=3 {
            assert!(!rotated_path(&path, idx).exists());
        }
    }

    #[test]
    fn relative_target_strips_workspace_and_external_to_filename() {
        let root = std::env::temp_dir().join(format!("markd-audit-root-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("docs")).unwrap();
        let inner = root.join("docs/a.md");
        fs::write(&inner, "x").unwrap();
        assert_eq!(
            relative_target(Some(&root), &inner.to_string_lossy()),
            "docs/a.md"
        );
        assert_eq!(
            relative_target(Some(&root), "/tmp/outside-secret-name.md"),
            "outside-secret-name.md"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn write_failure_returns_error_without_panicking() {
        let path = std::env::temp_dir()
            .join("markd-audit-no-such-dir-file")
            .join("x.jsonl");
        // 用一个普通文件当父目录，强制创建目录失败。
        let blocker = temp_path("blocker");
        fs::write(&blocker, "x").unwrap();
        let bad = blocker.join("audit.jsonl");
        assert!(append_audit_event(&bad, &event("tool_call", "ok")).is_err());
        let _ = fs::remove_file(&blocker);
        let _ = path;
    }
}
