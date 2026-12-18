use super::*;
use crate::prelude::*;

/// 思维导图样式，存在围栏里的 `@style ...` 指令行。
/// 旧文档的 `%% markd-style ...` 注释仍能读取，写回时统一成新格式。
#[derive(Clone, Debug, PartialEq)]
pub struct MindStyle {
    pub skeleton: MindSkeleton,
    pub dir: MindDir,
    /// 连线类型：逻辑图里父子连线的走线形状。
    pub connector: MindConnector,
    pub theme: MindThemeKind,
    pub bg: Option<Color32>,
    pub shape: MindShape,
    /// 思维导图专属字号；默认 18，「大字体」开关切到 20。
    pub font_size: u16,
    /// 节点字体族。
    pub font_family: MindFont,
    /// 字体粗细档位。
    pub font_weight: MindFontWeight,
    /// 主题样式覆盖项：不设时用内置配色/主题边框。
    pub fill: Option<Color32>,
    pub border: Option<Color32>,
    pub border_width: f32,
    pub line: Option<Color32>,
    pub line_width: f32,
    /// 线条是否由粗渐细；关闭时整条线等宽。
    pub line_taper: bool,
    /// 分支连线类型：实线 / 虚线 / 手绘。
    pub line_style: MindLineStyle,
    /// 分支连线按分支循环取彩虹色。
    pub rainbow: bool,
    /// 彩虹配色索引（RAINBOW_PALETTES）。
    pub rainbow_palette: u8,
    /// 节点编号样式。
    pub numbering: MindNumbering,
    /// 编号作用到第几层。
    pub numbering_depth: MindNumberingDepth,
    /// 分支连线终点样式。
    pub endpoint: MindEndpoint,
    /// 布局：隐藏中心主题、分支自由布局、紧凑布局、自动平衡、同级对齐。
    pub hide_root: bool,
    pub free_layout: bool,
    pub compact: bool,
    pub auto_balance_layout: bool,
    pub align_siblings: bool,
    /// 字体族：默认正文字体 / 等宽字体。
    pub mono: bool,
    /// 节点文字的粗体 / 斜体 / 下划线。
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// 删除线。
    pub strike: bool,
    /// 节点文字在节点内的水平对齐。
    pub align: MindTextAlign,
    /// 所有节点文字统一覆盖的颜色；None 跟随主题。
    pub text_color: Option<Color32>,
    /// 节点边框用虚线（纸张/手绘风格）。
    pub dashed: bool,
    /// 边框类型：实线 / 虚线 / 点线 / 手绘实线 / 手绘虚线。
    pub border_style: MindBorderStyle,
    /// 分支主题（一级节点）的水平间距：列与列之间的距离。
    pub branch_gap_h: f32,
    /// 分支主题的垂直间距：同层兄弟节点之间的距离。
    pub branch_gap_v: f32,
    /// 子主题（二级及更深）的水平间距。
    pub child_gap_h: f32,
    /// 子主题的垂直间距。
    pub child_gap_v: f32,
    /// 是否把所有主题节点固定为统一宽度。
    pub fixed_width: bool,
    /// 固定宽度（逻辑像素，缩放时按 zoom 换算）。
    pub width_px: f32,
    /// 画布背景图片的本地路径；None 表示纯色背景。
    pub bg_image: Option<String>,
    /// 被收起的节点序号：这些节点的整棵子树在画布上隐藏。
    pub collapsed: Vec<usize>,
    /// 画布水印文字；空串表示不画。
    pub watermark: String,
    /// 手动拖过的节点坐标（键为节点在大纲里的行号，值为画布内中心点）。
    /// 没在列表里的节点继续用自动布局。
    pub positions: Vec<(usize, Vec2)>,
    /// 摘要气泡：挂在某一行节点上，值为 (行号, 文字)。
    /// 渲染成节点右侧（左侧布局时在左侧）的大括号 + 彩色气泡。
    pub summaries: Vec<(usize, String)>,
    /// 外框：需要画虚线包围框的节点序号（解析树里的顺序）。
    pub frames: Vec<usize>,
    /// 标注气泡：节点序号 → 文字，画在节点上方的红色气泡里。
    pub annotations: Vec<(usize, String)>,
    /// 节点标签：节点序号 → 多个标签，画在节点下方的灰色小 chip 里。
    pub tags: Vec<(usize, Vec<String>)>,
    /// 标签是否自动按字典序排序。
    pub auto_sort_tags: bool,
    /// 单个节点的样式覆盖：节点序号 → 填充/边框/文字/虚线，优先于全局样式。
    pub node_styles: Vec<(usize, MindNodeStyle)>,
    /// 单个节点的加粗覆盖：节点序号 → 是否加粗；用来让快捷加粗只作用于选中节点。
    pub node_bold: Vec<(usize, bool)>,
    /// 关联线：任意两个节点之间的虚线箭头，可带说明文字。
    pub relations: Vec<MindRelation>,
}

