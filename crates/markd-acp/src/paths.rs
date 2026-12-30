//! 工作区路径校验与文件 URI / 行切片辅助。

use std::path::{Component, Path, PathBuf};

/// 校验 ACP `fs/*` 请求里的绝对路径是否位于会话工作区 cwd 内。
///
/// - 协议要求绝对路径；
/// - 已存在路径做 `canonicalize`，避免符号链接逃逸；
/// - 尚不存在的新文件校验其父目录（同样 canonicalize），返回规范化后的目标路径；
/// - 任何 `..` 逃逸、非 UTF-8 以外的路径越界都返回可读错误。
pub(crate) fn validate_workspace_path(cwd: &Path, requested: &Path) -> Result<PathBuf, String> {
    if !requested.is_absolute() {
        return Err(format!("路径必须是绝对路径：{}", requested.display()));
    }
    if requested
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(format!("路径不允许包含 ..：{}", requested.display()));
    }
    let cwd_canon = std::fs::canonicalize(cwd)
        .map_err(|e| format!("会话工作区不可用 {}：{e}", cwd.display()))?;
    let candidate = if requested.exists() {
        std::fs::canonicalize(requested)
            .map_err(|e| format!("无法解析路径 {}：{e}", requested.display()))?
    } else {
        let parent = requested
            .parent()
            .ok_or_else(|| format!("路径缺少父目录：{}", requested.display()))?;
        let parent_canon = std::fs::canonicalize(parent)
            .map_err(|e| format!("目标目录不存在 {}：{e}", parent.display()))?;
        let name = requested
            .file_name()
            .ok_or_else(|| format!("路径缺少文件名：{}", requested.display()))?;
        parent_canon.join(name)
    };
    if !candidate.starts_with(&cwd_canon) {
        return Err(format!(
            "路径超出会话工作区：{}（工作区：{}）",
            requested.display(),
            cwd_canon.display()
        ));
    }
    Ok(candidate)
}

/// 按 ACP 语义做 1-based 的 `line` / `limit` 行切片。
pub(crate) fn slice_lines(content: &str, line: Option<u32>, limit: Option<u32>) -> String {
    if line.is_none() && limit.is_none() {
        return content.to_string();
    }
    let start = line.unwrap_or(1).max(1) as usize - 1;
    let lines: Vec<&str> = content.lines().collect();
    let end = match limit {
        Some(limit) => (start + limit as usize).min(lines.len()),
        None => lines.len(),
    };
    if start >= lines.len() {
        return String::new();
    }
    let mut out = lines[start..end].join("\n");
    // 保持原内容是否以换行结尾的口径：切片后补一个换行（若原区间确实跨到行尾）。
    if content.ends_with('\n') && end == lines.len() && !out.is_empty() {
        out.push('\n');
    }
    out
}

/// 把绝对路径转成 `file://` URI（对空格、`#`、`?` 做最小转义）。
pub(crate) fn path_to_file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut out = String::from("file://");
    for ch in raw.chars() {
        match ch {
            ' ' => out.push_str("%20"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            '%' => out.push_str("%25"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_lines_is_one_based() {
        let text = "a\nb\nc\nd\n";
        assert_eq!(slice_lines(text, None, None), text);
        assert_eq!(slice_lines(text, Some(2), Some(2)), "b\nc");
        assert_eq!(slice_lines(text, Some(3), None), "c\nd\n");
        assert_eq!(slice_lines(text, Some(99), None), "");
    }

    #[test]
    fn rejects_relative_parent_and_outside_paths() {
        let tmp = std::env::temp_dir().join(format!("markd-acp-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let ws = tmp.join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        let inside = ws.join("note.md");
        std::fs::write(&inside, "hi").unwrap();

        assert!(validate_workspace_path(&ws, Path::new("note.md")).is_err());
        assert!(validate_workspace_path(&ws, &ws.join("../escape.md")).is_err());
        assert!(validate_workspace_path(&ws, Path::new("/etc/hosts")).is_err());

        let got = validate_workspace_path(&ws, &inside).unwrap();
        assert!(got.is_absolute());
        let new_file = ws.join("new.md");
        assert_eq!(
            validate_workspace_path(&ws, &new_file).unwrap(),
            std::fs::canonicalize(&ws).unwrap().join("new.md")
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn file_uri_escapes_special_chars() {
        let uri = path_to_file_uri(Path::new("/tmp/a b#c.md"));
        assert_eq!(uri, "file:///tmp/a%20b%23c.md");
    }
}
