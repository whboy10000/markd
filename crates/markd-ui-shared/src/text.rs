//! 渲染层与编辑器共享的文本排版 / 命中几何辅助。
//!
//! 这些函数只依赖 egui 与 galley 数据结构，不依赖任何业务模块；
//! 下沉到这里后，通用渲染层（`markd-ui-render`）与代码域 UI
//! （`markd-ui-code`）可以共用同一份口径，避免两块各自维护一套选区/命中算法。

use unicode_segmentation::UnicodeSegmentation;

/// `idx`（字符下标）落在某个字素簇内部时返回该簇的 `[start, end)`；
/// 正好在字素簇边界（含 0 与文本末尾）返回 `None`。
///
/// emoji 常由多个码点组成——`💡` + `U+FE0F` 变体选择符、肤色修饰、
/// ZWJ 序列、国旗的两个区域指示符——epaint 的光标按字符计，鼠标落在
/// 表情右半边会返回簇内部的插入点。不在这里收紧的话，双击只会选中
/// 一个不可见的变体选择符、退格/删除也只删半个表情，用户看到的就是
/// 「表情选不中、删不掉」。
pub fn grapheme_span_around(text: &str, idx: usize) -> Option<(usize, usize)> {
    let mut at = 0usize;
    for g in text.graphemes(true) {
        let n = g.chars().count();
        let end = at + n;
        if idx > at && idx < end {
            return Some((at, end));
        }
        if idx <= at {
            break;
        }
        at = end;
    }
    None
}

/// `idx`（字符下标）所在的字素簇 `[start, end)`，包含簇首下标。
/// 与 `grapheme_span_around` 的区别：这里落在簇边界时也返回该簇，
/// 用于「按单个字符删除后把整簇残留一起清掉」这类判定。
pub fn grapheme_span_at(text: &str, idx: usize) -> Option<(usize, usize)> {
    let mut at = 0usize;
    for g in text.graphemes(true) {
        let n = g.chars().count();
        let end = at + n;
        if idx >= at && idx < end {
            return Some((at, end));
        }
        at = end;
    }
    None
}

/// 从 `start` 起的那个字素簇的结束字符下标（用于按下的字符格取格右界）。
/// `start` 落在簇内部时取所在簇的右界；越界原样返回。
pub fn grapheme_end_at(text: &str, start: usize) -> usize {
    let mut at = 0usize;
    for g in text.graphemes(true) {
        let n = g.chars().count();
        let end = at + n;
        if start >= at && start < end {
            return end;
        }
        if start < at {
            break;
        }
        at = end;
    }
    start
}

/// 指针在 galley 上的字符下标：与 `cursor_from_pos` 相同口径，但落在
/// 多码点字素簇内部时按指针在簇内的左右半边收到簇首/簇尾。
///
/// 例：`💡\u{FE0F}` 的两个字形推进宽度是 16 + 0，`cursor_from_pos` 在
/// 表情右半边只能返回簇内部的 `1`；按中点落到右侧后返回完整的 `2`，
/// 光标不会卡在 `💡` 与变体选择符之间。
pub fn cursor_index_at_pos(galley: &egui::Galley, local: egui::Vec2) -> usize {
    let text = galley.text();
    let max = text.chars().count();
    let raw = galley.cursor_from_pos(local).index.0.min(max);
    let Some((s, e)) = grapheme_span_around(text, raw) else {
        return raw;
    };
    let xs = galley
        .pos_from_cursor(egui::text::CCursor::new(s))
        .center()
        .x;
    let xe = galley
        .pos_from_cursor(egui::text::CCursor::new(e))
        .center()
        .x;
    if local.x >= (xs + xe) * 0.5 { e } else { s }
}

