//! 「插入锚点」弹窗：按 `markdown-toolbar.html` 的 `anchorDlg` 结构 1:1 复现。
//!
//! 布局与尺寸对齐 `.md-box` + `.an-*`：
//! - 卡片宽 640（内容宽 592）、内边距 22/24/18、圆角 20；
//! - 头部 38×38 渐变锚点图标 + 标题「插入锚点」+ 副标题，右上角 30×30 关闭钮；
//! - 第一行两列（184 + 11 + 1fr）：「目标文档」（文件图标 + 下拉 + 倒三角）、
//!   「筛选标题」+「可选」标签（放大镜图标 + 关键词输入，40 高圆角 12 输入框）；
//! - 「目标标题」+ 右侧数量：`pill` 圆角 14 列表容器，标题项带 H1..H6 / ID 徽标、
//!   层级缩进、选中浮起底卡 + 右侧勾选勾；空态两行居中提示；
//! - 「自定义锚点 ID / 优先」与「显示文字 / 可选」双列 40 高输入框 + 下方说明小字；
//! - 「同时写入锚点节点」圆角选项卡（16×16 渐变复选框 + 内联 code 提示）；
//! - 「Markdown 预览」卡片（顶栏链接图标 + GitHub / Typora / VS Code 标注 + code_bg 代码区）；
//! - 底部左侧说明小字 + 右侧「取消」「插入链接」（37 高圆角 11，主题色渐变）。
//!
//! 色彩跟随当前 `Theme`：表面色取 `bg/panel/code_bg`，强调色取 `accent` 并按色相偏移
//! 派生渐变副色，浅色/深色以及用户自定义强调色下都与编辑器浑然一体。
//! 全部用 Rust + egui 图形原语绘制（底层 WGPU 渲染），不含任何 DOM/JS。

use super::super::paint::{paint_crisp_rounded_stroke, paint_gradient_rounded};
use super::super::toolbar_reference_icons;
use super::image_insert::paint_soft_shadow;
use super::*;

const CARD_W: f32 = 640.0;
const BODY_W: f32 = CARD_W - 24.0 * 2.0; // 592
const FIELD_H: f32 = 40.0;
const BUTTON_H: f32 = 37.0;
const ITEM_H: f32 = 34.0;
const ITEM_GAP: f32 = 2.0;
const LIST_MAX_H: f32 = 214.0;
const LABEL_FIELD_OFFSET: f32 = 23.0; // label 16 + margin 7

enum AnchorAction {
    None,
    Close,
    Confirm,
}

/// 主题协调调色板：结构/比例取自参考页 `.an-*`，颜色取自当前主题。
pub(super) struct AnPalette {
    pub(super) card: Color32,
    pub(super) card_border: Color32,
    pub(super) line: Color32,
    pub(super) line_strong: Color32,
    pub(super) pill: Color32,
    pub(super) pill_line: Color32,
    pub(super) input_bg: Color32,
    pub(super) hover_bg: Color32,
    pub(super) code_bg: Color32,
    pub(super) ink: Color32,
    pub(super) ink_soft: Color32,
    pub(super) muted: Color32,
    pub(super) primary: Color32,
    pub(super) primary2: Color32,
    pub(super) glow: Color32,
    pub(super) mask: Color32,
    pub(super) dark: bool,
}

impl AnPalette {
    pub(super) fn from_theme(theme: &Theme) -> Self {
        let dark = theme.kind.is_dark();
        let bg = theme.bg;
        let card = bg;
        // 深色下 hover_bg 比卡片略亮一档（对应网页 --hover-bg 比 --card 亮）；
        // 浅色下与卡片同为白底，靠 1px 边框区分。
        let hover_bg = if dark {
            bg.lerp_to_gamma(Color32::WHITE, 0.055)
        } else {
            bg
        };
        let pill = bg.lerp_to_gamma(theme.panel, if dark { 1.0 } else { 0.85 });
        let primary = theme.accent;
        Self {
            card,
            card_border: theme.border,
            line: bg.lerp_to_gamma(theme.border, 0.72),
            line_strong: theme.border,
            pill,
            pill_line: theme.border.lerp_to_gamma(primary, 0.12),
            input_bg: hover_bg,
            hover_bg,
            code_bg: theme.code_bg.lerp_to_gamma(bg, 0.35),
            ink: theme.text,
            ink_soft: theme.text.lerp_to_gamma(theme.dim, 0.42),
            muted: theme.dim.lerp_to_gamma(bg, 0.16),
            primary,
            primary2: shift_hue(primary, 26.0),
            glow: Color32::from_rgba_unmultiplied(
                primary.r(),
                primary.g(),
                primary.b(),
                if dark { 71 } else { 46 },
            ),
            mask: Color32::from_black_alpha(if dark { 150 } else { 56 }),
            dark,
        }
    }

    pub(super) fn rgba(&self, c: Color32, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
    }

    /// 禁用态降饱和：向卡片底色靠拢，模拟参考页 `.an-option.disabled{opacity:.62}`。
    pub(super) fn fade(&self, c: Color32, enabled: bool) -> Color32 {
        if enabled {
            c
        } else {
            c.lerp_to_gamma(self.card, 0.42)
        }
    }
}

/// RGB → HSV → 偏移色相后转回 RGB，让任意自定义强调色都能生成和谐的渐变副色。
fn shift_hue(c: Color32, degrees: f32) -> Color32 {
    let r = c.r() as f32 / 255.0;
    let g = c.g() as f32 / 255.0;
    let b = c.b() as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    if delta < 1e-5 {
        return c;
    }
    let mut h = if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    } * 60.0;
    h = (h + degrees).rem_euclid(360.0) / 60.0;
    let s = delta / max;
    let v = max;
    let i = h.floor() as i32;
    let f = h - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r2, g2, b2) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let to_u8 = |x: f32| (x * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(to_u8(r2), to_u8(g2), to_u8(b2))
}

/// 按筛选关键词过滤锚点列表，返回在 `anchors` 中的原始下标（保持文档顺序）。
pub(super) fn filtered_anchor_indices(
    anchors: &[crate::anchor::Anchor],
    query: &str,
) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    anchors
        .iter()
        .enumerate()
        .filter(|(_, a)| {
            if q.is_empty() {
                return true;
            }
            a.title.to_lowercase().contains(&q)
                || a.slug.to_lowercase().contains(&q)
                || a.label().to_lowercase().contains(&q)
        })
        .map(|(i, _)| i)
        .collect()
}

