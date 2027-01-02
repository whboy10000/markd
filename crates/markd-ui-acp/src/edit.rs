//! `markd_edit_document` 的纯文本解析：把定位编辑请求解析成文档源码上的字节区间替换，
//! 以及把整篇文件写入折算成最小差量（供 `fs.writeTextFile` 升级为局部应用）。

/// Agent 请求的局部编辑操作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditRequest {
    ReplaceText {
        old: String,
        new: String,
        /// 1 起的第几处匹配；省略时要求全文唯一匹配。
        occurrence: Option<usize>,
    },
    InsertAfter {
        anchor: String,
        content: String,
        occurrence: Option<usize>,
    },
    InsertBefore {
        anchor: String,
        content: String,
        occurrence: Option<usize>,
    },
    InsertAtHeadingEnd {
        heading: String,
        content: String,
    },
}

impl EditRequest {
    pub fn kind_label(&self) -> &'static str {
        match self {
            EditRequest::ReplaceText { .. } => "替换文本",
            EditRequest::InsertAfter { .. } => "在匹配文本之后插入",
            EditRequest::InsertBefore { .. } => "在匹配文本之前插入",
            EditRequest::InsertAtHeadingEnd { .. } => "在章节末尾插入",
        }
    }
}

/// 解析后的局部编辑：替换源码 `start..end`（字节）为 `replacement`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedEdit {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
    pub deleted_chars: usize,
    pub added_chars: usize,
    /// 是否属于高风险（整篇覆盖、大量删除），需要用户确认。
    pub risky: bool,
}

/// 解析 `markd_apply_changeset` 的 JSON 参数为 [`ChangeSet`]。
///
/// 这里手工逐字段校验并给出可读错误，避免把 serde 的岗位式报错直接抛给 Agent。
pub fn parse_change_set(arguments: &serde_json::Value) -> Result<crate::host::ChangeSet, String> {
    use crate::host::{ChangeMode, ChangeOp, ChangeSet};
    use serde_json::Value;

    let obj = arguments
        .as_object()
        .ok_or_else(|| "参数必须是 JSON 对象".to_string())?;
    let base_revision = match obj.get("base_revision") {
        Some(Value::Number(n)) => n
            .as_u64()
            .ok_or_else(|| "base_revision 必须是非负整数".to_string())?,
        Some(Value::String(s)) => s
            .trim()
            .parse::<u64>()
            .map_err(|_| "base_revision 必须是非负整数".to_string())?,
        Some(_) => return Err("base_revision 必须是非负整数".to_string()),
        None => {
            return Err(
                "缺少 base_revision 参数：请先调用 markd_get_document 或 markd_get_selection 获取文档当前 revision"
                    .to_string(),
            )
        }
    };
    let mode = match obj.get("mode").and_then(Value::as_str) {
        None | Some("apply") => ChangeMode::Apply,
        Some("propose") => ChangeMode::Propose,
        Some(other) => return Err(format!("不支持的 mode：{other}；只能是 apply 或 propose")),
    };
    let intent = obj
        .get("intent")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let target_document = obj.get("target_document").cloned().filter(|v| !v.is_null());
    let ops_arr = obj
        .get("ops")
        .and_then(Value::as_array)
        .ok_or_else(|| "缺少 ops 参数：必须是变更操作数组".to_string())?;
    if ops_arr.is_empty() {
        return Err("ops 不能为空：至少需要一个变更操作".to_string());
    }

    let req_u64 = |item: &Value, idx: usize, op: &str, key: &str| -> Result<usize, String> {
        let v = item
            .get(key)
            .ok_or_else(|| format!("ops[{idx}]（{op}）缺少 {key} 参数"))?;
        let n = match v {
            Value::Number(n) => n
                .as_u64()
                .ok_or_else(|| format!("ops[{idx}]（{op}）的 {key} 必须是非负整数"))?,
            Value::String(s) => s
                .trim()
                .parse::<u64>()
                .map_err(|_| format!("ops[{idx}]（{op}）的 {key} 必须是非负整数"))?,
            _ => return Err(format!("ops[{idx}]（{op}）的 {key} 必须是非负整数")),
        };
        usize::try_from(n).map_err(|_| format!("ops[{idx}]（{op}）的 {key} 超出范围"))
    };
    let req_str = |item: &Value, idx: usize, op: &str, key: &str| -> Result<String, String> {
        item.get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("ops[{idx}]（{op}）缺少字符串参数 {key}"))
    };
    let opt_u64 =
        |item: &Value, idx: usize, op: &str, key: &str| -> Result<Option<usize>, String> {
            match item.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::Number(n)) => n
                    .as_u64()
                    .and_then(|v| usize::try_from(v).ok())
                    .map(Some)
                    .ok_or_else(|| format!("ops[{idx}]（{op}）的 {key} 必须是非负整数")),
                Some(_) => Err(format!("ops[{idx}]（{op}）的 {key} 必须是非负整数")),
            }
        };

    let mut ops = Vec::with_capacity(ops_arr.len());
    for (idx, item) in ops_arr.iter().enumerate() {
        if !item.is_object() {
            return Err(format!("ops[{idx}] 必须是 JSON 对象"));
        }
        let op_name = item
            .get("op")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("ops[{idx}] 缺少 op 参数"))?;
        let op = match op_name {
            "replace_range" => ChangeOp::ReplaceRange {
                block: req_u64(item, idx, op_name, "block")?,
                start: req_u64(item, idx, op_name, "start")?,
                end: req_u64(item, idx, op_name, "end")?,
                text: req_str(item, idx, op_name, "text")?,
            },
            "insert_block_after" => ChangeOp::InsertBlockAfter {
                block: req_u64(item, idx, op_name, "block")?,
                content: req_str(item, idx, op_name, "content")?,
            },
            "insert_block_before" => ChangeOp::InsertBlockBefore {
                block: req_u64(item, idx, op_name, "block")?,
                content: req_str(item, idx, op_name, "content")?,
            },
            "replace_blocks" => ChangeOp::ReplaceBlocks {
                start: req_u64(item, idx, op_name, "start")?,
                end: req_u64(item, idx, op_name, "end")?,
                content: req_str(item, idx, op_name, "content")?,
            },
            "delete_blocks" => ChangeOp::DeleteBlocks {
                start: req_u64(item, idx, op_name, "start")?,
                end: req_u64(item, idx, op_name, "end")?,
            },
            "set_frontmatter" => ChangeOp::SetFrontmatter {
                content: req_str(item, idx, op_name, "content")?,
            },
            "insert_asset" => ChangeOp::InsertAsset {
                block: opt_u64(item, idx, op_name, "block")?,
                path: req_str(item, idx, op_name, "path")?,
                alt: item.get("alt").and_then(Value::as_str).map(str::to_string),
            },
            other => {
                return Err(format!(
                    "ops[{idx}] 使用不支持的变更操作：{other}；支持 replace_range / insert_block_after / insert_block_before / replace_blocks / delete_blocks / set_frontmatter / insert_asset"
                ));
            }
        };
        ops.push(op);
    }

    Ok(ChangeSet {
        base_revision: Some(base_revision),
        target_document,
        intent,
        mode,
        ops,
    })
}