/// 字素簇版本的 `word_bounds`：双击选词时把 emoji 等字素簇当作一个整体。
///
/// 旧实现按单个 `char` 判词边界，`💡\u{FE0F}` 的光标落在变体选择符上时
/// 只会返回 `(1, 2)`（一个零宽字符），高亮几乎看不见、退格也只删掉
/// 变体选择符而留下表情。这里以字素簇为单位：非字母数字的表情整簇选中，
/// 连续字母/数字/汉字/下划线仍连成一个词。
pub fn word_bounds_graphemes(text: &str, pos: usize) -> (usize, usize) {
    let mut clusters: Vec<(usize, usize, bool)> = Vec::new();
    let mut at = 0usize;
    for g in text.graphemes(true) {
        let n = g.chars().count();
        let first = g.chars().next().unwrap_or(' ');
        clusters.push((at, at + n, first.is_alphanumeric() || first == '_'));
        at += n;
    }
    let Some(last) = clusters.len().checked_sub(1) else {
        return (0, 0);
    };
    let pos = pos.min(last);
    let ci = clusters
        .iter()
        .position(|&(s, e, _)| pos >= s && pos < e)
        .unwrap_or(last);
    if !clusters[ci].2 {
        return (clusters[ci].0, clusters[ci].1);
    }
    let mut a = ci;
    while a > 0 && clusters[a - 1].2 {
        a -= 1;
    }
    let mut z = ci;
    while z < last && clusters[z + 1].2 {
        z += 1;
    }
    (clusters[a].0, clusters[z].1)
}

/// 用显式宽度排版成 galley 再交给 Label，并把 galley 一并返回供点击命中测试。
/// `Label` 默认按 Ui 的 wrap 模式决定宽度，横向布局（引用/列表）里会退化成
/// 无限宽导致长段落不换行；这里直接给定宽度，任何布局下都会换行。
pub fn layout_label(
    ui: &mut egui::Ui,
    mut job: egui::text::LayoutJob,
    max_w: f32,
    sense: egui::Sense,
) -> (egui::Response, std::sync::Arc<egui::Galley>) {
    let avail = ui.available_width();
    let w = if avail.is_finite() {
        avail.min(max_w)
    } else {
        max_w
    };
    job.wrap.max_width = w.max(80.0);
    job.wrap.break_anywhere = true;
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let resp = ui.add(egui::Label::new(egui::WidgetText::Galley(galley.clone())).sense(sense));
    (resp, galley)
}

/// 这次指针事件是否归属当前 UI 层。
///
/// `primary_clicked()` / `press_origin()` / `button_pressed()` 是全局的：
/// 语言下拉这类弹层盖在正文上方时，点弹层里的搜索框也会置位，坐标还是弹层
/// 的。块级「点留白聚焦 TextEdit」和渲染态「按下即锚定跨块选区」若不看层，
/// 就会把弹层点击当成正文点击——焦点被抢回代码块，或凭空建出选区把随后
/// 的输入吃掉（用户报的「搜 Python 时选不中搜索框，反而选了代码」）。
/// 与帧末空白点击判定同源：只认事件归属本层的指针。
pub fn pointer_on_ui_layer(ui: &egui::Ui, p: egui::Pos2) -> bool {
    ui.ctx()
        .layer_id_at(p)
        .is_none_or(|layer| layer == ui.layer_id())
}

/// 跨块选区在当前块里的字符区间 `[start, end)`。
pub fn cross_sel_chars(
    sel: Option<(usize, usize, usize, usize)>,
    idx: usize,
    text_len: usize,
) -> Option<(usize, usize)> {
    let (a, ac, b, bc) = sel?;
    let (start_b, start_c, end_b, end_c) = if (a, ac) <= (b, bc) {
        (a, ac, b, bc)
    } else {
        (b, bc, a, ac)
    };
    if idx < start_b || idx > end_b {
        return None;
    }
    let s0 = if idx == start_b {
        start_c.min(text_len)
    } else {
        0
    };
    let e0 = if idx == end_b {
        end_c.min(text_len)
    } else {
        text_len
    };
    (s0 < e0).then_some((s0, e0))
}

