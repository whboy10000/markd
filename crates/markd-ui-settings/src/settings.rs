//! Author: aurelianus <aurelianus@126.com>

//! 设置窗口：左侧「搜索 + 分组导航」，右侧该页的设置项，WorkBuddy 风格左右分栏。
//! 窗口本身是独立的系统窗口（副视口），能拖出主窗口、用系统标题栏和边角缩放。

use crate::theme::{
    DEFAULT_HEADING_SPACE_AFTER, DEFAULT_HEADING_SPACE_BEFORE, HEADING_CJK_FONTS,
    HEADING_LATIN_FONTS, HeadingAlign, HeadingStyle, ListStyle, ParagraphStyle, QuoteStyle, Theme,
    ThemeColor, ThemeKind, default_heading_styles, default_list_style, default_paragraph_style,
    default_quote_style, heading_family_name,
};
use crate::workspace::{Config, ImageInsertMode, Language, OutlineMode, TableBorderStyle};
use egui::{Color32, RichText};
use markd_acp::cloud_completion::{self, CloudProviderPreset};
use markd_acp::local_completion::{self, LocalModelInfo};
use markd_acp::registry::{RegistryAgent, RegistryStatus};
use markd_acp::{AcpConfig, PermissionMode, default_config_path};
use markd_core::inline_code::{
    InlineCodeBorder, InlineCodeCustom, InlineCodePreset, InlineCodeStyle,
};
use markd_platform::file_assoc::{self, AssociationReport};
use markd_ui_code::inline_code::{paint_preview_chip, preview_chip_size};

/// 右侧内容区的一页，同时也是左侧导航里的一项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// 个人资料：由左侧用户卡片进入，不列在分组导航和搜索索引里。
    Profile,
    General,
    Appearance,
    Heading,
    Paragraph,
    Quote,
    List,
    /// 字体库：按需下载开源字体。
    Fonts,
    Shortcuts,
    Personalize,
    Editor,
    Table,
    Advanced,
    Files,
    Images,
    Markdown,
    Export,
    /// 智能体：默认智能体、权限、已安装与可安装（官方注册表）。
    Agents,
    /// 续写：云端 API、ACP 兜底、本地 Ollama 与自动补全开关。
    Completion,
    /// 云盘：同步开关、自定义云盘提供方与官方云盘设置。
    Cloud,
}

/// 导航分组。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    General,
    Features,
    Content,
    Agents,
    Cloud,
}

const GROUPS: [Group; 5] = [
    Group::General,
    Group::Features,
    Group::Content,
    Group::Agents,
    Group::Cloud,
];

impl Group {
    fn title(self) -> &'static str {
        match self {
            Group::General => "通用",
            Group::Features => "功能",
            Group::Content => "内容",
            Group::Agents => "智能体",
            Group::Cloud => "云盘",
        }
    }

    fn index(self) -> usize {
        match self {
            Group::General => 0,
            Group::Features => 1,
            Group::Content => 2,
            Group::Agents => 3,
            Group::Cloud => 4,
        }
    }
}

const PAGES: [Page; 19] = [
    Page::General,
    Page::Appearance,
    Page::Shortcuts,
    Page::Personalize,
    Page::Editor,
    Page::Table,
    Page::Advanced,
    Page::Heading,
    Page::Paragraph,
    Page::Quote,
    Page::List,
    Page::Fonts,
    Page::Files,
    Page::Images,
    Page::Markdown,
    Page::Export,
    Page::Agents,
    Page::Completion,
    Page::Cloud,
];

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Profile => "个人资料",
            Page::General => "常规",
            Page::Appearance => "外观",
            Page::Heading => "标题",
            Page::Paragraph => "段落",
            Page::Quote => "引用",
            Page::List => "列表",
            Page::Fonts => "字体库",
            Page::Shortcuts => "快捷键",
            Page::Personalize => "个性化",
            Page::Editor => "编辑器",
            Page::Table => "表格",
            Page::Advanced => "高级",
            Page::Files => "文件",
            Page::Images => "图像",
            Page::Markdown => "Markdown",
            Page::Export => "导出",
            Page::Agents => "智能体",
            Page::Completion => "续写",
            Page::Cloud => "云盘",
        }
    }

    fn group(self) -> Group {
        match self {
            Page::Profile => Group::General,
            Page::General | Page::Appearance | Page::Shortcuts => Group::General,
            Page::Personalize | Page::Editor | Page::Table | Page::Advanced => Group::Features,
            Page::Heading
            | Page::Paragraph
            | Page::Quote
            | Page::List
            | Page::Fonts
            | Page::Files
            | Page::Images
            | Page::Markdown
            | Page::Export => Group::Content,
            Page::Agents | Page::Completion => Group::Agents,
            Page::Cloud => Group::Cloud,
        }
    }

    /// 左侧导航的图标 key（单色 UI 图标，绘制时 tint 成主题色）。
    fn icon_key(self) -> &'static str {
        match self {
            Page::Profile => "ui:settings-personalize",
            Page::General => "ui:settings-general",
            Page::Appearance => "ui:settings-appearance",
            Page::Heading => "ui:settings-heading",
            Page::Paragraph => "ui:settings-paragraph",
            Page::Quote => "ui:settings-quote",
            Page::List => "ui:settings-list",
            // 仓库里没有 settings-fonts.svg，复用外观页图标（与 Profile 复用 personalize 同理）。
            Page::Fonts => "ui:settings-appearance",
            Page::Shortcuts => "ui:settings-shortcuts",
            Page::Personalize => "ui:settings-personalize",
            Page::Editor => "ui:settings-editor",
            Page::Table => "ui:settings-table",
            Page::Advanced => "ui:settings-advanced",
            Page::Files => "ui:settings-files",
            Page::Images => "ui:settings-images",
            Page::Markdown => "ui:settings-markdown",
            Page::Export => "ui:settings-export",
            Page::Agents => "ui:settings-advanced",
            Page::Completion => "ui:settings-editor",
            Page::Cloud => "ui:settings-files",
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
        "默认打开应用",
        "文件关联 默认应用 默认打开 md markdown 双击 打开方式",
        Page::General,
    ),
    (
        "IPv6 网络支持",
        "ipv6 双栈 网络 协议 状态 检测 支持 IPv6 ipv4",
        Page::General,
    ),
    (
        "IPv6 检测地址",
        "ipv6 探测 地址 自检 节点 dns",
        Page::General,
    ),
    (
        "主题",
        "浅色 深色 跟随系统 夜间 dark light",
        Page::Appearance,
    ),
    (
        "标题",
        "标题样式 中文字体 英文字体 字体大小 字号 对齐 加粗 下划线 重置",
        Page::Heading,
    ),
    (
        "首行缩进",
        "段落 普通正文 中文字体 英文字体 字体大小 字号 行间距 段落间距 对齐 加粗 下划线 斜体",
        Page::Paragraph,
    ),
    (
        "引用竖线颜色",
        "引用 blockquote 左侧 竖线 图标 颜色 紫色 自定义",
        Page::Quote,
    ),
    (
        "引用竖线粗细",
        "引用 blockquote 左侧 线条 粗细 宽度 px",
        Page::Quote,
    ),
    (
        "引用背景强度",
        "引用 blockquote 背景 底色 透明度 强度",
        Page::Quote,
    ),
    (
        "引用圆角",
        "引用 blockquote 圆角 右侧 圆角半径",
        Page::Quote,
    ),
    (
        "列表标记大小",
        "列表 标记 符号 编号 项目符号 圆点 大小 尺寸 缩放 百分比",
        Page::List,
    ),
    (
        "列表标记颜色",
        "列表 标记 符号 编号 项目符号 圆点 颜色 黑色 主题色 自定义",
        Page::List,
    ),
    ("界面缩放", "放大 缩小 比例 字号整体", Page::Personalize),
    ("文件栏宽度", "侧栏宽度 文件树 宽度", Page::Personalize),
    ("大纲宽度", "大纲 标题 宽度 侧栏", Page::Personalize),
    ("显示侧栏标签栏", "侧栏 标签", Page::Personalize),
    ("显示工作区栏", "工作区 顶栏", Page::Personalize),
    ("显示格式工具条", "工具条 按钮", Page::Personalize),
    (
        "显示右下角跳转按钮",
        "右下角 回到开头 前往结尾 悬浮按钮 悬浮跳转 自动切换 隐藏",
        Page::Personalize,
    ),
    ("字体大小（正文）", "字号 font 文字大小", Page::Editor),
    (
        "下划线颜色",
        "下划线 底线 underline 颜色 工具栏 U",
        Page::Editor,
    ),
    ("源码模式行距", "行高 行间距 leading", Page::Editor),
    (
        "源码模式自动换行",
        "源码 自动换行 折行 wrap 横滚",
        Page::Editor,
    ),
    ("Tab 宽度", "缩进 制表位", Page::Editor),
    ("输入括号/引号时自动补全", "自动配对 括号", Page::Editor),
    ("显示行号栏", "行号 源码", Page::Editor),
    (
        "代码自动换行",
        "代码 块 代码组 换行 折行 wrap 滚动",
        Page::Editor,
    ),
    (
        "表格快捷工具条",
        "表格 工具条 快捷操作 齿轮 开关",
        Page::Table,
    ),
    (
        "单元格 Tab 导航",
        "表格 单元格 tab 导航 下一格",
        Page::Table,
    ),
    ("斑马纹", "表格 斑马纹 隔行 底色 条纹 zebra", Page::Table),
    (
        "行内代码",
        "行内 代码 芯片 chip 样式 颜色 圆角 边框 字重 配比 默认",
        Page::Advanced,
    ),
    ("默认样式", "行内代码 预设 主题 样式 preset", Page::Advanced),
    ("文字颜色", "行内代码 前景色 字色 颜色", Page::Advanced),
    ("背景色", "行内代码 底色 背景 透明", Page::Advanced),
    ("边框", "行内代码 描边 实线 虚线 无边框", Page::Advanced),
    ("圆角", "行内代码 胶囊 圆角半径", Page::Advanced),
    ("字重", "行内代码 加粗 常规 粗细", Page::Advanced),
    ("代码块", "代码 块 背景 阴影 高级", Page::Advanced),
    ("代码块背景色", "代码 块 背景 颜色 底色", Page::Advanced),
    ("代码块阴影", "代码 块 阴影 投影 大小", Page::Advanced),
    (
        "敏感信息遮蔽",
        "敏感 密钥 token 遮蔽 脱敏 打码 代码块",
        Page::Editor,
    ),
    ("代码组", "代码组 分组 高级", Page::Advanced),
    (
        "行内代码字体",
        "行内代码 字体 等宽 反引号 芯片",
        Page::Advanced,
    ),
    ("代码块字体", "代码块 字体 等宽", Page::Advanced),
    ("代码组字体", "代码组 字体 等宽", Page::Advanced),
    (
        "恢复默认代码字体",
        "代码 字体 恢复默认 重置 JetBrains Mono",
        Page::Advanced,
    ),
    (
        "表格框线",
        "表格 边框 框线 行线 列线 外框 border",
        Page::Table,
    ),
    (
        "智能列宽",
        "表格 列宽 宽度 自适应 内容宽度 智能",
        Page::Table,
    ),
    ("冻结表头", "表格 表头 冻结 吸顶 滚动 sticky", Page::Table),
    (
        "折叠时保留预览",
        "表格 折叠 展开 预览 部分显示 前10行 隐藏行 折叠按钮",
        Page::Table,
    ),
    (
        "折叠时显示行数",
        "表格 折叠行数 前几行 显示行数 预览行数 10行",
        Page::Table,
    ),
    ("自动保存", "保存 定时", Page::Editor),
    ("自动保存间隔", "秒 时间", Page::Editor),
    ("自动备份间隔", "备份 恢复 自动 分钟 定时", Page::Editor),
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
    (
        "jsDelivr 加速访问",
        "github 图床 cdn 加速 jsdelivr 国内 访问速度",
        Page::Images,
    ),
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
        "阿里巴巴普惠体 3.0",
        "字体 普惠体 正文 下载 安装",
        Page::Fonts,
    ),
    (
        "JetBrains Mono",
        "字体 代码 等宽 jetbrains mono 下载 安装",
        Page::Fonts,
    ),
    (
        "思源黑体",
        "字体 思源黑体 source han sans 下载 开源 OFL",
        Page::Fonts,
    ),
    (
        "Noto Sans SC",
        "字体 noto sans sc 下载 开源 OFL",
        Page::Fonts,
    ),
    ("Inter", "字体 inter 英文 下载 开源 OFL", Page::Fonts),
    (
        "Fira Code",
        "字体 fira code 等宽 代码 下载 开源 OFL",
        Page::Fonts,
    ),
    (
        "默认智能体",
        "智能体 agent 默认 ACP opencode copilot codebuddy qoder",
        Page::Agents,
    ),
    (
        "权限",
        "智能体 权限 请求批准 替我批准 完全访问 各智能体自己的设置 ACP",
        Page::Agents,
    ),
    (
        "已安装",
        "智能体 已装 安装 检测 启用 禁用 刷新 ACP",
        Page::Agents,
    ),
    (
        "可安装",
        "智能体 可安装 安装 引导 ACP 注册表 官方",
        Page::Agents,
    ),
    (
        "云端 API 补全（极速）",
        "续写 补全 自动补全 AI API Key 模型 云端 流式 服务商 平台 阿里百炼 火山引擎 方舟 豆包 智谱 DeepSeek Kimi 千帆 文心 混元 MiniMax",
        Page::Completion,
    ),
    (
        "云端模型（ACP·质量兜底）",
        "续写 补全 自动补全 智能体 ACP 质量 兜底",
        Page::Completion,
    ),
    (
        "续写底层模型",
        "续写 补全 自动补全 智能体 codebuddy 自定义",
        Page::Completion,
    ),
    (
        "自动补全",
        "续写 补全 幽灵文字 tab 上下文",
        Page::Completion,
    ),
    (
        "下一个编辑建议",
        "续写 补全 下一个 编辑 建议 tab",
        Page::Completion,
    ),
    (
        "本地补全模型",
        "续写 补全 本地 ollama 小模型 qwen",
        Page::Completion,
    ),
    (
        "云盘",
        "云盘 云同步 同步 秒开 官方云盘 Markd 云盘 NAS 云服务器 S3 WebDAV SFTP 本地目录 提供方 当前云盘",
        Page::Cloud,
    ),
    (
        "云盘提供方（自定义云盘）",
        "云盘 提供方 云盘提供方 添加 测试连接 初始化用户目录 云目录 凭证 冲突 缓存 流量策略",
        Page::Cloud,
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
    ("Cmd/Ctrl + Shift + N", "展开 / 收起导航窗格（大纲侧栏）"),
    (
        "Cmd/Ctrl + Shift + T",
        "折叠正文 / 展开正文（整篇只显示标题）",
    ),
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
    /// 参考页 `--pill-line`：胶囊控件（分段选择、数字步进器）的外描边。
    pill_line: Color32,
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
            pill_line: rgba(255, 255, 255, 26),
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
            pill_line: rgba(20, 30, 60, 23),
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

/// 底部操作条主按钮：紧凑胶囊（高由 `SETTINGS_FOOTER_BTN_H` 统一控制），
/// 与左侧「恢复默认」保持同一水平中线。
fn footer_primary_button(ui: &mut egui::Ui, theme: &Theme, label: &str) -> egui::Response {
    let pal = settings_palette(theme);
    // 不使用 egui 默认 13pt：设置窗口整体放大过字号，这里沿用偏大一档的 13.5pt。
    let font = egui::FontId::proportional(13.5);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x;
    let width = (text_w + 30.0).max(72.0);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(width, SETTINGS_FOOTER_BTN_H),
        egui::Sense::click(),
    );
    let hovered = resp.hovered();
    if hovered {
        ui.painter().add(
            egui::epaint::RectShape::filled(
                rect.expand(1.0),
                egui::CornerRadius::same(10),
                pal.primary.gamma_multiply(0.24),
            )
            .with_blur_width(7.0),
        );
    }
    let base = if resp.is_pointer_button_down_on() {
        pal.primary.gamma_multiply(0.9)
    } else {
        pal.primary
    };
    paint_gradient_rounded(ui.painter(), rect, 9.0, base, pal.primary2);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        Color32::WHITE,
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// 底部操作条次按钮（恢复默认）：与主按钮同高同圆角，中性描边 + 悬停紫色高亮。
fn footer_secondary_button(ui: &mut egui::Ui, theme: &Theme, label: &str) -> egui::Response {
    let pal = settings_palette(theme);
    let font = egui::FontId::proportional(12.5);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), pal.ink_soft)
        .size()
        .x;
    let width = (text_w + 28.0).max(74.0);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(width, SETTINGS_FOOTER_BTN_H),
        egui::Sense::click(),
    );
    let hovered = resp.hovered();
    let active = resp.is_pointer_button_down_on();
    let (bg, border, fg) = if active {
        (pal.pill, pal.primary, pal.primary)
    } else if hovered {
        (pal.hover_bg, pal.primary, pal.primary)
    } else {
        (pal.card, pal.line_strong, pal.ink_soft)
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(9), bg);
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(9),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), egui::Align2::CENTER_CENTER, label, font, fg);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn danger_color(pal: &SettingsPalette) -> Color32 {
    if pal.dark {
        Color32::from_rgb(248, 113, 113)
    } else {
        Color32::from_rgb(220, 38, 38)
    }
}

fn success_color(pal: &SettingsPalette) -> Color32 {
    if pal.dark {
        Color32::from_rgb(74, 222, 128)
    } else {
        Color32::from_rgb(22, 163, 74)
    }
}

/// 模拟头像的四套紫色系渐变（与 Markd 主题紫一致，不引入偏蓝的主色）。
fn avatar_gradient(pal: &SettingsPalette, variant: u8) -> (Color32, Color32) {
    match variant % 4 {
        0 => (pal.primary, pal.primary2),
        1 => (
            Color32::from_rgb(124, 94, 245),
            Color32::from_rgb(196, 113, 245),
        ),
        2 => (
            Color32::from_rgb(143, 92, 246),
            Color32::from_rgb(232, 121, 201),
        ),
        _ => (
            Color32::from_rgb(109, 88, 230),
            Color32::from_rgb(168, 139, 250),
        ),
    }
}

fn paint_user_avatar(
    painter: &egui::Painter,
    rect: egui::Rect,
    pal: &SettingsPalette,
    variant: u8,
    initial: &str,
) {
    let radius = rect.width().min(rect.height()) * 0.5;
    let (a, b) = avatar_gradient(pal, variant);
    // 外圈柔光，让头像在浅色 / 深色卡片上都有清晰边界。
    painter.circle_filled(rect.center(), radius + 1.5, mix_color(pal.card, b, 0.30));
    painter.rect_filled(rect, radius, a);
    if let Some(mesh) = rounded_gradient_mesh(rect, radius, a, b) {
        painter.add(egui::Shape::mesh(mesh));
    }
    // 左上角一道淡淡的玻璃高光，避免纯色圆盘显得太平。
    painter.circle_filled(
        rect.center() + egui::vec2(-radius * 0.26, -radius * 0.30),
        radius * 0.36,
        Color32::from_rgba_unmultiplied(255, 255, 255, 26),
    );
    let font = egui::FontId::new(radius * 0.84, egui::FontFamily::Name("markd-bold".into()));
    let galley = painter.layout_no_wrap(initial.to_owned(), font, Color32::WHITE);
    let pos = rect.center() - galley.size() * 0.5;
    painter.galley(pos, galley, Color32::WHITE);
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let n = s.chars().count();
    if n <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// 搜索框下方的用户卡片：头像 + 昵称 + 账号，点击进入「个人资料」页。
fn user_card(
    ui: &mut egui::Ui,
    pal: &SettingsPalette,
    profile: &MockProfile,
    selected: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 58.0), egui::Sense::click());
    let hovered = resp.hovered();
    if selected {
        ui.painter().rect_filled(rect, 12.0, pal.pill);
        ui.painter().rect_stroke(
            rect,
            12.0,
            egui::Stroke::new(1.0, mix_color(pal.card, pal.primary, 0.42)),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        ui.painter().rect_filled(rect, 12.0, pal.pill);
    }
    let avatar_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 28.0, rect.center().y),
        egui::vec2(36.0, 36.0),
    );
    paint_user_avatar(
        ui.painter(),
        avatar_rect,
        pal,
        profile.avatar_variant,
        &profile_initial(&profile.nickname),
    );
    let text_x = rect.left() + 54.0;
    let name = truncate_label(profile.nickname.trim(), 13);
    let name_color = if selected || hovered {
        pal.ink
    } else {
        pal.ink_soft
    };
    ui.painter().text(
        egui::pos2(text_x, rect.center().y - 8.5),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::new(14.0, egui::FontFamily::Name("markd-bold".into())),
        name_color,
    );
    ui.painter().text(
        egui::pos2(text_x, rect.center().y + 10.0),
        egui::Align2::LEFT_CENTER,
        format!("账号 · {}", truncate_label(&profile.account, 16)),
        egui::FontId::proportional(11.0),
        pal.muted,
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// 个人资料页的单行输入框：圆角描边盒子，聚焦时换成主题紫色，可带校验对勾。
fn profile_text_field(
    ui: &mut egui::Ui,
    pal: &SettingsPalette,
    id: egui::Id,
    value: &mut String,
    hint: &str,
    invalid: bool,
    show_tick: bool,
) -> egui::Response {
    let focused = ui.memory(|m| m.has_focus(id));
    let border = if invalid {
        danger_color(pal)
    } else if focused {
        pal.primary
    } else {
        pal.line_strong
    };
    let fill = if pal.dark {
        Color32::from_rgb(15, 20, 36)
    } else {
        Color32::WHITE
    };
    let frame = egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(12, 8));
    frame
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let tick_w = if show_tick { 20.0 } else { 0.0 };
                let tw = (ui.available_width() - tick_w).max(60.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(value)
                        .id(id)
                        .hint_text(hint)
                        .frame(egui::Frame::new())
                        .margin(egui::Margin::symmetric(0, 2))
                        .desired_width(tw)
                        .font(egui::FontId::proportional(14.0))
                        .text_color(pal.ink),
                );
                if show_tick {
                    let (tick_rect, _) =
                        ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                    paint_tick(ui.painter(), tick_rect.center(), success_color(pal));
                }
                resp
            })
            .inner
        })
        .inner
}

/// 个人资料页底部的大号渐变主按钮（对齐参考页蓝色通栏按钮，这里用 Markd 紫色渐变）。
fn profile_primary_button(
    ui: &mut egui::Ui,
    pal: &SettingsPalette,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 44.0), egui::Sense::click());
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.painter().add(
            egui::epaint::RectShape::filled(
                rect.expand(1.0),
                egui::CornerRadius::same(13),
                pal.primary.gamma_multiply(0.28),
            )
            .with_blur_width(10.0),
        );
    }
    let (c1, c2) = if enabled {
        if resp.is_pointer_button_down_on() {
            (
                pal.primary.gamma_multiply(0.92),
                pal.primary2.gamma_multiply(0.92),
            )
        } else {
            (pal.primary, pal.primary2)
        }
    } else {
        (
            mix_color(pal.card, pal.muted, 0.34),
            mix_color(pal.card, pal.muted, 0.26),
        )
    };
    paint_gradient_rounded(ui.painter(), rect, 12.0, c1, c2);
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::FontId::new(15.0, egui::FontFamily::Name("markd-bold".into())),
        Color32::WHITE,
    );
    ui.painter().galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        if enabled { Color32::WHITE } else { pal.muted },
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// 下划线默认颜色的预设色板（对齐参考页 `UNDERLINE_PRESETS`）。
const UNDERLINE_PRESETS: [&str; 7] = [
    "#111827", "#ef4444", "#f59e0b", "#22c55e", "#3b82f6", "#8b5cf6", "#ec4899",
];

fn color_from_hex(hex: &str) -> Color32 {
    let [r, g, b] = markd_core::ast::parse_hex_rgb(hex).unwrap_or([0x11, 0x18, 0x27]);
    Color32::from_rgb(r, g, b)
}

/// 「下划线颜色」控件：7 个预设圆形色块 + 一个虚线加号圆（自定义取色）。
/// 选中态 = 外圈 2px 留白 + 2px 主题色环；悬停放大 1.14（0.18s 过渡）；
/// 自定义色通过浮动取色面板选择，改动即写回 `value` 并同步预览。
fn underline_color_control(ui: &mut egui::Ui, theme: &Theme, value: &mut String) -> bool {
    let pal = settings_palette(theme);
    let cur = markd_core::ast::normalize_hex_color(value)
        .unwrap_or_else(|| UNDERLINE_PRESETS[0].to_string());
    let mut changed = false;
    const SLOT: f32 = 26.0;
    let mut custom_resp: Option<egui::Response> = None;
    let in_preset = UNDERLINE_PRESETS
        .iter()
        .any(|h| cur.eq_ignore_ascii_case(h));

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for &hex in &UNDERLINE_PRESETS {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(SLOT, SLOT), egui::Sense::click());
            let hovered = resp.hovered();
            let t = ui.ctx().animate_bool_with_time(
                egui::Id::unique(("underline_swatch", hex)),
                hovered,
                0.18,
            );
            let scale = 1.0 + 0.14 * t;
            let c = rect.center();
            let p = ui.painter();
            if t > 0.01 {
                // 悬停柔光：0 0 0 4px primary @ 18%
                p.circle_filled(
                    c,
                    12.0 * scale + 3.0 * t,
                    pal.primary.gamma_multiply(0.18 * t),
                );
            }
            let on = cur.eq_ignore_ascii_case(hex);
            // 22px 色块：2px 卡片色描边包着 18px 实心圆，最外 1px 细描边。
            p.circle_filled(c, 11.0 * scale, pal.card);
            p.circle_filled(c, 9.0 * scale, color_from_hex(hex));
            p.circle_stroke(c, 11.5 * scale, egui::Stroke::new(1.0, pal.line_strong));
            if on {
                // 选中环：留白 2px + 2px 主题色环（box-shadow 0 0 0 2px card, 0 0 0 4px primary）。
                p.circle_stroke(c, 14.0 * scale, egui::Stroke::new(2.0, pal.primary));
            }
            if resp.clicked() {
                *value = hex.to_string();
                changed = true;
            }
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }

        // 自定义颜色：虚线圆 + 加号；已选自定义色时圆内填该色并套选中环。
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(SLOT, SLOT), egui::Sense::click());
        custom_resp = Some(resp.clone());
        let hovered = resp.hovered();
        let t = ui.ctx().animate_bool_with_time(
            egui::Id::unique("underline_swatch_custom"),
            hovered,
            0.18,
        );
        let scale = 1.0 + 0.14 * t;
        let c = rect.center();
        let p = ui.painter();
        let custom_on = !in_preset && !cur.is_empty();
        let line_col = if custom_on {
            pal.primary
        } else {
            mix_color(pal.line_strong, pal.primary, t)
        };
        if custom_on {
            p.circle_filled(c, 11.0 * scale, pal.card);
            p.circle_filled(c, 9.0 * scale, color_from_hex(&cur));
            p.circle_stroke(c, 11.5 * scale, egui::Stroke::new(1.0, pal.line_strong));
            p.circle_stroke(c, 14.0 * scale, egui::Stroke::new(2.0, pal.primary));
        } else {
            p.circle_filled(c, 11.0 * scale, pal.card);
            // 虚线圆：把圆周切成 18 段短弧交替描边。
            let r = 11.0 * scale;
            let n = 18usize;
            for k in 0..n {
                let a0 = k as f32 / n as f32 * std::f32::consts::TAU;
                let a1 = a0 + std::f32::consts::TAU / n as f32 * 0.55;
                let steps = 4usize;
                let mut pts = Vec::with_capacity(steps + 1);
                for j in 0..=steps {
                    let a = a0 + (a1 - a0) * j as f32 / steps as f32;
                    pts.push(egui::pos2(c.x + a.cos() * r, c.y + a.sin() * r));
                }
                p.add(egui::Shape::line(pts, egui::Stroke::new(1.2, line_col)));
            }
        }
        // 加号
        let plus_col = if custom_on {
            Color32::WHITE
        } else {
            mix_color(pal.muted, pal.primary, t)
        };
        let half = 4.2 * scale;
        let sw = egui::Stroke::new(1.6, plus_col);
        p.line_segment(
            [egui::pos2(c.x - half, c.y), egui::pos2(c.x + half, c.y)],
            sw,
        );
        p.line_segment(
            [egui::pos2(c.x, c.y - half), egui::pos2(c.x, c.y + half)],
            sw,
        );
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    });

    if let Some(resp) = custom_resp {
        let open_id = egui::Id::unique("underline_custom_open");
        let mut open = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
        if resp.clicked() {
            open = !open;
        }
        let mut rgb = [
            color_from_hex(&cur).r(),
            color_from_hex(&cur).g(),
            color_from_hex(&cur).b(),
        ];
        let out = markd_ui_color_picker::popup(
            &resp,
            &mut open,
            ("settings_picker", "underline_color"),
            theme,
            &mut rgb,
        );
        ui.ctx().data_mut(|d| d.insert_temp(open_id, open));
        if out.changed {
            *value = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
            changed = true;
        }
    }
    changed
}

/// 引用竖线 / 图标颜色的预设色板：首项为默认紫色（对齐参考页 primary）。
const QUOTE_BAR_PRESETS: [[u8; 3]; 8] = [
    [99, 102, 241],
    [139, 92, 246],
    [168, 85, 247],
    [59, 130, 246],
    [20, 184, 166],
    [245, 158, 11],
    [236, 72, 153],
    [100, 116, 139],
];

fn default_quote_bar_rgb(theme: &Theme) -> [u8; 3] {
    if theme.kind.is_dark() {
        [139, 147, 255]
    } else {
        [99, 102, 241]
    }
}

fn quote_rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// 列表标记颜色的预设色板：首项纯黑，其余为常用中性色与主题色；
/// 未选择固定颜色时跟随参考网页的分级主题色。
const LIST_MARKER_PRESETS: [[u8; 3]; 8] = [
    [0, 0, 0],
    [71, 85, 105],
    [99, 102, 241],
    [59, 130, 246],
    [20, 184, 166],
    [245, 158, 11],
    [236, 72, 153],
    [139, 92, 246],
];

/// 通用预设色板控件：8 个预设圆点 + 一个自定义取色圆点。
/// 悬停放大、选中双环、自定义颜色用浮动取色面板；`value == None` 表示跟随默认色。
fn preset_color_control(
    ui: &mut egui::Ui,
    theme: &Theme,
    value: &mut Option<[u8; 3]>,
    default: [u8; 3],
    presets: &[[u8; 3]],
    id: &'static str,
) -> bool {
    let pal = settings_palette(theme);
    let cur = value.unwrap_or(default);
    let mut changed = false;
    const SLOT: f32 = 24.0;
    let mut custom_resp: Option<egui::Response> = None;
    let in_preset = presets.contains(&cur);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for &rgb in presets {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(SLOT, SLOT), egui::Sense::click());
            let hovered = resp.hovered();
            let t = ui.ctx().animate_bool_with_time(
                egui::Id::unique((id, "swatch", rgb)),
                hovered,
                0.18,
            );
            let scale = 1.0 + 0.14 * t;
            let c = rect.center();
            let p = ui.painter();
            if t > 0.01 {
                p.circle_filled(
                    c,
                    11.0 * scale + 3.0 * t,
                    pal.primary.gamma_multiply(0.18 * t),
                );
            }
            let on = cur == rgb && value.is_some();
            p.circle_filled(c, 10.5 * scale, pal.card);
            p.circle_filled(c, 8.5 * scale, quote_rgb(rgb));
            p.circle_stroke(c, 11.0 * scale, egui::Stroke::new(1.0, pal.line_strong));
            if on {
                p.circle_stroke(c, 13.5 * scale, egui::Stroke::new(2.0, pal.primary));
            }
            if resp.clicked() {
                *value = Some(rgb);
                changed = true;
            }
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }

        let (rect, resp) = ui.allocate_exact_size(egui::vec2(SLOT, SLOT), egui::Sense::click());
        custom_resp = Some(resp.clone());
        let hovered = resp.hovered();
        let t =
            ui.ctx()
                .animate_bool_with_time(egui::Id::unique((id, "swatch_custom")), hovered, 0.18);
        let scale = 1.0 + 0.14 * t;
        let c = rect.center();
        let p = ui.painter();
        let custom_on = !in_preset && value.is_some();
        let line_col = if custom_on {
            pal.primary
        } else {
            mix_color(pal.line_strong, pal.primary, t)
        };
        p.circle_filled(c, 10.5 * scale, pal.card);
        if custom_on {
            p.circle_filled(c, 8.5 * scale, quote_rgb(cur));
            p.circle_stroke(c, 11.0 * scale, egui::Stroke::new(1.0, pal.line_strong));
            p.circle_stroke(c, 13.5 * scale, egui::Stroke::new(2.0, pal.primary));
        } else {
            let r = 10.5 * scale;
            let n = 18usize;
            for k in 0..n {
                let a0 = k as f32 / n as f32 * std::f32::consts::TAU;
                let a1 = a0 + std::f32::consts::TAU / n as f32 * 0.55;
                let steps = 4usize;
                let mut pts = Vec::with_capacity(steps + 1);
                for j in 0..=steps {
                    let a = a0 + (a1 - a0) * j as f32 / steps as f32;
                    pts.push(egui::pos2(c.x + a.cos() * r, c.y + a.sin() * r));
                }
                p.add(egui::Shape::line(pts, egui::Stroke::new(1.2, line_col)));
            }
        }
        let plus_col = if custom_on {
            Color32::WHITE
        } else {
            mix_color(pal.muted, pal.primary, t)
        };
        let half = 4.0 * scale;
        let sw = egui::Stroke::new(1.6, plus_col);
        p.line_segment(
            [egui::pos2(c.x - half, c.y), egui::pos2(c.x + half, c.y)],
            sw,
        );
        p.line_segment(
            [egui::pos2(c.x, c.y - half), egui::pos2(c.x, c.y + half)],
            sw,
        );
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    });

    if let Some(resp) = custom_resp {
        let open_id = egui::Id::unique((id, "custom_open"));
        let mut open = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
        if resp.clicked() {
            open = !open;
        }
        let mut rgb = cur;
        let out = markd_ui_color_picker::popup(
            &resp,
            &mut open,
            ("settings_picker", id),
            theme,
            &mut rgb,
        );
        ui.ctx().data_mut(|d| d.insert_temp(open_id, open));
        if out.changed {
            *value = Some(rgb);
            changed = true;
        }
    }
    changed
}

/// 「引用竖线颜色」控件：沿用引用主题的 8 个预设圆点 + 自定义取色。
fn quote_bar_color_control(ui: &mut egui::Ui, theme: &Theme, value: &mut Option<[u8; 3]>) -> bool {
    preset_color_control(
        ui,
        theme,
        value,
        default_quote_bar_rgb(theme),
        &QUOTE_BAR_PRESETS,
        "quote_bar",
    )
}

/// 「列表标记颜色」控件：预设色板 + 自定义取色 +「跟随主题」。
/// `None` 表示跟随参考网页的紫/浅紫分级配色，`Some` 为统一覆盖色。
fn list_marker_color_control(
    ui: &mut egui::Ui,
    theme: &Theme,
    value: &mut Option<[u8; 3]>,
) -> bool {
    let pal = settings_palette(theme);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let mut opt = *value;
        if preset_color_control(
            ui,
            theme,
            &mut opt,
            LIST_MARKER_PRESETS[0],
            &LIST_MARKER_PRESETS,
            "list_marker",
        ) {
            *value = opt;
            changed = true;
        }
        let theme_on = value.is_none();
        let resp = ui.allocate_exact_size(egui::vec2(58.0, 24.0), egui::Sense::click());
        let (r, resp) = resp;
        let hovered = resp.hovered();
        let fill = if theme_on {
            pal.primary.gamma_multiply(0.14)
        } else if hovered {
            pal.hover_bg
        } else {
            pal.card
        };
        let text_col = if theme_on { pal.primary } else { pal.muted };
        ui.painter().rect(
            r,
            7.0,
            fill,
            egui::Stroke::new(1.0, if theme_on { pal.primary } else { pal.line }),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            "跟随主题",
            egui::FontId::proportional(11.5),
            text_col,
        );
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !theme_on {
            *value = None;
            changed = true;
        }
    });
    changed
}

/// 计算步进器整体宽度（两个 30px 方按钮 + 56px 数值框 + 单位）。
fn stepper_control_width(ui: &egui::Ui, pal: &SettingsPalette, unit: &str) -> f32 {
    let unit_w = ui
        .painter()
        .layout_no_wrap(unit.to_owned(), egui::FontId::proportional(14.0), pal.muted)
        .size()
        .x;
    30.0 + 5.0 + 56.0 + 5.0 + 30.0 + 7.0 + unit_w
}