/// 解析 `markd_apply_workspace_changeset` 的 JSON 参数（P2-B 跨文档提案）。
/// 每个单篇 `changes[i]` 复用 [`parse_change_set`] 的 `ChangeOp` 校验逻辑。
pub fn parse_workspace_change_set(
    arguments: &serde_json::Value,
) -> Result<crate::host::WorkspaceChangeSet, String> {
    use crate::host::{DocumentChangeSet, WorkspaceChangeSet};
    use serde_json::Value;

    let obj = arguments
        .as_object()
        .ok_or_else(|| "参数必须是 JSON 对象".to_string())?;
    let intent = obj
        .get("intent")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_default();
    let changes_arr = obj
        .get("changes")
        .and_then(Value::as_array)
        .ok_or_else(|| "缺少 changes 参数：必须是文档变更数组".to_string())?;
    if changes_arr.is_empty() {
        return Err("changes 不能为空：至少需要一篇文档的变更".to_string());
    }
    if changes_arr.len() > 20 {
        return Err(format!(
            "单次工作区提案最多 20 篇文档，当前 {} 篇，请拆分提交",
            changes_arr.len()
        ));
    }
    let mut changes = Vec::with_capacity(changes_arr.len());
    for (idx, item) in changes_arr.iter().enumerate() {
        let change_obj = item
            .as_object()
            .ok_or_else(|| format!("changes[{idx}] 必须是 JSON 对象"))?;
        let target_document = match change_obj.get("target_document") {
            Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
            Some(Value::Number(n)) => n
                .as_u64()
                .ok_or_else(|| {
                    format!("changes[{idx}].target_document 必须是非负整数或非空字符串")
                })?
                .to_string(),
            Some(Value::String(_)) => {
                return Err(format!("changes[{idx}].target_document 不能为空"));
            }
            _ => {
                return Err(format!(
                    "changes[{idx}] 缺少 target_document（已打开文档用 id/标题/文件名/路径，未打开文档用工作区相对路径）"
                ));
            }
        };
        let base_revision = match change_obj.get("base_revision") {
            None | Some(Value::Null) => None,
            Some(Value::Number(n)) => Some(
                n.as_u64()
                    .ok_or_else(|| format!("changes[{idx}].base_revision 必须是非负整数"))?,
            ),
            Some(Value::String(s)) => Some(
                s.trim()
                    .parse::<u64>()
                    .map_err(|_| format!("changes[{idx}].base_revision 必须是非负整数"))?,
            ),
            Some(_) => return Err(format!("changes[{idx}].base_revision 必须是非负整数")),
        };
        let base_hash = match change_obj.get("base_hash") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
            Some(_) => return Err(format!("changes[{idx}].base_hash 必须是字符串")),
        };
        let ops_arr = change_obj
            .get("ops")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("changes[{idx}] 缺少 ops 参数：必须是变更操作数组"))?;
        if ops_arr.is_empty() {
            return Err(format!("changes[{idx}].ops 不能为空：至少需要一个变更操作"));
        }
        let mut temp = serde_json::Map::new();
        temp.insert("base_revision".into(), Value::Number(0.into()));
        temp.insert("mode".into(), Value::String("propose".into()));
        temp.insert("ops".into(), Value::Array(ops_arr.clone()));
        let parsed = parse_change_set(&Value::Object(temp))
            .map_err(|e| format!("changes[{idx}] 的 ops 无效：{e}"))?;
        changes.push(DocumentChangeSet {
            target_document,
            base_revision,
            base_hash,
            ops: parsed.ops,
        });
    }
    Ok(WorkspaceChangeSet { intent, changes })
}

/// 一条 Markdown 标题的行首字节偏移、级别、标题文本。
fn parse_headings(source: &str) -> Vec<(usize, u8, String)> {
    let mut out = Vec::new();
    let mut in_fence = false;
    let mut offset = 0usize;
    for line in source.split_inclusive('\n') {
        let trimmed_start = line.trim_start();
        if trimmed_start.starts_with("```") || trimmed_start.starts_with("~~~") {
            in_fence = !in_fence;
        } else if !in_fence {
            let hashes = line.bytes().take_while(|b| *b == b'#').count();
            if (1..=6).contains(&hashes) {
                let rest = &line[hashes..];
                if rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') {
                    let title = rest.trim().to_string();
                    if !title.is_empty() {
                        out.push((offset, hashes as u8, title));
                    }
                }
            }
        }
        offset += line.len();
    }
    out
}

/// 某字节位置所在章节的说明，例如 `第 2 节「安装」`；标题之前返回 `正文开头`。
pub fn section_label(source: &str, byte_pos: usize) -> String {
    let mut label = "正文开头".to_string();
    for (ordinal, (offset, _level, title)) in parse_headings(source).into_iter().enumerate() {
        if offset > byte_pos {
            break;
        }
        label = format!("第 {} 节「{}」", ordinal + 1, title);
    }
    label
}

fn find_match(
    source: &str,
    needle: &str,
    occurrence: Option<usize>,
    what: &str,
) -> Result<std::ops::Range<usize>, String> {
    if needle.is_empty() {
        return Err(format!("{what}不能为空"));
    }
    let matches: Vec<std::ops::Range<usize>> = source
        .match_indices(needle)
        .map(|(i, _)| i..i + needle.len())
        .collect();
    if matches.is_empty() {
        return Err(format!(
            "未找到{what}：{needle:?}。请先调用 markd_get_document 读取最新文档内容后再重试"
        ));
    }
    match occurrence {
        Some(n) if n == 0 => Err("occurrence 从 1 开始计数".to_string()),
        Some(n) => matches
            .get(n - 1)
            .cloned()
            .ok_or_else(|| format!("未找到第 {n} 处{what}（共匹配到 {} 处）", matches.len())),
        None if matches.len() > 1 => Err(format!(
            "找到 {} 处匹配的{what}，无法确定改哪一处：请提供更长的唯一文本，或用 occurrence 指定第几处（从 1 开始）",
            matches.len()
        )),
        None => Ok(matches[0].clone()),
    }
}

/// 大量删除需要用户确认的阈值：超过 200 字且超过全文 20%，或超过 2000 字。
pub fn is_risky_delete(deleted_chars: usize, old_chars: usize) -> bool {
    deleted_chars > 2000
        || (deleted_chars > 200 && old_chars > 0 && deleted_chars * 100 > old_chars * 20)
}

