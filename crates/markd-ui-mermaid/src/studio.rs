//! Mermaid Studio：独立的 Mermaid V13 配置与模板窗口。
//!
//! 窗口顶部是一排选项卡——「分类 / 布局 / 插件布局 / 网格布局 / Text 数学公式 /
//! 配置 / 主题 / 字体」；左侧是当前选项卡的内容，右侧实时给出按 Mermaid V13
//! 语法生成的完整围栏代码（含 YAML frontmatter）。复制出去即可在其它支持
//! Mermaid 的编辑器中预览，也可以直接插入当前文档。

use crate::button::{group_color, paint_group_glyph, paint_mermaid_mark, paint_search_icon};
use crate::templates::{MERMAID_GROUPS, MermaidDiagram, all_diagrams, diagram_count};
use egui::{
    Align, Align2, ComboBox, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2,
};
use markd_core_theme::theme::Theme;
use markd_ui_icons::icons::IconCache;

/// 工作室窗口标题。
pub const STUDIO_TITLE: &str = "Mermaid 工作室";
/// 顶部选项卡标题（顺序与用户给定的布局一致）。
pub const STUDIO_TABS: [&str; 8] = [
    "分类",
    "布局",
    "插件布局",
    "网格布局",
    "Text数学公式",
    "配置",
    "主题",
    "字体",
];

const CARD_H: f32 = 92.0;

/// 布局（流程图方向 / 曲线 / 交叉线 / 分组标题）。
#[derive(Clone)]
pub struct LayoutOptions {
    /// `flowchart` / `graph` 的方向；`None` 保持模板原方向。
    pub direction: Option<String>,
    /// 连线曲线样式（`curve`）。
    pub curve: Option<String>,
    /// 连线交叉样式（`lineHops`）：空串=默认，`true` / `false` / `arc`。
    pub line_hops: String,
    /// 分组标题位置（`groupTitlePosition`）。
    pub group_title_position: Option<String>,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            direction: None,
            curve: None,
            line_hops: String::new(),
            group_title_position: None,
        }
    }
}

/// 插件 / 布局引擎相关选项。
#[derive(Clone)]
pub struct PluginOptions {
    /// 布局引擎：默认 `layered`，可选 `dagre` / `elk` / `tidy-tree` / `cose-bilkent`。
    pub layout: String,
    /// 手绘风格（`look: handDrawn`）。
    pub hand_drawn: bool,
    /// ELK 合并边（需 `layout: elk`）。
    pub elk_merge_edges: bool,
    /// ELK 节点布局策略。
    pub elk_node_strategy: String,
    /// ELK 节点对齐方式。
    pub elk_node_alignment: String,
}

impl Default for PluginOptions {
    fn default() -> Self {
        Self {
            layout: "layered".to_string(),
            hand_drawn: false,
            elk_merge_edges: false,
            elk_node_strategy: "BRANDES_KOEPF".to_string(),
            elk_node_alignment: "BALANCED".to_string(),
        }
    }
}

/// 网格 / 流程图间距（`flowchart.*`）。
#[derive(Clone)]
pub struct GridOptions {
    pub node_spacing: u32,
    pub rank_spacing: u32,
    pub padding: u32,
    pub diagram_padding: u32,
    pub wrapping_width: u32,
}

impl Default for GridOptions {
    fn default() -> Self {
        Self {
            node_spacing: 50,
            rank_spacing: 50,
            padding: 15,
            diagram_padding: 8,
            wrapping_width: 200,
        }
    }
}

/// 文本与数学公式相关选项。
#[derive(Clone)]
pub struct TextOptions {
    pub markdown_auto_wrap: bool,
    pub markdown_always_on: bool,
    pub html_labels: bool,
}

impl Default for TextOptions {
    fn default() -> Self {
        Self {
            markdown_auto_wrap: true,
            markdown_always_on: false,
            html_labels: true,
        }
    }
}

/// 通用配置（标题 / 确定性渲染 / 额外 YAML）。
#[derive(Clone)]
pub struct ConfigOptions {
    pub title: String,
    pub deterministic: bool,
    pub deterministic_ids: bool,
    pub extra_yaml: String,
}

impl Default for ConfigOptions {
    fn default() -> Self {
        Self {
            title: String::new(),
            deterministic: false,
            deterministic_ids: false,
            extra_yaml: String::new(),
        }
    }
}

/// 主题与 `themeVariables` 调色板。
#[derive(Clone)]
pub struct ThemeOptions {
    /// `default` / `neutral` / `dark` / `forest` / `base`。
    pub theme: String,
    /// 是否输出自定义 `themeVariables`。
    pub custom: bool,
    pub primary: [u8; 3],
    pub primary_text: [u8; 3],
    pub primary_border: [u8; 3],
    pub line_color: [u8; 3],
    pub secondary: [u8; 3],
    pub tertiary: [u8; 3],
    pub background: [u8; 3],
}

impl Default for ThemeOptions {
    fn default() -> Self {
        Self {
            theme: "default".to_string(),
            custom: false,
            primary: [0xEC, 0xEC, 0xFF],
            primary_text: [0x33, 0x33, 0x33],
            primary_border: [0x93, 0x70, 0xDB],
            line_color: [0x33, 0x33, 0x33],
            secondary: [0xFF, 0xFF, 0xDE],
            tertiary: [0xE8, 0xF5, 0xE9],
            background: [0xFF, 0xFF, 0xFF],
        }
    }
}

/// 字体选项（`fontFamily` / `fontSize`）。
#[derive(Clone)]
pub struct FontOptions {
    pub family: String,
    pub size: u32,
}

impl Default for FontOptions {
    fn default() -> Self {
        Self {
            family: String::new(),
            size: 16,
        }
    }
}

/// Mermaid Studio 的跨帧状态。
#[derive(Clone)]
pub struct MermaidStudio {
    pub tab: usize,
    pub selected_id: String,
    pub query: String,
    pub group: Option<usize>,
    pub layout: LayoutOptions,
    pub plugin: PluginOptions,
    pub grid: GridOptions,
    pub text: TextOptions,
    pub config: ConfigOptions,
    pub theme: ThemeOptions,
    pub font: FontOptions,
    copied_at: Option<f64>,
    /// 编辑已有块模式：右侧代码框变成可编辑的源码编辑器，顶栏按钮为「保存修改」。
    pub editing: bool,
    /// 编辑模式下的完整 Mermaid 围栏源码（含 YAML frontmatter）。
    pub draft: String,
    /// 上一次同步进 `draft` 的 frontmatter / 方向 / 选中模板，用于检测左侧面板改动。
    last_front: String,
    last_direction: Option<String>,
    last_selected: String,
}

impl Default for MermaidStudio {
    fn default() -> Self {
        Self {
            tab: 0,
            selected_id: "flowchart".to_string(),
            query: String::new(),
            group: None,
            layout: LayoutOptions::default(),
            plugin: PluginOptions::default(),
            grid: GridOptions::default(),
            text: TextOptions::default(),
            config: ConfigOptions::default(),
            theme: ThemeOptions::default(),
            font: FontOptions::default(),
            copied_at: None,
            editing: false,
            draft: String::new(),
            last_front: String::new(),
            last_direction: None,
            last_selected: "flowchart".to_string(),
        }
    }
}

/// 单帧 UI 结果：点关闭或插入模板。
#[derive(Default)]
pub struct StudioResponse {
    pub close: bool,
    /// 点击「插入文档」/ 双击模板时要写入文档的完整 Mermaid 围栏代码
    /// （含 ```mermaid 围栏与 YAML frontmatter 配置）。
    pub insert: Option<String>,
    /// 编辑模式下点击「保存修改」时，右侧编辑器里的完整 Mermaid 围栏代码。
    pub save: Option<String>,
}

/// 图表卡片被点击后的动作。
#[derive(Default)]
struct CardClick {
    select: Option<&'static str>,
    insert: Option<&'static str>,
}

