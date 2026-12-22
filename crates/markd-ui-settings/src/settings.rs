//! Author: aurelianus <aurelianus@126.com>

//! 设置窗口：左侧「搜索 + 分组导航」，右侧该页的设置项，WorkBuddy 风格左右分栏。
//! 窗口本身是独立的系统窗口（副视口），能拖出主窗口、用系统标题栏和边角缩放。

use crate::theme::{Theme, ThemeColor, ThemeKind};
use crate::workspace::{Config, ImageInsertMode, Language};
use egui::{Color32, RichText};

/// 右侧内容区的一页，同时也是左侧导航里的一项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    General,
    Appearance,
    Shortcuts,
    Personalize,
    Editor,
    Files,
    Images,
    Markdown,
    Export,
}

/// 导航分组。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    General,
    Features,
    Content,
}

const GROUPS: [Group; 3] = [Group::General, Group::Features, Group::Content];

impl Group {
    fn title(self) -> &'static str {
        match self {
            Group::General => "通用",
            Group::Features => "功能",
            Group::Content => "内容",
        }
    }
}

const PAGES: [Page; 9] = [
    Page::General,
    Page::Appearance,
    Page::Shortcuts,
    Page::Personalize,
    Page::Editor,
    Page::Files,
    Page::Images,
    Page::Markdown,
    Page::Export,
];

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::General => "常规",
            Page::Appearance => "外观",
            Page::Shortcuts => "快捷键",
            Page::Personalize => "个性化",
            Page::Editor => "编辑器",
            Page::Files => "文件",
            Page::Images => "图像",
            Page::Markdown => "Markdown",
            Page::Export => "导出",
        }
    }

    fn group(self) -> Group {
        match self {
            Page::General | Page::Appearance | Page::Shortcuts => Group::General,
            Page::Personalize | Page::Editor => Group::Features,
            Page::Files | Page::Images | Page::Markdown | Page::Export => Group::Content,
        }
    }

    /// 左侧导航的图标 key（单色 UI 图标，绘制时 tint 成主题色）。
    fn icon_key(self) -> &'static str {
        match self {
            Page::General => "ui:settings-general",
            Page::Appearance => "ui:settings-appearance",
            Page::Shortcuts => "ui:settings-shortcuts",
            Page::Personalize => "ui:settings-personalize",
            Page::Editor => "ui:settings-editor",
            Page::Files => "ui:settings-files",
            Page::Images => "ui:settings-images",
            Page::Markdown => "ui:settings-markdown",
            Page::Export => "ui:settings-export",
        }
    }
}

/// 搜索索引：每条是 (设置项标题, 额外关键词, 所在页)。
/// 标题必须能在对应页里原样渲染出来——`tests::search_index_matches_rendered_titles`
/// 逐条比对，改了界面上的文案却忘了改索引会直接红。
const SEARCH: &[(&str, &str, Page)] = &[
    ("语言", "中文 english 界面语言", Page::General),
    ("启动时恢复上次打开的文件", "恢复 上次 启动", Page::General),
    ("退出前确认", "关闭 确认 未保存", Page::General),
    (
        "主题",
        "浅色 深色 跟随系统 夜间 dark light",
        Page::Appearance,
    ),
    ("自定义颜色", "配色 颜色 背景 文字 强调色", Page::Appearance),
    ("界面缩放", "放大 缩小 比例 字号整体", Page::Personalize),
    ("文件栏宽度", "侧栏宽度 文件树 宽度", Page::Personalize),
    ("大纲宽度", "大纲 标题 宽度 侧栏", Page::Personalize),
    ("显示侧栏标签栏", "侧栏 标签", Page::Personalize),
    ("显示工作区栏", "工作区 顶栏", Page::Personalize),
    ("显示格式工具条", "工具条 按钮", Page::Personalize),
    ("字体大小（正文）", "字号 font 文字大小", Page::Editor),
    ("源码模式行距", "行高 行间距 leading", Page::Editor),
    ("Tab 宽度", "缩进 制表位", Page::Editor),
    ("输入括号/引号时自动补全", "自动配对 括号", Page::Editor),
    ("显示行号栏", "行号 源码", Page::Editor),
    ("自动保存", "保存 定时", Page::Editor),
    ("自动保存间隔", "秒 时间", Page::Editor),
    ("源码模式", "markdown 纯文本 切换", Page::Editor),
    ("专注模式", "打字 高亮当前段", Page::Editor),
    ("打字机模式", "光标居中", Page::Editor),
    ("默认工作区", "目录 文件夹 路径", Page::Files),
    ("图片模式", "图床 本地 上传 默认 主存储 共存", Page::Images),
    (
        "共存模式保留本地链接",
        "两者共存 上传后 替换 云端 URL 本地链接",
        Page::Images,
    ),
    ("插入图片时复制到资源目录", "图片 资源 拷贝", Page::Images),
    ("资源目录名", "imgs 目录", Page::Images),
    ("使用相对路径引用图片", "相对路径 图片", Page::Images),
    (
        "平台",
        "图床 github gitee oss 七牛 火山  bos obs cos",
        Page::Images,
    ),
    ("目录", "保存目录 前缀 图床", Page::Images),
    ("保存路径", "模板 年月日 时间戳", Page::Images),
    ("测试上传", "图床 连通 上传", Page::Images),
    ("数学公式 $…$ / $$…$$", "latex 公式 math", Page::Markdown),
    ("Mermaid / 流程图", "图表 流程图", Page::Markdown),
    ("目录 [TOC]", "生成目录", Page::Markdown),
    ("脚注", "footnote", Page::Markdown),
    ("代码块语法高亮", "高亮 代码", Page::Markdown),
    ("标题自动编号（预览）", "编号 标题", Page::Markdown),
    ("导出 HTML 时内嵌图片", "html 导出 内嵌", Page::Export),
    ("导出完成后打开文件", "导出 打开", Page::Export),
    (
        "Pandoc 输出格式",
        "pandoc docx pdf epub pptx html 转换 导出",
        Page::Export,
    ),
    (
        "Pandoc 可执行文件路径",
        "pandoc 外部 转换 导出 路径",
        Page::Export,
    ),
    (
        "Pandoc 额外参数",
        "pandoc 参数 pdf-engine 命令行",
        Page::Export,
    ),
    (
        "PDF 打印浏览器路径",
        "pdf 浏览器 chrome edge chromium 打印",
        Page::Export,
    ),
];

/// 主题下拉的三档视图。「跟随系统」不是一个配色档，所以不塞进 `ThemeKind`，
/// 而是单独一个配置布尔位：选了浅/深色就顺手清掉它（见 `Config::set_theme`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThemeChoice {
    Light,
    Dark,
    System,
}

impl ThemeChoice {
    const ALL: [ThemeChoice; 3] = [ThemeChoice::Light, ThemeChoice::Dark, ThemeChoice::System];

    fn name(self) -> &'static str {
        match self {
            ThemeChoice::Light => "浅色",
            ThemeChoice::Dark => "深色",
            ThemeChoice::System => "跟随系统",
        }
    }
}

fn theme_choice(cfg: &Config) -> ThemeChoice {
    if cfg.theme_follow_system {
        ThemeChoice::System
    } else {
        match cfg.theme {
            ThemeKind::Light => ThemeChoice::Light,
            ThemeKind::Dark => ThemeChoice::Dark,
        }
    }
}