/// 把定位编辑请求解析成源码字节区间上的替换；找不到、匹配不唯一或参数为空时返回可读错误。
pub fn resolve_edit(source: &str, request: &EditRequest) -> Result<ResolvedEdit, String> {
    let old_chars = source.chars().count();
    match request {
        EditRequest::ReplaceText {
            old,
            new,
            occurrence,
        } => {
            let range = find_match(source, old, *occurrence, "原文")?;
            let deleted = old.chars().count();
            let added = new.chars().count();
            let risky = new.trim().is_empty() && is_risky_delete(deleted, old_chars);
            Ok(ResolvedEdit {
                start: range.start,
                end: range.end,
                replacement: new.clone(),
                deleted_chars: deleted,
                added_chars: added,
                risky,
            })
        }
        EditRequest::InsertAfter {
            anchor,
            content,
            occurrence,
        } => {
            if content.trim().is_empty() {
                return Err("插入内容不能为空".to_string());
            }
            let range = find_match(source, anchor, *occurrence, "定位文本")?;
            Ok(ResolvedEdit {
                start: range.end,
                end: range.end,
                replacement: content.clone(),
                deleted_chars: 0,
                added_chars: content.chars().count(),
                risky: false,
            })
        }
        EditRequest::InsertBefore {
            anchor,
            content,
            occurrence,
        } => {
            if content.trim().is_empty() {
                return Err("插入内容不能为空".to_string());
            }
            let range = find_match(source, anchor, *occurrence, "定位文本")?;
            Ok(ResolvedEdit {
                start: range.start,
                end: range.start,
                replacement: content.clone(),
                deleted_chars: 0,
                added_chars: content.chars().count(),
                risky: false,
            })
        }
        EditRequest::InsertAtHeadingEnd { heading, content } => {
            if content.trim().is_empty() {
                return Err("插入内容不能为空".to_string());
            }
            let wanted = heading.trim().trim_start_matches('#').trim().to_lowercase();
            if wanted.is_empty() {
                return Err("heading 不能为空".to_string());
            }
            let headings = parse_headings(source);
            let matches: Vec<usize> = headings
                .iter()
                .enumerate()
                .filter(|(_, (_, _, title))| title.to_lowercase() == wanted)
                .map(|(i, _)| i)
                .collect();
            if matches.is_empty() {
                return Err(format!(
                    "未找到标题 {heading:?}。请先调用 markd_get_document 查看 outline 中的准确标题"
                ));
            }
            if matches.len() > 1 {
                return Err(format!(
                    "找到 {} 个同名标题 {heading:?}，无法确定是哪一个；请改用 replace_text / insert_after 或传入更完整的标题上下文",
                    matches.len()
                ));
            }
            let idx = matches[0];
            let (_, level, _) = headings[idx].clone();
            let insert_at = headings[idx + 1..]
                .iter()
                .find(|(_, next_level, _)| *next_level <= level)
                .map(|(offset, _, _)| *offset)
                .unwrap_or(source.len());
            let before = &source[..insert_at];
            let mut insertion = String::new();
            if !before.is_empty() {
                if before.ends_with("\n\n") {
                } else if before.ends_with('\n') {
                    insertion.push('\n');
                } else {
                    insertion.push_str("\n\n");
                }
            }
            insertion.push_str(content.trim_end());
            insertion.push('\n');
            if insert_at < source.len() {
                insertion.push('\n');
            }
            let added = insertion.chars().count();
            Ok(ResolvedEdit {
                start: insert_at,
                end: insert_at,
                replacement: insertion,
                deleted_chars: 0,
                added_chars: added,
                risky: false,
            })
        }
    }
}

/// 把一次整篇文件写入折算成对旧源码的最小差量替换，并标记是否需要用户确认。
pub fn resolve_diff(old: &str, new: &str) -> ResolvedEdit {
    if old == new {
        return ResolvedEdit {
            start: old.len(),
            end: old.len(),
            replacement: String::new(),
            deleted_chars: 0,
            added_chars: 0,
            risky: false,
        };
    }
    let old_bytes = old.as_bytes();
    let new_bytes = new.as_bytes();
    let mut prefix = 0usize;
    while prefix < old_bytes.len()
        && prefix < new_bytes.len()
        && old_bytes[prefix] == new_bytes[prefix]
    {
        prefix += 1;
    }
    while prefix > 0 && (!old.is_char_boundary(prefix) || !new.is_char_boundary(prefix)) {
        prefix -= 1;
    }
    let mut suffix = 0usize;
    while suffix < old_bytes.len() - prefix
        && suffix < new_bytes.len() - prefix
        && old_bytes[old_bytes.len() - 1 - suffix] == new_bytes[new_bytes.len() - 1 - suffix]
    {
        suffix += 1;
    }
    while suffix > 0
        && (!old.is_char_boundary(old.len() - suffix) || !new.is_char_boundary(new.len() - suffix))
    {
        suffix -= 1;
    }
    let start = prefix;
    let end = old.len() - suffix;
    let replacement = new[prefix..new.len() - suffix].to_string();
    let deleted = old[start..end].chars().count();
    let added = replacement.chars().count();
    let old_chars = old.chars().count();
    let whole_rewrite = prefix == 0 && suffix == 0 && !old.is_empty() && !new.is_empty();
    let clearing = old_chars > 0 && new.trim().is_empty();
    let risky = whole_rewrite || clearing || is_risky_delete(deleted, old_chars);
    ResolvedEdit {
        start,
        end,
        replacement,
        deleted_chars: deleted,
        added_chars: added,
        risky,
    }
}

/// 风险确认卡片上的变更摘要。
pub fn diff_preview(old: &str, resolved: &ResolvedEdit) -> String {
    let section = section_label(old, resolved.start);
    if resolved.deleted_chars == 0 {
        format!("{}：新增 {} 字", section, resolved.added_chars)
    } else if resolved.added_chars == 0 {
        format!("{}：删除 {} 字", section, resolved.deleted_chars)
    } else {
        format!(
            "{}：删除 {} 字，新增 {} 字",
            section, resolved.deleted_chars, resolved.added_chars
        )
    }
}

/// 写入完成后的细粒度提示，例如 `已修改第 3 节「标题」，共 1 处`。
pub fn change_notice(source: &str, byte_pos: usize) -> String {
    format!("已修改{}，共 1 处", section_label(source, byte_pos))
}

/// 本次编辑实际改到的章节说明：`在章节末尾插入` 用目标标题本身，其余按改动位置定位。
pub fn request_section_label(
    source: &str,
    request: &EditRequest,
    resolved: &ResolvedEdit,
) -> String {
    if let EditRequest::InsertAtHeadingEnd { heading, .. } = request {
        let wanted = heading.trim().trim_start_matches('#').trim().to_lowercase();
        if let Some((i, (_, _, title))) = parse_headings(source)
            .into_iter()
            .enumerate()
            .find(|(_, (_, _, title))| title.to_lowercase() == wanted)
        {
            return format!("第 {} 节「{}」", i + 1, title);
        }
    }
    section_label(source, resolved.start)
}