impl MindStyle {
    /// 某个节点的标签列表。
    pub fn tags_of(&self, idx: usize) -> &[String] {
        self.tags
            .iter()
            .find(|(i, _)| *i == idx)
            .map(|(_, t)| t.as_slice())
            .unwrap_or(&[])
    }

    /// 设置某个节点的标签；空列表表示移除该节点的标签。
    pub fn set_tags(&mut self, idx: usize, mut tags: Vec<String>) {
        if self.auto_sort_tags {
            tags.sort();
        }
        tags.dedup();
        if tags.is_empty() {
            self.tags.retain(|(i, _)| *i != idx);
            return;
        }
        if let Some(entry) = self.tags.iter_mut().find(|(i, _)| *i == idx) {
            entry.1 = tags;
        } else {
            self.tags.push((idx, tags));
        }
        self.tags.sort_by_key(|(i, _)| *i);
    }

    /// 切换自动排序后，对所有已有标签重新排序。
    pub fn resort_tags(&mut self) {
        if self.auto_sort_tags {
            for (_, tags) in &mut self.tags {
                tags.sort();
                tags.dedup();
            }
        }
    }

    /// 画布底色：未显式设置时用统一的暖白 #FCFCFC。
    /// 显式设为 None 仍表示「无填充」（用户在画布样式里主动选的透明）。
    pub fn canvas_color(&self) -> Color32 {
        self.bg
            .unwrap_or_else(|| Color32::from_rgb(0xFC, 0xFC, 0xFC))
    }

    /// 切换配色时同步画布底色：深色风格用自带的深色底，
    /// 浅色风格统一用暖白 #FCFCFC，不再把已有背景清成 None（透明）。
    pub fn apply_theme_background(&mut self, kind: MindThemeKind) {
        self.bg = Some(
            kind.canvas_bg()
                .unwrap_or_else(|| Color32::from_rgb(0xFC, 0xFC, 0xFC)),
        );
    }

    /// 某个节点的标注文字。
    pub fn annotation_of(&self, idx: usize) -> Option<&str> {
        self.annotations
            .iter()
            .find(|(i, _)| *i == idx)
            .map(|(_, t)| t.as_str())
    }

