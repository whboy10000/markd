//! P1 文档能力层：文档技能、显式记忆与文档工作流模板。
//!
//! 本模块只做数据与存储，不依赖 UI 外壳；`markd-ui-acp` 面板和
//! `markd-ui` 设置页共用同一套定义。

use crate::host::DocumentSnapshot;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// 文档技能 Skills
// ---------------------------------------------------------------------------

/// 一项文档技能。技能只描述“怎么做”和权限范围，真正的修改仍交给 ChangeSet。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SkillDef {
    pub id: String,
    pub name: String,
    pub description: String,
    /// 默认作用域：selection / section / document。
    pub scope: String,
    /// 权限说明（例如“读取当前文档”“只产生提案”）。
    pub permission: String,
    /// 发送给智能体的指令模板；`{{instruction}}` 会被替换为用户补充要求。
    pub prompt: String,
    /// 是否内置技能。
    #[serde(default)]
    pub builtin: bool,
    /// 本地导入技能时的来源文件路径。
    #[serde(default)]
    pub source_path: Option<String>,
}

impl SkillDef {
    /// 把技能指令与用户补充要求合并成最终 prompt。
    pub fn render_prompt(&self, user_extra: &str) -> String {
        let extra = user_extra.trim();
        if extra.is_empty() {
            self.prompt.trim().to_string()
        } else {
            self.prompt
                .trim()
                .replace("{{instruction}}", extra)
                .to_string()
        }
    }
}

fn skill(id: &str, name: &str, desc: &str, scope: &str, prompt: &str) -> SkillDef {
    SkillDef {
        id: id.to_string(),
        name: name.to_string(),
        description: desc.to_string(),
        scope: scope.to_string(),
        permission: "读取当前文档选区/相关块；修改以变更提案提交，由用户确认".to_string(),
        prompt: prompt.to_string(),
        builtin: true,
        source_path: None,
    }
}

/// 首批 10 个内置文档技能（P1-B1）。
pub fn builtin_skills() -> Vec<SkillDef> {
    vec![
        skill(
            "polish",
            "写作润色",
            "润色选中段落或当前章节，使表达更清晰流畅",
            "selection",
            "请润色当前选区（没有选区则润色当前章节），保持原意与 Markdown 结构不变，改进措辞、节奏和可读性。用 markd_get_selection / markd_get_blocks 读取原文，然后以 mode=propose 提交 markd_apply_changeset 变更提案，说明改动点。{{instruction}}",
        ),
        skill(
            "condense",
            "精简",
            "压缩选中内容，保留关键信息",
            "selection",
            "请精简当前选区的内容，删除重复与冗余表达，保留关键信息和 Markdown 结构。用 mode=propose 提交变更提案，并说明压缩后的字数变化。{{instruction}}",
        ),
        skill(
            "expand",
            "扩写",
            "把选中内容扩展成更完整的段落或三点说明",
            "selection",
            "请扩写当前选区，补充必要解释、例子或三点说明，不要编造来源。用 mode=propose 提交变更提案。{{instruction}}",
        ),
        skill(
            "translate",
            "翻译",
            "中英互译，保留 Markdown 结构与术语一致",
            "selection",
            "请翻译当前选区（没有选区则翻译当前章节/当前文档），自动判断目标语言，保留标题、列表、代码块、公式等 Markdown 结构。用 mode=propose 提交变更提案。{{instruction}}",
        ),
        skill(
            "proofread",
            "校对检查",
            "检查错别字、术语一致、标题层级与重复表达",
            "document",
            "请校对当前文档：检查错别字、标点、术语一致、标题层级、重复表达和明显事实/引用问题。先输出问题清单，再对确定要改的问题用 mode=propose 提交变更提案；不要直接覆盖。{{instruction}}",
        ),
        skill(
            "title_summary",
            "标题与摘要",
            "为当前文档生成或优化标题、摘要与描述",
            "document",
            "请根据当前文档内容生成/优化标题与摘要（包含可选的 Front Matter description）。先读取文档大纲和内容，再用 mode=propose 提交变更提案。{{instruction}}",
        ),
        skill(
            "outline",
            "提纲整理",
            "把长文整理成大纲，或从大纲扩写成文档",
            "document",
            "请整理当前文档的提纲：保留已有信息，统一标题层级与顺序，并为每节给出清晰标题。用 mode=propose 提交变更提案。{{instruction}}",
        ),
        skill(
            "table",
            "表格整理",
            "把杂乱文本转成规范的 Markdown 表格",
            "selection",
            "请把当前选区或当前章节中的结构化信息整理成 Markdown 表格，列名清晰、对齐规范。用 markd_insert_component 或 mode=propose 的 ChangeSet 提交提案。{{instruction}}",
        ),
        skill(
            "link_check",
            "引用与脚注检查",
            "检查链接、锚点、脚注与图片引用",
            "document",
            "请检查当前文档中的链接、锚点、脚注与图片引用，列出断开或疑似失效项；能自动修复的用 mode=propose 提交变更提案，不能确定的只给建议。{{instruction}}",
        ),
        skill(
            "code_example",
            "代码示例",
            "为说明补充带解释的代码块示例",
            "section",
            "请为当前章节补充或改进代码示例：使用围栏代码块、标注语言、保持示例可运行并配简短解释。用 mode=propose 提交变更提案。{{instruction}}",
        ),
    ]
}