impl MermaidStudio {
    /// 当前选中的图表目录项（找不到时回退到第一种图）。
    pub fn current_diagram(&self) -> &'static MermaidDiagram {
        if let Some(d) = all_diagrams().find(|d| d.id == self.selected_id) {
            return d;
        }
        all_diagrams()
            .next()
            .unwrap_or(&MERMAID_GROUPS[0].diagrams[0])
    }

    /// 按当前所有配置生成完整的 Mermaid 围栏代码。
    pub fn build_code(&self) -> String {
        let diag = self.current_diagram();
        let body = self.body_with_direction(strip_mermaid_fence(diag.template));
        let front = self.frontmatter();
        format!("```mermaid\n{front}{body}\n```")
    }

    /// 由文档里已有的 Mermaid 块创建编辑态 Studio：解析 frontmatter 配置、
    /// 识别图类型与方向，并把原始代码放进可编辑的 `draft`。
    pub fn for_edit(block_code: &str) -> Self {
        let trimmed = block_code.trim_end();
        let fenced = if trimmed.trim_start().starts_with("```") {
            trimmed.to_string()
        } else {
            format!("```mermaid\n{trimmed}\n```")
        };
        let inner = strip_mermaid_fence(&fenced);
        let (front, body) = split_frontmatter_text(&inner);
        let mut s = Self::default();
        s.editing = true;
        if let Some(f) = front {
            s.apply_frontmatter(f);
        }
        if let Some(dir) = detect_direction(body) {
            s.layout.direction = Some(dir);
        }
        if let Some(d) = detect_diagram(body) {
            s.selected_id = d.id.to_string();
        }
        s.draft = fenced;
        s.last_front = s.frontmatter();
        s.last_direction = s.layout.direction.clone();
        s.last_selected = s.selected_id.clone();
        s
    }

    /// 编辑模式下把左侧配置面板的改动同步到右侧代码：
    /// - 切换模板卡片：重新生成完整模板代码；
    /// - 修改方向：只改写正文里的 flowchart/graph 方向，保留用户自定义节点；
    /// - 修改配置项：只替换 frontmatter，保留正文与手动编辑内容。
    fn sync_edit_draft(&mut self) {
        if !self.editing {
            return;
        }
        if self.selected_id != self.last_selected {
            self.draft = self.build_code();
            self.last_selected = self.selected_id.clone();
            self.last_front = self.frontmatter();
            self.last_direction = self.layout.direction.clone();
            return;
        }
        let inner = strip_mermaid_fence(&self.draft);
        let (existing_front, body) = split_frontmatter_text(&inner);
        let mut new_body = body.to_string();
        let mut body_changed = false;
        if self.layout.direction != self.last_direction {
            if let Some(dir) = self.layout.direction.as_deref() {
                let rewritten = rewrite_direction(&new_body, dir);
                if rewritten != new_body {
                    new_body = rewritten;
                    body_changed = true;
                }
            }
            self.last_direction = self.layout.direction.clone();
        }
        let generated = self.frontmatter();
        let front_changed = generated != self.last_front;
        if front_changed {
            self.last_front = generated.clone();
        }
        if front_changed || body_changed {
            let front = if front_changed {
                generated
            } else {
                existing_front
                    .map(|f| format!("---\n{f}\n---\n"))
                    .unwrap_or_default()
            };
            self.draft = format!("```mermaid\n{front}{new_body}\n```");
        }
    }

    /// 解析已有 frontmatter 到配置字段（用于编辑已有块时左侧面板回显）。
    fn apply_frontmatter(&mut self, yaml: &str) {
        enum Section {
            Top,
            Config,
            ThemeVars,
            Flowchart,
            Elk,
            Unknown,
        }
        let mut section = Section::Top;
        let mut extra: Vec<String> = Vec::new();
        for raw in yaml.lines() {
            if raw.trim().is_empty() {
                continue;
            }
            let indent = raw.len() - raw.trim_start().len();
            let line = raw.trim();
            if indent == 0 {
                if let Some((k, v)) = split_kv(line) {
                    if k == "title" {
                        self.config.title = unquote(v);
                    } else if k == "config" {
                        section = Section::Config;
                    } else {
                        extra.push(line.to_string());
                    }
                }
                continue;
            }
            if indent == 2 {
                if line == "themeVariables:" {
                    section = Section::ThemeVars;
                    self.theme.custom = true;
                    continue;
                }
                if line == "flowchart:" {
                    section = Section::Flowchart;
                    continue;
                }
                if line == "elk:" {
                    section = Section::Elk;
                    continue;
                }
                if line.ends_with(':') {
                    section = Section::Unknown;
                    extra.push(line.to_string());
                    continue;
                }
                let Some((k, v)) = split_kv(line) else {
                    extra.push(line.to_string());
                    continue;
                };
                match k {
                    "layout" => self.plugin.layout = unquote(v),
                    "look" => self.plugin.hand_drawn = unquote(v) == "handDrawn",
                    "curve" => {
                        let v = unquote(v);
                        self.layout.curve = (!v.is_empty()).then_some(v);
                    }
                    "lineHops" => self.layout.line_hops = unquote(v),
                    "groupTitlePosition" => {
                        let v = unquote(v);
                        self.layout.group_title_position = (!v.is_empty()).then_some(v);
                    }
                    "theme" => self.theme.theme = unquote(v),
                    "fontFamily" => self.font.family = unquote(v),
                    "fontSize" => {
                        if let Ok(n) = v.parse::<u32>() {
                            self.font.size = n;
                        }
                    }
                    "markdownAutoWrap" => self.text.markdown_auto_wrap = v != "false",
                    "markdownAlwaysOn" => self.text.markdown_always_on = v == "true",
                    "deterministic" => self.config.deterministic = v == "true",
                    "deterministicIds" => self.config.deterministic_ids = v == "true",
                    _ => extra.push(line.to_string()),
                }
                continue;
            }
            // indent >= 4：当前子块内的键。
            if let Some((k, v)) = split_kv(line) {
                match section {
                    Section::ThemeVars => {
                        if let Some(rgb) = parse_hex(v) {
                            match k {
                                "primaryColor" => self.theme.primary = rgb,
                                "primaryTextColor" => self.theme.primary_text = rgb,
                                "primaryBorderColor" => self.theme.primary_border = rgb,
                                "lineColor" => self.theme.line_color = rgb,
                                "secondaryColor" => self.theme.secondary = rgb,
                                "tertiaryColor" => self.theme.tertiary = rgb,
                                "background" => self.theme.background = rgb,
                                _ => extra.push(line.to_string()),
                            }
                        } else {
                            extra.push(line.to_string());
                        }
                    }
                    Section::Flowchart => match k {
                        "nodeSpacing" => {
                            if let Ok(n) = v.parse() {
                                self.grid.node_spacing = n;
                            }
                        }
                        "rankSpacing" => {
                            if let Ok(n) = v.parse() {
                                self.grid.rank_spacing = n;
                            }
                        }
                        "padding" => {
                            if let Ok(n) = v.parse() {
                                self.grid.padding = n;
                            }
                        }
                        "diagramPadding" => {
                            if let Ok(n) = v.parse() {
                                self.grid.diagram_padding = n;
                            }
                        }
                        "wrappingWidth" => {
                            if let Ok(n) = v.parse() {
                                self.grid.wrapping_width = n;
                            }
                        }
                        "htmlLabels" => self.text.html_labels = v != "false",
                        _ => extra.push(line.to_string()),
                    },
                    Section::Elk => match k {
                        "mergeEdges" => self.plugin.elk_merge_edges = v == "true",
                        "nodePlacementStrategy" => self.plugin.elk_node_strategy = unquote(v),
                        "nodePlacementAlignment" => self.plugin.elk_node_alignment = unquote(v),
                        _ => extra.push(line.to_string()),
                    },
                    _ => extra.push(line.to_string()),
                }
            } else {
                extra.push(line.to_string());
            }
        }
        self.config.extra_yaml = extra.join("\n");
    }

    /// 生成 YAML frontmatter（没有配置项时返回空串）。
    pub fn frontmatter(&self) -> String {
        let mut cfg: Vec<String> = Vec::new();

        if self.plugin.layout != "layered" {
            cfg.push(format!("  layout: {}", yaml_quote(&self.plugin.layout)));
        }
        if self.plugin.hand_drawn {
            cfg.push("  look: handDrawn".to_string());
        }
        if let Some(curve) = self.layout.curve.as_deref().filter(|v| !v.is_empty()) {
            cfg.push(format!("  curve: {}", yaml_quote(curve)));
        }
        let hops = self.layout.line_hops.trim();
        if !hops.is_empty() && hops != "默认" {
            if hops == "true" || hops == "false" {
                cfg.push(format!("  lineHops: {hops}"));
            } else {
                cfg.push(format!("  lineHops: {}", yaml_quote(hops)));
            }
        }
        if let Some(pos) = self
            .layout
            .group_title_position
            .as_deref()
            .filter(|v| !v.is_empty())
        {
            cfg.push(format!("  groupTitlePosition: {}", yaml_quote(pos)));
        }

        if self.theme.theme != "default" {
            cfg.push(format!("  theme: {}", yaml_quote(&self.theme.theme)));
        }
        if self.theme.custom {
            cfg.push("  themeVariables:".to_string());
            for (key, rgb) in [
                ("primaryColor", self.theme.primary),
                ("primaryTextColor", self.theme.primary_text),
                ("primaryBorderColor", self.theme.primary_border),
                ("lineColor", self.theme.line_color),
                ("secondaryColor", self.theme.secondary),
                ("tertiaryColor", self.theme.tertiary),
                ("background", self.theme.background),
            ] {
                cfg.push(format!("    {key}: \"{}\"", hex_color(rgb)));
            }
        }

        let family = self.font.family.trim();
        if !family.is_empty() {
            cfg.push(format!("  fontFamily: {}", yaml_quote(family)));
        }
        if self.font.size != 16 {
            cfg.push(format!("  fontSize: {}", self.font.size));
        }

        if !self.text.markdown_auto_wrap {
            cfg.push("  markdownAutoWrap: false".to_string());
        }
        if self.text.markdown_always_on {
            cfg.push("  markdownAlwaysOn: true".to_string());
        }
        if self.config.deterministic {
            cfg.push("  deterministic: true".to_string());
        }
        if self.config.deterministic_ids {
            cfg.push("  deterministicIds: true".to_string());
        }

        let g = &self.grid;
        let mut flowchart: Vec<String> = Vec::new();
        if g.node_spacing != 50 {
            flowchart.push(format!("nodeSpacing: {}", g.node_spacing));
        }
        if g.rank_spacing != 50 {
            flowchart.push(format!("rankSpacing: {}", g.rank_spacing));
        }
        if g.padding != 15 {
            flowchart.push(format!("padding: {}", g.padding));
        }
        if g.diagram_padding != 8 {
            flowchart.push(format!("diagramPadding: {}", g.diagram_padding));
        }
        if g.wrapping_width != 200 {
            flowchart.push(format!("wrappingWidth: {}", g.wrapping_width));
        }
        if !self.text.html_labels {
            flowchart.push("htmlLabels: false".to_string());
        }
        if !flowchart.is_empty() {
            cfg.push("  flowchart:".to_string());
            for line in flowchart {
                cfg.push(format!("    {line}"));
            }
        }

        if self.plugin.layout == "elk" {
            cfg.push("  elk:".to_string());
            cfg.push(format!(
                "    mergeEdges: {}",
                if self.plugin.elk_merge_edges {
                    "true"
                } else {
                    "false"
                }
            ));
            cfg.push(format!(
                "    nodePlacementStrategy: {}",
                yaml_quote(&self.plugin.elk_node_strategy)
            ));
            cfg.push(format!(
                "    nodePlacementAlignment: {}",
                yaml_quote(&self.plugin.elk_node_alignment)
            ));
        }

        for line in self.config.extra_yaml.lines() {
            let line = line.trim_end();
            if !line.trim().is_empty() {
                cfg.push(format!("  {line}"));
            }
        }

        let title = self.config.title.trim();
        let mut out = String::new();
        if !title.is_empty() {
            out.push_str(&format!("title: {}\n", yaml_quote(title)));
        }
        if !cfg.is_empty() {
            out.push_str("config:\n");
            for line in cfg {
                out.push_str(&line);
                out.push('\n');
            }
        }
        if out.is_empty() {
            String::new()
        } else {
            format!("---\n{out}---\n")
        }
    }

    fn copied_recently(&self, now: f64) -> bool {
        self.copied_at.is_some_and(|t| now - t < 1.6)
    }

    /// 绘制整个工作室内容（标题栏 + 选项卡 + 左配置/右代码）。
    pub fn show(&mut self, ui: &mut Ui, theme: &Theme, icons: &mut IconCache) -> StudioResponse {
        let now = ui.input(|i| i.time);
        if self.editing {
            self.sync_edit_draft();
        }
        let code = if self.editing {
            self.draft.clone()
        } else {
            self.build_code()
        };
        let mut close = false;
        let mut insert_requested = false;
        let mut save_clicked = false;
        let mut copy_clicked = false;
        let mut insert_clicked = false;
        let copied = self.copied_recently(now);

        ui.horizontal(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
            paint_mermaid_mark(ui, icons, icon_rect.shrink(1.0), theme.text);
            ui.label(
                RichText::new(STUDIO_TITLE)
                    .strong()
                    .size(15.0)
                    .color(theme.heading),
            );
            ui.label(
                RichText::new(format!("Mermaid V13 · {} 种图表", diagram_count()))
                    .size(10.0)
                    .color(theme.dim),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(egui::Button::new(RichText::new("✕").size(15.0)).frame(false))
                    .on_hover_text("关闭")
                    .clicked()
                {
                    close = true;
                }
                if self.editing {
                    if ui
                        .button("保存修改")
                        .on_hover_text("用当前代码更新文档里的 Mermaid 块")
                        .clicked()
                    {
                        save_clicked = true;
                    }
                } else if ui
                    .button("插入文档")
                    .on_hover_text("把当前 Mermaid 代码插入到编辑器")
                    .clicked()
                {
                    insert_clicked = true;
                }
                let copy_label = if copied {
                    "已复制 ✓"
                } else {
                    "复制代码"
                };
                if ui
                    .button(copy_label)
                    .on_hover_text("复制带 V13 frontmatter 的完整 Mermaid 代码")
                    .clicked()
                {
                    copy_clicked = true;
                }
            });
        });
        ui.add_space(4.0);
        ui.separator();

        // 居中选项卡行（与架构图窗口同一观感）。
        let mut new_tab: Option<usize> = None;
        ui.horizontal(|ui| {
            let tabs_width = STUDIO_TABS.len() as f32 * 86.0;
            ui.add_space((ui.available_width() - tabs_width).max(0.0) * 0.5);
            for (i, label) in STUDIO_TABS.iter().enumerate() {
                if ui.selectable_label(self.tab == i, *label).clicked() {
                    new_tab = Some(i);
                }
            }
        });
        if let Some(t) = new_tab {
            self.tab = t;
        }
        ui.separator();
        ui.add_space(4.0);

        if copy_clicked {
            ui.ctx().copy_text(code.clone());
            self.copied_at = Some(now);
        }
        if insert_clicked && !self.editing {
            insert_requested = true;
        }

        let total_w = ui.available_width().max(480.0);
        let body_h = ui.available_height().max(240.0);
        let right_w = (total_w * 0.36).clamp(270.0, 380.0);
        let left_w = (total_w - right_w - 14.0).max(220.0);

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, body_h),
                Layout::top_down(Align::Min),
                |ui| {
                    if self.tab == 0 {
                        if let Some(id) = self.tab_catalog(ui, theme) {
                            self.selected_id = id.to_string();
                            if !self.editing {
                                insert_requested = true;
                            }
                        }
                    } else {
                        ScrollArea::vertical()
                            .id_salt("mermaid_studio_tab_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if let Some(id) = self.tab_config(ui, theme) {
                                    self.selected_id = id.to_string();
                                    if !self.editing {
                                        insert_requested = true;
                                    }
                                }
                            });
                    }
                },
            );
            ui.separator();
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, body_h),
                Layout::top_down(Align::Min),
                |ui| {
                    if self.editing {
                        self.sync_edit_draft();
                    }
                    let shown = if self.editing {
                        self.draft.clone()
                    } else {
                        code.clone()
                    };
                    self.code_panel(ui, theme, &shown, now, body_h);
                },
            );
        });

        let insert = if insert_requested && !self.editing {
            Some(self.build_code())
        } else {
            None
        };
        let save = if save_clicked && self.editing {
            Some(self.draft.clone())
        } else {
            None
        };
        StudioResponse {
            close,
            insert,
            save,
        }
    }

    fn code_panel(&mut self, ui: &mut Ui, theme: &Theme, code: &str, now: f64, body_h: f32) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if self.editing {
                    "编辑代码"
                } else {
                    "生成代码"
                })
                .strong()
                .size(12.5)
                .color(theme.heading),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.copied_recently(now) {
                    ui.label(
                        RichText::new("已复制到剪贴板")
                            .size(10.0)
                            .color(theme.accent),
                    );
                } else {
                    ui.label(
                        RichText::new(if self.editing {
                            "修改后点「保存修改」"
                        } else {
                            "V13 frontmatter"
                        })
                        .size(9.5)
                        .color(theme.dim),
                    );
                }
            });
        });
        ui.add_space(5.0);

        let frame_h = (body_h - 34.0).max(180.0);
        Frame::new()
            .fill(theme.code_bg)
            .stroke(Stroke::new(1.0, theme.border.gamma_multiply(0.6)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height((frame_h - 20.0).max(140.0));
                ScrollArea::both()
                    .id_salt("mermaid_studio_code_scroll")
                    .max_height((frame_h - 22.0).max(140.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.editing {
                            ui.add(
                                TextEdit::multiline(&mut self.draft)
                                    .id_salt("mermaid_studio_edit_code")
                                    .font(FontId::monospace(11.5))
                                    .text_color(theme.text)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(18)
                                    .frame(Frame::NONE)
                                    .margin(Margin::same(0)),
                            );
                        } else {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(code).monospace().size(11.5).color(theme.text),
                                )
                                .extend(),
                            );
                        }
                    });
            });
    }

    fn tab_catalog(&mut self, ui: &mut Ui, theme: &Theme) -> Option<&'static str> {
        let mut chosen: Option<&'static str> = None;
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text("搜索图表类型或关键字，如 flowchart、甘特图…")
                    .desired_width(250.0),
            );
            if !self.query.is_empty() && ui.small_button("清除").clicked() {
                self.query.clear();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("单击选中 · 双击直接插入")
                        .size(9.5)
                        .color(theme.dim),
                );
            });
        });
        ui.add_space(6.0);

        let mut new_group: Option<Option<usize>> = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.group.is_none(), "全部图表")
                .clicked()
            {
                new_group = Some(None);
            }
            for (gi, group) in MERMAID_GROUPS.iter().enumerate() {
                if ui
                    .selectable_label(self.group == Some(gi), group.name_zh)
                    .clicked()
                {
                    new_group = Some(Some(gi));
                }
            }
        });
        if let Some(g) = new_group {
            self.group = g;
        }
        ui.add_space(6.0);

        let selected = self.current_diagram();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("已选：{}", selected.name_zh))
                    .size(11.0)
                    .strong()
                    .color(theme.heading),
            );
            ui.label(
                RichText::new(format!("{} · {}", selected.name_en, selected.keyword))
                    .size(10.0)
                    .color(theme.dim),
            );
        });
        ui.add_space(6.0);

        let query = self.query.trim().to_lowercase();
        let group_filter = self.group;
        let selected_id = self.selected_id.clone();
        let mut new_selected: Option<&'static str> = None;

        ScrollArea::vertical()
            .id_salt("mermaid_catalog_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // 给纵向滚动条留几像素，避免最右一列卡片被滚动条压住。
                let avail = (ui.available_width() - 8.0).max(200.0);
                let gap = 10.0_f32;
                let target_w = 250.0_f32;
                let cols = (((avail + gap) / (target_w + gap)).floor() as usize).clamp(1, 4);
                let card_w =
                    ((avail - gap * cols.saturating_sub(1) as f32) / cols as f32).max(170.0);
                let mut matched = 0usize;

                for (gi, group) in MERMAID_GROUPS.iter().enumerate() {
                    if let Some(gf) = group_filter {
                        if gf != gi {
                            continue;
                        }
                    }
                    let list: Vec<&'static MermaidDiagram> = group
                        .diagrams
                        .iter()
                        .filter(|d| query.is_empty() || matches_query(d, &query))
                        .collect();
                    if list.is_empty() {
                        continue;
                    }
                    matched += list.len();

                    let color = group_color(theme, gi);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                        ui.painter().rect_filled(
                            r,
                            CornerRadius::same(6),
                            color.gamma_multiply(0.16),
                        );
                        paint_group_glyph(ui.painter(), r.shrink(4.0), gi, color);
                        ui.label(
                            RichText::new(group.name_zh)
                                .strong()
                                .size(12.5)
                                .color(theme.heading),
                        );
                        ui.label(RichText::new(group.name_en).size(10.0).color(theme.dim));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{} 种", list.len()))
                                    .size(10.0)
                                    .color(theme.dim),
                            );
                        });
                    });
                    ui.add_space(6.0);

                    for row in list.chunks(cols) {
                        ui.horizontal_top(|ui| {
                            for d in row {
                                let click =
                                    diagram_card(ui, theme, gi, d, card_w, selected_id == d.id);
                                if let Some(id) = click.select {
                                    new_selected = Some(id);
                                }
                                if let Some(tpl) = click.insert {
                                    new_selected = Some(d.id);
                                    chosen = Some(tpl);
                                }
                            }
                        });
                        ui.add_space(gap);
                    }
                    ui.add_space(2.0);
                }

                if matched == 0 {
                    empty_state(ui, theme, 190.0);
                }
            });

        if let Some(id) = new_selected {
            self.selected_id = id.to_string();
        }
        chosen
    }

    fn tab_config(&mut self, ui: &mut Ui, theme: &Theme) -> Option<&'static str> {
        match self.tab {
            1 => self.tab_layout(ui, theme),
            2 => self.tab_plugins(ui, theme),
            3 => self.tab_grid(ui, theme),
            4 => self.tab_text_math(ui, theme),
            5 => self.tab_common(ui, theme),
            6 => self.tab_theme(ui, theme),
            7 => self.tab_font(ui, theme),
            _ => None,
        }
    }

    fn tab_layout(&mut self, ui: &mut Ui, theme: &Theme) -> Option<&'static str> {
        tab_header(
            ui,
            theme,
            "布局",
            "控制图表的排布方向、连线曲线、交叉线跳线与分组标题位置；所有选项写入 YAML frontmatter。",
        );

        field(
            ui,
            theme,
            "图表方向",
            "仅对 flowchart / graph 生效，自动改写首行或已有的 direction 行",
            |ui| {
                option_combo(
                    ui,
                    "mermaid_opt_direction",
                    &mut self.layout.direction,
                    "默认（模板原方向）",
                    &["LR", "RL", "TB", "TD", "BT"],
                    190.0,
                );
            },
        );
        field(
            ui,
            theme,
            "连线曲线 curve",
            "flowchart 等图类型的连线插值方式，默认 basis",
            |ui| {
                option_combo(
                    ui,
                    "mermaid_opt_curve",
                    &mut self.layout.curve,
                    "默认（basis）",
                    &[
                        "basis",
                        "bumpX",
                        "bumpY",
                        "cardinal",
                        "catmullRom",
                        "linear",
                        "monotoneX",
                        "monotoneY",
                        "natural",
                        "step",
                        "stepAfter",
                        "stepBefore",
                    ],
                    190.0,
                );
            },
        );
        field(
            ui,
            theme,
            "交叉连线 lineHops",
            "连线交叉时是直接穿过、拱起还是断开",
            |ui| {
                string_combo(
                    ui,
                    "mermaid_opt_linehops",
                    &mut self.layout.line_hops,
                    &["", "true", "false", "arc"],
                    190.0,
                    "默认",
                );
            },
        );
        field(
            ui,
            theme,
            "分组标题位置",
            "子图 / 分组的标题放在上边或下边的左、中、右",
            |ui| {
                option_combo(
                    ui,
                    "mermaid_opt_group_title",
                    &mut self.layout.group_title_position,
                    "默认（顶部）",
                    &[
                        "top-left",
                        "top-center",
                        "top-right",
                        "bottom-left",
                        "bottom-center",
                        "bottom-right",
                    ],
                    190.0,
                );
            },
        );
        hint_box(
            ui,
            theme,
            "提示：Mermaid 只会对支持这些配置的图类型应用它们，例如 curve 对 flowchart 生效、groupTitlePosition 对带子图/分组的图生效。",
        );
        None
    }

    fn tab_plugins(&mut self, ui: &mut Ui, theme: &Theme) -> Option<&'static str> {
        tab_header(
            ui,
            theme,
            "插件布局",
            "选择 Mermaid V13 的布局引擎与手绘风格；ELK 选项仅在 layout: elk 时输出。",
        );

        field(
            ui,
            theme,
            "布局引擎 layout",
            "默认 layered；dagre / elk / tidy-tree / cose-bilkent 为可选布局",
            |ui| {
                string_combo(
                    ui,
                    "mermaid_opt_layout",
                    &mut self.plugin.layout,
                    &["layered", "dagre", "elk", "tidy-tree", "cose-bilkent"],
                    190.0,
                    "layered",
                );
            },
        );
        field(
            ui,
            theme,
            "手绘风格 look",
            "输出 look: handDrawn，让节点与连线呈现手绘草图观感",
            |ui| {
                ui.checkbox(&mut self.plugin.hand_drawn, "启用 look: handDrawn");
            },
        );

        let is_elk = self.plugin.layout == "elk";
        ui.add_space(6.0);
        ui.label(
            RichText::new("ELK 选项")
                .strong()
                .size(12.0)
                .color(if is_elk { theme.heading } else { theme.dim }),
        );
        ui.label(
            RichText::new(if is_elk {
                "当前已选择 elk 布局，以下配置会写入 config.elk"
            } else {
                "将「布局引擎」切换为 elk 后可配置以下选项"
            })
            .size(10.0)
            .color(theme.dim),
        );
        ui.add_space(6.0);

        ui.add_enabled_ui(is_elk, |ui| {
            field(
                ui,
                theme,
                "合并边 mergeEdges",
                "是否合并同方向、同端点的边",
                |ui| {
                    ui.checkbox(&mut self.plugin.elk_merge_edges, "启用 mergeEdges");
                },
            );
            field(
                ui,
                theme,
                "节点策略",
                "elk.nodePlacementStrategy",
                |ui| {
                    string_combo(
                        ui,
                        "mermaid_opt_elk_strategy",
                        &mut self.plugin.elk_node_strategy,
                        &[
                            "BRANDES_KOEPF",
                            "NETWORK_SIMPLEX",
                            "LINEAR_SEGMENTS",
                            "SIMPLE",
                        ],
                        200.0,
                        "BRANDES_KOEPF",
                    );
                },
            );
            field(
                ui,
                theme,
                "节点对齐",
                "elk.nodePlacementAlignment",
                |ui| {
                    string_combo(
                        ui,
                        "mermaid_opt_elk_align",
                        &mut self.plugin.elk_node_alignment,
                        &["BALANCED", "LEFTUP", "RIGHTUP", "LEFT", "RIGHT"],
                        200.0,
                        "BALANCED",
                    );
                },
            );
        });
        None
    }

    fn tab_grid(&mut self, ui: &mut Ui, theme: &Theme) -> Option<&'static str> {
        tab_header(
            ui,
            theme,
            "网格布局",
            "调整 flowchart 的节点间距、层级间距、内边距与换行宽度；改动的项才写入 config.flowchart。",
        );

        field(
            ui,
            theme,
            "节点间距 nodeSpacing",
            "同一层内相邻节点之间的水平间距（默认 50）",
            |ui| {
                drag_u32(ui, &mut self.grid.node_spacing, 0, 400);
                ui.label(RichText::new("px").size(10.0).color(theme.dim));
            },
        );
        field(
            ui,
            theme,
            "层级间距 rankSpacing",
            "相邻层级之间的垂直间距（默认 50）",
            |ui| {
                drag_u32(ui, &mut self.grid.rank_spacing, 0, 400);
                ui.label(RichText::new("px").size(10.0).color(theme.dim));
            },
        );
        field(
            ui,
            theme,
            "节点内边距 padding",
            "节点文字与边框的内边距（默认 15）",
            |ui| {
                drag_u32(ui, &mut self.grid.padding, 0, 120);
                ui.label(RichText::new("px").size(10.0).color(theme.dim));
            },
        );
        field(
            ui,
            theme,
            "画布留白 diagramPadding",
            "整张流程图外圈的留白（默认 8）",
            |ui| {
                drag_u32(ui, &mut self.grid.diagram_padding, 0, 120);
                ui.label(RichText::new("px").size(10.0).color(theme.dim));
            },
        );
        field(
            ui,
            theme,
            "换行宽度 wrappingWidth",
            "文本在节点内自动换行的宽度（默认 200）",
            |ui| {
                drag_u32(ui, &mut self.grid.wrapping_width, 40, 800);
                ui.label(RichText::new("px").size(10.0).color(theme.dim));
            },
        );

        if ui.button("恢复默认间距").clicked() {
            self.grid = GridOptions::default();
        }
        hint_box(
            ui,
            theme,
            "这些字段对应 Mermaid V13 的 config.flowchart：nodeSpacing / rankSpacing / padding / diagramPadding / wrappingWidth。",
        );
        None
    }

    fn tab_text_math(&mut self, ui: &mut Ui, theme: &Theme) -> Option<&'static str> {
        tab_header(
            ui,
            theme,
            "Text数学公式",
            "文本标签的 Markdown / 换行行为，以及 Mermaid 的 TeX 数学公式写法；按 Mermaid V13 合法配置输出。",
        );

        field(
            ui,
            theme,
            "Markdown 自动换行",
            "markdownAutoWrap，默认 true；关闭后输出 markdownAutoWrap: false",
            |ui| {
                ui.checkbox(&mut self.text.markdown_auto_wrap, "启用自动换行");
            },
        );
        field(
            ui,
            theme,
            "始终启用 Markdown",
            "markdownAlwaysOn，输出 markdownAlwaysOn: true",
            |ui| {
                ui.checkbox(
                    &mut self.text.markdown_always_on,
                    "始终按 Markdown 渲染标签",
                );
            },
        );
        field(
            ui,
            theme,
            "HTML 标签 htmlLabels",
            "flowchart.htmlLabels，默认 true；关闭后输出 flowchart.htmlLabels: false",
            |ui| {
                ui.checkbox(&mut self.text.html_labels, "允许节点使用 HTML 标签");
            },
        );

        ui.add_space(4.0);
        ui.label(
            RichText::new("TeX 数学公式")
                .strong()
                .size(12.0)
                .color(theme.heading),
        );
        ui.add_space(2.0);
        hint_box(
            ui,
            theme,
            "Mermaid V13 通过 @mermaid-js/plugin-math 支持 TeX 公式（@mermaid-js/mermaid-max 已预注册），不存在单独的 config 开关。在标签或节点文本里使用 $$…$$ 即可，例如：\n\nflowchart LR\n    A[\"$$E = mc^2$$\"] --> B[\"$$\\int_0^1 x^2 dx$$\"]\n\n节点文本含特殊字符时用双引号包住公式，避免括号/下标被 Mermaid 当作节点语法解析。",
        );
        None
    }

    fn tab_common(&mut self, ui: &mut Ui, theme: &Theme) -> Option<&'static str> {
        tab_header(
            ui,
            theme,
            "配置",
            "图表标题、确定性渲染以及上面选项卡未覆盖的 Mermaid V13 配置项。",
        );

        field(
            ui,
            theme,
            "图表标题 title",
            "写入 frontmatter 顶层的 title 字段",
            |ui| {
                ui.add(
                    TextEdit::singleline(&mut self.config.title)
                        .hint_text("例如：订单处理流程")
                        .desired_width(240.0),
                );
            },
        );
        field(
            ui,
            theme,
            "确定性渲染 deterministic",
            "输出 deterministic: true，固定节点与连线的渲染顺序",
            |ui| {
                ui.checkbox(&mut self.config.deterministic, "启用 deterministic");
            },
        );
        field(
            ui,
            theme,
            "确定性 ID deterministicIds",
            "输出 deterministicIds: true，自动生成稳定的节点 ID",
            |ui| {
                ui.checkbox(&mut self.config.deterministic_ids, "启用 deterministicIds");
            },
        );

        ui.add_space(2.0);
        ui.label(
            RichText::new("附加 YAML（config 下）")
                .strong()
                .size(12.0)
                .color(theme.heading),
        );
        ui.label(
            RichText::new("每行一个键值，例如 securityLevel: loose；会原样缩进两格写入 config:")
                .size(10.0)
                .color(theme.dim),
        );
        ui.add_space(4.0);
        ui.add(
            TextEdit::multiline(&mut self.config.extra_yaml)
                .desired_width(f32::INFINITY)
                .desired_rows(5)
                .hint_text("securityLevel: loose\nmaxTextSize: 50000"),
        );
        ui.add_space(6.0);
        hint_box(
            ui,
            theme,
            "完整配置字段可参考 Mermaid 官方配置文档：https://mermaid.js.org/config/schema-docs/config 。",
        );
        None
    }

    fn tab_theme(&mut self, ui: &mut Ui, theme: &Theme) -> Option<&'static str> {
        tab_header(
            ui,
            theme,
            "主题",
            "选择 Mermaid 内置主题，或用 themeVariables 精确覆盖节点、连线与背景颜色。",
        );

        field(
            ui,
            theme,
            "内置主题 theme",
            "default / neutral / dark / forest / base",
            |ui| {
                string_combo(
                    ui,
                    "mermaid_opt_theme",
                    &mut self.theme.theme,
                    &["default", "neutral", "dark", "forest", "base"],
                    190.0,
                    "default",
                );
            },
        );
        field(
            ui,
            theme,
            "自定义主题变量",
            "启用后输出 themeVariables，覆盖内置主题的颜色",
            |ui| {
                ui.checkbox(&mut self.theme.custom, "启用 themeVariables");
            },
        );

        ui.add_enabled_ui(self.theme.custom, |ui| {
            color_field(ui, theme, "主色 primaryColor", &mut self.theme.primary);
            color_field(
                ui,
                theme,
                "主文字 primaryTextColor",
                &mut self.theme.primary_text,
            );
            color_field(
                ui,
                theme,
                "主边框 primaryBorderColor",
                &mut self.theme.primary_border,
            );
            color_field(ui, theme, "连线 lineColor", &mut self.theme.line_color);
            color_field(ui, theme, "次色 secondaryColor", &mut self.theme.secondary);
            color_field(ui, theme, "第三色 tertiaryColor", &mut self.theme.tertiary);
            color_field(ui, theme, "背景 background", &mut self.theme.background);
        });
        if ui.button("恢复 Mermaid 默认配色").clicked() {
            let custom = self.theme.custom;
            let theme_name = self.theme.theme.clone();
            self.theme = ThemeOptions::default();
            self.theme.custom = custom;
            self.theme.theme = theme_name;
        }
        None
    }

    fn tab_font(&mut self, ui: &mut Ui, theme: &Theme) -> Option<&'static str> {
        tab_header(
            ui,
            theme,
            "字体",
            "设置整张 Mermaid 图的字体族与字号；留空跟随 Mermaid 默认值。",
        );

        let mut pick: Option<Option<&'static str>> = None;
        field(
            ui,
            theme,
            "字体族 fontFamily",
            "可输入任意 CSS font-family，例如 \"PingFang SC\", sans-serif",
            |ui| {
                let preset = if self.font.family.is_empty() {
                    "自定义 / 默认"
                } else {
                    self.font.family.as_str()
                };
                ComboBox::from_id_salt("mermaid_opt_font_preset")
                    .selected_text(preset)
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(self.font.family.is_empty(), "默认（不输出）")
                            .clicked()
                        {
                            pick = Some(None);
                        }
                        for preset in [
                            "Arial",
                            "Helvetica",
                            "PingFang SC",
                            "Microsoft YaHei",
                            "Noto Sans SC",
                            "Source Han Sans SC",
                            "\"PingFang SC\", \"Microsoft YaHei\", sans-serif",
                            "monospace",
                        ] {
                            if ui
                                .selectable_label(self.font.family == preset, preset)
                                .clicked()
                            {
                                pick = Some(Some(preset));
                            }
                        }
                    });
            },
        );
        if let Some(p) = pick {
            self.font.family = p.unwrap_or("").to_string();
        }
        field(
            ui,
            theme,
            "自定义 fontFamily",
            "直接编辑 fontFamily 值；留空表示不输出该字段",
            |ui| {
                ui.add(
                    TextEdit::singleline(&mut self.font.family)
                        .hint_text("留空使用 Mermaid 默认字体")
                        .desired_width(260.0),
                );
            },
        );
        field(
            ui,
            theme,
            "字号 fontSize",
            "节点与标签文字大小（默认 16），非默认值才输出",
            |ui| {
                drag_u32(ui, &mut self.font.size, 8, 48);
                ui.label(RichText::new("px").size(10.0).color(theme.dim));
            },
        );
        if ui.button("恢复默认字体").clicked() {
            self.font = FontOptions::default();
        }
        None
    }
}