impl MarkdApp {
    /// 每帧在 `windows()` 中调用：渲染参考页同款锚点弹窗。
    pub(super) fn anchor_dialog_modal(&mut self, ctx: &egui::Context) {
        if !self.anchor_dialog.open {
            return;
        }
        // 列表按需加载：打开弹窗、切目标文件时重算一次（弹窗一开就不再编辑正文）。
        if !self.anchor_dialog.loaded || self.anchor_dialog.loaded_file != self.anchor_dialog.file {
            self.load_anchor_targets();
        }

        let pal = AnPalette::from_theme(&self.theme);
        let mut action = AnchorAction::None;

        let modal = egui::Modal::new(egui::Id::unique("markd_anchor_modal"))
            .backdrop_color(pal.mask)
            .frame(
                egui::Frame::new()
                    .fill(pal.card)
                    .stroke(egui::Stroke::new(1.0, pal.card_border))
                    .corner_radius(egui::CornerRadius::same(20))
                    .inner_margin(egui::Margin {
                        left: 24,
                        right: 24,
                        top: 22,
                        bottom: 18,
                    })
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 34],
                        blur: 86,
                        spread: 0,
                        color: if pal.dark {
                            Color32::from_black_alpha(170)
                        } else {
                            Color32::from_rgba_unmultiplied(30, 40, 100, 68)
                        },
                    }),
            )
            .show(ctx, |ui| {
                self.anchor_dialog_ui(ui, ctx, &pal, &mut action);
            });

        if modal.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = AnchorAction::Close;
        }

        match action {
            AnchorAction::None => {}
            AnchorAction::Close => self.anchor_dialog.open = false,
            AnchorAction::Confirm => self.confirm_anchor_dialog(),
        }
    }

    fn anchor_dialog_ui(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &AnPalette,
        action: &mut AnchorAction,
    ) {
        ui.set_width(BODY_W);
        ui.set_max_width(BODY_W);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        ui.style_mut().interaction.selectable_labels = false;

        let current_file = self.anchor_dialog.file.clone();
        let base = self
            .doc
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let file_label = match &current_file {
            None => "本文档".to_string(),
            Some(p) => match &base {
                Some(dir) => crate::image_insert::relative_to(dir, p),
                None => p
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
            },
        };
        let files = self.anchor_dialog.files.clone();

        // 头部（.md-head）：38×38 渐变图标 + 标题/副标题 + 右上角关闭按钮。
        self.anchor_dialog_header(ui, pal, action);
        ui.add_space(16.0);

        // 列表高度自适应内容并受视口预算约束，保证常规窗口整窗（含底部按钮）完整显示。
        let avail_h = ctx.content_rect().height();
        let visible_indices =
            filtered_anchor_indices(&self.anchor_dialog.anchors, &self.anchor_dialog.search);
        let natural_list_h =
            natural_list_height(&self.anchor_dialog.anchors, visible_indices.len());
        // 其它区块估算高度：第一行 63+14=77 + 列表标签 23 + 双输入列 86+13=99 + 选项卡 13+63=76 + 预览 13+86=99。
        let fixed_est: f32 = 77.0 + 23.0 + 99.0 + 76.0 + 99.0;
        let chrome_est: f32 = 38.0 + 16.0 + 70.0 + 40.0;
        let budget_for_list = (avail_h * 0.88 - fixed_est - chrome_est).clamp(68.0, LIST_MAX_H);
        let list_h = natural_list_h.min(budget_for_list).max(60.0);

        // 小窗口兜底：正文可滚动，底部按钮始终钉在弹窗底部可见。
        let body_budget = (avail_h * 0.86 - chrome_est).max(220.0);
        let mut enter_confirm = false;
        let mut confirm_valid = false;

        egui::ScrollArea::vertical()
            .id_salt("anchor_dialog_body_scroll")
            .max_height(body_budget)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(BODY_W);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                ui.style_mut().interaction.selectable_labels = false;

                // 1. .an-target：目标文档（184） + 筛选标题（1fr），gap 11。
                let (row, _) = ui.allocate_exact_size(
                    egui::vec2(BODY_W, LABEL_FIELD_OFFSET + FIELD_H),
                    egui::Sense::hover(),
                );
                let left_rect = egui::Rect::from_min_size(row.min, egui::vec2(184.0, row.height()));
                let right_rect = egui::Rect::from_min_size(
                    egui::pos2(row.left() + 184.0 + 11.0, row.top()),
                    egui::vec2(BODY_W - 184.0 - 11.0, row.height()),
                );

                let target_resp = {
                    let mut left_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(left_rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    left_ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    an_label(&left_ui, left_rect, "目标文档", None, pal);
                    left_ui.add_space(7.0);
                    target_doc_control(&mut left_ui, left_rect, &file_label, pal)
                };

                let search_resp = {
                    let mut right_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(right_rect)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    right_ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    an_label(&right_ui, right_rect, "筛选标题", Some("可选"), pal);
                    right_ui.add_space(7.0);
                    control_input(
                        &mut right_ui,
                        right_rect,
                        &mut self.anchor_dialog.search,
                        "输入标题关键词",
                        ("anchor_dialog", "search"),
                        pal,
                    )
                };

                // 目标文档下拉菜单挂在同一个按钮响应上（不会重复 interact）。
                let files_for_popup = files.clone();
                let current_for_popup = current_file.clone();
                target_doc_popup(&target_resp, &current_for_popup, &files_for_popup, self);

                // .an-target margin-bottom: 14px
                ui.add_space(14.0);

                // 2. 目标标题标签 + 右侧「N 个」数量。
                let (lbl_rect, _) =
                    ui.allocate_exact_size(egui::vec2(BODY_W, 16.0), egui::Sense::hover());
                an_label(
                    ui,
                    lbl_rect,
                    "目标标题",
                    Some(&format!("{} 个", self.anchor_dialog.anchors.len())),
                    pal,
                );
                ui.add_space(7.0);

                // 3. .an-list 标题列表。
                if let Some(orig_idx) =
                    anchor_list(ui, list_h, pal, &visible_indices, &self.anchor_dialog)
                {
                    self.anchor_dialog.picked = Some(orig_idx);
                    // 参考页：点击标题会清空自定义 ID，让标题锚点立即生效。
                    self.anchor_dialog.custom.clear();
                    self.anchor_dialog.insert_node = false;
                }

                // 4. .an-grid 自定义锚点 ID（优先） + 显示文字（可选）。
                ui.add_space(13.0);
                let grid_h = LABEL_FIELD_OFFSET + FIELD_H + 7.0 + 16.0;
                let (grid_row, _) =
                    ui.allocate_exact_size(egui::vec2(BODY_W, grid_h), egui::Sense::hover());
                let col_w = (BODY_W - 12.0) * 0.5;
                let g_left = egui::Rect::from_min_size(grid_row.min, egui::vec2(col_w, grid_h));
                let g_right = egui::Rect::from_min_size(
                    egui::pos2(grid_row.left() + col_w + 12.0, grid_row.top()),
                    egui::vec2(col_w, grid_h),
                );

                let (custom_resp, text_resp) = {
                    let mut g1 = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(g_left)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    g1.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    an_label(&g1, g_left, "自定义锚点 ID", Some("优先"), pal);
                    g1.add_space(7.0);
                    let cr = field_box(
                        &mut g1,
                        g_left,
                        &mut self.anchor_dialog.custom,
                        "留空则使用所选标题",
                        ("anchor_dialog", "custom"),
                        pal,
                    );
                    an_hint(
                        &g1,
                        g_left,
                        "建议使用英文、数字和连字符；填写后优先于标题。",
                        pal,
                    );

                    let mut g2 = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(g_right)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    g2.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    an_label(&g2, g_right, "显示文字", Some("可选"), pal);
                    g2.add_space(7.0);
                    let tr = field_box(
                        &mut g2,
                        g_right,
                        &mut self.anchor_dialog.text,
                        "留空则使用目标标题",
                        ("anchor_dialog", "text"),
                        pal,
                    );
                    an_hint(&g2, g_right, "插入到光标处的链接文案。", pal);
                    (cr, tr)
                };

                if self.anchor_dialog.focus_text {
                    text_resp.request_focus();
                    self.anchor_dialog.focus_text = false;
                }
                enter_confirm = ui.input(|i| i.key_pressed(egui::Key::Enter))
                    && (custom_resp.has_focus()
                        || text_resp.has_focus()
                        || search_resp.has_focus());

                // 计算当前目标 id / slug 与预览文案。
                let custom_norm = crate::anchor::normalize_id(&self.anchor_dialog.custom);
                let picked_anchor = self
                    .anchor_dialog
                    .picked
                    .and_then(|i| self.anchor_dialog.anchors.get(i));
                let slug = if !custom_norm.is_empty() {
                    custom_norm.clone()
                } else {
                    picked_anchor.map(|a| a.slug.clone()).unwrap_or_default()
                };
                let title = picked_anchor.map(|a| a.title.trim()).unwrap_or("");
                let display = {
                    let typed = self.anchor_dialog.text.trim();
                    if !typed.is_empty() {
                        typed.to_string()
                    } else if !title.is_empty() {
                        title.to_string()
                    } else if !slug.is_empty() {
                        slug.clone()
                    } else {
                        "锚点文字".to_string()
                    }
                };
                let href = match &current_file {
                    None => format!("#{slug}"),
                    Some(p) => format!("{}#{slug}", self.attachment_target(&p.to_string_lossy())),
                };
                let valid = !slug.is_empty();
                confirm_valid = valid;

                // 5. .an-option 同时写入锚点节点（标题已自带 ID 时禁用，与参考页一致）。
                let heading_only = picked_anchor.is_some() && custom_norm.is_empty();
                let can_node = current_file.is_none() && !heading_only;
                if !can_node {
                    self.anchor_dialog.insert_node = false;
                }
                let src = self.doc.source();
                let existing_id = !slug.is_empty()
                    && (src.contains(&format!("id=\"{slug}\""))
                        || src.contains(&format!("id='{slug}'")));
                anchor_option(
                    ui,
                    &mut self.anchor_dialog.insert_node,
                    can_node,
                    heading_only,
                    existing_id,
                    &slug,
                    pal,
                );

                // 6. .an-preview Markdown 预览卡片。
                ui.add_space(13.0);
                anchor_preview(ui, &display, &href, valid, pal);
            });

        // .md-foot：顶部 1px 分隔线 + 左侧说明 + 右侧「取消」「插入链接」（37 高圆角 11）。
        ui.add_space(18.0);
        let foot_line_y = ui.cursor().min.y;
        ui.painter().line_segment(
            [
                egui::pos2(ui.cursor().min.x, foot_line_y + 0.5),
                egui::pos2(ui.cursor().min.x + BODY_W, foot_line_y + 0.5),
            ],
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(14.0);

        let (foot, _) = ui.allocate_exact_size(egui::vec2(BODY_W, BUTTON_H), egui::Sense::hover());
        let note = "导出 Markdown 后，可在支持标题锚点的编辑器中跳转。";
        let ng = painter_mono_or_text(ui.painter(), note, 11.0, false, pal.muted);
        ui.painter().galley(
            egui::pos2(foot.left(), foot.center().y - ng.size().y * 0.5),
            ng,
            pal.muted,
        );

        let cancel_w = 36.0 + measure_w(ui.painter(), "取消", 12.5, false);
        let ok_w = 36.0 + measure_w(ui.painter(), "插入链接", 12.5, false);
        let ok_rect = egui::Rect::from_min_size(
            egui::pos2(foot.right() - ok_w, foot.top()),
            egui::vec2(ok_w, BUTTON_H),
        );
        let cancel_rect = egui::Rect::from_min_size(
            egui::pos2(ok_rect.left() - 10.0 - cancel_w, foot.top()),
            egui::vec2(cancel_w, BUTTON_H),
        );

        let cancel_resp = ui
            .interact(
                cancel_rect,
                ui.make_persistent_id("anchor_dialog_cancel"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let ok_resp = ui
            .interact(
                ok_rect,
                ui.make_persistent_id("anchor_dialog_confirm"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);

        paint_an_secondary_button(
            ui.painter(),
            cancel_rect,
            "取消",
            pal,
            cancel_resp.hovered(),
            cancel_resp.is_pointer_button_down_on(),
        );
        paint_an_primary_button(
            ui.painter(),
            ok_rect,
            "插入链接",
            pal,
            confirm_valid,
            ok_resp.hovered(),
            ok_resp.is_pointer_button_down_on(),
        );
        if cancel_resp.clicked() {
            *action = AnchorAction::Close;
        }
        if ok_resp.clicked() && confirm_valid {
            *action = AnchorAction::Confirm;
        }
        if enter_confirm && confirm_valid {
            *action = AnchorAction::Confirm;
        }
    }

    fn anchor_dialog_header(
        &mut self,
        ui: &mut egui::Ui,
        pal: &AnPalette,
        action: &mut AnchorAction,
    ) {
        let (head, _) = ui.allocate_exact_size(egui::vec2(BODY_W, 38.0), egui::Sense::hover());
        let icon_rect = egui::Rect::from_min_size(head.left_top(), egui::vec2(38.0, 38.0));
        paint_soft_shadow(ui.painter(), icon_rect, 12, pal.glow, 8.0, 18.0);
        paint_gradient_rounded(ui.painter(), icon_rect, 12, pal.primary, pal.primary2);
        ui.painter().rect_stroke(
            icon_rect.shrink(0.5),
            egui::CornerRadius::same(11),
            egui::Stroke::new(1.0, Color32::from_white_alpha(56)),
            egui::StrokeKind::Inside,
        );
        let _ = toolbar_reference_icons::paint_reference_icon(
            ui.painter(),
            egui::Rect::from_center_size(icon_rect.center(), egui::vec2(19.0, 19.0)),
            Color32::WHITE,
            "ref_anchor",
        );

        draw_text(
            ui.painter(),
            egui::pos2(icon_rect.right() + 12.0, head.top() + 0.5),
            "插入锚点",
            16.0,
            pal.ink,
            true,
        );
        draw_text(
            ui.painter(),
            egui::pos2(icon_rect.right() + 12.0, head.top() + 22.0),
            "选择标题或自定义位置，生成通用的文档内跳转链接。",
            12.0,
            pal.muted,
            false,
        );

        let close_rect = egui::Rect::from_min_size(
            egui::pos2(head.right() - 20.0, head.top() - 8.0),
            egui::vec2(30.0, 30.0),
        );
        let close_resp = ui
            .interact(
                close_rect,
                ui.make_persistent_id("anchor_dialog_close"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if close_resp.hovered() {
            ui.painter()
                .rect_filled(close_rect, egui::CornerRadius::same(9), pal.pill);
        }
        let c = if close_resp.hovered() {
            pal.primary
        } else {
            pal.muted
        };
        paint_close_x(ui.painter(), close_rect, c);
        if close_resp.clicked() {
            *action = AnchorAction::Close;
        }
    }
}

fn natural_list_height(anchors: &[crate::anchor::Anchor], visible_count: usize) -> f32 {
    if anchors.is_empty() {
        return 90.0; // 两行空态（padding 24×2 + 两行文字 ≈ 90）
    }
    if visible_count == 0 {
        return 62.0; // 「没有匹配的标题」单行空态
    }
    (visible_count as f32 * ITEM_H + (visible_count as f32 - 1.0).max(0.0) * ITEM_GAP) + 12.0
}

// ---------------------------------------------------------------------------
// 各组件绘制辅助
// ---------------------------------------------------------------------------

fn measure_w(painter: &egui::Painter, text: &str, size: f32, bold: bool) -> f32 {
    painter_galley_w(painter, text, size, bold)
}

fn painter_galley_w(painter: &egui::Painter, text: &str, size: f32, bold: bool) -> f32 {
    painter
        .layout_no_wrap(text.to_string(), font_of(size, bold), Color32::WHITE)
        .size()
        .x
}

fn font_of(size: f32, bold: bool) -> egui::FontId {
    if bold {
        egui::FontId::new(size, egui::FontFamily::Name("markd-bold".into()))
    } else {
        egui::FontId::proportional(size)
    }
}

fn painter_mono_or_text(
    painter: &egui::Painter,
    text: &str,
    size: f32,
    bold: bool,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    painter.layout_no_wrap(text.to_string(), font_of(size, bold), color)
}

fn draw_text(
    painter: &egui::Painter,
    pos: egui::Pos2,
    text: &str,
    size: f32,
    color: Color32,
    bold: bool,
) {
    let g = painter.layout_no_wrap(text.to_string(), font_of(size, bold), color);
    painter.galley(pos, g, color);
}

/// 单行文本超出宽度时按字符截断并加省略号（不折行）。
fn fit_galley(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    max_w: f32,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    // 颜色必须直接写进布局 job：`painter.galley(pos, galley, fallback)` 的
    // fallback 只给没带颜色的占位段兜底，不会覆盖 job 里已经烘进去的颜色。
    // 以前这里固定用 WHITE 排版，弹窗里两个走 fit_galley 的文案（目标文档
    // 下拉按钮、目标标题列表行）在白底/浅灰底上就成了几乎看不见的白字。
    let g = painter.layout_no_wrap(text.to_string(), font.clone(), color);
    if g.size().x <= max_w || text.is_empty() {
        return g;
    }
    let mut out = String::new();
    for ch in text.chars() {
        let candidate = format!("{out}{ch}…");
        let cw = painter
            .layout_no_wrap(candidate.clone(), font.clone(), color)
            .size()
            .x;
        if cw > max_w {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        out.push('…');
    }
    painter.layout_no_wrap(out, font, color)
}

/// `.an-label`：左侧 12px 半粗标题，右侧 `em` 小标签（10.5px muted）。
fn an_label(ui: &egui::Ui, rect: egui::Rect, left: &str, right_tag: Option<&str>, pal: &AnPalette) {
    draw_text(
        ui.painter(),
        egui::pos2(rect.left(), rect.top() + 1.0),
        left,
        12.0,
        pal.ink_soft,
        true,
    );
    if let Some(tag) = right_tag {
        let w = measure_w(ui.painter(), tag, 10.5, false);
        draw_text(
            ui.painter(),
            egui::pos2(rect.right() - w, rect.top() + 2.0),
            tag,
            10.5,
            pal.muted,
            false,
        );
    }
}

fn an_hint(ui: &egui::Ui, col_rect: egui::Rect, text: &str, pal: &AnPalette) {
    draw_text(
        ui.painter(),
        egui::pos2(
            col_rect.left(),
            col_rect.top() + LABEL_FIELD_OFFSET + FIELD_H + 7.0,
        ),
        text,
        11.0,
        pal.muted,
        false,
    );
}

fn control_border(ui: &egui::Ui, field: egui::Rect, radius: u8, focused: bool, pal: &AnPalette) {
    paint_crisp_rounded_stroke(
        ui.painter(),
        field,
        radius,
        1.0,
        if focused {
            pal.primary
        } else {
            pal.line_strong
        },
    );
    if focused {
        ui.painter().rect_stroke(
            field.expand(2.0),
            egui::CornerRadius::same(radius + 2),
            egui::Stroke::new(4.0, pal.glow),
            egui::StrokeKind::Middle,
        );
    }
}

/// `.an-control` 目标文档选择框：文件图标 + 当前目标名 + 倒三角。
fn target_doc_control(
    ui: &mut egui::Ui,
    col_rect: egui::Rect,
    label: &str,
    pal: &AnPalette,
) -> egui::Response {
    let ctrl_rect = egui::Rect::from_min_size(
        egui::pos2(col_rect.left(), col_rect.top() + LABEL_FIELD_OFFSET),
        egui::vec2(col_rect.width(), FIELD_H),
    );
    let id = ui.make_persistent_id("anchor_target_doc_btn");
    let resp = ui
        .interact(ctrl_rect, id, egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);

    ui.painter()
        .rect_filled(ctrl_rect, egui::CornerRadius::same(12), pal.input_bg);
    paint_crisp_rounded_stroke(
        ui.painter(),
        ctrl_rect,
        12,
        1.0,
        if resp.hovered() {
            pal.primary
        } else {
            pal.line_strong
        },
    );

    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(ctrl_rect.left() + 12.0 + 7.5, ctrl_rect.center().y),
        egui::vec2(15.0, 15.0),
    );
    let _ = toolbar_reference_icons::paint_reference_icon(
        ui.painter(),
        icon_rect,
        pal.muted,
        "ref_file",
    );

    let text_x = icon_rect.right() + 8.0;
    let max_w = (ctrl_rect.right() - 24.0) - text_x;
    let galley = fit_galley(
        ui.painter(),
        label,
        egui::FontId::proportional(12.5),
        max_w.max(20.0),
        pal.ink,
    );
    ui.painter().galley(
        egui::pos2(text_x, ctrl_rect.center().y - galley.size().y * 0.5),
        galley,
        pal.ink,
    );

    paint_chevron_down(
        ui.painter(),
        ctrl_rect.right() - 16.0,
        ctrl_rect.center().y,
        pal.muted,
    );
    resp
}

fn target_doc_popup(
    button_resp: &egui::Response,
    current_file: &Option<std::path::PathBuf>,
    files: &[(std::path::PathBuf, String)],
    app: &mut MarkdApp,
) {
    let pal = AnPalette::from_theme(&app.theme);
    egui::Popup::menu(button_resp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .gap(6.0)
        .width(260.0)
        .frame(
            egui::Frame::new()
                .fill(pal.card)
                .corner_radius(egui::CornerRadius::same(12))
                .stroke(egui::Stroke::new(1.0, pal.card_border))
                .inner_margin(egui::Margin::symmetric(6, 6))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 22,
                    spread: 0,
                    color: Color32::from_black_alpha(40),
                }),
        )
        .show(|ui| {
            ui.set_width(248.0);
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
            ui.style_mut().interaction.selectable_labels = false;
            let mut chosen: Option<Option<std::path::PathBuf>> = None;
            if doc_menu_item(ui, "本文档", current_file.is_none(), &pal) {
                chosen = Some(None);
            }
            for (p, name) in files {
                let on = current_file.as_deref() == Some(p.as_path());
                if doc_menu_item(ui, name, on, &pal) {
                    chosen = Some(Some(p.clone()));
                }
            }
            if files.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("（工作区里没有其它 Markdown 文件）")
                        .size(11.5)
                        .color(pal.muted),
                );
            }
            if let Some(file) = chosen {
                app.anchor_dialog.file = file;
                app.anchor_dialog.loaded = false;
                app.anchor_dialog.search.clear();
                app.anchor_dialog.custom.clear();
                app.anchor_dialog.insert_node = false;
                ui.close();
            }
        });
}

fn doc_menu_item(ui: &mut egui::Ui, label: &str, on: bool, pal: &AnPalette) -> bool {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(248.0, 32.0), egui::Sense::click());
    let hov = resp.hovered();
    if on || hov {
        ui.painter().rect_filled(
            r,
            egui::CornerRadius::same(8),
            if on {
                pal.pill.lerp_to_gamma(pal.primary, 0.12)
            } else {
                pal.pill
            },
        );
    }
    let color = if on || hov { pal.primary } else { pal.ink };
    draw_text(
        ui.painter(),
        egui::pos2(r.left() + 10.0, r.center().y - 9.0),
        label,
        12.5,
        color,
        on,
    );
    if on {
        paint_check_tick(
            ui.painter(),
            r.right() - 18.0,
            r.center().y,
            12.0,
            pal.primary,
        );
    }
    resp.clicked()
}