/// `markd_insert_after_many` 的单条批量插入请求。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InsertAfterItem {
    pub anchor: String,
    pub content: String,
    pub occurrence: Option<usize>,
}

/// 批量定位插入的解析结果：全部是插入操作，位置按 `start` 升序排列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedBatchEdit {
    pub edits: Vec<ResolvedEdit>,
    pub added_chars: usize,
}

/// 解析 `markd_insert_after_many` 的工具参数：`items` 数组，每项 `{anchor, content, occurrence?}`。
pub fn parse_insert_after_many(args: &serde_json::Value) -> Result<Vec<InsertAfterItem>, String> {
    let items = args
        .get("items")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "缺少数组参数 items".to_string())?;
    if items.is_empty() {
        return Err("items 不能为空".to_string());
    }
    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let anchor = item
            .get("anchor")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("items[{idx}] 缺少字符串参数 anchor"))?
            .to_string();
        let content = item
            .get("content")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("items[{idx}] 缺少字符串参数 content"))?
            .to_string();
        let occurrence = match item.get("occurrence") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => Some(
                v.as_u64()
                    .filter(|n| *n >= 1)
                    .ok_or_else(|| format!("items[{idx}].occurrence 必须是大于等于 1 的整数"))?
                    as usize,
            ),
        };
        out.push(InsertAfterItem {
            anchor,
            content,
            occurrence,
        });
    }
    Ok(out)
}

/// 把批量插入请求解析成多个插入区间：每个 anchor 必须在原文唯一匹配（或由 occurrence
/// 指定第几处），不同条目不能重复或相互重叠；内容自动以空行与原文分开。
/// 任何一项失败整批返回错误，保证“整批成功或整批不写入”。
pub fn resolve_insert_after_many(
    source: &str,
    items: &[InsertAfterItem],
) -> Result<ResolvedBatchEdit, String> {
    if items.is_empty() {
        return Err("items 不能为空".to_string());
    }
    struct Located {
        match_start: usize,
        edit: ResolvedEdit,
    }
    let mut located = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let trimmed = item.content.trim();
        if trimmed.is_empty() {
            return Err(format!("items[{idx}] 的插入内容不能为空"));
        }
        let range = find_match(source, &item.anchor, item.occurrence, "定位文本")
            .map_err(|err| format!("items[{idx}]：{err}"))?;
        // 批量插入默认按段落/Markdown 块分开：自动在两个块之间留一个空行。
        let insertion = format!("\n\n{trimmed}");
        let added = insertion.chars().count();
        located.push(Located {
            match_start: range.start,
            edit: ResolvedEdit {
                start: range.end,
                end: range.end,
                replacement: insertion,
                deleted_chars: 0,
                added_chars: added,
                risky: false,
            },
        });
    }
    located.sort_by_key(|entry| (entry.match_start, entry.edit.start));
    let mut prev_end = 0usize;
    let mut first = true;
    for entry in &located {
        if !first && entry.match_start < prev_end {
            return Err(
                "批量插入的定位文本存在重叠或重复，请给每个条目提供互不重叠的唯一锚点".to_string(),
            );
        }
        prev_end = entry.edit.end;
        first = false;
    }
    // 插入点相同（例如两个不同 anchor 恰好都结束在同一位置）也拒绝。
    for pair in located.windows(2) {
        if pair[0].edit.start == pair[1].edit.start {
            return Err(
                "批量插入的多个条目定位到同一位置，请合并为一个条目或使用不同锚点".to_string(),
            );
        }
    }
    let added_chars = located.iter().map(|entry| entry.edit.added_chars).sum();
    Ok(ResolvedBatchEdit {
        edits: located.into_iter().map(|entry| entry.edit).collect(),
        added_chars,
    })
}

/// 解析 `markd_edit_document` 的工具参数。
pub fn parse_tool_request(args: &serde_json::Value) -> Result<EditRequest, String> {
    let operation = args
        .get("operation")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let str_arg = |key: &str| -> Result<String, String> {
        args.get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("缺少字符串参数 {key}"))
    };
    let occurrence = match args.get("occurrence") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => Some(
            v.as_u64()
                .filter(|n| *n >= 1)
                .ok_or_else(|| "occurrence 必须是大于等于 1 的整数".to_string())?
                as usize,
        ),
    };
    match operation {
        "replace_text" => Ok(EditRequest::ReplaceText {
            old: str_arg("old_string")?,
            new: args
                .get("new_string")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| "缺少字符串参数 new_string".to_string())?
                .to_string(),
            occurrence,
        }),
        "insert_after" => Ok(EditRequest::InsertAfter {
            anchor: str_arg("anchor")?,
            content: str_arg("content")?,
            occurrence,
        }),
        "insert_before" => Ok(EditRequest::InsertBefore {
            anchor: str_arg("anchor")?,
            content: str_arg("content")?,
            occurrence,
        }),
        "insert_at_heading_end" => Ok(EditRequest::InsertAtHeadingEnd {
            heading: str_arg("heading")?,
            content: str_arg("content")?,
        }),
        other => Err(format!(
            "未知 operation {other:?}；可用：replace_text、insert_after、insert_before、insert_at_heading_end"
        )),
    }
}

/// 把一段 Markdown 源码切成「一个盒子一个盒子」的写入单元：
/// 标题、代码块、表格、数学块各自成盒，列表按项拆分，普通段落按空行拆分。
/// 所有返回值按原顺序拼接后与输入完全一致（用于流式写入时逐盒插入）。

/// 一个 Markdown 盒子的打字动画脚本：先铺结构骨架（代码围栏 / 表格框 / 列表符号 /
/// 引用符号），再在骨架里逐字打字；`render(total)` 必须与原盒子文本完全一致。
#[derive(Clone, Debug)]
pub enum TypedBox {
    Plain {
        text: String,
        chars: usize,
    },
    Code {
        prefix: String,
        body: String,
        suffix: String,
        chars: usize,
    },
    Lines {
        items: Vec<LineItem>,
        chars: usize,
    },
    Table {
        rows: Vec<TableRow>,
        chars: usize,
    },
}

#[derive(Clone, Debug)]
pub struct LineItem {
    pub marker: String,
    pub body: String,
    pub eol: String,
    pub is_blank: bool,
}

#[derive(Clone, Debug)]
pub enum TableRow {
    Static(String),
    Cells {
        prefix: String,
        cells: Vec<(String, String, String)>,
        suffix: String,
        eol: String,
    },
}

impl TypedBox {
    /// 可打字内容的总字符数（结构骨架符号不计时）。
    pub fn total_chars(&self) -> usize {
        match self {
            TypedBox::Plain { chars, .. }
            | TypedBox::Code { chars, .. }
            | TypedBox::Lines { chars, .. }
            | TypedBox::Table { chars, .. } => *chars,
        }
    }

