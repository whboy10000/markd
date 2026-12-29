//! Author: aurelianus <aurelianus@126.com>

//! 文档内查找 / 替换（弹窗），支持区分大小写与正则。
//!
//! 命中位置用「块下标 + 块可编辑文本里的字节区间」表示：块是渲染与编辑的最小单位，
//! 替换也只改命中的那个块（标题补 #、代码块补围栏），不会打乱其它块的解析。
//!
//! 快捷键：Cmd/Ctrl+F 打开查找，Ctrl+H（macOS 为 Ctrl+H / Cmd+Option+F）打开替换。

use crate::document::Document;
use crate::editor;
use crate::theme::Theme;
use egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, StrokeKind,
    Vec2,
};
use regex::Regex;

/// 命中上限：超大文档里「的」这类字符能匹配上万次，超出后不再收集，
/// 计数显示为上限值，避免弹窗一打开就卡住几秒。
const MAX_HITS: usize = 2000;

/// 单条命中：块下标 + 该块可编辑文本里的字节区间。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub block: usize,
    pub start: usize,
    pub end: usize,
}

/// 一次弹窗交互的结果，交给 app 去滚动/选中/刷新。
#[derive(Default)]
pub struct FindResult {
    /// 需要跳转并选中某条命中。
    pub jump: Option<Hit>,
    /// 文档被替换改过，app 需要刷新大纲和统计。
    pub changed: bool,
}

pub struct FindPanel {
    pub open: bool,
    /// 是否显示「替换为」一行（Ctrl+H 打开时为 true）。
    pub replace_row: bool,
    pub query: String,
    pub replacement: String,
    /// 查询按正则解释（否则按字面量）。
    pub regex: bool,
    /// 区分大小写。
    pub case: bool,
    /// 全字匹配（VS Code 的 `ab` 选项）。
    pub whole_word: bool,
    /// 替换时保留原命中文本的大小写风格（VS Code 的 `AB` 选项）。
    pub preserve_case: bool,
    pub hits: Vec<Hit>,
    /// 当前命中下标。
    pub current: usize,
    /// 计算命中时文档的修订号；文档一改就重算。
    rev: u64,
    /// 查询条件变了，本帧必须重算。
    stale: bool,
    /// 正则语法错误提示。
    pub error: Option<String>,
    /// 打开面板/切模式时把焦点放进查询框。
    focus: bool,
    /// 当前命中是否已被用户主动跳转过。输入查询只计数不跳转，首次点上一处/下一处
    /// 应先落在首条/末条命中，而不是跳过第一条。
    jumped: bool,
    /// 「已替换 N 处」这类临时提示。
    pub info: String,
}

impl Default for FindPanel {
    fn default() -> Self {
        Self {
            open: false,
            replace_row: false,
            query: String::new(),
            replacement: String::new(),
            regex: false,
            case: false,
            whole_word: false,
            preserve_case: false,
            hits: Vec::new(),
            current: 0,
            rev: 0,
            stale: true,
            error: None,
            focus: false,
            jumped: false,
            info: String::new(),
        }
    }
}

/// 逐块扫描命中：块数多时按块下标分片到多核，各片按原顺序合并。
///
/// 1000 万字（24 万块）串行全扫一遍 77ms，文档一改就要重算，改一次字卡一帧；
/// 8 线程分片后约 12ms。分片只是并行化同一套匹配规则，结果与串行逐条相同：
/// 每片各自的上限就是总上限，因此合并后截断得到的仍是「全局前 MAX_HITS 条」。
pub fn scan_hits(blocks: &[crate::ast::Block], re: &Regex) -> Vec<Hit> {
    let threads = if blocks.len() < 2048 {
        1
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get().min(8))
            .unwrap_or(1)
    };
    scan_hits_with(blocks, re, threads)
}

/// 大文档该开几条线程：< 2048 块时起线程比扫完还贵。
pub fn scan_hits_with(blocks: &[crate::ast::Block], re: &Regex, threads: usize) -> Vec<Hit> {
    let one = |lo: usize, src: &[crate::ast::Block]| -> Vec<Hit> {
        let mut v = Vec::new();
        for (k, b) in src.iter().enumerate() {
            let text = editor::block_buffer(b);
            for m in re.find_iter(&text) {
                if m.start() == m.end() {
                    continue; // 空匹配没有可替换的内容
                }
                v.push(Hit {
                    block: lo + k,
                    start: m.start(),
                    end: m.end(),
                });
                if v.len() >= MAX_HITS {
                    return v;
                }
            }
        }
        v
    };
    if threads < 2 {
        return one(0, blocks);
    }
    let chunk = blocks.len().div_ceil(threads);
    let mut parts: Vec<Vec<Hit>> = Vec::new();
    std::thread::scope(|s| {
        let handles: Vec<_> = blocks
            .chunks(chunk)
            .enumerate()
            .map(|(t, src)| {
                let lo = t * chunk;
                s.spawn(move || one(lo, src))
            })
            .collect();
        // 按 spawn 顺序 join：块下标天然递增，合并结果就是全局顺序。
        for h in handles {
            parts.push(h.join().unwrap_or_default());
        }
    });
    let mut hits: Vec<Hit> = Vec::new();
    for p in parts {
        hits.extend(p);
        if hits.len() >= MAX_HITS {
            break;
        }
    }
    hits.truncate(MAX_HITS);
    hits
}

impl FindPanel {
    /// 打开面板；`replace` = true 时同时显示替换行（Ctrl+H）。
    pub fn open_for(&mut self, replace: bool) {
        self.open = true;
        self.replace_row = replace;
        self.stale = true;
        self.focus = true;
        self.jumped = false;
        self.info.clear();
    }