/// `.an-control` 搜索输入框：放大镜图标 + 无边框 TextEdit + 聚焦 4px 光圈。
fn control_input(
    ui: &mut egui::Ui,
    col_rect: egui::Rect,
    value: &mut String,
    hint: &str,
    id_salt: (&str, &str),
    pal: &AnPalette,
) -> egui::Response {
    let field = egui::Rect::from_min_size(
        egui::pos2(col_rect.left(), col_rect.top() + LABEL_FIELD_OFFSET),
        egui::vec2(col_rect.width(), FIELD_H),
    );
    ui.painter()
        .rect_filled(field, egui::CornerRadius::same(12), pal.input_bg);

    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(field.left() + 12.0 + 7.5, field.center().y),
        egui::vec2(15.0, 15.0),
    );
    paint_search_icon(ui.painter(), icon_rect, pal.muted);

    let input_rect = egui::Rect::from_min_max(
        egui::pos2(icon_rect.right() + 8.0, field.top()),
        egui::pos2(field.right() - 10.0, field.bottom()),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(input_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 0.0;
    child.style_mut().visuals.weak_text_color = Some(pal.muted);
    child.style_mut().visuals.selection.bg_fill = pal.rgba(pal.primary, 70);
    child.style_mut().visuals.selection.stroke = egui::Stroke::new(1.0, pal.primary);
    let resp = child.add(
        egui::TextEdit::singleline(value)
            .id(ui.make_persistent_id(id_salt))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::same(0))
            .desired_width(input_rect.width())
            .hint_text(hint)
            .font(egui::FontId::proportional(12.5))
            .text_color(pal.ink),
    );
    let focused = resp.has_focus();
    control_border(ui, field, 12, focused, pal);
    resp.on_hover_cursor(egui::CursorIcon::Text)
}