// ---------------------------------------------------------------------------
// 绘制辅助
// ---------------------------------------------------------------------------

fn tab_header(ui: &mut Ui, theme: &Theme, title: &str, desc: &str) {
    ui.label(
        RichText::new(title)
            .strong()
            .size(14.0)
            .color(theme.heading),
    );
    ui.add_space(2.0);
    ui.label(RichText::new(desc).size(10.5).color(theme.dim));
    ui.add_space(10.0);
}

/// 一行配置：左侧名称 + 说明，右侧控件。
fn field(ui: &mut Ui, theme: &Theme, label: &str, desc: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(190.0);
            ui.label(RichText::new(label).size(12.5).color(theme.text));
            if !desc.is_empty() {
                ui.add_space(1.0);
                ui.label(RichText::new(desc).size(10.0).color(theme.dim));
            }
        });
        ui.vertical(|ui| {
            ui.horizontal(|ui| add(ui));
        });
    });
    ui.add_space(9.0);
}

fn color_field(ui: &mut Ui, theme: &Theme, label: &str, rgb: &mut [u8; 3]) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(190.0);
            ui.label(RichText::new(label).size(12.0).color(theme.text));
        });
        markd_ui_color_picker::color_button(ui, ("mermaid_studio_color", label), theme, rgb);
        ui.label(
            RichText::new(hex_color(*rgb))
                .monospace()
                .size(11.0)
                .color(theme.dim),
        );
    });
    ui.add_space(6.0);
}