    /// 按已打字数渲染当前盒子文本。`typed >= total_chars()` 时返回原始文本。
    pub fn render(&self, typed: usize) -> String {
        match self {
            TypedBox::Plain { text, chars } => {
                if typed >= *chars {
                    text.clone()
                } else {
                    text.chars().take(typed).collect()
                }
            }
            TypedBox::Code {
                prefix,
                body,
                suffix,
                chars,
            } => {
                if typed >= *chars {
                    return format!("{prefix}{body}{suffix}");
                }
                let mut partial: String = body.chars().take(typed).collect();
                if !partial.is_empty() && !partial.ends_with('\n') {
                    partial.push('\n');
                }
                format!("{prefix}{partial}{suffix}")
            }
            TypedBox::Lines { items, chars } => {
                let mut out = String::new();
                let mut remaining = if typed >= *chars { usize::MAX } else { typed };
                for item in items {
                    if item.is_blank {
                        out.push_str(&item.eol);
                        continue;
                    }
                    out.push_str(&item.marker);
                    let n = item.body.chars().count();
                    if remaining >= n {
                        out.push_str(&item.body);
                        if remaining != usize::MAX {
                            remaining -= n;
                        }
                    } else {
                        out.extend(item.body.chars().take(remaining));
                        remaining = 0;
                    }
                    out.push_str(&item.eol);
                }
                out
            }
            TypedBox::Table { rows, chars } => {
                let mut out = String::new();
                let mut remaining = if typed >= *chars { usize::MAX } else { typed };
                for row in rows {
                    match row {
                        TableRow::Static(line) => out.push_str(line),
                        TableRow::Cells {
                            prefix,
                            cells,
                            suffix,
                            eol,
                        } => {
                            out.push_str(prefix);
                            for (lead, body, trail) in cells {
                                out.push('|');
                                out.push_str(lead);
                                let n = body.chars().count();
                                if remaining >= n {
                                    out.push_str(body);
                                    if remaining != usize::MAX {
                                        remaining -= n;
                                    }
                                } else {
                                    out.extend(body.chars().take(remaining));
                                    remaining = 0;
                                }
                                out.push_str(trail);
                            }
                            out.push('|');
                            out.push_str(suffix);
                            out.push_str(eol);
                        }
                    }
                }
                out
            }
        }
    }

    /// 解析一个盒子，决定它是普通打字、代码骨架、列表/引用符号骨架还是表格骨架。
    pub fn parse(text: &str) -> Self {
        let plain = || TypedBox::Plain {
            chars: text.chars().count(),
            text: text.to_string(),
        };
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        if lines.is_empty() {
            return plain();
        }
        // 代码围栏 / 数学公式块：先放围栏，再在中间逐字打内容。
        let first = lines[0].trim_start();
        let fence = if first.starts_with("```") {
            Some("```")
        } else if first.starts_with("~~~") {
            Some("~~~")
        } else {
            None
        };
        if let Some(marker) = fence {
            if lines.len() >= 3 {
                if let Some(close_idx) = lines
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, l)| l.trim_start().starts_with(marker))
                    .map(|(i, _)| i)
                {
                    let prefix = lines[..1].concat();
                    let body = lines[1..close_idx].concat();
                    let suffix = lines[close_idx..].concat();
                    return TypedBox::Code {
                        chars: body.chars().count(),
                        prefix,
                        body,
                        suffix,
                    };
                }
            }
            return plain();
        }
        if first.starts_with("$$") {
            if let Some(close_idx) = lines
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, l)| l.trim().ends_with("$$"))
                .map(|(i, _)| i)
            {
                let prefix = lines[..1].concat();
                let body = lines[1..close_idx].concat();
                let suffix = lines[close_idx..].concat();
                return TypedBox::Code {
                    chars: body.chars().count(),
                    prefix,
                    body,
                    suffix,
                };
            }
        }
        // 表格：先按原列数铺出空表格框（含分隔行），再按行、按格逐字填文字。
        if lines.iter().any(|l| l.trim_start().starts_with('|')) {
            if let Some(tb) = parse_table_box(text) {
                return tb;
            }
        }
        // 引用 / 列表：先把所有符号铺出来（> / - / 1.），再逐项往符号后打字。
        if let Some(tb) = parse_marker_lines_box(text) {
            return tb;
        }
        plain()
    }
}

fn parse_table_box(text: &str) -> Option<TypedBox> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    if lines.len() < 2 {
        return None;
    }
    let mut rows = Vec::new();
    let mut chars = 0usize;
    let mut has_sep = false;
    for line in lines {
        let (raw, eol) = split_eol(line);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            rows.push(TableRow::Static(line.to_string()));
            continue;
        }
        if !trimmed.starts_with('|') {
            return None;
        }
        let parts: Vec<&str> = raw.split('|').collect();
        if parts.len() < 3 {
            return None;
        }
        let prefix = parts[0].to_string();
        let suffix = parts[parts.len() - 1].to_string();
        let is_sep = parts[1..parts.len() - 1].iter().all(|c| {
            let t = c.trim();
            !t.is_empty() && t.chars().all(|ch| ch == '-' || ch == ':' || ch == ' ')
        });
        if is_sep {
            has_sep = true;
            rows.push(TableRow::Static(line.to_string()));
            continue;
        }
        let mut cells = Vec::new();
        for raw_cell in &parts[1..parts.len() - 1] {
            let lead_len = raw_cell
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .map(char::len_utf8)
                .sum::<usize>();
            let lead = raw_cell[..lead_len].to_string();
            let rest = &raw_cell[lead_len..];
            let body_trim = rest.trim_end_matches([' ', '\t']);
            let trail = rest[body_trim.len()..].to_string();
            let body = body_trim.to_string();
            chars += body.chars().count();
            cells.push((lead, body, trail));
        }
        rows.push(TableRow::Cells {
            prefix,
            cells,
            suffix,
            eol: eol.to_string(),
        });
    }
    if !has_sep {
        return None;
    }
    Some(TypedBox::Table { rows, chars })
}

fn split_eol(line: &str) -> (&str, &str) {
    if let Some(stripped) = line.strip_suffix("\r\n") {
        (stripped, "\r\n")
    } else if let Some(stripped) = line.strip_suffix('\n') {
        (stripped, "\n")
    } else {
        (line, "")
    }
}