/// `.an-grid .md-field`：40 高、圆角 11、13px 字、13px 左右内边距。
fn field_box(
    ui: &mut egui::Ui,
    col_rect: egui::Rect,
    value: &mut String,
    hint: &str,
    id_salt: (&str, &str),
    pal: &AnPalette,
) -> egui::Response {
    let field = egui::Rect::from_min_size(
        egui::pos2(col_rect.left(), col_rect.top() + LABEL_FIELD_OFFSET),
        egui::vec2(col_rect.width(), FIELD_H),
    );
    ui.painter()
        .rect_filled(field, egui::CornerRadius::same(11), pal.hover_bg);

    let input_rect = field.shrink2(egui::vec2(13.0, 0.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(input_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 0.0;
    child.style_mut().visuals.weak_text_color = Some(pal.muted);
    child.style_mut().visuals.selection.bg_fill = pal.rgba(pal.primary, 70);
    child.style_mut().visuals.selection.stroke = egui::Stroke::new(1.0, pal.primary);
    let resp = child.add(
        egui::TextEdit::singleline(value)
            .id(ui.make_persistent_id(id_salt))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::same(0))
            .desired_width(input_rect.width())
            .hint_text(hint)
            .font(egui::FontId::proportional(13.0))
            .text_color(pal.ink),
    );
    let focused = resp.has_focus();
    control_border(ui, field, 11, focused, pal);
    resp.on_hover_cursor(egui::CursorIcon::Text)
}

/// `.an-list` + `.an-item`：返回用户点击选中的 `anchors` 原始下标。
fn anchor_list(
    ui: &mut egui::Ui,
    list_h: f32,
    pal: &AnPalette,
    visible_indices: &[usize],
    dialog: &AnchorDialog,
) -> Option<usize> {
    let (list_rect, _) = ui.allocate_exact_size(egui::vec2(BODY_W, list_h), egui::Sense::hover());
    ui.painter()
        .rect_filled(list_rect, egui::CornerRadius::same(14), pal.pill);
    paint_crisp_rounded_stroke(ui.painter(), list_rect, 14, 1.0, pal.line);

    let inner = list_rect.shrink(6.0);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    child.style_mut().interaction.selectable_labels = false;

    if dialog.anchors.is_empty() {
        child.add_space(((list_h - 12.0 - 42.0) * 0.5).max(0.0));
        let (r, _) =
            child.allocate_exact_size(egui::vec2(inner.width(), 42.0), egui::Sense::hover());
        let line1 = "当前文档还没有标题";
        let line2 = "可在下方直接填写自定义锚点 ID";
        let w1 = measure_w(child.painter(), line1, 12.0, false);
        let w2 = measure_w(child.painter(), line2, 12.0, false);
        draw_text(
            child.painter(),
            egui::pos2(r.center().x - w1 * 0.5, r.top() + 1.0),
            line1,
            12.0,
            pal.muted,
            false,
        );
        draw_text(
            child.painter(),
            egui::pos2(r.center().x - w2 * 0.5, r.top() + 21.0),
            line2,
            12.0,
            pal.muted,
            false,
        );
        return None;
    }

    if visible_indices.is_empty() {
        child.add_space(((list_h - 12.0 - 24.0) * 0.5).max(0.0));
        let (r, _) =
            child.allocate_exact_size(egui::vec2(inner.width(), 24.0), egui::Sense::hover());
        let text = "没有匹配的标题";
        let w = measure_w(child.painter(), text, 12.0, false);
        draw_text(
            child.painter(),
            egui::pos2(r.center().x - w * 0.5, r.top() + 3.0),
            text,
            12.0,
            pal.muted,
            false,
        );
        return None;
    }

    let mut picked = None;
    egui::ScrollArea::vertical()
        .id_salt("anchor_dialog_list_scroll")
        .max_height(inner.height())
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.set_width(inner.width());
            ui.spacing_mut().item_spacing = egui::vec2(0.0, ITEM_GAP);
            for &orig_idx in visible_indices {
                let Some(a) = dialog.anchors.get(orig_idx) else {
                    continue;
                };
                let on = dialog.picked == Some(orig_idx);
                let lv = a.level.max(1);
                let indent = ((lv as f32 - 1.0) * 16.0).min(inner.width() * 0.4);
                let (row_r, resp) =
                    ui.allocate_exact_size(egui::vec2(inner.width(), ITEM_H), egui::Sense::click());
                let r = egui::Rect::from_min_size(
                    egui::pos2(row_r.left() + indent, row_r.top()),
                    egui::vec2((row_r.width() - indent).max(40.0), ITEM_H),
                );
                let hov = resp.hovered();
                if on {
                    paint_soft_shadow(
                        ui.painter(),
                        r,
                        10,
                        if pal.dark {
                            Color32::from_black_alpha(40)
                        } else {
                            Color32::from_rgba_unmultiplied(20, 30, 60, 18)
                        },
                        1.0,
                        3.0,
                    );
                    ui.painter()
                        .rect_filled(r, egui::CornerRadius::same(10), pal.hover_bg);
                    paint_crisp_rounded_stroke(ui.painter(), r, 10, 1.0, pal.pill_line);
                } else if hov {
                    ui.painter()
                        .rect_filled(r, egui::CornerRadius::same(10), pal.hover_bg);
                }

                // `.an-level` 徽标：H1..H6（显式 `<a id>` 锚点用 `ID`）。
                let badge_text = if a.explicit {
                    "ID".to_string()
                } else {
                    format!("H{lv}")
                };
                let bw = ui
                    .painter()
                    .layout_no_wrap(
                        badge_text.clone(),
                        egui::FontId::monospace(9.5),
                        Color32::WHITE,
                    )
                    .size()
                    .x
                    .max(12.0);
                let badge_w = 25.0_f32.max(bw + 10.0);
                let badge_rect = egui::Rect::from_center_size(
                    egui::pos2(r.left() + 10.0 + badge_w * 0.5, r.center().y),
                    egui::vec2(badge_w, 17.0),
                );
                ui.painter().rect_filled(
                    badge_rect,
                    egui::CornerRadius::same(6),
                    if on {
                        pal.rgba(pal.primary, if pal.dark { 71 } else { 46 })
                    } else {
                        pal.rgba(pal.muted, 30)
                    },
                );
                let bgalley = ui.painter().layout_no_wrap(
                    badge_text,
                    egui::FontId::monospace(9.5),
                    if on { pal.primary } else { pal.muted },
                );
                ui.painter().galley(
                    badge_rect.center() - bgalley.size() * 0.5,
                    bgalley,
                    if on { pal.primary } else { pal.muted },
                );

                let title = if a.title.trim().is_empty() {
                    a.slug.clone()
                } else {
                    a.title.clone()
                };
                let text_x = badge_rect.right() + 9.0;
                let max_text_w = (r.right() - 28.0) - text_x;
                let tcolor = if on || hov { pal.primary } else { pal.ink_soft };
                let tgalley = fit_galley(
                    ui.painter(),
                    &title,
                    font_of(12.5, on),
                    max_text_w.max(16.0),
                    tcolor,
                );
                ui.painter().galley(
                    egui::pos2(text_x, r.center().y - tgalley.size().y * 0.5),
                    tgalley,
                    tcolor,
                );

                if on {
                    paint_check_tick(
                        ui.painter(),
                        r.right() - 16.0,
                        r.center().y,
                        14.0,
                        pal.primary,
                    );
                }

                if resp.clicked() {
                    picked = Some(orig_idx);
                }
            }
        });

    picked
}