fn hint_box(ui: &mut Ui, theme: &Theme, text: &str) {
    Frame::new()
        .fill(theme.panel)
        .stroke(Stroke::new(1.0, theme.border.gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(text).size(10.5).color(theme.dim));
        });
}

fn drag_u32(ui: &mut Ui, value: &mut u32, min: u32, max: u32) -> bool {
    ui.add(egui::DragValue::new(value).range(min..=max).speed(1.0))
        .changed()
}

fn option_combo(
    ui: &mut Ui,
    id: &str,
    value: &mut Option<String>,
    default_label: &str,
    options: &[&str],
    width: f32,
) {
    let current = value.clone().unwrap_or_else(|| default_label.to_string());
    ComboBox::from_id_salt(id)
        .selected_text(current)
        .width(width)
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, default_label);
            for opt in options {
                ui.selectable_value(value, Some((*opt).to_string()), *opt);
            }
        });
}

fn string_combo(
    ui: &mut Ui,
    id: &str,
    value: &mut String,
    options: &[&str],
    width: f32,
    default_label: &str,
) {
    let shown = if value.is_empty() {
        default_label.to_string()
    } else {
        value.clone()
    };
    ComboBox::from_id_salt(id)
        .selected_text(shown)
        .width(width)
        .show_ui(ui, |ui| {
            for opt in options {
                let label = if opt.is_empty() { default_label } else { opt };
                ui.selectable_value(value, (*opt).to_string(), label);
            }
        });
}