    /// 真正用于匹配的正则：非正则模式把查询当字面量，不区分大小写时加 (?i)。
    fn build(&self) -> Result<Option<Regex>, String> {
        if self.query.is_empty() {
            return Ok(None);
        }
        let mut pat = if self.regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        if self.whole_word {
            pat = format!(r"\b(?:{pat})\b");
        }
        if !self.case {
            pat = format!("(?i){pat}");
        }
        if self.regex {
            // (?m) 让 ^ / $ 匹配每一行，代码块里的多行文本才好用
            pat = format!("(?m){pat}");
        }
        Regex::new(&pat).map(Some).map_err(|e| e.to_string())
    }

    /// 文档或查询条件变化后重算命中。空查询 / 非法正则直接清空。
    fn sync(&mut self, doc: &Document) {
        if !self.stale && self.rev == doc.rev {
            return;
        }
        self.stale = false;
        self.rev = doc.rev;
        self.hits.clear();
        self.error = None;
        let re = match self.build() {
            Ok(Some(re)) => re,
            Ok(None) => {
                self.current = 0;
                return;
            }
            Err(e) => {
                self.error = Some(e);
                self.current = 0;
                return;
            }
        };
        self.hits = scan_hits(&doc.blocks, &re);
        if self.current >= self.hits.len() {
            self.current = 0;
        }
    }

    /// 把命中的字节区间换成该块缓冲里的字符下标，供编辑器选中文字。
    pub fn hit_chars(&self, doc: &Document, hit: Hit) -> Option<(usize, usize)> {
        let b = doc.blocks.get(hit.block)?;
        let text = editor::block_buffer(b);
        let end = hit.end.min(text.len());
        let start = hit.start.min(end);
        Some((text[..start].chars().count(), text[..end].chars().count()))
    }

    /// 前后跳一条（会绕回另一端）。
    fn step(&mut self, delta: isize) -> Option<Hit> {
        if self.hits.is_empty() {
            return None;
        }
        let n = self.hits.len() as isize;
        self.current = (self.current as isize + delta).rem_euclid(n) as usize;
        self.hits.get(self.current).copied()
    }

    /// 导航按钮的跳转：输入查询后首次主动跳转，向下落首条、向上落末条；
    /// 之后再按常规前后步进。
    fn nav_jump(&mut self, delta: isize) -> Option<Hit> {
        if self.hits.is_empty() {
            return None;
        }
        if !self.jumped {
            self.jumped = true;
            if delta > 0 {
                self.current = 0;
                return self.hits.first().copied();
            }
            self.current = self.hits.len() - 1;
            return self.hits.last().copied();
        }
        self.step(delta)
    }

    /// 画查找 / 替换浮窗。命中跳转 / 替换结果通过返回值交给 app。
    ///
    /// 一个圆角大外盒包住左右两部分：左侧窄折叠按钮（展开态朝下并带主题色描边），
    /// 右侧上下两排内嵌圆角输入框——上排「查找 + Aa / ab / .* + 结果计数 + 上一处 /
    /// 下一处 / 关闭」，下排「替换 + AB 保留大小写 + 替换 / 全部替换」。
    /// 输入查找内容时只更新命中数量，不自动移动主编辑区；只有点击导航/替换按钮
    /// 或按 Enter 等主动操作才通过返回值跳转。颜色全部取自当前 `Theme`。
    pub fn show(&mut self, ctx: &egui::Context, doc: &mut Document, theme: &Theme) -> FindResult {
        let mut out = FindResult::default();
        if !self.open {
            return out;
        }
        self.sync(doc);

        let screen = ctx.content_rect();
        let pal = FindPalette::new(theme);
        let margin = 24.0_f32;
        let pad = 8.0_f32;
        let field_h = 32.0_f32;
        let row_gap = 5.0_f32;
        // 单一圆角外盒：左侧窄折叠按钮 + 右侧上下两排内嵌输入框（对齐参考图）。
        let left_col = 34.0_f32;
        let outer_w = 600.0_f32.min((screen.width() - margin * 2.0).max(280.0));
        let outer_h = pad * 2.0
            + field_h
            + if self.replace_row {
                row_gap + field_h
            } else {
                0.0
            };
        let x = (screen.right() - margin - outer_w)
            .max(screen.left() + 12.0)
            .round();
        // 放在工具条下方、编辑区右上角；窗口太矮时上移，避免卡片掉出屏幕。
        let y = (screen.top() + 172.0)
            .min((screen.bottom() - outer_h - 12.0).max(screen.top() + 12.0))
            .round();
        let pos = Pos2::new(x, y);

        let mut open = true;
        let mut next = false;
        let mut prev = false;
        let mut do_replace = false;
        let mut do_all = false;
        let mut pending_jump: Option<Hit> = None;
        let mut query_focused = false;
        let mut replace_focused = false;

        egui::Area::new(egui::Id::unique("markd_find_panel"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .interactable(true)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(outer_w, outer_h), Sense::hover());
                let p = ui.painter().with_clip_rect(rect.intersect(screen));
                let outer_rect = rect;

                // 单一大外盒：浅色为侧栏灰、深色为面板深灰，内嵌输入框再用编辑区底色提亮/压暗。
                let shadow = egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 28,
                    spread: 0,
                    color: pal.shadow,
                };
                p.add(shadow.as_shape(outer_rect, CornerRadius::same(14)));
                p.rect_filled(outer_rect, CornerRadius::same(14), pal.card);
                p.rect_stroke(
                    outer_rect,
                    CornerRadius::same(14),
                    Stroke::new(1.0, with_alpha(pal.border, 0.55)),
                    StrokeKind::Inside,
                );

                // 左侧折叠/展开按钮：收在同一个外盒里，展开态用主题强调色描边兜住。
                let toggle_rect = Rect::from_center_size(
                    Pos2::new(
                        outer_rect.left() + pad + left_col * 0.5,
                        outer_rect.center().y,
                    ),
                    Vec2::new(24.0, 30.0),
                );
                let toggle_resp = ui
                    .interact(
                        toggle_rect,
                        ui.make_persistent_id("markd_find_replace_toggle"),
                        Sense::click(),
                    )
                    .on_hover_text("显示/隐藏替换 (Ctrl+H)")
                    .on_hover_cursor(CursorIcon::PointingHand);
                if self.replace_row {
                    let fill = if toggle_resp.hovered() {
                        pal.hover
                    } else {
                        with_alpha(pal.primary, if pal.dark { 0.10 } else { 0.05 })
                    };
                    p.rect_filled(toggle_rect, CornerRadius::same(8), fill);
                    p.rect_stroke(
                        toggle_rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0, with_alpha(pal.primary, 0.55)),
                        StrokeKind::Inside,
                    );
                } else if toggle_resp.hovered() {
                    p.rect_filled(toggle_rect, CornerRadius::same(8), pal.hover);
                }
                paint_chevron(
                    &p,
                    toggle_rect.center(),
                    self.replace_row,
                    if toggle_resp.hovered() || self.replace_row {
                        pal.ink
                    } else {
                        pal.ink_soft
                    },
                );
                if toggle_resp.clicked() {
                    self.replace_row = !self.replace_row;
                    self.focus = true;
                }