fn parse_marker_lines_box(text: &str) -> Option<TypedBox> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    if lines.is_empty() {
        return None;
    }
    let first = lines[0].trim_start();
    let is_quote = first.starts_with('>');
    if !is_quote {
        // 只把「整个盒子都是列表项（及续行/空行）」的盒子按符号骨架处理。
        let any_item = lines.iter().any(|l| {
            let t = l.trim_start();
            t.starts_with("- ")
                || t.starts_with("* ")
                || t.starts_with("+ ")
                || t.chars().take_while(|c| c.is_ascii_digit()).count() > 0
                    && (t.contains(". ") || t.contains(") "))
        });
        if !any_item {
            return None;
        }
    }
    let mut items = Vec::new();
    let mut chars = 0usize;
    for line in lines {
        let (raw, eol) = split_eol(line);
        if raw.trim().is_empty() {
            items.push(LineItem {
                marker: String::new(),
                body: String::new(),
                eol: eol.to_string(),
                is_blank: true,
            });
            continue;
        }
        if is_quote {
            let indent_len = raw.len() - raw.trim_start().len();
            let (indent, rest) = raw.split_at(indent_len);
            if !rest.starts_with('>') {
                return None;
            }
            let mut marker = format!("{indent}>");
            let after = &rest[1..];
            let body = if let Some(stripped) = after.strip_prefix(' ') {
                marker.push(' ');
                stripped.to_string()
            } else if let Some(stripped) = after.strip_prefix('\t') {
                marker.push('\t');
                stripped.to_string()
            } else {
                after.to_string()
            };
            chars += body.chars().count();
            items.push(LineItem {
                marker,
                body,
                eol: eol.to_string(),
                is_blank: false,
            });
            continue;
        }
        let indent_len = raw.len() - raw.trim_start().len();
        let (indent, rest) = raw.split_at(indent_len);
        let marker_len = list_marker_len(rest);
        if marker_len > 0 {
            let marker = format!("{indent}{}", &rest[..marker_len]);
            let body = rest[marker_len..].to_string();
            chars += body.chars().count();
            items.push(LineItem {
                marker,
                body,
                eol: eol.to_string(),
                is_blank: false,
            });
        } else {
            // 续行 / 普通行：保留为无符号行，等轮到它时逐字打出来。
            chars += rest.chars().count();
            items.push(LineItem {
                marker: String::new(),
                body: raw.to_string(),
                eol: eol.to_string(),
                is_blank: false,
            });
        }
    }
    Some(TypedBox::Lines { items, chars })
}

fn list_marker_len(rest: &str) -> usize {
    if rest.starts_with("- ") || rest.starts_with("* ") || rest.starts_with("+ ") {
        return 2;
    }
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 {
        let after = &rest[digits..];
        if after.starts_with(". ") || after.starts_with(") ") {
            return digits + 2;
        }
    }
    0
}