// ---------------------------------------------------------------------------
// 图表分类卡片与空状态（沿用旧图表库弹窗的视觉）
// ---------------------------------------------------------------------------

fn matches_query(d: &MermaidDiagram, q: &str) -> bool {
    let hay = format!(
        "{} {} {} {} {}",
        d.name_zh, d.name_en, d.id, d.keyword, d.description
    )
    .to_lowercase();
    q.split_whitespace().all(|word| hay.contains(word))
}

fn empty_state(ui: &mut Ui, theme: &Theme, list_h: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), list_h), Sense::hover());
    let c = rect.center();
    paint_search_icon(
        ui.painter(),
        Rect::from_center_size(egui::pos2(c.x, c.y - 38.0), Vec2::new(24.0, 24.0)),
        theme.dim,
    );
    ui.painter().text(
        egui::pos2(c.x, c.y - 10.0),
        Align2::CENTER_CENTER,
        "没有找到匹配的图表",
        FontId::proportional(13.5),
        theme.heading,
    );
    ui.painter().text(
        egui::pos2(c.x, c.y + 12.0),
        Align2::CENTER_CENTER,
        "试试搜索 flowchart、架构图、JSON 或 甘特图",
        FontId::proportional(10.5),
        theme.dim,
    );
}

fn diagram_card(
    ui: &mut Ui,
    theme: &Theme,
    group: usize,
    d: &'static MermaidDiagram,
    w: f32,
    selected: bool,
) -> CardClick {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, CARD_H), Sense::click());
    let hovered = resp.hovered();
    let dark = theme.kind.is_dark();
    let c = group_color(theme, group);
    let p = ui.painter().clone();
    if hovered || selected {
        let fill = if hovered {
            c.gamma_multiply(if dark { 0.16 } else { 0.08 })
        } else {
            c.gamma_multiply(if dark { 0.12 } else { 0.06 })
        };
        p.rect_filled(rect, CornerRadius::same(10), fill);
        p.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(if selected { 1.5 } else { 1.2 }, c.gamma_multiply(0.9)),
            egui::StrokeKind::Inside,
        );
    } else {
        p.rect_filled(rect, CornerRadius::same(10), theme.panel);
        p.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0, theme.border.gamma_multiply(0.65)),
            egui::StrokeKind::Inside,
        );
    }

    // 左侧图标块：按分类画不同的线稿图形。
    let tile = Rect::from_min_size(
        egui::pos2(rect.left() + 12.0, rect.top() + 14.0),
        Vec2::splat(34.0),
    );
    p.rect_filled(tile, CornerRadius::same(9), c.gamma_multiply(0.16));
    paint_group_glyph(&p, tile.shrink(8.0), group, c);

    // 关键字胶囊（右上角）。
    let kw_font = FontId::monospace(8.8);
    let kw_galley =
        ui.fonts_mut(|f| f.layout_no_wrap(d.keyword.to_string(), kw_font.clone(), theme.dim));
    let kw_w = kw_galley.size().x + 12.0;
    let kw_rect = Rect::from_min_size(
        egui::pos2(rect.right() - 10.0 - kw_w, rect.top() + 10.0),
        Vec2::new(kw_w, 16.0),
    );
    p.rect_filled(
        kw_rect,
        CornerRadius::same(4),
        theme.border.gamma_multiply(if dark { 0.35 } else { 0.35 }),
    );
    p.galley(
        egui::pos2(
            kw_rect.center().x - kw_galley.size().x / 2.0,
            kw_rect.center().y - kw_galley.size().y / 2.0,
        ),
        kw_galley,
        theme.dim,
    );

    // 中文名 + 英文名。
    let text_x = rect.left() + 54.0;
    p.text(
        egui::pos2(text_x, rect.top() + 17.0),
        Align2::LEFT_CENTER,
        d.name_zh,
        FontId::proportional(13.0),
        theme.heading,
    );
    p.text(
        egui::pos2(text_x, rect.top() + 34.0),
        Align2::LEFT_CENTER,
        d.name_en,
        FontId::proportional(10.0),
        theme.dim,
    );

    // 用途说明：自动换行，最多占两行。
    let desc_w = (w - 66.0).max(90.0);
    let galley = ui.fonts_mut(|f| {
        f.layout(
            d.description.to_string(),
            FontId::proportional(10.5),
            theme.text.gamma_multiply(0.82),
            desc_w,
        )
    });
    p.galley(egui::pos2(text_x, rect.top() + 46.0), galley, theme.text);

    let resp = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("{}\n{}", d.name_zh, d.description));
    let mut click = CardClick::default();
    if resp.double_clicked() {
        click.select = Some(d.id);
        click.insert = Some(d.id);
    } else if resp.clicked() {
        click.select = Some(d.id);
    }
    click
}