/// `.an-option`：同时写入锚点节点卡片（自定义复选框 + 说明与 code 小胶囊）。
fn anchor_option(
    ui: &mut egui::Ui,
    insert_node: &mut bool,
    can_node: bool,
    heading_only: bool,
    existing_id: bool,
    slug: &str,
    pal: &AnPalette,
) {
    ui.add_space(13.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(BODY_W, 63.0), egui::Sense::click());
    if can_node && resp.clicked() {
        *insert_node = !*insert_node;
    }
    if can_node {
        ui.ctx()
            .output_mut(|o| o.cursor_icon = egui::CursorIcon::Default);
    }

    let bg = if can_node && resp.hovered() {
        pal.hover_bg
    } else {
        pal.pill
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(13), pal.fade(bg, can_node));
    paint_crisp_rounded_stroke(
        ui.painter(),
        rect,
        13,
        1.0,
        pal.fade(
            if can_node && resp.hovered() {
                pal.card_border
            } else {
                pal.line
            },
            can_node,
        ),
    );

    // 16×16 自定义复选框。
    let box_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 12.0, rect.top() + 12.0),
        egui::vec2(16.0, 16.0),
    );
    if *insert_node && can_node {
        paint_soft_shadow(ui.painter(), box_rect, 5, pal.glow, 3.0, 9.0);
        paint_gradient_rounded(ui.painter(), box_rect, 5, pal.primary, pal.primary2);
        ui.painter().add(egui::Shape::line(
            vec![
                egui::pos2(box_rect.left() + 4.0, box_rect.top() + 8.4),
                egui::pos2(box_rect.left() + 6.8, box_rect.top() + 11.2),
                egui::pos2(box_rect.left() + 12.2, box_rect.top() + 4.8),
            ],
            egui::Stroke::new(2.0, Color32::WHITE),
        ));
    } else {
        ui.painter().rect_filled(
            box_rect,
            egui::CornerRadius::same(5),
            pal.fade(pal.hover_bg, can_node),
        );
        paint_crisp_rounded_stroke(
            ui.painter(),
            box_rect,
            5,
            1.5,
            pal.fade(pal.muted, can_node),
        );
    }

    let tx = box_rect.right() + 10.0;
    draw_text(
        ui.painter(),
        egui::pos2(tx, rect.top() + 10.0),
        "同时写入锚点节点",
        12.5,
        pal.fade(pal.ink, can_node),
        true,
    );

    let small_y = rect.top() + 32.0;
    if heading_only {
        draw_text(
            ui.painter(),
            egui::pos2(tx, small_y),
            "所选标题已自带锚点 ID，无需重复写入节点。",
            11.0,
            pal.muted,
            false,
        );
    } else if !can_node {
        draw_text(
            ui.painter(),
            egui::pos2(tx, small_y),
            "跨文件锚点直接使用目标文档的标题 ID，不在当前文档写入节点。",
            11.0,
            pal.muted,
            false,
        );
    } else if *insert_node && existing_id {
        let prefix = "ID ";
        let suffix = " 已存在，将只插入链接，避免重复 ID。";
        let w1 = measure_w(ui.painter(), prefix, 11.0, false);
        draw_text(
            ui.painter(),
            egui::pos2(tx, small_y),
            prefix,
            11.0,
            pal.muted,
            false,
        );
        let chip_end = draw_code_chip(ui.painter(), egui::pos2(tx + w1, small_y - 2.5), slug, pal);
        draw_text(
            ui.painter(),
            egui::pos2(chip_end + 1.0, small_y),
            suffix,
            11.0,
            pal.muted,
            false,
        );
    } else {
        let prefix = "在光标处额外写入 ";
        let suffix = "，适合自定义跳转位置。";
        let w1 = measure_w(ui.painter(), prefix, 11.0, false);
        draw_text(
            ui.painter(),
            egui::pos2(tx, small_y),
            prefix,
            11.0,
            pal.muted,
            false,
        );
        let short_id: String = if slug.is_empty() {
            "...".to_string()
        } else {
            slug.chars().take(10).collect()
        };
        let code = format!("<a id=\"{short_id}\"></a>");
        let chip_end = draw_code_chip(ui.painter(), egui::pos2(tx + w1, small_y - 2.5), &code, pal);
        draw_text(
            ui.painter(),
            egui::pos2(chip_end + 1.0, small_y),
            suffix,
            11.0,
            pal.muted,
            false,
        );
    }
}