                let content_left = outer_rect.left() + pad + left_col;
                let content_right = outer_rect.right() - pad;
                let top_y = outer_rect.top() + pad;
                let top_cy = top_y + field_h * 0.5;
                let top_bottom = top_y + field_h;

                // ── 上排右侧：计数文字、上一处 / 下一处、关闭 ──
                let close_rect = Rect::from_center_size(
                    Pos2::new(content_right - 14.0, top_cy),
                    Vec2::splat(28.0),
                );
                let down_rect = Rect::from_center_size(
                    Pos2::new(close_rect.left() - 4.0 - 14.0, top_cy),
                    Vec2::splat(28.0),
                );
                let up_rect = Rect::from_center_size(
                    Pos2::new(down_rect.left() - 2.0 - 14.0, top_cy),
                    Vec2::splat(28.0),
                );
                let status_w = 64.0_f32;
                let status_rect = Rect::from_min_size(
                    Pos2::new(up_rect.left() - 8.0 - status_w, top_y),
                    Vec2::new(status_w, field_h),
                );
                let search_group = Rect::from_min_max(
                    Pos2::new(content_left, top_y),
                    Pos2::new(status_rect.left() - 8.0, top_bottom),
                );

                // ── 上排搜索框：输入框 + 右侧内嵌三枚选项（Aa / ab / .*） ──
                p.rect_filled(search_group, CornerRadius::same(10), pal.field);