/// 圆角方框「− / 数值 / ＋」步进器，对齐参考页的加减设置样式。
/// 到达上下界时对应按钮自动置灰，不再接受点击。
fn settings_stepper(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    value: &mut f32,
    min: f32,
    max: f32,
    step: f32,
    unit: &str,
    decimals: usize,
) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let total_w = stepper_control_width(ui, &pal, unit);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total_w, 30.0), egui::Sense::hover());
    let cy = rect.center().y;

    let minus_rect = egui::Rect::from_min_size(rect.left_top(), egui::vec2(30.0, 30.0));
    let value_rect = egui::Rect::from_min_size(
        egui::pos2(minus_rect.right() + 5.0, rect.top()),
        egui::vec2(56.0, 30.0),
    );
    let plus_rect = egui::Rect::from_min_size(
        egui::pos2(value_rect.right() + 5.0, rect.top()),
        egui::vec2(30.0, 30.0),
    );
    let unit_left = plus_rect.right() + 7.0;

    // 控件底：浅色下是白底浅描边，深色下比卡片亮一层；和页面主卡片协调但不抢眼。
    let box_fill = if pal.dark {
        rgba(255, 255, 255, 10)
    } else {
        Color32::WHITE
    };
    let box_stroke = pal.pill_line;
    ui.painter()
        .add(egui::Shape::Rect(egui::epaint::RectShape::new(
            minus_rect,
            9.0,
            box_fill,
            egui::Stroke::new(1.0, box_stroke),
            egui::StrokeKind::Inside,
        )));
    ui.painter()
        .add(egui::Shape::Rect(egui::epaint::RectShape::new(
            value_rect,
            9.0,
            box_fill,
            egui::Stroke::new(1.0, box_stroke),
            egui::StrokeKind::Inside,
        )));

    let num_text = format!("{value:.decimals$}");
    let num_galley = ui.painter().layout_no_wrap(
        num_text,
        egui::FontId::new(14.0, egui::FontFamily::Name("markd-bold".into())),
        pal.ink,
    );
    ui.painter().galley(
        egui::pos2(
            value_rect.center().x - num_galley.size().x / 2.0,
            value_rect.center().y - num_galley.size().y / 2.0,
        ),
        num_galley,
        pal.ink,
    );

    let scale = 10_f32.powi(decimals as i32);
    let mut changed = false;
    for (which, brect, plus) in [("minus", minus_rect, false), ("plus", plus_rect, true)] {
        let enabled = if plus {
            *value < max - 0.5 / scale
        } else {
            *value > min + 0.5 / scale
        };
        let bid = id.with(which);
        let resp = ui.interact(brect, bid, egui::Sense::click());
        let hover_p =
            ctx.animate_bool_with_time(bid.with("hover"), resp.hovered() && enabled, 0.16);
        let press_p = ctx.animate_bool_with_time(
            bid.with("press"),
            resp.is_pointer_button_down_on() && enabled,
            0.09,
        );
        if resp.hovered() && enabled {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // 悬停时略微上浮并染一点主题色，按下则轻微缩小，反馈轻快。
        let brect = brect.shrink(1.5 * press_p);
        if hover_p > 0.01 {
            ui.painter().add(
                egui::epaint::RectShape::filled(
                    brect.translate(egui::vec2(0.0, 2.0)),
                    9.0,
                    rgba(
                        pal.primary.r(),
                        pal.primary.g(),
                        pal.primary.b(),
                        (30.0 * hover_p) as u8,
                    ),
                )
                .with_blur_width(6.0),
            );
        }
        let tint = (hover_p * 0.18 + press_p * 0.22).clamp(0.0, 0.4);
        let fill = if enabled {
            mix_color(box_fill, pal.primary, tint)
        } else {
            mix_color(box_fill, pal.line, 0.15)
        };
        let stroke_col = if enabled {
            mix_color(box_stroke, pal.primary, hover_p * 0.85 + press_p * 0.5)
        } else {
            box_stroke
        };
        ui.painter()
            .add(egui::Shape::Rect(egui::epaint::RectShape::new(
                brect,
                9.0,
                fill,
                egui::Stroke::new(1.0, stroke_col),
                egui::StrokeKind::Inside,
            )));
        let base_icon = if enabled { pal.ink_soft } else { pal.muted };
        let icon_col = mix_color(base_icon, pal.primary, hover_p);
        let icon_col = if enabled {
            icon_col
        } else {
            Color32::from_rgba_unmultiplied(icon_col.r(), icon_col.g(), icon_col.b(), 90)
        };
        let c = brect.center();
        let stroke = egui::Stroke::new(1.7, icon_col);
        let arm = 4.5;
        ui.painter().line_segment(
            [egui::pos2(c.x - arm, c.y), egui::pos2(c.x + arm, c.y)],
            stroke,
        );
        if plus {
            ui.painter().line_segment(
                [egui::pos2(c.x, c.y - arm), egui::pos2(c.x, c.y + arm)],
                stroke,
            );
        }
        if enabled && resp.clicked() {
            let delta = if plus { step } else { -step };
            let next = ((*value + delta) * scale).round() / scale;
            let next = next.clamp(min, max);
            if (next - *value).abs() > 0.0001 {
                *value = next;
                changed = true;
            }
        }
    }

    ui.painter().text(
        egui::pos2(unit_left, cy),
        egui::Align2::LEFT_CENTER,
        unit,
        egui::FontId::proportional(14.0),
        pal.muted,
    );
    changed
}

/// 设置分组卡片的底色（与段落/引用页分组卡片保持一致）。
fn setting_group_fill(pal: &SettingsPalette) -> Color32 {
    if pal.dark {
        rgba(255, 255, 255, 10)
    } else {
        Color32::from_rgb(244, 246, 252)
    }
}

thread_local! {
    /// 当前正在渲染的设置分组里，各行底部分隔线的绘制槽。
    /// 分组结束时把最后一条线换回 Noop，避免卡片底边上方再叠一条横线。
    static SETTING_GROUP_LINES: std::cell::RefCell<Vec<Vec<egui::layers::ShapeIdx>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// 把一组设置项收进同一张圆角卡片盒子（类似参考图的偏好设置分组）。
fn setting_group(
    ui: &mut egui::Ui,
    theme: &Theme,
    add: impl FnOnce(&mut egui::Ui) -> bool,
) -> bool {
    let pal = settings_palette(theme);
    SETTING_GROUP_LINES.with(|s| s.borrow_mut().push(Vec::new()));
    let out = egui::Frame::new()
        .fill(setting_group_fill(&pal))
        .stroke(egui::Stroke::new(1.0, pal.line))
        .corner_radius(14)
        .inner_margin(egui::Margin::symmetric(14, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui)
        })
        .inner;
    let lines = SETTING_GROUP_LINES
        .with(|s| s.borrow_mut().pop())
        .unwrap_or_default();
    if let Some(&last) = lines.last() {
        ui.painter().set(last, egui::Shape::Noop);
    }
    out
}

/// 续写页的小分组标题：云端极速 / ACP 兜底 / 本地补全。
fn completion_section_title(ui: &mut egui::Ui, theme: &Theme, title: &str, desc: &str) {
    let pal = settings_palette(theme);
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(RichText::new(title).size(13.5).strong().color(pal.ink));
        ui.label(RichText::new(desc).size(11.0).color(pal.muted));
    });
    ui.add_space(5.0);
}

/// 画一条设置行底部分隔线；在 `setting_group` 内登记，供分组结束时去掉最后一条。
fn setting_row_line(ui: &mut egui::Ui, x0: f32, x1: f32, y: f32, stroke: egui::Stroke) {
    let idx = ui.painter().add(egui::Shape::line_segment(
        [egui::pos2(x0, y), egui::pos2(x1, y)],
        stroke,
    ));
    SETTING_GROUP_LINES.with(|s| {
        if let Some(top) = s.borrow_mut().last_mut() {
            top.push(idx);
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingIcon {
    Globe,
    Palette,
    Panel,
    Type,
    Ruler,
    Image,
    Table,
    Code,
    Export,
    Save,
    Shield,
    Sliders,
    List,
}

fn setting_icon_for(title: &str) -> SettingIcon {
    let has = |k: &str| title.contains(k);
    if has("列表") {
        SettingIcon::List
    } else if has("语言") {
        SettingIcon::Globe
    } else if has("主题") || has("强调色") || has("颜色") || has("外观") {
        SettingIcon::Palette
    } else if has("导航") || has("侧栏") || has("工作区") || has("宽度") {
        SettingIcon::Panel
    } else if has("字体") || has("字号") || has("缩放") || has("Tab") {
        SettingIcon::Type
    } else if has("行距") || has("行高") || has("间距") || has("缩进") {
        SettingIcon::Ruler
    } else if has("图片") || has("图床") || has("资源目录") {
        SettingIcon::Image
    } else if has("表格") || has("斑马") || has("框线") || has("列宽") || has("表头") || has("折叠")
    {
        SettingIcon::Table
    } else if has("语法")
        || has("数学")
        || has("公式")
        || has("Mermaid")
        || has("目录")
        || has("脚注")
        || has("代码")
        || has("Pandoc")
    {
        SettingIcon::Code
    } else if has("导出") || has("PDF") || has("打印") {
        SettingIcon::Export
    } else if has("保存") || has("启动") || has("恢复") || has("间隔") {
        SettingIcon::Save
    } else if has("确认") || has("退出") || has("加密") || has("安全") {
        SettingIcon::Shield
    } else {
        SettingIcon::Sliders
    }
}

/// 左侧彩色圆角图标块，对齐参考图设置列表的图标徽标。
fn paint_setting_icon(ui: &egui::Ui, theme: &Theme, rect: egui::Rect, title: &str) {
    let pal = settings_palette(theme);
    let kind = setting_icon_for(title);
    let (c1, c2): (Color32, Color32) = match kind {
        SettingIcon::Globe => (
            Color32::from_rgb(59, 130, 246),
            Color32::from_rgb(6, 182, 212),
        ),
        SettingIcon::Palette => (
            Color32::from_rgb(139, 92, 246),
            Color32::from_rgb(217, 70, 239),
        ),
        SettingIcon::Panel => (
            Color32::from_rgb(14, 165, 233),
            Color32::from_rgb(59, 130, 246),
        ),
        SettingIcon::Type => (
            Color32::from_rgb(99, 102, 241),
            Color32::from_rgb(139, 92, 246),
        ),
        SettingIcon::Ruler => (
            Color32::from_rgb(20, 184, 166),
            Color32::from_rgb(34, 197, 94),
        ),
        SettingIcon::Image => (
            Color32::from_rgb(16, 185, 129),
            Color32::from_rgb(52, 211, 153),
        ),
        SettingIcon::Table => (
            Color32::from_rgb(59, 130, 246),
            Color32::from_rgb(99, 102, 241),
        ),
        SettingIcon::Code => (
            Color32::from_rgb(99, 102, 241),
            Color32::from_rgb(168, 85, 247),
        ),
        SettingIcon::Export => (
            Color32::from_rgb(245, 158, 11),
            Color32::from_rgb(249, 115, 22),
        ),
        SettingIcon::Save => (
            Color32::from_rgb(16, 185, 129),
            Color32::from_rgb(20, 184, 166),
        ),
        SettingIcon::Shield => (
            Color32::from_rgb(244, 63, 94),
            Color32::from_rgb(251, 113, 133),
        ),
        SettingIcon::Sliders => (
            Color32::from_rgb(59, 130, 246),
            Color32::from_rgb(139, 92, 246),
        ),
        SettingIcon::List => (
            Color32::from_rgb(20, 184, 166),
            Color32::from_rgb(59, 130, 246),
        ),
    };
    let shadow_a = if pal.dark { 46 } else { 24 };
    ui.painter().rect_filled(
        rect.translate(egui::vec2(0.0, 2.0)),
        10.0,
        rgba(c1.r(), c1.g(), c1.b(), shadow_a),
    );
    paint_gradient_rounded(ui.painter(), rect, 9.0, c1, c2);
    // 顶部高光，让色块有轻微立体感。
    ui.painter().line_segment(
        [
            egui::pos2(rect.left() + 7.0, rect.top() + 1.2),
            egui::pos2(rect.right() - 7.0, rect.top() + 1.2),
        ],
        egui::Stroke::new(1.0, rgba(255, 255, 255, 68)),
    );

    let p = ui.painter();
    let c = rect.center();
    let white = Color32::from_rgba_unmultiplied(255, 255, 255, 240);
    let st = egui::Stroke::new(1.55, white);
    let line = |a: egui::Pos2, b: egui::Pos2| p.line_segment([a, b], st);
    match kind {
        SettingIcon::Globe => {
            p.circle_stroke(c, 6.6, st);
            line(c + egui::vec2(-6.6, 0.0), c + egui::vec2(6.6, 0.0));
            line(c + egui::vec2(0.0, -6.6), c + egui::vec2(0.0, 6.6));
            line(c + egui::vec2(-3.3, -5.7), c + egui::vec2(-3.3, 5.7));
            line(c + egui::vec2(3.3, -5.7), c + egui::vec2(3.3, 5.7));
        }
        SettingIcon::Palette => {
            p.circle_stroke(c, 6.4, st);
            p.circle_filled(c + egui::vec2(-3.0, -1.5), 1.15, white);
            p.circle_filled(c + egui::vec2(0.0, -4.0), 1.15, white);
            p.circle_filled(c + egui::vec2(3.0, -1.5), 1.15, white);
            p.circle_filled(c + egui::vec2(2.0, 3.0), 1.15, white);
        }
        SettingIcon::Panel => {
            let r = egui::Rect::from_center_size(c, egui::vec2(13.0, 10.5));
            p.rect_stroke(r, 2.5, st, egui::StrokeKind::Inside);
            line(
                egui::pos2(r.left() + 4.6, r.top()),
                egui::pos2(r.left() + 4.6, r.bottom()),
            );
        }
        SettingIcon::Type => {
            let font = egui::FontId::new(13.0, egui::FontFamily::Name("markd-bold".into()));
            p.text(
                c + egui::vec2(0.0, 0.3),
                egui::Align2::CENTER_CENTER,
                "Aa",
                font,
                white,
            );
        }
        SettingIcon::Ruler => {
            let r = egui::Rect::from_center_size(c, egui::vec2(14.0, 6.5));
            p.rect_stroke(r, 2.0, st, egui::StrokeKind::Inside);
            for dx in [-3.6_f32, 0.0, 3.6] {
                let top = if dx == 0.0 {
                    r.top() + 1.8
                } else {
                    r.top() + 2.8
                };
                line(egui::pos2(c.x + dx, top), egui::pos2(c.x + dx, r.top()));
            }
        }
        SettingIcon::Image => {
            let r = egui::Rect::from_center_size(c, egui::vec2(14.0, 11.0));
            p.rect_stroke(r, 2.5, st, egui::StrokeKind::Inside);
            p.circle_filled(egui::pos2(r.left() + 4.0, r.top() + 3.7), 1.25, white);
            line(
                egui::pos2(r.left() + 1.5, r.bottom() - 1.8),
                egui::pos2(r.left() + 5.9, r.top() + 5.0),
            );
            line(
                egui::pos2(r.left() + 5.9, r.top() + 5.0),
                egui::pos2(r.right() - 1.5, r.bottom() - 1.8),
            );
        }
        SettingIcon::Table => {
            let r = egui::Rect::from_center_size(c, egui::vec2(14.0, 10.5));
            p.rect_stroke(r, 2.5, st, egui::StrokeKind::Inside);
            line(egui::pos2(r.left(), c.y), egui::pos2(r.right(), c.y));
            line(
                egui::pos2(c.x - 2.8, r.top()),
                egui::pos2(c.x - 2.8, r.bottom()),
            );
        }
        SettingIcon::Code => {
            line(c + egui::vec2(-6.0, -4.0), c + egui::vec2(-9.2, 0.0));
            line(c + egui::vec2(-9.2, 0.0), c + egui::vec2(-6.0, 4.0));
            line(c + egui::vec2(6.0, -4.0), c + egui::vec2(9.2, 0.0));
            line(c + egui::vec2(9.2, 0.0), c + egui::vec2(6.0, 4.0));
            line(c + egui::vec2(1.8, -5.2), c + egui::vec2(-1.8, 5.2));
        }
        SettingIcon::Export => {
            line(c + egui::vec2(0.0, -6.0), c + egui::vec2(0.0, 2.6));
            line(c + egui::vec2(-3.4, -2.8), c + egui::vec2(0.0, -6.0));
            line(c + egui::vec2(3.4, -2.8), c + egui::vec2(0.0, -6.0));
            line(c + egui::vec2(-6.0, 4.6), c + egui::vec2(6.0, 4.6));
        }
        SettingIcon::Save => {
            let r = egui::Rect::from_center_size(c, egui::vec2(12.0, 12.0));
            p.rect_stroke(r, 2.0, st, egui::StrokeKind::Inside);
            let inner =
                egui::Rect::from_center_size(egui::pos2(c.x, r.top() + 3.0), egui::vec2(6.0, 4.0));
            p.rect_stroke(inner, 1.0, st, egui::StrokeKind::Inside);
            line(
                egui::pos2(c.x - 2.0, r.bottom() - 2.8),
                egui::pos2(c.x + 2.0, r.bottom() - 2.8),
            );
        }
        SettingIcon::Shield => {
            let pts = [
                c + egui::vec2(0.0, -7.0),
                c + egui::vec2(5.0, -4.7),
                c + egui::vec2(4.4, 2.2),
                c + egui::vec2(0.0, 6.7),
                c + egui::vec2(-4.4, 2.2),
                c + egui::vec2(-5.0, -4.7),
            ];
            for w in pts.windows(2) {
                line(w[0], w[1]);
            }
            line(pts[5], pts[0]);
            line(c + egui::vec2(-2.3, 0.2), c + egui::vec2(-0.4, 2.2));
            line(c + egui::vec2(-0.4, 2.2), c + egui::vec2(2.7, -1.6));
        }
        SettingIcon::Sliders => {
            for (i, dx) in [-4.6_f32, 0.0, 4.6].iter().enumerate() {
                let y = c.y + *dx;
                line(egui::pos2(c.x - 7.0, y), egui::pos2(c.x + 7.0, y));
                let knob_x = c.x
                    + match i {
                        0 => -2.5,
                        1 => 3.0,
                        _ => -0.5,
                    };
                p.circle_filled(egui::pos2(knob_x, y), 1.75, white);
            }
        }
        SettingIcon::List => {
            for dy in [-4.6_f32, 0.0, 4.6] {
                p.circle_filled(egui::pos2(c.x - 5.6, c.y + dy), 1.55, white);
                line(
                    egui::pos2(c.x - 1.4, c.y + dy),
                    egui::pos2(c.x + 6.8, c.y + dy),
                );
            }
        }
    }
}

/// 设置项标题 + 问号帮助图标：说明文字收进悬停提示，不再铺在标题下方。
/// 标题文字和 `?` 都绑定同一个 tooltip，鼠标移到任意一处都能看到说明。
fn setting_help_badge(ui: &mut egui::Ui, theme: &Theme, desc: &str, lit: bool) {
    let pal = settings_palette(theme);
    let (rect, help_resp) = ui.allocate_exact_size(egui::vec2(15.0, 15.0), egui::Sense::hover());
    let hovered = help_resp.hovered() || lit;
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Help);
    }
    let fill = if hovered {
        mix_color(pal.pill, pal.primary, 0.18)
    } else {
        pal.pill
    };
    let stroke = if hovered {
        pal.primary
    } else {
        pal.line_strong
    };
    let c = rect.center();
    ui.painter()
        .circle(c, 7.0, fill, egui::Stroke::new(1.0, stroke));
    let ink = if hovered { pal.primary } else { pal.muted };
    ui.painter().text(
        c + egui::vec2(0.0, 0.3),
        egui::Align2::CENTER_CENTER,
        "?",
        egui::FontId::new(10.0, egui::FontFamily::Name("markd-bold".into())),
        ink,
    );
    let _ = help_resp.on_hover_text(desc);
}

fn setting_title_with_help(ui: &mut egui::Ui, theme: &Theme, title: &str, desc: &str) {
    let pal = settings_palette(theme);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let title_resp = ui.label(RichText::new(title).strong().color(pal.ink));
        if desc.is_empty() {
            return;
        }
        let title_resp = title_resp.on_hover_text(desc);
        ui.add_space(6.0);
        setting_help_badge(ui, theme, desc, title_resp.hovered());
    });
}

/// 分组卡片内的一行紧凑步进设置：图标/标题/帮助在左，加减步进器在右。
/// 行间距比普通 `row` 缩短，多行共用外框，中间用细分隔线隔开。
#[allow(clippy::too_many_arguments)]
fn compact_stepper_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    title: &str,
    desc: &str,
    focus: Option<&str>,
    value: &mut f32,
    min: f32,
    max: f32,
    step: f32,
    unit: &str,
    decimals: usize,
    last: bool,
) -> bool {
    let pal = settings_palette(theme);
    const BADGE: f32 = 30.0;
    const GAP: f32 = 11.0;
    let right_w = stepper_control_width(ui, &pal, unit);
    let left_w = (ui.available_width() - right_w - BADGE - GAP - 12.0 - 16.0).max(120.0);
    let full_w = ui.available_width();
    ui.add_space(5.0);
    let out = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (badge_rect, _) =
            ui.allocate_exact_size(egui::vec2(BADGE, BADGE), egui::Sense::hover());
        paint_setting_icon(ui, theme, badge_rect, title);
        ui.add_space(GAP);
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.spacing_mut().item_spacing.y = 1.5;
            setting_title_with_help(ui, theme, title, desc);
        });
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            settings_stepper(
                ui,
                theme,
                ui.make_persistent_id(("personalize_stepper", title)),
                value,
                min,
                max,
                step,
                unit,
                decimals,
            )
        })
        .inner
    });
    let resp = out.response;
    if focus == Some(title) {
        resp.scroll_to_me(Some(egui::Align::Center));
        ui.painter().rect_stroke(
            resp.rect.expand(3.0),
            10.0,
            egui::Stroke::new(1.5, pal.primary),
            egui::StrokeKind::Outside,
        );
    }
    let y = resp.rect.bottom() + 5.0;
    ui.add_space(10.0);
    if !last {
        setting_row_line(
            ui,
            resp.rect.left(),
            resp.rect.left() + full_w,
            y,
            egui::Stroke::new(1.0, pal.line),
        );
    }
    out.inner
}

/// 一行设置项：左侧图标 + 标题（说明收进悬停提示），右侧控件。
/// `focus` 命中的行滚动到位并描一圈强调色。控件闭包只画控件本身，返回是否改动。
/// 代码字体下拉：只列等宽字体；本机没装的标注「（未安装）」，选了也不报错，
/// 渲染时会回退到默认代码链。
fn code_font_select(ui: &mut egui::Ui, id: egui::Id, selected: &mut String) -> bool {
    let mut changed = false;
    let current = markd_core_font::fonts::CODE_FONTS
        .iter()
        .find(|f| f.id == selected.as_str())
        .map(|f| f.label)
        .unwrap_or("JetBrains Mono");
    egui::ComboBox::from_id_salt(id)
        .selected_text(current)
        .width(210.0)
        .show_ui(ui, |ui| {
            for f in markd_core_font::fonts::CODE_FONTS {
                let available = markd_core_font::fonts::code_font_available(f.id);
                let label = if available {
                    f.label.to_string()
                } else {
                    format!("{}（未安装）", f.label)
                };
                if ui
                    .selectable_label(f.id == selected.as_str(), label)
                    .clicked()
                {
                    *selected = f.id.to_string();
                    changed = true;
                }
            }
        });
    changed
}

fn row(
    ui: &mut egui::Ui,
    theme: &Theme,
    title: &str,
    desc: &str,
    focus: Option<&str>,
    add: impl FnOnce(&mut egui::Ui) -> bool,
) -> bool {
    const RIGHT_W: f32 = 250.0;
    const BADGE: f32 = 30.0;
    const GAP: f32 = 11.0;
    const MID_GAP: f32 = 12.0;
    let left_w = (ui.available_width() - RIGHT_W - BADGE - GAP - MID_GAP).max(120.0);
    let pal = settings_palette(theme);
    let full_w = ui.available_width();
    let mut changed = false;
    ui.add_space(8.0);
    let resp = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (badge_rect, _) =
            ui.allocate_exact_size(egui::vec2(BADGE, BADGE), egui::Sense::hover());
        paint_setting_icon(ui, theme, badge_rect, title);
        ui.add_space(GAP);
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.spacing_mut().item_spacing.y = 2.0;
            setting_title_with_help(ui, theme, title, desc);
        });
        ui.add_space(MID_GAP);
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
            10.0,
            egui::Stroke::new(1.5, pal.primary),
            egui::StrokeKind::Outside,
        );
    }
    // 行底分隔线 + 紧凑底留白，并让下一行从线下开始。
    let y = resp.rect.bottom() + 10.0;
    let cur = ui.cursor().top();
    if y > cur {
        ui.add_space(y - cur);
    }
    setting_row_line(
        ui,
        resp.rect.left(),
        resp.rect.left() + full_w,
        y,
        egui::Stroke::new(1.0, pal.line),
    );
    changed
}

/// 拨动开关的尺寸与配色。egui 0.37 没有内置 Switch，这里用 painter 自绘：
/// 胶囊轨道 + 圆形滑块，开启态用主题强调色并做平滑滑动，关闭态用中性灰。
const SWITCH_SIZE: egui::Vec2 = egui::vec2(44.0, 25.0);
/// 滑块与轨道边缘的留白。
const SWITCH_INSET: f32 = 3.0;

/// 关闭态的轨道底色：参考页 `--pill`（浅色 #eff2f9，深色为一层很淡的白）。
fn switch_off_color(theme: &Theme) -> Color32 {
    settings_palette(theme).pill
}

/// 参考页 `--glow`：浅色 `rgba(99,102,241,.18)`，深色 `rgba(139,147,255,.28)`。
fn glow_color(pal: &SettingsPalette) -> Color32 {
    let a = if pal.dark { 72 } else { 46 };
    Color32::from_rgba_unmultiplied(pal.primary.r(), pal.primary.g(), pal.primary.b(), a)
}

/// 参考页统一用弹性缓动 `cubic-bezier(.34,1.56,.64,1)`，这里用等价过冲公式近似。
fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    const C1: f32 = 1.70158;
    const C3: f32 = C1 + 1.0;
    let u = t - 1.0;
    1.0 + C3 * u * u * u + C1 * u * u
}

/// 绘制一个拨动开关，返回本次是否点击切换。
/// `id` 用设置项标题生成，保证每行动画互不干扰。
fn toggle_switch(ui: &mut egui::Ui, theme: &Theme, id: egui::Id, value: &mut bool) -> bool {
    let (rect, mut resp) = ui.allocate_exact_size(SWITCH_SIZE, egui::Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let pal = settings_palette(theme);
    // 参考页滑块过渡 .3s cubic-bezier(.34,1.56,.64,1)。
    let linear = ui.ctx().animate_bool_with_time(id, *value, 0.3);
    let t = ease_out_back(linear).clamp(0.0, 1.0);
    let p = ui.painter();
    // 轨道：圆角取高度一半，画成胶囊；关闭态用 --pill，开启态过渡到主题渐变。
    let off = switch_off_color(theme);
    let on = mix_color(pal.primary, pal.primary2, 0.4);
    let radius = rect.height() / 2.0;
    // .sw:hover{box-shadow:inset 0 0 0 1px var(--primary),0 0 0 4px var(--glow);}
    if resp.hovered() && t < 0.5 {
        p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(
            rect.expand(4.0),
            radius + 4.0,
            glow_color(&pal),
        )));
    }
    // .sw.on{box-shadow:0 4px 12px var(--glow);}
    if t > 0.05 {
        let mut glow = glow_color(&pal);
        glow = Color32::from_rgba_unmultiplied(
            glow.r(),
            glow.g(),
            glow.b(),
            (glow.a() as f32 * t) as u8,
        );
        p.add(
            egui::epaint::RectShape::filled(rect.translate(egui::vec2(0.0, 4.0)), radius, glow)
                .with_blur_width(12.0),
        );
    }
    let track = mix_color(off, on, t);
    let stroke = if t < 0.5 && !resp.hovered() {
        egui::Stroke::new(1.0, pal.line_strong)
    } else if resp.hovered() && t < 0.5 {
        egui::Stroke::new(1.0, pal.primary)
    } else {
        egui::Stroke::NONE
    };
    // 轨道填充：关闭态是半透明 pill（深色下叠在卡片上），开启态用主题渐变。
    let track_fill = if t < 0.02 {
        mix_color(off, pal.pill, 1.0)
    } else {
        track
    };
    p.add(egui::Shape::Rect(egui::epaint::RectShape::new(
        rect,
        radius,
        track_fill,
        stroke,
        egui::StrokeKind::Inside,
    )));
    if t > 0.05 {
        // 开启态叠一层与外轮廓同形的横向渐变，颜色更接近参考网页的蓝紫胶囊。
        let c1 = mix_color(pal.pill, pal.primary, t);
        let c2 = mix_color(pal.pill, pal.primary2, t);
        if let Some(mesh) = rounded_gradient_mesh(rect, radius, c1, c2) {
            p.add(egui::Shape::mesh(mesh));
        }
    }
    // 滑块：在轨道内左右滑动，半径比轨道高度的一半略小；带 0 2px 6px 的投影。
    let knob_r = radius - SWITCH_INSET;
    let left = rect.left() + radius;
    let right = rect.right() - radius;
    let cx = left + (right - left) * t;
    let knob_c = egui::pos2(cx, rect.center().y);
    p.add(
        egui::epaint::RectShape::filled(
            egui::Rect::from_center_size(
                knob_c + egui::vec2(0.0, 2.0),
                egui::vec2(knob_r * 2.0, knob_r * 2.0),
            ),
            knob_r,
            rgba(20, 30, 60, 72),
        )
        .with_blur_width(6.0),
    );
    p.add(egui::Shape::circle_filled(knob_c, knob_r, Color32::WHITE));
    resp.changed()
}

/// 布尔项的一行：右侧一个拨动开关。
/// 自绘主题化复选框：18px 圆角方框 + 勾 + 标签，避免 egui 默认灰底在设置卡片里突兀。
fn assoc_checkbox(ui: &mut egui::Ui, theme: &Theme, label: &str, checked: &mut bool) -> bool {
    let pal = settings_palette(theme);
    let font = egui::FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), pal.ink);
    let box_size = 18.0;
    let gap = 7.0;
    let width = box_size + gap + galley.size().x + 4.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 26.0), egui::Sense::click());
    let box_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - box_size / 2.0),
        egui::vec2(box_size, box_size),
    );
    let (fill, stroke_color) = if *checked {
        (pal.primary, pal.primary)
    } else if resp.hovered() {
        (pal.card, pal.primary)
    } else {
        (pal.card, pal.line_strong)
    };
    ui.painter().rect_filled(box_rect, 5.0, fill);
    ui.painter().rect_stroke(
        box_rect,
        5.0,
        egui::Stroke::new(1.2, stroke_color),
        egui::StrokeKind::Inside,
    );
    if *checked {
        paint_tick(ui.painter(), box_rect.center(), Color32::WHITE);
    }
    ui.painter().text(
        egui::pos2(box_rect.right() + gap, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        pal.ink,
    );
    if resp.clicked() {
        *checked = !*checked;
        true
    } else {
        false
    }
}

fn bool_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    title: &str,
    desc: &str,
    focus: Option<&str>,
    value: &mut bool,
) -> bool {
    let switch_id = ui.scope_id().with(("settings_switch", title));
    row(ui, theme, title, desc, focus, |ui| {
        // 参考页 `.row .ctl` 贴右缘：开关放在右列最右侧。
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle_switch(ui, theme, switch_id, value)
        })
        .inner
    })
}

/// 下拉按钮上的小箭头（对应参考页 `M6 9l6 6 6-6`，12×12）。
fn paint_chevron(painter: &egui::Painter, center: egui::Pos2, angle: f32, color: Color32) {
    let (s, c) = angle.sin_cos();
    let rot = |x: f32, y: f32| egui::pos2(center.x + x * c - y * s, center.y + x * s + y * c);
    let a = rot(-3.0, -1.5);
    let b = rot(0.0, 1.5);
    let d = rot(3.0, -1.5);
    let stroke = egui::Stroke::new(1.4, color);
    painter.line_segment([a, b], stroke);
    painter.line_segment([b, d], stroke);
}

/// 下拉选中项右侧的小勾（对应参考页 `M20 6L9 17l-5-5`，13×13）。
fn paint_tick(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let a = egui::pos2(center.x + 4.33, center.y - 3.25);
    let b = egui::pos2(center.x - 1.63, center.y + 2.71);
    let c = egui::pos2(center.x - 4.33, center.y);
    let stroke = egui::Stroke::new(1.35, color);
    painter.line_segment([a, b], stroke);
    painter.line_segment([b, c], stroke);
}

/// 参考页 `ACCENTS`：强调色预设（起点色, 终点色），选中后写入 `ThemeColor::Accent` 覆盖。
const ACCENT_PRESETS: [([u8; 3], [u8; 3]); 6] = [
    ([0x63, 0x66, 0xf1], [0x8b, 0x5c, 0xf6]),
    ([0x3b, 0x82, 0xf6], [0x06, 0xb6, 0xd4]),
    ([0x10, 0xb9, 0x81], [0x34, 0xd3, 0x99]),
    ([0xf5, 0x9e, 0x0b], [0xf9, 0x73, 0x16]),
    ([0xf4, 0x3f, 0x5e], [0xfb, 0x71, 0x85]),
    ([0x64, 0x74, 0x8b], [0x94, 0xa3, 0xb8]),
];

/// 设置页通用三段胶囊选择：对齐参考页 `.seg`（胶囊轨道 + 选中白底 + 主题色文字）。
fn segmented_choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    options: &[(T, &'static str)],
    selected: &mut T,
) -> bool {
    let pal = settings_palette(theme);
    let font = egui::FontId::proportional(14.5);
    let gap = 3.0_f32;
    let pad = 3.0_f32;
    let item_h = 28.0_f32;
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, label)| {
            let w = ui
                .painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), pal.ink_soft)
                .size()
                .x;
            w + 26.0
        })
        .collect();
    let total_w: f32 = widths.iter().sum::<f32>() + gap * (widths.len() as f32 - 1.0) + 2.0 * pad;
    let outer_h = item_h + 2.0 * pad;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total_w, outer_h), egui::Sense::hover());
    let p = ui.painter();
    // 外层胶囊轨道：padding 3、圆角 12、pill 底 + pill-line 描边。
    p.add(egui::Shape::Rect(egui::epaint::RectShape::new(
        rect,
        12.0,
        pal.pill,
        egui::Stroke::new(1.0, pal.pill_line),
        egui::StrokeKind::Inside,
    )));
    let mut changed = false;
    let mut x = rect.left() + 1.0 + pad;
    for (i, &(choice, label)) in options.iter().enumerate() {
        let w = widths[i];
        let item = egui::Rect::from_min_size(
            egui::pos2(x, rect.center().y - item_h * 0.5),
            egui::vec2(w, item_h),
        );
        let resp = ui.interact(item, id.with(i), egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let on = *selected == choice;
        if on {
            // 选中：白底 + 0 2px 8px rgba(40,52,110,.14) 投影 + 主题色字。
            p.add(
                egui::epaint::RectShape::filled(
                    item.translate(egui::vec2(0.0, 2.0)),
                    9.0,
                    rgba(40, 52, 110, 36),
                )
                .with_blur_width(8.0),
            );
            p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(
                item,
                9.0,
                pal.hover_bg,
            )));
        }
        let hover_p =
            ui.ctx()
                .animate_bool_with_time(id.with(("hover", i)), resp.hovered() && !on, 0.2);
        let txt = if on {
            pal.primary
        } else {
            mix_color(pal.ink_soft, pal.primary, hover_p)
        };
        p.text(
            item.center(),
            egui::Align2::CENTER_CENTER,
            label,
            font.clone(),
            txt,
        );
        if resp.clicked() && !on {
            *selected = choice;
            changed = true;
        }
        x += w + gap;
    }
    changed
}

/// 外观页「主题」三段选择：浅色 / 深色 / 跟随系统。
fn theme_segmented(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    selected: &mut ThemeChoice,
) -> bool {
    let options = [
        (ThemeChoice::Light, ThemeChoice::Light.name()),
        (ThemeChoice::Dark, ThemeChoice::Dark.name()),
        (ThemeChoice::System, ThemeChoice::System.name()),
    ];
    segmented_choice(ui, theme, id, &options, selected)
}

/// 外观页「导航窗格」三段选择：打开 / 关闭 / 默认（对齐参考页 `outlineMode`）。
fn outline_mode_segmented(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    selected: &mut OutlineMode,
) -> bool {
    let options = [
        (OutlineMode::Open, OutlineMode::Open.name()),
        (OutlineMode::Closed, OutlineMode::Closed.name()),
        (OutlineMode::Auto, OutlineMode::Auto.name()),
    ];
    segmented_choice(ui, theme, id, &options, selected)
}

/// 135° 线性渐变的圆形色点（参考页 `.dots i` 的 `linear-gradient(135deg, …)`）。
fn paint_accent_circle(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    left: Color32,
    right: Color32,
) {
    if radius <= 0.0 {
        return;
    }
    let steps = 28_usize;
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(center, mix_color(left, right, 0.5));
    for k in 0..steps {
        let ang = k as f32 / steps as f32 * std::f32::consts::TAU;
        let pt = center + egui::vec2(ang.cos() * radius, ang.sin() * radius);
        let dx = (pt.x - (center.x - radius)) / (2.0 * radius);
        let dy = (pt.y - (center.y - radius)) / (2.0 * radius);
        let t = ((dx + dy) * 0.5).clamp(0.0, 1.0);
        mesh.colored_vertex(pt, mix_color(left, right, t));
    }
    for k in 0..steps as u32 {
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % steps as u32);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// 外观页「强调色」六个渐变圆点：22px，悬停弹性放大 1.15，
/// 选中态外圈 `0 0 0 2px 卡片底, 0 0 0 4px 主题色`。返回当前选中的覆盖色（None=默认）。
fn accent_dots(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    accent: &mut Option<[u8; 3]>,
) -> bool {
    let pal = settings_palette(theme);
    const DOT: f32 = 22.0;
    const GAP: f32 = 9.0;
    let n = ACCENT_PRESETS.len() as f32;
    let total_w = n * DOT + (n - 1.0) * GAP;
    // 选中外圈会向外扩 4px，高度给足 30px 不裁切。
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total_w, 30.0), egui::Sense::hover());
    let selected_idx = match *accent {
        None => Some(0),
        Some(rgb) => ACCENT_PRESETS.iter().position(|(a, _)| *a == rgb),
    };
    let mut changed = false;
    for (i, (c1, c2)) in ACCENT_PRESETS.iter().enumerate() {
        let center = egui::pos2(
            rect.left() + DOT * 0.5 + i as f32 * (DOT + GAP),
            rect.center().y,
        );
        let hit = egui::Rect::from_center_size(center, egui::vec2(DOT, DOT));
        let resp = ui.interact(hit, id.with(i), egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let hover_lin = ui
            .ctx()
            .animate_bool_with_time(id.with(("hover", i)), resp.hovered(), 0.2);
        let scale = 1.0 + 0.15 * ease_out_back(hover_lin);
        let r = DOT * 0.5 * scale;
        let p = ui.painter();
        let on = selected_idx == Some(i);
        if on {
            // 选中外圈：2px 卡片底留白 + 2px 主题色环（随当前强调色变化）。
            p.circle_filled(center, r + 4.0, pal.primary);
            p.circle_filled(center, r + 2.0, pal.hover_bg);
        } else {
            // 未选中：1px line-strong 细边。
            p.circle_filled(center, r + 1.0, pal.line_strong);
        }
        let col1 = Color32::from_rgb(c1[0], c1[1], c1[2]);
        let col2 = Color32::from_rgb(c2[0], c2[1], c2[2]);
        paint_accent_circle(p, center, r, col1, col2);
        if resp.clicked() {
            let target = if i == 0 { None } else { Some(*c1) };
            if *accent != target {
                *accent = target;
                changed = true;
            }
        }
    }
    changed
}