/// 从目录加载本地技能（`.md` 文件，含简单 frontmatter）。
///
/// frontmatter 支持 `id` / `name` / `description` / `scope` / `permission`，
/// 正文作为 prompt；没有 frontmatter 时用文件名作为名称。解析失败的文件跳过。
pub fn load_skills_from_dir(dir: &Path) -> Vec<SkillDef> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
        })
        .collect();
    files.sort();
    let mut out = Vec::new();
    for path in files {
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Some(skill) = parse_skill_markdown(&path, &text)
        {
            out.push(skill);
        }
    }
    out
}

/// 解析单个技能 Markdown 文件。
pub fn parse_skill_markdown(path: &Path, text: &str) -> Option<SkillDef> {
    let text = text.replace("\r\n", "\n");
    let mut meta = std::collections::HashMap::new();
    let mut body = text.trim().to_string();
    if let Some(rest) = text.strip_prefix("---\n")
        && let Some(end) = rest.find("\n---\n").or_else(|| rest.find("\n---"))
    {
        let head = &rest[..end];
        let after = &rest[end + 4..];
        for line in head.lines() {
            if let Some((k, v)) = line.split_once(':') {
                meta.insert(
                    k.trim().to_lowercase(),
                    v.trim().trim_matches('"').trim_matches('\'').to_string(),
                );
            }
        }
        body = after.trim().to_string();
    }
    if body.is_empty() {
        return None;
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "custom-skill".to_string());
    let id = meta
        .get("id")
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| format!("local-{stem}"));
    let name = meta
        .get("name")
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| stem.clone());
    let description = meta
        .get("description")
        .cloned()
        .unwrap_or_else(|| "本地导入技能".to_string());
    let scope = meta
        .get("scope")
        .cloned()
        .unwrap_or_else(|| "selection".to_string());
    let permission = meta
        .get("permission")
        .cloned()
        .unwrap_or_else(|| "读取当前文档；修改以变更提案提交".to_string());
    Some(SkillDef {
        id,
        name,
        description,
        scope,
        permission,
        prompt: body,
        builtin: false,
        source_path: Some(path.display().to_string()),
    })
}