    /// 给节点设置标注；文字为空白则移除。
    pub fn set_annotation(&mut self, idx: usize, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            self.annotations.retain(|(i, _)| *i != idx);
            return;
        }
        if let Some(entry) = self.annotations.iter_mut().find(|(i, _)| *i == idx) {
            entry.1 = text.to_string();
        } else {
            self.annotations.push((idx, text.to_string()));
        }
        self.annotations.sort_by_key(|(i, _)| *i);
    }

    /// 某个节点是否带外框。
    pub fn has_frame(&self, idx: usize) -> bool {
        self.frames.contains(&idx)
    }

    /// 某个节点自己的样式覆盖。
    pub fn node_style_of(&self, idx: usize) -> Option<&MindNodeStyle> {
        self.node_styles
            .iter()
            .find(|(i, _)| *i == idx)
            .map(|(_, s)| s)
    }

    /// 给单个节点套用样式；只影响这个节点，其它节点仍跟随全局/主题。
    pub fn set_node_style(&mut self, idx: usize, style: MindNodeStyle) {
        if let Some(entry) = self.node_styles.iter_mut().find(|(i, _)| *i == idx) {
            entry.1 = style;
        } else {
            self.node_styles.push((idx, style));
            self.node_styles.sort_by_key(|(i, _)| *i);
        }
    }

    /// 某个节点自己的加粗覆盖；None 表示跟随全局。
    pub fn node_bold_of(&self, idx: usize) -> Option<bool> {
        self.node_bold
            .iter()
            .find(|(i, _)| *i == idx)
            .map(|(_, bold)| *bold)
    }

    /// 只改某个节点的字重；其它节点不变。
    pub fn set_node_bold(&mut self, idx: usize, bold: bool) {
        if let Some(entry) = self.node_bold.iter_mut().find(|(i, _)| *i == idx) {
            entry.1 = bold;
        } else {
            self.node_bold.push((idx, bold));
            self.node_bold.sort_by_key(|(i, _)| *i);
        }
    }

    /// 清除全部单节点加粗覆盖，让所有节点重新跟随全局字重。
    pub fn clear_node_bold(&mut self) {
        self.node_bold.clear();
    }

    /// 节点最终是否加粗：单节点覆盖 > 全局加粗 / 字重 > 中心主题默认加粗。
    pub fn node_is_bold(&self, idx: usize, depth: usize) -> bool {
        self.node_bold_of(idx)
            .unwrap_or(self.bold || self.font_weight.is_bold() || depth == 0)
    }

    /// 取消某个节点的样式覆盖，让它重新跟随全局样式。
    pub fn clear_node_style(&mut self, idx: usize) {
        self.node_styles.retain(|(i, _)| *i != idx);
    }

    /// 给节点添加 / 取消外框。
    pub fn toggle_frame(&mut self, idx: usize) {
        if let Some(pos) = self.frames.iter().position(|i| *i == idx) {
            self.frames.remove(pos);
        } else {
            self.frames.push(idx);
            self.frames.sort_unstable();
        }
    }

    /// 某一行节点上的摘要文字。
    pub fn summary_of(&self, line: usize) -> Option<&str> {
        self.summaries
            .iter()
            .find(|(i, _)| *i == line)
            .map(|(_, t)| t.as_str())
    }

    /// 给某一行节点设置摘要；文字为空白则移除。
    pub fn set_summary(&mut self, line: usize, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            self.summaries.retain(|(i, _)| *i != line);
            return;
        }
        if let Some(entry) = self.summaries.iter_mut().find(|(i, _)| *i == line) {
            entry.1 = text.to_string();
        } else {
            self.summaries.push((line, text.to_string()));
        }
        self.summaries.sort_by_key(|(i, _)| *i);
    }

    pub fn position_of(&self, line: usize) -> Option<Vec2> {
        self.positions
            .iter()
            .find(|(i, _)| *i == line)
            .map(|(_, p)| *p)
    }

    pub fn set_position(&mut self, line: usize, pos: Vec2) {
        if let Some(entry) = self.positions.iter_mut().find(|(i, _)| *i == line) {
            entry.1 = pos;
        } else {
            self.positions.push((line, pos));
        }
        self.positions.sort_by_key(|(i, _)| *i);
        // 只要拖动过节点，就按手动坐标渲染，否则布局会立刻把节点弹回自动位置。
        self.free_layout = true;
    }

    pub fn clear_positions(&mut self) {
        self.positions.clear();
    }

    /// 两个节点之间是否已有连接（不区分方向）。
    pub fn relation_between(&self, a: usize, b: usize) -> Option<&MindRelation> {
        self.relations
            .iter()
            .find(|r| (r.from == a && r.to == b) || (r.from == b && r.to == a))
    }

    /// 给两个节点建立关联；已存在同一对节点时更新说明文字。
    pub fn set_relation(&mut self, from: usize, to: usize, label: &str) {
        if from == to {
            return;
        }
        let label = label.trim();
        if let Some(entry) = self
            .relations
            .iter_mut()
            .find(|r| (r.from == from && r.to == to) || (r.from == to && r.to == from))
        {
            entry.label = label.to_string();
        } else {
            self.relations.push(MindRelation {
                from,
                to,
                label: label.to_string(),
            });
        }
        self.relations
            .sort_by_key(|r| (r.from.min(r.to), r.from.max(r.to)));
    }

    /// 移除两个节点之间的关联。
    pub fn remove_relation(&mut self, a: usize, b: usize) {
        self.relations
            .retain(|r| !((r.from == a && r.to == b) || (r.from == b && r.to == a)));
    }
}