fn hex_of_rgb(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

/// 外观页「代码块背景色」控件：右侧胶囊按钮显示当前色块 + 十六进制色值，
/// 点开浮动面板可选预设色、自由取色或恢复默认（跟随当前主题内置底色）。
/// 返回值会写入 `Config.color_overrides` 的 `ThemeColor::CodeBg`，所有代码块与
/// Front Matter 代码区共用同一份颜色。
fn code_bg_control(ui: &mut egui::Ui, theme: &Theme, value: &mut Option<[u8; 3]>) -> bool {
    let pal = settings_palette(theme);
    // 未自定义背景色 = 主题默认的代码盒统一底色（浅色 #F6F7FF / 深色 #0D1427），
    // 与代码块外壳、内卡绘制保持同一数据源。
    let default_theme = Theme::get(theme.kind);
    let grad_top = default_theme.code_bg_top;
    let grad_bottom = default_theme.code_bg_bottom;
    let current = value.unwrap_or([grad_top.r(), grad_top.g(), grad_top.b()]);
    let is_default_gradient = value.is_none();
    let mut changed = false;
    let open_id = egui::Id::unique("settings_code_bg_open");

    let (rect, resp) = ui.allocate_exact_size(egui::vec2(138.0, 32.0), egui::Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        egui::Id::unique("settings_code_bg_hover"),
        resp.hovered(),
        0.16,
    );
    let mut open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
    if resp.clicked() {
        open = !open;
    }
    let on = open || resp.has_focus();
    let p = ui.painter();
    p.rect_filled(rect, 10.0, mix_color(pal.card, pal.hover_bg, hover));
    let stroke_col = if on {
        pal.primary
    } else {
        mix_color(pal.line_strong, pal.primary, hover * 0.55)
    };
    p.rect_stroke(
        rect,
        10.0,
        egui::Stroke::new(if on { 1.4 } else { 1.0 }, stroke_col),
        egui::StrokeKind::Inside,
    );
    // 左侧色块
    let sw = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 17.0, rect.center().y),
        egui::vec2(18.0, 18.0),
    );
    if is_default_gradient {
        p.add(markd_core::theme::rounded_vertical_gradient_shape(
            sw,
            6.0,
            grad_top,
            grad_bottom,
        ));
    } else {
        p.rect_filled(
            sw,
            6.0,
            Color32::from_rgb(current[0], current[1], current[2]),
        );
    }
    p.rect_stroke(
        sw,
        6.0,
        egui::Stroke::new(1.0, mix_color(pal.line_strong, pal.ink, 0.16)),
        egui::StrokeKind::Inside,
    );
    if is_default_gradient {
        p.text(
            egui::pos2(rect.left() + 33.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "默认底色",
            egui::FontId::proportional(12.5),
            pal.ink,
        );
    } else {
        p.text(
            egui::pos2(rect.left() + 33.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            hex_of_rgb(current),
            egui::FontId::monospace(11.5),
            pal.ink,
        );
    }
    // 右侧下拉箭头
    let ch = egui::pos2(rect.right() - 12.0, rect.center().y);
    p.line_segment(
        [
            egui::pos2(ch.x - 3.5, ch.y - 2.0),
            egui::pos2(ch.x, ch.y + 2.0),
        ],
        egui::Stroke::new(1.5, pal.muted),
    );
    p.line_segment(
        [
            egui::pos2(ch.x, ch.y + 2.0),
            egui::pos2(ch.x + 3.5, ch.y - 2.0),
        ],
        egui::Stroke::new(1.5, pal.muted),
    );
    if resp.hovered() || on {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let mut restore_default = false;
    let mut picked: Option<[u8; 3]> = None;
    if open {
        let pos = markd_ui_color_picker::anchored_pos(
            &resp,
            egui::vec2(
                markd_ui_color_picker::PANEL_WIDTH + 20.0,
                markd_ui_color_picker::POPUP_HEIGHT + 6.0,
            ),
            6.0,
        );
        egui::Popup::from_response(&resp)
            .open_bool(&mut open)
            .at_position(pos)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(markd_ui_color_picker::PANEL_WIDTH)
            .gap(6.0)
            .frame(markd_ui_color_picker::frame(theme))
            .show(|ui| {
                ui.set_width(markd_ui_color_picker::PANEL_WIDTH);
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                let (head, _) = ui.allocate_exact_size(
                    egui::vec2(markd_ui_color_picker::PANEL_WIDTH, 22.0),
                    egui::Sense::hover(),
                );
                ui.painter().text(
                    egui::pos2(head.left(), head.center().y),
                    egui::Align2::LEFT_CENTER,
                    "代码块背景色",
                    egui::FontId::proportional(13.0),
                    pal.ink,
                );
                if value.is_some() {
                    let btn = egui::Rect::from_min_size(
                        egui::pos2(head.right() - 58.0, head.top() + 1.0),
                        egui::vec2(58.0, 20.0),
                    );
                    let bresp = ui.interact(
                        btn,
                        ui.scope_id().with("code_bg_restore"),
                        egui::Sense::click(),
                    );
                    ui.painter().rect_filled(
                        btn,
                        5.0,
                        if bresp.hovered() {
                            pal.hover_bg
                        } else {
                            pal.card
                        },
                    );
                    ui.painter().rect_stroke(
                        btn,
                        5.0,
                        egui::Stroke::new(1.0, pal.line_strong),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        btn.center(),
                        egui::Align2::CENTER_CENTER,
                        "恢复默认",
                        egui::FontId::proportional(11.0),
                        pal.ink,
                    );
                    if bresp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if bresp.clicked() {
                        restore_default = true;
                    }
                }
                ui.add_space(6.0);
                let mut rgb = current;
                let out = markd_ui_color_picker::panel_body(
                    ui,
                    ("settings_picker", "code_bg"),
                    theme,
                    &mut rgb,
                );
                if out.changed {
                    picked = Some(rgb);
                }
            });
    }
    ui.ctx().data_mut(|d| d.insert_temp(open_id, open));

    if restore_default {
        ui.ctx().data_mut(|d| d.insert_temp(open_id, false));
        if value.is_some() {
            *value = None;
            changed = true;
        }
    } else if let Some(rgb) = picked {
        if *value != Some(rgb) {
            *value = Some(rgb);
            changed = true;
        }
    }
    changed
}

/// 行内代码「默认样式」下拉选项：跟随主题（普通反引号）+ 六个预设 + 自定义。
const INLINE_CODE_STYLE_OPTIONS: [(&str, &str); 8] = [
    ("theme", "跟随主题"),
    ("default", "默认"),
    ("soft", "柔和"),
    ("pill", "胶囊"),
    ("outline", "描边"),
    ("accent", "强调"),
    ("terminal", "终端"),
    ("custom", "自定义"),
];

const INLINE_CODE_TEXT_PRESETS: [&str; 6] = [
    "#db2777", "#4f46e5", "#0284c7", "#059669", "#d97706", "#1f2937",
];
const INLINE_CODE_BG_PRESETS: [&str; 7] = [
    "transparent",
    "#eef2ff",
    "#f3f4f6",
    "#ecfdf5",
    "#fff7ed",
    "#111827",
    "#ffffff",
];

fn inline_code_style_label(id: &str) -> &'static str {
    INLINE_CODE_STYLE_OPTIONS
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, label)| *label)
        .unwrap_or("跟随主题")
}

/// 高级页「行内代码 → 默认样式」：胶囊下拉，视觉语言与 `language_select` 一致。
fn inline_code_style_select(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    open: &mut bool,
    selected: &mut String,
) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let font = egui::FontId::proportional(13.5);
    let label = inline_code_style_label(selected).to_owned();
    let text_w = ui
        .painter()
        .layout_no_wrap(label.clone(), font.clone(), pal.ink)
        .size()
        .x;
    let width = 12.0 + text_w + 10.0 + 12.0 + 12.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::click());
    if resp.clicked() {
        *open = !*open;
    }
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let open_lin = ctx.animate_bool_with_time(id.with("open"), *open, 0.2);
    let hover_p = ctx.animate_bool_with_time(id.with("hover"), resp.hovered() && !*open, 0.2);
    let active_p = if *open { 1.0 } else { hover_p.max(open_lin) };
    let p = ui.painter();
    if hover_p > 0.01 && !*open {
        let g = glow_color(&pal);
        let col =
            Color32::from_rgba_unmultiplied(g.r(), g.g(), g.b(), (g.a() as f32 * hover_p) as u8);
        p.add(
            egui::epaint::RectShape::filled(rect.translate(egui::vec2(0.0, 4.0)), 10.0, col)
                .with_blur_width(14.0),
        );
    }
    p.add(egui::Shape::Rect(egui::epaint::RectShape::new(
        rect,
        10.0,
        pal.hover_bg,
        egui::Stroke::new(1.0, mix_color(pal.line_strong, pal.primary, active_p)),
        egui::StrokeKind::Inside,
    )));
    p.text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        pal.ink,
    );
    paint_chevron(
        p,
        egui::pos2(rect.right() - 10.0 - 6.0, rect.center().y),
        std::f32::consts::PI * open_lin,
        mix_color(pal.muted, pal.primary, active_p),
    );

    let mut changed = false;
    let menu_w = 156.0_f32.max(width);
    let inner_w = menu_w - 12.0;
    let row_h = 32.0;
    let final_pos = egui::pos2(rect.right() - menu_w, rect.bottom() + 6.0);
    if *open || open_lin > 0.001 {
        let opacity = open_lin.clamp(0.0, 1.0);
        egui::Area::new(id.with("menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(final_pos)
            .interactable(*open)
            .show(&ctx, |ui| {
                ui.set_opacity(opacity);
                egui::Frame::new()
                    .fill(pal.menu_bg)
                    .stroke(egui::Stroke::new(1.0, pal.line_strong))
                    .corner_radius(12)
                    .inner_margin(egui::Margin::same(5))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 14],
                        blur: 32,
                        spread: 0,
                        color: rgba(40, 52, 110, 56),
                    })
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        for (key, label) in INLINE_CODE_STYLE_OPTIONS {
                            let (r, resp) = ui.allocate_exact_size(
                                egui::vec2(inner_w, row_h),
                                egui::Sense::click(),
                            );
                            let hovered = resp.hovered();
                            if hovered {
                                ui.painter().rect_filled(r, 8.0, pal.pill);
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let is_sel = *selected == key;
                            let col = if hovered || is_sel {
                                pal.primary
                            } else {
                                pal.ink_soft
                            };
                            ui.painter().text(
                                egui::pos2(r.left() + 10.0, r.center().y),
                                egui::Align2::LEFT_CENTER,
                                label,
                                font.clone(),
                                col,
                            );
                            if is_sel {
                                ui.painter().text(
                                    egui::pos2(r.right() - 10.0, r.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    "✓",
                                    egui::FontId::proportional(12.5),
                                    pal.primary,
                                );
                            }
                            if resp.clicked() {
                                if !is_sel {
                                    *selected = key.to_string();
                                    changed = true;
                                }
                                *open = false;
                            }
                        }
                    });
            });
    }
    changed
}

/// 高级页「行内代码」配色控件：预设圆点 + 自定义取色圆点。
/// `allow_transparent` 时首项画成带斜线的「透明」色块。
fn inline_code_color_control(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    value: &mut String,
    presets: &[&str],
    allow_transparent: bool,
) -> bool {
    let pal = settings_palette(theme);
    let current = value.trim().to_ascii_lowercase();
    let mut changed = false;
    const SLOT: f32 = 26.0;
    let mut custom_resp: Option<egui::Response> = None;
    let in_preset = presets.iter().any(|h| current.eq_ignore_ascii_case(h));

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for &hex in presets {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(SLOT, SLOT), egui::Sense::click());
            let hovered = resp.hovered();
            let t = ui
                .ctx()
                .animate_bool_with_time(id.with(("sw", hex)), hovered, 0.18);
            let scale = 1.0 + 0.14 * t;
            let c = rect.center();
            let p = ui.painter();
            if t > 0.01 {
                p.circle_filled(c, 12.0 * scale, pal.primary.gamma_multiply(0.18 * t));
            }
            let on = current.eq_ignore_ascii_case(hex);
            p.circle_filled(c, 11.0 * scale, pal.card);
            let transparent = allow_transparent && hex.eq_ignore_ascii_case("transparent");
            if transparent {
                let r = 9.0 * scale;
                p.circle_filled(c, r, Color32::from_rgb(246, 247, 251));
                p.line_segment(
                    [
                        egui::pos2(c.x - r * 0.62, c.y + r * 0.62),
                        egui::pos2(c.x + r * 0.62, c.y - r * 0.62),
                    ],
                    egui::Stroke::new(1.6, pal.muted),
                );
            } else {
                p.circle_filled(c, 9.0 * scale, color_from_hex(hex));
            }
            p.circle_stroke(c, 11.5 * scale, egui::Stroke::new(1.0, pal.line_strong));
            if on {
                p.circle_stroke(c, 14.0 * scale, egui::Stroke::new(2.0, pal.primary));
            }
            if resp.clicked() {
                *value = hex.to_string();
                changed = true;
            }
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }

        let (rect, resp) = ui.allocate_exact_size(egui::vec2(SLOT, SLOT), egui::Sense::click());
        custom_resp = Some(resp.clone());
        let hovered = resp.hovered();
        let t = ui
            .ctx()
            .animate_bool_with_time(id.with("custom"), hovered, 0.18);
        let scale = 1.0 + 0.14 * t;
        let c = rect.center();
        let p = ui.painter();
        let custom_on =
            !in_preset && !current.is_empty() && !current.eq_ignore_ascii_case("transparent");
        let line_col = if custom_on {
            pal.primary
        } else {
            mix_color(pal.line_strong, pal.primary, t)
        };
        p.circle_filled(c, 11.0 * scale, pal.card);
        if custom_on {
            p.circle_filled(c, 9.0 * scale, color_from_hex(&current));
            p.circle_stroke(c, 11.5 * scale, egui::Stroke::new(1.0, pal.line_strong));
            p.circle_stroke(c, 14.0 * scale, egui::Stroke::new(2.0, pal.primary));
        } else {
            let r = 11.0 * scale;
            let n = 18usize;
            for k in 0..n {
                let a0 = k as f32 / n as f32 * std::f32::consts::TAU;
                let a1 = a0 + std::f32::consts::TAU / n as f32 * 0.55;
                let steps = 4usize;
                let mut pts = Vec::with_capacity(steps + 1);
                for j in 0..=steps {
                    let a = a0 + (a1 - a0) * j as f32 / steps as f32;
                    pts.push(egui::pos2(c.x + a.cos() * r, c.y + a.sin() * r));
                }
                p.add(egui::Shape::line(pts, egui::Stroke::new(1.2, line_col)));
            }
        }
        let plus_col = if custom_on {
            Color32::WHITE
        } else {
            mix_color(pal.muted, pal.primary, t)
        };
        let half = 4.0 * scale;
        let sw = egui::Stroke::new(1.6, plus_col);
        p.line_segment(
            [egui::pos2(c.x - half, c.y), egui::pos2(c.x + half, c.y)],
            sw,
        );
        p.line_segment(
            [egui::pos2(c.x, c.y - half), egui::pos2(c.x, c.y + half)],
            sw,
        );
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    });

    if let Some(resp) = custom_resp {
        let open_id = id.with("open");
        let mut open = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
        if resp.clicked() {
            open = !open;
        }
        let seed = if current.is_empty() || current.eq_ignore_ascii_case("transparent") {
            "#7c3aed".to_string()
        } else {
            current.clone()
        };
        let c = color_from_hex(&seed);
        let mut rgb = [c.r(), c.g(), c.b()];
        let out = markd_ui_color_picker::popup(
            &resp,
            &mut open,
            ("settings_picker", id),
            theme,
            &mut rgb,
        );
        ui.ctx().data_mut(|d| d.insert_temp(open_id, open));
        if out.changed {
            *value = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
            changed = true;
        }
    }
    changed
}

/// 高级页行内代码实时预览：按当前默认样式画一遍真实的芯片。
fn inline_code_preview_card(ui: &mut egui::Ui, theme: &Theme, style: &InlineCodeStyle) {
    let pal = settings_palette(theme);
    let full_w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(full_w, 78.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 12.0, setting_group_fill(&pal));
    ui.painter().rect_stroke(
        rect,
        12.0,
        egui::Stroke::new(1.0, pal.line),
        egui::StrokeKind::Inside,
    );
    let chip = preview_chip_size(ui.ctx(), theme, style, "行内代码", 13.0);
    let font = egui::FontId::proportional(13.0);
    let left = "正文中";
    let right = "的显示效果";
    let lw = ui
        .painter()
        .layout_no_wrap(left.to_owned(), font.clone(), theme.text)
        .size()
        .x;
    let rw = ui
        .painter()
        .layout_no_wrap(right.to_owned(), font.clone(), theme.text)
        .size()
        .x;
    let gap = 8.0;
    let total = lw + gap + chip.x + gap + rw;
    let x0 = rect.center().x - total * 0.5;
    let cy = rect.center().y;
    ui.painter().text(
        egui::pos2(x0, cy),
        egui::Align2::LEFT_CENTER,
        left,
        font.clone(),
        theme.text,
    );
    let chip_left = x0 + lw + gap;
    let chip_h = chip.y.max(1.0);
    paint_preview_chip(
        ui.painter(),
        egui::pos2(chip_left, cy - chip_h * 0.5),
        ui.ctx(),
        theme,
        style,
        "行内代码",
        13.0,
        1.0,
    );
    ui.painter().text(
        egui::pos2(chip_left + chip.x + gap, cy),
        egui::Align2::LEFT_CENTER,
        right,
        font,
        theme.text,
    );
}

/// 常规页「语言」下拉：对齐参考页 `.sel` 的自绘胶囊下拉。
/// 闭合 / 悬停 / 展开有焦点环与箭头旋转，170px 圆角菜单带缩放回弹和淡入淡出；
/// 选中项为紫色 + 勾，悬停项是 pill 底。只写配置，不切换界面语言。
fn language_select(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    open: &mut bool,
    selected: &mut Language,
) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let font = egui::FontId::proportional(15.0);
    let label = selected.name().to_owned();
    let text_w = ui
        .painter()
        .layout_no_wrap(label.clone(), font.clone(), pal.ink)
        .size()
        .x;
    // padding 0 12 + gap 10 + 箭头 12。
    let width = 12.0 + text_w + 10.0 + 12.0 + 12.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::click());
    if resp.clicked() {
        *open = !*open;
    }
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let open_linear = ctx.animate_bool_with_time(id.with("open"), *open, 0.22);
    let hover_p = ctx.animate_bool_with_time(id.with("hover"), resp.hovered() && !*open, 0.2);
    let p = ui.painter();
    // 悬停：0 4px 14px glow 柔光。
    if hover_p > 0.01 && !*open {
        let g = glow_color(&pal);
        let col =
            Color32::from_rgba_unmultiplied(g.r(), g.g(), g.b(), (g.a() as f32 * hover_p) as u8);
        p.add(
            egui::epaint::RectShape::filled(rect.translate(egui::vec2(0.0, 3.0)), 10.0, col)
                .with_blur_width(12.0),
        );
    }
    // 展开：0 0 0 4px glow 焦点环（随展开/收起淡入淡出）。
    let active_p = if *open { 1.0 } else { hover_p.max(open_linear) };
    if open_linear > 0.01 {
        let g = glow_color(&pal);
        let col = Color32::from_rgba_unmultiplied(
            g.r(),
            g.g(),
            g.b(),
            (g.a() as f32 * open_linear.clamp(0.0, 1.0)).round() as u8,
        );
        p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(
            rect.expand(3.0),
            13.0,
            col,
        )));
    }
    let border = mix_color(pal.line_strong, pal.primary, active_p);
    p.add(egui::Shape::Rect(egui::epaint::RectShape::new(
        rect,
        10.0,
        pal.hover_bg,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    )));
    p.text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        pal.ink,
    );
    let chev_color = mix_color(pal.muted, pal.primary, active_p);
    paint_chevron(
        p,
        egui::pos2(rect.right() - 12.0 - 6.0, rect.center().y),
        std::f32::consts::PI * open_linear,
        chev_color,
    );

    let mut changed = false;
    let line_h = ui
        .painter()
        .layout_no_wrap("简体中文".to_owned(), font.clone(), pal.ink)
        .size()
        .y;
    let row_h = line_h + 16.0;
    let menu_w = 170.0_f32.max(width);
    let inner_w = menu_w - 12.0;
    let final_pos = egui::pos2(rect.right() - menu_w, rect.bottom() + 7.0);
    let popup_id = id.with("menu");
    let popup_layer = egui::LayerId::new(egui::Order::Foreground, popup_id);
    if *open || open_linear > 0.001 {
        // transform-origin: top right；translateY(-6px) scale(.96) → none。
        let e = ease_out_back(open_linear);
        let scale = 0.96 + 0.04 * e;
        let dy = -6.0 * (1.0 - e);
        let origin = egui::pos2(final_pos.x + menu_w, final_pos.y);
        ctx.set_transform_layer(
            popup_layer,
            egui::emath::TSTransform {
                scaling: scale,
                translation: egui::vec2(origin.x * (1.0 - scale), origin.y * (1.0 - scale) + dy),
            },
        );
        let opacity = open_linear.clamp(0.0, 1.0);
        let area = egui::Area::new(popup_id)
            .order(egui::Order::Foreground)
            .fixed_pos(final_pos)
            .interactable(*open)
            .show(&ctx, |ui| {
                ui.set_opacity(opacity);
                egui::Frame::new()
                    .fill(pal.menu_bg)
                    .stroke(egui::Stroke::new(1.0, pal.line_strong))
                    .corner_radius(12)
                    .inner_margin(egui::Margin::same(4))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 16],
                        blur: 38,
                        spread: 0,
                        color: rgba(40, 52, 110, 56),
                    })
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        for l in Language::ALL {
                            let (item_rect, item_resp) = ui.allocate_exact_size(
                                egui::vec2(inner_w, row_h),
                                egui::Sense::click(),
                            );
                            let hovered = item_resp.hovered();
                            if hovered {
                                ui.painter().rect_filled(item_rect, 8.0, pal.pill);
                            }
                            if hovered {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let is_sel = l == *selected;
                            let tick_p = ctx.animate_bool_with_time(
                                id.with(("tick", l.name())),
                                is_sel,
                                0.15,
                            );
                            let txt_col = if hovered || is_sel {
                                pal.primary
                            } else {
                                pal.ink_soft
                            };
                            ui.painter().text(
                                egui::pos2(item_rect.left() + 10.0, item_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                l.name(),
                                font.clone(),
                                txt_col,
                            );
                            if tick_p > 0.01 {
                                let tick_col = Color32::from_rgba_unmultiplied(
                                    pal.primary.r(),
                                    pal.primary.g(),
                                    pal.primary.b(),
                                    (255.0 * tick_p).round() as u8,
                                );
                                paint_tick(
                                    ui.painter(),
                                    egui::pos2(
                                        item_rect.right() - 10.0 - 6.5,
                                        item_rect.center().y,
                                    ),
                                    tick_col,
                                );
                            }
                            if item_resp.clicked() {
                                *selected = l;
                                *open = false;
                                changed = true;
                            }
                        }
                    });
            });
        if *open {
            let menu_rect = area.response.rect;
            let outside = ctx.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !rect.contains(p) && !menu_rect.contains(p))
            });
            let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if outside || esc {
                *open = false;
            }
        }
    } else {
        ctx.set_transform_layer(popup_layer, egui::emath::TSTransform::IDENTITY);
    }
    changed
}

const HEADING_LEVEL_NAMES: [&str; 6] = [
    "一级标题",
    "二级标题",
    "三级标题",
    "四级标题",
    "五级标题",
    "六级标题",
];

/// 参考页 `.h-tabs`：六等分的 H1–H6 卡片标签（48 高、圆角 12、悬停上浮 1px、选中白底紫框）。
fn heading_tabs(ui: &mut egui::Ui, theme: &Theme, sel: &mut u8) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let gap = 5.0_f32;
    let pad = 4.0_f32;
    let tab_h = 41.0_f32;
    let total_w = ui.available_width();
    let (container, _) =
        ui.allocate_exact_size(egui::vec2(total_w, tab_h + pad * 2.0), egui::Sense::hover());
    // 用一个外层盒子把 H1–H6 六个小盒子整体包起来，形成「大盒套小盒」的分组感。
    let shadow_col = if pal.dark {
        rgba(0, 0, 0, 70)
    } else {
        rgba(30, 44, 90, 20)
    };
    ui.painter().add(
        egui::epaint::RectShape::filled(
            container.translate(egui::vec2(0.0, 3.0)),
            16.0,
            shadow_col,
        )
        .with_blur_width(12.0),
    );
    ui.painter()
        .add(egui::Shape::Rect(egui::epaint::RectShape::new(
            container,
            16.0,
            setting_group_fill(&pal),
            egui::Stroke::new(1.0, pal.line),
            egui::StrokeKind::Inside,
        )));
    let outer = container.shrink2(egui::vec2(pad, pad));
    let w = ((outer.width() - gap * 5.0) / 6.0).max(20.0);
    let mut changed = false;
    for i in 1..=6u8 {
        let x = outer.left() + (i as f32 - 1.0) * (w + gap);
        let base = egui::Rect::from_min_size(egui::pos2(x, outer.top()), egui::vec2(w, tab_h));
        let id = ui.make_persistent_id(("heading_tab", i));
        let resp = ui.interact(base, id, egui::Sense::click());
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let on = *sel == i;
        let hover_p = ctx.animate_bool_with_time(id.with("hover"), resp.hovered() && !on, 0.18);
        let on_p = ctx.animate_bool_with_time(id.with("on"), on, 0.18);
        let lift = -1.0 * ease_out_back(hover_p).clamp(0.0, 1.0);
        let rect = base.translate(egui::vec2(0.0, lift));
        let p = ui.painter().with_clip_rect(container.shrink(1.0));
        // 选中态柔光：0 4px 14px glow。
        if on_p > 0.01 {
            let g = glow_color(&pal);
            let col = Color32::from_rgba_unmultiplied(
                g.r(),
                g.g(),
                g.b(),
                (g.a() as f32 * on_p).round() as u8,
            );
            p.add(
                egui::epaint::RectShape::filled(rect.translate(egui::vec2(0.0, 3.0)), 10.0, col)
                    .with_blur_width(12.0),
            );
        }
        let hover_border =
            Color32::from_rgba_unmultiplied(pal.primary.r(), pal.primary.g(), pal.primary.b(), 97);
        let border = mix_color(
            mix_color(pal.pill_line, hover_border, hover_p),
            pal.primary,
            on_p,
        );
        let fill = mix_color(pal.pill, pal.hover_bg, on_p);
        p.add(egui::Shape::Rect(egui::epaint::RectShape::new(
            rect,
            10.0,
            fill,
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        )));
        let fg = mix_color(
            mix_color(pal.ink_soft, pal.primary, hover_p),
            pal.primary,
            on_p,
        );
        let sub = mix_color(pal.muted, pal.primary, on_p);
        p.text(
            egui::pos2(rect.center().x, rect.center().y - 6.3),
            egui::Align2::CENTER_CENTER,
            format!("H{i}"),
            egui::FontId::new(12.5, egui::FontFamily::Name("markd-bold".into())),
            fg,
        );
        p.text(
            egui::pos2(rect.center().x, rect.center().y + 7.2),
            egui::Align2::CENTER_CENTER,
            HEADING_LEVEL_NAMES[(i - 1) as usize].trim_end_matches("标题"),
            egui::FontId::proportional(10.0),
            sub,
        );
        if resp.clicked() && *sel != i {
            *sel = i;
            changed = true;
        }
    }
    changed
}

/// 参考页 `.h-field .sel`：字段内全宽的字体下拉胶囊 + 展开菜单。
fn heading_font_select(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    key: &'static str,
    open: &mut Option<&'static str>,
    selected: &mut String,
    options: &[&'static str],
) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let font = egui::FontId::proportional(12.5);
    let is_open = *open == Some(key);
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::click());
    if resp.clicked() {
        *open = if is_open { None } else { Some(key) };
    }
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let open_lin = ctx.animate_bool_with_time(id.with("open"), is_open, 0.22);
    let hover_p = ctx.animate_bool_with_time(id.with("hover"), resp.hovered() && !is_open, 0.2);
    let p = ui.painter();
    if hover_p > 0.01 && !is_open {
        let g = glow_color(&pal);
        let col =
            Color32::from_rgba_unmultiplied(g.r(), g.g(), g.b(), (g.a() as f32 * hover_p) as u8);
        p.add(
            egui::epaint::RectShape::filled(rect.translate(egui::vec2(0.0, 4.0)), 11.0, col)
                .with_blur_width(14.0),
        );
    }
    if open_lin > 0.01 {
        let g = glow_color(&pal);
        let col = Color32::from_rgba_unmultiplied(
            g.r(),
            g.g(),
            g.b(),
            (g.a() as f32 * open_lin.clamp(0.0, 1.0)).round() as u8,
        );
        p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(
            rect.expand(4.0),
            15.0,
            col,
        )));
    }
    let active_p = if is_open { 1.0 } else { hover_p.max(open_lin) };
    p.add(egui::Shape::Rect(egui::epaint::RectShape::new(
        rect,
        11.0,
        pal.hover_bg,
        egui::Stroke::new(1.0, mix_color(pal.line_strong, pal.primary, active_p)),
        egui::StrokeKind::Inside,
    )));
    p.text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        selected.clone(),
        font.clone(),
        pal.ink,
    );
    paint_chevron(
        p,
        egui::pos2(rect.right() - 12.0 - 6.0, rect.center().y),
        std::f32::consts::PI * open_lin,
        mix_color(pal.muted, pal.primary, active_p),
    );

    let mut changed = false;
    let line_h = ui
        .painter()
        .layout_no_wrap("苹方".to_owned(), font.clone(), pal.ink)
        .size()
        .y;
    let row_h = line_h + 13.0;
    let menu_w = rect.width().max(170.0);
    let inner_w = menu_w - 10.0;
    let final_pos = egui::pos2(rect.left(), rect.bottom() + 6.0);
    let popup_id = id.with("menu");
    let popup_layer = egui::LayerId::new(egui::Order::Foreground, popup_id);
    if is_open || open_lin > 0.001 {
        let e = ease_out_back(open_lin);
        let scale = 0.96 + 0.04 * e;
        let dy = -6.0 * (1.0 - e);
        let origin = egui::pos2(final_pos.x, final_pos.y);
        ctx.set_transform_layer(
            popup_layer,
            egui::emath::TSTransform {
                scaling: scale,
                translation: egui::vec2(origin.x * (1.0 - scale), origin.y * (1.0 - scale) + dy),
            },
        );
        let opacity = open_lin.clamp(0.0, 1.0);
        let area = egui::Area::new(popup_id)
            .order(egui::Order::Foreground)
            .fixed_pos(final_pos)
            .interactable(is_open)
            .show(&ctx, |ui| {
                ui.set_opacity(opacity);
                egui::Frame::new()
                    .fill(pal.menu_bg)
                    .stroke(egui::Stroke::new(1.0, pal.line_strong))
                    .corner_radius(13)
                    .inner_margin(egui::Margin::same(5))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 16],
                        blur: 38,
                        spread: 0,
                        color: rgba(40, 52, 110, 56),
                    })
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        for opt in options {
                            let (item_rect, item_resp) = ui.allocate_exact_size(
                                egui::vec2(inner_w, row_h),
                                egui::Sense::click(),
                            );
                            let hovered = item_resp.hovered();
                            if hovered {
                                ui.painter().rect_filled(item_rect, 8.0, pal.pill);
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let is_sel = *opt == selected.as_str();
                            let tick_p =
                                ctx.animate_bool_with_time(id.with(("tick", *opt)), is_sel, 0.15);
                            let txt_col = if hovered || is_sel {
                                pal.primary
                            } else {
                                pal.ink_soft
                            };
                            ui.painter().text(
                                egui::pos2(item_rect.left() + 10.0, item_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                *opt,
                                font.clone(),
                                txt_col,
                            );
                            if tick_p > 0.01 {
                                let tick_col = Color32::from_rgba_unmultiplied(
                                    pal.primary.r(),
                                    pal.primary.g(),
                                    pal.primary.b(),
                                    (255.0 * tick_p).round() as u8,
                                );
                                paint_tick(
                                    ui.painter(),
                                    egui::pos2(
                                        item_rect.right() - 10.0 - 6.5,
                                        item_rect.center().y,
                                    ),
                                    tick_col,
                                );
                            }
                            if item_resp.clicked() {
                                *selected = (*opt).to_string();
                                *open = None;
                                changed = true;
                            }
                        }
                    });
            });
        if *open == Some(key) {
            let menu_rect = area.response.rect;
            let outside = ctx.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !rect.contains(p) && !menu_rect.contains(p))
            });
            let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if outside || esc {
                *open = None;
            }
        }
    } else {
        ctx.set_transform_layer(popup_layer, egui::emath::TSTransform::IDENTITY);
    }
    changed
}

fn format_heading_num(v: f32, is_size: bool) -> String {
    if is_size {
        if (v - v.round()).abs() < 0.001 {
            format!("{}", v.round() as i32)
        } else {
            format!("{v:.1}")
        }
    } else {
        let t = format!("{v:.2}");
        t.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// 标题卡片里数值步进器的类型：各自使用对应的限幅与显示格式。
#[derive(Clone, Copy)]
enum HeadingNumKind {
    Size,
    LineHeight,
    SpaceBefore,
    SpaceAfter,
}

impl HeadingNumKind {
    fn clamp(self, v: f32) -> f32 {
        match self {
            Self::Size => HeadingStyle::clamp_num(v, true),
            Self::LineHeight => HeadingStyle::clamp_num(v, false),
            Self::SpaceBefore => HeadingStyle::clamp_spacing(v, DEFAULT_HEADING_SPACE_BEFORE),
            Self::SpaceAfter => HeadingStyle::clamp_spacing(v, DEFAULT_HEADING_SPACE_AFTER),
        }
    }

    fn format(self, v: f32) -> String {
        match self {
            Self::Size => format_heading_num(v, true),
            Self::LineHeight => format_heading_num(v, false),
            Self::SpaceBefore | Self::SpaceAfter => {
                format!("{}", self.clamp(v).round() as i32)
            }
        }
    }
}

/// 参考页 `.num-set`：− / 可输入数字 / + / 单位 的胶囊步进器。
fn heading_num_set(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    lv: u8,
    key: &'static str,
    unit: &str,
    value: &mut f32,
    kind: HeadingNumKind,
    step: f32,
    num_edit: &mut Option<(u8, &'static str, String)>,
) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let unit_font = egui::FontId::proportional(11.0);
    let unit_w = ui
        .painter()
        .layout_no_wrap(unit.to_owned(), unit_font.clone(), pal.muted)
        .size()
        .x;
    let total_w = 6.0 + 28.0 + 2.0 + 46.0 + 2.0 + 28.0 + 2.0 + 2.0 + unit_w + 8.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total_w, 32.0), egui::Sense::hover());
    ui.painter()
        .add(egui::Shape::Rect(egui::epaint::RectShape::new(
            rect,
            10.0,
            pal.pill,
            egui::Stroke::new(1.0, pal.pill_line),
            egui::StrokeKind::Inside,
        )));
    let cy = rect.center().y;
    let minus_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 3.0 + 14.0, cy),
        egui::vec2(28.0, 26.0),
    );
    let input_rect = egui::Rect::from_center_size(
        egui::pos2(minus_rect.right() + 2.0 + 23.0, cy),
        egui::vec2(46.0, 26.0),
    );
    let plus_rect = egui::Rect::from_center_size(
        egui::pos2(input_rect.right() + 2.0 + 14.0, cy),
        egui::vec2(28.0, 26.0),
    );
    let mut changed = false;
    for (which, brect, plus) in [("minus", minus_rect, false), ("plus", plus_rect, true)] {
        let bid = id.with(which);
        let resp = ui.interact(brect, bid, egui::Sense::click());
        let hover_p = ctx.animate_bool_with_time(bid.with("hover"), resp.hovered(), 0.18);
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if hover_p > 0.01 {
            let bg = Color32::from_rgba_unmultiplied(
                pal.hover_bg.r(),
                pal.hover_bg.g(),
                pal.hover_bg.b(),
                (pal.hover_bg.a() as f32 * hover_p).round() as u8,
            );
            ui.painter().rect_filled(brect, 8.0, bg);
        }
        let col = mix_color(pal.ink_soft, pal.primary, hover_p);
        let stroke = egui::Stroke::new(1.7, col);
        ui.painter().line_segment(
            [
                egui::pos2(brect.center().x - 5.0, cy),
                egui::pos2(brect.center().x + 5.0, cy),
            ],
            stroke,
        );
        if plus {
            ui.painter().line_segment(
                [
                    egui::pos2(brect.center().x, cy - 5.0),
                    egui::pos2(brect.center().x, cy + 5.0),
                ],
                stroke,
            );
        }
        if resp.clicked() {
            let nv = kind.clamp(*value + if plus { step } else { -step });
            if nv != *value {
                *value = nv;
                changed = true;
            }
            *num_edit = None;
        }
    }

    let is_editing = num_edit
        .as_ref()
        .is_some_and(|(l, k, _)| *l == lv && *k == key);
    let mut text = if is_editing {
        num_edit.take().map(|(_, _, t)| t).unwrap_or_default()
    } else {
        kind.format(*value)
    };
    let text_id = id.with("input_text");
    let focused_before = ctx.memory(|m| m.has_focus(text_id));
    if focused_before {
        let bg = pal.hover_bg;
        ui.painter().rect_filled(input_rect, 8.0, bg);
    }
    let te_resp = ui.put(
        input_rect,
        egui::TextEdit::singleline(&mut text)
            .id(text_id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_width(46.0)
            .align(egui::Align2::CENTER_CENTER)
            .font(egui::FontId::new(
                12.5,
                egui::FontFamily::Name("markd-bold".into()),
            ))
            .text_color(pal.ink)
            .cursor_at_end(false),
    );
    let focused = te_resp.has_focus();
    if focused {
        // 聚焦态：0 0 0 2px glow 焦点环。
        let g = glow_color(&pal);
        ui.painter().rect_filled(input_rect, 8.0, pal.hover_bg);
        ui.painter().rect_stroke(
            input_rect,
            8.0,
            egui::Stroke::new(2.0, g),
            egui::StrokeKind::Outside,
        );
    }
    if focused || te_resp.changed() {
        if let Ok(parsed) = text.trim().parse::<f32>() {
            let clamped = kind.clamp(parsed);
            if clamped != *value {
                *value = clamped;
                changed = true;
            }
        }
    }
    if focused {
        *num_edit = Some((lv, key, text));
    } else if focused_before || te_resp.lost_focus() {
        // 失焦：非法输入回落到当前值。
        if let Ok(parsed) = text.trim().parse::<f32>() {
            let clamped = kind.clamp(parsed);
            if clamped != *value {
                *value = clamped;
                changed = true;
            }
        }
        *num_edit = None;
    }
    let _ = ctx.animate_bool_with_time(id.with("input_focus"), focused, 0.16);
    ui.painter().text(
        egui::pos2(plus_rect.right() + 2.0 + 2.0, cy),
        egui::Align2::LEFT_CENTER,
        unit,
        unit_font,
        pal.muted,
    );
    changed
}

fn paint_align_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    align: HeadingAlign,
    color: Color32,
) {
    let c = rect.center();
    let s = 14.0 / 24.0;
    let map = |x: f32, y: f32| egui::pos2(c.x + (x - 12.0) * s, c.y + (y - 12.0) * s);
    let stroke = egui::Stroke::new(1.45, color);
    let segs: [(f32, f32, f32, f32); 3] = match align {
        HeadingAlign::Left => [
            (4.0, 6.0, 20.0, 6.0),
            (4.0, 12.0, 14.0, 12.0),
            (4.0, 18.0, 17.0, 18.0),
        ],
        HeadingAlign::Center => [
            (4.0, 6.0, 20.0, 6.0),
            (7.0, 12.0, 17.0, 12.0),
            (6.0, 18.0, 18.0, 18.0),
        ],
        HeadingAlign::Right => [
            (4.0, 6.0, 20.0, 6.0),
            (10.0, 12.0, 20.0, 12.0),
            (7.0, 18.0, 20.0, 18.0),
        ],
    };
    for (x1, y1, x2, y2) in segs {
        painter.line_segment([map(x1, y1), map(x2, y2)], stroke);
    }
}