                let toggle_size = 26.0_f32;
                let toggle_gap = 2.0_f32;
                let toggles_w = toggle_size * 3.0 + toggle_gap * 2.0;
                let toggles_left = search_group.right() - 4.0 - toggles_w;
                let query_rect = Rect::from_min_max(
                    Pos2::new(search_group.left() + 10.0, top_y),
                    Pos2::new(toggles_left - 4.0, top_bottom),
                );
                let query_edit = egui::TextEdit::singleline(&mut self.query)
                    .id(egui::Id::unique("markd_find_query"))
                    .frame(egui::Frame::NONE)
                    .desired_width(query_rect.width())
                    .margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: 6,
                        bottom: 5,
                    })
                    .align(Align2::LEFT_CENTER)
                    .font(FontId::proportional(13.5))
                    .text_color(pal.ink)
                    .hint_text(egui::RichText::new("查找").color(pal.muted));
                let q_resp = ui.put(query_rect, query_edit);
                if self.focus {
                    q_resp.request_focus();
                    self.focus = false;
                }
                query_focused = q_resp.has_focus();
                if q_resp.changed() {
                    self.stale = true;
                    self.current = 0;
                    self.jumped = false;
                    self.info.clear();
                    self.sync(doc);
                    // 只在输入时更新命中数量，不自动跳转/选中主编辑区；
                    // 主编辑区只在用户点击上一处/下一处或替换按钮时移动。
                }
                p.rect_stroke(
                    search_group,
                    CornerRadius::same(10),
                    Stroke::new(
                        if query_focused { 1.25 } else { 1.0 },
                        if query_focused {
                            with_alpha(pal.primary, 0.78)
                        } else {
                            pal.field_border
                        },
                    ),
                    StrokeKind::Inside,
                );

                let options = [
                    ("Aa", self.case, "区分大小写"),
                    ("ab", self.whole_word, "全字匹配"),
                    (".*", self.regex, "正则表达式"),
                ];
                let mut clicked_option: Option<usize> = None;
                for (i, (label, on, tip)) in options.iter().enumerate() {
                    let cx =
                        toggles_left + i as f32 * (toggle_size + toggle_gap) + toggle_size * 0.5;
                    let r = Rect::from_center_size(Pos2::new(cx, top_cy), Vec2::splat(toggle_size));
                    let resp = ui
                        .interact(
                            r,
                            ui.make_persistent_id(("markd_find_option", i)),
                            Sense::click(),
                        )
                        .on_hover_text(*tip)
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if *on {
                        p.rect_filled(
                            r,
                            CornerRadius::same(7),
                            with_alpha(pal.primary, if pal.dark { 0.24 } else { 0.12 }),
                        );
                        p.rect_stroke(
                            r,
                            CornerRadius::same(7),
                            Stroke::new(1.0, with_alpha(pal.primary, 0.48)),
                            StrokeKind::Inside,
                        );
                    } else if resp.hovered() {
                        p.rect_filled(r, CornerRadius::same(7), pal.hover);
                    }
                    let color = if *on {
                        pal.primary
                    } else if resp.hovered() {
                        pal.ink
                    } else {
                        pal.ink_soft
                    };
                    let font = egui::FontId::proportional(if *label == "ab" { 12.0 } else { 12.5 });
                    let galley = p.layout_no_wrap((*label).to_string(), font, color);
                    let text_pos = Pos2::new(
                        r.center().x - galley.size().x * 0.5,
                        r.center().y - galley.size().y * 0.5,
                    );
                    p.galley(text_pos, galley, color);
                    if *label == "ab" {
                        // 图标式的下划线，呼应 VS Code 的「全字匹配」图标。
                        let y = r.center().y + 7.5;
                        p.line_segment(
                            [
                                Pos2::new(r.center().x - 6.5, y),
                                Pos2::new(r.center().x + 6.5, y),
                            ],
                            Stroke::new(1.1, color),
                        );
                    }
                    if resp.clicked() {
                        clicked_option = Some(i);
                    }
                }
                if let Some(idx) = clicked_option {
                    match idx {
                        0 => self.case = !self.case,
                        1 => self.whole_word = !self.whole_word,
                        2 => self.regex = !self.regex,
                        _ => {}
                    }
                    self.stale = true;
                    self.current = 0;
                    self.jumped = false;
                    self.info.clear();
                    self.sync(doc);
                    self.focus = true;
                }

                // ── 结果计数 / 状态 ──
                let status_text = if self.error.is_some() {
                    "正则错误".to_string()
                } else if !self.info.is_empty() {
                    self.info.clone()
                } else if self.query.is_empty() {
                    String::new()
                } else if self.hits.is_empty() {
                    "无结果".to_string()
                } else if self.hits.len() >= MAX_HITS {
                    format!("{}/{}", self.current.min(MAX_HITS - 1) + 1, MAX_HITS)
                } else {
                    format!(
                        "{}/{}",
                        self.current.min(self.hits.len() - 1) + 1,
                        self.hits.len()
                    )
                };
                let status_color = if self.error.is_some() {
                    pal.danger
                } else if !self.info.is_empty() {
                    pal.ink_soft
                } else if self.hits.is_empty() {
                    pal.muted
                } else {
                    pal.ink_soft
                };
                p.text(
                    Pos2::new(status_rect.right(), top_cy),
                    Align2::RIGHT_CENTER,
                    status_text,
                    FontId::proportional(12.0),
                    status_color,
                );
                if let Some(err) = &self.error {
                    ui.interact(
                        status_rect,
                        ui.make_persistent_id("markd_find_error"),
                        Sense::hover(),
                    )
                    .on_hover_text(format!("正则表达式错误：{err}"));
                }

                // ── 导航按钮与关闭 ──
                let can_nav = !self.hits.is_empty() && self.error.is_none();
                let up_resp = find_icon_button(
                    ui,
                    &p,
                    up_rect,
                    "markd_find_prev",
                    "上一处 (Shift+Enter)",
                    can_nav,
                    &pal,
                );
                paint_chevron_vertical(
                    &p,
                    up_rect.center(),
                    true,
                    if !can_nav {
                        with_alpha(pal.muted, 0.35)
                    } else if up_resp.hovered() {
                        pal.ink
                    } else {
                        pal.ink_soft
                    },
                );
                if up_resp.clicked() && can_nav {
                    prev = true;
                }
                let down_resp = find_icon_button(
                    ui,
                    &p,
                    down_rect,
                    "markd_find_next",
                    "下一处 (Enter)",
                    can_nav,
                    &pal,
                );
                paint_chevron_vertical(
                    &p,
                    down_rect.center(),
                    false,
                    if !can_nav {
                        with_alpha(pal.muted, 0.35)
                    } else if down_resp.hovered() {
                        pal.ink
                    } else {
                        pal.ink_soft
                    },
                );
                if down_resp.clicked() && can_nav {
                    next = true;
                }
                let close_resp = find_icon_button(
                    ui,
                    &p,
                    close_rect,
                    "markd_find_close",
                    "关闭 (Esc)",
                    true,
                    &pal,
                );
                paint_close_icon(
                    &p,
                    close_rect.center(),
                    if close_resp.hovered() {
                        pal.ink
                    } else {
                        pal.ink_soft
                    },
                );
                if close_resp.clicked() {
                    open = false;
                }

                // ── 下排替换行：替换输入框 + AB 保留大小写 + 替换 / 全部替换 ──
                if self.replace_row {
                    let y2 = top_bottom + row_gap;
                    let cy2 = y2 + field_h * 0.5;
                    let all_rect = Rect::from_center_size(
                        Pos2::new(content_right - 14.0, cy2),
                        Vec2::splat(28.0),
                    );
                    let one_rect = Rect::from_center_size(
                        Pos2::new(all_rect.left() - 4.0 - 14.0, cy2),
                        Vec2::splat(28.0),
                    );
                    let replace_group = Rect::from_min_max(
                        Pos2::new(content_left, y2),
                        Pos2::new(one_rect.left() - 8.0, y2 + field_h),
                    );
                    p.rect_filled(replace_group, CornerRadius::same(10), pal.field);

                    let preserve_rect = Rect::from_center_size(
                        Pos2::new(replace_group.right() - 4.0 - toggle_size * 0.5, cy2),
                        Vec2::splat(toggle_size),
                    );
                    let replace_rect = Rect::from_min_max(
                        Pos2::new(replace_group.left() + 10.0, y2),
                        Pos2::new(preserve_rect.left() - 4.0, y2 + field_h),
                    );
                    let replace_edit = egui::TextEdit::singleline(&mut self.replacement)
                        .id(egui::Id::unique("markd_find_replace_input"))
                        .frame(egui::Frame::NONE)
                        .desired_width(replace_rect.width())
                        .margin(egui::Margin {
                            left: 0,
                            right: 0,
                            top: 7,
                            bottom: 6,
                        })
                        .align(Align2::LEFT_CENTER)
                        .font(FontId::proportional(13.5))
                        .text_color(pal.ink)
                        .hint_text(egui::RichText::new("替换").color(pal.muted));
                    let r_resp = ui.put(replace_rect, replace_edit);
                    replace_focused = r_resp.has_focus();
                    if r_resp.changed() {
                        self.info.clear();
                    }
                    p.rect_stroke(
                        replace_group,
                        CornerRadius::same(10),
                        Stroke::new(
                            if replace_focused { 1.25 } else { 1.0 },
                            if replace_focused {
                                with_alpha(pal.primary, 0.78)
                            } else {
                                pal.field_border
                            },
                        ),
                        StrokeKind::Inside,
                    );

                    let preserve_resp = ui
                        .interact(
                            preserve_rect,
                            ui.make_persistent_id("markd_find_preserve_case"),
                            Sense::click(),
                        )
                        .on_hover_text("保留大小写")
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if self.preserve_case {
                        p.rect_filled(
                            preserve_rect,
                            CornerRadius::same(7),
                            with_alpha(pal.primary, if pal.dark { 0.24 } else { 0.12 }),
                        );
                        p.rect_stroke(
                            preserve_rect,
                            CornerRadius::same(7),
                            Stroke::new(1.0, with_alpha(pal.primary, 0.48)),
                            StrokeKind::Inside,
                        );
                    } else if preserve_resp.hovered() {
                        p.rect_filled(preserve_rect, CornerRadius::same(7), pal.hover);
                    }
                    let preserve_color = if self.preserve_case {
                        pal.primary
                    } else if preserve_resp.hovered() {
                        pal.ink
                    } else {
                        pal.ink_soft
                    };
                    let gal = p.layout_no_wrap(
                        "AB".to_string(),
                        FontId::proportional(11.5),
                        preserve_color,
                    );
                    p.galley(
                        Pos2::new(
                            preserve_rect.center().x - gal.size().x * 0.5,
                            preserve_rect.center().y - gal.size().y * 0.5,
                        ),
                        gal,
                        preserve_color,
                    );
                    if preserve_resp.clicked() {
                        self.preserve_case = !self.preserve_case;
                        self.info.clear();
                    }

                    let can_replace = !self.hits.is_empty() && self.error.is_none();
                    let one_resp = find_icon_button(
                        ui,
                        &p,
                        one_rect,
                        "markd_find_replace_btn",
                        "替换 (Enter)",
                        can_replace,
                        &pal,
                    );
                    paint_replace_icon(
                        &p,
                        one_rect.center(),
                        false,
                        if !can_replace {
                            with_alpha(pal.muted, 0.35)
                        } else if one_resp.hovered() {
                            pal.ink
                        } else {
                            pal.ink_soft
                        },
                    );
                    if one_resp.clicked() && can_replace {
                        do_replace = true;
                    }
                    let all_resp = find_icon_button(
                        ui,
                        &p,
                        all_rect,
                        "markd_find_replace_all_btn",
                        "全部替换",
                        can_replace,
                        &pal,
                    );
                    paint_replace_icon(
                        &p,
                        all_rect.center(),
                        true,
                        if !can_replace {
                            with_alpha(pal.muted, 0.35)
                        } else if all_resp.hovered() {
                            pal.ink
                        } else {
                            pal.ink_soft
                        },
                    );
                    if all_resp.clicked() && can_replace {
                        do_all = true;
                    }
                }
            });

        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let shift = ctx.input(|i| i.modifiers.shift);
        if enter && !esc {
            if replace_focused && self.replace_row {
                do_replace = true;
            } else if query_focused && !self.hits.is_empty() {
                if shift {
                    prev = true;
                } else {
                    next = true;
                }
            }
        }

        if prev {
            if let Some(h) = self.nav_jump(-1) {
                pending_jump = Some(h);
            }
        }
        if next {
            if let Some(h) = self.nav_jump(1) {
                pending_jump = Some(h);
            }
        }
        if do_replace && self.replace_current(doc) {
            out.changed = true;
            self.stale = true;
            self.sync(doc);
            pending_jump = self.hits.get(self.current).copied();
            self.jumped = pending_jump.is_some();
        }
        if do_all && self.replace_all(doc) > 0 {
            out.changed = true;
            self.stale = true;
            self.sync(doc);
        }
        out.jump = pending_jump;

        if esc || !open {
            self.open = false;
        }
        out
    }

    /// 替换当前命中：正则模式按 $1/${name} 展开，字面量模式原样插入；
    /// 打开「保留大小写」时按原命中文本的大小写风格转换替换文本。
    fn replace_current(&mut self, doc: &mut Document) -> bool {
        let Some(hit) = self.hits.get(self.current).copied() else {
            return false;
        };
        let Ok(Some(re)) = self.build() else {
            return false;
        };
        let Some(block) = doc.blocks.get(hit.block) else {
            return false;
        };
        let text = editor::block_buffer(block);
        if hit.end > text.len() || hit.start > hit.end {
            return false;
        }
        let matched = &text[hit.start..hit.end];
        let mut rep = if self.regex {
            let mut s = String::new();
            match re.captures_at(&text, hit.start) {
                Some(c) => {
                    c.expand(&self.replacement, &mut s);
                    s
                }
                None => self.replacement.clone(),
            }
        } else {
            self.replacement.clone()
        };
        if self.preserve_case {
            rep = preserve_case_replacement(&rep, matched);
        }
        let next = format!("{}{}{}", &text[..hit.start], rep, &text[hit.end..]);
        let src = editor::rebuild_source(block, &next);
        doc.record();
        doc.edit_block(hit.block, &src);
        self.stale = true;
        self.info = "已替换 1 处".to_string();
        true
    }

    /// 全部替换；返回替换处数。逐个命中展开替换串，才能正确应用「保留大小写」。
    fn replace_all(&mut self, doc: &mut Document) -> usize {
        let Ok(Some(re)) = self.build() else {
            return 0;
        };
        let mut edits: Vec<(usize, String)> = Vec::new();
        let mut total = 0;
        for (i, b) in doc.blocks.iter().enumerate() {
            let text = editor::block_buffer(b);
            let matches: Vec<_> = re
                .find_iter(&text)
                .filter(|m| m.start() != m.end())
                .collect();
            if matches.is_empty() {
                continue;
            }
            let mut new_text = String::new();
            let mut last = 0usize;
            for m in &matches {
                new_text.push_str(&text[last..m.start()]);
                let matched = &text[m.start()..m.end()];
                let mut rep = if self.regex {
                    let mut s = String::new();
                    if let Some(c) = re.captures_at(&text, m.start()) {
                        c.expand(&self.replacement, &mut s);
                    } else {
                        s.push_str(&self.replacement);
                    }
                    s
                } else {
                    self.replacement.clone()
                };
                if self.preserve_case {
                    rep = preserve_case_replacement(&rep, matched);
                }
                new_text.push_str(&rep);
                last = m.end();
            }
            new_text.push_str(&text[last..]);
            if new_text != text {
                total += matches.len();
                edits.push((i, editor::rebuild_source(b, &new_text)));
            }
        }
        if edits.is_empty() {
            return 0;
        }
        doc.record();
        for (i, src) in edits {
            doc.edit_block(i, &src);
        }
        self.stale = true;
        self.info = format!("已替换 {} 处", total);
        total
    }
}