/// `<code>` 内联小胶囊：code_bg 底、圆角 6、10.5px 等宽 primary 色文字，返回右缘 x。
fn draw_code_chip(painter: &egui::Painter, pos: egui::Pos2, code: &str, pal: &AnPalette) -> f32 {
    let g = painter.layout_no_wrap(code.to_string(), egui::FontId::monospace(10.5), pal.primary);
    let rect = egui::Rect::from_min_size(pos, egui::vec2(g.size().x + 10.0, 19.0));
    painter.rect_filled(rect, egui::CornerRadius::same(6), pal.code_bg);
    painter.galley(
        egui::pos2(rect.left() + 5.0, rect.center().y - g.size().y * 0.5),
        g,
        pal.primary,
    );
    rect.right()
}

/// `.an-preview`：顶栏链接图标 +「Markdown 预览」+ 右侧兼容标注 + code_bg 预览体。
fn anchor_preview(ui: &mut egui::Ui, display: &str, href: &str, valid: bool, pal: &AnPalette) {
    let inner_w = BODY_W - 24.0;
    let text = if valid {
        format!("[{display}]({href})")
    } else {
        "请选择目标标题，或填写自定义锚点 ID".to_string()
    };
    let tcolor = if valid { pal.ink_soft } else { pal.muted };
    let pre_galley = ui
        .painter()
        .layout(text, egui::FontId::monospace(11.5), tcolor, inner_w);
    let pre_h = (pre_galley.size().y + 22.0).max(44.0);
    let bar_h = 33.0;
    let total_h = bar_h + pre_h;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(BODY_W, total_h), egui::Sense::hover());

    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(14), pal.pill);
    let pre_top = rect.top() + bar_h;
    ui.painter().rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(rect.left() + 0.5, pre_top),
            egui::pos2(rect.right() - 0.5, rect.bottom() - 1.0),
        ),
        egui::CornerRadius::same(0),
        pal.code_bg,
    );
    ui.painter().line_segment(
        [
            egui::pos2(rect.left() + 1.0, pre_top),
            egui::pos2(rect.right() - 1.0, pre_top),
        ],
        egui::Stroke::new(1.0, pal.line),
    );
    paint_crisp_rounded_stroke(ui.painter(), rect, 14, 1.0, pal.line);

    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 12.0 + 6.5, rect.top() + bar_h * 0.5),
        egui::vec2(13.0, 13.0),
    );
    let _ = toolbar_reference_icons::paint_reference_icon(
        ui.painter(),
        icon_rect,
        pal.primary,
        "ref_link",
    );
    draw_text(
        ui.painter(),
        egui::pos2(icon_rect.right() + 7.0, rect.top() + 9.0),
        "Markdown 预览",
        11.0,
        pal.ink_soft,
        true,
    );
    let compat = "GitHub / Typora / VS Code";
    let cw = measure_w(ui.painter(), compat, 11.0, false);
    draw_text(
        ui.painter(),
        egui::pos2(rect.right() - 12.0 - cw, rect.top() + 9.0),
        compat,
        11.0,
        pal.muted,
        false,
    );

    ui.painter().galley(
        egui::pos2(rect.left() + 12.0, pre_top + 11.0),
        pre_galley,
        tcolor,
    );
}