/// 参考页 `.h-align`：三段对齐选择（左 / 中 / 右）。
fn heading_align_picker(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    value: &mut HeadingAlign,
) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::hover());
    ui.painter()
        .add(egui::Shape::Rect(egui::epaint::RectShape::new(
            rect,
            10.0,
            pal.pill,
            egui::Stroke::new(1.0, pal.pill_line),
            egui::StrokeKind::Inside,
        )));
    let inner = rect.shrink(2.5);
    let gap = 3.0;
    let bw = ((inner.width() - gap * 2.0) / 3.0).max(24.0);
    let mut changed = false;
    for (i, a) in HeadingAlign::ALL.iter().enumerate() {
        let x = inner.left() + i as f32 * (bw + gap);
        let brect =
            egui::Rect::from_min_size(egui::pos2(x, inner.top()), egui::vec2(bw, inner.height()));
        let bid = id.with(a.key());
        let resp = ui.interact(brect, bid, egui::Sense::click());
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let on = *value == *a;
        let on_p = ctx.animate_bool_with_time(bid.with("on"), on, 0.18);
        let hover_p = ctx.animate_bool_with_time(bid.with("hover"), resp.hovered() && !on, 0.18);
        if on_p > 0.01 {
            let bg = Color32::from_rgba_unmultiplied(
                pal.hover_bg.r(),
                pal.hover_bg.g(),
                pal.hover_bg.b(),
                (pal.hover_bg.a() as f32 * on_p).round() as u8,
            );
            ui.painter().rect_filled(brect, 8.0, bg);
            ui.painter().rect_filled(
                brect.translate(egui::vec2(0.0, 2.0)).expand(0.5),
                8.0,
                rgba(40, 52, 110, (34.0 * on_p) as u8),
            );
        }
        let col = mix_color(
            mix_color(pal.ink_soft, pal.primary, hover_p),
            pal.primary,
            on_p,
        );
        paint_align_icon(ui.painter(), brect, *a, col);
        if resp.clicked() && *value != *a {
            *value = *a;
            changed = true;
        }
    }
    changed
}

/// 参考页 `.h-toggles .h-toggle`：等宽卡片，左文字右拨动开关。
fn heading_toggle_card(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    label: &str,
    value: &mut bool,
) -> bool {
    let pal = settings_palette(theme);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::hover());
    ui.painter()
        .add(egui::Shape::Rect(egui::epaint::RectShape::new(
            rect,
            10.0,
            pal.pill,
            egui::Stroke::new(1.0, pal.line),
            egui::StrokeKind::Inside,
        )));
    let mut changed = false;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(egui::vec2(11.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.label(RichText::new(label).size(12.0).strong().color(pal.ink_soft));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                changed |= toggle_switch(ui, theme, id.with("sw"), value);
            });
        },
    );
    changed
}

fn heading_reset_button(ui: &mut egui::Ui, theme: &Theme, id: egui::Id) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let text = "重置此级";
    let font = egui::FontId::proportional(11.0);
    let tw = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), pal.ink_soft)
        .size()
        .x;
    let w = tw + 18.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 24.0), egui::Sense::click());
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hov = ctx.animate_bool_with_time(id, resp.hovered(), 0.18);
    let border = mix_color(pal.pill_line, pal.primary, hov);
    let fill = mix_color(pal.pill, pal.hover_bg, hov);
    let fg = mix_color(pal.ink_soft, pal.primary, hov);
    ui.painter()
        .add(egui::Shape::Rect(egui::epaint::RectShape::new(
            rect,
            8.0,
            fill,
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        )));
    ui.painter()
        .text(rect.center(), egui::Align2::CENTER_CENTER, text, font, fg);
    resp.clicked()
}

fn format_para_num(v: f32, key: &'static str) -> String {
    match key {
        "size" => {
            if (v - v.round()).abs() < 0.001 {
                format!("{}", v.round() as i32)
            } else {
                format!("{v:.1}")
            }
        }
        "lh" => {
            let t = format!("{v:.2}");
            t.trim_end_matches('0').trim_end_matches('.').to_string()
        }
        _ => format!("{}", v.round() as i32),
    }
}

fn clamp_para_num(key: &'static str, v: f32) -> f32 {
    match key {
        "size" => ParagraphStyle::clamp_size(v),
        "lh" => ParagraphStyle::clamp_lh(v),
        "spacing" => ParagraphStyle::clamp_spacing(v),
        _ => ParagraphStyle::clamp_indent(v),
    }
}

fn default_para_num(key: &'static str) -> f32 {
    let d = default_paragraph_style();
    match key {
        "size" => d.size,
        "lh" => d.lh,
        "spacing" => d.spacing,
        _ => d.indent,
    }
}

fn para_step(key: &'static str) -> f32 {
    match key {
        "size" => 0.5,
        "lh" => 0.05,
        _ => 1.0,
    }
}

/// 参考页 `.p-head` 右侧的「恢复默认」小按钮（高 28、圆角 9、字号 11）。
fn paragraph_reset_button(ui: &mut egui::Ui, theme: &Theme, id: egui::Id, text: &str) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let font = egui::FontId::proportional(11.0);
    let tw = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), pal.ink_soft)
        .size()
        .x;
    let w = tw + 22.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 28.0), egui::Sense::click());
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hov = ctx.animate_bool_with_time(id, resp.hovered(), 0.18);
    let border = mix_color(pal.pill_line, pal.primary, hov);
    let fill = mix_color(pal.pill, pal.hover_bg, hov);
    let fg = mix_color(pal.ink_soft, pal.primary, hov);
    ui.painter()
        .add(egui::Shape::Rect(egui::epaint::RectShape::new(
            rect,
            9.0,
            fill,
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        )));
    ui.painter()
        .text(rect.center(), egui::Align2::CENTER_CENTER, text, font, fg);
    resp.clicked()
}

/// 参考页 `.p-glabel`：渐变小圆点 + 发光环 + 分组标题 + 浅色提示。
fn paragraph_group_label(ui: &mut egui::Ui, theme: &Theme, title: &str, hint: &str) {
    let pal = settings_palette(theme);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(11.0, 15.0), egui::Sense::hover());
        let c = dot_rect.center();
        ui.painter().circle_filled(
            c,
            5.5,
            Color32::from_rgba_unmultiplied(pal.primary.r(), pal.primary.g(), pal.primary.b(), 26),
        );
        let dot = egui::Rect::from_center_size(c, egui::vec2(5.0, 5.0));
        paint_gradient_rounded(ui.painter(), dot, 2.5, pal.primary, pal.primary2);
        ui.label(RichText::new(title).size(10.5).strong().color(pal.muted));
        ui.label(
            RichText::new(hint)
                .size(10.5)
                .color(Color32::from_rgba_unmultiplied(
                    pal.muted.r(),
                    pal.muted.g(),
                    pal.muted.b(),
                    199,
                )),
        );
    });
    ui.add_space(6.0);
}

/// 参考页 `.p-font .sel-btn`：高 40 圆角 12，左侧 24×24 字体图标 + 字体名 + 下拉箭头。
fn paragraph_font_select(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    key: &'static str,
    icon: &'static str,
    open: &mut Option<&'static str>,
    selected: &mut String,
    options: &[&'static str],
) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let font = egui::FontId::proportional(12.5);
    let is_open = *open == Some(key);
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 40.0), egui::Sense::click());
    if resp.clicked() {
        *open = if is_open { None } else { Some(key) };
    }
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let open_lin = ctx.animate_bool_with_time(id.with("open"), is_open, 0.22);
    let hover_p = ctx.animate_bool_with_time(id.with("hover"), resp.hovered() && !is_open, 0.18);
    let active_p = if is_open { 1.0 } else { hover_p.max(open_lin) };
    let p = ui.painter();
    p.add(egui::Shape::Rect(egui::epaint::RectShape::new(
        rect,
        12.0,
        mix_color(pal.pill, pal.hover_bg, active_p),
        egui::Stroke::new(1.0, mix_color(pal.pill_line, pal.primary, active_p * 0.42)),
        egui::StrokeKind::Inside,
    )));
    // 左侧 24×24 小方块：字体图标「中」/「Aa」。
    let ic_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 10.0 + 12.0, rect.center().y),
        egui::vec2(24.0, 24.0),
    );
    p.add(egui::Shape::Rect(egui::epaint::RectShape::new(
        ic_rect,
        7.0,
        pal.card,
        egui::Stroke::new(1.0, pal.line),
        egui::StrokeKind::Inside,
    )));
    p.text(
        ic_rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::new(
            if icon == "Aa" { 9.5 } else { 11.0 },
            egui::FontFamily::Name("markd-bold".into()),
        ),
        pal.primary,
    );
    p.text(
        egui::pos2(ic_rect.right() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        selected.clone(),
        font.clone(),
        pal.ink,
    );
    paint_chevron(
        p,
        egui::pos2(rect.right() - 10.0 - 6.0, rect.center().y),
        std::f32::consts::PI * open_lin,
        mix_color(pal.muted, pal.primary, active_p),
    );

    let mut changed = false;
    let line_h = ui
        .painter()
        .layout_no_wrap("苹方".to_owned(), font.clone(), pal.ink)
        .size()
        .y;
    let row_h = line_h + 16.0;
    let menu_w = rect.width().max(170.0);
    let inner_w = menu_w - 12.0;
    let final_pos = egui::pos2(rect.left(), rect.bottom() + 7.0);
    let popup_id = id.with("menu");
    let popup_layer = egui::LayerId::new(egui::Order::Foreground, popup_id);
    if is_open || open_lin > 0.001 {
        let e = ease_out_back(open_lin);
        let scale = 0.96 + 0.04 * e;
        let dy = -6.0 * (1.0 - e);
        ctx.set_transform_layer(
            popup_layer,
            egui::emath::TSTransform {
                scaling: scale,
                translation: egui::vec2(
                    final_pos.x * (1.0 - scale),
                    final_pos.y * (1.0 - scale) + dy,
                ),
            },
        );
        let opacity = open_lin.clamp(0.0, 1.0);
        let area = egui::Area::new(popup_id)
            .order(egui::Order::Foreground)
            .fixed_pos(final_pos)
            .interactable(is_open)
            .show(&ctx, |ui| {
                ui.set_opacity(opacity);
                egui::Frame::new()
                    .fill(pal.menu_bg)
                    .stroke(egui::Stroke::new(1.0, pal.line_strong))
                    .corner_radius(13)
                    .inner_margin(egui::Margin::same(5))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 16],
                        blur: 38,
                        spread: 0,
                        color: rgba(40, 52, 110, 56),
                    })
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        for opt in options {
                            let (item_rect, item_resp) = ui.allocate_exact_size(
                                egui::vec2(inner_w, row_h),
                                egui::Sense::click(),
                            );
                            let hovered = item_resp.hovered();
                            if hovered {
                                ui.painter().rect_filled(item_rect, 8.0, pal.pill);
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let is_sel = *opt == selected.as_str();
                            let tick_p =
                                ctx.animate_bool_with_time(id.with(("tick", *opt)), is_sel, 0.15);
                            let txt_col = if hovered || is_sel {
                                pal.primary
                            } else {
                                pal.ink_soft
                            };
                            ui.painter().text(
                                egui::pos2(item_rect.left() + 10.0, item_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                *opt,
                                font.clone(),
                                txt_col,
                            );
                            if tick_p > 0.01 {
                                let tick_col = Color32::from_rgba_unmultiplied(
                                    pal.primary.r(),
                                    pal.primary.g(),
                                    pal.primary.b(),
                                    (255.0 * tick_p).round() as u8,
                                );
                                paint_tick(
                                    ui.painter(),
                                    egui::pos2(
                                        item_rect.right() - 10.0 - 6.5,
                                        item_rect.center().y,
                                    ),
                                    tick_col,
                                );
                            }
                            if item_resp.clicked() {
                                *selected = (*opt).to_string();
                                *open = None;
                                changed = true;
                            }
                        }
                    });
            });
        if *open == Some(key) {
            let menu_rect = area.response.rect;
            let outside = ctx.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !rect.contains(p) && !menu_rect.contains(p))
            });
            let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if outside || esc {
                *open = None;
            }
        }
    } else {
        ctx.set_transform_layer(popup_layer, egui::emath::TSTransform::IDENTITY);
    }
    changed
}

/// 参考页 `.p-metrics .num-set`：高 40 胶囊 + 26×30 步进按钮 + 30 高输入框 + 单位。
fn paragraph_num_set(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    key: &'static str,
    unit: &str,
    value: &mut f32,
    num_edit: &mut Option<(&'static str, String)>,
) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let step = para_step(key);
    let clamp = |v: f32| clamp_para_num(key, v);
    let unit_font = egui::FontId::proportional(11.0);
    let unit_w = ui
        .painter()
        .layout_no_wrap(unit.to_owned(), unit_font.clone(), pal.muted)
        .size()
        .x;
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::hover());
    ui.painter()
        .add(egui::Shape::Rect(egui::epaint::RectShape::new(
            rect,
            12.0,
            pal.pill,
            egui::Stroke::new(1.0, pal.pill_line),
            egui::StrokeKind::Inside,
        )));
    let cy = rect.center().y;
    let pad = 4.0;
    let btn_h = 30.0;
    let minus_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + pad, cy - btn_h / 2.0),
        egui::vec2(26.0, btn_h),
    );
    let unit_left = rect.right() - pad - 5.0 - unit_w;
    let plus_rect = egui::Rect::from_min_size(
        egui::pos2(unit_left - 3.0 - 26.0, cy - btn_h / 2.0),
        egui::vec2(26.0, btn_h),
    );
    let input_rect = egui::Rect::from_min_max(
        egui::pos2(minus_rect.right() + 2.0, cy - btn_h / 2.0),
        egui::pos2(plus_rect.left() - 2.0, cy + btn_h / 2.0),
    );

    let mut changed = false;
    for (which, brect, plus) in [("minus", minus_rect, false), ("plus", plus_rect, true)] {
        let bid = id.with(which);
        let resp = ui.interact(brect, bid, egui::Sense::click());
        let hover_p = ctx.animate_bool_with_time(bid.with("hover"), resp.hovered(), 0.18);
        let press_p =
            ctx.animate_bool_with_time(bid.with("press"), resp.is_pointer_button_down_on(), 0.1);
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let brect = brect.shrink(1.5 * press_p);
        if hover_p > 0.01 {
            ui.painter().add(
                egui::epaint::RectShape::filled(
                    brect.translate(egui::vec2(0.0, 2.0)),
                    8.0,
                    rgba(40, 52, 110, (28.0 * hover_p) as u8),
                )
                .with_blur_width(6.0),
            );
            let bg = Color32::from_rgba_unmultiplied(
                pal.card.r(),
                pal.card.g(),
                pal.card.b(),
                (pal.card.a() as f32 * hover_p).round() as u8,
            );
            ui.painter().rect_filled(brect, 8.0, bg);
        }
        let col = mix_color(pal.ink_soft, pal.primary, hover_p);
        let stroke = egui::Stroke::new(1.7, col);
        ui.painter().line_segment(
            [
                egui::pos2(brect.center().x - 5.0, brect.center().y),
                egui::pos2(brect.center().x + 5.0, brect.center().y),
            ],
            stroke,
        );
        if plus {
            ui.painter().line_segment(
                [
                    egui::pos2(brect.center().x, brect.center().y - 5.0),
                    egui::pos2(brect.center().x, brect.center().y + 5.0),
                ],
                stroke,
            );
        }
        if resp.clicked() {
            let nv = clamp(*value + if plus { step } else { -step });
            if (nv - *value).abs() > 0.0001 {
                *value = nv;
                changed = true;
            }
            if num_edit.as_ref().is_some_and(|(k, _)| *k == key) {
                *num_edit = None;
            }
        }
    }

    let is_editing = num_edit.as_ref().is_some_and(|(k, _)| *k == key);
    let mut text = if is_editing {
        num_edit.take().map(|(_, t)| t).unwrap_or_default()
    } else {
        format_para_num(*value, key)
    };
    let text_id = id.with("input_text");
    let focused_before = ctx.memory(|m| m.has_focus(text_id));
    let hovered = ctx
        .pointer_hover_pos()
        .is_some_and(|p| input_rect.contains(p));
    let focus_p = ctx.animate_bool_with_time(id.with("input_focus"), focused_before, 0.16);
    let hover_p =
        ctx.animate_bool_with_time(id.with("input_hover"), hovered && !focused_before, 0.16);
    // 输入框：卡片底 + 细描边；悬停加深描边；聚焦主题描边 + 外发光圈。
    ui.painter().rect_filled(input_rect, 8.0, pal.card);
    ui.painter().rect_stroke(
        input_rect,
        8.0,
        egui::Stroke::new(
            1.0,
            mix_color(
                mix_color(pal.line, pal.line_strong, hover_p),
                pal.primary,
                focus_p,
            ),
        ),
        egui::StrokeKind::Inside,
    );
    if focus_p > 0.01 {
        let g = glow_color(&pal);
        let glow = Color32::from_rgba_unmultiplied(
            g.r(),
            g.g(),
            g.b(),
            (g.a() as f32 * focus_p).round() as u8,
        );
        ui.painter().rect_stroke(
            input_rect.expand(2.5),
            9.5,
            egui::Stroke::new(2.5, glow),
            egui::StrokeKind::Outside,
        );
    }
    let te_resp = ui.put(
        input_rect,
        egui::TextEdit::singleline(&mut text)
            .id(text_id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_width(input_rect.width())
            .align(egui::Align2::CENTER_CENTER)
            .font(egui::FontId::new(
                13.0,
                egui::FontFamily::Name("markd-bold".into()),
            ))
            .text_color(pal.ink)
            .cursor_at_end(false),
    );
    let focused = te_resp.has_focus();
    if (focused || te_resp.changed())
        && let Ok(parsed) = text.trim().parse::<f32>()
    {
        let clamped = clamp(parsed);
        if (clamped - *value).abs() > 0.0001 {
            *value = clamped;
            changed = true;
        }
    }
    if focused {
        *num_edit = Some((key, text));
    } else if focused_before || te_resp.lost_focus() {
        // 失焦：非法输入回落到参考页默认值，合法值按字段约束收敛。
        let fallback = match text.trim().parse::<f32>() {
            Ok(v) => clamp(v),
            Err(_) => default_para_num(key),
        };
        if (fallback - *value).abs() > 0.0001 {
            *value = fallback;
            changed = true;
        }
        if num_edit.as_ref().is_some_and(|(k, _)| *k == key) {
            *num_edit = None;
        }
    }
    let _ = ctx.animate_bool_with_time(id.with("input_focus"), focused, 0.16);
    ui.painter().text(
        egui::pos2(unit_left, cy),
        egui::Align2::LEFT_CENTER,
        unit,
        unit_font,
        pal.muted,
    );
    changed
}

/// 参考页 `.p-format .h-align`：高 40 圆角 12，三段按钮高 30 圆角 8，
/// 选中项为卡片底 + 阴影 + 内描边。
fn paragraph_align_picker(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    value: &mut HeadingAlign,
) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 40.0), egui::Sense::hover());
    ui.painter()
        .add(egui::Shape::Rect(egui::epaint::RectShape::new(
            rect,
            12.0,
            pal.pill,
            egui::Stroke::new(1.0, pal.pill_line),
            egui::StrokeKind::Inside,
        )));
    let inner = rect.shrink(4.0);
    let gap = 3.0;
    let bw = ((inner.width() - gap * 2.0) / 3.0).max(24.0);
    let mut changed = false;
    for (i, a) in HeadingAlign::ALL.iter().enumerate() {
        let x = inner.left() + i as f32 * (bw + gap);
        let brect =
            egui::Rect::from_min_size(egui::pos2(x, inner.top()), egui::vec2(bw, inner.height()));
        let bid = id.with(a.key());
        let resp = ui.interact(brect, bid, egui::Sense::click());
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let on = *value == *a;
        let on_p = ctx.animate_bool_with_time(bid.with("on"), on, 0.18);
        let hover_p = ctx.animate_bool_with_time(bid.with("hover"), resp.hovered() && !on, 0.18);
        if on_p > 0.01 {
            ui.painter().add(
                egui::epaint::RectShape::filled(
                    brect.translate(egui::vec2(0.0, 2.0)),
                    8.0,
                    rgba(40, 52, 110, (30.0 * on_p) as u8),
                )
                .with_blur_width(8.0),
            );
            let on_bg = if pal.dark { pal.hover_bg } else { pal.card };
            let bg = Color32::from_rgba_unmultiplied(
                on_bg.r(),
                on_bg.g(),
                on_bg.b(),
                (on_bg.a() as f32 * on_p).round() as u8,
            );
            ui.painter().rect_filled(brect, 8.0, bg);
            ui.painter().rect_stroke(
                brect,
                8.0,
                egui::Stroke::new(
                    1.0,
                    rgba(
                        pal.line.r(),
                        pal.line.g(),
                        pal.line.b(),
                        (pal.line.a() as f32 * on_p) as u8,
                    ),
                ),
                egui::StrokeKind::Inside,
            );
        }
        let col = mix_color(
            mix_color(pal.ink_soft, pal.primary, hover_p),
            pal.primary,
            on_p,
        );
        paint_align_icon(ui.painter(), brect, *a, col);
        if resp.clicked() && *value != *a {
            *value = *a;
            changed = true;
        }
    }
    changed
}

/// 参考页 `.p-style`：高 40 圆角 12 的加粗 / 下划线 / 斜体切换按钮。
/// 图标为 22×22 圆角 7 小方块；选中态切主题渐变底 + 白字，悬停上浮 1px。
fn paragraph_style_toggle(
    ui: &mut egui::Ui,
    theme: &Theme,
    id: egui::Id,
    label: &str,
    value: &mut bool,
) -> bool {
    let pal = settings_palette(theme);
    let ctx = ui.ctx().clone();
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 40.0), egui::Sense::click());
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let on_p = ctx.animate_bool_with_time(id.with("on"), *value, 0.18);
    let hover_p = ctx.animate_bool_with_time(id.with("hover"), resp.hovered() && !*value, 0.18);
    let press_p =
        ctx.animate_bool_with_time(id.with("press"), resp.is_pointer_button_down_on(), 0.1);
    // 按压缩放到 0.97；悬停整体上浮 1px。
    let scale = 1.0 - 0.03 * press_p;
    let rect = egui::Rect::from_center_size(
        rect.center() + egui::vec2(0.0, -1.0 * hover_p),
        rect.size() * scale,
    );
    // 选中态阴影：0 6px 16px -8px glow。
    if on_p > 0.01 {
        let g = glow_color(&pal);
        ui.painter().add(
            egui::epaint::RectShape::filled(
                rect.translate(egui::vec2(0.0, 4.0)),
                12.0,
                Color32::from_rgba_unmultiplied(
                    g.r(),
                    g.g(),
                    g.b(),
                    (g.a() as f32 * on_p).round() as u8,
                ),
            )
            .with_blur_width(12.0),
        );
    }
    let base_fill = mix_color(pal.pill, pal.hover_bg, hover_p);
    let on_fill = if pal.dark {
        mix_color(pal.hover_bg, pal.primary, 0.16)
    } else {
        mix_color(pal.card, pal.primary, 0.08)
    };
    let fill = mix_color(base_fill, on_fill, on_p);
    let border = mix_color(
        mix_color(
            pal.pill_line,
            mix_color(pal.line, pal.primary, 0.38),
            hover_p,
        ),
        pal.primary,
        on_p,
    );
    ui.painter()
        .add(egui::Shape::Rect(egui::epaint::RectShape::new(
            rect,
            12.0,
            fill,
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        )));
    let text_col = mix_color(
        mix_color(pal.ink_soft, pal.primary, hover_p),
        pal.primary,
        on_p,
    );
    let label_font = egui::FontId::new(12.0, egui::FontFamily::Name("markd-bold".into()));
    let lw = ui
        .painter()
        .layout_no_wrap(label.to_owned(), label_font.clone(), text_col)
        .size()
        .x;
    let total_w = 22.0 + 7.0 + lw;
    let start_x = rect.center().x - total_w / 2.0;
    let ic_rect = egui::Rect::from_min_size(
        egui::pos2(start_x, rect.center().y - 11.0),
        egui::vec2(22.0, 22.0),
    );
    let icon_on = on_p > 0.5;
    if on_p > 0.01 {
        ui.painter().add(
            egui::epaint::RectShape::filled(
                ic_rect.translate(egui::vec2(0.0, 2.0)),
                7.0,
                Color32::from_rgba_unmultiplied(
                    pal.primary.r(),
                    pal.primary.g(),
                    pal.primary.b(),
                    ((if pal.dark { 70.0 } else { 46.0 }) * on_p) as u8,
                ),
            )
            .with_blur_width(6.0),
        );
        // 渐变只在 0→1 之间淡入，浅色时底色平滑切换。
        let c0 = mix_color(pal.card, pal.primary, on_p);
        let c1 = mix_color(pal.card, pal.primary2, on_p);
        paint_gradient_rounded(ui.painter(), ic_rect, 7.0, c0, c1);
    } else {
        ui.painter().rect_filled(ic_rect, 7.0, pal.card);
        ui.painter().rect_stroke(
            ic_rect,
            7.0,
            egui::Stroke::new(1.0, pal.line),
            egui::StrokeKind::Inside,
        );
    }
    let glyph_col = if icon_on {
        Color32::WHITE
    } else {
        mix_color(pal.ink_soft, pal.primary, hover_p)
    };
    let glyph_font = egui::FontId::new(11.5, egui::FontFamily::Name("markd-hb-ali-georgia".into()));
    match label {
        "加粗" => {
            ui.painter().text(
                ic_rect.center(),
                egui::Align2::CENTER_CENTER,
                "B",
                glyph_font,
                glyph_col,
            );
        }
        "下划线" => {
            ui.painter().text(
                egui::pos2(ic_rect.center().x, ic_rect.center().y - 1.2),
                egui::Align2::CENTER_CENTER,
                "U",
                glyph_font,
                glyph_col,
            );
            ui.painter().line_segment(
                [
                    egui::pos2(ic_rect.center().x - 3.8, ic_rect.center().y + 4.7),
                    egui::pos2(ic_rect.center().x + 3.8, ic_rect.center().y + 4.7),
                ],
                egui::Stroke::new(1.5, glyph_col),
            );
        }
        _ => {
            // 斜体 I：衬线斜体（顶 / 底衬线 + 倾斜主干），不依赖字体是否带 italic 字形。
            let c = ic_rect.center();
            let st = egui::Stroke::new(1.45, glyph_col);
            ui.painter().line_segment(
                [
                    egui::pos2(c.x + 1.3, c.y - 4.6),
                    egui::pos2(c.x - 1.3, c.y + 4.6),
                ],
                st,
            );
            ui.painter().line_segment(
                [
                    egui::pos2(c.x - 2.2, c.y - 4.6),
                    egui::pos2(c.x + 3.2, c.y - 4.6),
                ],
                st,
            );
            ui.painter().line_segment(
                [
                    egui::pos2(c.x - 3.2, c.y + 4.6),
                    egui::pos2(c.x + 2.2, c.y + 4.6),
                ],
                st,
            );
        }
    }
    ui.painter().text(
        egui::pos2(ic_rect.right() + 7.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        label_font,
        text_col,
    );
    let mut changed = false;
    if resp.clicked() {
        *value = !*value;
        changed = true;
    }
    changed
}

/// `LayoutJob::halign` 非左对齐时，galley 里的字形会相对局部原点向左/右平移
/// （居中时以 0 为中线、右对齐时以 0 为右缘）。直接用 `painter.galley` 画到
/// 内容区左边会整段跑出预览框，所以按对齐方式给出真正的绘制原点。
fn aligned_galley_x(align: HeadingAlign, content_left: f32, content_right: f32) -> f32 {
    match align {
        HeadingAlign::Left => content_left,
        HeadingAlign::Center => (content_left + content_right) * 0.5,
        HeadingAlign::Right => content_right,
    }
}

fn paragraph_preview_galley(
    ui: &egui::Ui,
    text: &str,
    style: &ParagraphStyle,
    width: f32,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    job.wrap.break_anywhere = true;
    let fmt = egui::text::TextFormat {
        font_id: egui::FontId::new(style.size, style.font_family()),
        color,
        italics: style.italic,
        underline: if style.underline {
            egui::Stroke::new(1.0, color)
        } else {
            egui::Stroke::NONE
        },
        line_height: Some(style.size * style.lh),
        ..Default::default()
    };
    job.append(text, style.indent * style.size, fmt);
    job.halign = style.align.egui_align();
    ui.ctx().fonts_mut(|f| f.layout_job(job))
}

fn paint_dashed_rect(painter: &egui::Painter, rect: egui::Rect, stroke: egui::Stroke) {
    let dash = 4.0;
    let gap = 3.0;
    let dash_line = |a: egui::Pos2, b: egui::Pos2| {
        let len = (b - a).length();
        if len <= 0.0 {
            return;
        }
        let dir = (b - a) / len;
        let mut t = 0.0;
        while t < len {
            let e = (t + dash).min(len);
            painter.line_segment([a + dir * t, a + dir * e], stroke);
            t += dash + gap;
        }
    };
    let r = rect;
    dash_line(
        egui::pos2(r.left(), r.top()),
        egui::pos2(r.right(), r.top()),
    );
    dash_line(
        egui::pos2(r.right(), r.bottom()),
        egui::pos2(r.left(), r.bottom()),
    );
    dash_line(
        egui::pos2(r.left(), r.bottom()),
        egui::pos2(r.left(), r.top()),
    );
    dash_line(
        egui::pos2(r.right(), r.top()),
        egui::pos2(r.right(), r.bottom()),
    );
}

/// 设置窗口右上角关闭 ×（参考页 `.dlg .x`）：30×30、圆角 9、悬停 pill 底 + 主题色 + 90° 回弹旋转。
fn settings_close_button(ctx: &egui::Context, theme: &Theme, dialog: egui::Rect) -> bool {
    let pal = settings_palette(theme);
    let id = egui::Id::NULL.with("settings_dialog_close");
    // macOS 下右上角关闭 × 收进自定义标题栏（30×30 正好占满 30pt 高标题栏）；
    // 其它平台仍浮在原生标题栏下方的右上角。
    let close_top = if cfg!(target_os = "macos") {
        dialog.top()
    } else {
        dialog.top() + 14.0
    };
    let pos = egui::pos2(dialog.right() - 14.0 - 30.0, close_top);
    let mut clicked = false;
    egui::Area::new(id.with("area"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let lin = ctx.animate_bool_with_time(id, resp.hovered(), 0.3);
            let e = ease_out_back(lin);
            let p = ui.painter();
            if lin > 0.01 {
                let bg = pal.pill;
                let col = Color32::from_rgba_unmultiplied(
                    bg.r(),
                    bg.g(),
                    bg.b(),
                    (bg.a() as f32 * lin.clamp(0.0, 1.0)).round() as u8,
                );
                p.rect_filled(rect, 9.0, col);
            }
            let col = mix_color(pal.muted, pal.primary, lin.clamp(0.0, 1.0));
            let center = rect.center();
            let a = std::f32::consts::FRAC_PI_2 * e;
            let (s, c) = a.sin_cos();
            let rot =
                |x: f32, y: f32| egui::pos2(center.x + x * c - y * s, center.y + x * s + y * c);
            let h = 3.75_f32;
            let stroke = egui::Stroke::new(1.3, col);
            p.line_segment([rot(-h, -h), rot(h, h)], stroke);
            p.line_segment([rot(h, -h), rot(-h, h)], stroke);
            if resp.clicked() {
                clicked = true;
            }
        });
    clicked
}

/// 一行分区标题：说明收进标题旁的 `?` 悬停提示，不再单独占一行。
fn section(ui: &mut egui::Ui, theme: &Theme, title: &str, desc: &str) {
    let pal = settings_palette(theme);
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let r = ui.label(RichText::new(title).size(15.0).strong().color(pal.ink));
        if !desc.is_empty() {
            let r = r.on_hover_text(desc);
            ui.add_space(6.0);
            setting_help_badge(ui, theme, desc, r.hovered());
        }
    });
    ui.add_space(4.0);
}

/// 设置窗口的副视口 Id。同时只开一个，所以固定。
fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("settings")
}

/// 独立系统窗口的参数。`inner_size` 只是新建时的初始尺寸，之后由系统记住用户拉成的尺寸；
/// 最小宽度按「220 导航 + 图床那行 300pt 输入框 + 边距」算，再窄就要裁掉控件。
/// 设置窗口是独立副视口，而主程序关闭了 eframe 的 `clipboard_shortcuts`（为了接管
/// 主编辑区的图片粘贴）。主窗口的快捷键处理只作用于主视口，收不到设置窗口里的
/// ⌘/Ctrl+C/X/V，结果 API Key 等输入框既粘不进也复制不出。这里在设置视口内把
/// 这些按键还原成 egui 的 Copy/Cut/Paste 虚拟事件。
fn settings_viewport_clipboard_shortcuts(ui: &egui::Ui) {
    let mac = cfg!(target_os = "macos");
    let (has_copy, has_cut, has_paste) = ui.ctx().input(|i| {
        (
            i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
            i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
            i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))),
        )
    });
    let (mut want_copy, mut want_cut, mut want_paste) = (false, false, false);
    ui.ctx().input_mut(|i| {
        i.events.retain(|e| match e {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if !modifiers.alt && (modifiers.command || (mac && modifiers.ctrl)) => match key {
                egui::Key::C if !modifiers.shift => {
                    if !has_copy {
                        want_copy = true;
                    }
                    false
                }
                egui::Key::X if !modifiers.shift => {
                    if !has_cut {
                        want_cut = true;
                    }
                    false
                }
                egui::Key::V => {
                    if !has_paste {
                        want_paste = true;
                    }
                    false
                }
                _ => true,
            },
            _ => true,
        });
        if want_copy {
            i.events.push(egui::Event::Copy);
        }
        if want_cut {
            i.events.push(egui::Event::Cut);
        }
    });
    if want_paste {
        if let Ok(mut clipboard) = arboard::Clipboard::new() {
            if let Ok(text) = clipboard.get_text() {
                let text = text.replace("\r\n", "\n");
                if !text.is_empty() {
                    ui.ctx()
                        .input_mut(|i| i.events.push(egui::Event::Paste(text)));
                }
            }
        }
    }
}

fn viewport_builder() -> egui::ViewportBuilder {
    let builder = egui::ViewportBuilder::default()
        .with_title("设置")
        .with_inner_size([900.0, 600.0])
        .with_min_inner_size([700.0, 380.0])
        .with_resizable(true);
    // macOS 下不再让系统画一条深色原生标题栏：把内容延伸到顶部，由设置窗口
    // 自己画与主题一致的标题栏（红绿灯浮在左端），浅色主题下不再出现大黑框。
    #[cfg(target_os = "macos")]
    {
        builder
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder
    }
}

/// 设置窗口自定义标题栏高度（仅 macOS 使用；对齐系统红绿灯所在的标准行高）。
#[cfg(target_os = "macos")]
const TITLEBAR_H: f32 = 30.0;

/// 底部操作条高度与按钮高度：紧凑居中，给内容区让出更多纵向空间。
const SETTINGS_FOOTER_H: f32 = 50.0;
const SETTINGS_FOOTER_BTN_H: f32 = 30.0;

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

/// 模拟的用户资料。后续接入真实登录后，由账号服务替换这里的数据来源。
#[derive(Clone, Debug, PartialEq, Eq)]
struct MockProfile {
    nickname: String,
    account: String,
    /// 模拟头像配色档位（0..4），后续可替换成用户上传的头像图片。
    avatar_variant: u8,
}

impl Default for MockProfile {
    fn default() -> Self {
        Self {
            nickname: "Aurelianus".to_string(),
            account: "aurelianus".to_string(),
            avatar_variant: 0,
        }
    }
}

const PROFILE_ACCOUNT_MIN: usize = 4;
const PROFILE_ACCOUNT_MAX: usize = 16;

fn profile_account_valid(account: &str) -> bool {
    let n = account.chars().count();
    (PROFILE_ACCOUNT_MIN..=PROFILE_ACCOUNT_MAX).contains(&n)
        && account
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn profile_initial(nickname: &str) -> String {
    nickname
        .trim()
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "M".to_string())
}