/// 快捷键表：从原「快捷键一览」小窗搬进来，设置导航的快捷键页是唯一出处。
const SHORTCUTS: &[(&str, &str)] = &[
    ("Cmd/Ctrl + S", "保存：已有路径直接写回，未命名等同另存为"),
    ("Cmd/Ctrl + Shift + S", "另存为：弹窗选择保存路径"),
    ("Cmd/Ctrl + O", "浏览并打开 MD 文件"),
    (
        "Cmd/Ctrl + Shift + O / P",
        "快速打开（按文件名找当前工作区）/ 命令面板",
    ),
    ("Cmd/Ctrl + N", "新建文档"),
    ("Cmd/Ctrl + 0 / 1 … 6", "段落、一至六级标题"),
    ("Cmd/Ctrl + B / I / U", "加粗 / 斜体 / 下划线"),
    ("Cmd/Ctrl + K", "插入链接"),
    ("Cmd/Ctrl + Shift + H", "高亮 ==文本=="),
    ("Cmd/Ctrl + Shift + `", "行内代码"),
    ("Ctrl + Shift + `", "删除线（macOS 额外识别该组合）"),
    ("Cmd/Ctrl + \\", "清除格式"),
    ("Cmd + Option + C / B", "代码块 / LaTeX公式块"),
    ("Cmd + Option + T / Q", "表格 / 引用"),
    ("Cmd + Option + O / U / X", "有序 / 无序 / 任务列表"),
    ("Cmd + Option + −", "分隔线"),
    ("Cmd/Ctrl + F", "文档内查找"),
    ("Cmd + Option + F / Ctrl + H", "查找并替换 / 文档内替换"),
    ("Cmd + Ctrl + I", "插入本地图片（macOS）"),
    ("Cmd/Ctrl + E 或 /", "切换源码模式"),
    ("Cmd/Ctrl + Shift + F", "切换专注模式"),
    ("Cmd/Ctrl + Shift + L", "显示 / 隐藏侧边栏"),
    ("Cmd + Ctrl + 1", "显示大纲（macOS）"),
    ("F8 / F9", "专注 / 打字机模式"),
    ("Cmd/Ctrl + J", "显示 / 隐藏终端面板"),
    (
        "Cmd/Ctrl + Z / Shift + Z",
        "撤销 / 重做（Windows 上 Ctrl + Y 也可重做）",
    ),
    ("Cmd/Ctrl + Shift + E", "导出 HTML"),
    ("Cmd/Ctrl + ,", "打开设置窗口"),
    ("F1", "快捷键（本页）"),
    ("Enter / Shift + Tab", "拆分块 / 减少列表缩进"),
    ("Cmd/Ctrl + 单击链接", "打开链接（编辑态内不会误触发）"),
    ("Esc", "关闭查找面板 / 菜单 / 弹窗"),
];

/// 设置窗口调色板：对齐参考网页的浅色 / 深色双套配色，
/// 主色固定为靛蓝 → 紫渐变，和主程序主题只共享明暗档位。
#[derive(Clone, Copy)]
struct SettingsPalette {
    dark: bool,
    ink: Color32,
    ink_soft: Color32,
    muted: Color32,
    primary: Color32,
    primary2: Color32,
    line: Color32,
    line_strong: Color32,
    card: Color32,
    pill: Color32,
    hover_bg: Color32,
    foot_bg: Color32,
    menu_bg: Color32,
    shadow: Color32,
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn settings_palette(theme: &Theme) -> SettingsPalette {
    if theme.kind.is_dark() {
        SettingsPalette {
            dark: true,
            ink: Color32::from_rgb(235, 239, 248),
            ink_soft: Color32::from_rgb(182, 192, 216),
            muted: Color32::from_rgb(130, 142, 172),
            primary: Color32::from_rgb(139, 147, 255),
            primary2: Color32::from_rgb(167, 139, 250),
            line: rgba(255, 255, 255, 16),
            line_strong: rgba(255, 255, 255, 34),
            card: Color32::from_rgb(22, 27, 46),
            pill: rgba(255, 255, 255, 18),
            hover_bg: rgba(255, 255, 255, 30),
            foot_bg: rgba(255, 255, 255, 8),
            menu_bg: Color32::from_rgb(28, 35, 60),
            shadow: rgba(0, 0, 0, 90),
        }
    } else {
        SettingsPalette {
            dark: false,
            ink: Color32::from_rgb(27, 34, 51),
            ink_soft: Color32::from_rgb(78, 89, 112),
            muted: Color32::from_rgb(118, 130, 153),
            primary: Color32::from_rgb(99, 102, 241),
            primary2: Color32::from_rgb(139, 92, 246),
            line: rgba(20, 30, 60, 16),
            line_strong: rgba(20, 30, 60, 34),
            card: Color32::from_rgb(249, 250, 254),
            pill: Color32::from_rgb(238, 241, 250),
            hover_bg: Color32::WHITE,
            foot_bg: Color32::from_rgb(246, 247, 252),
            menu_bg: Color32::WHITE,
            shadow: rgba(30, 40, 100, 36),
        }
    }
}

fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

/// 圆角矩形水平渐变：底层铺一个 RectShape（保留清晰的圆角轮廓），
/// 上面再叠一片与外轮廓同形的三角扇 Mesh 做颜色过渡。
fn rounded_gradient_mesh(
    rect: egui::Rect,
    radius: f32,
    left: Color32,
    right: Color32,
) -> Option<egui::epaint::Mesh> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    if r <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return None;
    }
    let mut pts: Vec<egui::Pos2> = Vec::new();
    let steps = 5;
    // 顺时针从左上圆角结束处开始，沿上、右、下、左四条边绕一圈。
    let corners = [
        (egui::pos2(rect.right() - r, rect.top() + r), -90.0_f32),
        (egui::pos2(rect.right() - r, rect.bottom() - r), 0.0_f32),
        (egui::pos2(rect.left() + r, rect.bottom() - r), 90.0_f32),
        (egui::pos2(rect.left() + r, rect.top() + r), 180.0_f32),
    ];
    for (c, start) in corners {
        for k in 0..=steps {
            let ang = (start + 90.0 * k as f32 / steps as f32).to_radians();
            pts.push(egui::pos2(c.x + r * ang.cos(), c.y + r * ang.sin()));
        }
    }
    let color_at = |x: f32| {
        let t = if rect.width() > 0.0 {
            (x - rect.left()) / rect.width()
        } else {
            0.0
        };
        mix_color(left, right, t)
    };
    let mut mesh = egui::epaint::Mesh::default();
    let center = rect.center();
    mesh.colored_vertex(center, mix_color(left, right, 0.5));
    for p in &pts {
        mesh.colored_vertex(*p, color_at(p.x));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    Some(mesh)
}

fn paint_gradient_rounded(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: f32,
    left: Color32,
    right: Color32,
) {
    painter.rect_filled(rect, radius, left);
    if let Some(mesh) = rounded_gradient_mesh(rect, radius, left, right) {
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// 把调色板套进当前视口的 egui 样式：控件圆角、描边、弹窗与输入框底色
/// 都跟随参考网页的胶囊 / 卡片风格。
fn apply_settings_style(ui: &mut egui::Ui, theme: &Theme) {
    let pal = settings_palette(theme);
    let style = ui.style_mut();
    let v = &mut style.visuals;
    v.dark_mode = pal.dark;
    v.override_text_color = Some(pal.ink);
    v.weak_text_color = Some(pal.muted);
    v.hyperlink_color = pal.primary;
    v.selection.bg_fill = pal.primary.gamma_multiply(0.24);
    v.selection.stroke = egui::Stroke::new(1.0, pal.ink);
    v.faint_bg_color = pal.pill;
    v.extreme_bg_color = pal.pill;
    v.text_edit_bg_color = Some(pal.pill);
    v.code_bg_color = pal.pill;
    v.panel_fill = pal.card;
    v.window_fill = pal.menu_bg;
    v.window_stroke = egui::Stroke::new(1.0, pal.line_strong);
    v.window_corner_radius = egui::CornerRadius::same(13);
    v.menu_corner_radius = egui::CornerRadius::same(12);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 12],
        blur: 30,
        spread: 0,
        color: pal.shadow,
    };
    v.window_highlight_topmost = false;
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 10],
        blur: 24,
        spread: 0,
        color: pal.shadow,
    };

    let base = v.widgets.inactive;
    v.widgets.noninteractive = egui::style::WidgetVisuals {
        bg_fill: pal.pill,
        weak_bg_fill: pal.card,
        bg_stroke: egui::Stroke::new(1.0, pal.line),
        fg_stroke: egui::Stroke::new(1.0, pal.ink),
        corner_radius: egui::CornerRadius::same(9),
        expansion: 0.0,
    };
    v.widgets.inactive = egui::style::WidgetVisuals {
        bg_fill: pal.pill,
        weak_bg_fill: pal.hover_bg,
        bg_stroke: egui::Stroke::new(1.0, pal.line_strong),
        fg_stroke: egui::Stroke::new(1.0, pal.ink_soft),
        corner_radius: egui::CornerRadius::same(10),
        expansion: 0.0,
    };
    v.widgets.hovered = egui::style::WidgetVisuals {
        bg_fill: pal.pill,
        weak_bg_fill: pal.hover_bg,
        bg_stroke: egui::Stroke::new(1.0, pal.primary),
        fg_stroke: egui::Stroke::new(1.0, pal.primary),
        corner_radius: egui::CornerRadius::same(10),
        expansion: 0.0,
    };
    v.widgets.active = egui::style::WidgetVisuals {
        bg_fill: pal.primary.gamma_multiply(0.14),
        weak_bg_fill: pal.primary.gamma_multiply(0.14),
        bg_stroke: egui::Stroke::new(1.0, pal.primary),
        fg_stroke: egui::Stroke::new(1.0, pal.primary),
        corner_radius: egui::CornerRadius::same(10),
        expansion: 0.0,
    };
    v.widgets.open = egui::style::WidgetVisuals {
        bg_fill: pal.hover_bg,
        weak_bg_fill: pal.hover_bg,
        bg_stroke: egui::Stroke::new(1.0, pal.primary),
        fg_stroke: egui::Stroke::new(1.0, pal.primary),
        corner_radius: egui::CornerRadius::same(10),
        expansion: 0.0,
    };
    let _ = base;

    style.spacing.button_padding = egui::vec2(13.0, 6.0);
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.combo_width = 170.0;
    style.spacing.interact_size.y = 34.0;
}