// ---------------------------------------------------------------------------
// 代码生成辅助
// ---------------------------------------------------------------------------

/// 从 `"```mermaid\n…\n```"` 中取出正文。
fn strip_mermaid_fence(template: &str) -> String {
    let mut lines: Vec<&str> = template.lines().collect();
    if lines
        .first()
        .is_some_and(|l| l.trim().starts_with("```mermaid"))
    {
        lines.remove(0);
    }
    if lines.last().is_some_and(|l| l.trim() == "```") {
        lines.pop();
    }
    lines.join("\n")
}

/// 拆出正文开头的 YAML frontmatter（不含 `---` 边界）：返回 `(yaml, body)`。
fn split_frontmatter_text(code: &str) -> (Option<&str>, &str) {
    let mut it = code.split_inclusive('\n');
    let Some(first) = it.next() else {
        return (None, code);
    };
    if first.trim() != "---" {
        return (None, code);
    }
    let yaml_start = first.len();
    let mut consumed = first.len();
    for line in it {
        let line_start = consumed;
        consumed += line.len();
        let t = line.trim();
        if t == "---" || t == "..." {
            let yaml = code[yaml_start..line_start].trim_matches(['\r', '\n']);
            let body = code[consumed..].trim_start_matches(['\r', '\n']);
            return (Some(yaml), body);
        }
    }
    (None, code)
}

