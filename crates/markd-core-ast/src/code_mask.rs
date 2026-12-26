//! 代码块 / 代码组敏感信息遮蔽（纯数据层）。
//!
//! 只在渲染阶段把敏感片段画成圆点，Markdown 源文保持原样。两种来源：
//! 1. 显式语法标记：行尾写 `// markd:mask`（也支持 `#`、`--`、`;`、
//!    `/* ... */`、`<!-- ... -->`），整行内容进入遮蔽区；
//! 2. 自动识别（可关闭）：常见密钥 / Token 格式与 `api_key = ...` 这类赋值。
//!
//! UI 层拿 [`analyze`] 返回的字节区间在原文排版上覆盖圆点，点击 / 悬停直接露出
//! 原文；复制、导出图片等分享场景用 [`masked_display_text`] 把敏感字符换成 `•`。

use regex::Regex;
use std::sync::OnceLock;

/// 遮蔽开关：主开关关闭时任何标记都不生效；`auto_detect` 控制正则自动识别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaskOptions {
    pub enabled: bool,
    pub auto_detect: bool,
}

impl Default for MaskOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_detect: true,
        }
    }
}

/// 需要遮蔽的字节区间（`start..end`，UTF-8 边界）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaskSegment {
    pub start: usize,
    pub end: usize,
}

/// 行尾显式标记：`markd:mask` 前面必须是常见注释开头（或整行只有标记）。
const MARKER: &str = "markd:mask";

/// 从 `line`（不含换行符）解析行尾显式遮蔽标记。
fn has_manual_marker(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let Some(pos) = lower.rfind(MARKER) else {
        return false;
    };
    let before = line[..pos].trim_end();
    let after = line[pos + MARKER.len()..].trim();
    let before_lower = before.to_ascii_lowercase();
    if before.is_empty() {
        // 整行只有标记：前面没有注释符也认。
        return after.is_empty();
    }
    let comment_open = ["//", "#", "--", ";", "rem"]
        .iter()
        .any(|op| before_lower.ends_with(op));
    let block_open = before_lower.ends_with("/*");
    let html_open = before_lower.ends_with("<!--");
    match after {
        "" => comment_open || block_open || html_open,
        "*/" => block_open,
        "-->" => html_open,
        _ => false,
    }
}

fn manual_spans(code: &str) -> Vec<MaskSegment> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    for raw in code.split_inclusive('\n') {
        let no_nl = raw.strip_suffix('\n').unwrap_or(raw);
        let line = no_nl.strip_suffix('\r').unwrap_or(no_nl);
        if has_manual_marker(line) {
            let lead = line.len() - line.trim_start().len();
            let trimmed_end = line.trim_end().len();
            if lead < trimmed_end {
                out.push(MaskSegment {
                    start: offset + lead,
                    end: offset + trimmed_end,
                });
            }
        }
        offset += raw.len();
    }
    out
}

struct AutoRule {
    re: Regex,
    /// 需要遮蔽的捕获组下标；0 表示整段匹配。
    group: usize,
    /// 赋值类规则跳过明显的占位符（`your_...` / `example` / `******`）。
    skip_placeholder: bool,
}

fn auto_rules() -> &'static [AutoRule] {
    static RULES: OnceLock<Vec<AutoRule>> = OnceLock::new();
    RULES.get_or_init(|| {
        let mk = |pattern: &str, group: usize, skip_placeholder: bool| AutoRule {
            re: Regex::new(pattern).expect("代码遮蔽正则必须合法"),
            group,
            skip_placeholder,
        };
        vec![
            // 常见厂商 / 平台 Token：OpenAI/Anthropic、Stripe、Google、AWS、
            // GitHub、Slack、JWT。
            mk(
                r"(?i)\b(?:(?:sk|rk)_(?:live|test)_[A-Za-z0-9]{16,}|sk-(?:proj-|ant-)?[A-Za-z0-9_-]{16,}|AIza[0-9A-Za-z_-]{35}|AKIA[0-9A-Z]{16}|ASIA[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|xox[baprs]-[A-Za-z0-9-]{10,}|eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,})",
                0,
                false,
            ),
            // HTTP Authorization: Bearer <token>
            mk(r"(?i)\bBearer\s+([A-Za-z0-9._~+/=-]{16,})", 1, false),
            // 赋值形式：api_key = "..." / token: ... / DB_PASSWORD=...
            // 键名必须以敏感词结尾（可带前缀），避免 tokenizer / password_len 误伤。
            mk(
                r#"(?i)\b[A-Za-z0-9_-]*(?:api[_-]?key|access[_-]?key|secret[_-]?key|client[_-]?secret|auth[_-]?token|access[_-]?token|refresh[_-]?token|id[_-]?token|secret|token|password|passwd)\s*[:=]\s*["']?([A-Za-z0-9_\-./+=~!@%^&*]{8,})"#,
                1,
                true,
            ),
        ]
    })
}