fn footer_primary_button(ui: &mut egui::Ui, theme: &Theme, label: &str) -> egui::Response {
    let pal = settings_palette(theme);
    let font = egui::FontId::proportional(15.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::WHITE);
    let width = (galley.size().x + 36.0).max(78.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 36.0), egui::Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter().add(
            egui::epaint::RectShape::filled(
                rect.expand(1.0),
                egui::CornerRadius::same(11),
                pal.primary.gamma_multiply(0.30),
            )
            .with_blur_width(8.0),
        );
    }
    let base = if resp.is_pointer_button_down_on() {
        pal.primary.gamma_multiply(0.9)
    } else if hovered {
        pal.primary
    } else {
        pal.primary
    };
    paint_gradient_rounded(ui.painter(), rect, 11.0, base, pal.primary2);
    ui.painter().galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        Color32::WHITE,
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// 一行设置项：左侧标题 + 说明，右侧控件。`focus` 命中的行滚动到位并描一圈强调色。
/// 控件闭包只画控件本身，返回是否改动。
fn row(
    ui: &mut egui::Ui,
    theme: &Theme,
    title: &str,
    desc: &str,
    focus: Option<&str>,
    add: impl FnOnce(&mut egui::Ui) -> bool,
) -> bool {
    const RIGHT_W: f32 = 250.0;
    let left_w = (ui.available_width() - RIGHT_W - ui.spacing().item_spacing.x).max(120.0);
    let pal = settings_palette(theme);
    let full_w = ui.available_width();
    let mut changed = false;
    let resp = ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.add_space(2.0);
            ui.label(RichText::new(title).strong().color(pal.ink));
            if !desc.is_empty() {
                // 描述原来用 .small()（9pt + 全局 bump 2 = 11pt），实测偏小；
                // 提到 14pt：比 11pt 明显大，又比 15pt 的标题小一档，层次还在。
                // 不要写 13pt——那是 egui 默认 Body 字号，字号测试要求设置里没有这个尺寸。
                ui.label(RichText::new(desc).size(14.0).color(pal.muted));
            }
        });
        ui.vertical(|ui| {
            ui.set_width(RIGHT_W);
            changed = add(ui);
        });
    });
    let resp = resp.response;
    if focus == Some(title) {
        resp.scroll_to_me(Some(egui::Align::Center));
        ui.painter().rect_stroke(
            resp.rect.expand(4.0),
            8.0,
            egui::Stroke::new(1.5, pal.primary),
            egui::StrokeKind::Outside,
        );
    }
    // 行底分隔线（对齐参考网页 .row 的 hairline），并留出上下呼吸空间。
    ui.add_space(10.0);
    let y = resp.rect.bottom() + 12.0;
    ui.painter().hline(
        resp.rect.left()..=resp.rect.left() + full_w,
        y,
        egui::Stroke::new(1.0, pal.line),
    );
    ui.add_space(6.0);
    changed
}

/// 拨动开关的尺寸与配色。egui 0.37 没有内置 Switch，这里用 painter 自绘：
/// 胶囊轨道 + 圆形滑块，开启态用主题强调色并做平滑滑动，关闭态用中性灰。
const SWITCH_SIZE: egui::Vec2 = egui::vec2(38.0, 22.0);
/// 滑块与轨道边缘的留白。
const SWITCH_INSET: f32 = 3.0;

/// 关闭态的轨道底色：深色主题用稍亮的灰，浅色主题用中灰，保证白色滑块看得清。
fn switch_off_color(theme: &Theme) -> Color32 {
    if theme.kind.is_dark() {
        Color32::from_rgb(56, 64, 88)
    } else {
        Color32::from_rgb(205, 212, 226)
    }
}

/// 绘制一个拨动开关，返回本次是否点击切换。
/// `id` 用设置项标题生成，保证每行动画互不干扰。
fn toggle_switch(ui: &mut egui::Ui, theme: &Theme, id: egui::Id, value: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(SWITCH_SIZE, egui::Sense::click());
    if resp.clicked() {
        *value = !*value;
    }
    let pal = settings_palette(theme);
    let t = ui.ctx().animate_bool(id, *value);
    let p = ui.painter();
    // 轨道：圆角取高度一半，画成胶囊；关闭态用中性灰，开启态过渡到主题渐变。
    let off = switch_off_color(theme);
    let on = mix_color(pal.primary, pal.primary2, 0.4);
    let track = mix_color(off, on, t);
    let radius = rect.height() / 2.0;
    let stroke = if t < 0.5 {
        egui::Stroke::new(1.0, pal.line_strong)
    } else {
        egui::Stroke::NONE
    };
    p.add(egui::Shape::Rect(egui::epaint::RectShape::new(
        rect,
        radius,
        track,
        stroke,
        egui::StrokeKind::Inside,
    )));
    if t > 0.05 {
        // 开启态叠一层与外轮廓同形的横向渐变，颜色更接近参考网页的蓝紫胶囊。
        let c1 = mix_color(off, pal.primary, t);
        let c2 = mix_color(off, pal.primary2, t);
        if let Some(mesh) = rounded_gradient_mesh(rect, radius, c1, c2) {
            p.add(egui::Shape::mesh(mesh));
        }
    }
    // 滑块：在轨道内左右滑动，半径比轨道高度的一半略小。
    let knob_r = radius - SWITCH_INSET;
    let left = rect.left() + radius;
    let right = rect.right() - radius;
    let cx = left + (right - left) * t;
    p.add(egui::Shape::circle_filled(
        egui::pos2(cx, rect.center().y),
        knob_r,
        Color32::WHITE,
    ));
    resp.changed()
}

/// 布尔项的一行：右侧一个拨动开关。
fn bool_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    title: &str,
    desc: &str,
    focus: Option<&str>,
    value: &mut bool,
) -> bool {
    row(ui, theme, title, desc, focus, |ui| {
        toggle_switch(
            ui,
            theme,
            ui.scope_id().with(("settings_switch", title)),
            value,
        )
    })
}

/// 一行标题（页内分区用），与小节说明。
fn section(ui: &mut egui::Ui, theme: &Theme, title: &str, desc: &str) {
    let pal = settings_palette(theme);
    ui.add_space(16.0);
    ui.label(RichText::new(title).size(15.0).strong().color(pal.ink));
    if !desc.is_empty() {
        ui.label(RichText::new(desc).size(14.0).color(pal.muted));
    }
    ui.add_space(4.0);
}