/// 「保留大小写」：all upper → 全大写，all lower → 全小写，
/// 标题式（首字母大写其余小写）→ 替换文本也按标题式，其余原样。
fn preserve_case_replacement(replacement: &str, matched: &str) -> String {
    let letters: Vec<char> = matched
        .chars()
        .filter(|c| c.is_uppercase() || c.is_lowercase())
        .collect();
    if letters.is_empty() || replacement.chars().all(|c| !c.is_alphabetic()) {
        return replacement.to_string();
    }
    if letters.iter().all(|c| c.is_uppercase()) {
        return replacement.to_uppercase();
    }
    if letters.iter().all(|c| c.is_lowercase()) {
        return replacement.to_lowercase();
    }
    if letters[0].is_uppercase() && letters[1..].iter().all(|c| c.is_lowercase()) {
        let lowered = replacement.to_lowercase();
        let mut out = String::with_capacity(lowered.len());
        let mut first = true;
        for ch in lowered.chars() {
            if first && ch.is_alphabetic() {
                out.extend(ch.to_uppercase());
                first = false;
            } else {
                out.push(ch);
            }
        }
        return out;
    }
    replacement.to_string()
}

fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r(),
        c.g(),
        c.b(),
        ((c.a() as f32) * a.clamp(0.0, 1.0)).round() as u8,
    )
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