#[derive(Default)]
pub struct Settings {
    pub open: bool,
    page: Option<Page>,
    /// 导航顶部的搜索框内容。
    query: String,
    /// 搜索命中后要定位的设置项标题；只在跳转那一帧生效（每帧开头 take 掉）。
    focus: Option<String>,
    /// 常规页语言下拉是否展开（自绘胶囊下拉，独立于 egui ComboBox）。
    lang_open: bool,
    /// 常规页「默认打开应用」本次勾选：None 等价于默认勾选。
    assoc_md: Option<bool>,
    assoc_markdown: Option<bool>,
    /// 最近一次检查 / 设置默认应用的结果，用于卡片底部状态行。
    assoc_report: Option<AssociationReport>,
    /// 标题样式页当前选中的 H1–H6（1 起）。
    heading_level: u8,
    /// 标题页字体下拉当前展开的字段："cjk" / "latin"。
    heading_font_open: Option<&'static str>,
    /// 标题页正在输入的步进器：(级别, "size"/"lh", 输入缓冲)。
    heading_num_edit: Option<(u8, &'static str, String)>,
    /// 段落页字体下拉当前展开的字段："cjk" / "latin"。
    para_font_open: Option<&'static str>,
    /// 高级页「行内代码 → 默认样式」下拉是否展开。
    inline_style_open: bool,
    /// 段落页正在输入的步进器：(字段, 输入缓冲)。
    para_num_edit: Option<(&'static str, String)>,
    /// 后台「测试上传」的结果通道：网络请求不能阻塞 UI 线程。
    host_test: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    host_test_status: String,
    /// 左侧导航的图标纹理缓存（SVG 首次显示时栅格化）。
    icons: crate::icons::IconCache,
    /// 模拟的用户资料（登录功能接入前的占位数据）。
    profile: MockProfile,
    /// 个人资料页的编辑草稿：(昵称, 账号, 头像档位)；离开页面时丢弃未保存修改。
    profile_draft: Option<(String, String, u8)>,
    /// 本次编辑是否已点「完成」保存。
    profile_saved: bool,
    /// 左侧导航分组的折叠状态（false = 展开）。仅在本次运行内保留。
    collapsed_groups: [bool; 5],
    /// 智能体页从 `~/.markd/acp/config.json` 读出的配置缓存（打开设置/进入页面时重读）。
    acp_config: Option<AcpConfig>,
    /// 已安装智能体命令检测缓存（command -> 是否在 PATH 中找到）。
    acp_detected: Option<std::collections::BTreeMap<String, bool>>,
    /// 上一次扫描本机智能体命令的时间（egui 秒），用于停留本页时自动重扫。
    acp_last_scan: f64,
    /// 已安装列表中展开详情的智能体 id。
    acp_expanded: Option<String>,
    /// 「已安装」整段是否折叠（默认展开）。
    acp_installed_collapsed: bool,
    /// 「可安装」整段是否折叠（默认展开）。
    acp_installable_collapsed: bool,
    /// 智能体页的提示条（复制安装命令等）。
    acp_notice: Option<String>,
    /// 后台自动补全服务当前状态（由主应用每帧注入，页面只展示）。
    pub acp_completion_status: Option<String>,
    /// 智能体官方图标纹理缓存（key -> 已栅格化的图标）。
    acp_icons: std::collections::HashMap<String, egui::TextureHandle>,
    /// 本次设置窗口里是否改过 ACP 配置，供主应用通知 ACP 面板重新加载。
    acp_changed: bool,
    /// 官方注册表在线刷新结果通道（网络请求放后台线程，不卡设置界面）。
    acp_registry_rx: Option<std::sync::mpsc::Receiver<Result<RegistryStatus, String>>>,
    /// 本次打开设置是否已经自动检查过一次官方注册表更新。
    acp_registry_auto_fetched: bool,
    /// 本地 Ollama 已安装模型探测结果 / 进行中的后台通道 / 错误提示。
    acp_local_models: Option<Vec<LocalModelInfo>>,
    acp_local_probe_rx: Option<std::sync::mpsc::Receiver<Result<Vec<LocalModelInfo>, String>>>,
    acp_local_probe_error: Option<String>,
    /// 续写页「测试 API」后台通道与结果。
    cloud_api_test_rx:
        Option<std::sync::mpsc::Receiver<Result<cloud_completion::CloudApiTestReport, String>>>,
    cloud_api_test_pending: bool,
    cloud_api_test_message: Option<(bool, String)>,
    /// 续写页「测试 ACP」后台通道与结果。
    acp_test_rx: Option<std::sync::mpsc::Receiver<Result<markd_acp::AgentTestReport, String>>>,
    acp_test_pending: bool,
    acp_test_message: Option<(bool, String)>,
    /// 续写页「测试本地模型」后台通道与结果。
    local_test_rx:
        Option<std::sync::mpsc::Receiver<Result<local_completion::LocalTestReport, String>>>,
    local_test_pending: bool,
    local_test_message: Option<(bool, String)>,
    /// 常规页 IPv6 自检状态：后台探测不阻塞设置界面。
    ipv6_status: Option<markd_core::net::Ipv6Status>,
    ipv6_probe_rx: Option<std::sync::mpsc::Receiver<markd_core::net::Ipv6Status>>,
    ipv6_probe_pending: bool,
    /// 本次打开设置是否已自动探测过一次。
    ipv6_auto_checked: bool,
    /// 「云盘」分组的界面状态（由 markd-ui-cloud 提供：提供方管理、测试连接、清空缓存）。
    pub cloud_panel: markd_ui_cloud::CloudSettingsPanel,
}

impl Settings {
    pub fn open(&mut self, ctx: &egui::Context) {
        self.goto(ctx, None);
    }

    /// 「快捷键一览」入口：打开设置并直接停在快捷键页。
    pub fn open_shortcuts(&mut self, ctx: &egui::Context) {
        self.goto(ctx, Some(Page::Shortcuts));
    }

    /// 表格快捷工具条齿轮浮层的「在设置中管理」：打开设置编辑页并定位到表格分组。
    pub fn open_table_settings(&mut self, ctx: &egui::Context) {
        self.focus = Some("表格快捷工具条".to_string());
        self.goto(ctx, Some(Page::Table));
    }

    /// 打开设置并直接停在「云盘」页（云盘页 / 菜单「管理云盘提供方」入口）。
    pub fn open_cloud_page(&mut self, ctx: &egui::Context) {
        self.goto(ctx, Some(Page::Cloud));
    }

    fn goto(&mut self, ctx: &egui::Context, page: Option<Page>) {
        if let Some(p) = page {
            self.page = Some(p);
            // 跳转到某个页面时把所在分组展开，避免选中项被折叠藏起来。
            self.collapsed_groups[p.group().index()] = false;
        }
        // 每次从外部打开设置都重新读取 ACP 配置，避免面板里改过配置后这里显示旧值。
        self.acp_config = None;
        self.acp_detected = None;
        self.acp_last_scan = 0.0;
        self.acp_expanded = None;
        self.acp_installed_collapsed = false;
        self.acp_installable_collapsed = false;
        self.acp_notice = None;
        self.acp_registry_auto_fetched = false;
        self.acp_local_models = None;
        self.acp_local_probe_rx = None;
        self.acp_local_probe_error = None;
        self.cloud_api_test_rx = None;
        self.cloud_api_test_pending = false;
        self.cloud_api_test_message = None;
        self.acp_test_rx = None;
        self.acp_test_pending = false;
        self.acp_test_message = None;
        self.local_test_rx = None;
        self.local_test_pending = false;
        self.local_test_message = None;
        self.ipv6_status = None;
        self.ipv6_probe_rx = None;
        self.ipv6_probe_pending = false;
        self.ipv6_auto_checked = false;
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

    /// 主应用在设置关闭/改动后调用：若本次改过智能体配置则返回 true（随后重载 ACP 面板）。
    pub fn take_acp_changed(&mut self) -> bool {
        let changed = self.acp_changed;
        self.acp_changed = false;
        changed
    }

    /// 在后台线程探测本机 Ollama 与已安装模型，避免网络超时卡住设置界面。
    fn start_acp_local_probe(&mut self, base_url: String) {
        if self.acp_local_probe_rx.is_some() {
            return;
        }
        self.acp_local_probe_error = None;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(local_completion::probe_ollama(&base_url));
        });
        self.acp_local_probe_rx = Some(rx);
    }

    /// 在后台线程探测本机 IPv6 可用性，避免连接超时卡住设置界面。
    fn start_ipv6_probe(&mut self, endpoint: String) {
        if self.ipv6_probe_rx.is_some() {
            return;
        }
        self.ipv6_auto_checked = true;
        self.ipv6_probe_pending = true;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(markd_core::net::probe_ipv6(&endpoint));
        });
        self.ipv6_probe_rx = Some(rx);
    }

    /// 收取 IPv6 自检结果；仍在探测时每 120ms 请求一次重绘。
    fn poll_ipv6_probe(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.ipv6_probe_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(status) => {
                self.ipv6_probe_rx = None;
                self.ipv6_probe_pending = false;
                self.ipv6_status = Some(status);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.ipv6_probe_rx = None;
                self.ipv6_probe_pending = false;
                self.ipv6_status = Some(markd_core::net::Ipv6Status::Unavailable);
            }
        }
    }

    /// 在后台线程拉取 ACP 官方注册表；已有请求在跑时不重复发。
    fn start_acp_registry_refresh(&mut self) {
        if self.acp_registry_rx.is_some() {
            return;
        }
        self.acp_registry_auto_fetched = true;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(markd_acp::registry::refresh_registry());
        });
        self.acp_registry_rx = Some(rx);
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
            settings_viewport_clipboard_shortcuts(ui);
            apply_settings_style(ui, theme);
            // 关闭 × 贴在整个设置窗口的右上角（对应参考页 `.dlg .x`）。
            let dialog_rect = ui.max_rect();
            let pal = settings_palette(theme);
            let block = |fill: Color32, x: i8, y: i8| {
                egui::Frame::new()
                    .fill(fill)
                    .inner_margin(egui::Margin::symmetric(x, y))
            };
            // macOS 自定义标题栏：与卡片同底色，红绿灯浮在左端，不再出现黑色原生标题条。
            // 在 footer / nav 之前声明 top panel，先把顶部整行切走，下面的三栏才从标题栏下缘开始。
            #[cfg(target_os = "macos")]
            {
                egui::Panel::top("settings_titlebar")
                    .exact_size(TITLEBAR_H)
                    .show_separator_line(false)
                    .frame(
                        egui::Frame::NONE
                            .fill(pal.card)
                            .inner_margin(egui::Margin::symmetric(4, 0)),
                    )
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            // 给系统红绿灯让出位置（与主窗口标题栏同一口径）。
                            ui.add_space(78.0);
                            ui.label(RichText::new("设置").size(15.0).strong().color(pal.ink));
                            let rest = ui.available_rect_before_wrap();
                            if rest.width() > 0.0 && rest.height() > 0.0 {
                                let drag = ui.allocate_response(
                                    egui::vec2(rest.width(), rest.height()),
                                    egui::Sense::click_and_drag(),
                                );
                                if drag.double_clicked() {
                                    let maximized =
                                        ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(
                                        !maximized,
                                    ));
                                } else if drag.dragged() {
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                                }
                            }
                        });
                    });
            }
            // 三个区域各自铺满卡片底色：副视口每帧清屏成透明黑，内容不铺满就会透出黑底。
            // 布局对齐参考网页：底部操作条 + 236pt 左侧导航 + 右侧内容区。
            // 个人资料页自带通栏「完成」按钮，不再叠一条全局底部操作条，保持与参考页一致。
            if page != Page::Profile {
                let footer = egui::Panel::bottom("settings_footer")
                    .exact_size(SETTINGS_FOOTER_H)
                    .show_separator_line(false)
                    .frame(
                        egui::Frame::new()
                            .fill(pal.foot_bg)
                            .inner_margin(egui::Margin::symmetric(22, 10)),
                    )
                    .show(ui, |ui| {
                        // 整条操作栏放进同一水平行：左右按钮共用同一垂直中线，
                        // 不再一个贴顶、一个被 right_to_left 子布局撑到整条高度。
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if footer_secondary_button(ui, theme, "恢复默认").clicked() {
                                reset = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if footer_primary_button(ui, theme, "完成").clicked() {
                                        close = true;
                                    }
                                },
                            );
                        });
                    });
                ui.painter().hline(
                    footer.response.rect.x_range(),
                    footer.response.rect.top(),
                    egui::Stroke::new(1.0, pal.line),
                );
            }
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
                    if page == Page::Table {
                        // 表格页自己把实时预览钉在顶部，只让下方属性列表滚动，
                        // 这样调参时预览始终可见。
                        changed |= self.show_table_page(ui, theme, cfg, focus.as_deref());
                    } else {
                        // 内容区必须可滚动：页面比窗口高时（外观页那 14 行取色器）
                        // 靠这里撑出无限高度，`row` 的搜索定位也靠它 scroll_to_me。
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                changed |=
                                    self.show_content(ui, theme, cfg, page, focus.as_deref());
                            });
                    }
                });
            if settings_close_button(ui.ctx(), theme, dialog_rect) {
                close = true;
            }
        });

        let page_changed = self.page != Some(page);
        if page_changed || close {
            self.lang_open = false;
            self.heading_font_open = None;
            self.heading_num_edit = None;
            self.para_font_open = None;
            self.para_num_edit = None;
            self.inline_style_open = false;
            self.profile_draft = None;
            self.profile_saved = false;
        }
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

    /// 左侧导航的分组标题：整行可点击，右侧带旋转箭头；点击折叠/展开该组条目。
    fn nav_group_header(
        &self,
        ui: &mut egui::Ui,
        theme: &Theme,
        group: Group,
        gi: usize,
        expanded: bool,
    ) -> egui::Response {
        let pal = settings_palette(theme);
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::hover());
        let resp = ui.interact(
            rect,
            ui.make_persistent_id(("settings_group_header", gi)),
            egui::Sense::click(),
        );
        let hovered = resp.hovered();
        let radius = 8.0;
        if hovered {
            ui.painter().rect_filled(rect, radius, pal.pill);
        }
        let text_color = if hovered { pal.ink } else { pal.muted };
        ui.painter().text(
            egui::pos2(rect.left() + 8.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            group.title(),
            egui::FontId::new(12.0, egui::FontFamily::Name("markd-bold".into())),
            text_color,
        );
        // 箭头：折叠时朝右，展开时顺时针转 90° 朝下，带 0.18s 平滑过渡。
        let t = ui.ctx().animate_bool_with_time(
            ui.make_persistent_id(("settings_group_chevron", gi)),
            expanded,
            0.18,
        );
        let angle = t * std::f32::consts::FRAC_PI_2;
        let center = egui::pos2(rect.right() - 14.0, rect.center().y);
        let raw = [(-2.6_f32, -4.2_f32), (1.8, 0.0), (-2.6, 4.2)];
        let points: Vec<egui::Pos2> = raw
            .iter()
            .map(|(x, y)| {
                let (s, c) = angle.sin_cos();
                egui::pos2(center.x + x * c - y * s, center.y + x * s + y * c)
            })
            .collect();
        let arrow_color = if hovered { pal.ink_soft } else { pal.muted };
        ui.painter().add(egui::Shape::line(
            points,
            egui::Stroke::new(1.6, arrow_color),
        ));
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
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

    /// 「个人资料」页（模拟）：居中标题、大头像 + 换头像角标、昵称 / 账号两项表单、
    /// 通栏渐变「完成」按钮。当前数据只存在 `Settings` 内存里，后续接入登录后替换为真实账号。
    fn show_profile_page(&mut self, ui: &mut egui::Ui, theme: &Theme) -> bool {
        let pal = settings_palette(theme);
        let full_w = ui.available_width();
        let (mut nick, mut account, mut avatar_variant) =
            self.profile_draft.clone().unwrap_or_else(|| {
                (
                    self.profile.nickname.clone(),
                    self.profile.account.clone(),
                    self.profile.avatar_variant,
                )
            });
        let mut saved = self.profile_saved;
        let mut dirty = false;
        let mut save_now = false;
        let mut avatar_clicked = false;

        ui.vertical_centered(|ui| {
            // 垂直间距全部显式控制，避免默认 item_spacing 把页面撑出窗口。
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(2.0);
            ui.label(RichText::new("个人资料").size(17.0).strong().color(pal.ink));
            ui.add_space(26.0);

            // —— 头像 + 右下角「+」角标 ——
            let (slot, _) = ui.allocate_exact_size(egui::vec2(92.0, 92.0), egui::Sense::hover());
            let avatar_rect = egui::Rect::from_center_size(slot.center(), egui::vec2(84.0, 84.0));
            paint_user_avatar(
                ui.painter(),
                avatar_rect,
                &pal,
                avatar_variant,
                &profile_initial(&nick),
            );
            let badge_rect = egui::Rect::from_center_size(
                avatar_rect.right_bottom() - egui::vec2(2.0, 2.0),
                egui::vec2(26.0, 26.0),
            );
            ui.painter().circle_filled(
                badge_rect.center(),
                14.5,
                mix_color(pal.card, pal.primary, 0.28),
            );
            ui.painter()
                .circle_filled(badge_rect.center(), 12.5, pal.primary);
            let c = badge_rect.center();
            let plus_stroke = egui::Stroke::new(2.0, Color32::WHITE);
            ui.painter().line_segment(
                [egui::pos2(c.x - 4.5, c.y), egui::pos2(c.x + 4.5, c.y)],
                plus_stroke,
            );
            ui.painter().line_segment(
                [egui::pos2(c.x, c.y - 4.5), egui::pos2(c.x, c.y + 4.5)],
                plus_stroke,
            );
            let badge = ui.interact(
                badge_rect,
                ui.make_persistent_id("profile_avatar_plus"),
                egui::Sense::click(),
            );
            if badge.hovered() {
                ui.painter().circle_stroke(
                    badge_rect.center(),
                    15.0,
                    egui::Stroke::new(1.0, mix_color(pal.primary, Color32::WHITE, 0.40)),
                );
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if badge.clicked() {
                avatar_clicked = true;
            }
            badge.on_hover_text("更换头像（模拟，登录后支持上传）");

            ui.add_space(22.0);

            // —— 表单：固定最大宽度并居中，标签 / 输入框左对齐 ——
            let form_w = (full_w - 64.0).clamp(260.0, 520.0);
            // 注意：desired_size 同时决定子 Ui 的裁剪矩形；给足高度，否则下面的
            // 输入框与「完成」按钮会被裁掉且点不到（子 Ui 的 min_rect 仍按实际内容收缩）。
            ui.allocate_ui_with_layout(
                egui::vec2(form_w, 720.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(form_w);
                    ui.spacing_mut().item_spacing.y = 0.0;

                    // 昵称
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        ui.label(RichText::new("昵称").size(13.0).strong().color(pal.ink));
                        ui.label(
                            RichText::new("*")
                                .size(13.0)
                                .strong()
                                .color(danger_color(&pal)),
                        );
                    });
                    ui.add_space(6.0);
                    let nick_invalid = nick.trim().is_empty();
                    let nick_id = ui.make_persistent_id("profile_nick_input");
                    let r = profile_text_field(
                        ui,
                        &pal,
                        nick_id,
                        &mut nick,
                        "请输入昵称",
                        nick_invalid,
                        false,
                    );
                    if r.changed() {
                        saved = false;
                        dirty = true;
                    }
                    if nick_invalid {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("昵称不能为空")
                                .size(12.0)
                                .color(danger_color(&pal)),
                        );
                    }

                    ui.add_space(14.0);

                    // 账号
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        ui.label(RichText::new("账号").size(13.0).strong().color(pal.ink));
                        ui.label(
                            RichText::new("*")
                                .size(13.0)
                                .strong()
                                .color(danger_color(&pal)),
                        );
                    });
                    ui.add_space(6.0);
                    let account_valid = profile_account_valid(account.trim());
                    let acct_id = ui.make_persistent_id("profile_account_input");
                    let r = profile_text_field(
                        ui,
                        &pal,
                        acct_id,
                        &mut account,
                        "字母、数字或下划线（4-16 位）",
                        !account_valid,
                        account_valid,
                    );
                    if r.changed() {
                        saved = false;
                        dirty = true;
                    }
                    let account_valid = profile_account_valid(account.trim());
                    ui.add_space(5.0);
                    let hint_color = if account_valid {
                        pal.muted
                    } else {
                        danger_color(&pal)
                    };
                    ui.label(
                        RichText::new("账号只能使用字母、数字以及下划线，长度为 4-16 个字符")
                            .size(12.0)
                            .color(hint_color),
                    );

                    ui.add_space(22.0);
                    let can_save = !nick_invalid && account_valid;
                    let btn = profile_primary_button(ui, &pal, "完成", can_save);
                    if btn.clicked() && can_save {
                        save_now = true;
                        saved = true;
                        dirty = true;
                    }
                    if saved {
                        ui.add_space(10.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("资料已保存（模拟）")
                                    .size(12.0)
                                    .color(success_color(&pal)),
                            );
                        });
                    }
                    ui.add_space(16.0);
                },
            );
        });

        if avatar_clicked {
            avatar_variant = (avatar_variant + 1) % 4;
            saved = false;
            dirty = true;
        }
        if save_now {
            self.profile = MockProfile {
                nickname: nick.trim().to_string(),
                account: account.trim().to_string(),
                avatar_variant,
            };
            self.profile_draft = Some((
                self.profile.nickname.clone(),
                self.profile.account.clone(),
                avatar_variant,
            ));
            self.profile_saved = true;
        } else if dirty {
            self.profile_draft = Some((nick, account, avatar_variant));
            self.profile_saved = saved;
        }
        false
    }

    /// 「段落」设置页：1:1 对照参考页 `paragraphPaneHTML()`。
    /// 页头（标题 + 副标题 + 恢复默认）→ 字体搭配 → 尺度与间距 → 对齐与字形
    /// → 实时预览；改动即时写回 `cfg.paragraph`，由主题与编辑区实时消费。
    fn show_paragraph_page(&mut self, ui: &mut egui::Ui, theme: &Theme, cfg: &mut Config) -> bool {
        let pal = settings_palette(theme);
        let before = cfg.paragraph.clone();
        let mut style = cfg.paragraph.clone();
        let mut font_open = self.para_font_open.take();
        let mut num_edit = self.para_num_edit.take();
        let mut reset = false;
        let mut changed = false;

        // —— 页头：左侧「段落」+ 副标题，右侧「恢复默认」；底部分隔线铺满整行 ——
        let full_w = ui.available_width();
        let head_w = (full_w - 26.0).max(200.0);
        ui.allocate_ui_with_layout(
            egui::vec2(full_w, 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(head_w);
                ui.spacing_mut().item_spacing.x = 9.0;
                ui.label(RichText::new("段落").size(17.0).strong().color(pal.ink));
                ui.label(
                    RichText::new("普通正文 · 修改后立即应用到全文")
                        .size(11.5)
                        .color(pal.muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let rid = ui.make_persistent_id("para_reset");
                    if paragraph_reset_button(ui, theme, rid, "恢复默认") {
                        reset = true;
                    }
                });
            },
        );
        ui.add_space(12.0);
        let (line_rect, _) = ui.allocate_exact_size(egui::vec2(full_w, 1.0), egui::Sense::hover());
        ui.painter().hline(
            line_rect.x_range(),
            line_rect.center().y,
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(12.0);

        // —— 分组 1：字体搭配（中文 / 英文两列）——
        paragraph_group_label(ui, theme, "字体搭配", "中文与英文可分别指定");
        let col_gap = 12.0_f32;
        let col_w = ((full_w - col_gap) / 2.0).max(80.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = col_gap;
            ui.allocate_ui_with_layout(
                egui::vec2(col_w, 59.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(col_w);
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.label(
                        RichText::new("中文字体")
                            .size(11.0)
                            .strong()
                            .color(pal.muted),
                    );
                    let id = ui.make_persistent_id(("para_font", "cjk"));
                    if paragraph_font_select(
                        ui,
                        theme,
                        id,
                        "cjk",
                        "中",
                        &mut font_open,
                        &mut style.cjk,
                        &HEADING_CJK_FONTS,
                    ) {
                        changed = true;
                    }
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(col_w, 59.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(col_w);
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.label(
                        RichText::new("英文字体")
                            .size(11.0)
                            .strong()
                            .color(pal.muted),
                    );
                    let id = ui.make_persistent_id(("para_font", "latin"));
                    if paragraph_font_select(
                        ui,
                        theme,
                        id,
                        "latin",
                        "Aa",
                        &mut font_open,
                        &mut style.latin,
                        &HEADING_LATIN_FONTS,
                    ) {
                        changed = true;
                    }
                },
            );
        });

        // —— 分组 2：尺度与间距（四列步进器）——
        ui.add_space(12.0);
        paragraph_group_label(ui, theme, "尺度与间距", "字号、行距与段落呼吸感");
        let metric_gap = 10.0_f32;
        let metric_w = ((full_w - metric_gap * 3.0) / 4.0).max(70.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = metric_gap;
            for (label, key, unit) in [
                ("字体大小", "size", "px"),
                ("行间距", "lh", "倍"),
                ("段落间距", "spacing", "px"),
                ("首行缩进", "indent", "字符"),
            ] {
                ui.allocate_ui_with_layout(
                    egui::vec2(metric_w, 59.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(metric_w);
                        ui.spacing_mut().item_spacing.y = 5.0;
                        ui.label(RichText::new(label).size(11.0).strong().color(pal.muted));
                        let id = ui.make_persistent_id(("para_num", key));
                        let value = match key {
                            "size" => &mut style.size,
                            "lh" => &mut style.lh,
                            "spacing" => &mut style.spacing,
                            _ => &mut style.indent,
                        };
                        if paragraph_num_set(ui, theme, id, key, unit, value, &mut num_edit) {
                            changed = true;
                        }
                    },
                );
            }
        });

        // —— 分组 3：对齐与字形（左 .86fr 对齐，右 1.14fr 三个字形按钮）——
        ui.add_space(12.0);
        paragraph_group_label(ui, theme, "对齐与字形", "对齐方向与字形修饰");
        let fmt_gap = 12.0_f32;
        let avail = full_w.max(260.0);
        let left_w = ((avail - fmt_gap) * 0.86 / 2.0)
            .max(190.0)
            .min((avail - fmt_gap - 120.0).max(120.0));
        let right_w = (avail - fmt_gap - left_w).max(120.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = fmt_gap;
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, 59.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(left_w);
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.label(
                        RichText::new("对齐方式")
                            .size(11.0)
                            .strong()
                            .color(pal.muted),
                    );
                    let id = ui.make_persistent_id("para_align");
                    if paragraph_align_picker(ui, theme, id, &mut style.align) {
                        changed = true;
                    }
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, 59.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(right_w);
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.label(
                        RichText::new("字形样式")
                            .size(11.0)
                            .strong()
                            .color(pal.muted),
                    );
                    let btn_gap = 8.0_f32;
                    let btn_w = ((right_w - btn_gap * 2.0) / 3.0).max(48.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = btn_gap;
                        for (label, key) in [
                            ("加粗", "bold"),
                            ("下划线", "underline"),
                            ("斜体", "italic"),
                        ] {
                            ui.allocate_ui_with_layout(
                                egui::vec2(btn_w, 40.0),
                                egui::Layout::top_down(egui::Align::LEFT),
                                |ui| {
                                    ui.set_width(btn_w);
                                    let id = ui.make_persistent_id(("para_style", key));
                                    let value = match key {
                                        "bold" => &mut style.bold,
                                        "underline" => &mut style.underline,
                                        _ => &mut style.italic,
                                    };
                                    if paragraph_style_toggle(ui, theme, id, label, value) {
                                        changed = true;
                                    }
                                },
                            );
                        }
                    });
                },
            );
        });

        // —— 实时预览：左侧说明（112px）+ 右侧纸张样张 ——
        ui.add_space(13.0);
        let outer_w = full_w;
        let pad = 12.0_f32;
        let side_w = 112.0_f32;
        let pv_gap = 14.0_f32;
        let paper_w = (outer_w - pad * 2.0 - side_w - pv_gap).max(120.0);
        let paper_content_w = (paper_w - 2.0 - 32.0).max(60.0);
        let paper_col = if pal.dark {
            Color32::from_rgb(24, 31, 54)
        } else {
            Color32::WHITE
        };
        let paper_ink = if pal.dark {
            Color32::from_rgb(227, 233, 248)
        } else {
            Color32::from_rgb(35, 43, 64)
        };
        let g1 = paragraph_preview_galley(
            ui,
            "好的排版，让阅读自然发生。Markd 支持中英文混排。",
            &style,
            paper_content_w,
            paper_ink,
        );
        let g2 = paragraph_preview_galley(
            ui,
            "第二段用于观察段落间距与首行缩进效果。",
            &style,
            paper_content_w,
            paper_ink,
        );
        let g1_h = g1.size().y;
        let content_h = g1_h + style.spacing.max(0.0) + g2.size().y;
        let paper_h = content_h + 2.0 + 24.0;
        let outer_h = paper_h + pad * 2.0 + 2.0;
        let (prect, _) = ui.allocate_exact_size(egui::vec2(outer_w, outer_h), egui::Sense::hover());
        let grad_left = mix_color(pal.pill, pal.primary, 0.06);
        let grad_right = mix_color(pal.pill, pal.primary2, 0.05);
        paint_gradient_rounded(ui.painter(), prect, 16.0, grad_left, grad_right);
        ui.painter().rect_stroke(
            prect,
            16.0,
            egui::Stroke::new(1.0, pal.pill_line),
            egui::StrokeKind::Inside,
        );
        // 左侧「实时预览」+ 两行说明，垂直居中。
        let desc_font = egui::FontId::proportional(10.5);
        let desc_lh = 10.5 * 1.65;
        let label_h = 15.0_f32;
        let side_content_h = label_h + 5.0 + desc_lh * 2.0;
        let side_top = prect.center().y - side_content_h / 2.0;
        let side_x = prect.left() + pad + 2.0;
        let dot_c = egui::pos2(side_x + 5.5, side_top + label_h / 2.0);
        ui.painter().circle_filled(
            dot_c,
            5.5,
            Color32::from_rgba_unmultiplied(pal.primary.r(), pal.primary.g(), pal.primary.b(), 31),
        );
        paint_gradient_rounded(
            ui.painter(),
            egui::Rect::from_center_size(dot_c, egui::vec2(6.0, 6.0)),
            3.0,
            pal.primary,
            pal.primary2,
        );
        ui.painter().text(
            egui::pos2(dot_c.x + 5.5 + 6.0, dot_c.y),
            egui::Align2::LEFT_CENTER,
            "实时预览",
            egui::FontId::new(10.5, egui::FontFamily::Name("markd-bold".into())),
            pal.ink_soft,
        );
        let desc_y = side_top + label_h + 5.0;
        ui.painter().text(
            egui::pos2(side_x, desc_y + desc_lh * 0.5),
            egui::Align2::LEFT_CENTER,
            "改动实时同步到",
            desc_font.clone(),
            pal.muted,
        );
        ui.painter().text(
            egui::pos2(side_x, desc_y + desc_lh * 1.5),
            egui::Align2::LEFT_CENTER,
            "右侧样张。",
            desc_font,
            pal.muted,
        );
        // 右侧纸张样张：圆角 12、padding 12×16、内容垂直居中。
        let paper_rect = egui::Rect::from_min_size(
            egui::pos2(prect.left() + pad + side_w + pv_gap, prect.top() + pad),
            egui::vec2(paper_w, paper_h),
        );
        ui.painter().add(
            egui::epaint::RectShape::filled(
                paper_rect.translate(egui::vec2(0.0, 5.0)),
                12.0,
                rgba(30, 44, 90, if pal.dark { 46 } else { 24 }),
            )
            .with_blur_width(16.0),
        );
        ui.painter()
            .add(egui::Shape::Rect(egui::epaint::RectShape::new(
                paper_rect,
                12.0,
                paper_col,
                egui::Stroke::new(1.0, pal.line),
                egui::StrokeKind::Inside,
            )));
        let content_x = paper_rect.left() + 1.0 + 16.0;
        let content_right = paper_rect.right() - 1.0 - 16.0;
        let content_y = paper_rect.top() + 1.0 + 12.0;
        let text_x = aligned_galley_x(style.align, content_x, content_right);
        ui.painter()
            .galley(egui::pos2(text_x, content_y), g1, paper_ink);
        ui.painter().galley(
            egui::pos2(text_x, content_y + g1_h + style.spacing.max(0.0)),
            g2,
            paper_ink,
        );

        if reset {
            style = default_paragraph_style();
            font_open = None;
            num_edit = None;
            changed = true;
        }
        self.para_font_open = font_open;
        self.para_num_edit = num_edit;
        cfg.paragraph = style;
        // 「段落」页与「编辑器」页的块间距 / 块内行距是同一组值，双向同步。
        cfg.block_spacing = crate::workspace::clamp_block_spacing(cfg.paragraph.spacing);
        cfg.block_inner_spacing = crate::workspace::clamp_block_inner_spacing(cfg.paragraph.lh);
        changed || cfg.paragraph != before
    }

    /// 「标题」设置页：H1–H6 标签 + 卡片头 + 字体/字号/行距/对齐/加粗/下划线 + 实时预览。
    /// 「引用」设置页：左侧竖线颜色/粗细、背景强度与四角圆角，
    /// 对齐参考网页 `blockquote` 的默认外观，并提供实时预览。
    fn show_quote_page(&mut self, ui: &mut egui::Ui, theme: &Theme, cfg: &mut Config) -> bool {
        let pal = settings_palette(theme);
        let before = cfg.quote_style.clone();
        let mut style = cfg.quote_style.clone();
        let mut reset = false;
        let mut changed = false;

        let full_w = ui.available_width();
        let head_w = (full_w - 26.0).max(200.0);
        ui.allocate_ui_with_layout(
            egui::vec2(full_w, 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(head_w);
                ui.spacing_mut().item_spacing.x = 9.0;
                ui.label(RichText::new("引用").size(17.0).strong().color(pal.ink));
                ui.label(
                    RichText::new("引用块 · 修改后立即应用到全文")
                        .size(11.5)
                        .color(pal.muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let rid = ui.make_persistent_id("quote_reset");
                    if paragraph_reset_button(ui, theme, rid, "恢复默认") {
                        reset = true;
                    }
                });
            },
        );
        ui.add_space(12.0);
        let (line_rect, _) = ui.allocate_exact_size(egui::vec2(full_w, 1.0), egui::Sense::hover());
        ui.painter().hline(
            line_rect.x_range(),
            line_rect.center().y,
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(10.0);

        let group_fill = if pal.dark {
            rgba(255, 255, 255, 10)
        } else {
            Color32::from_rgb(244, 246, 252)
        };

        paragraph_group_label(ui, theme, "左侧竖线", "竖线颜色与粗细");
        egui::Frame::new()
            .fill(group_fill)
            .stroke(egui::Stroke::new(1.0, pal.line))
            .corner_radius(14)
            .inner_margin(egui::Margin::symmetric(14, 3))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                changed |= row(
                    ui,
                    theme,
                    "引用竖线颜色",
                    "引用左侧竖线 / 图标的颜色，默认跟随紫色主题。",
                    None,
                    |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            quote_bar_color_control(ui, theme, &mut style.bar_color)
                        })
                        .inner
                    },
                );
                changed |= compact_stepper_row(
                    ui,
                    theme,
                    "引用竖线粗细",
                    "引用左侧线条的宽度，范围 1–8px。",
                    None,
                    &mut style.bar_width,
                    1.0,
                    8.0,
                    0.5,
                    "px",
                    1,
                    true,
                );
            });

        ui.add_space(10.0);
        paragraph_group_label(ui, theme, "背景与圆角", "控制引用块的底色强度与四角圆角");
        egui::Frame::new()
            .fill(group_fill)
            .stroke(egui::Stroke::new(1.0, pal.line))
            .corner_radius(14)
            .inner_margin(egui::Margin::symmetric(14, 3))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                changed |= compact_stepper_row(
                    ui,
                    theme,
                    "引用背景强度",
                    "引用背景色的透明程度，0% 为透明、100% 为参考页默认。",
                    None,
                    &mut style.bg_opacity,
                    0.0,
                    100.0,
                    10.0,
                    "%",
                    0,
                    false,
                );
                changed |= compact_stepper_row(
                    ui,
                    theme,
                    "引用圆角",
                    "引用块四角的圆角半径，范围 0–24px。",
                    None,
                    &mut style.radius,
                    0.0,
                    24.0,
                    1.0,
                    "px",
                    0,
                    true,
                );
            });

        // —— 实时预览：按当前样式直接画出引用块（不受上一帧 theme 滞后影响）——
        ui.add_space(10.0);
        paragraph_group_label(ui, theme, "实时预览", "跟随上方设置即时变化");
        let (rect, _) = ui.allocate_exact_size(egui::vec2(full_w, 84.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 12.0, pal.card);
        p.rect_stroke(
            rect,
            12.0,
            egui::Stroke::new(1.0, pal.line),
            egui::StrokeKind::Inside,
        );
        let box_rect = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 14.0, rect.top() + 12.0),
            egui::pos2(rect.right() - 14.0, rect.bottom() - 12.0),
        );
        let bar_rgb = style
            .bar_color
            .unwrap_or_else(|| default_quote_bar_rgb(theme));
        let (br, bgc, bb, ba) = if theme.kind.is_dark() {
            (139, 147, 255, 20)
        } else {
            (246, 247, 255, 255)
        };
        let op = QuoteStyle::clamp_opacity(style.bg_opacity) / 100.0;
        let bg = Color32::from_rgba_unmultiplied(br, bgc, bb, (ba as f32 * op).round() as u8);
        let r = QuoteStyle::clamp_radius(style.radius);
        let bw = QuoteStyle::clamp_width(style.bar_width);
        for shape in markd_ui_shared::quote_surface_shapes(box_rect, r, bg, quote_rgb(bar_rgb), bw)
        {
            p.add(shape);
        }
        p.text(
            egui::pos2(box_rect.left() + bw + 18.0, box_rect.center().y),
            egui::Align2::LEFT_CENTER,
            "引用样式预览 · 让重要的话被清晰地看见。",
            egui::FontId::new(13.0, egui::FontFamily::Name("markd-bold".into())),
            theme.quote,
        );

        if reset {
            style = default_quote_style();
        }
        style.bar_width = QuoteStyle::clamp_width(style.bar_width);
        style.bg_opacity = QuoteStyle::clamp_opacity(style.bg_opacity);
        style.radius = QuoteStyle::clamp_radius(style.radius);
        cfg.quote_style = style;
        changed || reset || cfg.quote_style != before
    }

    /// 「列表」设置页：统一调整无序符号、有序编号与任务标记的大小和颜色，
    /// 默认 100% 与纯黑，修改后立即应用到全文并给出实时预览。
    fn show_list_page(&mut self, ui: &mut egui::Ui, theme: &Theme, cfg: &mut Config) -> bool {
        let pal = settings_palette(theme);
        let before = cfg.list_style.clone();
        let mut style = cfg.list_style.clone();
        let mut reset = false;
        let mut changed = false;

        let full_w = ui.available_width();
        let head_w = (full_w - 26.0).max(200.0);
        ui.allocate_ui_with_layout(
            egui::vec2(full_w, 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(head_w);
                ui.spacing_mut().item_spacing.x = 9.0;
                ui.label(RichText::new("列表").size(17.0).strong().color(pal.ink));
                ui.label(
                    RichText::new("列表标记 · 修改后立即应用到全文")
                        .size(11.5)
                        .color(pal.muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let rid = ui.make_persistent_id("list_reset");
                    if paragraph_reset_button(ui, theme, rid, "恢复默认") {
                        reset = true;
                    }
                });
            },
        );
        ui.add_space(12.0);
        let (line_rect, _) = ui.allocate_exact_size(egui::vec2(full_w, 1.0), egui::Sense::hover());
        ui.painter().hline(
            line_rect.x_range(),
            line_rect.center().y,
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(10.0);

        let group_fill = if pal.dark {
            rgba(255, 255, 255, 10)
        } else {
            Color32::from_rgb(244, 246, 252)
        };

        paragraph_group_label(
            ui,
            theme,
            "标记外观",
            "统一控制有序编号、无序符号与任务标记",
        );
        egui::Frame::new()
            .fill(group_fill)
            .stroke(egui::Stroke::new(1.0, pal.line))
            .corner_radius(14)
            .inner_margin(egui::Margin::symmetric(14, 3))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                changed |= row(
                    ui,
                    theme,
                    "列表标记颜色",
                    "默认跟随主题的紫 / 浅紫分级配色，也可固定为统一颜色。",
                    None,
                    |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            list_marker_color_control(ui, theme, &mut style.marker_color)
                        })
                        .inner
                    },
                );
                changed |= compact_stepper_row(
                    ui,
                    theme,
                    "列表标记大小",
                    "列表标记的显示大小，100% 为默认大小，范围 50–200%。",
                    None,
                    &mut style.marker_scale,
                    50.0,
                    200.0,
                    5.0,
                    "%",
                    0,
                    true,
                );
            });

        // —— 实时预览：直接按当前设置画无序圆点、有序编号与任务标记 ——
        ui.add_space(10.0);
        paragraph_group_label(ui, theme, "实时预览", "跟随上方设置即时变化");
        let (rect, _) = ui.allocate_exact_size(egui::vec2(full_w, 120.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 12.0, pal.card);
        p.rect_stroke(
            rect,
            12.0,
            egui::Stroke::new(1.0, pal.line),
            egui::StrokeKind::Inside,
        );
        p.text(
            egui::pos2(rect.left() + 15.0, rect.top() + 17.0),
            egui::Align2::LEFT_CENTER,
            "列表实时预览",
            egui::FontId::proportional(10.5),
            pal.muted,
        );
        let scale = ListStyle::clamp_scale(style.marker_scale) / 100.0;
        let mut preview_theme = theme.clone();
        preview_theme.apply_list_style(&style);
        let color = preview_theme.list_marker_color;
        let base = 13.0_f32;
        let x_mark = rect.left() + 26.0;
        let x_text = rect.left() + 48.0;
        let rows_y = [rect.top() + 44.0, rect.top() + 70.0, rect.top() + 96.0];

        // 无序圆点
        let d = ((base * 0.6).clamp(7.0, 14.0) * scale).max(3.0);
        p.circle_filled(egui::pos2(x_mark, rows_y[0]), d * 0.5, color);
        p.text(
            egui::pos2(x_text, rows_y[0]),
            egui::Align2::LEFT_CENTER,
            "无序列表 · 圆点",
            egui::FontId::proportional(12.5),
            pal.ink_soft,
        );

        // 有序编号
        p.text(
            egui::pos2(x_mark, rows_y[1]),
            egui::Align2::CENTER_CENTER,
            "1.",
            egui::FontId::new(base * scale, egui::FontFamily::Proportional),
            color,
        );
        p.text(
            egui::pos2(x_text, rows_y[1]),
            egui::Align2::LEFT_CENTER,
            "有序列表 · 编号",
            egui::FontId::proportional(12.5),
            pal.ink_soft,
        );

        // 任务标记（完成态方框 + 对勾）
        let box_size = 12.0 * scale;
        let box_rect = egui::Rect::from_center_size(
            egui::pos2(x_mark, rows_y[2]),
            egui::vec2(box_size, box_size),
        );
        p.rect_stroke(
            box_rect,
            (box_size * 0.18).min(4.0),
            egui::Stroke::new((1.25 * scale).max(1.0), color),
            egui::StrokeKind::Inside,
        );
        let k = box_size / 12.0;
        let c = box_rect.center();
        p.line_segment(
            [
                egui::pos2(c.x - 2.6 * k, c.y),
                egui::pos2(c.x - 0.6 * k, c.y + 2.0 * k),
            ],
            egui::Stroke::new((1.3 * scale).max(1.0), color),
        );
        p.line_segment(
            [
                egui::pos2(c.x - 0.6 * k, c.y + 2.0 * k),
                egui::pos2(c.x + 2.8 * k, c.y - 2.2 * k),
            ],
            egui::Stroke::new((1.3 * scale).max(1.0), color),
        );
        p.text(
            egui::pos2(x_text, rows_y[2]),
            egui::Align2::LEFT_CENTER,
            "任务列表 · 勾选标记",
            egui::FontId::proportional(12.5),
            pal.ink_soft,
        );

        if reset {
            style = default_list_style();
        }
        style.marker_scale = ListStyle::clamp_scale(style.marker_scale);
        cfg.list_style = style;
        changed || reset || cfg.list_style != before
    }

    /// 把标题页的一行设置项（两个或三个控件）收进同一张小盒子，
    /// 外层再套整页卡片盒，和设置页其它分组卡片保持同一套层次。
    fn heading_row_box<T>(
        ui: &mut egui::Ui,
        theme: &Theme,
        add: impl FnOnce(&mut egui::Ui) -> T,
    ) -> T {
        let pal = settings_palette(theme);
        egui::Frame::new()
            .fill(setting_group_fill(&pal))
            .stroke(egui::Stroke::new(1.0, pal.line))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                add(ui)
            })
            .inner
    }

    fn show_heading_page(&mut self, ui: &mut egui::Ui, theme: &Theme, cfg: &mut Config) -> bool {
        let pal = settings_palette(theme);
        let before = cfg.heading_styles.clone();
        let mut lv = self.heading_level.clamp(1, 6);
        if heading_tabs(ui, theme, &mut lv) {
            self.heading_font_open = None;
            self.heading_num_edit = None;
            self.para_font_open = None;
            self.para_num_edit = None;
        }
        self.heading_level = lv;
        ui.add_space(8.0);

        let idx = (lv - 1) as usize;
        let mut style = cfg.heading_styles[idx].clone();
        let default_style = default_heading_styles()[idx].clone();
        let mut font_open = self.heading_font_open.take();
        let mut num_edit = self.heading_num_edit.take();
        let mut reset = false;

        let card = egui::Frame::new()
            .fill(pal.hover_bg)
            .stroke(egui::Stroke::new(1.0, pal.line))
            .corner_radius(14)
            .inner_margin(egui::Margin::same(12));
        card.show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            // —— 卡片头：左侧标题/说明，右侧「重置此级」——
            let head_w = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(head_w, 32.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new(format!("H{lv} · {}", HEADING_LEVEL_NAMES[idx]))
                                .size(13.0)
                                .strong()
                                .color(pal.ink),
                        );
                        ui.label(
                            RichText::new(format!(
                                "修改后立即应用到全文对应的 {}",
                                HEADING_LEVEL_NAMES[idx]
                            ))
                            .size(10.5)
                            .color(pal.muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let rid = ui.make_persistent_id(("heading_reset", lv));
                        if heading_reset_button(ui, theme, rid) {
                            reset = true;
                        }
                    });
                },
            );
            ui.add_space(7.0);

            // —— 中文字体 / 英文字体（一行两项同盒） ——
            let gap = 12.0_f32;
            Self::heading_row_box(ui, theme, |ui| {
                let col_w = ((ui.available_width() - gap) / 2.0).max(80.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.allocate_ui_with_layout(
                        egui::vec2(col_w, 47.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(col_w);
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.label(
                                RichText::new("中文字体")
                                    .size(11.0)
                                    .strong()
                                    .color(pal.muted),
                            );
                            let id = ui.make_persistent_id(("heading_font", lv, "cjk"));
                            heading_font_select(
                                ui,
                                theme,
                                id,
                                "cjk",
                                &mut font_open,
                                &mut style.cjk,
                                &HEADING_CJK_FONTS,
                            );
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(col_w, 47.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(col_w);
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.label(
                                RichText::new("英文字体")
                                    .size(11.0)
                                    .strong()
                                    .color(pal.muted),
                            );
                            let id = ui.make_persistent_id(("heading_font", lv, "latin"));
                            heading_font_select(
                                ui,
                                theme,
                                id,
                                "latin",
                                &mut font_open,
                                &mut style.latin,
                                &HEADING_LATIN_FONTS,
                            );
                        },
                    );
                });
            });
            ui.add_space(6.0);

            // —— 字体大小 / 行距 / 对齐方式（一行三项同盒） ——
            let field_h = 48.0_f32;
            Self::heading_row_box(ui, theme, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    ui.allocate_ui_with_layout(
                        egui::vec2(140.0, field_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(140.0);
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.label(
                                RichText::new("字体大小")
                                    .size(11.0)
                                    .strong()
                                    .color(pal.muted),
                            );
                            let id = ui.make_persistent_id(("heading_size", lv));
                            heading_num_set(
                                ui,
                                theme,
                                id,
                                lv,
                                "size",
                                "px",
                                &mut style.size,
                                HeadingNumKind::Size,
                                0.5,
                                &mut num_edit,
                            );
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(140.0, field_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(140.0);
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.label(RichText::new("行距").size(11.0).strong().color(pal.muted));
                            let id = ui.make_persistent_id(("heading_lh", lv));
                            heading_num_set(
                                ui,
                                theme,
                                id,
                                lv,
                                "lh",
                                "倍",
                                &mut style.lh,
                                HeadingNumKind::LineHeight,
                                0.05,
                                &mut num_edit,
                            );
                        },
                    );
                    let align_w = ui.available_width().max(112.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(align_w, field_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(align_w);
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.label(
                                RichText::new("对齐方式")
                                    .size(11.0)
                                    .strong()
                                    .color(pal.muted),
                            );
                            let id = ui.make_persistent_id(("heading_align", lv));
                            heading_align_picker(ui, theme, id, &mut style.align);
                        },
                    );
                });
            });
            ui.add_space(6.0);

            // —— 间距：段前距 / 段后距（一行两项同盒） ——
            let sg = 14.0_f32;
            Self::heading_row_box(ui, theme, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(RichText::new("间距").size(11.0).strong().color(pal.muted));
                    let sw = ((ui.available_width() - sg) / 2.0).max(140.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = sg;
                        ui.allocate_ui_with_layout(
                            egui::vec2(sw, 46.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.set_width(sw);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(RichText::new("段前距").size(10.5).color(pal.muted));
                                let id = ui.make_persistent_id(("heading_space_before", lv));
                                heading_num_set(
                                    ui,
                                    theme,
                                    id,
                                    lv,
                                    "space_before",
                                    "px",
                                    &mut style.space_before,
                                    HeadingNumKind::SpaceBefore,
                                    1.0,
                                    &mut num_edit,
                                );
                            },
                        );
                        ui.allocate_ui_with_layout(
                            egui::vec2(sw, 46.0),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.set_width(sw);
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(RichText::new("段后距").size(10.5).color(pal.muted));
                                let id = ui.make_persistent_id(("heading_space_after", lv));
                                heading_num_set(
                                    ui,
                                    theme,
                                    id,
                                    lv,
                                    "space_after",
                                    "px",
                                    &mut style.space_after,
                                    HeadingNumKind::SpaceAfter,
                                    1.0,
                                    &mut num_edit,
                                );
                            },
                        );
                    });
                });
            });
            ui.add_space(6.0);

            // —— 加粗 / 下划线（一行两项同盒） ——
            let tgap = 10.0_f32;
            Self::heading_row_box(ui, theme, |ui| {
                let tw = ((ui.available_width() - tgap) / 2.0).max(80.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = tgap;
                    ui.allocate_ui_with_layout(
                        egui::vec2(tw, 34.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(tw);
                            let id = ui.make_persistent_id(("heading_bold", lv));
                            heading_toggle_card(ui, theme, id, "加粗", &mut style.bold);
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(tw, 34.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(tw);
                            let id = ui.make_persistent_id(("heading_underline", lv));
                            heading_toggle_card(ui, theme, id, "下划线", &mut style.underline);
                        },
                    );
                });
            });
            ui.add_space(6.0);

            // —— 标题实时预览 ——
            let mix = |a: Color32, b: Color32, t: f32| -> Color32 {
                let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
                Color32::from_rgba_unmultiplied(
                    f(a.r(), b.r()),
                    f(a.g(), b.g()),
                    f(a.b(), b.b()),
                    f(a.a(), b.a()),
                )
            };
            let panel_w = ui.available_width();
            let inner_w = (panel_w - 30.0).max(80.0);
            let preview_size = style.size.clamp(12.0, 40.0);
            let preview_color = theme.heading_text_color(lv);
            let mut job = egui::text::LayoutJob::default();
            job.wrap.max_width = inner_w;
            job.halign = style.align.egui_align();
            let fmt = egui::text::TextFormat {
                font_id: egui::FontId::new(
                    preview_size,
                    egui::FontFamily::Name(
                        heading_family_name(&style.cjk, &style.latin, style.bold).into(),
                    ),
                ),
                color: preview_color,
                underline: if style.underline {
                    egui::Stroke::new(1.0, mix(pal.primary, pal.ink, 0.58))
                } else {
                    egui::Stroke::NONE
                },
                line_height: Some(preview_size * style.lh),
                ..Default::default()
            };
            job.append(
                &format!("{} · Markd Heading {lv}", HEADING_LEVEL_NAMES[idx]),
                0.0,
                fmt,
            );
            let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
            let label_h = 11.0_f32;
            // 预览区高度必须跟 galley 的实际行高走：之前 max(36) 把 H2–H6
            // 在常用行距下的变化全吞掉了，点「行距」加减看不到任何反应。
            let text_h = galley.size().y.max(20.0);
            let panel_h = 8.0 + label_h + 4.0 + text_h + 9.0;
            let (prect, _) =
                ui.allocate_exact_size(egui::vec2(panel_w, panel_h), egui::Sense::hover());
            let grad_left = mix(pal.primary, pal.pill, 0.04);
            if let Some(mesh) = rounded_gradient_mesh(prect, 12.0, grad_left, pal.pill) {
                ui.painter().add(egui::Shape::mesh(mesh));
            }
            paint_dashed_rect(ui.painter(), prect, egui::Stroke::new(1.0, pal.line_strong));
            ui.painter().text(
                egui::pos2(prect.left() + 15.0, prect.top() + 8.0 + label_h / 2.0),
                egui::Align2::LEFT_CENTER,
                "标题实时预览",
                egui::FontId::proportional(10.0),
                pal.muted,
            );
            let text_x = aligned_galley_x(style.align, prect.left() + 15.0, prect.right() - 15.0);
            ui.painter().galley(
                egui::pos2(text_x, prect.top() + 8.0 + label_h + 4.0),
                galley,
                preview_color,
            );
        });

        if reset {
            style = default_style;
            self.heading_num_edit = None;
            self.heading_font_open = None;
        } else {
            self.heading_num_edit = num_edit;
            self.heading_font_open = font_open;
        }
        cfg.heading_styles[idx] = style;
        cfg.heading_styles != before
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
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(12, 5));
        let search = search_frame
            .show(ui, |ui| {
                // 设置窗口全局把 interact_size.y 调到 34，搜索框会跟着变成 50px 高。
                // 这里仅对搜索框收紧输入行高，总高约 34px，与左侧导航更协调。
                ui.scope(|ui| {
                    ui.spacing_mut().interact_size.y = 24.0;
                    ui.add(
                        egui::TextEdit::singleline(&mut self.query)
                            .id(search_id)
                            .hint_text("搜索设置项…")
                            .frame(egui::Frame::new())
                            .desired_width(w - 24.0),
                    )
                })
                .inner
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
        // 搜索栏下方固定放用户卡片；即使正在搜索也保留，后续接入登录后由真实账号数据填充。
        if user_card(ui, &pal, &self.profile, *page == Page::Profile).clicked() {
            *page = Page::Profile;
        }
        ui.add_space(10.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.query.trim().is_empty() {
                    let mut collapsed = self.collapsed_groups;
                    for (gi, group) in GROUPS.iter().enumerate() {
                        if gi > 0 {
                            ui.add_space(8.0);
                        }
                        let expanded = !collapsed[gi];
                        if self
                            .nav_group_header(ui, theme, *group, gi, expanded)
                            .clicked()
                        {
                            collapsed[gi] = !collapsed[gi];
                        }
                        if expanded {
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
                    }
                    self.collapsed_groups = collapsed;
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

    /// 「高级」页：行内代码 / 代码块 / 代码组三组设置。
    /// 行内代码配置全局默认样式（普通反引号行内代码立即跟随）；代码块承接原
    /// 「外观」页的代码块背景色与阴影；代码组后续补充。
    fn show_advanced_page(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        cfg: &mut Config,
        focus: Option<&str>,
    ) -> bool {
        let mut changed = false;
        // 三处代码字体先读成局部副本，末尾统一写回，避免闭包里反复借用 cfg。
        let mut font_inline = cfg.code_font_inline.clone();
        let mut font_block = cfg.code_font_block.clone();
        let mut font_group = cfg.code_font_group.clone();

        // ---------- 行内代码 ----------
        let pal = settings_palette(theme);
        let inline_desc = "普通反引号行内代码的默认样式、配色与圆角配比，修改后立即应用到正文。";
        let mut reset_code_fonts = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let r = ui.label(RichText::new("行内代码").size(15.0).strong().color(pal.ink));
            let r = r.on_hover_text(inline_desc);
            ui.add_space(6.0);
            setting_help_badge(ui, theme, inline_desc, r.hovered());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let rid = ui.make_persistent_id("advanced_code_font_reset");
                if paragraph_reset_button(ui, theme, rid, "恢复默认代码字体") {
                    reset_code_fonts = true;
                }
            });
        });
        if reset_code_fonts {
            let d = crate::workspace::DEFAULT_CODE_FONT.to_string();
            font_inline = d.clone();
            font_block = d.clone();
            font_group = d;
        }
        ui.add_space(4.0);
        let mut prefs = cfg.inline_code_prefs.clone().sanitized();
        let prefs_before = prefs.clone();
        let style_before = prefs.default_style();
        let style_id_before = match &style_before {
            InlineCodeStyle::Legacy => "theme".to_string(),
            InlineCodeStyle::Preset(p) => p.id().to_string(),
            InlineCodeStyle::Custom(_) => "custom".to_string(),
        };
        let mut picked_style = style_id_before.clone();
        let mut draft: InlineCodeCustom = match &style_before {
            InlineCodeStyle::Legacy => prefs.default_custom.clone().unwrap_or_default(),
            InlineCodeStyle::Preset(p) => p.seed(),
            InlineCodeStyle::Custom(c) => c.clone(),
        }
        .sanitized();
        let mut draft_changed = false;
        inline_code_preview_card(ui, theme, &style_before);
        ui.add_space(4.0);

        changed |= setting_group(ui, theme, |ui| {
            let mut group_changed = false;
            group_changed |= row(
                ui,
                theme,
                "行内代码字体",
                "行内代码（反引号芯片）使用的等宽字体；未安装的字体选了也不会缺字，会回退到默认代码链。",
                focus,
                |ui| {
                    code_font_select(
                        ui,
                        ui.make_persistent_id("settings_code_font_inline"),
                        &mut font_inline,
                    )
                },
            );
            let style_id = ui.make_persistent_id("settings_inline_code_style");
            group_changed |= row(
                ui,
                theme,
                "默认样式",
                "普通反引号行内代码的默认外观：跟随主题、选择预设，或切到自定义。",
                focus,
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        inline_code_style_select(
                            ui,
                            theme,
                            style_id,
                            &mut self.inline_style_open,
                            &mut picked_style,
                        )
                    })
                    .inner
                },
            );
            if picked_style != style_id_before {
                let style = match picked_style.as_str() {
                    "theme" => InlineCodeStyle::Legacy,
                    "custom" => InlineCodeStyle::Custom(draft.clone().sanitized()),
                    other => InlineCodePreset::from_id(other)
                        .map(InlineCodeStyle::Preset)
                        .unwrap_or(InlineCodeStyle::Legacy),
                };
                prefs.set_default_style(&style);
            }

            let fg_id = ui.make_persistent_id("settings_inline_code_fg");
            let fg_changed = row(
                ui,
                theme,
                "文字颜色",
                "行内代码文字颜色；点圆点选预设，或点加号自定义取色。",
                focus,
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        inline_code_color_control(
                            ui,
                            theme,
                            fg_id,
                            &mut draft.fg,
                            &INLINE_CODE_TEXT_PRESETS,
                            false,
                        )
                    })
                    .inner
                },
            );
            draft_changed |= fg_changed;
            group_changed |= fg_changed;

            let bg_id = ui.make_persistent_id("settings_inline_code_bg");
            let bg_changed = row(
                ui,
                theme,
                "背景色",
                "行内代码底色；可选透明、预设色，或自定义取色。",
                focus,
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        inline_code_color_control(
                            ui,
                            theme,
                            bg_id,
                            &mut draft.bg,
                            &INLINE_CODE_BG_PRESETS,
                            true,
                        )
                    })
                    .inner
                },
            );
            draft_changed |= bg_changed;
            group_changed |= bg_changed;

            let mut border = draft.border;
            let border_id = ui.make_persistent_id("settings_inline_code_border");
            let border_before_row = border;
            group_changed |= row(
                ui,
                theme,
                "边框",
                "行内代码描边：无边框、实线或虚线。",
                focus,
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let options = [
                            (InlineCodeBorder::None, InlineCodeBorder::None.name()),
                            (InlineCodeBorder::Solid, "实线"),
                            (InlineCodeBorder::Dashed, InlineCodeBorder::Dashed.name()),
                        ];
                        segmented_choice(ui, theme, border_id, &options, &mut border)
                    })
                    .inner
                },
            );
            if border != border_before_row {
                draft.border = border;
                draft_changed = true;
            }

            let mut radius = draft.radius;
            let radius_id = ui.make_persistent_id("settings_inline_code_radius");
            let radius_before_row = radius;
            group_changed |= row(
                ui,
                theme,
                "圆角",
                "行内代码的圆角大小；「胶囊」会同时放大内边距。",
                focus,
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let options = [(4u16, "小"), (7u16, "中"), (12u16, "大"), (999u16, "胶囊")];
                        segmented_choice(ui, theme, radius_id, &options, &mut radius)
                    })
                    .inner
                },
            );
            if radius != radius_before_row {
                draft.radius = radius;
                draft_changed = true;
            }

            let mut bold = draft.bold;
            let bold_id = ui.make_persistent_id("settings_inline_code_bold");
            let bold_before_row = bold;
            group_changed |= row(
                ui,
                theme,
                "字重",
                "行内代码使用常规或加粗等宽字体。",
                focus,
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let options = [(false, "常规"), (true, "加粗")];
                        segmented_choice(ui, theme, bold_id, &options, &mut bold)
                    })
                    .inner
                },
            );
            if bold != bold_before_row {
                draft.bold = bold;
                draft_changed = true;
            }

            if draft_changed {
                let custom = draft.clone().sanitized();
                prefs.set_default_style(&InlineCodeStyle::Custom(custom));
                group_changed = true;
            }
            group_changed
        });
        if prefs != prefs_before {
            cfg.inline_code_prefs = prefs;
            changed = true;
        }

        // ---------- 代码块 ----------
        section(
            ui,
            theme,
            "代码块",
            "原「外观」页的代码块背景色与阴影迁移到这里统一管理。",
        );
        let mut code_bg = cfg.color_overrides.get(ThemeColor::CodeBg);
        let code_bg_before = code_bg;
        changed |= setting_group(ui, theme, |ui| {
            let mut group_changed = false;
            group_changed |= row(
                ui,
                theme,
                "代码块字体",
                "代码块使用的等宽字体；未安装的字体选了也不会缺字，会回退到默认代码链。",
                focus,
                |ui| {
                    code_font_select(
                        ui,
                        ui.make_persistent_id("settings_code_font_block"),
                        &mut font_block,
                    )
                },
            );
            group_changed |= row(
                ui,
                theme,
                "代码块背景色",
                "代码块与代码组统一使用 #F6F7FF 浅紫底色；也可选预设纯色、自定义取色或恢复默认。",
                focus,
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        code_bg_control(ui, theme, &mut code_bg)
                    })
                    .inner
                },
            );
            {
                let mut shadow = cfg.code_shadow_size;
                let shadow_changed = row(
                    ui,
                    theme,
                    "代码块阴影",
                    "调整代码块盒子底部的柔和投影；0% 关闭，100% 为网页默认，200% 更明显。",
                    focus,
                    |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            settings_stepper(
                                ui,
                                theme,
                                ui.make_persistent_id("settings_code_shadow_stepper"),
                                &mut shadow,
                                0.0,
                                200.0,
                                10.0,
                                "%",
                                0,
                            )
                        })
                        .inner
                    },
                );
                if shadow_changed {
                    cfg.code_shadow_size = markd_core::workspace::clamp_code_shadow_size(shadow);
                }
                group_changed |= shadow_changed;
            }
            group_changed
        });
        if code_bg != code_bg_before {
            cfg.color_overrides.set(ThemeColor::CodeBg, code_bg);
        }

        // ---------- 代码组 ----------
        section(
            ui,
            theme,
            "代码组",
            "代码组可以单独选一套等宽字体，与代码块互不影响。",
        );
        changed |= setting_group(ui, theme, |ui| {
            row(
                ui,
                theme,
                "代码组字体",
                "代码组使用的等宽字体；未安装的字体选了也不会缺字，会回退到默认代码链。",
                focus,
                |ui| {
                    code_font_select(
                        ui,
                        ui.make_persistent_id("settings_code_font_group"),
                        &mut font_group,
                    )
                },
            )
        });

        if font_inline != cfg.code_font_inline {
            cfg.code_font_inline = font_inline;
            changed = true;
        }
        if font_block != cfg.code_font_block {
            cfg.code_font_block = font_block;
            changed = true;
        }
        if font_group != cfg.code_font_group {
            cfg.code_font_group = font_group;
            changed = true;
        }

        changed
    }

    /// 字体库页：列出可按需下载的开源字体，带下载 / 进度 / 已安装状态。
    ///
    /// 字体都不随安装包分发；下载在后台线程进行，校验通过后由 `markd-core-font`
    /// 重新注册进 egui，本页只负责展示与触发。
    /// 「智能体」页：默认智能体、权限、已安装列表（可启用/禁用、单智能体权限）与可安装预留位。
    fn show_completion_page(&mut self, ui: &mut egui::Ui, theme: &Theme) -> bool {
        let pal = settings_palette(theme);
        ui.label(RichText::new("续写").size(17.0).strong().color(pal.ink));
        ui.add_space(12.0);
        let width = ui.available_width();
        let (line_rect, _) = ui.allocate_exact_size(egui::vec2(width, 2.0), egui::Sense::hover());
        ui.painter().hline(
            line_rect.x_range(),
            line_rect.center().y,
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(8.0);

        let mut config = self
            .acp_config
            .take()
            .unwrap_or_else(|| AcpConfig::load(&default_config_path()));
        let mut changed = false;

        // 收取本地 Ollama 模型探测结果；探测失败后下次进入页面或点刷新再试。
        if let Some(rx) = self.acp_local_probe_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok(models)) => {
                    self.acp_local_probe_rx = None;
                    self.acp_local_models = Some(models);
                    self.acp_local_probe_error = None;
                }
                Ok(Err(err)) => {
                    self.acp_local_probe_rx = None;
                    self.acp_local_models = None;
                    self.acp_local_probe_error = Some(err);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(120));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.acp_local_probe_rx = None;
                    self.acp_local_probe_error = Some("本地模型检测线程意外退出".to_string());
                }
            }
        }
        if let Some(rx) = self.cloud_api_test_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok(report)) => {
                    self.cloud_api_test_rx = None;
                    self.cloud_api_test_pending = false;
                    self.cloud_api_test_message = Some((
                        true,
                        format!(
                            "连接成功：首字 {}ms，完成 {}ms，返回「{}」",
                            report.first_chunk_ms, report.total_ms, report.preview
                        ),
                    ));
                }
                Ok(Err(err)) => {
                    self.cloud_api_test_rx = None;
                    self.cloud_api_test_pending = false;
                    self.cloud_api_test_message = Some((false, format!("连接失败：{err}")));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.cloud_api_test_rx = None;
                    self.cloud_api_test_pending = false;
                    self.cloud_api_test_message =
                        Some((false, "连接失败：API 测试线程意外退出".to_string()));
                }
            }
        }
        if let Some(rx) = self.acp_test_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok(report)) => {
                    self.acp_test_rx = None;
                    self.acp_test_pending = false;
                    self.acp_test_message = Some((
                        true,
                        format!(
                            "ACP 可用（{}）：首字 {}ms，完成 {}ms，返回「{}」",
                            report.agent_name,
                            report.first_message_ms,
                            report.total_ms,
                            report.preview
                        ),
                    ));
                }
                Ok(Err(err)) => {
                    self.acp_test_rx = None;
                    self.acp_test_pending = false;
                    self.acp_test_message = Some((false, format!("ACP 测试失败：{err}")));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.acp_test_rx = None;
                    self.acp_test_pending = false;
                    self.acp_test_message =
                        Some((false, "ACP 测试失败：测试线程意外退出".to_string()));
                }
            }
        }
        if let Some(rx) = self.local_test_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok(report)) => {
                    self.local_test_rx = None;
                    self.local_test_pending = false;
                    self.local_test_message = Some((
                        true,
                        format!(
                            "本地模型可用：首字 {}ms，完成 {}ms，返回「{}」",
                            report.first_chunk_ms, report.total_ms, report.preview
                        ),
                    ));
                }
                Ok(Err(err)) => {
                    self.local_test_rx = None;
                    self.local_test_pending = false;
                    self.local_test_message = Some((false, format!("本地模型测试失败：{err}")));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.local_test_rx = None;
                    self.local_test_pending = false;
                    self.local_test_message =
                        Some((false, "本地模型测试失败：测试线程意外退出".to_string()));
                }
            }
        }
        if config.auto_complete
            && config.local_completion
            && self.acp_local_models.is_none()
            && self.acp_local_probe_error.is_none()
            && self.acp_local_probe_rx.is_none()
        {
            let base = if config.local_base_url.trim().is_empty() {
                local_completion::DEFAULT_LOCAL_BASE_URL.to_string()
            } else {
                config
                    .local_base_url
                    .trim()
                    .trim_end_matches('/')
                    .to_string()
            };
            self.start_acp_local_probe(base);
        }

        let local_models_now = self.acp_local_models.clone().unwrap_or_default();
        let local_probing_now = self.acp_local_probe_rx.is_some();
        let local_probe_error_now = self.acp_local_probe_error.clone();
        let mut local_refresh_now = false;

        let mut cloud_test_request = false;
        let cloud_test_pending = self.cloud_api_test_pending;
        let cloud_test_message = self.cloud_api_test_message.clone();
        let mut acp_test_request = false;
        let acp_test_pending = self.acp_test_pending;
        let acp_test_message = self.acp_test_message.clone();
        let mut local_test_request = false;
        let local_test_pending = self.local_test_pending;
        let local_test_message = self.local_test_message.clone();

        let shared_changed = setting_group(ui, theme, |ui| {
            let mut group_changed = false;
            let master_changed = bool_row(
                ui,
                theme,
                "自动补全",
                "续写总开关（默认关闭）。打开后，下方已启用的云端极速 / ACP 兜底 / 本地补全通道才会在光标停顿后显示半透明续写建议；按 Tab 接受，Esc 取消。",
                None,
                &mut config.auto_complete,
            );
            if master_changed && !config.auto_complete {
                // 关闭总开关时同步关掉各通道，避免出现「开关显示开着但完全不触发」的状态。
                config.cloud_api_enabled = false;
                config.auto_connect = false;
                config.local_completion = false;
            }
            group_changed |= master_changed;
            group_changed |= bool_row(
                ui,
                theme,
                "下一个编辑建议",
                "按 Tab 接受续写后，立即在落点继续给出下一段修改 / 续写建议。",
                None,
                &mut config.next_edit_suggestion,
            );
            group_changed
        });

        completion_section_title(
            ui,
            theme,
            "云端极速",
            "直连 OpenAI 兼容接口 · 首字通常 0.4～1 秒",
        );
        let cloud_changed_group = setting_group(ui, theme, |ui| {
            let mut group_changed = false;
            let cloud_before = config.cloud_api_enabled;
            let cloud_changed = bool_row(
                ui,
                theme,
                "云端 API 补全（极速）",
                "直连 OpenAI 兼容流式接口，不经过 ACP；首字通常 0.4～1 秒，适合即时幽灵文字交互。",
                None,
                &mut config.cloud_api_enabled,
            );
            if cloud_changed && !cloud_before && config.cloud_api_enabled {
                config.auto_complete = true;
            }
            group_changed |= cloud_changed;
            if config.cloud_api_enabled {
                group_changed |= row(
                    ui,
                    theme,
                    "服务商",
                    "选择国内主流大模型平台，自动填入 OpenAI 兼容 API 地址与推荐极速模型；下方地址和模型仍可手动修改。",
                    None,
                    |ui| {
                        let current =
                            cloud_completion::provider_for_base_url(&config.cloud_api_base_url);
                        let selected_text = current.map(|p| p.name).unwrap_or("自定义（手动填写）");
                        let mut picked: Option<CloudProviderPreset> = None;
                        egui::ComboBox::from_id_salt("settings_cloud_api_provider")
                            .selected_text(selected_text)
                            .width(230.0)
                            .show_ui(ui, |ui| {
                                for preset in cloud_completion::CLOUD_PROVIDERS {
                                    let selected = current.is_some_and(|p| p.id == preset.id);
                                    if ui.selectable_label(selected, preset.name).clicked() {
                                        picked = Some(*preset);
                                    }
                                }
                            });
                        if let Some(preset) = picked {
                            if config.cloud_api_base_url.trim_end_matches('/')
                                != preset.base_url.trim_end_matches('/')
                                || config.cloud_api_model.trim() != preset.default_model
                            {
                                config.cloud_api_base_url = preset.base_url.to_string();
                                config.cloud_api_model = preset.default_model.to_string();
                                return true;
                            }
                        }
                        false
                    },
                );
                group_changed |= row(
                    ui,
                    theme,
                    "API 地址",
                    "OpenAI 兼容接口的基础地址；选择服务商后自动填入，也可改成自建代理或兼容网关地址。",
                    None,
                    |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut config.cloud_api_base_url)
                                .id(ui.make_persistent_id("settings_cloud_api_base_url"))
                                .desired_width(260.0)
                                .hint_text("https://…/v1"),
                        )
                        .changed()
                    },
                );
                let selected_provider =
                    cloud_completion::provider_for_base_url(&config.cloud_api_base_url);
                let key_desc = match selected_provider {
                    Some(p) => format!(
                        "在「{}」控制台申请 API Key；保存在本机 ~/.markd/acp/config.json，只填 Key 即可，不要带 Bearer 前缀。",
                        p.name
                    ),
                    None => {
                        "保存在本机 ~/.markd/acp/config.json；只填 Key 即可，不要带 Bearer 前缀。"
                            .to_string()
                    }
                };
                group_changed |= row(ui, theme, "API Key", &key_desc, None, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut config.cloud_api_key)
                            .id(ui.make_persistent_id("settings_cloud_api_key"))
                            .desired_width(260.0)
                            .password(true)
                            .hint_text("sk-…"),
                    )
                    .changed()
                });
                let model_desc = match selected_provider {
                    Some(p) => format!(
                        "{} 推荐：{}；可直接修改为该平台的其他模型。",
                        p.name,
                        p.models.join(" / ")
                    ),
                    None => {
                        "填写平台支持的模型名，例如 qwen-flash、deepseek-flash、glm-5.3-flash。"
                            .to_string()
                    }
                };
                let model_hint = selected_provider
                    .map(|p| p.default_model)
                    .unwrap_or("模型名");
                group_changed |= row(ui, theme, "API 模型", &model_desc, None, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut config.cloud_api_model)
                            .id(ui.make_persistent_id("settings_cloud_api_model"))
                            .desired_width(220.0)
                            .hint_text(model_hint),
                    )
                    .changed()
                });
                group_changed |= row(
                    ui,
                    theme,
                    "测试 API",
                    "发送一条极短请求，检查 API 地址、Key 与模型是否可用，并显示首字延迟与返回内容。",
                    None,
                    |ui| {
                        let pending = cloud_test_pending;
                        if ui
                            .add_enabled(
                                !pending,
                                egui::Button::new(if pending {
                                    "测试中…"
                                } else {
                                    "测试 API"
                                }),
                            )
                            .clicked()
                        {
                            cloud_test_request = true;
                        }
                        false
                    },
                );
            }
            group_changed
        });
        if let Some((ok, message)) = cloud_test_message {
            ui.add_space(6.0);
            let color = if ok {
                pal.primary
            } else {
                Color32::from_rgb(220, 38, 38)
            };
            ui.label(RichText::new(message).size(11.5).color(color));
        }

        completion_section_title(
            ui,
            theme,
            "ACP 兜底",
            "后台连接默认智能体 · 质量更高、通常需数秒",
        );
        let acp_changed_group = setting_group(ui, theme, |ui| {
            let mut group_changed = false;
            let acp_before = config.auto_connect;
            let acp_changed = bool_row(
                ui,
                theme,
                "云端模型（ACP·质量兜底）",
                "启动 Markd 时在后台静默连接默认智能体，通过 ACP 提供质量更高的续写建议（通常需要数秒）。",
                None,
                &mut config.auto_connect,
            );
            if acp_changed && !acp_before && config.auto_connect {
                config.auto_complete = true;
            }
            group_changed |= acp_changed;
            group_changed |= row(
                ui,
                theme,
                "续写底层模型",
                "云端续写使用的智能体；默认 CodeBuddy（国内响应更快），可按已启用 / 已安装的智能体自定义。",
                None,
                |ui| {
                    let mut picked = false;
                    let resolved_id = config.completion_agent_id();
                    let custom = config.completion_agent_id.clone();
                    let resolved_name = resolved_id
                        .as_deref()
                        .and_then(|id| config.agents.iter().find(|a| a.id == id))
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| "未选择".to_string());
                    let selected_text = custom
                        .as_deref()
                        .and_then(|id| config.agents.iter().find(|a| a.id == id))
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| format!("自动（{resolved_name}）"));
                    egui::ComboBox::from_id_salt("settings_acp_completion_agent")
                        .selected_text(selected_text)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(custom.is_none(), "自动选择（优先 CodeBuddy）")
                                .clicked()
                            {
                                config.completion_agent_id = None;
                                picked = true;
                            }
                            ui.separator();
                            let choices: Vec<(String, String)> = config
                                .agents
                                .iter()
                                .filter(|a| a.enabled)
                                .map(|a| (a.id.clone(), a.name.clone()))
                                .collect();
                            for (id, name) in choices {
                                if ui
                                    .selectable_label(custom.as_deref() == Some(id.as_str()), name)
                                    .clicked()
                                {
                                    config.completion_agent_id = Some(id);
                                    picked = true;
                                }
                            }
                        });
                    picked
                },
            );
            group_changed |= row(
                ui,
                theme,
                "测试 ACP",
                "启动当前续写底层智能体并发送一条极短提示，验证能否正常建立会话并返回内容。",
                None,
                |ui| {
                    let pending = acp_test_pending;
                    if ui
                        .add_enabled(
                            !pending,
                            egui::Button::new(if pending {
                                "测试中…"
                            } else {
                                "测试 ACP"
                            }),
                        )
                        .clicked()
                    {
                        acp_test_request = true;
                    }
                    false
                },
            );
            group_changed
        });
        if let Some((ok, message)) = acp_test_message {
            ui.add_space(6.0);
            let color = if ok {
                pal.primary
            } else {
                Color32::from_rgb(220, 38, 38)
            };
            ui.label(RichText::new(message).size(11.5).color(color));
        }

        completion_section_title(
            ui,
            theme,
            "本地补全",
            "本机 Ollama 小模型 · 停顿约 0.14 秒即开始流式续写",
        );
        let local_changed_group = setting_group(ui, theme, |ui| {
            let mut group_changed = false;
            let local_before = config.local_completion;
            let local_changed = bool_row(
                ui,
                theme,
                "本地补全模型",
                "使用本机 Ollama 小模型；与云端模型同时开启时先显示本地预览、再由云端结果覆盖。",
                None,
                &mut config.local_completion,
            );
            if local_changed && !local_before && config.local_completion {
                config.auto_complete = true;
            }
            group_changed |= local_changed;
            if config.local_completion {
                let installed = local_models_now.clone();
                let current = config.local_model.clone();
                let probing = local_probing_now;
                group_changed |= row(
                    ui,
                    theme,
                    "本地模型",
                    "从本机 Ollama 已安装模型或推荐列表中选择用于续写的模型。",
                    None,
                    |ui| {
                        let mut picked = false;
                        let mut chosen: Option<String> = None;
                        egui::ComboBox::from_id_salt("settings_acp_local_model")
                            .selected_text(current.clone())
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                let mut seen: Vec<String> = Vec::new();
                                if !installed.is_empty() {
                                    ui.label(
                                        RichText::new("已安装（本机 Ollama）")
                                            .size(11.0)
                                            .color(pal.muted),
                                    );
                                    for m in &installed {
                                        if seen.iter().any(|n| n == &m.name) {
                                            continue;
                                        }
                                        seen.push(m.name.clone());
                                        let label = format!("{}（已安装）", m.name);
                                        if ui.selectable_label(current == m.name, label).clicked() {
                                            chosen = Some(m.name.clone());
                                        }
                                    }
                                    ui.separator();
                                }
                                ui.label(
                                    RichText::new("推荐模型（未安装时可执行 ollama pull）")
                                        .size(11.0)
                                        .color(pal.muted),
                                );
                                for rec in local_completion::RECOMMENDED_LOCAL_MODELS {
                                    let has = installed.iter().any(|m| {
                                        local_completion::model_installed(
                                            std::slice::from_ref(m),
                                            rec.id,
                                        )
                                    });
                                    let label = format!(
                                        "{} · {} · {}（{}）",
                                        rec.id,
                                        rec.label,
                                        rec.size,
                                        if has { "已安装" } else { "未安装" }
                                    );
                                    if ui.selectable_label(current == rec.id, label).clicked() {
                                        chosen = Some(rec.id.to_string());
                                    }
                                }
                            });
                        if let Some(name) = chosen {
                            config.local_model = name;
                            picked = true;
                        }
                        if ui
                            .add_enabled(
                                !probing,
                                egui::Button::new(if probing {
                                    "检测中…"
                                } else {
                                    "刷新检测"
                                }),
                            )
                            .clicked()
                        {
                            local_refresh_now = true;
                        }
                        picked
                    },
                );
            }
            group_changed |= row(
                ui,
                theme,
                "测试本地模型",
                "调用当前 Ollama 本地模型生成一小段文字，验证模型已安装、服务可用，并显示首字延迟。",
                None,
                |ui| {
                    let pending = local_test_pending;
                    if ui
                        .add_enabled(
                            !pending,
                            egui::Button::new(if pending {
                                "测试中…"
                            } else {
                                "测试模型"
                            }),
                        )
                        .clicked()
                    {
                        local_test_request = true;
                    }
                    false
                },
            );
            group_changed
        });
        if let Some((ok, message)) = local_test_message {
            ui.add_space(6.0);
            let color = if ok {
                pal.primary
            } else {
                Color32::from_rgb(220, 38, 38)
            };
            ui.label(RichText::new(message).size(11.5).color(color));
        }
        changed |=
            shared_changed || cloud_changed_group || acp_changed_group || local_changed_group;

        if cloud_test_request {
            let base = config.cloud_api_base_url.trim().to_string();
            let key = config.cloud_api_key.trim().to_string();
            let model = config.cloud_api_model.trim().to_string();
            if base.is_empty() || key.is_empty() || model.is_empty() {
                self.cloud_api_test_pending = false;
                self.cloud_api_test_message = Some((
                    false,
                    "连接失败：请先填写 API 地址、API Key 与 API 模型".to_string(),
                ));
            } else {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(cloud_completion::test_connection(&base, &key, &model));
                });
                self.cloud_api_test_rx = Some(rx);
                self.cloud_api_test_pending = true;
                self.cloud_api_test_message = None;
            }
        }
        if acp_test_request {
            let agent = config
                .completion_agent_id()
                .as_deref()
                .and_then(|id| config.agent(id))
                .cloned();
            match agent {
                Some(agent) => {
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(markd_acp::agent_test::test_agent(agent));
                    });
                    self.acp_test_rx = Some(rx);
                    self.acp_test_pending = true;
                    self.acp_test_message = None;
                }
                None => {
                    self.acp_test_pending = false;
                    self.acp_test_message =
                        Some((false, "ACP 测试失败：未找到可用的续写智能体".to_string()));
                }
            }
        }
        if local_test_request {
            let base = if config.local_base_url.trim().is_empty() {
                local_completion::DEFAULT_LOCAL_BASE_URL.to_string()
            } else {
                config
                    .local_base_url
                    .trim()
                    .trim_end_matches('/')
                    .to_string()
            };
            let model = config.local_model.trim().to_string();
            if model.is_empty() {
                self.local_test_pending = false;
                self.local_test_message =
                    Some((false, "本地模型测试失败：请先选择本地模型".to_string()));
            } else {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(local_completion::test_model(&base, &model));
                });
                self.local_test_rx = Some(rx);
                self.local_test_pending = true;
                self.local_test_message = None;
            }
        }
        if local_refresh_now {
            self.acp_local_models = None;
            self.acp_local_probe_error = None;
            let base = if config.local_base_url.trim().is_empty() {
                local_completion::DEFAULT_LOCAL_BASE_URL.to_string()
            } else {
                config
                    .local_base_url
                    .trim()
                    .trim_end_matches('/')
                    .to_string()
            };
            self.start_acp_local_probe(base);
        }
        ui.add_space(4.0);
        if let Some(status) = self.acp_completion_status.clone() {
            ui.add_space(4.0);
            ui.label(RichText::new(status).size(11.5).color(pal.muted));
        }
        if config.auto_complete && config.local_completion {
            ui.add_space(4.0);
            let base = if config.local_base_url.trim().is_empty() {
                local_completion::DEFAULT_LOCAL_BASE_URL
            } else {
                config.local_base_url.trim()
            };
            if local_probing_now {
                ui.label(
                    RichText::new(format!("正在检测本机 Ollama（{base}）…"))
                        .size(11.5)
                        .color(pal.muted),
                );
            } else if let Some(err) = local_probe_error_now.clone() {
                ui.label(
                    RichText::new(format!(
                        "未检测到可用的 Ollama：{err}。请先安装并启动 Ollama（https://ollama.com/download），然后点「刷新检测」。"
                    ))
                    .size(11.5)
                    .color(pal.muted),
                );
            } else if self.acp_local_models.is_some() {
                let installed = local_models_now
                    .iter()
                    .map(|m| m.name.as_str())
                    .collect::<Vec<_>>();
                let current_ready =
                    local_completion::model_installed(&local_models_now, &config.local_model);
                if current_ready {
                    ui.label(
                        RichText::new(format!(
                            "已检测到 Ollama，本地模型 {} 已就绪；已安装：{}。",
                            config.local_model,
                            if installed.is_empty() {
                                "无".to_string()
                            } else {
                                installed.join("、")
                            }
                        ))
                        .size(11.5)
                        .color(pal.muted),
                    );
                } else {
                    ui.label(
                        RichText::new(format!(
                            "已检测到 Ollama，但尚未安装本地模型 {}。请在终端执行：ollama pull {}（已安装：{}）。",
                            config.local_model,
                            config.local_model,
                            if installed.is_empty() {
                                "无".to_string()
                            } else {
                                installed.join("、")
                            }
                        ))
                        .size(11.5)
                        .color(pal.muted),
                    );
                }
            }
            ui.label(
                RichText::new("未安装 Ollama 时：先到 https://ollama.com/download 安装并启动，再执行 ollama pull qwen2.5:1.5b；推荐模型：qwen2.5:0.5b（约 400 MB，极速预览）、qwen2.5:1.5b（约 1 GB，推荐）、qwen2.5:3b（约 2 GB）、qwen2.5-coder:3b（约 2 GB）、qwen3:4b（约 2.6 GB）。")
                    .size(11.0)
                    .color(pal.muted),
            );
        }

        if let Some(notice) = self.acp_notice.clone() {
            ui.add_space(8.0);
            ui.label(RichText::new(notice).size(11.5).color(pal.primary));
        }
        if changed {
            match config.save(&default_config_path()) {
                Ok(()) => {
                    self.acp_changed = true;
                }
                Err(err) => {
                    self.acp_notice = Some(format!("保存续写配置失败：{err}"));
                }
            }
        }
        self.acp_config = Some(config);
        changed
    }

    /// 「云盘」页：同步选项 + 自定义云盘提供方管理（markd-ui-cloud 提供正文）。
    fn show_cloud_page(&mut self, ui: &mut egui::Ui, theme: &Theme, cfg: &mut Config) -> bool {
        self.cloud_panel.ui(ui, theme, cfg)
    }

    fn show_agents_page(&mut self, ui: &mut egui::Ui, theme: &Theme) -> bool {
        // 先收取后台注册表更新结果，再决定本帧列表内容。
        let mut registry_updated = false;
        if let Some(rx) = self.acp_registry_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok(status)) => {
                    self.acp_registry_rx = None;
                    self.acp_notice = Some(format!(
                        "官方注册表已更新：{} 个智能体（v{}）",
                        status.agent_count, status.version
                    ));
                    registry_updated = true;
                }
                Ok(Err(err)) => {
                    self.acp_registry_rx = None;
                    self.acp_notice =
                        Some(format!("更新官方注册表失败：{err}；继续使用当前版本。"));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.acp_registry_rx = None;
                }
            }
        }
        if registry_updated {
            // 目录可能新增了本机已安装的条目，重新检测并并入配置。
            self.acp_detected = None;
        }
        if !self.acp_registry_auto_fetched && self.acp_detected.is_none() {
            self.start_acp_registry_refresh();
        }
        let pal = settings_palette(theme);
        ui.label(RichText::new("智能体").size(17.0).strong().color(pal.ink));
        ui.add_space(12.0);
        let width = ui.available_width();
        let (line_rect, _) = ui.allocate_exact_size(egui::vec2(width, 2.0), egui::Sense::hover());
        ui.painter().hline(
            line_rect.x_range(),
            line_rect.center().y,
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(8.0);

        let mut config = self
            .acp_config
            .take()
            .unwrap_or_else(|| AcpConfig::load(&default_config_path()));
        let mut changed = false;
        let mut refresh = false;
        let mut clicked_notice: Option<String> = None;

        // 首次进入本页、点刷新、以及停留本页期间定期重扫本机：把新装好的官方注册表
        // 智能体自动并入配置，这样装完 Kimi Code 等工具后无需重启就会出现在「已安装」，
        // 同时从「可安装」里移除，两边计数保持一致。
        let now = ui.input(|i| i.time);
        const ACP_AUTO_RESCAN_SECS: f64 = 3.0;
        let should_rescan =
            self.acp_detected.is_none() || (now - self.acp_last_scan) >= ACP_AUTO_RESCAN_SECS;
        if should_rescan {
            self.acp_last_scan = now;
            if sync_detected_registry_agents(&mut config) {
                changed = true;
            }
            // 本机检测：默认智能体下拉与下方「已安装 / 可安装」列表共用同一份结果。
            self.acp_detected = Some(detect_acp_commands(&config.agents));
        }
        // 页面停留期间定时重绘以触发上面的自动重扫，动态反映本机新装 / 卸载的智能体。
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(1500));
        let detected = self.acp_detected.clone().unwrap_or_default();

        // ---------- 默认智能体 + 权限 ----------
        changed |= setting_group(ui, theme, |ui| {
            let mut group_changed = false;
            group_changed |= row(
                ui,
                theme,
                "默认智能体",
                "新对话默认使用的智能体。",
                None,
                |ui| {
                    let current_id = config.default_agent_id();
                    let current_label = current_id
                        .as_deref()
                        .and_then(|id| config.agents.iter().find(|a| a.id == id))
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| "未选择".to_string());
                    let mut picked = false;
                    let choices: Vec<(String, String)> = config
                        .agents
                        .iter()
                        .filter(|a| a.enabled && acp_agent_detected(a, &detected))
                        .map(|a| (a.id.clone(), a.name.clone()))
                        .collect();
                    egui::ComboBox::from_id_salt("settings_acp_default_agent")
                        .selected_text(current_label)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            for (id, name) in choices {
                                if ui
                                    .selectable_label(
                                        current_id.as_deref() == Some(id.as_str()),
                                        name,
                                    )
                                    .clicked()
                                {
                                    config.default_agent_id = Some(id.clone());
                                    config.last_agent_id = Some(id);
                                    picked = true;
                                }
                            }
                        });
                    picked
                },
            );
            group_changed |= row(
                ui,
                theme,
                "权限",
                "设置智能体无需询问即可执行的操作。可在下方为单个智能体单独设置。",
                None,
                |ui| {
                    let mut picked = false;
                    let current = config.permission_mode;
                    egui::ComboBox::from_id_salt("settings_acp_permission_mode")
                        .selected_text(current.label())
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            for mode in [
                                PermissionMode::Ask,
                                PermissionMode::AutoApprove,
                                PermissionMode::FullAccess,
                                PermissionMode::PerAgent,
                            ] {
                                if ui.selectable_label(current == mode, mode.label()).clicked() {
                                    config.permission_mode = mode;
                                    picked = true;
                                }
                            }
                        });
                    picked
                },
            );
            group_changed
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "当前权限：{}。{}",
                config.permission_mode.label(),
                config.permission_mode.description()
            ))
            .size(11.5)
            .color(pal.muted),
        );

        if let Some(notice) = self.acp_notice.clone() {
            ui.add_space(8.0);
            ui.label(RichText::new(notice).size(11.5).color(pal.primary));
        }

        // ---------- 已安装 ----------
        let detected_count = config
            .agents
            .iter()
            .filter(|a| detected.get(&a.command).copied().unwrap_or(false))
            .count();
        ui.add_space(8.0);
        let installed_collapsed = self.acp_installed_collapsed;
        let mut toggle_installed = false;
        ui.horizontal(|ui| {
            let title = ui.add(
                egui::Label::new(RichText::new("已安装").size(15.0).strong().color(pal.ink))
                    .sense(egui::Sense::click()),
            );
            if title.clicked() {
                toggle_installed = true;
            }
            ui.add_space(6.0);
            let meta = ui.add(
                egui::Label::new(
                    RichText::new(format!("{} 已检测", detected_count))
                        .size(11.0)
                        .color(pal.muted),
                )
                .sense(egui::Sense::click()),
            );
            if meta.clicked() {
                toggle_installed = true;
            }
            ui.add_space(2.0);
            let arrow = ui.add(
                egui::Label::new(
                    RichText::new(if installed_collapsed { "›" } else { "⌄" })
                        .size(12.0)
                        .color(pal.muted),
                )
                .sense(egui::Sense::click()),
            );
            if arrow.clicked() {
                toggle_installed = true;
            }
            if title.hovered() || meta.hovered() || arrow.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let refresh_label = if self.acp_registry_rx.is_some() {
                    "刷新中…"
                } else {
                    "刷新"
                };
                let refresh_btn =
                    egui::Button::new(RichText::new(refresh_label).size(11.5).color(pal.primary))
                        .frame(false);
                if ui.add(refresh_btn).clicked() {
                    refresh = true;
                }
            });
        });
        if toggle_installed {
            self.acp_installed_collapsed = !installed_collapsed;
        }
        let mut expanded = self.acp_expanded.clone();
        let mut icons = self.acp_icons.clone();
        if !self.acp_installed_collapsed {
            ui.add_space(4.0);
            changed |= setting_group(ui, theme, |ui| {
                let mut group_changed = false;
                let registry = markd_acp::registry::registry_agents();
                for (idx, agent) in config.agents.iter_mut().enumerate() {
                    let is_detected = acp_agent_detected(agent, &detected);
                    if !acp_installed_visible(agent, &detected, &registry) {
                        continue;
                    }
                    group_changed |= acp_agent_row(
                        ui,
                        theme,
                        agent,
                        is_detected,
                        idx,
                        &mut expanded,
                        &mut icons,
                    );
                }
                ui.add_space(6.0);
                group_changed
            });
        }

        // ---------- 可安装（ACP 官方注册表） ----------
        let installable: Vec<RegistryAgent> = acp_installable_agents(&config, &detected);
        let npx_available = command_on_path("npx");
        let uvx_available = command_on_path("uvx");
        ui.add_space(10.0);
        let installable_collapsed = self.acp_installable_collapsed;
        let mut toggle_installable = false;
        ui.horizontal(|ui| {
            let title = ui.add(
                egui::Label::new(RichText::new("可安装").size(15.0).strong().color(pal.ink))
                    .sense(egui::Sense::click()),
            );
            if title.clicked() {
                toggle_installable = true;
            }
            ui.add_space(6.0);
            let meta = ui.add(
                egui::Label::new(
                    RichText::new(format!("{} 智能体", installable.len()))
                        .size(11.0)
                        .color(pal.muted),
                )
                .sense(egui::Sense::click()),
            );
            if meta.clicked() {
                toggle_installable = true;
            }
            ui.add_space(2.0);
            let arrow = ui.add(
                egui::Label::new(
                    RichText::new(if installable_collapsed { "›" } else { "⌄" })
                        .size(12.0)
                        .color(pal.muted),
                )
                .sense(egui::Sense::click()),
            );
            if arrow.clicked() {
                toggle_installable = true;
            }
            if title.hovered() || meta.hovered() || arrow.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        });
        if toggle_installable {
            self.acp_installable_collapsed = !installable_collapsed;
        }
        if !self.acp_installable_collapsed {
            ui.add_space(2.0);
            ui.label(
                RichText::new("来自 ACP 官方注册表；本机已安装的会自动出现在「已安装」，其余点击条目查看安装/运行命令。")
                    .size(11.5)
                    .color(pal.muted),
            );
            let status = markd_acp::registry::registry_status();
            let mut status_text = format!(
                "注册表 v{} · 共 {} 个条目 · 来源：{}",
                if status.version.is_empty() {
                    "未知"
                } else {
                    status.version.as_str()
                },
                status.agent_count,
                status.source.label()
            );
            if let Some(at) = &status.updated_at {
                status_text.push_str(&format!(" · 同步于 {at}"));
            }
            if self.acp_registry_rx.is_some() {
                status_text.push_str(" · 正在检查官方更新…");
            }
            ui.add_space(2.0);
            ui.label(RichText::new(status_text).size(10.5).color(pal.muted));
            ui.add_space(4.0);
            setting_group(ui, theme, |ui| {
                for (idx, reg) in installable.iter().enumerate() {
                    acp_registry_row(
                        ui,
                        theme,
                        reg,
                        idx,
                        &mut expanded,
                        &mut clicked_notice,
                        npx_available,
                        uvx_available,
                        &mut icons,
                    );
                }
                ui.add_space(6.0);
                false
            });
        }
        self.acp_expanded = expanded;
        if clicked_notice.is_some() {
            self.acp_notice = clicked_notice;
        }
        if refresh {
            if sync_detected_registry_agents(&mut config) {
                changed = true;
            }
            self.acp_last_scan = ui.input(|i| i.time);
            self.acp_detected = Some(detect_acp_commands(&config.agents));
            self.start_acp_registry_refresh();
        }
        if changed {
            match config.save(&default_config_path()) {
                Ok(()) => {
                    self.acp_changed = true;
                }
                Err(err) => {
                    self.acp_notice = Some(format!("保存智能体配置失败：{err}"));
                }
            }
        }
        self.acp_icons = icons;
        self.acp_config = Some(config);
        changed
    }

    fn show_fonts_page(&mut self, ui: &mut egui::Ui, theme: &Theme) -> bool {
        use markd_core_font::font_download;

        let pal = settings_palette(theme);
        let dl = font_download::status();

        ui.label(RichText::new("字体库").size(17.0).strong().color(pal.ink));
        ui.add_space(12.0);
        let width = ui.available_width();
        let (line_rect, _) = ui.allocate_exact_size(egui::vec2(width, 2.0), egui::Sense::hover());
        ui.painter().hline(
            line_rect.x_range(),
            line_rect.center().y,
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(8.0);

        // ---------- 核心字体 ----------
        section(
            ui,
            theme,
            "核心字体",
            "不随安装包分发，首次启动时在后台下载并校验 SHA-256；失败时正文与代码各自回退到系统字体。",
        );
        setting_group(ui, theme, |ui| {
            for core in font_download::CORE_FONTS {
                Self::core_font_row(ui, theme, core, &dl);
            }
            ui.add_space(10.0);
            false
        });

        // ---------- 开源字体 ----------
        section(
            ui,
            theme,
            "开源字体",
            "点击下载后从公共 CDN 拉到本地缓存目录，校验通过即可在标题 / 段落的字体下拉里选用。",
        );
        setting_group(ui, theme, |ui| {
            for entry in font_download::CATALOG {
                Self::font_entry_row(ui, theme, entry, &dl);
            }
            ui.add_space(10.0);
            false
        });

        if dl.running {
            // 后台线程不会主动唤醒 UI，下载期间自己定时重绘刷新进度条。
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
        if let Some(err) = &dl.last_error {
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("上次下载失败：{err}"))
                    .size(11.5)
                    .color(pal.primary),
            );
        }

        false
    }

    /// 核心字体行：名称 + 许可 / 体积 / 状态 + 下载 / 重试按钮。
    ///
    /// 核心字体启动时会自动补齐，这里的按钮只用于下载失败后手动重试。
    fn core_font_row(
        ui: &mut egui::Ui,
        theme: &Theme,
        core: &'static markd_core_font::font_download::CoreFont,
        dl: &markd_core_font::font_download::Status,
    ) {
        use markd_core_font::font_download;

        let pal = settings_palette(theme);
        let installed = font_download::core_looks_installed(core);
        let downloading = dl.running && dl.label == Some(core.display);
        let size_mb = font_download::core_size(core) as f32 / 1e6;
        let status = if downloading {
            "正在下载…"
        } else if installed {
            "已安装"
        } else {
            "未安装，启动时会自动下载"
        };

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(core.display)
                        .size(13.0)
                        .strong()
                        .color(pal.ink),
                );
                ui.label(
                    RichText::new(format!("{} · {size_mb:.1} MB · {status}", core.license))
                        .size(11.5)
                        .color(pal.muted),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if downloading {
                    "下载中…"
                } else if installed {
                    "已安装"
                } else if dl.last_error.is_some() {
                    "重试"
                } else {
                    "下载"
                };
                let btn = ui.add_enabled(!dl.running && !installed, egui::Button::new(label));
                if btn.clicked() {
                    // 网络请求不能阻塞 UI 线程：后台下载，完成后自己重新注册字体。
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let mut noop = |_: usize, _: u64, _: u64| {};
                        let _ = font_download::download_and_install(&ctx, &mut noop);
                        ctx.request_repaint();
                    });
                }
            });
        });
        if downloading {
            let total = dl.total.max(1) as f32;
            let frac = (dl.done as f32 / total).clamp(0.0, 1.0);
            let file = core
                .files
                .get(dl.file_index)
                .map(|f| f.file_name)
                .unwrap_or_default();
            ui.add_space(6.0);
            ui.add(egui::ProgressBar::new(frac).text(format!(
                "{file}  {:.1} / {:.1} MB",
                dl.done as f32 / 1e6,
                dl.total as f32 / 1e6
            )));
        }
    }

    /// 字体库里的一个条目行：名称 + 用途 / 许可 / 体积 + 状态 + 下载按钮。
    fn font_entry_row(
        ui: &mut egui::Ui,
        theme: &Theme,
        entry: &'static markd_core_font::font_download::FontEntry,
        dl: &markd_core_font::font_download::Status,
    ) {
        use markd_core_font::font_download;

        let pal = settings_palette(theme);
        let installed = font_download::entry_looks_installed(entry);
        let downloading = dl.running && dl.label == Some(entry.display);
        let size_mb = font_download::entry_size(entry) as f32 / 1e6;
        let role = match entry.role {
            font_download::Role::Cjk => "中文",
            font_download::Role::Latin => "英文",
        };
        let status = if downloading {
            "正在下载…"
        } else if installed {
            "已安装"
        } else {
            "未安装"
        };

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(entry.display)
                        .size(13.0)
                        .strong()
                        .color(pal.ink),
                );
                ui.label(
                    RichText::new(format!(
                        "{role} · {} · {size_mb:.1} MB · {status}",
                        entry.license
                    ))
                    .size(11.5)
                    .color(pal.muted),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if downloading {
                    "下载中…"
                } else if installed {
                    "已安装"
                } else {
                    "下载"
                };
                let btn = ui.add_enabled(!dl.running && !installed, egui::Button::new(label));
                if btn.clicked() {
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || {
                        let mut noop = |_: usize, _: u64, _: u64| {};
                        let _ = font_download::download_entry_and_install(&ctx, entry, &mut noop);
                        ctx.request_repaint();
                    });
                }
            });
        });
        if downloading {
            let total = dl.total.max(1) as f32;
            let frac = (dl.done as f32 / total).clamp(0.0, 1.0);
            ui.add_space(6.0);
            ui.add(egui::ProgressBar::new(frac).text(format!(
                "{:.1} / {:.1} MB",
                dl.done as f32 / 1e6,
                dl.total as f32 / 1e6
            )));
        }
    }

    /// 表格设置页：顶部固定实时迷你预览，下方是可滚动的表格属性列表。
    /// 所有属性都直接写回 `Config`，由 app 层每帧 `apply_config` 同步到主编辑区的
    /// 真实表格（`set_table_display` / `table_bar_hidden`），不需要等确认或重开文档。
    fn show_table_page(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        cfg: &mut Config,
        focus: Option<&str>,
    ) -> bool {
        let pal = settings_palette(theme);
        let full_w = ui.available_width();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new("表格").size(17.0).strong().color(pal.ink));
            ui.label(
                RichText::new("样式与交互 · 修改即时同步到主编辑区")
                    .size(11.5)
                    .color(pal.muted),
            );
        });
        ui.add_space(10.0);
        let (line_rect, _) = ui.allocate_exact_size(egui::vec2(full_w, 1.0), egui::Sense::hover());
        ui.painter().hline(
            line_rect.x_range(),
            line_rect.center().y,
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(10.0);

        table_preview_card(ui, theme, cfg);
        ui.add_space(10.0);

        let mut changed = false;
        egui::ScrollArea::vertical()
            .id_salt("settings_table_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                section(ui, theme, "显示与交互", "");
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "表格快捷工具条",
                        "点击表格单元格时，在表格右上角显示复制、删除、折叠与设置按钮。",
                        focus,
                        &mut cfg.table_quick_bar,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "单元格 Tab 导航",
                        "按 Tab 在单元格之间移动焦点，Shift + Tab 返回上一格。",
                        focus,
                        &mut cfg.table_tab_nav,
                    );
                    group_changed
                });

                section(ui, theme, "外观样式", "");
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    let mut table_font = markd_core::workspace::table_font_size_px(cfg);
                    let custom_font = cfg.table_font_size.is_some();
                    let mut reset_follow = false;
                    let font_desc = format!(
                        "表格单元格文字大小；默认跟随正文普通段落并自动小一档（当前 {:.1}px），也可单独调整 10–36px。",
                        markd_core::workspace::table_font_size_for_body(cfg.paragraph.size)
                    );
                    let font_changed = row(
                        ui,
                        theme,
                        "表格字体大小",
                        &font_desc,
                        focus,
                        |ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let changed = settings_stepper(
                                        ui,
                                        theme,
                                        ui.make_persistent_id("settings_table_font_size"),
                                        &mut table_font,
                                        10.0,
                                        36.0,
                                        0.5,
                                        "px",
                                        1,
                                    );
                                    if custom_font {
                                        let resp = ui.add(
                                            egui::Button::new(
                                                RichText::new("恢复默认")
                                                    .size(11.0)
                                                    .color(pal.muted),
                                            )
                                            .frame(false),
                                        );
                                        if resp.clicked() {
                                            reset_follow = true;
                                        }
                                    }
                                    changed
                                },
                            )
                            .inner
                        },
                    );
                    if reset_follow {
                        cfg.table_font_size = None;
                        group_changed = true;
                    } else if font_changed {
                        cfg.table_font_size = Some(markd_core::workspace::clamp_table_font_size(
                            table_font,
                        ));
                        group_changed = true;
                    }
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "斑马纹",
                        "数据行隔行铺一层很淡的主题色底纹，长表格横向阅读更不容易串行。",
                        focus,
                        &mut cfg.table_zebra,
                    );
                    let border_before = cfg.table_border;
                    let mut picked_border = border_before;
                    let border_id = ui.make_persistent_id("settings_table_border_seg");
                    group_changed |= row(
                        ui,
                        theme,
                        "表格框线",
                        "控制表格内部的分隔线：全部框线 = 行线 + 列线；仅横线 = 只留行分隔；仅外框 = 极简。",
                        focus,
                        |ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let options = [
                                        (TableBorderStyle::All, TableBorderStyle::All.name()),
                                        (
                                            TableBorderStyle::Horizontal,
                                            TableBorderStyle::Horizontal.name(),
                                        ),
                                        (
                                            TableBorderStyle::Minimal,
                                            TableBorderStyle::Minimal.name(),
                                        ),
                                    ];
                                    segmented_choice(
                                        ui,
                                        theme,
                                        border_id,
                                        &options,
                                        &mut picked_border,
                                    )
                                },
                            )
                            .inner
                        },
                    );
                    if picked_border != border_before {
                        cfg.table_border = picked_border;
                    }
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "智能列宽",
                        "按各列内容的实际长度分配宽度，而不是所有列平均分；关闭后回到等宽列。",
                        focus,
                        &mut cfg.table_smart_width,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "多列横向滚动",
                        "列数超过 5 列时显示横向滚动条，可左右拖动查看全部列。",
                        focus,
                        &mut cfg.table_hscroll_over_five,
                    );
                    group_changed
                });

                section(ui, theme, "长表格", "");
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "冻结表头",
                        "长表格向下滚动时，把表头固定在编辑区顶部，滚动到表格末尾前一直可见。",
                        focus,
                        &mut cfg.table_freeze_header,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "折叠时保留预览",
                        "表格点击右上角折叠后，只显示前面几行作为预览；关闭后折叠会收起全部数据行。",
                        focus,
                        &mut cfg.table_partial_display,
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "折叠时显示行数",
                        "折叠状态下保留的数据行数（不含表头），可设置 1–50 行。",
                        focus,
                        |ui| {
                            ui.add(
                                egui::DragValue::new(&mut cfg.table_partial_rows)
                                    .range(1..=50)
                                    .suffix(" 行"),
                            )
                            .changed()
                        },
                    );
                    group_changed
                });
            });
        changed
    }

    /// 常规页「默认打开应用」卡片：勾选 `.md` / `.markdown`，检查或设为系统默认。
    fn default_app_group(&mut self, ui: &mut egui::Ui, theme: &Theme, focus: Option<&str>) {
        let pal = settings_palette(theme);
        let md_before = self.assoc_md.unwrap_or(true);
        let markdown_before = self.assoc_markdown.unwrap_or(true);
        let mut new_md = md_before;
        let mut new_markdown = markdown_before;
        let report = self.assoc_report.clone();
        let mut check_clicked = false;
        let mut apply_clicked = false;

        let card = egui::Frame::new()
            .fill(setting_group_fill(&pal))
            .stroke(egui::Stroke::new(1.0, pal.line))
            .corner_radius(14)
            .inner_margin(egui::Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new("默认打开应用")
                        .size(15.0)
                        .strong()
                        .color(pal.ink),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("勾选本次要设置的格式；取消勾选不会撤销已有的系统默认设置。")
                        .size(12.0)
                        .color(pal.muted),
                );
                ui.add_space(10.0);
                let w = ui.available_width();
                let (line, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
                ui.painter().hline(
                    line.x_range(),
                    line.center().y,
                    egui::Stroke::new(1.0, pal.line),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    ui.label(RichText::new("Markdown").size(13.5).color(pal.ink));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        // right_to_left 会从右往左摆：先加 .markdown，再加 .md，
                        // 视觉顺序正好是 `.md  .markdown`。
                        assoc_checkbox(ui, theme, ".markdown", &mut new_markdown);
                        assoc_checkbox(ui, theme, ".md", &mut new_md);
                    });
                });
                ui.add_space(8.0);
                let (line, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
                ui.painter().hline(
                    line.x_range(),
                    line.center().y,
                    egui::Stroke::new(1.0, pal.line),
                );
                ui.add_space(10.0);

                if let Some(r) = &report {
                    let ok = r.all_markd() && r.error.is_none();
                    let color = if ok {
                        if pal.dark {
                            Color32::from_rgb(52, 211, 153)
                        } else {
                            Color32::from_rgb(16, 155, 113)
                        }
                    } else if pal.dark {
                        Color32::from_rgb(251, 191, 36)
                    } else {
                        Color32::from_rgb(180, 105, 10)
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("检查结果：{}", r.summary()))
                                .size(11.5)
                                .color(color),
                        )
                        .selectable(false)
                        .wrap_mode(egui::TextWrapMode::Wrap),
                    );
                    ui.add_space(8.0);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let count = file_assoc::selected_extensions(new_md, new_markdown).len();
                    let can_apply = count > 0;
                    let apply = egui::Button::new(
                        RichText::new(format!("设为默认（{count}）"))
                            .size(13.0)
                            .color(if can_apply { Color32::WHITE } else { pal.muted }),
                    )
                    .fill(if can_apply { pal.primary } else { pal.pill })
                    .stroke(egui::Stroke::new(
                        1.0,
                        if can_apply { pal.primary } else { pal.line },
                    ))
                    .corner_radius(9)
                    .min_size(egui::vec2(126.0, 34.0));
                    if ui.add_enabled(can_apply, apply).clicked() {
                        apply_clicked = true;
                    }
                    let check =
                        egui::Button::new(RichText::new("检查状态").size(13.0).color(pal.ink))
                            .fill(pal.card)
                            .stroke(egui::Stroke::new(1.0, pal.line))
                            .corner_radius(9)
                            .min_size(egui::vec2(88.0, 34.0));
                    if ui.add(check).clicked() {
                        check_clicked = true;
                    }
                });
            })
            .response;

        if focus == Some("默认打开应用") {
            card.scroll_to_me(Some(egui::Align::Center));
            ui.painter().rect_stroke(
                card.rect.expand(3.0),
                12.0,
                egui::Stroke::new(1.5, pal.primary),
                egui::StrokeKind::Outside,
            );
        }

        if new_md != md_before {
            self.assoc_md = Some(new_md);
        }
        if new_markdown != markdown_before {
            self.assoc_markdown = Some(new_markdown);
        }
        if check_clicked {
            self.assoc_report = Some(file_assoc::check(&file_assoc::MARKDOWN_EXTENSIONS));
        }
        if apply_clicked {
            let exts = file_assoc::selected_extensions(new_md, new_markdown);
            if !exts.is_empty() {
                self.assoc_report = Some(file_assoc::set_default(&exts));
            }
        }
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
        // 段落页对齐参考页 `paragraphPaneHTML`：页头（段落 + 副标题 + 恢复默认）
        // 与底部分隔线由页面自己画，不再套用通用的页名标题。
        if page == Page::Paragraph {
            return self.show_paragraph_page(ui, theme, cfg);
        }
        if page == Page::Quote {
            return self.show_quote_page(ui, theme, cfg);
        }
        if page == Page::List {
            return self.show_list_page(ui, theme, cfg);
        }
        if page == Page::Fonts {
            return self.show_fonts_page(ui, theme);
        }
        if page == Page::Profile {
            return self.show_profile_page(ui, theme);
        }
        if page == Page::Table {
            return self.show_table_page(ui, theme, cfg, focus);
        }
        if page == Page::Agents {
            return self.show_agents_page(ui, theme);
        }
        if page == Page::Completion {
            return self.show_completion_page(ui, theme);
        }
        if page == Page::Cloud {
            return self.show_cloud_page(ui, theme, cfg);
        }
        let mut changed = false;
        // 页名只在内容区顶部写一次，各页里不再重复。
        let pal = settings_palette(theme);
        let header_title = if page == Page::Heading {
            "标题样式"
        } else {
            page.title()
        };
        ui.label(
            RichText::new(header_title)
                .size(17.0)
                .strong()
                .color(pal.ink),
        );
        let compact_header = page == Page::Advanced;
        ui.add_space(if compact_header { 6.0 } else { 12.0 });
        let width = ui.available_width();
        let (line_rect, _) = ui.allocate_exact_size(egui::vec2(width, 2.0), egui::Sense::hover());
        ui.painter().hline(
            line_rect.x_range(),
            line_rect.center().y,
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(if compact_header { 4.0 } else { 8.0 });
        match page {
            // 个人资料页与字体库页已在上方提前返回。
            Page::Profile | Page::Fonts | Page::Agents | Page::Completion | Page::Cloud => {}
            Page::General => {
                let lang = cfg.language;
                let mut picked = lang;
                let select_id = ui.make_persistent_id("settings_language_select");
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= row(
                        ui,
                        theme,
                        "语言",
                        "界面语言。目前只导入配置文件，界面文字还没接多语言，切换后暂时不变。",
                        focus,
                        |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                language_select(
                                    ui,
                                    theme,
                                    select_id,
                                    &mut self.lang_open,
                                    &mut picked,
                                )
                            })
                            .inner
                        },
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "启动时恢复上次打开的文件",
                        "下次启动自动打开上次的文档。",
                        focus,
                        &mut cfg.restore_last_file,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "退出前确认",
                        "有未保存修改时，关窗前先问一句。",
                        focus,
                        &mut cfg.confirm_on_exit,
                    );
                    group_changed
                });
                if picked != lang {
                    cfg.language = picked;
                }
                ui.add_space(12.0);
                self.default_app_group(ui, theme, focus);

                // 网络协议：IPv4 / IPv6 双栈状态与自检（探测在后台线程，不阻塞界面）。
                ui.add_space(12.0);
                completion_section_title(ui, theme, "网络协议", "IPv4 / IPv6 双栈 · 支持 IPv6");
                self.poll_ipv6_probe(ui.ctx());
                if !cfg!(test)
                    && !self.ipv6_auto_checked
                    && self.ipv6_status.is_none()
                    && self.ipv6_probe_rx.is_none()
                {
                    self.start_ipv6_probe(cfg.ipv6_probe_endpoint.clone());
                }
                let ipv6_status = self.ipv6_status;
                let ipv6_pending = self.ipv6_probe_pending;
                let mut ipv6_retest = false;
                let mut ipv6_endpoint_changed = false;
                let ipv6_group_changed = setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= row(
                        ui,
                        theme,
                        "IPv6 网络支持",
                        "自动检测当前网络是否具备可用的 IPv6 连接；所有网络功能采用 IPv4 / IPv6 双栈，IPv6 不通时自动回退 IPv4。",
                        focus,
                        |ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if ui
                                        .add_enabled(
                                            !ipv6_pending,
                                            egui::Button::new(if ipv6_pending {
                                                "检测中…"
                                            } else {
                                                "检测 IPv6"
                                            }),
                                        )
                                        .clicked()
                                    {
                                        ipv6_retest = true;
                                    }
                                    let (text, color) = if ipv6_pending {
                                        ("检测中…".to_string(), pal.muted)
                                    } else if let Some(status) = ipv6_status {
                                        let color = if status.is_ready() {
                                            pal.primary
                                        } else {
                                            pal.muted
                                        };
                                        (status.label().to_string(), color)
                                    } else {
                                        ("尚未检测".to_string(), pal.muted)
                                    };
                                    ui.label(RichText::new(text).size(11.5).color(color));
                                },
                            );
                            false
                        },
                    );
                    let endpoint_changed = row(
                        ui,
                        theme,
                        "IPv6 检测地址",
                        "仅用于连通性自检；可填 [IPv6]:端口、裸 IPv6 地址或能解析出 AAAA 记录的主机名。留空或保持默认时使用内置备用节点，失败不影响主功能。",
                        focus,
                        |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut cfg.ipv6_probe_endpoint)
                                    .id(ui.make_persistent_id("settings_ipv6_probe_endpoint"))
                                    .desired_width(240.0)
                                    .hint_text(markd_core::net::DEFAULT_PROBE_ENDPOINT),
                            )
                            .changed()
                        },
                    );
                    if endpoint_changed {
                        ipv6_endpoint_changed = true;
                    }
                    group_changed | endpoint_changed
                });
                if ipv6_endpoint_changed {
                    self.ipv6_status = None;
                }
                if ipv6_retest {
                    self.start_ipv6_probe(cfg.ipv6_probe_endpoint.clone());
                }
                if let Some(status) = self.ipv6_status {
                    if !ipv6_endpoint_changed {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(status.detail())
                                .size(11.5)
                                .color(pal.muted),
                        );
                    }
                }
                changed |= ipv6_group_changed;

                // 参考页 `.ver{margin-top:16px;font-size:11.5px}`（与描述同档）。
                ui.add_space(16.0);
                ui.label(
                    RichText::new(format!(
                        "Markd {} · 支持 IPv6 · 纯 Rust + egui 实现的 Markdown 编辑器",
                        env!("CARGO_PKG_VERSION")
                    ))
                    .size(14.0)
                    .color(pal.muted),
                );
            }
            Page::Appearance => {
                let choice = theme_choice(cfg);
                let mut picked = choice;
                let theme_id = ui.make_persistent_id("settings_theme_seg");
                let outline_mode = cfg.outline_mode;
                let mut picked_outline = outline_mode;
                let outline_id = ui.make_persistent_id("settings_outline_mode_seg");
                let mut accent = cfg.color_overrides.get(ThemeColor::Accent);
                let accent_before = accent;
                let accent_id = ui.make_persistent_id("settings_accent_dots");
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= row(
                        ui,
                        theme,
                        "主题",
                        "界面明暗，可跟随系统外观。",
                        focus,
                        |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                theme_segmented(ui, theme, theme_id, &mut picked)
                            })
                            .inner
                        },
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "导航窗格",
                        "控制左侧文档大纲的显示状态；「打开」始终展开，「关闭」始终收起，「默认」按新建/拖入文件偏好决定并默认收起。",
                        focus,
                        |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                outline_mode_segmented(ui, theme, outline_id, &mut picked_outline)
                            })
                            .inner
                        },
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "强调色",
                        "用于选中态、开关与主要按钮。",
                        focus,
                        |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                accent_dots(ui, theme, accent_id, &mut accent)
                            })
                            .inner
                        },
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "紧凑工具栏",
                        "减小按钮间距，一屏显示更多工具。",
                        focus,
                        &mut cfg.compact_toolbar,
                    );
                    group_changed
                });
                if picked != choice {
                    match picked {
                        ThemeChoice::System => cfg.theme_follow_system = true,
                        ThemeChoice::Light => cfg.set_theme(ThemeKind::Light),
                        ThemeChoice::Dark => cfg.set_theme(ThemeKind::Dark),
                    }
                }
                if picked_outline != outline_mode {
                    cfg.outline_mode = picked_outline;
                }
                if accent != accent_before {
                    cfg.color_overrides.set(ThemeColor::Accent, accent);
                }
            }
            Page::Advanced => {
                changed |= self.show_advanced_page(ui, theme, cfg, focus);
            }
            Page::Heading => {
                changed |= self.show_heading_page(ui, theme, cfg);
            }
            Page::Paragraph => unreachable!("段落页在 show_content 开头已单独分发"),
            Page::Quote => unreachable!("引用页在 show_content 开头已单独分发"),
            Page::List => unreachable!("列表页在 show_content 开头已单独分发"),
            Page::Table => unreachable!("表格页在 show_content 开头已单独分发"),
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
                changed |= setting_group(ui, theme, |ui| {
                    let mut card_changed = false;
                    card_changed |= compact_stepper_row(
                        ui,
                        theme,
                        "界面缩放",
                        "整个界面的缩放倍数，包含这个窗口。",
                        focus,
                        &mut cfg.ui_scale,
                        0.8,
                        1.6,
                        0.05,
                        "倍",
                        2,
                        false,
                    );
                    card_changed |= compact_stepper_row(
                        ui,
                        theme,
                        "文件栏宽度",
                        "左侧文件树的宽度。",
                        focus,
                        &mut cfg.sidebar_width,
                        160.0,
                        520.0,
                        10.0,
                        "pt",
                        0,
                        false,
                    );
                    card_changed |= compact_stepper_row(
                        ui,
                        theme,
                        "大纲宽度",
                        "大纲栏单独一档，默认更宽，长标题不会被截断。",
                        focus,
                        &mut cfg.outline_width,
                        160.0,
                        520.0,
                        10.0,
                        "pt",
                        0,
                        true,
                    );
                    card_changed
                });
                section(ui, theme, "界面元素", "关掉后编辑区直接顶到窗口边缘。");
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "显示侧栏标签栏",
                        "侧栏顶部的「文件 / 大纲」切换条。",
                        focus,
                        &mut cfg.show_sidebar_header,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "显示工作区栏",
                        "窗口顶部显示工作区名与搜索入口。",
                        focus,
                        &mut cfg.show_workspace_bar,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "显示格式工具条",
                        "编辑区上方那排加粗 / 标题 / 列表按钮。",
                        focus,
                        &mut cfg.show_toolbar,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "显示右下角跳转按钮",
                        "鼠标移到编辑区右下角时出现的悬浮跳转按钮，按滚动位置自动在「前往结尾 / 回到开头」间切换；也可在按钮上右键隐藏。",
                        focus,
                        &mut cfg.show_jump_button,
                    );
                    group_changed
                });
            }
            Page::Editor => {
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= row(
                        ui,
                        theme,
                        "字体大小（正文）",
                        "编辑区正文字号；代码与公式按比例缩放。",
                        focus,
                        |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                settings_stepper(
                                    ui,
                                    theme,
                                    ui.make_persistent_id("settings_stepper_font_size"),
                                    &mut cfg.font_size,
                                    12.0,
                                    26.0,
                                    1.0,
                                    "pt",
                                    0,
                                )
                            })
                            .inner
                        },
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "块间距",
                        "回车新建段落或块与块之间的垂直距离（px）；标题、代码块等会按各自层级同步伸缩。",
                        focus,
                        |ui| {
                            let mut value = cfg.block_spacing;
                            let stepper_changed = ui
                                .with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        settings_stepper(
                                            ui,
                                            theme,
                                            ui.make_persistent_id("settings_stepper_block_spacing"),
                                            &mut value,
                                            0.0,
                                            48.0,
                                            1.0,
                                            "px",
                                            0,
                                        )
                                    },
                                )
                                .inner;
                            if stepper_changed {
                                let value = crate::workspace::clamp_block_spacing(value);
                                cfg.block_spacing = value;
                                // 同步段落样式，保证「段落」页与渲染层看到的是同一个值。
                                cfg.paragraph.spacing = value;
                            }
                            stepper_changed
                        },
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "块内行距",
                        "同一块内长文本换行后，上一行与下一行之间的距离（字号倍数，1.5 为默认）。",
                        focus,
                        |ui| {
                            let mut value = cfg.block_inner_spacing;
                            let stepper_changed = ui
                                .with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        settings_stepper(
                                            ui,
                                            theme,
                                            ui.make_persistent_id(
                                                "settings_stepper_block_inner_spacing",
                                            ),
                                            &mut value,
                                            1.0,
                                            3.0,
                                            0.05,
                                            "倍",
                                            2,
                                        )
                                    },
                                )
                                .inner;
                            if stepper_changed {
                                let value = crate::workspace::clamp_block_inner_spacing(value);
                                cfg.block_inner_spacing = value;
                                // 同步段落样式；编辑区渲染、活动块光标和布局都会实时跟随。
                                cfg.paragraph.lh = value;
                            }
                            stepper_changed
                        },
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "下划线颜色",
                        "设置下划线命令的默认颜色，工具栏 U 图标底线会同步预览。",
                        focus,
                        |ui| underline_color_control(ui, theme, &mut cfg.underline_color),
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "源码模式行距",
                        "源码模式每行高度 = 字号 × 这个倍数。",
                        focus,
                        |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                settings_stepper(
                                    ui,
                                    theme,
                                    ui.make_persistent_id("settings_stepper_line_height"),
                                    &mut cfg.line_height,
                                    1.0,
                                    2.4,
                                    0.1,
                                    "倍",
                                    2,
                                )
                            })
                            .inner
                        },
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "源码模式自动换行",
                        "开启后，源码模式中的长行会在编辑区内自动折行；关闭后长行保持单行，可横向滚动查看。",
                        focus,
                        &mut cfg.source_wrap,
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "Tab 宽度",
                        "一个 Tab 占的空格数。",
                        focus,
                        |ui| {
                            let mut tab = cfg.tab_size as f32;
                            let stepper_changed = ui
                                .with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        settings_stepper(
                                            ui,
                                            theme,
                                            ui.make_persistent_id("settings_stepper_tab_size"),
                                            &mut tab,
                                            1.0,
                                            8.0,
                                            1.0,
                                            "",
                                            0,
                                        )
                                    },
                                )
                                .inner;
                            if stepper_changed {
                                cfg.tab_size = tab.round().clamp(1.0, 8.0) as usize;
                            }
                            stepper_changed
                        },
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "输入括号/引号时自动补全",
                        "打「(」自动补上「)」。",
                        focus,
                        &mut cfg.auto_pair,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "显示行号栏",
                        "控制行号数字：源码 / 即时渲染 / 专注 / 打字机。源码模式的行号栏底色始终保留，只隐藏数字；其余模式关闭后正文占满编辑区。",
                        focus,
                        &mut cfg.show_line_numbers,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "显示空行标记点",
                        "在最新空行的左侧显示紫色小圆点，方便看清当前正在编辑哪一行。",
                        focus,
                        &mut cfg.show_blank_line_marker,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "代码自动换行",
                        "开启后，代码块与代码组里的长行在容器内折行；关闭时长行保持单行并横向滚动。",
                        focus,
                        &mut cfg.code_wrap,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "显示代码块功能栏",
                        "在代码块顶部显示语言选择、行数信息与快捷操作；关闭后仍保留右上角的折叠和设置按钮，可在代码块设置里重新打开。",
                        focus,
                        &mut cfg.code_show_toolbar,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "显示代码块行号",
                        "在代码块左侧显示行号，并预留断点 / 书签的小边距（圆点可点击标记）。",
                        focus,
                        &mut cfg.code_show_line_numbers,
                    );
                    let mask_changed = bool_row(
                        ui,
                        theme,
                        "敏感信息遮蔽",
                        "代码块与代码组的密钥、Token 显示为圆点，悬停或点击临时展开；复制仍为原文。",
                        focus,
                        &mut cfg.code_mask_enabled,
                    );
                    group_changed |= mask_changed;
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "自动识别密钥与 Token",
                        "按常见格式（sk-、AKIA、ghp_、Bearer、api_key = …）自动遮蔽；关闭后仅遮蔽行尾带 // markd:mask 的行。",
                        focus,
                        &mut cfg.code_mask_auto,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "粘贴代码时识别语言",
                        "粘贴一段代码到代码块后，根据关键词特征猜测语言并弹出确认卡，确认后自动切换围栏语言。",
                        focus,
                        &mut cfg.code_guess_enabled,
                    );

                    group_changed
                });
                section(ui, theme, "保存", "");
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "自动保存",
                        "边打字边写盘，不用按保存。",
                        focus,
                        &mut cfg.auto_save,
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "自动保存间隔",
                        "两次自动写盘之间的最短间隔，5–600 秒。",
                        focus,
                        |ui| {
                            let mut interval = cfg.auto_save_interval as f32;
                            let stepper_changed = ui
                                .with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        settings_stepper(
                                            ui,
                                            theme,
                                            ui.make_persistent_id(
                                                "settings_stepper_auto_save_interval",
                                            ),
                                            &mut interval,
                                            5.0,
                                            600.0,
                                            5.0,
                                            "秒",
                                            0,
                                        )
                                    },
                                )
                                .inner;
                            if stepper_changed {
                                cfg.auto_save_interval = interval.round().clamp(5.0, 600.0) as u64;
                            }
                            stepper_changed
                        },
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "自动备份间隔",
                        "定时把文档当前内容记入本地版本库的间隔，0–120 分钟；0 表示关闭定时备份。手动保存仍会立即生成版本。",
                        focus,
                        |ui| {
                            let mut interval = cfg.backup_interval_mins.min(120) as f32;
                            let stepper_changed = ui
                                .with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        settings_stepper(
                                            ui,
                                            theme,
                                            ui.make_persistent_id(
                                                "settings_stepper_backup_interval_mins",
                                            ),
                                            &mut interval,
                                            0.0,
                                            120.0,
                                            5.0,
                                            "分钟",
                                            0,
                                        )
                                    },
                                )
                                .inner;
                            if stepper_changed {
                                cfg.backup_interval_mins =
                                    interval.round().clamp(0.0, 120.0) as u64;
                            }
                            stepper_changed
                        },
                    );

                    group_changed
                });
                section(ui, theme, "写作模式（互斥）", "");
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "源码模式",
                        "整篇按 Markdown 源码显示。",
                        focus,
                        &mut cfg.source_mode,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "专注模式",
                        "只点亮当前段落，其余压暗。",
                        focus,
                        &mut cfg.focus_mode,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "打字机模式",
                        "当前行保持在视口中间。",
                        focus,
                        &mut cfg.typewriter,
                    );

                    group_changed
                });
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
                    "压缩与优化",
                    "所有压缩都在后台线程执行，不阻塞编辑；只有结果确实更小才替换，解不开的图和 SVG / 动图会原样保留。",
                );
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "插入图片时后台压缩",
                        "复制到资源目录后，后台无损重压 PNG、剥离 JPEG 的 EXIF 等元数据（只动副本，不改原图）。",
                        focus,
                        &mut cfg.image_compress_on_insert,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "上传图床前自动优化",
                        "上传前在后台压缩并清理元数据，遇到 429 限流或网络波动会自动退避重试。",
                        focus,
                        &mut cfg.image_upload_optimize,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "后台检测外链失效",
                        "定期检查文档里的 http(s) 图片链接（404 等失效链接会在预览里标红）；也可在工具条点「链接检查」手动扫描。",
                        focus,
                        &mut cfg.image_link_check,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "上传前转 WebP",
                        "在「上传前自动优化」开启时生效：优先转成有损 WebP，只有比原格式更小时才采用并自动改远端扩展名。",
                        focus,
                        &mut cfg.image_upload_webp,
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "WebP 质量",
                        "上传转 WebP 与一键「图片瘦身」共用。80–85 肉眼几乎无损；越高越清晰、体积越大。",
                        focus,
                        |ui| {
                            ui.add(
                                egui::DragValue::new(&mut cfg.image_webp_quality)
                                    .range(40..=95)
                                    .suffix(" %"),
                            )
                            .changed()
                        },
                    );
                    group_changed
                });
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
                    if cfg.image_host == crate::image_host::ImageHostKind::Github {
                        changed |= bool_row(
                            ui,
                            theme,
                            "jsDelivr 加速访问",
                            "开启后写进文档的是 cdn.jsdelivr.net 的 GitHub 镜像链接，国内访问通常比 raw.githubusercontent.com 快；\
                             仅公开仓库可用，新提交的图片首次访问可能要等几秒到几分钟（CDN 回源与缓存）。",
                            focus,
                            &mut cfg.image_host_github_jsdelivr,
                        );
                    }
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
                             要 Read and write；每张图都是一次仓库提交。\
                             打开上方的「jsDelivr 加速访问」后，写进文档的链接会改成 \
                             cdn.jsdelivr.net 镜像域名（公开仓库可用）。"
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
                                self.host_test_status =
                                    if crate::image_host::is_offline_upload_error(&e) {
                                        e
                                    } else {
                                        format!("上传失败：{e}")
                                    };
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
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "数学公式 $…$ / $$…$$",
                        "行内与独立 LaTeX公式块。",
                        focus,
                        &mut cfg.math_enabled,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "Mermaid / 流程图",
                        "```mermaid 围栏画图。",
                        focus,
                        &mut cfg.mermaid_enabled,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "目录 [TOC]",
                        "自动生成文章目录。",
                        focus,
                        &mut cfg.toc_enabled,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "脚注",
                        "行尾 [^1] 加文末定义。",
                        focus,
                        &mut cfg.footnote_enabled,
                    );
                    group_changed
                });
                section(ui, theme, "代码与标题", "");
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "代码块语法高亮",
                        "按语言着色。",
                        focus,
                        &mut cfg.highlight_code,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "标题自动编号（预览）",
                        "预览里给标题补 1. / 1.1 这样的序号。",
                        focus,
                        &mut cfg.auto_number_heading,
                    );
                    group_changed
                });
            }
            Page::Export => {
                section(ui, theme, "导出选项", "导出 HTML 与导出结束后的通用行为。");
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "导出 HTML 时内嵌图片",
                        "图片转 base64 塞进 HTML，单文件可发人；关掉则保持链接引用本地文件。",
                        focus,
                        &mut cfg.export_embed_images,
                    );
                    group_changed |= bool_row(
                        ui,
                        theme,
                        "导出完成后打开文件",
                        "导完直接用系统默认程序打开。",
                        focus,
                        &mut cfg.export_open_after,
                    );
                    group_changed
                });
                section(
                    ui,
                    theme,
                    "Pandoc 导出",
                    "使用 Pandoc 转换文档；默认输出 PDF，可在下方更换格式。",
                );
                changed |= setting_group(ui, theme, |ui| {
                    let mut group_changed = false;
                    group_changed |= row(
                        ui,
                        theme,
                        "Pandoc 输出格式",
                        "导出弹窗里的默认格式；每次导出仍可单独更换，不写回这里。",
                        focus,
                        |ui| {
                            let current = crate::pandoc::format_by_id(&cfg.pandoc_format)
                                .copied()
                                .unwrap_or_else(|| *crate::pandoc::format_by_id("pdf").unwrap());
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
                                            ui.label(
                                                RichText::new(f.group.label()).small().strong(),
                                            );
                                            last_group = Some(f.group);
                                        }
                                        if ui
                                            .selectable_label(f.id == current.id, f.label)
                                            .clicked()
                                        {
                                            cfg.pandoc_format = f.id.to_string();
                                            picked = true;
                                        }
                                    }
                                });
                            picked
                        },
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "Pandoc 可执行文件路径",
                        "留空时自动检测系统 PATH 与常见安装位置；未安装时可从 Pandoc 官网下载安装。",
                        focus,
                        |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut cfg.pandoc_path)
                                    .desired_width(230.0)
                                    .hint_text("留空：自动检测已安装的 Pandoc"),
                            )
                            .changed()
                        },
                    );
                    group_changed |= row(
                        ui,
                        theme,
                        "Pandoc 额外参数",
                        "追加到 Pandoc 命令行，例如 --number-sections。",
                        focus,
                        |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut cfg.pandoc_extra_args)
                                    .desired_width(230.0)
                                    .hint_text("如 --number-sections"),
                            )
                            .changed()
                        },
                    );
                    group_changed
                });
            }
        }
        changed
    }
}

