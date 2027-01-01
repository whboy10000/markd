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
        // 快捷栏统一走紫色主题：浅色用高饱和靛紫，深色用偏亮的薰衣草紫，
        // 与编辑器引用条 / 强调色的紫色调一致，不再跟随默认蓝色 accent。
        let primary = if dark {
            Color32::from_rgb(0xa7, 0x8b, 0xfa)
        } else {
            Color32::from_rgb(0x7c, 0x5c, 0xff)
        };
        let soft = if dark {
            Color32::from_rgb(0xc4, 0xb5, 0xfd)
        } else {
            Color32::from_rgb(0xa7, 0x8b, 0xfa)
        };
        selbar::Style {
            primary,
            primary_soft: soft,
            bg: if dark {
                Color32::from_rgb(0x23, 0x1c, 0x40)
            } else {
                Color32::from_rgb(0xff, 0xfd, 0xff)
            },
            border: rgba(primary, if dark { 104 } else { 72 }),
            ink: if dark {
                Color32::from_rgb(0xf0, 0xec, 0xff)
            } else {
                Color32::from_rgb(0x24, 0x1d, 0x40)
            },
            muted: if dark {
                Color32::from_rgb(0xab, 0xa1, 0xca)
            } else {
                Color32::from_rgb(0x72, 0x68, 0x91)
            },
            hover_bg: rgba(primary, if dark { 44 } else { 24 }),
            on_bg: rgba(primary, if dark { 66 } else { 34 }),
            on_border: rgba(primary, if dark { 136 } else { 104 }),
            menu_bg: if dark {
                Color32::from_rgb(0x23, 0x1c, 0x40)
            } else {
                Color32::from_rgb(0xff, 0xfd, 0xff)
            },
            menu_border: rgba(primary, if dark { 108 } else { 78 }),
            sep: rgba(primary, if dark { 52 } else { 40 }),
            tooltip_bg: if dark {
                Color32::from_rgb(0xf2, 0xed, 0xff)
            } else {
                Color32::from_rgb(0x2b, 0x1e, 0x52)
            },
            tooltip_ink: if dark {
                Color32::from_rgb(0x2b, 0x1e, 0x52)
            } else {
                Color32::from_rgb(0xf8, 0xf5, 0xff)
            },
            shadow: Color32::BLACK,
            dark,
        }
    }

    /// 根据当前选区在块源码里的位置推断按钮激活态（`.on`）和色条颜色。
    pub(super) fn selbar_active(&self) -> selbar::ActiveFormats {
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
        out.italic =
            src.contains(&format!("<em>{text}</em>")) || src.contains(&format!("*{text}*"));
        out.underline = src.contains(&format!("{text}</u>")) && src.contains("<u");
        out.strike = src.contains(&format!("~~{text}~~"));
        out.inline_code = src.contains(&format!("`{text}`"));
        out.superscript = src.contains(&format!("<sup>{text}</sup>"));
        out.subscript = src.contains(&format!("<sub>{text}</sub>"));
        out.code_block = t.starts_with("```") || t.starts_with("~~~");
        out.unordered_list = t.starts_with("- ")
            || t.starts_with("* ")
            || t.starts_with("+ ")
            || t.starts_with("- [");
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

    pub(super) fn apply_selbar_action(&mut self, action: selbar::Action, ctx: &egui::Context) {
        match action {
            selbar::Action::Ai => {
                // 记录选中内容并展开 AI 选区菜单（改写 / 精简 / 扩写 / 翻译 / 校对 / 解释 / 自定义）。
                let selected = crate::editor::selection_text(&self.doc, &self.editor)
                    .map(|(_, _, _, t)| t)
                    .unwrap_or_default();
                let mut quoted = String::new();
                let total = selected.chars().count();
                for ch in selected.chars().take(2000) {
                    quoted.push(ch);
                }
                if total > 2000 {
                    quoted.push_str("\n…（已截断）");
                }
                ctx.data_mut(|d| {
                    d.insert_temp(egui::Id::unique("markd_selbar_ai_menu"), true);
                    d.insert_temp(egui::Id::unique("markd_selbar_ai_text"), quoted);
                });
                return;
            }
            selbar::Action::Bold => self.execute(Command::Bold, ctx),
            selbar::Action::Italic => self.execute(Command::Italic, ctx),
            selbar::Action::Underline => self.execute(Command::Underline, ctx),
            selbar::Action::Strike => self.execute(Command::Strike, ctx),
            selbar::Action::InlineCode => self.execute(Command::Code, ctx),
            selbar::Action::Superscript => {
                crate::editor::wrap(&mut self.doc, &mut self.editor, "<sup>", "</sup>", true)
            }
            selbar::Action::Subscript => {
                crate::editor::wrap(&mut self.doc, &mut self.editor, "<sub>", "</sub>", true)
            }
            selbar::Action::OrderedList => self.execute(Command::Ordered, ctx),
            selbar::Action::UnorderedList => self.execute(Command::Bullet, ctx),
            selbar::Action::CodeBlock => self.execute(Command::CodeBlock, ctx),
            selbar::Action::TextColor(rgb) => self.apply_font_color_rgb(rgb),
            selbar::Action::Highlight(rgb) => self.apply_highlight_rgb(rgb),
            selbar::Action::ClearHighlight => self.clear_highlight(),
            selbar::Action::ClearFormat => {
                match crate::editor::clear_format_selection(&mut self.doc, &mut self.editor) {
                    crate::editor::ClearSelectionOutcome::Cleared => {
                        self.on_changed();
                        self.status = "已清除格式".to_string();
                    }
                    crate::editor::ClearSelectionOutcome::Unsupported => {
                        // 选区碰到暂不支持的格式：整篇不改，给一个轻提示即可。
                        self.notify(ctx, "暂不支持".to_string());
                    }
                    crate::editor::ClearSelectionOutcome::Nothing => {}
                }
            }
        }
        if self.editor.focus_req.is_none() {
            self.editor.focus_req = Some(self.editor.active);
        }
    }

    /// 收起快捷栏、清空调色板与所有缓存锚点（不改 `last_sig`）。
    fn hide_selection_bar(&mut self) {
        self.selbar.dismissed = true;
        self.selbar.close_palette();
        self.selbar.last_bar_rect = None;
        self.selbar.last_pal_rect = None;
        self.selbar_anchor = None;
        self.editor.selbar_anchor = None;
        self.editor.selbar_anchor_block = None;
    }

    /// 切换标签 / 返回主界面 / 打开别的文档：收起快捷栏并把当前选区标记为
    /// 「已处理」。否则新页签里残留的旧选区会在下一帧让快捷栏自己弹出来；
    /// 等用户重新作出选区（签名变化）后才允许再次显示。
    pub(super) fn reset_selection_bar(&mut self) {
        self.hide_selection_bar();
        self.selbar.last_sig = Some((self.editor.cross_sel, self.editor.last_sel));
    }

    /// 当前选区是否落在图片块里（单/多图段落、`<figure>` 图注块）。
    /// 选中图片时不弹出文字行内格式快捷栏。
    fn selection_touches_image(&self) -> bool {
        let is_image =
            |bi: usize| -> bool { self.doc.blocks.get(bi).is_some_and(|b| b.is_image_only()) };
        // 跨块选区按 plain 下标记录：检查选区经过的每个块。
        if let Some((ab, _, hb, _)) = self.editor.cross_sel {
            let lo = ab.min(hb);
            let hi = ab.max(hb);
            if (lo..=hi).any(is_image) {
                return true;
            }
        }
        // 活动块的键盘 / 全选选区。
        if let Some((bi, a, z)) = self.editor.last_sel
            && a < z
            && is_image(bi)
        {
            return true;
        }
        false
    }

    /// 当前选区是否落在整块代码区域里（代码块 / 代码组 / Front Matter / 图示）。
    /// 这类块不弹文字格式快捷栏：按钮对代码文本没有意义，还会挡住内容。
    ///
    /// 行内代码不再隐藏快捷栏——「清除格式」支持把行内代码退化成普通文字，
    /// 选中行内代码或包含它的句子时仍需弹出工具条。
    fn selection_touches_code(&self) -> bool {
        let code_block = |bi: usize| -> bool {
            self.doc.blocks.get(bi).is_some_and(|b| {
                matches!(
                    b,
                    crate::ast::Block::Code { .. }
                        | crate::ast::Block::CodeGroup { .. }
                        | crate::ast::Block::FrontMatter { .. }
                        | crate::ast::Block::Diagram { .. }
                )
            })
        };
        if let Some((ab, _, hb, _)) = self.editor.cross_sel {
            let lo = ab.min(hb);
            let hi = ab.max(hb);
            return (lo..=hi).any(code_block);
        }
        if let Some((bi, a, z)) = self.editor.last_sel
            && a < z
        {
            return code_block(bi);
        }
        false
    }

    /// 每帧在所有面板之后绘制选中文字快捷工具栏（Foreground 层）。
    ///
    /// `editor_bounds` 是当前主编辑区（CentralPanel 内容区）；快捷栏只在
    /// 主编辑区内显示：首页 / 主界面、只读状态、源码模式直接收起，锚点跑到
    /// 主编辑区外也收起，工具栏定位同样被夹在 `editor_bounds` 内。
    pub(super) fn selection_bar_overlay(
        &mut self,
        ctx: &egui::Context,
        editor_bounds: egui::Rect,
        show_home: bool,
    ) {
        if show_home
            || !editor_bounds.is_positive()
            || self.editor.read_only
            || self.config.source_mode
        {
            self.reset_selection_bar();
            return;
        }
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
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let over_ui = pointer.is_some_and(|p| {
            self.selbar.last_bar_rect.is_some_and(|r| r.contains(p))
                || self.selbar.last_pal_rect.is_some_and(|r| r.contains(p))
        });
        // 在快捷栏 / 调色板之外按下鼠标（工具条、选项卡、菜单、状态栏或正文空白）：
        // 立刻收起并标记 dismissed，直到选区真正变化才允许再次弹出。
        // 注意必须消费 `primary_pressed` 这一帧：若只在按住期间做 `down` 提前返回，
        // 松手后 `pressed_outside` 已不再成立，旧选区会让快捷栏重新冒出来（点工具条
        // 按钮时快捷栏盖到工具条上的根因）。
        let pressed_outside = !over_ui && ctx.input(|i| i.pointer.primary_pressed());
        if pressed_outside {
            // 按在主编辑区里可能是重新拖选同一段文字（选区坐标不变）：
            // 清掉「已处理选区」基线，松手后仍能正常弹出；按在工具条 / 标题栏等
            // 主编辑区外则保持 dismissed，直到选区真的变化才允许再显示。
            let press_in_editor = ctx
                .input(|i| i.pointer.press_origin().or(i.pointer.interact_pos()))
                .is_some_and(|p| editor_bounds.contains(p));
            self.hide_selection_bar();
            if press_in_editor {
                self.selbar.last_sig = None;
            }
            return;
        }
        // 选中代码内容时立即收起，并清掉缓存的旧锚点——
        // 只同步 `Some` 会让「先选正文、再选代码」时的选区快捷栏残留不消失。
        if self.selection_touches_code() || self.selection_touches_image() {
            self.hide_selection_bar();
            return;
        }
        if let Some(a) = self.editor.selbar_anchor {
            if editor_bounds.expand(1.0).contains(a.center()) {
                self.selbar_anchor = Some(a);
            } else {
                // 锚点落在主编辑区外（上一页签 / 布局变化残留）：不显示。
                self.hide_selection_bar();
                return;
            }
        } else if !over_ui && self.selbar.palette.is_none() {
            self.selbar_anchor = None;
        }
        let live_sel =
            self.editor.cross_sel.is_some() || self.editor.sel.is_some_and(|(a, b)| a != b);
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
        if !editor_bounds.expand(1.0).contains(anchor.center()) {
            self.hide_selection_bar();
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
        let action = selbar::show_in(ctx, &mut self.selbar, anchor, active, &style, editor_bounds);
        if let Some(action) = action {
            self.apply_selbar_action(action, ctx);
            // 应用后把焦点还给活动块，后续还能继续用工具条或键盘操作。
            self.editor.focus_req = Some(self.editor.active);
        }
        self.show_selbar_ai_menu(ctx);
    }

    /// P1：选区工具条 `✦ AI` 的菜单（改写/精简/扩写/翻译/校对/解释/自定义指令）。
    fn show_selbar_ai_menu(&mut self, ctx: &egui::Context) {
        let menu_id = egui::Id::unique("markd_selbar_ai_menu");
        if !ctx.data(|d| d.get_temp::<bool>(menu_id)).unwrap_or(false) {
            return;
        }
        let quoted = ctx
            .data(|d| d.get_temp::<String>(egui::Id::unique("markd_selbar_ai_text")))
            .unwrap_or_default();
        let anchor = self.selbar.last_bar_rect.unwrap_or_else(|| {
            egui::Rect::from_min_size(egui::pos2(120.0, 120.0), egui::vec2(10.0, 10.0))
        });
        let options: [(&str, &str); 7] = [
            ("改写", "polish"),
            ("精简", "condense"),
            ("扩写", "expand"),
            ("翻译", "translate"),
            ("校对", "proofread"),
            ("解释", "explain"),
            ("自定义指令…", "custom"),
        ];
        let mut picked: Option<&str> = None;
        let mut close = false;
        let area = egui::Area::new(egui::Id::unique("markd_selbar_ai_menu_area"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(anchor.left(), anchor.bottom() + 8.0))
            .interactable(true)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(self.theme.panel)
                    .stroke(egui::Stroke::new(1.0, self.theme.border))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_min_width(168.0);
                        for (label, id) in options {
                            let resp = ui.add(
                                egui::Button::new(
                                    egui::RichText::new(label).size(12.5).color(self.theme.text),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(egui::Stroke::NONE),
                            );
                            if resp.clicked() {
                                picked = Some(id);
                            }
                        }
                    });
            });
        if ctx.input(|i| i.pointer.any_pressed()) {
            let pos = ctx
                .input(|i| i.pointer.interact_pos())
                .unwrap_or(egui::Pos2::ZERO);
            if !area.response.rect.contains(pos) && !anchor.contains(pos) && picked.is_none() {
                close = true;
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && picked.is_none() {
            close = true;
        }
        if let Some(id) = picked {
            self.launch_selbar_ai_action(id, &quoted);
            close = true;
        }
        if close {
            ctx.data_mut(|d| d.insert_temp(menu_id, false));
        }
    }

    fn launch_selbar_ai_action(&mut self, id: &str, quoted: &str) {
        let quoted_block = quoted
            .lines()
            .map(|l| format!("> {l}"))
            .collect::<Vec<_>>()
            .join("\n");
        let prompt = match id {
            "explain" => format!(
                "请解释下面这段选中的内容，说明含义、关键概念及其在文档中的作用，不要直接改写原文：\n\n{quoted_block}\n\n"
            ),
            "custom" => format!("{quoted_block}\n\n"),
            skill_id => {
                let instruction = format!(
                    "以下是用户选中的内容：\n\n{quoted_block}\n\n请按技能要求处理；需要写回文档时使用 propose 模式生成变更提案。"
                );
                markd_ui_acp::capabilities::builtin_skills()
                    .into_iter()
                    .find(|s| s.id == skill_id)
                    .map(|s| s.render_prompt(&instruction))
                    .unwrap_or_else(|| instruction)
            }
        };
        self.markd_ai_input = prompt;
        self.markd_ai_focus = true;
        self.open_markd_ai_tab();
        self.reset_selection_bar();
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