/// 按字符区间 [start, end) 收集 galley 每一行的选区矩形。
/// 渲染态 text_response 与编辑态活动块（自己画选区高亮）共用。
///
/// `band = Some((左, 右))` 时按「行带」铺色：某行的开头被选中就从行带左缘画起
/// （覆盖列表圆点、任务复选框、缩进那片空白）；只有当该行末尾的显式换行符本身
/// 也在选区内（`row.ends_with_newline`）时，右缘才铺到行带右缘。软折行和段落
/// 最后一行即使文字全选中，也只铺到该行最后一个字的右缘——否则选区右边会甩出
/// 一条几百像素宽的纯空白蓝带，看起来像多选了一整片空白。不传 `band` 时只按字形宽度画。
pub fn selection_shapes(
    galley: &egui::Galley,
    origin: egui::Pos2,
    (start, end): (usize, usize),
    color: egui::Color32,
    band: Option<(f32, f32)>,
) -> Vec<egui::Shape> {
    let text_len = galley.text().chars().count();
    let s0 = start.min(text_len);
    let e0 = end.min(text_len);
    if s0 >= e0 {
        return Vec::new();
    }
    // 行带坐标换到 galley 局部系（下面所有矩形都按 origin 平移）。
    let band_local = band.map(|(l, r)| (l - origin.x, r - origin.x));
    let mut shapes = Vec::new();
    let mut acc = 0usize;
    for row in &galley.rows {
        let n = row.char_count_including_newline().0;
        let (rs, re) = (acc, acc + n);
        acc = re;
        let lo = s0.clamp(rs, re);
        let hi = e0.clamp(rs, re);
        if hi <= lo {
            // 整行被跨过的空行（只有换行符）：有行带就铺满整带，否则画一小段行首。
            if s0 <= rs && e0 >= re {
                let (x0, x1) = match band_local {
                    Some((l, r)) => (l, r),
                    None => (0.0, 6.0),
                };
                let rect = egui::Rect::from_min_max(
                    egui::Pos2::new(x0, row.pos.y),
                    egui::Pos2::new(x1, row.pos.y + row.row.size.y.max(1.0)),
                )
                .translate(origin.to_vec2());
                shapes.push(egui::Shape::rect_filled(rect, 0.0, color));
            }
            continue;
        }
        // egui 的 pos_from_cursor 是「插入点」矩形（零宽）：索引 i
        // 的 x 是第 i 个字符的左边界。所以选中延伸到行末时要用
        // 边界 re（最后一字之后的插入点），不能用 re-1 的右缘——
        // 那样每行最后一个字永远少一截、不被高亮覆盖。
        let x0 = if lo == rs {
            band_local.map(|(l, _)| l)
        } else {
            None
        }
        .unwrap_or_else(|| galley.pos_from_cursor(egui::text::CCursor::new(lo)).left());
        let x1 = if e0 >= re && row.ends_with_newline {
            band_local.map(|(_, r)| r)
        } else {
            None
        }
        .unwrap_or_else(|| galley.pos_from_cursor(egui::text::CCursor::new(hi)).left());
        let rect = egui::Rect::from_min_max(
            egui::Pos2::new(x0, row.pos.y),
            egui::Pos2::new(x1.max(x0), row.pos.y + row.row.size.y),
        )
        .translate(origin.to_vec2());
        shapes.push(egui::Shape::rect_filled(rect, 0.0, color));
    }
    shapes
}