/// 合并内置技能、全局技能目录与可选工作区技能目录（按 id 去重，内置优先）。
pub fn load_all_skills(
    global_dir: Option<&Path>,
    workspace_dir: Option<&Path>,
    disabled: &[String],
) -> Vec<SkillDef> {
    let mut out = builtin_skills();
    for dir in [global_dir, workspace_dir].into_iter().flatten() {
        for s in load_skills_from_dir(dir) {
            if !out.iter().any(|x| x.id == s.id) {
                out.push(s);
            }
        }
    }
    out.retain(|s| !disabled.iter().any(|d| d == &s.id));
    out
}

// ---------------------------------------------------------------------------
// 显式记忆 Memory
// ---------------------------------------------------------------------------

/// 记忆作用域：本文档 / 当前工作区 / 全局。
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MemoryScope {
    #[default]
    Document,
    Workspace,
    Global,
}

impl MemoryScope {
    pub fn label(self) -> &'static str {
        match self {
            MemoryScope::Document => "本文档",
            MemoryScope::Workspace => "工作区",
            MemoryScope::Global => "全局",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            MemoryScope::Document => "document",
            MemoryScope::Workspace => "workspace",
            MemoryScope::Global => "global",
        }
    }
}

/// 一条用户显式保存的记忆。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MemoryEntry {
    pub id: String,
    pub scope: MemoryScope,
    pub text: String,
    /// 作用域为 `Document` 时的文档标识（路径或标题）。
    #[serde(default)]
    pub document: Option<String>,
    /// 作用域为 `Workspace` 时的工作区根目录。
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub created_at: i64,
}

fn default_true() -> bool {
    true
}

/// 基于 `memories.json` 的显式记忆存储（位于隔离的 `~/.markd/agent/memory`）。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MemoryStore {
    #[serde(default)]
    pub entries: Vec<MemoryEntry>,
    #[serde(skip)]
    seq: u64,
}

impl MemoryStore {
    /// 用一组条目构造临时只读视图（不负责写盘）。
    pub fn from_entries(entries: Vec<MemoryEntry>) -> Self {
        Self { entries, seq: 0 }
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建记忆目录失败：{e}"))?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| format!("保存记忆失败：{e}"))
    }

    fn next_id(&mut self) -> String {
        self.seq = self.seq.wrapping_add(1);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("mem-{now:x}-{}", self.seq)
    }

    /// 添加一条记忆，返回新条目的 id。空文本返回 None。
    pub fn add(
        &mut self,
        scope: MemoryScope,
        text: &str,
        document: Option<String>,
        workspace: Option<String>,
    ) -> Option<String> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let id = self.next_id();
        self.entries.push(MemoryEntry {
            id: id.clone(),
            scope,
            text: text.to_string(),
            document: document.filter(|s| !s.trim().is_empty()),
            workspace: workspace.filter(|s| !s.trim().is_empty()),
            enabled: true,
            created_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
        });
        Some(id)
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() != before
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> bool {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.enabled = enabled;
            true
        } else {
            false
        }
    }

    pub fn clear_scope(&mut self, scope: MemoryScope) {
        self.entries.retain(|e| e.scope != scope);
    }

    /// 取出适用于当前文档/工作区的已启用记忆（文档 → 工作区 → 全局），最多 `max` 条。
    pub fn applicable(
        &self,
        document: Option<&str>,
        workspace: Option<&str>,
        max: usize,
    ) -> Vec<MemoryEntry> {
        let mut out: Vec<MemoryEntry> = self
            .entries
            .iter()
            .filter(|e| e.enabled)
            .filter(|e| match e.scope {
                MemoryScope::Global => true,
                MemoryScope::Workspace => match (workspace, e.workspace.as_deref()) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a == b,
                    _ => false,
                },
                MemoryScope::Document => match (document, e.document.as_deref()) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a == b,
                    _ => false,
                },
            })
            .cloned()
            .collect();
        // 更具体的文档记忆优先，再按创建时间新到旧。
        out.sort_by_key(|e| {
            let rank = match e.scope {
                MemoryScope::Document => 0,
                MemoryScope::Workspace => 1,
                MemoryScope::Global => 2,
            };
            (rank, -e.created_at)
        });
        out.truncate(max);
        out
    }
}

