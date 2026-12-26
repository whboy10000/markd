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
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect, Sense, Stroke,
    StrokeKind, Vec2,
};
use markd_core::command::Command;
use regex::{NoExpand, Regex};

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
    /// 「功能」标签里选中并执行的软件命令，交给 app 分发。
    pub command: Option<Command>,
}

/// 查找弹窗的两个标签页：文档内容 / 软件功能。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FindTab {
    #[default]
    Content,
    Features,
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
    /// 「已替换 N 处」这类临时提示。
    pub info: String,
    /// 当前标签页：内容 / 功能。
    pub tab: FindTab,
    /// 「功能」列表当前键盘选中的条目。
    pub feature_cursor: usize,
    /// 结果列表的滚动偏移（翻页时用来把选中条目滚进视野）。
    scroll_y: f32,
    /// 下一帧需要把选中条目滚进视野。
    scroll_selected: bool,
    /// 弹窗打开时刻；用于忽略「点开弹窗的那一下点击」而不把它当成点外部。
    opened_at: Option<f64>,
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
            hits: Vec::new(),
            current: 0,
            rev: 0,
            stale: true,
            error: None,
            focus: false,
            info: String::new(),
            tab: FindTab::Content,
            feature_cursor: 0,
            scroll_y: 0.0,
            scroll_selected: false,
            opened_at: None,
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
        self.info.clear();
        self.tab = FindTab::Content;
        self.feature_cursor = 0;
        self.scroll_y = 0.0;
        self.scroll_selected = false;
        self.opened_at = None;
    }

    /// 真正用于匹配的正则：非正则模式把查询当字面量，不区分大小写时加 (?i)。
    fn build(&self) -> Result<Option<Regex>, String> {
        if self.query.is_empty() {
            return Ok(None);
        }
        let mine = if self.regex {
            // (?m) 让 ^ / $ 匹配每一行，代码块里的多行文本才好用
            format!("(?m){}", self.query)
        } else {
            regex::escape(&self.query)
        };
        let pat = if self.case {
            mine
        } else {
            format!("(?i){}", mine)
        };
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

    /// 替换当前命中：正则模式按 $1/${name} 展开，字面量模式原样插入。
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
        let rep = if self.regex {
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
        let next = format!("{}{}{}", &text[..hit.start], rep, &text[hit.end..]);
        let src = editor::rebuild_source(block, &next);
        doc.record();
        doc.edit_block(hit.block, &src);
        self.stale = true;
        self.info = "已替换 1 处".to_string();
        true
    }

    /// 全部替换；返回替换处数。
    fn replace_all(&mut self, doc: &mut Document) -> usize {
        let Ok(Some(re)) = self.build() else {
            return 0;
        };
        let mut edits: Vec<(usize, String)> = Vec::new();
        let mut total = 0;
        for (i, b) in doc.blocks.iter().enumerate() {
            let text = editor::block_buffer(b);
            let n = re.find_iter(&text).filter(|m| m.start() != m.end()).count();
            if n == 0 {
                continue;
            }
            let new_text = if self.regex {
                re.replace_all(&text, self.replacement.as_str())
                    .into_owned()
            } else {
                re.replace_all(&text, NoExpand(&self.replacement))
                    .into_owned()
            };
            if new_text != text {
                total += n;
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

    /// 画弹窗。命中跳转 / 替换结果 / 软件功能命令通过返回值交给 app。
    pub fn show(&mut self, ctx: &egui::Context, doc: &mut Document, theme: &Theme) -> FindResult {
        let mut out = FindResult::default();
        if !self.open {
            return out;
        }
        self.sync(doc);

        let screen = ctx.content_rect();
        let pal = FindPalette::new(theme);
        let width = 680.0_f32.min((screen.width() - 32.0).max(360.0));
        // 弹窗落在编辑区上方，避开标题栏与工具条，工具栏按钮仍可点击；
        // 窗口较矮时优先压缩卡片高度，尽量不压到工具条。
        let height = 456.0_f32.min((screen.height() - 172.0 - 16.0).max(320.0));
        let pos_y =
            (screen.top() + 172.0).min((screen.bottom() - height - 12.0).max(screen.top() + 12.0));
        let pos = Pos2::new((screen.center().x - width * 0.5).round(), pos_y.round());
        let panel_rect = Rect::from_min_size(pos, Vec2::new(width, height));
        let just_opened = self.opened_at.is_none();
        if just_opened {
            self.opened_at = Some(ctx.input(|i| i.time));
        }

        let mut open = true;
        let mut do_replace = false;
        let mut do_all = false;
        let mut clicked_row: Option<usize> = None;
        let mut clicked_cmd: Option<Command> = None;
        let mut replace_focused = false;

        egui::Area::new(egui::Id::unique("markd_find_panel"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .interactable(true)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                let p = ui.painter().with_clip_rect(rect.intersect(screen));

                let shadow = egui::epaint::Shadow {
                    offset: [0, 18],
                    blur: 46,
                    spread: 0,
                    color: pal.shadow,
                };
                p.add(shadow.as_shape(rect, CornerRadius::same(22)));
                p.rect_filled(rect, CornerRadius::same(22), pal.card);
                p.rect_stroke(
                    rect,
                    CornerRadius::same(22),
                    Stroke::new(1.0, pal.border),
                    StrokeKind::Inside,
                );

                let left = rect.left();
                let right = rect.right();
                let header_h = 64.0;
                let header_bottom = rect.top() + header_h;
                let header_cy = rect.top() + header_h * 0.5;

                // ── 顶栏：放大镜 + 大号搜索框 + 关闭 ──
                paint_search_icon(
                    &p,
                    Pos2::new(left + 33.0, header_cy),
                    if self.query.is_empty() {
                        pal.ink_soft
                    } else {
                        pal.primary
                    },
                );
                let input_rect = Rect::from_min_max(
                    Pos2::new(left + 56.0, header_cy - 20.0),
                    Pos2::new(right - 64.0, header_cy + 20.0),
                );
                let hint = match self.tab {
                    FindTab::Content => "搜索本文内容...",
                    FindTab::Features => "搜索软件功能...",
                };
                let edit = egui::TextEdit::singleline(&mut self.query)
                    .id(egui::Id::unique("markd_find_query"))
                    .frame(egui::Frame::NONE)
                    .desired_width(input_rect.width())
                    .margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: 10,
                        bottom: 8,
                    })
                    .font(FontId::proportional(16.0))
                    .text_color(pal.ink)
                    .hint_text(egui::RichText::new(hint).color(pal.muted));
                let q_resp = ui.put(input_rect, edit);
                if self.focus {
                    q_resp.request_focus();
                    self.focus = false;
                }
                if q_resp.changed() {
                    self.stale = true;
                    self.current = 0;
                    self.feature_cursor = 0;
                    self.scroll_y = 0.0;
                    self.scroll_selected = false;
                    self.info.clear();
                    self.sync(doc);
                }

                let close_rect =
                    Rect::from_center_size(Pos2::new(right - 34.0, header_cy), Vec2::splat(34.0));
                let close_resp = ui
                    .interact(
                        close_rect,
                        ui.make_persistent_id("markd_find_close"),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if close_resp.hovered() {
                    p.circle_filled(close_rect.center(), 15.0, pal.hover);
                }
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

                p.line_segment(
                    [
                        Pos2::new(left, header_bottom),
                        Pos2::new(right, header_bottom),
                    ],
                    Stroke::new(1.0, pal.divider),
                );

                // ── 标签行：内容 / 功能 + 内容检索选项 ──
                let tabs_top = header_bottom + 12.0;
                let tabs_cy = tabs_top + 16.0;
                let pill_h = 32.0;
                let mut px = left + 26.0;
                for (tab, label) in [(FindTab::Content, "内容"), (FindTab::Features, "功能")] {
                    let active = self.tab == tab;
                    let font = find_bold_font(12.0);
                    let measured = p.layout_no_wrap(label.to_string(), font.clone(), pal.ink);
                    let w = (measured.size().x + 34.0).max(58.0);
                    let r = Rect::from_min_max(
                        Pos2::new(px, tabs_cy - pill_h * 0.5),
                        Pos2::new(px + w, tabs_cy + pill_h * 0.5),
                    );
                    let resp = ui
                        .interact(
                            r,
                            ui.make_persistent_id(("markd_find_tab", label)),
                            Sense::click(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand);
                    let fill = if active {
                        pal.ink
                    } else if resp.hovered() {
                        pal.hover
                    } else {
                        Color32::TRANSPARENT
                    };
                    if fill != Color32::TRANSPARENT {
                        p.rect_filled(r, CornerRadius::same(16), fill);
                    }
                    let color = if active {
                        pal.card
                    } else if resp.hovered() {
                        pal.ink
                    } else {
                        pal.ink_soft
                    };
                    let galley = p.layout_no_wrap(label.to_string(), font, color);
                    p.galley(
                        Pos2::new(
                            r.center().x - galley.size().x * 0.5,
                            r.center().y - galley.size().y * 0.5,
                        ),
                        galley,
                        color,
                    );
                    if resp.clicked() && self.tab != tab {
                        self.tab = tab;
                        self.feature_cursor = 0;
                        self.scroll_y = 0.0;
                        self.scroll_selected = false;
                        self.focus = true;
                    }
                    px += w + 8.0;
                }

                if self.tab == FindTab::Content {
                    let chips = [
                        ("Aa", self.case, "区分大小写"),
                        (".*", self.regex, "正则表达式"),
                        ("替换", self.replace_row, "显示/隐藏替换行 (Ctrl+H)"),
                    ];
                    let chip_font = FontId::proportional(11.5);
                    let widths: Vec<f32> = chips
                        .iter()
                        .map(|(label, _, _)| {
                            p.layout_no_wrap((*label).to_string(), chip_font.clone(), pal.ink)
                                .size()
                                .x
                                .max(24.0)
                                + 20.0
                        })
                        .collect();
                    let total: f32 = widths.iter().sum::<f32>() + 6.0 * (chips.len() as f32 - 1.0);
                    let mut cx = right - 26.0 - total;
                    for (idx, (label, on, tip)) in chips.iter().enumerate() {
                        let w = widths[idx];
                        let r =
                            Rect::from_min_size(Pos2::new(cx, tabs_cy - 14.0), Vec2::new(w, 28.0));
                        let resp = ui
                            .interact(
                                r,
                                ui.make_persistent_id(("markd_find_chip", idx)),
                                Sense::click(),
                            )
                            .on_hover_text(*tip)
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let fill = if *on {
                            with_alpha(pal.primary, if pal.dark { 0.26 } else { 0.12 })
                        } else if resp.hovered() {
                            pal.hover
                        } else {
                            Color32::TRANSPARENT
                        };
                        if fill != Color32::TRANSPARENT {
                            p.rect_filled(r, CornerRadius::same(14), fill);
                        }
                        if *on {
                            p.rect_stroke(
                                r,
                                CornerRadius::same(14),
                                Stroke::new(1.0, with_alpha(pal.primary, 0.42)),
                                StrokeKind::Inside,
                            );
                        }
                        let color = if *on {
                            pal.primary
                        } else if resp.hovered() {
                            pal.ink
                        } else {
                            pal.muted
                        };
                        let galley =
                            p.layout_no_wrap((*label).to_string(), chip_font.clone(), color);
                        p.galley(
                            Pos2::new(
                                r.center().x - galley.size().x * 0.5,
                                r.center().y - galley.size().y * 0.5,
                            ),
                            galley,
                            color,
                        );
                        if resp.clicked() {
                            match idx {
                                0 => self.case = !self.case,
                                1 => self.regex = !self.regex,
                                2 => self.replace_row = !self.replace_row,
                                _ => {}
                            }
                            if idx < 2 {
                                self.stale = true;
                                self.current = 0;
                                self.scroll_y = 0.0;
                                self.sync(doc);
                            }
                            self.focus = true;
                        }
                        cx += w + 6.0;
                    }
                }

                // ── 标签下方内容起始位置 ──
                let mut body_top = tabs_top + pill_h + 14.0;

                // 替换行（仅内容标签、且展开替换时显示）
                if self.tab == FindTab::Content && self.replace_row {
                    let rr = Rect::from_min_max(
                        Pos2::new(left + 26.0, body_top),
                        Pos2::new(right - 26.0, body_top + 40.0),
                    );
                    p.rect_filled(rr, CornerRadius::same(12), pal.field);
                    let btn_font = FontId::proportional(12.0);
                    let all_label = "全部替换";
                    let rep_label = "替换";
                    let all_w = p
                        .layout_no_wrap(all_label.to_string(), btn_font.clone(), pal.ink)
                        .size()
                        .x
                        .max(24.0)
                        + 22.0;
                    let rep_w = p
                        .layout_no_wrap(rep_label.to_string(), btn_font.clone(), pal.ink)
                        .size()
                        .x
                        .max(24.0)
                        + 24.0;
                    let all_rect = Rect::from_min_size(
                        Pos2::new(rr.right() - 8.0 - all_w, rr.center().y - 14.0),
                        Vec2::new(all_w, 28.0),
                    );
                    let rep_rect = Rect::from_min_size(
                        Pos2::new(all_rect.left() - 6.0 - rep_w, rr.center().y - 14.0),
                        Vec2::new(rep_w, 28.0),
                    );
                    let input_r = Rect::from_min_max(
                        Pos2::new(rr.left() + 14.0, rr.top()),
                        Pos2::new(rep_rect.left() - 10.0, rr.bottom()),
                    );
                    let enabled = !self.hits.is_empty() && self.error.is_none();
                    let rep_edit = egui::TextEdit::singleline(&mut self.replacement)
                        .id(egui::Id::unique("markd_find_replace_input"))
                        .frame(egui::Frame::NONE)
                        .desired_width(input_r.width())
                        .margin(egui::Margin {
                            left: 0,
                            right: 0,
                            top: 10,
                            bottom: 9,
                        })
                        .font(FontId::proportional(13.5))
                        .text_color(pal.ink)
                        .hint_text(egui::RichText::new("替换为（正则可用 $1）").color(pal.muted));
                    let rep_resp = ui.put(input_r, rep_edit);
                    replace_focused = rep_resp.has_focus();
                    if rep_resp.changed() {
                        self.info.clear();
                    }
                    p.rect_stroke(
                        rr,
                        CornerRadius::same(12),
                        Stroke::new(
                            1.0,
                            if replace_focused {
                                with_alpha(pal.primary, 0.65)
                            } else {
                                pal.field_border
                            },
                        ),
                        StrokeKind::Inside,
                    );

                    // 「替换」主按钮
                    let rep_resp_btn = ui
                        .interact(
                            rep_rect,
                            ui.make_persistent_id("markd_find_replace_btn"),
                            Sense::click(),
                        )
                        .on_hover_cursor(if enabled {
                            CursorIcon::PointingHand
                        } else {
                            CursorIcon::Default
                        });
                    let rep_fill = if !enabled {
                        with_alpha(pal.muted, 0.18)
                    } else if rep_resp_btn.hovered() {
                        with_alpha(pal.primary, 0.88)
                    } else {
                        pal.primary
                    };
                    p.rect_filled(rep_rect, CornerRadius::same(9), rep_fill);
                    let rep_color = if enabled { Color32::WHITE } else { pal.muted };
                    let gal = p.layout_no_wrap(rep_label.to_string(), btn_font.clone(), rep_color);
                    p.galley(
                        Pos2::new(
                            rep_rect.center().x - gal.size().x * 0.5,
                            rep_rect.center().y - gal.size().y * 0.5,
                        ),
                        gal,
                        rep_color,
                    );
                    if rep_resp_btn.clicked() && enabled {
                        do_replace = true;
                    }

                    // 「全部替换」次按钮
                    let all_resp_btn = ui
                        .interact(
                            all_rect,
                            ui.make_persistent_id("markd_find_replace_all_btn"),
                            Sense::click(),
                        )
                        .on_hover_cursor(if enabled {
                            CursorIcon::PointingHand
                        } else {
                            CursorIcon::Default
                        });
                    if all_resp_btn.hovered() && enabled {
                        p.rect_filled(all_rect, CornerRadius::same(9), pal.hover);
                    }
                    p.rect_stroke(
                        all_rect,
                        CornerRadius::same(9),
                        Stroke::new(
                            1.0,
                            if enabled {
                                with_alpha(pal.ink_soft, 0.32)
                            } else {
                                with_alpha(pal.muted, 0.22)
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    let all_color = if enabled { pal.ink_soft } else { pal.muted };
                    let gal = p.layout_no_wrap(all_label.to_string(), btn_font, all_color);
                    p.galley(
                        Pos2::new(
                            all_rect.center().x - gal.size().x * 0.5,
                            all_rect.center().y - gal.size().y * 0.5,
                        ),
                        gal,
                        all_color,
                    );
                    if all_resp_btn.clicked() && enabled {
                        do_all = true;
                    }

                    body_top += 40.0 + 14.0;
                } else {
                    body_top += 2.0;
                }

                // ── 分区标题行：标题 + 计数 ──
                let (sec_title, count_text) = match self.tab {
                    FindTab::Content => {
                        let count = if self.hits.len() >= MAX_HITS {
                            format!("{} 处匹配（已达上限）", MAX_HITS)
                        } else {
                            format!("{} 处匹配", self.hits.len())
                        };
                        ("本文内容", count)
                    }
                    FindTab::Features => {
                        let features = self.feature_matches();
                        ("软件功能", format!("{} 项功能", features.len()))
                    }
                };
                let section_cy = body_top + 8.0;
                p.text(
                    Pos2::new(left + 28.0, section_cy),
                    Align2::LEFT_CENTER,
                    sec_title,
                    find_bold_font(11.5),
                    pal.ink_soft,
                );
                p.text(
                    Pos2::new(right - 28.0, section_cy),
                    Align2::RIGHT_CENTER,
                    count_text,
                    FontId::proportional(11.5),
                    pal.muted,
                );

                let footer_top = rect.bottom() - 38.0;
                p.line_segment(
                    [Pos2::new(left, footer_top), Pos2::new(right, footer_top)],
                    Stroke::new(1.0, pal.divider),
                );
                let results_rect = Rect::from_min_max(
                    Pos2::new(left + 16.0, body_top + 24.0),
                    Pos2::new(right - 16.0, footer_top - 8.0),
                );

                // ── 键盘上下选择 ──
                let arrow_up = ctx.input(|i| i.key_pressed(egui::Key::ArrowUp));
                let arrow_down = ctx.input(|i| i.key_pressed(egui::Key::ArrowDown));
                if arrow_up || arrow_down {
                    match self.tab {
                        FindTab::Content => {
                            if !self.hits.is_empty() {
                                let n = self.hits.len();
                                self.current = if arrow_up {
                                    (self.current + n - 1) % n
                                } else {
                                    (self.current + 1) % n
                                };
                                self.scroll_selected = true;
                            }
                        }
                        FindTab::Features => {
                            let n = self.feature_matches().len();
                            if n > 0 {
                                self.feature_cursor = if arrow_up {
                                    (self.feature_cursor + n - 1) % n
                                } else {
                                    (self.feature_cursor + 1) % n
                                };
                                self.scroll_selected = true;
                            }
                        }
                    }
                }

                // ── 结果区域 ──
                match self.tab {
                    FindTab::Content => {
                        if let Some(err) = &self.error {
                            let galley = p.layout(
                                format!("正则表达式错误：{err}"),
                                FontId::proportional(12.5),
                                pal.danger,
                                (results_rect.width() - 40.0).max(120.0),
                            );
                            p.galley(
                                Pos2::new(
                                    results_rect.center().x - galley.size().x * 0.5,
                                    results_rect.center().y - galley.size().y * 0.5,
                                ),
                                galley,
                                pal.danger,
                            );
                        } else if self.query.trim().is_empty() {
                            p.text(
                                results_rect.center(),
                                Align2::CENTER_CENTER,
                                "输入关键词，查找本文内容",
                                FontId::proportional(13.0),
                                pal.muted,
                            );
                        } else if self.hits.is_empty() {
                            p.text(
                                results_rect.center(),
                                Align2::CENTER_CENTER,
                                "没有找到匹配内容",
                                FontId::proportional(13.0),
                                pal.muted,
                            );
                        } else {
                            let row_h = 42.0_f32;
                            let row_gap = 6.0_f32;
                            let step = row_h + row_gap;
                            let n = self.hits.len();
                            let total_h = (n as f32 * step - row_gap).max(0.0);
                            let list_h = results_rect.height();
                            let max_scroll = (total_h - list_h).max(0.0);
                            let mut scroll_y = self.scroll_y.clamp(0.0, max_scroll);
                            if self.scroll_selected {
                                let top = self.current as f32 * step;
                                let bottom = top + row_h;
                                if top < scroll_y {
                                    scroll_y = top;
                                } else if bottom > scroll_y + list_h {
                                    scroll_y = bottom - list_h;
                                }
                                self.scroll_selected = false;
                            }
                            self.scroll_y = scroll_y;

                            let hits = &self.hits;
                            let current = self.current;
                            let mut click_in_list: Option<usize> = None;
                            ui.scope_builder(egui::UiBuilder::new().max_rect(results_rect), |ui| {
                                ui.set_clip_rect(results_rect.intersect(ui.clip_rect()));
                                let scroll = egui::ScrollArea::vertical()
                                    .id_salt("markd_find_content_scroll")
                                    .auto_shrink([false, false])
                                    .scroll_bar_visibility(
                                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                                    )
                                    .vertical_scroll_offset(scroll_y);
                                let scroll_out = scroll.show_viewport(ui, |ui, viewport| {
                                    ui.set_height(total_h.max(viewport.height()));
                                    let content_top = ui.max_rect().top();
                                    let left0 = results_rect.left() + 2.0;
                                    let row_w = (results_rect.width() - 12.0).max(120.0);
                                    let vmin = viewport.min.y;
                                    let vmax = viewport.max.y;
                                    for (i, hit) in hits.iter().enumerate() {
                                        let ry = i as f32 * step;
                                        if ry + row_h < vmin - 2.0 || ry > vmax + 2.0 {
                                            continue;
                                        }
                                        let row_rect = Rect::from_min_size(
                                            Pos2::new(left0, content_top + ry),
                                            Vec2::new(row_w, row_h),
                                        );
                                        let resp = ui
                                            .interact(
                                                row_rect,
                                                ui.make_persistent_id(("markd_find_hit", i)),
                                                Sense::click(),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        let selected = i == current;
                                        if selected {
                                            p.rect_filled(
                                                row_rect,
                                                CornerRadius::same(10),
                                                pal.row_sel,
                                            );
                                        } else if resp.hovered() {
                                            p.rect_filled(
                                                row_rect,
                                                CornerRadius::same(10),
                                                pal.hover,
                                            );
                                        }
                                        if let Some(b) = doc.blocks.get(hit.block) {
                                            let text = editor::block_buffer(b);
                                            let (before, matched, after) =
                                                snippet_parts(&text, hit);
                                            let mut job = egui::text::LayoutJob::default();
                                            job.wrap = egui::text::TextWrapping {
                                                max_width: (row_w - 28.0).max(80.0),
                                                max_rows: 1,
                                                break_anywhere: true,
                                                overflow_character: Some('…'),
                                            };
                                            let txt_font = FontId::proportional(12.8);
                                            job.append(
                                                &before,
                                                0.0,
                                                egui::text::TextFormat {
                                                    font_id: txt_font.clone(),
                                                    color: pal.ink_soft,
                                                    ..Default::default()
                                                },
                                            );
                                            job.append(
                                                &matched,
                                                0.0,
                                                egui::text::TextFormat {
                                                    font_id: find_bold_font(12.8),
                                                    color: pal.ink,
                                                    background: with_alpha(
                                                        pal.primary,
                                                        if pal.dark { 0.34 } else { 0.15 },
                                                    ),
                                                    ..Default::default()
                                                },
                                            );
                                            job.append(
                                                &after,
                                                0.0,
                                                egui::text::TextFormat {
                                                    font_id: txt_font,
                                                    color: pal.ink_soft,
                                                    ..Default::default()
                                                },
                                            );
                                            let galley = p.layout_job(job);
                                            p.galley(
                                                Pos2::new(
                                                    row_rect.left() + 14.0,
                                                    row_rect.center().y - galley.size().y * 0.5,
                                                ),
                                                galley,
                                                pal.ink,
                                            );
                                        }
                                        if resp.clicked() {
                                            click_in_list = Some(i);
                                        }
                                    }
                                });
                                self.scroll_y =
                                    scroll_out.state.clamped_offset().y.clamp(0.0, max_scroll);
                            });
                            if let Some(i) = click_in_list {
                                clicked_row = Some(i);
                            }
                        }
                    }
                    FindTab::Features => {
                        let features = self.feature_matches();
                        if features.is_empty() {
                            let msg = if self.query.trim().is_empty() {
                                "暂无可用功能".to_string()
                            } else {
                                format!("没有找到「{}」", self.query.trim())
                            };
                            p.text(
                                Pos2::new(results_rect.center().x, results_rect.center().y - 8.0),
                                Align2::CENTER_CENTER,
                                msg,
                                FontId::proportional(13.0),
                                pal.ink_soft,
                            );
                            p.text(
                                Pos2::new(results_rect.center().x, results_rect.center().y + 14.0),
                                Align2::CENTER_CENTER,
                                "换个关键词试试，例如「保存」「代码块」「主题」",
                                FontId::proportional(11.5),
                                pal.muted,
                            );
                        } else {
                            let n = features.len();
                            if self.feature_cursor >= n {
                                self.feature_cursor = 0;
                            }
                            let cursor = self.feature_cursor;
                            let row_h = 56.0_f32;
                            let row_gap = 4.0_f32;
                            let step = row_h + row_gap;
                            let total_h = (n as f32 * step - row_gap).max(0.0);
                            let list_h = results_rect.height();
                            let max_scroll = (total_h - list_h).max(0.0);
                            let mut scroll_y = self.scroll_y.clamp(0.0, max_scroll);
                            if self.scroll_selected {
                                let top = cursor as f32 * step;
                                let bottom = top + row_h;
                                if top < scroll_y {
                                    scroll_y = top;
                                } else if bottom > scroll_y + list_h {
                                    scroll_y = bottom - list_h;
                                }
                                self.scroll_selected = false;
                            }
                            self.scroll_y = scroll_y;

                            let mut click_cmd: Option<Command> = None;
                            ui.scope_builder(egui::UiBuilder::new().max_rect(results_rect), |ui| {
                                ui.set_clip_rect(results_rect.intersect(ui.clip_rect()));
                                let scroll = egui::ScrollArea::vertical()
                                    .id_salt("markd_find_feature_scroll")
                                    .auto_shrink([false, false])
                                    .scroll_bar_visibility(
                                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                                    )
                                    .vertical_scroll_offset(scroll_y);
                                let scroll_out = scroll.show_viewport(ui, |ui, viewport| {
                                    ui.set_height(total_h.max(viewport.height()));
                                    let content_top = ui.max_rect().top();
                                    let left0 = results_rect.left() + 2.0;
                                    let row_w = (results_rect.width() - 12.0).max(160.0);
                                    let vmin = viewport.min.y;
                                    let vmax = viewport.max.y;
                                    for (i, cmd) in features.iter().enumerate() {
                                        let ry = i as f32 * step;
                                        if ry + row_h < vmin - 2.0 || ry > vmax + 2.0 {
                                            continue;
                                        }
                                        let row_rect = Rect::from_min_size(
                                            Pos2::new(left0, content_top + ry),
                                            Vec2::new(row_w, row_h),
                                        );
                                        let resp = ui
                                            .interact(
                                                row_rect,
                                                ui.make_persistent_id(("markd_find_feature", i)),
                                                Sense::click(),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        let selected = i == cursor;
                                        if selected {
                                            p.rect_filled(
                                                row_rect,
                                                CornerRadius::same(12),
                                                pal.row_sel,
                                            );
                                        } else if resp.hovered() {
                                            p.rect_filled(
                                                row_rect,
                                                CornerRadius::same(12),
                                                pal.hover,
                                            );
                                        }
                                        let icon_rect = Rect::from_min_size(
                                            Pos2::new(
                                                row_rect.left() + 10.0,
                                                row_rect.center().y - 20.0,
                                            ),
                                            Vec2::splat(40.0),
                                        );
                                        let icon_bg = if selected {
                                            if pal.dark {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 26)
                                            } else {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 235)
                                            }
                                        } else {
                                            pal.icon_bg
                                        };
                                        p.rect_filled(icon_rect, CornerRadius::same(12), icon_bg);
                                        paint_arrow_ne(&p, icon_rect.center(), 13.0, pal.ink, 1.7);

                                        let title = cmd.label();
                                        let sub = feature_subtitle(cmd);
                                        let title_x = icon_rect.right() + 14.0;
                                        let title_y = row_rect.center().y - 8.5;
                                        let sub_y = row_rect.center().y + 9.5;
                                        let title_color = if selected || resp.hovered() {
                                            pal.ink
                                        } else {
                                            pal.ink_soft
                                        };
                                        p.text(
                                            Pos2::new(title_x, title_y),
                                            Align2::LEFT_CENTER,
                                            &title,
                                            find_bold_font(13.5),
                                            title_color,
                                        );
                                        p.text(
                                            Pos2::new(title_x, sub_y),
                                            Align2::LEFT_CENTER,
                                            sub,
                                            FontId::proportional(11.5),
                                            pal.muted,
                                        );
                                        paint_arrow_ne(
                                            &p,
                                            Pos2::new(row_rect.right() - 22.0, row_rect.center().y),
                                            9.0,
                                            if selected { pal.ink_soft } else { pal.muted },
                                            1.4,
                                        );
                                        if resp.clicked() {
                                            click_cmd = Some(cmd.clone());
                                        }
                                    }
                                });
                                self.scroll_y =
                                    scroll_out.state.clamped_offset().y.clamp(0.0, max_scroll);
                            });
                            if let Some(cmd) = click_cmd {
                                clicked_cmd = Some(cmd);
                            }
                        }
                    }
                }

                // ── 底部键盘提示 ──
                let footer_cy = footer_top + 19.0;
                let left_hint = if !self.info.is_empty() {
                    self.info.clone()
                } else {
                    match self.tab {
                        FindTab::Content => "↑ ↓ 选择    ↵ 定位内容".to_string(),
                        FindTab::Features => "↑ ↓ 选择    ↵ 前往功能".to_string(),
                    }
                };
                p.text(
                    Pos2::new(left + 26.0, footer_cy),
                    Align2::LEFT_CENTER,
                    left_hint,
                    FontId::proportional(11.0),
                    if self.info.is_empty() {
                        pal.muted
                    } else {
                        pal.primary
                    },
                );
                p.text(
                    Pos2::new(right - 26.0, footer_cy),
                    Align2::RIGHT_CENTER,
                    "Esc 关闭",
                    FontId::proportional(11.0),
                    pal.muted,
                );
            });

        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let shift = ctx.input(|i| i.modifiers.shift);
        let outside_click = !just_opened
            && ctx.input(|i| {
                i.pointer.primary_clicked()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !panel_rect.contains(p))
            });

        // 点击结果行：定位到命中并保持面板打开。
        if let Some(i) = clicked_row {
            if let Some(h) = self.hits.get(i).copied() {
                self.current = i;
                out.jump = Some(h);
                self.scroll_selected = true;
            }
        }

        // 点击功能行：关闭面板并交给 app 执行命令。
        if let Some(cmd) = clicked_cmd {
            self.open = false;
            out.command = Some(cmd);
        } else if enter && !esc && self.open {
            match self.tab {
                FindTab::Content => {
                    if self.replace_row && replace_focused {
                        do_replace = true;
                    } else if !self.hits.is_empty() {
                        if shift {
                            if let Some(h) = self.step(-1) {
                                out.jump = Some(h);
                                self.scroll_selected = true;
                            }
                        } else if let Some(h) = self.hits.get(self.current).copied() {
                            out.jump = Some(h);
                        }
                    }
                }
                FindTab::Features => {
                    let features = self.feature_matches();
                    if let Some(cmd) = features.get(self.feature_cursor).cloned() {
                        self.open = false;
                        out.command = Some(cmd);
                    }
                }
            }
        }

        if do_replace && self.replace_current(doc) {
            out.changed = true;
            self.stale = true;
            self.sync(doc);
            if let Some(h) = self.hits.get(self.current).copied() {
                out.jump = Some(h);
                self.scroll_selected = true;
            }
        }
        if do_all && self.replace_all(doc) > 0 {
            out.changed = true;
            self.stale = true;
            self.sync(doc);
            self.scroll_selected = true;
        }

        if esc || outside_click || !open {
            self.open = false;
        }
        out
    }

    /// 软件功能搜索：按标签与英文别名做不区分大小写的子串匹配。
    fn feature_matches(&self) -> Vec<Command> {
        let tokens: Vec<String> = self
            .query
            .split_whitespace()
            .map(|s| s.to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let mut list: Vec<Command> = Command::all()
            .into_iter()
            .filter(|cmd| {
                if tokens.is_empty() {
                    return true;
                }
                let hay = format!("{} {}", cmd.label().to_lowercase(), feature_keywords(cmd));
                tokens.iter().all(|t| hay.contains(t))
            })
            .collect();
        if tokens.is_empty() {
            list.sort_by_key(feature_rank);
        }
        list
    }
}

fn find_bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("markd-bold".into()))
}

fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r(),
        c.g(),
        c.b(),
        ((c.a() as f32) * a.clamp(0.0, 1.0)).round() as u8,
    )
}

fn paint_search_icon(p: &egui::Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.7, color);
    let c = center + Vec2::new(-1.5, -1.5);
    p.circle_stroke(c, 5.0, stroke);
    let a = c + Vec2::new(3.7, 3.7);
    p.line_segment([a, a + Vec2::new(4.0, 4.0)], stroke);
}

fn paint_close_icon(p: &egui::Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let r = 4.6;
    p.line_segment(
        [center + Vec2::new(-r, -r), center + Vec2::new(r, r)],
        stroke,
    );
    p.line_segment(
        [center + Vec2::new(r, -r), center + Vec2::new(-r, r)],
        stroke,
    );
}

fn paint_arrow_ne(p: &egui::Painter, center: Pos2, size: f32, color: Color32, w: f32) {
    let s = size * 0.5;
    let stroke = Stroke::new(w, color);
    let from = center + Vec2::new(-s * 0.72, s * 0.72);
    let to = center + Vec2::new(s * 0.72, -s * 0.72);
    p.line_segment([from, to], stroke);
    p.line_segment([to, to + Vec2::new(-s * 0.66, 0.0)], stroke);
    p.line_segment([to, to + Vec2::new(0.0, s * 0.66)], stroke);
}

fn snippet_parts(text: &str, hit: &Hit) -> (String, String, String) {
    let start = hit.start.min(text.len());
    let end = hit.end.min(text.len()).max(start);
    let line_start = text[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = text[end..]
        .find('\n')
        .map(|i| end + i)
        .unwrap_or(text.len());
    let clean = |s: &str| {
        s.replace('\t', " ")
            .replace(['\n', '\r'], " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let before_raw = clean(&text[line_start..start]);
    let matched = clean(&text[start..end]);
    let after_raw = clean(&text[end..line_end]);
    let before_chars: Vec<char> = before_raw.chars().collect();
    let before = if before_chars.len() > 24 {
        format!(
            "…{}",
            before_chars[before_chars.len() - 24..]
                .iter()
                .collect::<String>()
        )
    } else {
        before_raw
    };
    let after_chars: Vec<char> = after_raw.chars().collect();
    let after = if after_chars.len() > 36 {
        format!("{}…", after_chars[..36].iter().collect::<String>())
    } else {
        after_raw
    };
    (before, matched, after)
}

fn feature_rank(cmd: &Command) -> u8 {
    match cmd {
        Command::Find => 0,
        Command::Save => 1,
        Command::SaveAs => 2,
        Command::New => 3,
        Command::OpenFileDialog => 4,
        Command::ExportHtml => 5,
        Command::ExportPdf => 6,
        Command::ToggleSource => 7,
        Command::Undo => 8,
        Command::Redo => 9,
        Command::Settings => 10,
        Command::Shortcuts => 11,
        Command::ToggleSidebar | Command::ToggleOutline => 12,
        Command::ThemeNext => 13,
        Command::CommandPalette | Command::QuickOpen => 14,
        _ => 50,
    }
}

fn feature_keywords(cmd: &Command) -> &'static str {
    match cmd {
        Command::Find => "find search replace 查找 替换",
        Command::Search => "search find workspace 全文 搜索",
        Command::Save => "save 保存",
        Command::SaveAs => "save as 另存为",
        Command::New => "new create 新建 文档",
        Command::QuickOpen => "quick open 快速打开",
        Command::OpenFileDialog => "open file 打开 浏览 文件",
        Command::OpenWorkspace => "workspace folder 工作区 文件夹",
        Command::ExportHtml => "export html 导出 网页",
        Command::ExportWithPandoc | Command::ExportPdf => "export pandoc pdf 导出",
        Command::Undo => "undo 撤销",
        Command::Redo => "redo 重做",
        Command::ToggleSource => "source code mode 源码模式",
        Command::ToggleFocus | Command::ToggleTypewriter => "focus typewriter 专注 打字机",
        Command::ToggleLineNumbers => "line numbers 行号",
        Command::ToggleMinimap => "minimap 缩略图",
        Command::ToggleStatusbar => "status bar 状态栏",
        Command::ToggleSidebar | Command::ToggleOutline => "sidebar outline 侧边栏 大纲",
        Command::ToggleTerminal => "terminal 终端",
        Command::ToggleFullscreen => "fullscreen 全屏",
        Command::ThemeNext => "theme dark light 主题 深色 浅色",
        Command::Settings => "settings preferences config 偏好设置 设置",
        Command::Shortcuts => "shortcuts keymap 快捷键",
        Command::CommandPalette => "command palette 命令面板",
        Command::CodeBlock => "code block 代码块",
        Command::CodeGroup => "code group 代码组",
        Command::InlineMath | Command::Math => "math latex formula 公式",
        Command::Table => "table 表格",
        Command::Mermaid | Command::Flowchart => "mermaid flowchart diagram 图表 流程图",
        Command::Image | Command::CloudImage => "image picture 图片",
        Command::Snapshot => "snapshot history 快照 版本",
        Command::Stats => "stats word count 统计 字数",
        Command::Toc => "toc outline 目录",
        Command::FrontMatter => "front matter yaml 元数据",
        Command::OpenFile(_) => "open file 打开 文件",
        _ => "",
    }
}

fn feature_subtitle(cmd: &Command) -> &'static str {
    match cmd {
        Command::New
        | Command::QuickOpen
        | Command::OpenWorkspace
        | Command::Save
        | Command::SaveAs
        | Command::ExportHtml
        | Command::ExportWithPandoc
        | Command::ExportPdf
        | Command::Undo
        | Command::Redo
        | Command::OpenFileDialog
        | Command::Search
        | Command::Find
        | Command::Snapshot
        | Command::Stats
        | Command::Graph
        | Command::Toc
        | Command::FrontMatter
        | Command::OpenFile(_) => "当前文档",
        Command::ToggleSource
        | Command::ToggleFocus
        | Command::ToggleTypewriter
        | Command::ToggleLineNumbers
        | Command::ToggleMinimap
        | Command::ToggleStatusbar
        | Command::ScrollSyncOn
        | Command::ScrollSyncOff
        | Command::ToggleSidebar
        | Command::ToggleOutline
        | Command::ToggleAutoSave
        | Command::ToggleSidebarHeader
        | Command::ToggleWorkspaceBar
        | Command::ToggleTerminal
        | Command::ToggleFullscreen
        | Command::ThemeNext
        | Command::ToggleMaximize
        | Command::Minimize => "视图与界面",
        Command::Settings
        | Command::About
        | Command::Shortcuts
        | Command::CommandPalette
        | Command::Quit => "应用",
        _ => "编辑与插入",
    }
}

#[derive(Clone, Copy)]
struct FindPalette {
    dark: bool,
    card: Color32,
    border: Color32,
    divider: Color32,
    ink: Color32,
    ink_soft: Color32,
    muted: Color32,
    primary: Color32,
    hover: Color32,
    row_sel: Color32,
    field: Color32,
    field_border: Color32,
    icon_bg: Color32,
    shadow: Color32,
    danger: Color32,
}

impl FindPalette {
    fn new(theme: &Theme) -> Self {
        if theme.kind.is_dark() {
            Self {
                dark: true,
                card: Color32::from_rgba_unmultiplied(19, 25, 43, 252),
                border: Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                divider: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                ink: Color32::from_rgb(232, 236, 247),
                ink_soft: Color32::from_rgb(168, 178, 200),
                muted: Color32::from_rgb(124, 135, 158),
                primary: Color32::from_rgb(129, 140, 248),
                hover: Color32::from_rgba_unmultiplied(255, 255, 255, 12),
                row_sel: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                field: Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                field_border: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                icon_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 12),
                shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
                danger: Color32::from_rgb(255, 138, 128),
            }
        } else {
            Self {
                dark: false,
                card: Color32::from_rgba_unmultiplied(255, 255, 255, 255),
                border: Color32::from_rgba_unmultiplied(20, 30, 60, 28),
                divider: Color32::from_rgba_unmultiplied(20, 30, 60, 16),
                ink: Color32::from_rgb(27, 34, 51),
                ink_soft: Color32::from_rgb(90, 100, 120),
                muted: Color32::from_rgb(146, 155, 175),
                primary: Color32::from_rgb(99, 102, 241),
                hover: Color32::from_rgb(244, 245, 250),
                row_sel: Color32::from_rgb(240, 241, 246),
                field: Color32::from_rgb(246, 247, 250),
                field_border: Color32::from_rgba_unmultiplied(20, 30, 60, 22),
                icon_bg: Color32::from_rgb(243, 244, 248),
                shadow: Color32::from_rgba_unmultiplied(25, 35, 80, 55),
                danger: Color32::from_rgb(214, 72, 72),
            }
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

    /// 「功能」标签按中文标签与英文别名过滤，空查询时常用功能排在最前。
    #[test]
    fn feature_search_matches_labels_aliases_and_prioritizes_common_actions() {
        let mut p = FindPanel::default();
        p.query = "保存".to_string();
        let list = p.feature_matches();
        assert!(
            list.iter().any(|c| matches!(c, Command::Save)),
            "「保存」应命中保存命令"
        );
        p.query = "save".to_string();
        let list = p.feature_matches();
        assert!(
            list.iter().any(|c| matches!(c, Command::Save))
                && list.iter().any(|c| matches!(c, Command::SaveAs)),
            "英文别名 save 应命中保存 / 另存为"
        );
        p.query = "代码块".to_string();
        assert!(
            p.feature_matches()
                .iter()
                .any(|c| matches!(c, Command::CodeBlock))
        );
        p.query = "主题".to_string();
        assert!(
            p.feature_matches()
                .iter()
                .any(|c| matches!(c, Command::ThemeNext))
        );

        p.query.clear();
        let all = p.feature_matches();
        assert!(all.len() > 50, "空查询应列出全部软件功能");
        assert_eq!(all[0], Command::Find, "查找应排在功能列表最前");
        assert_eq!(all[1], Command::Save);

        p.query = "完全不存在zzz".to_string();
        assert!(p.feature_matches().is_empty());
    }

    /// Ctrl+H 打开替换时始终回到「内容」标签，不会停在「功能」页。
    #[test]
    fn open_for_resets_to_content_tab_and_keeps_replace_row() {
        let mut p = FindPanel::default();
        p.tab = FindTab::Features;
        p.open_for(true);
        assert!(p.open);
        assert!(p.replace_row);
        assert_eq!(p.tab, FindTab::Content);
        assert_eq!(p.feature_cursor, 0);
    }

    /// 命中摘要只截取命中所在行，长行在命中两侧保留上下文并以省略号收口。
    #[test]
    fn snippet_parts_keeps_match_visible_in_long_chinese_line() {
        let text = format!("{}密钥{}", "前".repeat(40), "后".repeat(60));
        let start = text.find("密钥").unwrap();
        let hit = Hit {
            block: 0,
            start,
            end: start + "密钥".len(),
        };
        let (before, matched, after) = snippet_parts(&text, &hit);
        assert_eq!(matched, "密钥");
        assert!(before.starts_with('…'), "超长前缀应截断: {before}");
        assert!(before.ends_with('前'));
        assert!(after.ends_with('…'), "超长后缀应截断: {after}");
        assert!(after.starts_with('后'));
    }
}