/// 表格设置页顶部的实时预览卡片：示例表格按当前 `Config` 的样式逐帧重画。
/// 视觉与主编辑区一致（表头底色、斑马纹、框线风格、列宽策略、折叠行数），
/// 非视觉项的开关状态以底部小胶囊列出。
fn table_preview_card(ui: &mut egui::Ui, theme: &Theme, cfg: &Config) {
    let pal = settings_palette(theme);
    let full_w = ui.available_width();
    let inner_w = (full_w - 28.0).max(120.0);
    egui::Frame::new()
        .fill(setting_group_fill(&pal))
        .stroke(egui::Stroke::new(1.0, pal.line))
        .corner_radius(14)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            let stage_w = (inner_w * 0.56).clamp(190.0, 360.0).min(inner_w);
            let info_w = (inner_w - stage_w - 14.0).max(80.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.allocate_ui_with_layout(
                    egui::vec2(stage_w, PREVIEW_STAGE_H),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(stage_w);
                        ui.set_max_width(stage_w);
                        paint_table_preview_stage(ui, theme, cfg);
                    },
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(info_w, PREVIEW_STAGE_H),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(info_w);
                        ui.set_max_width(info_w);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(RichText::new("实时预览").size(12.5).strong().color(pal.ink));
                            let (dot, _) =
                                ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                            ui.painter().circle_filled(
                                dot.center(),
                                3.0,
                                Color32::from_rgb(46, 184, 114),
                            );
                        });
                        ui.label(
                            RichText::new("修改即时同步主编辑区")
                                .size(10.5)
                                .color(pal.muted),
                        );
                        ui.add_space(2.0);
                        let status_ink = pal.ink_soft;
                        ui.label(
                            RichText::new(format!(
                                "工具条：{}  ·  Tab：{}",
                                on_off(cfg.table_quick_bar),
                                on_off(cfg.table_tab_nav)
                            ))
                            .size(10.5)
                            .color(status_ink),
                        );
                        ui.label(
                            RichText::new(format!(
                                "斑马纹：{}  ·  框线：{}",
                                on_off(cfg.table_zebra),
                                cfg.table_border.name()
                            ))
                            .size(10.5)
                            .color(status_ink),
                        );
                        ui.label(
                            RichText::new(format!(
                                "列宽：{}  ·  表头：{}",
                                if cfg.table_smart_width {
                                    "智能"
                                } else {
                                    "等宽"
                                },
                                if cfg.table_freeze_header {
                                    "冻结"
                                } else {
                                    "普通"
                                }
                            ))
                            .size(10.5)
                            .color(status_ink),
                        );
                        ui.label(
                            RichText::new(if cfg.table_partial_display {
                                format!("折叠：前 {} 行", cfg.table_partial_rows.max(1))
                            } else {
                                "折叠：关".to_string()
                            })
                            .size(10.5)
                            .color(status_ink),
                        );
                    },
                );
            });
        });
}

