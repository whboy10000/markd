//! 选中文字后的轻量快捷工具栏接入层：把 `markd-ui-selbar` 的视觉组件
//! 接到 Markd 的选区状态、主题配色与现有格式化命令上。

use super::MarkdApp;
use crate::features::Command;
use crate::theme::{Theme, ThemeKind};
use egui::Color32;
use markd_ui_selbar as selbar;

fn rgba(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

impl MarkdApp {
    fn selbar_style(theme: &Theme) -> selbar::Style {
        let dark = matches!(theme.kind, ThemeKind::Dark);
        let primary = if dark {
            Color32::from_rgb(0x8b, 0x93, 0xff)
        } else {
            theme.accent
        };
        selbar::Style {
            primary,
            primary_soft: Color32::from_rgb(0xc7, 0xcd, 0xff),
            bg: if dark {
                Color32::from_rgb(23, 30, 51)
            } else {
                Color32::from_rgb(255, 255, 255)
            },
            border: if dark {
                rgba(Color32::from_rgb(0x8b, 0x93, 0xff), 72)
            } else {
                rgba(primary, 52)
            },
            ink: if dark {
                Color32::from_rgb(0xdb, 0xe2, 0xf3)
            } else {
                theme.text
            },
            muted: if dark {
                Color32::from_rgb(0x8d, 0x98, 0xb3)
            } else {
                theme.dim
            },
            hover_bg: if dark {
                rgba(Color32::from_rgb(0x8b, 0x93, 0xff), 36)
            } else {
                rgba(primary, 23)
            },
            on_bg: if dark {
                rgba(Color32::from_rgb(0x8b, 0x93, 0xff), 48)
            } else {
                rgba(primary, 26)
            },
            on_border: if dark {
                rgba(Color32::from_rgb(0x8b, 0x93, 0xff), 82)
            } else {
                rgba(primary, 60)
            },
            menu_bg: if dark {
                Color32::from_rgb(23, 30, 51)
            } else {
                Color32::from_rgb(255, 255, 255)
            },
            menu_border: if dark {
                rgba(Color32::from_rgb(0x8b, 0x93, 0xff), 72)
            } else {
                theme.border
            },
            sep: if dark {
                rgba(Color32::from_rgb(0x8b, 0x93, 0xff), 40)
            } else {
                rgba(primary, 38)
            },
            tooltip_bg: if dark {
                Color32::from_rgb(0xe7, 0xeb, 0xf5)
            } else {
                Color32::from_rgb(0x1b, 0x22, 0x33)
            },
            tooltip_ink: if dark {
                Color32::from_rgb(0x1b, 0x22, 0x33)
            } else {
                Color32::from_rgb(255, 255, 255)
            },
            shadow: Color32::BLACK,
            dark,
        }
    }

    /// 根据当前选区在块源码里的位置推断按钮激活态（`.on`）和色条颜色。
    fn selbar_active(&self) -> selbar::ActiveFormats {
        let mut out = selbar::ActiveFormats::default();
        let Some((bi, a, z)) = (if let Some((ab, bc, hb, hc)) = self.editor.cross_sel {
            if ab == hb {
                Some((ab, bc.min(hc), bc.max(hc)))
            } else if ab < hb {
                Some((ab, bc, hc))
            } else {
                Some((hb, hc, bc))
            }
        } else if let Some((b, a, z)) = self.editor.last_sel {
            Some((b, a, z))
        } else {
            None
        }) else {
            return out;
        };
        let Some(block) = self.doc.blocks.get(bi) else {
            return out;
        };
        let plain: Vec<char> = block.plain().chars().collect();
        let (a, z) = (a.min(plain.len()), z.min(plain.len()));
        if a >= z {
            return out;
        }
        let text: String = plain[a..z].iter().collect();
        let src = block.source();
        let t = src.trim_start();
        out.bold = src.contains(&format!("**{text}**")) || src.contains(&format!("__{text}__"));
        out.italic = src.contains(&format!("<em>{text}</em>")) || src.contains(&format!("*{text}*"));
        out.underline = src.contains(&format!("{text}</u>")) && src.contains("<u");
        out.strike = src.contains(&format!("~~{text}~~"));
        out.inline_code = src.contains(&format!("`{text}`"));
        out.code_block = t.starts_with("```") || t.starts_with("~~~");
        out.unordered_list =
            t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") || t.starts_with("- [");
        let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
        out.ordered_list = digits > 0 && t[digits..].starts_with(". ");
        out.text_color = color_before(&src, &text, "color:");
        out.highlight_color = color_before(&src, &text, "background:");
        out.highlight_color = out.highlight_color.or_else(|| {
            src.contains(&format!("=={text}=="))
                .then_some(self.theme.highlight)
                .map(|c| [c.r(), c.g(), c.b()])
        });
        out
    }

    fn apply_selbar_action(&mut self, action: selbar::Action, ctx: &egui::Context) {
        match action {
            selbar::Action::Bold => self.execute(Command::Bold, ctx),
            selbar::Action::Italic => self.execute(Command::Italic, ctx),
            selbar::Action::Underline => self.execute(Command::Underline, ctx),
            selbar::Action::Strike => self.execute(Command::Strike, ctx),
            selbar::Action::InlineCode => self.execute(Command::Code, ctx),
            selbar::Action::OrderedList => self.execute(Command::Ordered, ctx),
            selbar::Action::UnorderedList => self.execute(Command::Bullet, ctx),
            selbar::Action::CodeBlock => self.execute(Command::CodeBlock, ctx),
            selbar::Action::TextColor(rgb) => self.apply_font_color_rgb(rgb),
            selbar::Action::Highlight(rgb) => self.apply_highlight_rgb(rgb),
            selbar::Action::ClearHighlight => self.clear_highlight(),
        }
        if self.editor.focus_req.is_none() {
            self.editor.focus_req = Some(self.editor.active);
        }
    }

    /// 每帧在所有面板之后绘制选中文字快捷工具栏（Foreground 层）。
    pub(super) fn selection_bar_overlay(&mut self, ctx: &egui::Context) {
        // 选区一变就重新允许显示（从滚动 / Esc / 点外部收起的态恢复）。
        let sig = (self.editor.cross_sel, self.editor.last_sel);
        if self.selbar.last_sig != Some(sig) {
            self.selbar.last_sig = Some(sig);
            self.selbar.dismissed = false;
            self.selbar.close_palette();
            self.selbar_anchor = None;
        }
        // 滚动时收起，直到选区发生变化（与参考网页 scroll 捕获阶段隐藏一致）。
        let off = self.editor.scroll_offset;
        if (off - self.selbar_scroll).abs() > 0.5 {
            self.selbar_scroll = off;
            self.selbar.dismissed = true;
            self.selbar.close_palette();
            self.selbar_anchor = None;
        }
        if self.config.source_mode {
            return;
        }
        if let Some(a) = self.editor.selbar_anchor {
            self.selbar_anchor = Some(a);
        }
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let over_ui = pointer.is_some_and(|p| {
            self.selbar.last_bar_rect.is_some_and(|r| r.contains(p))
                || self.selbar.last_pal_rect.is_some_and(|r| r.contains(p))
        });
        let live_sel = self.editor.cross_sel.is_some()
            || self.editor.sel.is_some_and(|(a, b)| a != b);
        // 点快捷栏 / 调色板可能让编辑框暂时失焦、活动块选区消失；
        // 只要还按在浮层里就用 `last_sel` + 缓存的锚点把工具栏撑住。
        let has_sel = live_sel || (over_ui && self.editor.last_sel.is_some());
        let Some(anchor) = self.selbar_anchor else {
            return;
        };
        if !has_sel || self.selbar.dismissed {
            if !over_ui && self.selbar.palette.is_none() {
                self.selbar_anchor = None;
            }
            return;
        }
        // 鼠标按住拖选期间隐藏；按在工具栏/调色板内部不算（否则点色块会被打断）。
        let down = ctx.input(|i| i.pointer.primary_down());
        if down && !over_ui {
            self.selbar.last_bar_rect = None;
            self.selbar.last_pal_rect = None;
            return;
        }
        let style = Self::selbar_style(&self.theme);
        let active = self.selbar_active();
        let action = selbar::show(ctx, &mut self.selbar, anchor, active, &style);
        if let Some(action) = action {
            self.apply_selbar_action(action, ctx);
            // 应用后把焦点还给活动块，后续还能继续用工具条或键盘操作。
            self.editor.focus_req = Some(self.editor.active);
        }
    }
}

/// 在选区文字之前最近的 `<span …>` 里取 `prop` 后的 `#rrggbb`。
fn color_before(src: &str, text: &str, prop: &str) -> Option<[u8; 3]> {
    let idx = src.find(text)?;
    let head = &src[..idx];
    let open = head.rfind("<span")?;
    let tail = &head[open..];
    let p = tail.rfind(prop)?;
    let rest = &tail[p + prop.len()..];
    let hash = rest.find('#')?;
    let hex = rest.get(hash + 1..hash + 7)?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some([
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    ])
}