/// 设置窗口的副视口 Id。同时只开一个，所以固定。
fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("settings")
}

/// 独立系统窗口的参数。`inner_size` 只是新建时的初始尺寸，之后由系统记住用户拉成的尺寸；
/// 最小宽度按「220 导航 + 图床那行 300pt 输入框 + 边距」算，再窄就要裁掉控件。
fn viewport_builder() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title("设置")
        .with_inner_size([900.0, 600.0])
        .with_min_inner_size([700.0, 380.0])
        .with_resizable(true)
}

/// egui 面板文字默认 13pt，比正文（16pt）小一档，在设置里明显偏小。
const TEXT_BUMP: f32 = 2.0;

/// 把这一层 Ui 的文字样式整体加 `TEXT_BUMP`，只影响设置窗口。
/// 只动字号不动控件尺寸：按钮、滑块的高度由文字撑开，会自然跟着长高。
fn bump_text(ui: &mut egui::Ui) {
    for (_, font) in ui.style_mut().text_styles.iter_mut() {
        font.size += TEXT_BUMP;
    }
}

/// 图床表单的一行：右对齐标签 + 定宽输入框，返回内容是否改动。
/// `secret` 打码（令牌 / AccessKey Secret），`hint` 是空值时的灰字提示。
fn host_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    width: f32,
    hint: &str,
    secret: bool,
) -> bool {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(label);
    });
    let mut text = egui::TextEdit::singleline(value).desired_width(width);
    if secret {
        text = text.password(true);
    }
    if !hint.is_empty() {
        text = text.hint_text(hint);
    }
    ui.add(text).changed()
}

#[derive(Default)]
pub struct Settings {
    pub open: bool,
    page: Option<Page>,
    /// 导航顶部的搜索框内容。
    query: String,
    /// 搜索命中后要定位的设置项标题；只在跳转那一帧生效（每帧开头 take 掉）。
    focus: Option<String>,
    /// 后台「测试上传」的结果通道：网络请求不能阻塞 UI 线程。
    host_test: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    host_test_status: String,
    /// 左侧导航的图标纹理缓存（SVG 首次显示时栅格化）。
    icons: crate::icons::IconCache,
}

impl Settings {
    pub fn open(&mut self, ctx: &egui::Context) {
        self.goto(ctx, None);
    }

    /// 「快捷键一览」入口：打开设置并直接停在快捷键页。
    pub fn open_shortcuts(&mut self, ctx: &egui::Context) {
        self.goto(ctx, Some(Page::Shortcuts));
    }