fn split_kv(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split_once(':')?;
    Some((k.trim(), v.trim()))
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
    {
        let inner = &v[1..v.len() - 1];
        if v.starts_with('"') {
            inner.replace("\\\"", "\"").replace("\\\\", "\\")
        } else {
            inner.to_string()
        }
    } else {
        v.to_string()
    }
}

fn parse_hex(v: &str) -> Option<[u8; 3]> {
    let s = unquote(v);
    let s = s.trim().trim_start_matches('#');
    if s.len() < 6 {
        return None;
    }
    Some([
        u8::from_str_radix(&s[0..2], 16).ok()?,
        u8::from_str_radix(&s[2..4], 16).ok()?,
        u8::from_str_radix(&s[4..6], 16).ok()?,
    ])
}

/// 从正文首行方向或 `direction XX` 行识别 flowchart 方向。
fn detect_direction(body: &str) -> Option<String> {
    for raw in body.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with("%%") {
            continue;
        }
        if let Some(rest) = l.strip_prefix("direction ") {
            let d = rest.trim().to_ascii_uppercase();
            if matches!(d.as_str(), "TB" | "TD" | "BT" | "RL" | "LR") {
                return Some(d);
            }
        }
        let mut parts = l.split_whitespace();
        if matches!(parts.next(), Some("flowchart") | Some("graph")) {
            for tok in parts {
                let d = tok.trim_end_matches(';').to_ascii_uppercase();
                if matches!(d.as_str(), "TB" | "TD" | "BT" | "RL" | "LR") {
                    return Some(d);
                }
            }
        }
        break;
    }
    None
}