/// 预览占位高度：示例表格（表头 19 + 4 行 × 17 + 折叠摘要）刚好放下。
const PREVIEW_STAGE_H: f32 = 132.0;

fn on_off(v: bool) -> &'static str {
    if v { "开" } else { "关" }
}

fn paint_table_preview_stage(ui: &mut egui::Ui, theme: &Theme, cfg: &Config) {
    let pal = settings_palette(theme);
    let w = ui.available_width();
    let (stage, _) = ui.allocate_exact_size(egui::vec2(w, PREVIEW_STAGE_H), egui::Sense::hover());
    let p = ui.painter().with_clip_rect(stage);
    let stage_fill = if pal.dark {
        rgba(0, 0, 0, 52)
    } else {
        Color32::from_rgb(235, 238, 248)
    };
    p.rect_filled(stage, 10.0, stage_fill);
    p.rect_stroke(
        stage,
        10.0,
        egui::Stroke::new(1.0, pal.line),
        egui::StrokeKind::Inside,
    );

    let x0 = stage.left() + 14.0;
    let x1 = stage.right() - 14.0;
    let table_w = (x1 - x0).max(40.0);
    let y = stage.top() + 8.0;

    let head = ["阶段", "负责", "状态"];
    let data = [
        ["需求梳理", "产品", "已完成"],
        ["界面设计", "设计", "进行中"],
        ["核心开发", "研发", "进行中"],
        ["测试上线", "测试", "待开始"],
    ];
    let total_data = data.len();
    let visible = if cfg.table_partial_display {
        cfg.table_partial_rows.max(1).min(total_data)
    } else {
        total_data
    };
    let folded = visible < total_data;
    let header_h = 19.0_f32;
    let row_h = 17.0_f32;
    let footer_h = if folded { 15.0 } else { 0.0 };
    let table_h = header_h + visible as f32 * row_h + footer_h;
    let table = egui::Rect::from_min_size(egui::pos2(x0, y), egui::vec2(table_w, table_h));

    let paper = if pal.dark {
        Color32::from_rgb(28, 35, 60)
    } else {
        Color32::WHITE
    };
    let header_fill = mix_color(paper, pal.primary, if pal.dark { 0.14 } else { 0.08 });
    let zebra_fill = mix_color(paper, pal.primary, if pal.dark { 0.045 } else { 0.03 });
    let line = if pal.dark {
        rgba(255, 255, 255, 22)
    } else {
        rgba(20, 30, 60, 18)
    };
    let strong = if pal.dark {
        rgba(255, 255, 255, 46)
    } else {
        rgba(20, 30, 60, 44)
    };
    let grid_h = header_h + visible as f32 * row_h;

    p.rect_filled(table, 9.0, paper);
    let head_rect = egui::Rect::from_min_size(table.min, egui::vec2(table.width(), header_h));
    p.rect_filled(
        head_rect,
        egui::CornerRadius {
            nw: 9,
            ne: 9,
            sw: 0,
            se: 0,
        },
        header_fill,
    );

    let weights: [f32; 3] = if cfg.table_smart_width {
        [0.24, 0.42, 0.34]
    } else {
        [1.0 / 3.0; 3]
    };
    let weight_sum: f32 = weights.iter().sum();
    let col_w: Vec<f32> = weights
        .iter()
        .map(|wt| table.width() * wt / weight_sum)
        .collect();
    let head_ink = mix_color(pal.ink, pal.primary, 0.16);
    let head_font = egui::FontId::new(10.0, egui::FontFamily::Name("markd-bold".into()));
    let body_font = egui::FontId::proportional(9.8);
    let cell_pad = if table_w < 240.0 { 5.0 } else { 8.0 };

    // 表头
    let mut cx = table.left();
    for (ci, cell) in head.iter().enumerate() {
        p.text(
            egui::pos2(cx + cell_pad, table.top() + header_h * 0.5),
            egui::Align2::LEFT_CENTER,
            *cell,
            head_font.clone(),
            head_ink,
        );
        cx += col_w[ci];
    }

    // 数据行（斑马纹只铺在第 2、4… 条数据行）
    for i in 0..visible {
        let ry = table.top() + header_h + i as f32 * row_h;
        if cfg.table_zebra && i % 2 == 1 {
            let row_rect = egui::Rect::from_min_size(
                egui::pos2(table.left(), ry),
                egui::vec2(table.width(), row_h),
            );
            p.rect_filled(row_rect, 0.0, zebra_fill);
        }
        let mut cx = table.left();
        for (ci, cell) in data[i].iter().enumerate() {
            p.text(
                egui::pos2(cx + cell_pad, ry + row_h * 0.5),
                egui::Align2::LEFT_CENTER,
                *cell,
                body_font.clone(),
                pal.ink_soft,
            );
            cx += col_w[ci];
        }
    }

    // 折叠提示（行数达不到示例数据总行数时出现）
    if folded {
        let fy = table.top() + header_h + visible as f32 * row_h;
        let footer = egui::Rect::from_min_size(
            egui::pos2(table.left(), fy),
            egui::vec2(table.width(), footer_h),
        );
        p.rect_filled(footer, 0.0, mix_color(paper, pal.pill, 0.7));
        p.text(
            egui::pos2(table.center().x, fy + footer_h * 0.5),
            egui::Align2::CENTER_CENTER,
            format!("仅显示前 {visible} 行 · 展开全部"),
            egui::FontId::proportional(9.0),
            pal.muted,
        );
    }

    // 框线：与主编辑区一致，外框始终在；内部线看「表格框线」。
    if cfg.table_border != TableBorderStyle::Minimal {
        p.line_segment(
            [
                egui::pos2(table.left(), table.top() + header_h),
                egui::pos2(table.right(), table.top() + header_h),
            ],
            egui::Stroke::new(1.0, strong),
        );
        for i in 1..visible {
            let ly = table.top() + header_h + i as f32 * row_h;
            p.line_segment(
                [egui::pos2(table.left(), ly), egui::pos2(table.right(), ly)],
                egui::Stroke::new(1.0, line),
            );
        }
        if folded {
            let ly = table.top() + header_h + visible as f32 * row_h;
            p.line_segment(
                [egui::pos2(table.left(), ly), egui::pos2(table.right(), ly)],
                egui::Stroke::new(1.0, line),
            );
        }
    }
    if cfg.table_border == TableBorderStyle::All {
        let mut vx = table.left();
        for w in col_w.iter().take(2) {
            vx += *w;
            p.line_segment(
                [
                    egui::pos2(vx, table.top()),
                    egui::pos2(vx, table.top() + grid_h),
                ],
                egui::Stroke::new(1.0, line),
            );
        }
    }
    p.rect_stroke(
        table,
        9.0,
        egui::Stroke::new(1.0, strong),
        egui::StrokeKind::Inside,
    );
}