/// 按字符区间收集贴合字形基线的下划线（链接使用）。
///
/// epaint 0.37 的内置 `TextFormat::underline` 画在 `glyph.logical_rect().bottom()`，
/// 也就是整行行框的底部：正文行高被用户样式设成 1.85 时，下划线会落到文字下方
/// 十来个像素处，看起来悬空。这里直接按每行字形的基线定位，既保留显式行高，
/// 又让下划线始终紧贴文字；跨行链接逐行各画一段。首尾空白不下划线。
pub fn underline_shapes(
    galley: &egui::Galley,
    origin: egui::Pos2,
    ranges: &[(usize, usize)],
    color: egui::Color32,
    thickness: f32,
) -> Vec<egui::Shape> {
    let mut shapes = Vec::new();
    if ranges.is_empty() || thickness <= 0.0 {
        return shapes;
    }
    let mut row_start = 0usize;
    for row in &galley.rows {
        let n = row.row.glyphs.len();
        let row_end = row_start + n;
        for &(a, b) in ranges {
            let lo = a.max(row_start);
            let hi = b.min(row_end);
            if lo >= hi {
                continue;
            }
            let mut i0 = lo - row_start;
            let mut i1 = hi - row_start;
            while i0 < i1 && row.row.glyphs[i0].chr.is_whitespace() {
                i0 += 1;
            }
            while i1 > i0 && row.row.glyphs[i1 - 1].chr.is_whitespace() {
                i1 -= 1;
            }
            if i0 >= i1 {
                continue;
            }
            let first = &row.row.glyphs[i0];
            let last = &row.row.glyphs[i1 - 1];
            let x0 = origin.x + row.pos.x + first.pos.x;
            let x1 = origin.x + row.pos.x + last.max_x();
            // 基线 + 字高的一小段偏移：贴住字母底部，又不会压到字形墨迹。
            let gap = (first.font_height * 0.14).clamp(1.2, 4.0);
            let top = origin.y + row.pos.y + first.pos.y + gap - thickness * 0.5;
            let rect = egui::Rect::from_min_max(
                egui::Pos2::new(x0, top),
                egui::Pos2::new(x1.max(x0 + 0.5), top + thickness),
            );
            shapes.push(egui::Shape::rect_filled(rect, 0.0, color));
        }
        row_start += row.char_count_including_newline().0;
    }
    shapes
}

/// 指针位置同时返回「按下字符格左界下标」与「最近插入点下标」。
///
/// `cursor_from_pos` 给的是最近的插入点，按在字符右半边时光标会落到该字之**后**。
/// 拖选锚点若直接用这个光标，按下那个字就不在选区里，表现为「从前往后拖，第一个字
/// 没选中」「从后往前拖，最后一个字没选中」。所以按下时把字符格一并记下，起拖后按
/// 拖动方向决定锚点取格左界还是格右界。
///
/// 两处都按 galley 字符下标计：编辑态 galley 含隐藏标记，调用方再用
/// `plain_char_index` 换成所见文本下标。按在行尾右侧的空白里时没有字符格，
/// 格下标等于该行最后一个字之后的位置（`cell == caret`）。
pub fn press_cells(galley: &egui::Galley, local: egui::Vec2) -> (usize, usize) {
    let max = galley.text().chars().count();
    let caret = cursor_index_at_pos(galley, local);
    // 行按**竖直位置**选，不能按光标下标推：多行文本（代码块）里光标下标落在
    // 上一行的换行符上时，按下标选行会把下一行的 x 拿去和上一行的字比，格点
    // 一路退到行首。y 的判定与 cursor_from_pos 同口径：行内优先，否则取最近行。
    let row_dist = |row: &egui::epaint::text::PlacedRow, y: f32| -> f32 {
        let (top, bottom) = (row.min_y(), row.max_y());
        if y < top {
            top - y
        } else if y > bottom {
            y - bottom
        } else {
            0.0
        }
    };
    let best = galley
        .rows
        .iter()
        .map(|row| row_dist(row, local.y))
        .fold(f32::INFINITY, f32::min);
    let mut acc = 0usize;
    for row in &galley.rows {
        if row_dist(row, local.y) <= best {
            // 字符格只在这一行里找：第一个「右缘还在指针右侧」的字就是它。
            let x = local.x - row.pos.x;
            let cell = row
                .glyphs
                .iter()
                .position(|g| x < g.max_x())
                .unwrap_or(row.glyphs.len());
            // 多字形字素簇（国旗 / ZWJ 等）里按在非首字形上时，字符格收到簇首，
            // 锚点才能把整个表情纳入选区。
            let cell = if cell < row.glyphs.len() {
                grapheme_span_around(galley.text(), acc + cell)
                    .map_or(cell, |(s, _)| s.saturating_sub(acc))
            } else {
                cell
            };
            return (acc + cell, caret);
        }
        acc += row.char_count_including_newline().0;
    }
    (max, max)
}