fn find_icon_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    id: &str,
    tip: &str,
    enabled: bool,
    pal: &FindPalette,
) -> egui::Response {
    let mut resp = ui.interact(rect, ui.make_persistent_id(id), Sense::click());
    if enabled {
        resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    let resp = resp.on_hover_text(tip);
    if enabled && resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(8), pal.hover);
    }
    resp
}

fn paint_chevron(p: &egui::Painter, center: Pos2, down: bool, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let s = 3.8;
    if down {
        p.line_segment(
            [
                Pos2::new(center.x - s, center.y - s * 0.35),
                Pos2::new(center.x, center.y + s * 0.65),
            ],
            stroke,
        );
        p.line_segment(
            [
                Pos2::new(center.x, center.y + s * 0.65),
                Pos2::new(center.x + s, center.y - s * 0.35),
            ],
            stroke,
        );
    } else {
        p.line_segment(
            [
                Pos2::new(center.x - s * 0.35, center.y - s),
                Pos2::new(center.x + s * 0.65, center.y),
            ],
            stroke,
        );
        p.line_segment(
            [
                Pos2::new(center.x + s * 0.65, center.y),
                Pos2::new(center.x - s * 0.35, center.y + s),
            ],
            stroke,
        );
    }
}

fn paint_chevron_vertical(p: &egui::Painter, center: Pos2, up: bool, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let s = 4.2;
    let dy = if up { 1.0 } else { -1.0 };
    p.line_segment(
        [
            Pos2::new(center.x - s, center.y + dy * s * 0.45),
            Pos2::new(center.x, center.y - dy * s * 0.55),
        ],
        stroke,
    );
    p.line_segment(
        [
            Pos2::new(center.x, center.y - dy * s * 0.55),
            Pos2::new(center.x + s, center.y + dy * s * 0.45),
        ],
        stroke,
    );
}

fn paint_close_icon(p: &egui::Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let r = 4.4;
    p.line_segment(
        [center + Vec2::new(-r, -r), center + Vec2::new(r, r)],
        stroke,
    );
    p.line_segment(
        [center + Vec2::new(r, -r), center + Vec2::new(-r, r)],
        stroke,
    );
}