/// 扫描 PATH 上已安装的官方注册表智能体，自动加入 ACP 配置（缺的才补）。
fn sync_detected_registry_agents(config: &mut AcpConfig) -> bool {
    config.merge_detected_registry_agents()
}

fn command_on_path(command: &str) -> bool {
    markd_acp::registry::command_on_path(command)
}

/// 某个已配置智能体的启动命令当前是否被本机检测到（在 PATH 上）。
fn acp_agent_detected(
    agent: &markd_acp::AgentConfig,
    detected: &std::collections::BTreeMap<String, bool>,
) -> bool {
    detected.get(&agent.command).copied().unwrap_or(false)
}

/// 「已安装」列表是否展示该智能体：官方注册表里的智能体一旦本机检测不到（被卸载）
/// 就移出「已安装」，改由「可安装」列表引导重装；自定义智能体命令暂不可用时仍保留，
/// 方便用户把路径改回正确的值。
fn acp_installed_visible(
    agent: &markd_acp::AgentConfig,
    detected: &std::collections::BTreeMap<String, bool>,
    registry: &[RegistryAgent],
) -> bool {
    acp_agent_detected(agent, detected) || !registry.iter().any(|reg| reg.matches_config(agent))
}

/// 「可安装」列表：官方注册表条目里还没有「已配置且本机检测到」对应项的部分。
/// 已卸载但配置里仍留着旧条目的智能体会重新出现在这里。
fn acp_installable_agents(
    config: &AcpConfig,
    detected: &std::collections::BTreeMap<String, bool>,
) -> Vec<RegistryAgent> {
    markd_acp::registry::installable_registry_agents()
        .into_iter()
        .filter(|reg| {
            !config
                .agents
                .iter()
                .any(|a| reg.matches_config(a) && acp_agent_detected(a, detected))
        })
        .collect()
}

fn detect_acp_commands(
    agents: &[markd_acp::AgentConfig],
) -> std::collections::BTreeMap<String, bool> {
    let mut out = std::collections::BTreeMap::new();
    for agent in agents {
        out.entry(agent.command.clone())
            .or_insert_with(|| command_on_path(&agent.command));
    }
    out
}

/// 取（或首次栅格化）官方智能体彩色图标纹理。
///
/// 素材在编译期已写入各品牌原生配色（多色渐变/品牌色），与主题无关，
/// 不再用 `currentColor` 跟随文字色渲染。纹理按图标 id 缓存。
fn acp_icon_texture(
    ctx: &egui::Context,
    cache: &mut std::collections::HashMap<String, egui::TextureHandle>,
    key: &str,
    svg: Option<&[u8]>,
) -> Option<egui::TextureHandle> {
    if let Some(handle) = cache.get(key) {
        return Some(handle.clone());
    }
    let image = markd_ui_icons::icons::rasterize_svg_bytes(svg?, 128)?;
    let handle = ctx.load_texture(
        format!("acp-icon:{key}"),
        image,
        egui::TextureOptions::LINEAR,
    );
    cache.insert(key.to_string(), handle.clone());
    Some(handle)
}

fn paint_agent_badge(
    ui: &egui::Ui,
    _pal: &SettingsPalette,
    rect: egui::Rect,
    name: &str,
    _index: usize,
    icon: Option<&egui::TextureHandle>,
) {
    // 官方图标按 SVG 原生 currentColor 显示：不画自造彩色底块，直接使用已按主题前景色
    // 栅格化好的纹理。只有没有内置图标的未知条目才回退到首字母徽标。
    if let Some(texture) = icon {
        let icon_rect = rect.shrink(3.0);
        ui.painter().image(
            texture.id(),
            icon_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }
    let colors = [
        Color32::from_rgb(99, 102, 241),
        Color32::from_rgb(20, 184, 166),
        Color32::from_rgb(245, 158, 11),
    ];
    let hash = name.bytes().fold(0usize, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(b as usize)
    });
    let fill = colors[hash % colors.len()];
    ui.painter().rect_filled(rect, 8.0, fill);
    let initial = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "A".to_string());
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        egui::FontId::new(13.0, egui::FontFamily::Name("markd-bold".into())),
        Color32::WHITE,
    );
}

/// 已安装智能体行：徽标 + 名称/命令 + 启用开关 + 展开箭头；展开后可设置该智能体权限。
fn acp_agent_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    agent: &mut markd_acp::AgentConfig,
    detected: bool,
    index: usize,
    expanded: &mut Option<String>,
    icons: &mut std::collections::HashMap<String, egui::TextureHandle>,
) -> bool {
    let pal = settings_palette(theme);
    let full_w = ui.available_width();
    let agent_id = agent.id.clone();
    let mut changed = false;
    let mut toggle_expand = false;
    let icon = acp_icon_texture(
        ui.ctx(),
        icons,
        &format!("cfg:{}", agent.id),
        markd_acp::registry::icon_svg_for_agent(agent),
    );
    ui.add_space(8.0);
    let resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (badge_rect, _) =
                ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
            paint_agent_badge(ui, &pal, badge_rect, &agent.name, index, icon.as_ref());
            ui.add_space(10.0);
            let left_w = (ui.available_width() - 140.0).max(120.0);
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.spacing_mut().item_spacing.y = 1.5;
                ui.label(
                    RichText::new(&agent.name)
                        .size(12.5)
                        .strong()
                        .color(pal.ink),
                );
                let cmd = if agent.args.is_empty() {
                    agent.command.clone()
                } else {
                    format!("{} {}", agent.command, agent.args.join(" "))
                };
                ui.label(RichText::new(cmd).size(10.5).color(pal.muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let is_open = expanded.as_deref() == Some(agent_id.as_str());
                let arrow = egui::Button::new(
                    RichText::new(if is_open { "⌄" } else { "›" })
                        .size(15.0)
                        .color(pal.muted),
                )
                .frame(false);
                if ui.add(arrow).clicked() {
                    toggle_expand = true;
                }
                ui.add_space(4.0);
                let switch_id = ui.make_persistent_id(("settings_acp_agent_toggle", &agent_id));
                let mut enabled = agent.enabled;
                if toggle_switch(ui, theme, switch_id, &mut enabled) {
                    agent.enabled = enabled;
                    changed = true;
                }
                ui.add_space(8.0);
                if !detected {
                    ui.label(RichText::new("未检测到").size(10.0).color(pal.muted));
                }
            });
        })
        .response;
    if toggle_expand {
        if expanded.as_deref() == Some(agent_id.as_str()) {
            *expanded = None;
        } else {
            *expanded = Some(agent_id.clone());
        }
    }
    let is_open = expanded.as_deref() == Some(agent_id.as_str());
    if is_open {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.add_space(40.0);
            ui.label(RichText::new("权限").size(11.5).color(pal.ink_soft));
            ui.add_space(8.0);
            let current = agent.permission_mode;
            let mut picked = false;
            let selected_text = current.map(|m| m.label()).unwrap_or("跟随全局");
            egui::ComboBox::from_id_salt(("settings_acp_agent_perm", &agent_id))
                .selected_text(selected_text)
                .width(170.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(current.is_none(), "跟随全局").clicked() {
                        agent.permission_mode = None;
                        picked = true;
                    }
                    for mode in [
                        PermissionMode::Ask,
                        PermissionMode::AutoApprove,
                        PermissionMode::FullAccess,
                    ] {
                        if ui
                            .selectable_label(current == Some(mode), mode.label())
                            .clicked()
                        {
                            agent.permission_mode = Some(mode);
                            picked = true;
                        }
                    }
                });
            if picked {
                changed = true;
            }
        });
        ui.add_space(4.0);
    }
    let line_y = resp.rect.bottom() + 8.0;
    let cur = ui.cursor().top();
    if line_y > cur {
        ui.add_space(line_y - cur);
    }
    setting_row_line(
        ui,
        resp.rect.left(),
        resp.rect.left() + full_w,
        line_y,
        egui::Stroke::new(1.0, pal.line),
    );
    changed
}

/// 可安装条目行：名称/说明 + 分发方式标签 + 箭头；点击展开安装/运行引导。
fn acp_registry_row(
    ui: &mut egui::Ui,
    theme: &Theme,
    agent: &RegistryAgent,
    index: usize,
    expanded: &mut Option<String>,
    notice: &mut Option<String>,
    npx_available: bool,
    uvx_available: bool,
    icons: &mut std::collections::HashMap<String, egui::TextureHandle>,
) {
    let pal = settings_palette(theme);
    let full_w = ui.available_width();
    let key = format!("reg:{}", agent.id);
    let is_open = expanded.as_deref() == Some(key.as_str());
    let icon = acp_icon_texture(
        ui.ctx(),
        icons,
        &format!("reg:{}", agent.id),
        markd_acp::registry::icon_svg(&agent.id),
    );
    ui.add_space(8.0);
    let resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (badge_rect, _) =
                ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
            paint_agent_badge(ui, &pal, badge_rect, &agent.name, index, icon.as_ref());
            ui.add_space(10.0);
            let left_w = (ui.available_width() - 150.0).max(120.0);
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.spacing_mut().item_spacing.y = 1.5;
                ui.label(
                    RichText::new(&agent.name)
                        .size(12.5)
                        .strong()
                        .color(pal.ink_soft),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(&agent.description)
                            .size(10.5)
                            .color(pal.muted),
                    )
                    .truncate(),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(if is_open { "⌄" } else { "›" })
                        .size(15.0)
                        .color(pal.muted),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(agent.kind.label())
                        .size(10.0)
                        .color(pal.primary),
                );
            });
        })
        .response
        .interact(egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        if is_open {
            *expanded = None;
        } else {
            *expanded = Some(key);
        }
    }
    if is_open {
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(pal.pill)
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width((full_w - 20.0).max(120.0));
                ui.label(
                    RichText::new(&agent.description)
                        .size(11.0)
                        .color(pal.muted),
                );
                ui.add_space(4.0);
                let is_binary = agent.kind == markd_acp::registry::RegistryInstallKind::Binary;
                let hint = if is_binary {
                    "官方下载地址（下载后解压并把可执行文件放到 PATH）："
                } else if agent.kind == markd_acp::registry::RegistryInstallKind::Npx {
                    "安装 / 运行命令（需要 Node.js 与 npx）："
                } else {
                    "安装 / 运行命令（需要 Python 与 uv）："
                };
                ui.label(RichText::new(hint).size(11.0).color(pal.muted));
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&agent.install_hint)
                                .size(11.0)
                                .monospace()
                                .color(pal.ink_soft),
                        )
                        .wrap(),
                    );
                    let copy_label = if is_binary {
                        "复制链接"
                    } else {
                        "复制命令"
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(copy_label).size(10.5).color(pal.primary),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        ui.ctx().copy_text(agent.install_hint.clone());
                        *notice = Some(format!(
                            "已复制「{}」{}",
                            agent.name,
                            if is_binary {
                                "下载链接"
                            } else {
                                "安装命令"
                            }
                        ));
                    }
                });
                if let Some(url) = &agent.install_url {
                    if url != &agent.install_hint && !url.is_empty() {
                        ui.label(
                            RichText::new(format!("官网 / 仓库：{url}"))
                                .size(10.5)
                                .color(pal.muted),
                        );
                    }
                }
                if agent.kind == markd_acp::registry::RegistryInstallKind::Npx && !npx_available {
                    ui.label(
                        RichText::new("当前未检测到 npx，请先安装 Node.js。")
                            .size(10.5)
                            .color(pal.primary),
                    );
                }
                if agent.kind == markd_acp::registry::RegistryInstallKind::Uvx && !uvx_available {
                    ui.label(
                        RichText::new("当前未检测到 uvx，请先安装 uv。")
                            .size(10.5)
                            .color(pal.primary),
                    );
                }
                ui.add_space(2.0);
                ui.label(
                    RichText::new("安装完成后点击「已安装」右侧的刷新，会自动检测并加入可用列表。")
                        .size(10.5)
                        .color(pal.muted),
                );
            });
    }
    let line_y = (ui.cursor().top()).max(resp.rect.bottom() + 8.0);
    let cur = ui.cursor().top();
    if line_y > cur {
        ui.add_space(line_y - cur);
    }
    setting_row_line(
        ui,
        resp.rect.left(),
        resp.rect.left() + full_w,
        line_y,
        egui::Stroke::new(1.0, pal.line),
    );
}

#[cfg(test)]
mod tests;