// ---------------------------------------------------------------------------
// 按钮与矢量小图标
// ---------------------------------------------------------------------------

fn paint_an_secondary_button(
    painter: &egui::Painter,
    rect: egui::Rect,
    label: &str,
    pal: &AnPalette,
    hovered: bool,
    pressed: bool,
) {
    let rect = if pressed {
        egui::Rect::from_center_size(rect.center(), rect.size() * 0.96)
    } else if hovered {
        rect.translate(egui::vec2(0.0, -1.0))
    } else {
        rect
    };
    if hovered {
        paint_soft_shadow(painter, rect, 11, pal.glow, 4.0, 14.0);
    }
    painter.rect_filled(rect, egui::CornerRadius::same(11), pal.hover_bg);
    paint_crisp_rounded_stroke(
        painter,
        rect,
        11,
        1.0,
        if hovered {
            pal.primary
        } else {
            pal.card_border
        },
    );
    let color = if hovered { pal.primary } else { pal.ink_soft };
    let g = painter.layout_no_wrap(label.to_string(), egui::FontId::proportional(12.5), color);
    painter.galley(rect.center() - g.size() * 0.5, g, color);
}

fn paint_an_primary_button(
    painter: &egui::Painter,
    rect: egui::Rect,
    label: &str,
    pal: &AnPalette,
    enabled: bool,
    hovered: bool,
    pressed: bool,
) {
    let rect = if !enabled {
        rect
    } else if pressed {
        egui::Rect::from_center_size(rect.center(), rect.size() * 0.96)
    } else if hovered {
        rect.translate(egui::vec2(0.0, -1.0))
    } else {
        rect
    };
    if enabled {
        paint_soft_shadow(
            painter,
            rect,
            11,
            pal.rgba(pal.primary, if hovered { 128 } else { 97 }),
            if hovered { 10.0 } else { 8.0 },
            if hovered { 24.0 } else { 20.0 },
        );
        paint_gradient_rounded(painter, rect, 11, pal.primary, pal.primary2);
    } else {
        // `.btn.primary[disabled]{opacity:.48}`
        paint_gradient_rounded(
            painter,
            rect,
            11,
            pal.rgba(pal.primary, 122),
            pal.rgba(pal.primary2, 122),
        );
    }
    let color = Color32::from_white_alpha(if enabled { 255 } else { 220 });
    let g = painter.layout_no_wrap(label.to_string(), egui::FontId::proportional(12.5), color);
    painter.galley(rect.center() - g.size() * 0.5, g, color);
}