fn looks_placeholder(value: &str) -> bool {
    let v = value.trim_matches(|c| c == '"' || c == '\'');
    if v.is_empty() {
        return true;
    }
    let lower = v.to_ascii_lowercase();
    if lower.starts_with("your")
        || lower.starts_with("example")
        || lower.starts_with("changeme")
        || lower.starts_with("placeholder")
        || matches!(
            lower.as_str(),
            "undefined" | "null" | "none" | "true" | "false" | "todo"
        )
    {
        return true;
    }
    // 全是掩码字符 / 占位 x，没有实际信息。
    v.len() >= 8
        && v.chars()
            .all(|c| matches!(c, '*' | '•' | '.' | '_' | '-' | 'x' | 'X'))
}

fn auto_spans(code: &str) -> Vec<MaskSegment> {
    let mut out = Vec::new();
    for rule in auto_rules() {
        for caps in rule.re.captures_iter(code) {
            let Some(m) = caps.get(rule.group) else {
                continue;
            };
            if m.start() >= m.end() {
                continue;
            }
            if rule.skip_placeholder && looks_placeholder(m.as_str()) {
                continue;
            }
            out.push(MaskSegment {
                start: m.start(),
                end: m.end(),
            });
        }
    }
    out
}

/// 解析整个代码块的遮蔽区间（按字节排序并合并重叠）。
pub fn analyze(code: &str, options: MaskOptions) -> Vec<MaskSegment> {
    if !options.enabled || code.is_empty() {
        return Vec::new();
    }
    let manual = manual_spans(code);
    let mut spans = manual.clone();
    if options.auto_detect {
        spans.extend(auto_spans(code));
    }
    if spans.is_empty() {
        return spans;
    }
    spans.sort_by_key(|s| (s.start, s.end));
    let mut merged: Vec<MaskSegment> = Vec::with_capacity(spans.len());
    for s in spans {
        if let Some(last) = merged.last_mut()
            && s.start <= last.end
        {
            last.end = last.end.max(s.end);
            continue;
        }
        merged.push(s);
    }
    merged
}

/// 分享 / 导出用的静态遮蔽文本：遮蔽区内每个非空白字符替换成 `•`，
/// 保留空白、换行和字符个数，视觉上仍是等宽的一段占位。
pub fn masked_display_text(code: &str, options: MaskOptions) -> String {
    let spans = analyze(code, options);
    if spans.is_empty() {
        return code.to_string();
    }
    let mut out = String::with_capacity(code.len());
    let mut cursor = 0usize;
    for s in spans {
        if s.start < cursor || s.end > code.len() {
            continue;
        }
        out.push_str(&code[cursor..s.start]);
        for ch in code[s.start..s.end].chars() {
            if ch.is_whitespace() {
                out.push(ch);
            } else {
                out.push('•');
            }
        }
        cursor = s.end;
    }
    out.push_str(&code[cursor..]);
    out
}

