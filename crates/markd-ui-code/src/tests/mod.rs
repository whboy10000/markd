//! 代码域单元测试：语法高亮与语言表。

use crate::inline_code::*;
use crate::language::*;
use crate::syntax::*;
use egui::text::LayoutJob;
use egui::{Color32, FontFamily};
use markd_core::theme::{Theme, ThemeKind};

mod language;
mod syntax;

#[test]
fn global_default_inline_code_style_applies_to_plain_backticks_only() {
    use markd_core::inline_code::{InlineCodePreset, InlineCodeStyle};
    let theme = Theme::get(ThemeKind::Light);
    // 默认：普通反引号走主题旧紧凑样式。
    set_inline_code_default(InlineCodeStyle::Legacy);
    let legacy = resolve_code_visual(&theme, &InlineCodeStyle::Legacy);
    assert_eq!(legacy.fg, theme.inline_code_fg());
    assert_eq!(legacy.pad_x, PAD_X);

    // 设为「胶囊」预设：Legacy 跟随全局默认，显式预设不受影响。
    set_inline_code_default(InlineCodeStyle::Preset(InlineCodePreset::Pill));
    let followed = resolve_code_visual(&theme, &InlineCodeStyle::Legacy);
    let explicit = resolve_code_visual(&theme, &InlineCodeStyle::Preset(InlineCodePreset::Pill));
    assert_eq!(followed, explicit);
    assert_eq!(followed.radius, 999.0);
    assert!(followed.pad_x >= 10.0);
    // 显式别的预设保持自身样式。
    let outline = resolve_code_visual(&theme, &InlineCodeStyle::Preset(InlineCodePreset::Outline));
    assert_ne!(outline, followed);
    set_inline_code_default(InlineCodeStyle::Legacy);
}