/// 按首行关键字匹配 Mermaid 目录项（用于编辑已有块时高亮对应模板）。
fn detect_diagram(body: &str) -> Option<&'static MermaidDiagram> {
    let first = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("%%"))?
        .split_whitespace()
        .next()?
        .to_ascii_lowercase();
    let all: Vec<&'static MermaidDiagram> = all_diagrams().collect();
    if let Some(d) = all.iter().find(|d| d.keyword.eq_ignore_ascii_case(&first)) {
        return Some(d);
    }
    if first == "graph" {
        return all.iter().find(|d| d.id == "flowchart").copied();
    }
    if first.starts_with("statediagram") {
        return all.iter().find(|d| d.id == "state").copied();
    }
    if first.starts_with("treemap") {
        return all.iter().find(|d| d.id == "treemap").copied();
    }
    // 关键字带后缀（railroad-ebnf 等）：取最长前缀匹配。
    all.iter()
        .filter(|d| first.starts_with(&d.keyword.to_ascii_lowercase()))
        .max_by_key(|d| d.keyword.len())
        .copied()
}

/// 改写 flowchart/graph 正文的方向（有 `direction` 行改它，否则改首行）。
fn rewrite_direction(body: &str, dir: &str) -> String {
    let mut lines: Vec<String> = body.lines().map(|l| l.to_string()).collect();
    let mut replaced_direction_line = false;
    for line in &mut lines {
        let trimmed = line.trim_start();
        if trimmed.starts_with("direction ") {
            let indent = &line[..line.len() - trimmed.len()];
            *line = format!("{indent}direction {dir}");
            replaced_direction_line = true;
        }
    }
    if !replaced_direction_line && let Some(first) = lines.first_mut() {
        let trimmed = first.trim_start();
        let indent_len = first.len() - trimmed.len();
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if matches!(parts.first().copied(), Some("flowchart") | Some("graph")) {
            let mut rebuilt = format!("{} {dir}", parts[0]);
            for part in &parts[1..] {
                let up = part.to_ascii_uppercase();
                let is_dir_token =
                    matches!(up.trim_end_matches(';'), "TB" | "TD" | "BT" | "RL" | "LR");
                if is_dir_token {
                    continue;
                }
                rebuilt.push(' ');
                rebuilt.push_str(part);
            }
            *first = format!("{}{}", &first[..indent_len], rebuilt);
        }
    }
    lines.join("\n")
}

fn yaml_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn hex_color(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

impl MermaidStudio {
    fn body_with_direction(&self, body: String) -> String {
        let Some(dir) = self.layout.direction.as_deref() else {
            return body;
        };
        rewrite_direction(&body, dir)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_code_is_a_plain_v13_fence_without_frontmatter() {
        let studio = MermaidStudio::default();
        let code = studio.build_code();
        assert!(studio.frontmatter().is_empty());
        assert!(code.starts_with("```mermaid\nflowchart LR\n"), "{code}");
        assert!(code.ends_with("\n```"), "{code}");
    }

    #[test]
    fn config_options_generate_v13_frontmatter() {
        let mut s = MermaidStudio::default();
        s.layout.direction = Some("TB".into());
        s.layout.curve = Some("basis".into());
        s.layout.line_hops = "arc".into();
        s.layout.group_title_position = Some("bottom-center".into());
        s.plugin.layout = "elk".into();
        s.plugin.hand_drawn = true;
        s.plugin.elk_merge_edges = true;
        s.grid.node_spacing = 80;
        s.grid.wrapping_width = 260;
        s.text.markdown_always_on = true;
        s.text.html_labels = false;
        s.config.title = "订单流程".into();
        s.config.deterministic = true;
        s.config.extra_yaml = "securityLevel: loose".into();
        s.theme.theme = "forest".into();
        s.theme.custom = true;
        s.font.family = "PingFang SC".into();
        s.font.size = 18;

        let fm = s.frontmatter();
        assert!(
            fm.starts_with("---\ntitle: \"订单流程\"\nconfig:\n"),
            "{fm}"
        );
        for want in [
            "  layout: \"elk\"\n",
            "  look: handDrawn\n",
            "  curve: \"basis\"\n",
            "  lineHops: \"arc\"\n",
            "  groupTitlePosition: \"bottom-center\"\n",
            "  theme: \"forest\"\n",
            "  themeVariables:\n    primaryColor: \"#ECECFF\"\n",
            "  fontFamily: \"PingFang SC\"\n",
            "  fontSize: 18\n",
            "  markdownAlwaysOn: true\n",
            "  deterministic: true\n",
            "  flowchart:\n    nodeSpacing: 80\n",
            "    wrappingWidth: 260\n",
            "    htmlLabels: false\n",
            "  elk:\n    mergeEdges: true\n",
            "  securityLevel: loose\n",
        ] {
            assert!(fm.contains(want), "缺少 `{want}`：\n{fm}");
        }
        let code = s.build_code();
        assert!(code.starts_with("```mermaid\n---\n"), "{code}");
        assert!(code.contains("---\nflowchart TB\n"), "{code}");
    }

    #[test]
    fn direction_rewrites_existing_direction_line() {
        let mut s = MermaidStudio::default();
        s.selected_id = "usecase".into();
        s.layout.direction = Some("TB".into());
        let code = s.build_code();
        assert!(code.contains("direction TB"), "{code}");
        assert!(!code.contains("direction LR"), "{code}");
    }

    #[test]
    fn for_edit_parses_config_and_preserves_custom_body() {
        let src = "---\ntitle: \"订单\"\nconfig:\n  layout: \"elk\"\n  look: handDrawn\n  curve: \"basis\"\n  theme: \"forest\"\n  themeVariables:\n    primaryColor: \"#112233\"\n  fontFamily: \"PingFang SC\"\n  fontSize: 18\n  flowchart:\n    nodeSpacing: 80\n    htmlLabels: false\n---\nflowchart TB\n    A[自定义节点] --> B[结束]";
        let mut s = MermaidStudio::for_edit(src);
        assert!(s.editing);
        assert_eq!(s.selected_id, "flowchart");
        assert_eq!(s.plugin.layout, "elk");
        assert!(s.plugin.hand_drawn);
        assert_eq!(s.layout.curve.as_deref(), Some("basis"));
        assert_eq!(s.layout.direction.as_deref(), Some("TB"));
        assert_eq!(s.theme.theme, "forest");
        assert!(s.theme.custom);
        assert_eq!(s.theme.primary, [0x11, 0x22, 0x33]);
        assert_eq!(s.font.family, "PingFang SC");
        assert_eq!(s.font.size, 18);
        assert_eq!(s.grid.node_spacing, 80);
        assert!(!s.text.html_labels);
        assert_eq!(s.config.title, "订单");
        assert!(s.draft.contains("A[自定义节点]"));

        // 改变配置只替换 frontmatter，不覆盖用户自定义正文。
        s.plugin.hand_drawn = false;
        s.sync_edit_draft();
        assert!(!s.draft.contains("look: handDrawn"), "{}", s.draft);
        assert!(s.draft.contains("A[自定义节点]"), "{}", s.draft);
        assert!(s.draft.contains("theme: \"forest\""), "{}", s.draft);

        // 改方向只改 flowchart 行，仍保留节点。
        s.layout.direction = Some("LR".into());
        s.sync_edit_draft();
        assert!(s.draft.contains("flowchart LR"), "{}", s.draft);
        assert!(s.draft.contains("A[自定义节点]"), "{}", s.draft);
    }

    #[test]
    fn every_diagram_builds_one_closed_fence() {
        for d in all_diagrams() {
            let mut s = MermaidStudio::default();
            s.selected_id = d.id.into();
            let code = s.build_code();
            assert!(code.starts_with("```mermaid\n"), "{} 缺少起始围栏", d.id);
            assert!(code.ends_with("\n```"), "{} 缺少闭合围栏", d.id);
            assert_eq!(
                code.matches("```").count(),
                2,
                "{} 生成结果里出现了多余围栏：{code}",
                d.id
            );
        }
    }
}