/// 新建思维导图的默认样式：实心卡片 + 晨曦配色。
pub fn default_mindmap_style() -> MindStyle {
    MindStyle {
        // 默认就是参考图里的锥形分支：中心白底红框，粗弧细横线。
        skeleton: MindSkeleton::Basic(BasicStyle::Card),
        dir: MindDir::Both,
        theme: MindThemeKind::Dawn,
        // 默认开启分支自由布局，中心以外的节点可以直接拖动。
        free_layout: true,
        // 中心卡片与分支卡片之间留出一段水平/弧形连接距离。
        branch_gap_h: 60.0,
        branch_gap_v: 70.0,
        child_gap_h: 28.0,
        child_gap_v: 14.0,
        fill: Some(egui::Color32::from_rgb(0xC7, 0x65, 0x4E)),
        line_width: 3.0,
        // 默认连线类型必须是曲线，否则基础样式会走通用折线，而不是项目算法。
        connector: MindConnector::Curve,
        line_taper: true,
        // 首次插入时中心主题显式加粗，后续编辑就不会回落到常规字重。
        node_bold: vec![(0, true)],
        rainbow: true,
        ..MindStyle::default()
    }
}

impl Default for MindStyle {
    fn default() -> Self {
        Self {
            // 新建思维导图默认双侧分支，中心主题落在画布正中。
            skeleton: MindSkeleton::Logic,
            dir: MindDir::Both,
            connector: MindConnector::RoundElbow,
            // 默认用「晨曦」：暖白中心 + 红橙黄绿青紫的分支，干净又有清晨的暖意。
            theme: MindThemeKind::Dawn,
            bg: Some(egui::Color32::from_rgb(0xFC, 0xFC, 0xFC)),
            shape: MindShape::Round,
            font_size: 18,
            font_family: MindFont::PuhuiTi,
            font_weight: MindFontWeight::Medium,
            fill: None,
            border: None,
            border_width: 1.2,
            line: None,
            line_width: 1.4,
            line_taper: false,
            line_style: MindLineStyle::Solid,
            // 默认开启彩虹分支：每个一级分支一种颜色，配曲线由粗到细更出彩。
            rainbow: true,
            rainbow_palette: 0,
            numbering: MindNumbering::None,
            numbering_depth: MindNumberingDepth::One,
            endpoint: MindEndpoint::None,
            hide_root: false,
            free_layout: true,
            compact: false,
            auto_balance_layout: true,
            align_siblings: false,
            mono: false,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            align: MindTextAlign::Left,
            text_color: None,
            dashed: false,
            border_style: MindBorderStyle::Solid,
            branch_gap_h: 56.0,
            branch_gap_v: 26.0,
            // 子主题默认比分支主题更松：层级越深，留白越大，读起来不挤。
            child_gap_h: 96.0,
            child_gap_v: 36.0,
            fixed_width: false,
            width_px: 107.0,
            bg_image: None,
            collapsed: Vec::new(),
            watermark: String::new(),
            positions: Vec::new(),
            summaries: Vec::new(),
            frames: Vec::new(),
            annotations: Vec::new(),
            tags: Vec::new(),
            auto_sort_tags: true,
            node_styles: Vec::new(),
            node_bold: Vec::new(),
            relations: Vec::new(),
        }
    }
}