/// 由快照拼出一个稳定的文档标识（优先保存路径，否则标题）。
pub fn document_memory_key(
    snapshot: &DocumentSnapshot,
    fallback_path: Option<&Path>,
) -> Option<String> {
    if let Some(p) = fallback_path {
        return Some(p.display().to_string());
    }
    let _ = snapshot;
    None
}

// ---------------------------------------------------------------------------
// 会话-文档绑定
// ---------------------------------------------------------------------------

/// 一个会话绑定的文档与工作区信息（持久化到 session_bindings.json）。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SessionBinding {
    #[serde(default)]
    pub document_id: Option<u64>,
    #[serde(default)]
    pub document_title: Option<String>,
    #[serde(default)]
    pub workspace_root: Option<String>,
}

/// 会话 id -> 绑定信息。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SessionBindings {
    #[serde(default)]
    pub sessions: std::collections::BTreeMap<String, SessionBinding>,
}

impl SessionBindings {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| format!("保存会话绑定失败：{e}"))
    }

    pub fn set(&mut self, session_id: &str, binding: SessionBinding) {
        self.sessions.insert(session_id.to_string(), binding);
    }

    pub fn remove(&mut self, session_id: &str) {
        self.sessions.remove(session_id);
    }
}

// ---------------------------------------------------------------------------
// 运行时能力快照（由 Markd 设置页注入面板）
// ---------------------------------------------------------------------------

/// 面板运行时看到的 P1 能力集合（技能、记忆、工作流）。
#[derive(Clone, Debug, Default)]
pub struct CapabilityRuntime {
    pub skills: Vec<SkillDef>,
    pub memories: Vec<MemoryEntry>,
    pub workflows: Vec<WorkflowTemplate>,
}

impl CapabilityRuntime {
    /// 内置默认能力：10 个文档技能 + 4 个工作流模板，记忆为空。
    pub fn builtin() -> Self {
        Self {
            skills: builtin_skills(),
            memories: Vec::new(),
            workflows: builtin_workflows(),
        }
    }

    /// 找到指定技能。
    pub fn skill(&self, id: &str) -> Option<&SkillDef> {
        self.skills.iter().find(|s| s.id == id)
    }
}

// ---------------------------------------------------------------------------
// 文档工作流模板 Workflows
// ---------------------------------------------------------------------------

/// 内置文档工作流模板（P1-C 只做模板，不开放脚本编辑）。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WorkflowTemplate {
    pub id: String,
    pub name: String,
    pub description: String,
    /// 触发方式说明：manual / export_before 等。
    pub trigger: String,
    pub prompt: String,
}