/// 折叠摘要里的首行预览：先做遮蔽再截断，避免首行密钥从摘要里漏出去。
pub fn masked_snippet(code: &str, options: MaskOptions, max_chars: usize) -> String {
    let first = code.lines().next().unwrap_or("");
    let masked = masked_display_text(first, options);
    let trimmed = masked.trim();
    let mut snippet: String = trimmed.chars().take(max_chars).collect();
    if trimmed.chars().count() > max_chars {
        snippet.push('…');
    }
    snippet
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: MaskOptions = MaskOptions {
        enabled: true,
        auto_detect: true,
    };
    const MANUAL_ONLY: MaskOptions = MaskOptions {
        enabled: true,
        auto_detect: false,
    };

    #[test]
    fn manual_markers_cover_common_comment_styles() {
        let code = "\
API_KEY=sk-abcdefghijklmnop1234 // markd:mask
password: hunter2 # markd:mask
SELECT 1; -- markd:mask
<!-- secret --> <!-- markd:mask -->
/* block */ /* markd:mask */
const keep = 1;
";
        let spans = analyze(code, MANUAL_ONLY);
        assert_eq!(spans.len(), 5, "五行带标记的代码都应遮蔽：{spans:?}");
        let masked = masked_display_text(code, MANUAL_ONLY);
        assert!(!masked.contains("API_KEY"));
        assert!(!masked.contains("hunter2"));
        assert!(!masked.contains("markd:mask"));
        assert!(masked.contains("const keep = 1;"));
        assert_eq!(masked.chars().count(), code.chars().count());
        assert_eq!(masked.matches('\n').count(), code.matches('\n').count());
    }

    #[test]
    fn plain_mentions_and_non_markers_are_not_masked() {
        let code = "const note = \"markd:mask is the marker\";\nlet x = 1; // just a comment\n";
        assert!(analyze(code, MANUAL_ONLY).is_empty());
        // 标记后面还有别的文字时不认（避免误伤普通注释）。
        assert!(analyze("x = 1 // markd:mask later\n", MANUAL_ONLY).is_empty());
    }

    #[test]
    fn auto_detect_common_tokens_and_assignments() {
        let code = "\
OPENAI=sk-proj-abcdefghijklmnop1234
AWS=AKIAIOSFODNN7EXAMPLE
GH=ghp_abcdefghijklmnopqrstuvwxyz1234
AUTH=Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abcdefghijklmnop
API_KEY = \"super-secret-value-123\"
aws_secret_access_key = wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY
";
        let spans = analyze(code, ALL);
        assert!(spans.len() >= 6, "常见密钥与赋值都应被识别：{spans:?}");
        let masked = masked_display_text(code, ALL);
        for secret in [
            "sk-proj-abcdefghijklmnop1234",
            "AKIAIOSFODNN7EXAMPLE",
            "ghp_abcdefghijklmnopqrstuvwxyz1234",
            "eyJhbGciOiJIUzI1NiJ9",
            "super-secret-value-123",
            "wJalrXUtnFEMI",
        ] {
            assert!(
                !masked.contains(secret),
                "敏感内容仍泄漏：{secret}\n{masked}"
            );
        }
        // 代码本身的结构与键名保留，只遮蔽值。
        assert!(masked.contains("API_KEY = \""));
        assert!(masked.contains("aws_secret_access_key = "));
        let _ = spans;
    }

    #[test]
    fn placeholders_and_benign_assignments_are_not_masked() {
        let code = "\
API_KEY = \"your_api_key_here\"
TOKEN = \"********\"
PASSWORD = \"example_value\"
";
        let spans = analyze(code, ALL);
        assert!(spans.is_empty(), "占位符不应被自动遮蔽：{spans:?}");
        let code2 = "tokenizer = \"abcdefghijk\"\npassword_len = \"abcdefghijk\"\n";
        assert!(analyze(code2, ALL).is_empty(), "非敏感键名不应误伤");
    }

    #[test]
    fn disabled_options_leave_source_untouched() {
        let code = "API_KEY=sk-abcdefghijklmnop1234 // markd:mask\n";
        for opts in [
            MaskOptions {
                enabled: false,
                auto_detect: true,
            },
            MaskOptions {
                enabled: false,
                auto_detect: false,
            },
        ] {
            assert!(analyze(code, opts).is_empty());
            assert_eq!(masked_display_text(code, opts), code);
        }
    }

    #[test]
    fn masks_utf8_chinese_prefix_without_splitting_chars() {
        let code = "中文注释 API_KEY=sk-abcdefghijklmnop1234 结束\n";
        let spans = analyze(code, ALL);
        assert_eq!(spans.len(), 1);
        let masked = masked_display_text(code, ALL);
        assert!(masked.starts_with("中文注释 API_KEY="));
        assert!(masked.ends_with(" 结束\n"));
        assert_eq!(masked.chars().count(), code.chars().count());
    }

    #[test]
    fn snippet_masks_first_line_before_truncating() {
        let code = "API_KEY=sk-abcdefghijklmnop1234 // markd:mask\nprint(1)\n";
        let snippet = masked_snippet(code, MANUAL_ONLY, 28);
        assert!(!snippet.contains("sk-abcdefghijklmnop1234"));
        assert!(!snippet.contains("markd:mask"));
        assert!(snippet.chars().any(|c| c == '•'));

        let auto = masked_snippet("token = super-secret-value-1234567890", ALL, 12);
        assert!(
            !auto.contains("super-secret"),
            "摘要截断前必须先遮蔽：{auto}"
        );
    }
}