/// VS Code 风格的替换图标：箭头指向一个小方框；「全部替换」为上下两行重复。
fn paint_replace_icon(p: &egui::Painter, center: Pos2, all: bool, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    let offsets: &[f32] = if all { &[-4.0, 4.0] } else { &[0.0] };
    for &dy in offsets {
        let y = center.y + dy;
        // 右侧小框（左开口）
        let left = center.x - 0.5;
        let right = center.x + 6.5;
        let top = y - 4.0;
        let bottom = y + 4.0;
        p.line_segment([Pos2::new(left, top), Pos2::new(right, top)], stroke);
        p.line_segment([Pos2::new(right, top), Pos2::new(right, bottom)], stroke);
        p.line_segment([Pos2::new(right, bottom), Pos2::new(left, bottom)], stroke);
        // 左侧箭头指入方框
        p.line_segment([Pos2::new(left - 7.0, y), Pos2::new(left + 2.0, y)], stroke);
        p.line_segment(
            [Pos2::new(left - 1.5, y - 2.6), Pos2::new(left + 2.0, y)],
            stroke,
        );
        p.line_segment(
            [Pos2::new(left - 1.5, y + 2.6), Pos2::new(left + 2.0, y)],
            stroke,
        );
    }
}

#[derive(Clone, Copy)]
struct FindPalette {
    dark: bool,
    card: Color32,
    border: Color32,
    ink: Color32,
    ink_soft: Color32,
    muted: Color32,
    primary: Color32,
    hover: Color32,
    field: Color32,
    field_border: Color32,
    shadow: Color32,
    danger: Color32,
}