/// 4 个内置文档工作流模板。
pub fn builtin_workflows() -> Vec<WorkflowTemplate> {
    let wf = |id: &str, name: &str, desc: &str, prompt: &str| WorkflowTemplate {
        id: id.to_string(),
        name: name.to_string(),
        description: desc.to_string(),
        trigger: "manual".to_string(),
        prompt: prompt.to_string(),
    };
    vec![
        wf(
            "prepublish",
            "发布前检查",
            "检查 Front Matter、标题层级、断链、图片与术语一致，输出问题清单与修复提案",
            "请对当前文档执行「发布前检查」：检查 Front Matter 是否完整、标题层级是否连续、链接/锚点/图片引用是否有效、术语是否一致。先列出问题清单，再用 mode=propose 提交能确定修复项的变更提案；不要直接覆盖全文。",
        ),
        wf(
            "inbox",
            "整理收件箱笔记",
            "为当前笔记生成摘要、建议标题与标签，并整理结构",
            "请整理当前笔记：生成简短摘要与建议标题/标签，检查结构并给出整理后的版本。用 mode=propose 提交变更提案，并说明归档建议。",
        ),
        wf(
            "weekly",
            "周报 / 会议纪要整理",
            "从当前文档提取要点，生成结构化周报或会议纪要草稿",
            "请把当前文档整理成结构化周报/会议纪要：提取完成事项、进行中、风险与下一步。优先以 markd_create_document 新建草稿文档，或对当前文档以 mode=propose 提交提案。",
        ),
        wf(
            "bilingual",
            "双语对照",
            "为当前文档生成译文或双语对照版本",
            "请为当前文档生成双语对照版本：保持 Markdown 结构与代码块不变，原文与译文分段对照。以 mode=propose 提交提案，或新建独立文档草稿。",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_skills_cover_document_tasks_and_render_extra() {
        let skills = builtin_skills();
        assert_eq!(skills.len(), 10);
        for id in [
            "polish",
            "condense",
            "expand",
            "translate",
            "proofread",
            "title_summary",
            "outline",
            "table",
            "link_check",
            "code_example",
        ] {
            assert!(skills.iter().any(|s| s.id == id), "missing skill {id}");
        }
        let p = skills[0].render_prompt("更正式一点");
        assert!(p.contains("更正式一点"));
        assert!(!p.contains("{{instruction}}"));
    }

    #[test]
    fn local_skill_markdown_parses_frontmatter_and_without() {
        let s = parse_skill_markdown(
            Path::new("/tmp/foo.md"),
            "---\nid: my-rule\nname: 团队规范\nscope: document\ndescription: 按规范改写\n---\n请按规范改写。",
        )
        .unwrap();
        assert_eq!(s.id, "my-rule");
        assert_eq!(s.name, "团队规范");
        assert_eq!(s.scope, "document");
        assert_eq!(s.prompt, "请按规范改写。");
        assert!(!s.builtin);
        let plain = parse_skill_markdown(Path::new("/tmp/plain.md"), "直接作为 prompt").unwrap();
        assert_eq!(plain.id, "local-plain");
        assert_eq!(plain.prompt, "直接作为 prompt");
    }

    #[test]
    fn memory_store_scopes_add_remove_and_context_filter() {
        let dir = std::env::temp_dir().join(format!(
            "markd-cap-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("memories.json");
        let mut store = MemoryStore::load(&path);
        let a = store
            .add(
                MemoryScope::Document,
                "本文档代码统一 Rust",
                Some("doc-a".into()),
                None,
            )
            .unwrap();
        store.add(
            MemoryScope::Document,
            "另一篇的记忆",
            Some("doc-b".into()),
            None,
        );
        store.add(
            MemoryScope::Workspace,
            "术语 Agent 不译",
            None,
            Some("ws-1".into()),
        );
        store.add(MemoryScope::Global, "回答先给结论", None, None);
        store.save(&path).unwrap();

        let loaded = MemoryStore::load(&path);
        let got = loaded.applicable(Some("doc-a"), Some("ws-1"), 10);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].text, "本文档代码统一 Rust");
        assert!(got.iter().all(|e| e.text != "另一篇的记忆"));

        let mut store = loaded;
        assert!(store.set_enabled(&a, false));
        assert_eq!(
            store
                .applicable(Some("doc-a"), Some("ws-1"), 10)
                .iter()
                .filter(|e| e.text == "本文档代码统一 Rust")
                .count(),
            0
        );
        assert!(store.remove(&a));
        assert_eq!(store.applicable(Some("doc-a"), Some("ws-1"), 10).len(), 2);
        store.clear_scope(MemoryScope::Workspace);
        assert_eq!(store.applicable(None, None, 10).len(), 1);
    }

    #[test]
    fn builtin_workflows_have_four_templates() {
        let wf = builtin_workflows();
        assert_eq!(wf.len(), 4);
        assert!(wf.iter().any(|w| w.id == "prepublish"));
        assert!(wf.iter().all(|w| !w.prompt.trim().is_empty()));
    }
}
