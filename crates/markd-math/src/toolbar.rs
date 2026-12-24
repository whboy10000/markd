//! 公式工具条与插入入口的元数据。
//!
//! 高级选项卡里的「行内公式 / 代码块公式」按钮、右键菜单的公式条目、命令面板的
//! 模板文案都从这里取，避免 UI 层散落多份模板字符串；后续公式大重构只需改这一个 crate。

/// 旧版「公式」下拉盒的图标名（保留给仍引用它的旧代码 / 菜单项）。
pub const FORMULA_ICON: &str = "formula_compact";
/// 旧版「公式」下拉盒标题。
pub const FORMULA_LABEL: &str = "公式";
/// 旧版「公式」下拉盒悬停说明（已由三个独立按钮的 tooltip 取代）。
pub const FORMULA_TOOLTIP: &str = "公式：行内公式 / 代码块公式 / 化学公式";

/// 数学公式插入入口（高级选项卡拆成独立按钮后剩两种；化学公式见 [`crate::chem`]）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormulaInsertKind {
    /// `$E = mc^2$`
    Inline,
    /// `$$\nE = mc^2\n$$`
    Display,
}

impl FormulaInsertKind {
    /// 菜单里的展示顺序：行内 → 代码块。
    pub const ALL: [Self; 2] = [Self::Inline, Self::Display];

    /// 历史文案（与命令面板、右键菜单保持一致）。
    pub fn label(self) -> &'static str {
        match self {
            Self::Inline => "行内公式",
            Self::Display => "LaTeX公式块",
        }
    }

    /// 插入编辑器时写入的模板。
    pub fn template(self) -> &'static str {
        match self {
            Self::Inline => INLINE_TEMPLATE,
            Self::Display => DISPLAY_TEMPLATE,
        }
    }

    /// 右键菜单里展示的快捷键提示（与 `handle_shortcuts` 对齐）。
    pub fn shortcut_hint(self) -> &'static str {
        match self {
            Self::Inline => "",
            Self::Display => "⌥⌘B",
        }
    }
}

/// 行内公式模板。
pub const INLINE_TEMPLATE: &str = "$E = mc^2$";
/// 块级公式模板（多行围栏）。
pub const DISPLAY_TEMPLATE: &str = "$$\nE = mc^2\n$$";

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
    }

    #[test]
    fn remaining_kinds_have_unique_labels() {
        let labels: Vec<_> = FormulaInsertKind::ALL.iter().map(|k| k.label()).collect();
        assert_eq!(labels.len(), 2);
        assert_eq!(labels, ["行内公式", "LaTeX公式块"]);
        assert!(!labels.contains(&"math代码块公式"));
    }
}