impl FindPalette {
    fn new(theme: &Theme) -> Self {
        let dark = theme.kind.is_dark();
        let ink_soft = blend(theme.text, theme.dim, 0.35);
        Self {
            dark,
            card: theme.panel,
            border: theme.border,
            ink: theme.text,
            ink_soft,
            muted: theme.dim,
            primary: theme.accent,
            hover: with_alpha(theme.text, if dark { 0.08 } else { 0.06 }),
            // 外盒用面板灰，内嵌输入框用编辑区底色：浅色白底提亮、深色更深一档，和参考图一致。
            field: if dark {
                blend(theme.panel, Color32::BLACK, 0.18)
            } else {
                theme.bg
            },
            field_border: theme.border,
            shadow: Color32::from_rgba_unmultiplied(0, 0, 0, if dark { 120 } else { 40 }),
            danger: if dark {
                Color32::from_rgb(255, 138, 128)
            } else {
                Color32::from_rgb(204, 62, 62)
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(query: &str, regex: bool, case: bool) -> FindPanel {
        let mut p = FindPanel::default();
        p.open = true;
        p.query = query.to_string();
        p.regex = regex;
        p.case = case;
        p
    }

    /// 字面量查找默认不区分大小写，打开 Aa 后区分。
    #[test]
    fn literal_search_respects_case_toggle() {
        let doc = Document::new("abc ABC", None);
        let mut p = panel("abc", false, false);
        p.sync(&doc);
        assert_eq!(p.hits.len(), 2);
        p.case = true;
        p.stale = true;
        p.sync(&doc);
        assert_eq!(p.hits.len(), 1);
    }

    /// 字面量模式下的特殊字符不该被当成正则（比如「.」只匹配点号）。
    #[test]
    fn literal_search_escapes_regex_metachars() {
        let doc = Document::new("a.b axb", None);
        let mut p = panel("a.b", false, false);
        p.sync(&doc);
        assert_eq!(p.hits.len(), 1, "「.」应按字面量匹配");
    }

    /// 全字匹配只命中完整单词，不命中单词的一部分；中文按相邻字判断。
    #[test]
    fn whole_word_toggle_respects_word_boundaries() {
        let doc = Document::new("cat scatter cat_1 cat", None);
        let mut p = panel("cat", false, false);
        p.sync(&doc);
        assert_eq!(p.hits.len(), 4, "未开全字时 cat_1 也命中");
        p.whole_word = true;
        p.stale = true;
        p.sync(&doc);
        assert_eq!(p.hits.len(), 2, "全字只匹配独立 cat");
    }

    /// 保留大小写：全大写 / 全小写 / 标题式按命中文本转换。
    #[test]
    fn preserve_case_matches_source_style() {
        assert_eq!(preserve_case_replacement("foo", "BAR"), "FOO");
        assert_eq!(preserve_case_replacement("FOO", "bar"), "foo");
        assert_eq!(preserve_case_replacement("foo", "Bar"), "Foo");
        assert_eq!(preserve_case_replacement("fooBar", "bAZ"), "fooBar");
        let mut doc = Document::new("Hello HELLO hello", None);
        let mut p = panel("hello", false, false);
        p.preserve_case = true;
        p.replacement = "hi".to_string();
        p.sync(&doc);
        assert_eq!(p.replace_all(&mut doc), 3);
        assert_eq!(doc.source(), "Hi HI hi");
    }

    /// 正则模式支持捕获组，替换串里的 $1 / $2 按组展开。
    #[test]
    fn regex_search_and_capture_expansion() {
        let mut doc = Document::new("foo-123 bar-456", None);
        let mut p = panel(r"(\w+)-(\d+)", true, false);
        p.sync(&doc);
        assert_eq!(p.hits.len(), 2);
        p.replacement = "$2-$1".to_string();
        assert!(p.replace_current(&mut doc));
        assert_eq!(doc.source(), "123-foo bar-456");
        assert!(doc.dirty);
        assert_eq!(p.replace_all(&mut doc), 1);
        assert_eq!(doc.source(), "123-foo 456-bar");
    }

    /// 标题块查找的是去掉 # 之后的文字，替换后 # 由 build 补回来。
    #[test]
    fn heading_markers_are_hidden_and_restored() {
        let mut doc = Document::new("# 标题\n\n正文", None);
        let mut p = panel("#", false, false);
        p.sync(&doc);
        assert!(p.hits.is_empty(), "可编辑文本里没有 #");

        let mut p = panel("标题", false, false);
        p.sync(&doc);
        assert_eq!(p.hits.len(), 1);
        p.replacement = "新标题".to_string();
        assert!(p.replace_current(&mut doc));
        assert_eq!(doc.source(), "# 新标题\n\n正文");
    }

    /// 全部替换会跨块处理，并保留各块原有的 Markdown 结构。
    #[test]
    fn replace_all_spans_blocks() {
        let mut doc = Document::new("# aaa\n\nbbb aaa", None);
        let mut p = panel("aaa", false, false);
        p.sync(&doc);
        assert_eq!(p.hits.len(), 2);
        p.replacement = "XXX".to_string();
        assert_eq!(p.replace_all(&mut doc), 2);
        assert_eq!(doc.source(), "# XXX\n\nbbb XXX");
    }

    /// 真实文档结构（标题 / 段落 / 列表）里全部替换，Markdown 标记要原样保留。
    #[test]
    fn replace_all_keeps_markdown_structure() {
        let mut doc = Document::new(
            "# 旧标题

正文里有旧内容，也有旧词。

- 旧事项",
            None,
        );
        let mut p = panel("旧", false, false);
        p.sync(&doc);
        assert_eq!(p.hits.len(), 4);
        p.replacement = "新".to_string();
        assert_eq!(p.replace_all(&mut doc), 4);
        let src = doc.source();
        assert!(src.contains("# 新标题"), "{src}");
        assert!(src.contains("- 新事项"), "{src}");
        assert!(!src.contains("旧"), "{src}");
    }

    /// 命中区间要按字符（而不是字节）交给编辑器，中文才能正确选中。
    #[test]
    fn hit_chars_use_char_offsets() {
        let doc = Document::new("中文 abc", None);
        let mut p = panel("abc", false, false);
        p.sync(&doc);
        let h = p.hits[0];
        assert_eq!(p.hit_chars(&doc, h), Some((3, 6)));
    }

    /// 非法正则给出错误提示，而不是崩溃或空匹配。
    #[test]
    fn invalid_regex_reports_error() {
        let doc = Document::new("abc", None);
        let mut p = panel("(", true, false);
        p.sync(&doc);
        assert!(p.error.is_some());
        assert!(p.hits.is_empty());
    }

    /// 分片并行必须和单线程逐条一致：块下标是全局下标、顺序不变，
    /// 命中超出上限时留下的仍是「全局前 MAX_HITS 条」，不是某一片的前 MAX_HITS 条。
    /// 分片数取 3 特意让每片命中数超过上限，最容易出现「片内截断顺序错」的情况。
    #[test]
    fn parallel_hit_scan_matches_serial_including_cap() {
        let blocks: Vec<crate::ast::Block> = crate::ast::parse(
            &(0..5000)
                .map(|i| format!("第 {i} 段 目标 目标 结尾。\n\n"))
                .collect::<String>(),
        );
        assert!(blocks.len() > 2048, "夹具要走并行分支");
        let re = regex::Regex::new("目标").unwrap();
        let serial = scan_hits_with(&blocks, &re, 1);
        for threads in [2usize, 3, 7] {
            assert_eq!(
                scan_hits_with(&blocks, &re, threads),
                serial,
                "{threads} 条线程的结果与串行不一致"
            );
        }
        assert_eq!(serial.len(), MAX_HITS, "命中该截到上限");
        assert!(
            serial.windows(2).all(|w| w[0].block <= w[1].block),
            "块下标必须递增"
        );
        assert_eq!(serial[0].block, 0);
        assert_eq!(serial[1].start > serial[0].start, true);
    }

    /// 稀疏命中（远少于上限）也必须完整：分片合并漏一条就找不到下一处。
    #[test]
    fn parallel_hit_scan_keeps_sparse_hits() {
        let text = (0..3000)
            .map(|i| {
                if i % 500 == 0 {
                    format!("第 {i} 段 稀有词。\n\n")
                } else {
                    format!("第 {i} 段 普通内容。\n\n")
                }
            })
            .collect::<String>();
        let blocks = crate::ast::parse(&text);
        let re = regex::Regex::new("稀有词").unwrap();
        let hits = scan_hits_with(&blocks, &re, 4);
        assert_eq!(hits.len(), 6, "3000 段里每 500 段一条");
        assert_eq!(
            hits,
            scan_hits_with(&blocks, &re, 1),
            "稀疏命中并行与串行不一致"
        );
        for h in &hits {
            let b = &blocks[h.block];
            let buf = editor::block_buffer(b);
            assert_eq!(&buf[h.start..h.end], "稀有词", "区间没落在块缓冲上");
        }
    }

    /// 输入查询后不自动跳转；用户首次主动点下一处/上一处应分别落到首条/末条命中。
    #[test]
    fn first_navigation_lands_on_first_or_last_match_after_typing() {
        let doc = Document::new("alpha\n\nalpha\n\nalpha", None);
        let mut p = panel("alpha", false, false);
        p.sync(&doc);
        assert_eq!(p.hits.len(), 3);
        assert_eq!(p.current, 0);
        assert_eq!(p.nav_jump(1), Some(p.hits[0]), "首次向下应先到第一条");
        assert_eq!(p.nav_jump(1), Some(p.hits[1]), "再次向下到第二条");

        p.current = 0;
        p.jumped = false;
        assert_eq!(p.nav_jump(-1), Some(p.hits[2]), "首次向上应落到末条");
        assert_eq!(p.nav_jump(-1), Some(p.hits[1]));
    }

    /// Cmd/Ctrl+F 收起替换行，Ctrl+H 展开替换行并抢回搜索框焦点。
    #[test]
    fn open_for_controls_replace_row_and_focus() {
        let mut p = FindPanel::default();
        p.open_for(true);
        assert!(p.open);
        assert!(p.replace_row);
        assert!(p.focus);
        p.open_for(false);
        assert!(!p.replace_row, "普通查找应只显示上排输入框");
        assert!(p.focus);
    }
}