pub fn split_markdown_boxes(text: &str) -> Vec<String> {
    fn flush(boxes: &mut Vec<String>, cur: &mut String) {
        if !cur.is_empty() {
            boxes.push(std::mem::take(cur));
        }
    }
    fn is_heading(line: &str) -> bool {
        let trimmed = line.trim_start();
        let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
        if !(1..=6).contains(&hashes) {
            return false;
        }
        let rest = &trimmed[hashes..];
        rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t')
    }
    fn is_hr(line: &str) -> bool {
        let t = line.trim();
        if t.len() < 3 {
            return false;
        }
        let Some(first) = t.chars().next() else {
            return false;
        };
        if !matches!(first, '-' | '*' | '_') {
            return false;
        }
        t.chars().all(|c| c == first || c == ' ')
    }
    fn is_list_item(line: &str) -> bool {
        let t = line.trim_start();
        if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
            return true;
        }
        let digits = t.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits > 0 {
            let rest = &t[digits..];
            if rest.starts_with(". ") || rest.starts_with(") ") {
                return true;
            }
        }
        false
    }
    fn fence_marker(line: &str) -> Option<&'static str> {
        let t = line.trim_start();
        if t.starts_with("```") {
            Some("```")
        } else if t.starts_with("~~~") {
            Some("~~~")
        } else {
            None
        }
    }

    if text.is_empty() {
        return Vec::new();
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut boxes: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        let bare = line.trim_end_matches(['\n', '\r']);
        let trimmed = bare.trim_start();
        // 围栏代码块整体一个盒子（含开闭围栏）。
        if let Some(marker) = fence_marker(bare) {
            flush(&mut boxes, &mut cur);
            let mut block = String::new();
            block.push_str(line);
            i += 1;
            while i < lines.len() {
                let l = lines[i];
                block.push_str(l);
                i += 1;
                if l.trim_start().starts_with(marker) {
                    break;
                }
            }
            boxes.push(block);
            continue;
        }
        // 独立数学块 $$ ... $$ 整体一个盒子。
        if trimmed.starts_with("$$") {
            let opening = trimmed.trim_end();
            let one_line = opening.len() > 2 && opening[2..].contains("$$");
            flush(&mut boxes, &mut cur);
            let mut block = String::new();
            block.push_str(line);
            i += 1;
            if !one_line {
                while i < lines.len() {
                    let l = lines[i];
                    block.push_str(l);
                    let t = l.trim();
                    i += 1;
                    if t.ends_with("$$") && t.len() > 1 {
                        break;
                    }
                }
            }
            boxes.push(block);
            continue;
        }
        // 空行：贴到当前正在拼的块尾部（行间留白随盒子一起出现）；开头空行留给首个盒子。
        if trimmed.trim_end().is_empty() {
            if !cur.is_empty() {
                cur.push_str(line);
                flush(&mut boxes, &mut cur);
            } else if let Some(last) = boxes.last_mut() {
                last.push_str(line);
            } else {
                cur.push_str(line);
            }
            i += 1;
            continue;
        }
        // 标题 / 分割线各自成盒。
        if is_heading(bare) || is_hr(bare) {
            flush(&mut boxes, &mut cur);
            boxes.push(line.to_string());
            i += 1;
            continue;
        }
        // 表格连续行整体一个盒子。
        if trimmed.starts_with('|') {
            flush(&mut boxes, &mut cur);
            let mut block = String::new();
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                block.push_str(lines[i]);
                i += 1;
            }
            boxes.push(block);
            continue;
        }
        // 列表：连续列表项（允许中间隔空行）合成一个盒子——动画先铺整段列表符号，
        // 再逐项往列表里打字；缩进续行归入同一盒子。
        if is_list_item(bare) {
            flush(&mut boxes, &mut cur);
            let mut block = String::new();
            while i < lines.len() {
                let l = lines[i];
                let lb = l.trim_end_matches(['\n', '\r']);
                if is_list_item(lb) {
                    block.push_str(l);
                    i += 1;
                    continue;
                }
                if lb.trim().is_empty() {
                    // 空行后如果还是列表项则属于同一列表，否则空行贴盒子尾部结束。
                    let next_is_item = lines
                        .get(i + 1)
                        .map(|n| is_list_item(n.trim_end_matches(['\n', '\r'])))
                        .unwrap_or(false);
                    block.push_str(l);
                    i += 1;
                    if !next_is_item {
                        break;
                    }
                    continue;
                }
                // 缩进续行或列表内普通文字行归当前列表盒子。
                block.push_str(l);
                i += 1;
            }
            boxes.push(block);
            continue;
        }
        cur.push_str(line);
        i += 1;
    }
    flush(&mut boxes, &mut cur);
    // 开头若被拆成纯空行盒子（例如 append 前的 `\n\n` 分隔），并入第一个内容盒子，
    // 避免动画先出现一个什么都看不见的“空盒子”。
    if boxes.len() > 1 && boxes[0].trim().is_empty() {
        let lead = boxes.remove(0);
        boxes[0] = lead + &boxes[0];
    }
    boxes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_text_requires_unique_match_or_occurrence() {
        let src = "# 标题\n\nalpha beta alpha\n";
        let req = EditRequest::ReplaceText {
            old: "alpha".into(),
            new: "A".into(),
            occurrence: None,
        };
        let err = resolve_edit(src, &req).unwrap_err();
        assert!(err.contains("2 处"), "{err}");
        let req2 = EditRequest::ReplaceText {
            old: "alpha".into(),
            new: "A".into(),
            occurrence: Some(2),
        };
        let r = resolve_edit(src, &req2).unwrap();
        assert_eq!(&src[r.start..r.end], "alpha");
        assert_eq!(r.start, src.rfind("alpha").unwrap());
        let req3 = EditRequest::ReplaceText {
            old: "beta".into(),
            new: "B".into(),
            occurrence: None,
        };
        let r = resolve_edit(src, &req3).unwrap();
        let mut out = src.to_string();
        out.replace_range(r.start..r.end, &r.replacement);
        assert_eq!(out, "# 标题\n\nalpha B alpha\n");
    }

    #[test]
    fn insert_after_before_and_heading_end() {
        let src = "# 第一章\n\n第一段\n\n## 小节\n\n小节正文\n\n# 第二章\n\n内容\n";
        let after = resolve_edit(
            src,
            &EditRequest::InsertAfter {
                anchor: "第一段".into(),
                content: "补充".into(),
                occurrence: None,
            },
        )
        .unwrap();
        let mut out = src.to_string();
        out.replace_range(after.start..after.end, &after.replacement);
        assert!(out.contains("第一段补充\n\n## 小节"));

        let before = resolve_edit(
            src,
            &EditRequest::InsertBefore {
                anchor: "小节正文".into(),
                content: "引言\n".into(),
                occurrence: None,
            },
        )
        .unwrap();
        let mut out = src.to_string();
        out.replace_range(before.start..before.end, &before.replacement);
        assert!(out.contains("## 小节\n\n引言\n小节正文"));

        let heading = resolve_edit(
            src,
            &EditRequest::InsertAtHeadingEnd {
                heading: "第一章".into(),
                content: "新增一段".into(),
            },
        )
        .unwrap();
        let mut out = src.to_string();
        out.replace_range(heading.start..heading.end, &heading.replacement);
        assert_eq!(
            out,
            "# 第一章\n\n第一段\n\n## 小节\n\n小节正文\n\n新增一段\n\n# 第二章\n\n内容\n"
        );
        assert_eq!(section_label(src, heading.start), "第 3 节「第二章」");
    }

    #[test]
    fn heading_inside_code_fence_is_ignored() {
        let src = "# 真标题\n\n```md\n# 假标题\n```\n\n正文\n";
        let headings = parse_headings(src);
        assert_eq!(headings.len(), 1);
        assert_eq!(headings[0].2, "真标题");
    }

    #[test]
    fn diff_resolves_local_edit_and_flags_whole_rewrite() {
        let old = "# 标题\n\n第一段内容\n\n第三段内容\n";
        let new = "# 标题\n\n第一段改过\n\n第三段内容\n";
        let r = resolve_diff(old, new);
        assert!(!r.risky);
        assert_eq!(&old[r.start..r.end], "内容");
        assert_eq!(r.replacement, "改过");
        let mut out = old.to_string();
        out.replace_range(r.start..r.end, &r.replacement);
        assert_eq!(out, new);

        let whole = resolve_diff(old, "完全不同的内容");
        assert!(whole.risky);
        assert_eq!(whole.start, 0);
        assert_eq!(whole.end, old.len());

        let append = resolve_diff(old, "# 标题\n\n第一段内容\n\n第三段内容\n\n追加\n");
        assert!(!append.risky);
        assert_eq!(append.start, old.len());
        assert_eq!(append.end, old.len());
        assert_eq!(append.replacement, "\n追加\n");
    }

    #[test]
    fn large_deletion_is_risky_but_small_is_not() {
        let old = format!("# 标题\n\n{}\n", "字".repeat(500));
        let small = resolve_edit(
            &old,
            &EditRequest::ReplaceText {
                old: "标题".into(),
                new: "新标题".into(),
                occurrence: None,
            },
        )
        .unwrap();
        assert!(!small.risky);
        let big = resolve_edit(
            &old,
            &EditRequest::ReplaceText {
                old: "字".repeat(400),
                new: String::new(),
                occurrence: None,
            },
        )
        .unwrap();
        assert!(big.risky);
        assert!(diff_preview(&old, &big).contains("删除 400 字"));
    }
    #[test]
    fn split_markdown_boxes_keeps_exact_text_and_splits_logical_blocks() {
        let src = "# 标题\n\n第一段第一行\n第一段第二行\n\n- 项一\n- 项二\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\n```rust\nfn main() {}\n```\n\n结尾段落\n";
        let boxes = split_markdown_boxes(src);
        assert_eq!(boxes.concat(), src, "切块后必须能原样拼回");
        assert!(
            boxes.len() >= 6,
            "应按标题/段落/列表/表格/代码块拆分: {boxes:?}"
        );
        assert!(boxes[0].starts_with("# 标题"));
        assert!(
            boxes
                .iter()
                .any(|b| b.starts_with("```rust") && b.contains("```\n"))
        );
        assert!(boxes.iter().any(|b| b.starts_with("| A | B |")));
        let list_boxes: Vec<&String> = boxes.iter().filter(|b| b.starts_with("- ")).collect();
        assert_eq!(list_boxes.len(), 1, "连续列表项合成一个列表盒子: {boxes:?}");
        assert!(list_boxes[0].contains("- 项一") && list_boxes[0].contains("- 项二"));
        assert!(boxes.last().unwrap().starts_with("结尾段落"));

        // 文末追加前的空行分隔应并进第一个内容盒子，不能先冒出一个空盒子。
        let append = "\n\n# 标题\n\n第一段\n";
        let boxes = split_markdown_boxes(append);
        assert_eq!(boxes.concat(), append);
        assert!(
            boxes[0].starts_with("\n\n# 标题"),
            "首个盒子应包含前导空行: {boxes:?}"
        );
    }

    #[test]
    fn insert_after_many_parses_resolves_and_formats_paragraphs() {
        let args = serde_json::json!({
            "items": [
                { "anchor": "Second paragraph.", "content": "第二段。" },
                { "anchor": "Hello world.", "content": "你好世界。" }
            ]
        });
        let items = parse_insert_after_many(&args).unwrap();
        assert_eq!(items.len(), 2);
        let source = "# Title\n\nHello world.\n\nSecond paragraph.\n";
        let batch = resolve_insert_after_many(source, &items).unwrap();
        assert_eq!(batch.edits.len(), 2);
        assert!(
            batch.edits[0].start < batch.edits[1].start,
            "应按原文顺序排序"
        );
        let mut out = source.to_string();
        for edit in batch.edits.iter().rev() {
            out.replace_range(edit.start..edit.end, &edit.replacement);
        }
        assert_eq!(
            out,
            "# Title\n\nHello world.\n\n你好世界。\n\nSecond paragraph.\n\n第二段。\n"
        );
        assert!(batch.added_chars > 0);
    }

    #[test]
    fn insert_after_many_rejects_bad_or_duplicate_anchors_atomically() {
        let source = "# Title\n\nHello world.\n\nHello world.\n";
        let items = parse_insert_after_many(&serde_json::json!({
            "items": [{ "anchor": "Hello world.", "content": "你好世界。" }]
        }))
        .unwrap();
        let err = resolve_insert_after_many(source, &items).unwrap_err();
        assert!(err.contains("2 处"), "重复锚点应要求唯一定位: {err}");

        let items = parse_insert_after_many(&serde_json::json!({
            "items": [
                { "anchor": "Title", "content": "一" },
                { "anchor": "Title", "content": "二" }
            ]
        }))
        .unwrap();
        let err = resolve_insert_after_many("# Title\n", &items).unwrap_err();
        assert!(err.contains("同一位置") || err.contains("重叠"), "{err}");

        let items = parse_insert_after_many(&serde_json::json!({
            "items": [
                { "anchor": "Hello", "content": "一" },
                { "anchor": "Hello world", "content": "二" }
            ]
        }))
        .unwrap();
        let err = resolve_insert_after_many("Hello world\n", &items).unwrap_err();
        assert!(err.contains("重叠"), "重叠锚点应整批拒绝: {err}");

        let items = parse_insert_after_many(&serde_json::json!({
            "items": [
                { "anchor": "Hello", "content": "一" },
                { "anchor": "missing", "content": "二" }
            ]
        }))
        .unwrap();
        let err = resolve_insert_after_many("Hello\n", &items).unwrap_err();
        assert!(err.contains("items[1]") && err.contains("未找到"), "{err}");
    }

    #[test]
    fn typed_box_builds_skeleton_then_types_exact_text() {
        // 普通段落逐字出现。
        let plain = TypedBox::parse("# 标题\n\n");
        assert_eq!(plain.render(0), "");
        assert_eq!(plain.render(2), "# ");
        assert_eq!(plain.render(plain.total_chars()), "# 标题\n\n");

        // 代码块先放围栏骨架，再往里打代码。
        let code_text = "```rust\nfn main() {\n}\n```\n\n";
        let code = TypedBox::parse(code_text);
        let skeleton = code.render(0);
        assert!(
            skeleton.starts_with("```rust\n") && skeleton.ends_with("```\n\n"),
            "{skeleton:?}"
        );
        assert!(!skeleton.contains("fn main"), "骨架阶段不写代码内容");
        let mid = code.render(4);
        assert!(
            mid.contains("fn m") && mid.ends_with("\n```\n\n"),
            "{mid:?}"
        );
        assert_eq!(code.render(code.total_chars()), code_text);

        // 列表先铺所有符号，再逐项填空。
        let list_text = "- 第一项\n- 第二项\n\n";
        let list = TypedBox::parse(list_text);
        assert_eq!(list.render(0), "- \n- \n\n", "列表骨架应有全部符号");
        let mid = list.render(3);
        assert!(mid.starts_with("- 第一") && mid.contains("- \n"), "{mid:?}");
        assert_eq!(list.render(list.total_chars()), list_text);

        // 引用先铺 > 符号，再往后面写字。
        let quote_text = "> 引用第一行\n> 第二行\n";
        let quote = TypedBox::parse(quote_text);
        assert_eq!(quote.render(0), "> \n> \n");
        assert!(quote.render(4).starts_with("> 引用"));
        assert_eq!(quote.render(quote.total_chars()), quote_text);

        // 表格先铺整张空表，再按格填空。
        let table_text = "| A | B |\n| --- | --- |\n| 1 | 2 |\n\n";
        let table = TypedBox::parse(table_text);
        let skeleton = table.render(0);
        assert!(
            skeleton.contains("|  |  |"),
            "表格骨架应有空单元格: {skeleton:?}"
        );
        assert!(skeleton.contains("| --- | --- |"));
        assert!(
            !skeleton.contains("1"),
            "骨架阶段不应出现单元格文字: {skeleton:?}"
        );
        let mid = table.render(1);
        assert!(mid.contains("| A |  |"), "应按格逐字填文字: {mid:?}");
        assert_eq!(table.render(table.total_chars()), table_text);
    }

    #[test]
    fn parse_change_set_accepts_all_p0_ops_and_validates_errors() {
        let parsed = parse_change_set(&serde_json::json!({
            "base_revision": "7",
            "target_document": 12,
            "intent": " 改第二章代码 ",
            "mode": "propose",
            "ops": [
                { "op": "replace_range", "block": 1, "start": 0, "end": 2, "text": "新" },
                { "op": "insert_block_after", "block": 1, "content": "```python\nprint(1)\n```" },
                { "op": "insert_block_before", "block": 0, "content": "# 前言" },
                { "op": "replace_blocks", "start": 2, "end": 3, "content": "新块" },
                { "op": "delete_blocks", "start": 4, "end": 4 },
                { "op": "set_frontmatter", "content": "title: demo" },
                { "op": "insert_asset", "path": "img/a.png", "alt": "图" }
            ]
        }))
        .expect("合法变更集应解析成功");
        assert_eq!(parsed.base_revision, Some(7));
        assert_eq!(parsed.intent.as_deref(), Some("改第二章代码"));
        assert_eq!(parsed.target_selector().as_deref(), Some("12"));
        assert_eq!(parsed.mode, crate::host::ChangeMode::Propose);
        assert_eq!(parsed.ops.len(), 7);

        for (bad, needle) in [
            (serde_json::json!({ "ops": [] }), "base_revision"),
            (
                serde_json::json!({ "base_revision": -1, "ops": [] }),
                "base_revision",
            ),
            (serde_json::json!({ "base_revision": 1, "ops": [] }), "ops"),
            (
                serde_json::json!({ "base_revision": 1, "mode": "dryrun", "ops": [] }),
                "mode",
            ),
            (
                serde_json::json!({ "base_revision": 1, "ops": [{ "op": "unknown" }] }),
                "不支持",
            ),
            (
                serde_json::json!({ "base_revision": 1, "ops": [{ "op": "replace_range", "block": 0, "start": 0 }] }),
                "end",
            ),
            (
                serde_json::json!({ "base_revision": 1, "ops": [{ "op": "replace_blocks", "start": 0, "end": 1 }] }),
                "content",
            ),
        ] {
            let err = parse_change_set(&bad).unwrap_err();
            assert!(err.contains(needle), "错误信息应包含 {needle}：{err}");
        }
    }
}
