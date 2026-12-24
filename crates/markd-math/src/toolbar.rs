//! 公式工具条与插入入口的元数据。
//!
//! 高级选项卡里的「公式」下拉、右键菜单的公式条目、命令面板的模板文案都从这里取，
//! 避免 UI 层散落多份模板字符串；后续公式大重构只需改这一个 crate。

/// 高级选项卡公式下拉盒的图标名（app 层按名字绘制 `f(x)` 图标）。
pub const FORMULA_ICON: &str = "formula_compact";
/// 下拉盒标题。
pub const FORMULA_LABEL: &str = "公式";
/// 下拉盒悬停说明。
pub const FORMULA_TOOLTIP: &str = "公式：行内 / LaTeX块 / math代码块";

/// 三种公式插入入口。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormulaInsertKind {
    /// `$E = mc^2$`
    Inline,
    /// `$$\nE = mc^2\n$$`
    Display,
    /// ```` ```math\n\frac{a}{b} = c\n``` ````
    MathFence,
}

impl FormulaInsertKind {
    /// 下拉/菜单里的展示顺序：行内 → LaTeX 块 → math 围栏。
    pub const ALL: [Self; 3] = [Self::Inline, Self::Display, Self::MathFence];

    /// 历史文案（与命令面板、右键菜单保持一致）。
    pub fn label(self) -> &'static str {
        match self {
            Self::Inline => "行内公式",
            Self::Display => "LaTeX公式块",
            Self::MathFence => "math代码块公式",
        }
    }

    /// 插入编辑器时写入的模板。
    pub fn template(self) -> &'static str {
        match self {
            Self::Inline => INLINE_TEMPLATE,
            Self::Display => DISPLAY_TEMPLATE,
            Self::MathFence => MATH_FENCE_TEMPLATE,
        }
    }

    /// 右键菜单里展示的快捷键提示（与 `handle_shortcuts` 对齐）。
    pub fn shortcut_hint(self) -> &'static str {
        match self {
            Self::Inline => "",
            Self::Display => "⌥⌘B",
            Self::MathFence => "",
        }
    }
}

/// 行内公式模板。
pub const INLINE_TEMPLATE: &str = "$E = mc^2$";
/// 块级公式模板（多行围栏）。
pub const DISPLAY_TEMPLATE: &str = "$$\nE = mc^2\n$$";
/// math 代码块模板。
pub const MATH_FENCE_TEMPLATE: &str = "```math\n\\frac{a}{b} = c\n```";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_are_rendered_as_math_by_syntax() {
        assert_eq!(
            crate::inline_math_tex(INLINE_TEMPLATE).as_deref(),
            Some("E = mc^2")
        );
        assert!(crate::display_math_tex(DISPLAY_TEMPLATE).is_some());
        assert_eq!(
            crate::math_fence_tex(MATH_FENCE_TEMPLATE).as_deref(),
            Some("\\frac{a}{b} = c\n")
        );
    }

    #[test]
    fn all_kinds_have_unique_labels() {
        let labels: Vec<_> = FormulaInsertKind::ALL.iter().map(|k| k.label()).collect();
        assert_eq!(labels.len(), 3);
        assert!(labels.contains(&"行内公式"));
        assert!(labels.contains(&"LaTeX公式块"));
        assert!(labels.contains(&"math代码块公式"));
    }
}