    fn goto(&mut self, ctx: &egui::Context, page: Option<Page>) {
        if let Some(p) = page {
            self.page = Some(p);
        }
        if self.open {
            // 已经开着（比如又按了一次 Cmd+,）：把它带到前面就够了。
            ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Focus);
            return;
        }
        self.open = true;
        if self.page.is_none() {
            self.page = Some(Page::General);
        }
    }

    /// 画设置窗口。返回 (是否有改动, 是否点了「恢复默认」)。
    pub fn show(&mut self, ctx: &egui::Context, theme: &Theme, cfg: &mut Config) -> (bool, bool) {
        if !self.open {
            return (false, false);
        }
        let mut changed = false;
        let mut reset = false;
        let mut close = false;
        let mut page = self.page.unwrap_or(Page::General);
        // 定位只生效一帧：取出来用完就空，下一帧不再画强调框。
        let focus = self.focus.take();

        // 用 immediate 副视口：闭包在当前帧内同步跑完，所以能直接借用 cfg 和 self，
        // 不必像 deferred 那样把状态包进 Arc<Mutex<_>>。代价是父子窗口联动重绘——
        // 设置窗口只在有交互时才动，这点重复开销可以接受。
        // 后端不支持多视口时（单测就是这个条件）egui 自动退化成画在主窗口里的
        // egui::Window，下面的布局和交互逻辑两种情况下是同一套。
        ctx.show_viewport_immediate(viewport_id(), viewport_builder(), |ui, _class| {
            // 系统红点关闭：下一帧不再显示这个视口，窗口由后端销毁。
            if ui.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            bump_text(ui);
            apply_settings_style(ui, theme);
            let pal = settings_palette(theme);
            let block = |fill: Color32, x: i8, y: i8| {
                egui::Frame::new()
                    .fill(fill)
                    .inner_margin(egui::Margin::symmetric(x, y))
            };
            // 三个区域各自铺满卡片底色：副视口每帧清屏成透明黑，内容不铺满就会透出黑底。
            // 布局对齐参考网页：底部操作条 + 236pt 左侧导航 + 右侧内容区。
            let footer = egui::Panel::bottom("settings_footer")
                .frame(block(pal.foot_bg, 22, 14))
                .show(ui, |ui| {
                    if ui.button("恢复默认").clicked() {
                        reset = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if footer_primary_button(ui, theme, "完成").clicked() {
                            close = true;
                        }
                    });
                });
            ui.painter().hline(
                footer.response.rect.x_range(),
                footer.response.rect.top(),
                egui::Stroke::new(1.0, pal.line),
            );
            // 左侧导航：0.37 已把 SidePanel 合并成 Panel::left。
            let nav = egui::Panel::left("settings_nav")
                .exact_size(236.0)
                .frame(block(pal.card, 14, 18))
                .show(ui, |ui| {
                    self.show_sidebar(ui, theme, &mut page);
                });
            ui.painter().vline(
                nav.response.rect.right(),
                nav.response.rect.y_range(),
                egui::Stroke::new(1.0, pal.line),
            );
            egui::CentralPanel::default()
                .frame(block(pal.card, 30, 24))
                .show(ui, |ui| {
                    // 内容区必须可滚动：页面比窗口高时（外观页那 14 行取色器）
                    // 靠这里撑出无限高度，`row` 的搜索定位也靠它 scroll_to_me。
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            changed |= self.show_content(ui, theme, cfg, page, focus.as_deref());
                        });
                });
        });

        self.open = !close;
        self.page = Some(page);
        (changed, reset)
    }

    /// 搜索命中：先是页名命中的整页，再是索引里命中的具体设置项。
    /// 空查询返回空表（那时导航列的是分组清单，不是命中）。
    fn matches(&self) -> Vec<(&'static str, Page)> {
        let q = self.query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let hit = |hay: String| hay.to_lowercase().contains(&q);
        let mut out: Vec<(&'static str, Page)> = PAGES
            .iter()
            .filter(|p| hit(format!("{} {}", p.title(), p.group().title())))
            .map(|p| (p.title(), *p))
            .collect();
        out.extend(
            SEARCH
                .iter()
                .filter(|(title, keys, p)| hit(format!("{title} {keys} {}", p.title())))
                .map(|(title, _, p)| (*title, *p)),
        );
        out
    }

    /// 左侧导航的一个条目：图标 + 文字，整行占满侧栏宽度的圆角盒子。
    /// 选中态使用靛蓝 → 紫渐变底 + 白字（对齐参考网页 .item.on），未选中悬停给浅色胶囊。
    fn nav_button(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        selected: bool,
        icon: &str,
        title: &str,
    ) -> egui::Response {
        let pal = settings_palette(theme);
        let texture = self.icons.ui_texture(ui, icon);
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::click());
        let hovered = resp.hovered();
        let radius = 9.0;
        if selected {
            paint_gradient_rounded(ui.painter(), rect, radius, pal.primary, pal.primary2);
        } else if hovered {
            ui.painter().rect_filled(rect, radius, pal.pill);
        }
        let (icon_color, text_color) = if selected {
            (Color32::WHITE, Color32::WHITE)
        } else if hovered {
            (pal.primary, pal.primary)
        } else {
            (pal.ink_soft, pal.ink_soft)
        };
        let icon_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 11.0, rect.center().y - 8.0),
            egui::vec2(16.0, 16.0),
        );
        ui.painter().add(egui::Shape::image(
            texture.id(),
            icon_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            icon_color,
        ));
        ui.painter().text(
            egui::pos2(rect.left() + 35.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(15.0),
            text_color,
        );
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    /// 左侧导航：顶部搜索框 + 分组条目；有查询词时改成列命中项。
    fn show_sidebar(&mut self, ui: &mut egui::Ui, theme: &Theme, page: &mut Page) {
        let pal = settings_palette(theme);
        let w = ui.available_width();
        let search_id = ui.make_persistent_id("settings_search");
        let focused = ui.memory(|m| m.has_focus(search_id));
        let border = if focused {
            pal.primary
        } else {
            pal.line_strong
        };
        let search_frame = egui::Frame::new()
            .fill(pal.pill)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(11)
            .inner_margin(egui::Margin::symmetric(12, 8));
        let search = search_frame
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .id(search_id)
                        .hint_text("搜索设置项…")
                        .frame(egui::Frame::new())
                        .desired_width(w - 24.0),
                )
            })
            .inner;
        let hits = self.matches();
        if search.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Some((title, target)) = hits.first() {
                *page = *target;
                self.focus = Some(title.to_string());
            }
        }
        ui.add_space(10.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.query.trim().is_empty() {
                    for (gi, group) in GROUPS.iter().enumerate() {
                        if gi > 0 {
                            ui.add_space(8.0);
                        }
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(group.title())
                                .size(12.0)
                                .strong()
                                .color(pal.muted),
                        );
                        ui.add_space(2.0);
                        for p in PAGES.iter().filter(|p| p.group() == *group) {
                            if self
                                .nav_button(ui, theme, *page == *p, p.icon_key(), p.title())
                                .clicked()
                            {
                                *page = *p;
                            }
                            ui.add_space(2.0);
                        }
                    }
                } else if hits.is_empty() {
                    ui.label(RichText::new("没有匹配的设置项").small().color(theme.dim));
                } else {
                    for (title, target) in &hits {
                        // 页名命中时右侧标分组，具体项命中时标所在页；
                        // 只有后者需要滚动定位（前者整页从头看）。
                        let badge = if *title == target.title() {
                            target.group().title()
                        } else {
                            target.title()
                        };
                        let item_hit = *title != target.title();
                        ui.horizontal(|ui| {
                            if self
                                .nav_button(ui, theme, *page == *target, target.icon_key(), title)
                                .clicked()
                            {
                                *page = *target;
                                if item_hit {
                                    self.focus = Some(title.to_string());
                                }
                            }
                            ui.label(RichText::new(badge).small().color(theme.dim));
                        });
                    }
                }
            });
    }

    /// 右侧内容区：按当前页渲染设置表单。每行是「左标题+说明 / 右控件」。
    fn show_content(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        cfg: &mut Config,
        page: Page,
        focus: Option<&str>,
    ) -> bool {
        let mut changed = false;
        // 页名只在内容区顶部写一次，各页里不再重复。
        let pal = settings_palette(theme);
        ui.label(
            RichText::new(page.title())
                .size(17.0)
                .strong()
                .color(pal.ink),
        );
        ui.add_space(12.0);
        let width = ui.available_width();
        let (line_rect, _) = ui.allocate_exact_size(egui::vec2(width, 2.0), egui::Sense::hover());
        ui.painter().hline(
            line_rect.x_range(),
            line_rect.center().y,
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(8.0);
        match page {
            Page::General => {
                let lang = cfg.language;
                let mut picked = lang;
                changed |= row(
                    ui,
                    theme,
                    "语言",
                    "界面语言。目前只写入配置文件，界面文字还没接多语言，切换后暂时不变。",
                    focus,
                    |ui| {
                        egui::ComboBox::from_id_salt("settings_language")
                            .selected_text(lang.name())
                            .show_ui(ui, |ui| {
                                for l in Language::ALL {
                                    ui.selectable_value(&mut picked, l, l.name());
                                }
                            });
                        picked != lang
                    },
                );
                if picked != lang {
                    cfg.language = picked;
                }
                changed |= bool_row(
                    ui,
                    theme,
                    "启动时恢复上次打开的文件",
                    "下次启动自动打开上次的文档。",
                    focus,
                    &mut cfg.restore_last_file,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "退出前确认",
                    "有未保存修改时，关窗前先问一句。",
                    focus,
                    &mut cfg.confirm_on_exit,
                );
                ui.add_space(10.0);
                ui.label(
                    RichText::new(format!(
                        "Markd {} · 纯 Rust + egui 实现的 Markdown 编辑器",
                        env!("CARGO_PKG_VERSION")
                    ))
                    .small()
                    .color(theme.dim),
                );
            }
            Page::Appearance => {
                let choice = theme_choice(cfg);
                let mut picked = choice;
                let mut apply = false;
                changed |= row(
                    ui,
                    theme,
                    "主题",
                    "浅色 / 深色 / 跟随系统。选「跟随系统」时系统切深浅档会立刻跟着换。",
                    focus,
                    |ui| {
                        egui::ComboBox::from_id_salt("settings_theme")
                            .selected_text(choice.name())
                            .show_ui(ui, |ui| {
                                for c in ThemeChoice::ALL {
                                    ui.selectable_value(&mut picked, c, c.name());
                                }
                            });
                        if picked == choice {
                            false
                        } else {
                            apply = true;
                            true
                        }
                    },
                );
                if apply {
                    match picked {
                        ThemeChoice::System => cfg.theme_follow_system = true,
                        ThemeChoice::Light => cfg.set_theme(ThemeKind::Light),
                        ThemeChoice::Dark => cfg.set_theme(ThemeKind::Dark),
                    }
                }
                section(
                    ui,
                    theme,
                    "自定义颜色",
                    "修改后立即生效；「恢复默认」只清除该项并跟随当前主题。",
                );
                // 默认值取自「当前实际生效的那一档」（Theme::get 是默认配色唯一来源）：
                // 用 theme.kind 而不是 cfg.theme，跟随系统时才是系统那一档的默认色。
                let defaults = Theme::get(theme.kind);
                egui::Grid::new("settings_theme_colors")
                    .num_columns(3)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        for c in ThemeColor::ALL {
                            ui.label(c.label());
                            let customized = cfg.color_overrides.get(c).is_some();
                            let mut rgb = cfg
                                .color_overrides
                                .get(c)
                                .unwrap_or_else(|| c.rgb_of(&defaults));
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                cfg.color_overrides.set(c, Some(rgb));
                                changed = true;
                            }
                            if ui
                                .add_enabled(customized, egui::Button::new("恢复默认"))
                                .on_hover_text("恢复为当前主题的默认颜色")
                                .clicked()
                            {
                                cfg.color_overrides.set(c, None);
                                changed = true;
                            }
                            ui.end_row();
                        }
                    });
            }
            Page::Shortcuts => {
                section(
                    ui,
                    theme,
                    "快捷键",
                    "下面是当前生效的组合；写 Cmd/Ctrl 的项两个键都能按。",
                );
                egui::Grid::new("settings_shortcuts")
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        for (key, what) in SHORTCUTS {
                            ui.label(RichText::new(*key).monospace().color(theme.accent));
                            ui.label(*what);
                            ui.end_row();
                        }
                    });
            }
            Page::Personalize => {
                changed |= row(
                    ui,
                    theme,
                    "界面缩放",
                    "整个界面的缩放倍数，包含这个窗口。",
                    focus,
                    |ui| {
                        ui.add(egui::Slider::new(&mut cfg.ui_scale, 0.8..=1.6).text("倍"))
                            .changed()
                    },
                );
                changed |= row(
                    ui,
                    theme,
                    "文件栏宽度",
                    "左侧文件树的宽度。",
                    focus,
                    |ui| {
                        ui.add(egui::Slider::new(&mut cfg.sidebar_width, 160.0..=520.0).text("pt"))
                            .changed()
                    },
                );
                changed |= row(
                    ui,
                    theme,
                    "大纲宽度",
                    "大纲栏单独一档，默认更宽，长标题不会被截断。",
                    focus,
                    |ui| {
                        ui.add(egui::Slider::new(&mut cfg.outline_width, 160.0..=520.0).text("pt"))
                            .changed()
                    },
                );
                section(ui, theme, "界面元素", "关掉后编辑区直接顶到窗口边缘。");
                changed |= bool_row(
                    ui,
                    theme,
                    "显示侧栏标签栏",
                    "侧栏顶部的「文件 / 大纲」切换条。",
                    focus,
                    &mut cfg.show_sidebar_header,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "显示工作区栏",
                    "窗口顶部显示工作区名与搜索入口。",
                    focus,
                    &mut cfg.show_workspace_bar,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "显示格式工具条",
                    "编辑区上方那排加粗 / 标题 / 列表按钮。",
                    focus,
                    &mut cfg.show_toolbar,
                );
            }
            Page::Editor => {
                changed |= row(
                    ui,
                    theme,
                    "字体大小（正文）",
                    "编辑区正文字号；代码与公式按比例缩放。",
                    focus,
                    |ui| {
                        ui.add(egui::Slider::new(&mut cfg.font_size, 12.0..=26.0).text("pt"))
                            .changed()
                    },
                );
                changed |= row(
                    ui,
                    theme,
                    "源码模式行距",
                    "源码模式每行高度 = 字号 × 这个倍数。",
                    focus,
                    |ui| {
                        ui.add(egui::Slider::new(&mut cfg.line_height, 1.0..=2.4).text("倍"))
                            .changed()
                    },
                );
                changed |= row(
                    ui,
                    theme,
                    "Tab 宽度",
                    "一个 Tab 占的空格数。",
                    focus,
                    |ui| {
                        ui.add(egui::DragValue::new(&mut cfg.tab_size).range(1..=8))
                            .changed()
                    },
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "输入括号/引号时自动补全",
                    "打「(」自动补上「)」。",
                    focus,
                    &mut cfg.auto_pair,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "显示行号栏",
                    "控制行号数字：源码 / 即时渲染 / 专注 / 打字机。源码模式的行号栏底色始终保留，只隐藏数字；其余模式关闭后正文占满编辑区。",
                    focus,
                    &mut cfg.show_line_numbers,
                );
                section(ui, theme, "保存", "");
                changed |= bool_row(
                    ui,
                    theme,
                    "自动保存",
                    "边打字边写盘，不用按保存。",
                    focus,
                    &mut cfg.auto_save,
                );
                changed |= row(
                    ui,
                    theme,
                    "自动保存间隔",
                    "两次自动写盘之间的最短间隔。",
                    focus,
                    |ui| {
                        ui.add(
                            egui::DragValue::new(&mut cfg.auto_save_interval)
                                .range(5..=600)
                                .suffix(" 秒"),
                        )
                        .changed()
                    },
                );
                section(ui, theme, "写作模式（互斥）", "");
                changed |= bool_row(
                    ui,
                    theme,
                    "源码模式",
                    "整篇按 Markdown 源码显示。",
                    focus,
                    &mut cfg.source_mode,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "专注模式",
                    "只点亮当前段落，其余压暗。",
                    focus,
                    &mut cfg.focus_mode,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "打字机模式",
                    "当前行保持在视口中间。",
                    focus,
                    &mut cfg.typewriter,
                );
            }
            Page::Files => {
                section(
                    ui,
                    theme,
                    "默认工作区",
                    "启动时打开的目录；留空表示不固定工作区。",
                );
                let mut ws = cfg.workspace.clone().unwrap_or_default();
                ui.horizontal(|ui| {
                    // 给「选择…」留固定宽度，输入框吃剩下的，避免按钮被挤到下一行。
                    let w = (ui.available_width() - 84.0).max(120.0);
                    let edited = ui
                        .add(egui::TextEdit::singleline(&mut ws).desired_width(w))
                        .changed();
                    let picked = if ui.button("选择…").clicked() {
                        match rfd::FileDialog::new().pick_folder() {
                            Some(p) => {
                                ws = p.to_string_lossy().to_string();
                                true
                            }
                            None => false,
                        }
                    } else {
                        false
                    };
                    if edited || picked {
                        cfg.workspace = if ws.trim().is_empty() {
                            None
                        } else {
                            Some(ws.clone())
                        };
                        changed = true;
                    }
                });
                let last = cfg
                    .last_file
                    .clone()
                    .unwrap_or_else(|| "（无）".to_string());
                ui.label(
                    RichText::new(format!("上次打开：{last}"))
                        .small()
                        .color(theme.dim),
                );
            }
            Page::Images => {
                changed |= row(
                    ui,
                    theme,
                    "图片模式",
                    "两者共存：文档里本地/云端链接都可以有；云端模式只上传，本地模式只写本地路径。",
                    focus,
                    |ui| {
                        let mut mode = cfg.effective_image_mode();
                        egui::ComboBox::from_id_salt("settings_image_mode")
                            .selected_text(mode.label())
                            .show_ui(ui, |ui| {
                                for m in ImageInsertMode::ALL {
                                    ui.selectable_value(&mut mode, m, m.label());
                                }
                            });
                        if mode == cfg.effective_image_mode() {
                            false
                        } else {
                            cfg.image_insert_mode = mode;
                            true
                        }
                    },
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "共存模式保留本地链接",
                    "仅在「两者共存」下生效：开启后上传成功仍写本地路径，云端 URL 只提示不写进文档。",
                    focus,
                    &mut cfg.image_both_keep_local,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "插入图片时复制到资源目录",
                    "云端/共存模式下这也决定本地副本是否保留；关掉就只有云端那份。",
                    focus,
                    &mut cfg.insert_image_to_assets,
                );
                changed |= row(
                    ui,
                    theme,
                    "资源目录名",
                    "相对文档目录的文件夹名。",
                    focus,
                    |ui| ui.text_edit_singleline(&mut cfg.image_assets_dir).changed(),
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "使用相对路径引用图片",
                    "关掉就写绝对路径。",
                    focus,
                    &mut cfg.image_relative,
                );
                section(
                    ui,
                    theme,
                    "图床",
                    "云端/共存模式下，新插入的图片上传后写公网 URL；上传失败自动退回本地链接。",
                );
                changed |= row(
                    ui,
                    theme,
                    "平台",
                    "选一个已配好的图床；不上传就留「不使用」。",
                    focus,
                    |ui| {
                        let mut kind = cfg.image_host;
                        egui::ComboBox::from_id_salt("settings_image_host")
                            .selected_text(kind.label())
                            .show_ui(ui, |ui| {
                                for k in crate::image_host::ImageHostKind::ALL {
                                    ui.selectable_value(&mut kind, k, k.label());
                                }
                            });
                        if kind == cfg.image_host {
                            false
                        } else {
                            cfg.image_host = kind;
                            true
                        }
                    },
                );
                if cfg.image_host.is_enabled() {
                    // 每个字段单独一行：标签右对齐 + 输入框统一宽度，
                    // 避免两列长短不一挤在一起。仓库平台问用户名/仓库/分支/令牌，
                    // OSS 问地域/存储空间/AccessKey，七牛问区域/空间名称/密钥/访问域名，
                    // 火山引擎 TOS 问地域/存储桶/两把密钥，目录与保存路径是公用的。
                    let w = 300.0;
                    let oss = cfg.image_host == crate::image_host::ImageHostKind::Oss;
                    let qiniu = cfg.image_host == crate::image_host::ImageHostKind::Qiniu;
                    let volc = cfg.image_host == crate::image_host::ImageHostKind::Volcengine;
                    let bos = cfg.image_host == crate::image_host::ImageHostKind::Baidu;
                    let obs = cfg.image_host == crate::image_host::ImageHostKind::Huawei;
                    let cos = cfg.image_host == crate::image_host::ImageHostKind::Tencent;
                    egui::Grid::new("settings_image_host_grid")
                        .num_columns(2)
                        .min_col_width(52.0)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            if cos {
                                changed |= host_row(
                                    ui,
                                    "地域",
                                    &mut cfg.image_host_cos_region,
                                    w,
                                    "ap-nanjing，或「南京」",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "存储桶",
                                    &mut cfg.image_host_cos_bucket,
                                    w,
                                    "形如 名称-APPID",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "SecretId",
                                    &mut cfg.image_host_cos_secret_id,
                                    w,
                                    "",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "SecretKey",
                                    &mut cfg.image_host_cos_secret_key,
                                    w,
                                    "只在创建时可见，丢了重新创建",
                                    true,
                                );
                                ui.end_row();
                            } else if obs {
                                changed |= host_row(
                                    ui,
                                    "区域",
                                    &mut cfg.image_host_obs_region,
                                    w,
                                    "cn-east-3，或「华东-上海一」",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "桶名",
                                    &mut cfg.image_host_obs_bucket,
                                    w,
                                    "Bucket 名",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "访问密钥 ID",
                                    &mut cfg.image_host_obs_access_key,
                                    w,
                                    "",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "秘密访问密钥",
                                    &mut cfg.image_host_obs_secret_key,
                                    w,
                                    "只在创建时可见，丢了重新创建",
                                    true,
                                );
                                ui.end_row();
                            } else if bos {
                                changed |= host_row(
                                    ui,
                                    "地域",
                                    &mut cfg.image_host_bos_region,
                                    w,
                                    "bj，或「华北-北京」",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "存储桶",
                                    &mut cfg.image_host_bos_bucket,
                                    w,
                                    "Bucket 名",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "AccessKey",
                                    &mut cfg.image_host_bos_access_key,
                                    w,
                                    "",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "Secret Access Key",
                                    &mut cfg.image_host_bos_secret_key,
                                    w,
                                    "只在创建时可见，丢了重新生成",
                                    true,
                                );
                                ui.end_row();
                            } else if volc {
                                changed |= host_row(
                                    ui,
                                    "地域",
                                    &mut cfg.image_host_volc_region,
                                    w,
                                    "cn-beijing，或「华北2（北京）」",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "存储桶",
                                    &mut cfg.image_host_volc_bucket,
                                    w,
                                    "Bucket 名",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "AccessKey",
                                    &mut cfg.image_host_volc_access_key,
                                    w,
                                    "",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "Secret Access Key",
                                    &mut cfg.image_host_volc_secret_key,
                                    w,
                                    "只在创建时可见，丢了重新生成",
                                    true,
                                );
                                ui.end_row();
                            } else if qiniu {
                                changed |= host_row(
                                    ui,
                                    "区域",
                                    &mut cfg.image_host_qiniu_region,
                                    w,
                                    "z2，或「华南-广东」",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "空间名称",
                                    &mut cfg.image_host_qiniu_bucket,
                                    w,
                                    "Bucket 名",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "AccessKey",
                                    &mut cfg.image_host_qiniu_access_key,
                                    w,
                                    "",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "SecretKey",
                                    &mut cfg.image_host_qiniu_secret_key,
                                    w,
                                    "只在创建时可见，丢了重新生成",
                                    true,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "访问域名",
                                    &mut cfg.image_host_qiniu_domain,
                                    w,
                                    "如 xxx.hn-bkt.clouddn.com",
                                    false,
                                );
                                ui.end_row();
                            } else if oss {
                                changed |= host_row(
                                    ui,
                                    "地域",
                                    &mut cfg.image_host_oss_region,
                                    w,
                                    "oss-cn-shanghai，或「华东2（上海）」",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "存储空间",
                                    &mut cfg.image_host_oss_bucket,
                                    w,
                                    "Bucket 名",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "AccessKey ID",
                                    &mut cfg.image_host_oss_key_id,
                                    w,
                                    "",
                                    false,
                                );
                                ui.end_row();
                                changed |= host_row(
                                    ui,
                                    "AccessKey Secret",
                                    &mut cfg.image_host_oss_key_secret,
                                    w,
                                    "阿里云 AccessKey 管理里的那串密钥",
                                    true,
                                );
                                ui.end_row();
                            } else {
                                changed |=
                                    host_row(ui, "用户名", &mut cfg.image_host_owner, w, "", false);
                                ui.end_row();
                                changed |=
                                    host_row(ui, "仓库", &mut cfg.image_host_repo, w, "", false);
                                ui.end_row();
                                changed |=
                                    host_row(ui, "分支", &mut cfg.image_host_branch, w, "", false);
                                ui.end_row();
                            }

                            changed |= host_row(ui, "目录", &mut cfg.image_host_dir, w, "", false);
                            ui.end_row();

                            changed |= host_row(
                                ui,
                                "保存路径",
                                &mut cfg.image_host_path,
                                w,
                                "{year}/{month}/{day}",
                                false,
                            );
                            ui.end_row();

                            if !oss && !qiniu && !volc && !bos && !obs && !cos {
                                let token_hint = match cfg.image_host {
                                    crate::image_host::ImageHostKind::Github => {
                                        "GitHub 令牌（需 Contents 写权限）"
                                    }
                                    _ => "Gitee 私人令牌",
                                };
                                changed |= host_row(
                                    ui,
                                    "令牌",
                                    &mut cfg.image_host_token,
                                    w,
                                    token_hint,
                                    true,
                                );
                                ui.end_row();
                            }
                        });
                    let host = crate::image_host::ImageHostConfig::from_config(cfg);
                    ui.label(
                        RichText::new(
                            "保存路径支持 {year} {month} {day} {hour} {minute} {random} \
                             {filename} {.suffix}，默认按年月日分文件夹；留空表示直接放在目录下。\
                             路径里写了 {filename} 时文件名完全由模板决定，否则自动加毫秒时间戳防撞名。",
                        )
                        .small(),
                    );
                    ui.label(
                        RichText::new(format!("示例：{}", crate::image_host::path_preview(&host)))
                            .small()
                            .color(theme.dim),
                    );
                    let token_help = match cfg.image_host {
                        crate::image_host::ImageHostKind::Tencent => {
                            "SecretId / SecretKey 在腾讯云的「API 密钥管理」里创建，只保存在本地 ~/.markd/config.json，请勿提交到仓库；这把密钥要有目标桶的写入权限（PutObject）。上传走 PUT Object + v5 签名（Authorization 形如 q-sign-algorithm=sha1&q-ak=<SecretId>&q-sign-time=<起>;<止>&q-header-list=…&q-signature=<hex>），签名时间窗只有 10000 秒，本机时钟不准会一直 403。桶名必须写成「名称-APPID」，地域与桶要配对：地址拼的是 https://<桶>.cos.<地域>.myqcloud.com/<对象名>，地域写 ap-nanjing 或「南京」都行，也可以直接粘 endpoint。桶是私有读时文档里的链接公网打不开，需要设成公有读或自己配 CDN（image_host_public_base）。"
                        }
                        crate::image_host::ImageHostKind::Huawei => {
                            "访问密钥（AK/SK）在华为云「我的凭证 → 访问密钥」里创建，只保存在本地 ~/.markd/config.json，请勿提交到仓库；这把密钥所属用户要有目标桶的 OBS 写入权限。上传走 PUT Object + V2 签名（`Authorization: OBS <ID>:<base64 的 HMAC-SHA1>`），待签字符串里带 GMT 时间，本机时钟偏差超过 15 分钟就 403。 桶名与区域要配对：地址拼的是 https://<桶>.obs.<区域>.myhuaweicloud.com/<对象名>， 区域写 cn-east-3 或「华东-上海一」都行，也可以直接粘 endpoint。 桶是私有读时文档里的链接公网打不开，需要设成公共读或自己配 CDN （image_host_public_base）。"
                        }
                        crate::image_host::ImageHostKind::Baidu => {
                            "AccessKey / Secret Access Key 在百度智能云「安全认证 → 访问控制 → AccessKey 管理」里创建，只保存在本地 ~/.markd/config.json，请勿提交到仓库； 这把密钥要有目标桶的写入权限。上传走 PUT Object + bce-auth-v1 签名， 信任状里带 UTC 时间与 1800 秒有效期，本机时钟不准会一直 403。 桶名与地域要配对：地址拼的是 https://<桶>.<地域>.bcebos.com/<对象名>， 地域写 bj 或「华北-北京」都行。桶是私有读时文档里的链接公网打不开， 需要把桶设成公共读或自己配 CDN（image_host_public_base）。"
                        }
                        crate::image_host::ImageHostKind::Volcengine => {
                            "AccessKey / Secret Access Key 在火山引擎「访问控制 → API 访问密钥」里创建，\
                             只保存在本地 ~/.markd/config.json，请勿提交到仓库；这把密钥要有目标桶的 \
                             PutObject 权限（建议只授权这一个桶）。上传走 PUT Object + V4 签名\
                             （TOS4-HMAC-SHA256），签名里带 UTC 时间戳，本机时钟不准会一直 403。\
                             桶名与地域要配对：地址拼的是 https://<桶>.tos-<地域>.volces.com/<对象名>，\
                             地域写 cn-beijing 或「华北2（北京）」都行。桶是私有读时文档里的链接公网打不开，\
                             需要把桶设成公共读或自己配 CDN（image_host_public_base）。"
                        }
                        crate::image_host::ImageHostKind::Qiniu => {
                            "AccessKey / SecretKey 在七牛「个人面板 → 证书管理」里查看，\
                             SecretKey 只在创建时显示一次；两者只保存在本地 \
                             ~/.markd/config.json，请勿提交到仓库。上传走「表单上传」，\
                             上传凭证每次现签、1 小时有效，所以本机时钟不准会一直报 401。\
                             访问域名填空间绑定的域名或七牛给的测试域名：测试域名\
                             （*.clouddn.com）没有 HTTPS 证书，Markd 会自动写成 http:// 链接，\
                             正式使用建议绑定自己的域名。"
                        }
                        crate::image_host::ImageHostKind::Oss => {
                            "密钥只保存在本地 ~/.markd/config.json，请勿提交到仓库。\
                             AccessKey 在阿里云「访问控制 RAM → AccessKey 管理」里创建，\
                             建议只给这一个桶的读写权限（AliyunOSSFullAccess 范围太大）。\
                             桶是私有权限时，文档里的图片链接公网打不开：要么把桶的读写权限\
                             设成公共读，要么手改 config.json 的 image_host_public_base 走只读域名。"
                        }
                        crate::image_host::ImageHostKind::Github => {
                            "令牌只保存在本地 ~/.markd/config.json，请勿提交到仓库。\
                             GitHub 令牌在「Settings → Developer settings → Fine-grained \
                             personal access tokens」生成，Repository permissions 的 Contents \
                             要 Read and write；每张图都是一次仓库提交。"
                        }
                        _ => {
                            "令牌只保存在本地 ~/.markd/config.json，请勿提交到仓库。\
                             Gitee 令牌在「设置 → 私人令牌」生成，需要 projects 权限。"
                        }
                    };
                    ui.label(RichText::new(token_help).small());
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button("测试上传").clicked() {
                            let host = crate::image_host::ImageHostConfig::from_config(cfg);
                            let (tx, rx) = std::sync::mpsc::channel();
                            self.host_test = Some(rx);
                            self.host_test_status = "正在上传测试图片…".to_string();
                            std::thread::spawn(move || {
                                let _ = tx.send(crate::image_host::test_upload(&host));
                            });
                        }
                        let polled = self.host_test.as_ref().map(|rx| rx.try_recv());
                        match polled {
                            Some(Ok(Ok(url))) => {
                                self.host_test = None;
                                self.host_test_status = format!("上传成功：{url}");
                            }
                            Some(Ok(Err(e))) => {
                                self.host_test = None;
                                self.host_test_status = format!("上传失败：{e}");
                            }
                            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => {
                                ui.ctx()
                                    .request_repaint_after(std::time::Duration::from_millis(150));
                            }
                            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                                self.host_test = None;
                            }
                            None => {}
                        }
                        if !self.host_test_status.is_empty() {
                            ui.label(RichText::new(&self.host_test_status).small());
                        }
                    });
                    ui.label(
                        RichText::new(
                            "两者共存（默认）：工具条的「本地图片」写本地路径，「云端图片」自动上传后写公网 URL；\
                             剪贴板等没有显式选择的入口先写本地，上传成功后换成公网 URL。\
                             云端模式一律上传，本地模式一律不上传；上传失败或没选平台就保留本地链接。\
                             别人发来的含本地图片链接的文档照常能打开。\
                             已有文档可用命令面板的「上传本地图片到图床」批量上传。",
                        )
                        .small(),
                    );
                }
            }
            Page::Markdown => {
                section(ui, theme, "扩展语法", "关掉后相应写法按普通文本渲染。");
                changed |= bool_row(
                    ui,
                    theme,
                    "数学公式 $…$ / $$…$$",
                    "行内与独立 LaTeX公式块。",
                    focus,
                    &mut cfg.math_enabled,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "Mermaid / 流程图",
                    "```mermaid 围栏画图。",
                    focus,
                    &mut cfg.mermaid_enabled,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "目录 [TOC]",
                    "自动生成文章目录。",
                    focus,
                    &mut cfg.toc_enabled,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "脚注",
                    "行尾 [^1] 加文末定义。",
                    focus,
                    &mut cfg.footnote_enabled,
                );
                section(ui, theme, "代码与标题", "");
                changed |= bool_row(
                    ui,
                    theme,
                    "代码块语法高亮",
                    "按语言着色。",
                    focus,
                    &mut cfg.highlight_code,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "标题自动编号（预览）",
                    "预览里给标题补 1. / 1.1 这样的序号。",
                    focus,
                    &mut cfg.auto_number_heading,
                );
            }
            Page::Export => {
                changed |= bool_row(
                    ui,
                    theme,
                    "导出 HTML 时内嵌图片",
                    "图片转 base64 塞进 HTML，单文件可发人；关掉则保持链接引用本地文件。",
                    focus,
                    &mut cfg.export_embed_images,
                );
                changed |= bool_row(
                    ui,
                    theme,
                    "导出完成后打开文件",
                    "导完直接用系统默认程序打开。",
                    focus,
                    &mut cfg.export_open_after,
                );
                section(
                    ui,
                    theme,
                    "Pandoc 导出",
                    "后台转换，不阻塞编辑；点工具条按钮后在弹窗里选本次格式。",
                );
                changed |= row(
                    ui,
                    theme,
                    "Pandoc 输出格式",
                    "弹窗里的默认格式；每次导出仍可单独改，不写回这里。",
                    focus,
                    |ui| {
                        let current = crate::pandoc::format_by_id(&cfg.pandoc_format)
                            .copied()
                            .unwrap_or_else(|| *crate::pandoc::format_by_id("html5").unwrap());
                        let mut picked = false;
                        egui::ComboBox::from_id_salt("settings_pandoc_format")
                            .selected_text(current.label)
                            .width(230.0)
                            .show_ui(ui, |ui| {
                                let mut last_group = None;
                                for f in crate::pandoc::FORMATS {
                                    if last_group != Some(f.group) {
                                        if last_group.is_some() {
                                            ui.separator();
                                        }
                                        ui.label(RichText::new(f.group.label()).small().strong());
                                        last_group = Some(f.group);
                                    }
                                    if ui.selectable_label(f.id == current.id, f.label).clicked() {
                                        cfg.pandoc_format = f.id.to_string();
                                        picked = true;
                                    }
                                }
                            });
                        picked
                    },
                );
                changed |= host_row(
                    ui,
                    "Pandoc 可执行文件路径",
                    &mut cfg.pandoc_path,
                    260.0,
                    "留空：优先用内置 Pandoc",
                    false,
                );
                changed |= host_row(
                    ui,
                    "Pandoc 额外参数",
                    &mut cfg.pandoc_extra_args,
                    260.0,
                    "如 --pdf-engine=xelatex",
                    false,
                );
                changed |= host_row(
                    ui,
                    "PDF 打印浏览器路径",
                    &mut cfg.pdf_browser_path,
                    260.0,
                    "留空自动检测 Chrome / Edge / Chromium",
                    false,
                );
                if let Some(f) = crate::pandoc::format_by_id(&cfg.pandoc_format) {
                    if !f.hint.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new(f.hint).small().color(theme.dim));
                    }
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "PDF 由工具页「PDF 导出」直接生成：自包含 HTML 经浏览器无头打印，无需手动操作。",
                    )
                    .small(),
                );
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests;