fn paint_close_x(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let c = rect.center();
    painter.add(egui::Shape::line(
        vec![
            egui::pos2(c.x - 4.5, c.y - 4.5),
            egui::pos2(c.x + 4.5, c.y + 4.5),
        ],
        egui::Stroke::new(1.6, color),
    ));
    painter.add(egui::Shape::line(
        vec![
            egui::pos2(c.x + 4.5, c.y - 4.5),
            egui::pos2(c.x - 4.5, c.y + 4.5),
        ],
        egui::Stroke::new(1.6, color),
    ));
}

fn paint_chevron_down(painter: &egui::Painter, cx: f32, cy: f32, color: Color32) {
    painter.add(egui::Shape::line(
        vec![
            egui::pos2(cx - 4.0, cy - 2.0),
            egui::pos2(cx, cy + 2.0),
            egui::pos2(cx + 4.0, cy - 2.0),
        ],
        egui::Stroke::new(1.7, color),
    ));
}

fn paint_search_icon(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let center = egui::pos2(rect.center().x - 1.2, rect.center().y - 1.2);
    painter.circle_stroke(center, 4.8, egui::Stroke::new(1.7, color));
    painter.line_segment(
        [
            egui::pos2(center.x + 3.5, center.y + 3.5),
            egui::pos2(rect.right() - 1.2, rect.bottom() - 1.2),
        ],
        egui::Stroke::new(1.7, color),
    );
}

fn paint_check_tick(painter: &egui::Painter, cx: f32, cy: f32, size: f32, color: Color32) {
    let s = size / 24.0;
    // SVG `<path d="M20 6 9 17l-5-5"/>`（24 视口）平移居中到 (cx, cy)。
    let p0 = egui::pos2(cx + 8.0 * s, cy - 6.0 * s);
    let p1 = egui::pos2(cx - 3.0 * s, cy + 5.0 * s);
    let p2 = egui::pos2(cx - 7.0 * s, cy - 0.5 * s);
    painter.add(egui::Shape::line(
        vec![p0, p1, p2],
        egui::Stroke::new(2.4 * s.max(0.8), color),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_follows_theme_accent_and_surface_colors() {
        for kind in [ThemeKind::Light, ThemeKind::Dark] {
            let t = Theme::get(kind);
            let pal = AnPalette::from_theme(&t);
            assert_eq!(pal.primary, t.accent, "强调色必须跟随 theme.accent");
            assert_eq!(pal.card, t.bg, "弹窗卡片底色必须跟随 theme.bg");
            assert_eq!(pal.ink, t.text, "主文字色必须跟随 theme.text");
            assert_ne!(pal.primary, pal.primary2, "渐变副色应与强调色形成色相偏移");
            if kind.is_dark() {
                assert!(
                    pal.hover_bg.r() > pal.card.r(),
                    "深色下输入框/选中底比卡片略亮"
                );
            }
        }

        // 自定义绿色强调色：primary 与 glow 都取该色，渐变副色保持同亮度族。
        let mut t = Theme::get(ThemeKind::Light);
        t.accent = Color32::from_rgb(22, 163, 74);
        let pal = AnPalette::from_theme(&t);
        assert_eq!(pal.primary, t.accent);
        assert_eq!(pal.glow, pal.rgba(t.accent, 46));
    }

    #[test]
    fn filtered_anchor_indices_matches_title_slug_case_insensitive() {
        let blocks = crate::ast::parse("# Getting Started\n\n## 安装指南\n\n### Install Step");
        let anchors = crate::anchor::collect(&blocks);
        assert_eq!(filtered_anchor_indices(&anchors, "").len(), 3);
        assert_eq!(filtered_anchor_indices(&anchors, "install"), vec![2]);
        assert_eq!(filtered_anchor_indices(&anchors, "started"), vec![0]);
        assert_eq!(filtered_anchor_indices(&anchors, "安装"), vec![1]);
        assert!(filtered_anchor_indices(&anchors, "不存在的词").is_empty());
    }
}
