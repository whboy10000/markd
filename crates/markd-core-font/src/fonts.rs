//! Author: aurelianus <aurelianus@126.com>

//! 字体加载：
//! - 正文：阿里巴巴普惠体 3.0 → 苹方 → 思源黑体 → 微软雅黑 → 系统中文字体；
//! - 代码（代码块 / 代码组 / 行内代码）：JetBrains Mono（英文/拉丁）→
//!   普惠体 3.0（中文）→ Fira Code → Consolas → Menlo → 等宽兜底。
//!
//! 查找顺序：`~/.markd/fonts/` → 用户字体目录 → 系统字体目录；
//! 没在系统里安装的字体也可以把 ttf/otf 丢进 `~/.markd/fonts/` 生效。
//!
//! **安装包里不含任何字体文件**：普惠体、JetBrains Mono 与字体库里的开源字体
//! 全部由 [`crate::font_download`] 按需下载到 `~/.markd/fonts/`，校验通过后
//! 重新调用 [`install`] 扫进来——[`definitions`] 每次都重新扫盘，不缓存文件清单。
//! JetBrains Mono 缺失时代码字体链回退到 Fira Code / Consolas / Menlo。

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// 供「代码转图片」栅格化时加载的代码字体：JetBrains Mono Regular + Bold。
///
/// 从本地缓存目录读取（按需下载的产物），没装就返回空——调用方退回系统字体，
/// 导出 PNG 里的代码会用系统等宽体，观感与编辑区略有差异但不会失败。
pub fn code_font_bytes() -> Vec<Vec<u8>> {
    let dir = crate::font_download::cache_dir();
    // JetBrains Mono 的 Regular + Bold 都要（语法高亮关键字用 Bold），
    // 再补上其余等宽候选，供「代码转图片」按所选字体栅格化。
    let mut names: Vec<&'static str> = crate::font_download::JETBRAINS_MONO
        .iter()
        .map(|f| f.file_name)
        .collect();
    for f in CODE_FONTS {
        if let Some(n) = f.file_name
            && !names.contains(&n)
        {
            names.push(n);
        }
    }
    names
        .into_iter()
        .filter_map(|n| std::fs::read(dir.join(n)).ok())
        .collect()
}

/// 代码字体候选（设置 → 高级 → 行内代码 / 代码块 / 代码组 的下拉项）。
///
/// 只列等宽字体：代码场景用非等宽字体会让缩进与对齐失效。
/// `id` 是写进 `Config` 的稳定值，改名要同步 `markd-core-media` 的 `DEFAULT_CODE_FONT`。
pub struct CodeFont {
    pub id: &'static str,
    pub label: &'static str,
    /// 系统字体文件名关键字（归一化后包含即命中）。
    pub keys: &'static [&'static str],
    /// 按需下载到 `~/.markd/fonts/` 的精确文件名；优先于 `keys`。
    pub file_name: Option<&'static str>,
}

pub const CODE_FONTS: &[CodeFont] = &[
    CodeFont {
        id: "jetbrains-mono",
        label: "JetBrains Mono",
        keys: &["jetbrainsmono"],
        file_name: Some("JetBrainsMono-Regular.ttf"),
    },
    CodeFont {
        id: "fira-code",
        label: "Fira Code",
        keys: &["firacode"],
        file_name: Some("FiraCode-Regular.ttf"),
    },
    CodeFont {
        id: "sf-mono",
        label: "SF Mono",
        keys: &["sfmono"],
        file_name: None,
    },
    CodeFont {
        id: "menlo",
        label: "Menlo",
        keys: &["menlo"],
        file_name: None,
    },
    CodeFont {
        id: "consolas",
        label: "Consolas",
        keys: &["consola"],
        file_name: None,
    },
    CodeFont {
        id: "courier-new",
        label: "Courier New",
        keys: &["couriernew"],
        file_name: None,
    },
    CodeFont {
        id: "dejavu-sans-mono",
        label: "DejaVu Sans Mono",
        keys: &["dejavusansmono"],
        file_name: None,
    },
];

/// 默认代码字体 id，必须与 `markd_core_media::workspace::DEFAULT_CODE_FONT` 一致。
pub const DEFAULT_CODE_FONT: &str = "jetbrains-mono";

/// 三处代码场景各自选用的字体 id。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeFontSelection {
    pub inline: String,
    pub block: String,
    pub group: String,
}

impl Default for CodeFontSelection {
    fn default() -> Self {
        Self {
            inline: DEFAULT_CODE_FONT.to_string(),
            block: DEFAULT_CODE_FONT.to_string(),
            group: DEFAULT_CODE_FONT.to_string(),
        }
    }
}

impl CodeFontSelection {
    /// 未知 / 空 id 一律回落到默认，不报错——配置文件可能是旧版本或被手改过。
    pub fn normalized(self) -> Self {
        Self {
            inline: normalize_code_font_id(&self.inline),
            block: normalize_code_font_id(&self.block),
            group: normalize_code_font_id(&self.group),
        }
    }
}

static CODE_FONT_SELECTION: std::sync::Mutex<CodeFontSelection> =
    std::sync::Mutex::new(CodeFontSelection {
        inline: String::new(),
        block: String::new(),
        group: String::new(),
    });

/// 记录三处代码场景的字体选择；[`install`] / [`definitions`] 会按它注册字族。
///
/// 配置变更后由 app 层调用，再 [`install`] 一次即可生效。
pub fn set_code_fonts(sel: CodeFontSelection) {
    let mut guard = CODE_FONT_SELECTION
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    // 空串（全局静态的初值）视为默认，避免第一次读到空 id。
    *guard = sel.normalized();
}

/// 当前的三处代码字体选择。
pub fn code_fonts() -> CodeFontSelection {
    let guard = CODE_FONT_SELECTION
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    CodeFontSelection {
        inline: normalize_code_font_id(&guard.inline),
        block: normalize_code_font_id(&guard.block),
        group: normalize_code_font_id(&guard.group),
    }
}

fn normalize_code_font_id(id: &str) -> String {
    if CODE_FONTS.iter().any(|f| f.id == id) {
        id.to_string()
    } else {
        DEFAULT_CODE_FONT.to_string()
    }
}

/// 代码字体候选的可用性缓存。`None` = 还没扫过盘。
static CODE_FONT_AVAILABLE: std::sync::Mutex<Option<Vec<(&'static str, bool)>>> =
    std::sync::Mutex::new(None);

/// 某个代码字体候选在本机是否可用（结果缓存，[`install`] 时清缓存）。
///
/// 只比对文件名，不读字体内容——设置页每帧都可能问一次。
pub fn code_font_available(id: &str) -> bool {
    let mut guard = CODE_FONT_AVAILABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        let files = all_font_files();
        *guard = Some(
            CODE_FONTS
                .iter()
                .map(|f| (f.id, locate_code_font(&files, f).is_some()))
                .collect(),
        );
    }
    guard
        .as_ref()
        .and_then(|v| v.iter().find(|(k, _)| *k == id))
        .map(|(_, ok)| *ok)
        .unwrap_or(false)
}

fn reset_code_font_available_cache() {
    *CODE_FONT_AVAILABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
}

/// 在给定文件清单里定位一个代码字体候选的路径（不读内容）。
fn locate_code_font(files: &[(usize, PathBuf)], font: &CodeFont) -> Option<PathBuf> {
    if let Some(name) = font.file_name
        && let Some((_, p)) = files
            .iter()
            .find(|(_, p)| p.file_name().and_then(|n| n.to_str()) == Some(name))
    {
        return Some(p.clone());
    }
    if font.keys.is_empty() {
        return None;
    }
    let mut hits: Vec<&(usize, PathBuf)> = files
        .iter()
        .filter(|(_, p)| {
            let n = norm_name(p);
            font.keys.iter().any(|k| n.contains(k))
        })
        .collect();
    hits.sort_by_key(|(d, p)| (*d, weight_score(&norm_name(p)), norm_name(p)));
    hits.first().map(|(_, p)| p.clone())
}

/// 思维导图可选字体的字族名与系统字体文件名关键字。
/// 字族名必须与 `markd-ui` 里 `MindFont::family()` 保持一致。
pub const MIND_FONT_FAMILIES: &[(&str, &[&str])] = &[
    (
        "markd-mm-source-sans",
        &[
            "sourcehansanssc",
            "sourcehansans",
            "notosanssc",
            "notosanscjk",
            "notosanshans",
        ],
    ),
    (
        "markd-mm-source-serif",
        &[
            "sourcehanserifsc",
            "sourcehanserif",
            "notoserifsc",
            "notoserifcjk",
            "stsong",
            "songti",
        ],
    ),
    (
        "markd-mm-puhuiti",
        &["alibabapuhuiti3", "puhuiti3", "puhuiti"],
    ),
    ("markd-mm-cangeryumo", &["cangeryumo", "cangermoyu"]),
    ("markd-mm-beau", &["beau"]),
    ("markd-mm-bertha", &["bertha"]),
    ("markd-mm-brela", &["brela"]),
    ("markd-mm-smiley", &["smileysans"]),
    ("markd-mm-lxgw", &["lxgwwenkai", "lxgw"]),
    ("markd-mm-glow", &["glowsans"]),
    ("markd-mm-chill", &["chillround"]),
    ("markd-mm-zcool", &["zcoolkuaile"]),
];

/// 架构图字体下拉的显示名 → 系统字体文件名关键字（用于 UI 标注「未安装」）。
/// 与 architecture 的 `ARCH_FONT_NAMES` 清单按显示名对齐；能在本机找到字体文件的
/// 才标为可用，其余（如站酷/优设等未安装字体）提示用户安装后即可生效。
/// 关键字与 `MIND_FONT_FAMILIES` 保持一致，避免同一字体两处判定不一致。
pub const ARCH_FONT_KEYS: &[(&str, &[&str])] = &[
    (
        "思源黑体",
        &[
            "sourcehansanssc",
            "sourcehansans",
            "notosanssc",
            "notosanscjk",
            "notosanshans",
        ],
    ),
    (
        "思源宋体",
        &[
            "sourcehanserifsc",
            "sourcehanserif",
            "notoserifsc",
            "notoserifcjk",
        ],
    ),
    (
        "衬线字体",
        &["sourcehanserifsc", "sourcehanserif", "stsong", "songti"],
    ),
    ("思源等宽", &["sourcehanmono", "sarasa", "notosansmono"]),
    ("霞鹜文楷", &["lxgwwenkai", "lxgw"]),
    ("站酷快乐体", &["zcoolkuaile"]),
    ("得意黑", &["smileysans"]),
    ("未来荧黑", &["glowsans"]),
    ("仓耳渔阳体", &["cangeryumo", "cangermoyu"]),
];

/// 常用系统字体：架构图/思维导图字体下拉的「系统字体」分组。
/// 只列跨平台常见的一小撮，避免把 408 个系统字体文件全塞进菜单。
/// `family` 是稳定的族名 id，绘制层用 `FontFamily::Name` 引用；
/// `keys` 用于在本机定位字体文件，找不到则该项不显示。
pub struct SystemFont {
    pub label: &'static str,
    pub family: &'static str,
    pub keys: &'static [&'static str],
}

pub const SYSTEM_FONTS: &[SystemFont] = &[
    SystemFont {
        label: "微软雅黑",
        family: "markd-sys-yahei",
        keys: &["msyh"],
    },
    SystemFont {
        label: "微软雅黑 UI",
        family: "markd-sys-yaheiui",
        keys: &["msyhui", "msyh"],
    },
    SystemFont {
        label: "苹方",
        family: "markd-sys-pingfang",
        keys: &["pingfang"],
    },
    SystemFont {
        label: "宋体",
        family: "markd-sys-simsum",
        keys: &["simsun", "songti"],
    },
    SystemFont {
        label: "黑体",
        family: "markd-sys-simhei",
        keys: &["simhei", "heiti"],
    },
    SystemFont {
        label: "冬青黑体",
        family: "markd-sys-hiragino",
        keys: &["hiraginosansgb", "hiraginosans"],
    },
    SystemFont {
        label: "Arial",
        family: "markd-sys-arial",
        keys: &["arial"],
    },
    SystemFont {
        label: "Georgia",
        family: "markd-sys-georgia",
        keys: &["georgia"],
    },
    SystemFont {
        label: "Times New Roman",
        family: "markd-sys-times",
        keys: &["timesnewroman", "times"],
    },
    SystemFont {
        label: "Courier New",
        family: "markd-sys-courier",
        keys: &["courier"],
    },
];

/// 取某系统字体的字节，供 UI 层 `egui::Context::add_font` 动态加载。
/// family 为 SYSTEM_FONTS 里的稳定 id；找不到本机字体文件返回 None。
pub fn system_font_bytes(family: &str) -> Option<Vec<u8>> {
    use std::sync::OnceLock;
    static FILES: OnceLock<Vec<(usize, PathBuf)>> = OnceLock::new();
    let files = FILES.get_or_init(all_font_files);
    SYSTEM_FONTS
        .iter()
        .find(|f| f.family == family)
        .and_then(|f| find_font(files, f.keys))
}

/// 某系统字体在本机是否可用。判定结果缓存，避免下拉菜单每次打开都读字体文件。
pub fn system_font_available(family: &str) -> bool {
    use std::collections::HashSet;
    use std::sync::OnceLock;
    static AVAILABLE: OnceLock<HashSet<String>> = OnceLock::new();
    AVAILABLE
        .get_or_init(|| {
            use std::sync::OnceLock as OL;
            static FILES: OnceLock<Vec<(usize, PathBuf)>> = OL::new();
            let files = FILES.get_or_init(all_font_files);
            SYSTEM_FONTS
                .iter()
                .filter(|f| find_font(files, f.keys).is_some())
                .map(|f| f.family.to_string())
                .collect()
        })
        .contains(family)
}

/// 架构图字体下拉某显示名在本机是否可用（用户字体目录 → 系统字体目录）。
/// 未列出的字体名一律视为未安装。扫描结果按调用频率缓存，避免每次绘制都遍历磁盘。
pub fn font_available(display_name: &str) -> bool {
    // 这些字体有可靠兜底，不算「未安装」：
    // - 普惠体：Proportional 族链 普惠体→苹方→思源→雅黑→系统，没装也能显示；
    // - 等宽字体/思源等宽：内置 JetBrains Mono + 系统等宽兜底；
    // - 衬线字体：回退到已注册的思源宋体族。
    if matches!(
        display_name,
        "阿里巴巴普惠体" | "阿里普惠体3" | "等宽字体" | "思源等宽" | "衬线字体"
    ) {
        return true;
    }
    use std::sync::OnceLock;
    static FILES: OnceLock<Vec<(usize, PathBuf)>> = OnceLock::new();
    let files = FILES.get_or_init(all_font_files);
    ARCH_FONT_KEYS
        .iter()
        .find(|(name, _)| *name == display_name)
        .and_then(|(_, keys)| find_font(files, keys))
        .is_some()
}

fn dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    // Windows 没有 HOME 环境变量，用户目录是 USERPROFILE
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .ok()
        .map(PathBuf::from);
    if let Some(home) = home {
        out.push(home.join(".markd").join("fonts"));
        if cfg!(target_os = "macos") {
            out.push(home.join("Library").join("Fonts"));
        }
    }
    out.push(PathBuf::from("/Library/Fonts"));
    out.push(PathBuf::from("/System/Library/Fonts"));
    out.push(PathBuf::from("/System/Library/Fonts/Supplemental"));
    out.push(PathBuf::from("/usr/share/fonts"));
    out.push(PathBuf::from("/usr/local/share/fonts"));
    if let Ok(windir) = std::env::var("WINDIR") {
        out.push(PathBuf::from(windir).join("Fonts"));
    }
    out
}

fn is_font_file(p: &Path) -> bool {
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    let n = name.to_ascii_lowercase();
    n.ends_with(".ttf") || n.ends_with(".otf") || n.ends_with(".ttc")
}

/// 递归收集字体文件（最多三层，覆盖 Linux 的 `truetype/xxx/` 子目录）。
fn font_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            font_files(&p, depth - 1, out);
        } else if is_font_file(&p) {
            out.push(p);
        }
    }
}

/// 所有可搜索的字体文件（目录下标用于保持用户字体优先）。
fn all_font_files() -> Vec<(usize, PathBuf)> {
    let mut out = Vec::new();
    for (i, dir) in dirs().iter().enumerate() {
        let mut files = Vec::new();
        font_files(dir, 3, &mut files);
        out.extend(files.into_iter().map(|p| (i, p)));
    }
    out
}

/// 文件名归一化：小写并去掉空格、连字符、下划线，便于关键字匹配。
fn norm_name(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_'))
        .collect()
}

/// 文件名的字重优先级：普通 > 可变 > 其它 > 斜体 > 细 > 粗。
fn weight_score(norm: &str) -> u8 {
    if norm.contains("regular") {
        0
    } else if norm.contains("wght") || norm.contains("variable") {
        1
    } else if norm.contains("italic") || norm.contains("oblique") {
        4
    } else if norm.contains("thin") || norm.contains("light") {
        5
    } else if norm.contains("bold") || norm.contains("black") || norm.contains("heavy") {
        6
    } else {
        2
    }
}

/// 按文件名关键字查找字体：用户目录优先，其次文件名里的字重。
fn find_font(files: &[(usize, PathBuf)], keys: &[&str]) -> Option<Vec<u8>> {
    let mut hits: Vec<&(usize, PathBuf)> = files
        .iter()
        .filter(|(_, p)| {
            let n = norm_name(p);
            keys.iter().any(|k| n.contains(k))
        })
        .collect();
    hits.sort_by_key(|(d, p)| (*d, weight_score(&norm_name(p)), norm_name(p)));
    hits.into_iter().find_map(|(_, p)| std::fs::read(p).ok())
}

/// 按**精确文件名**定位字体文件（区分大小写），用于 [`crate::font_download::CATALOG`]
/// 里按需下载的字体。
///
/// 不用关键字匹配：像 `Inter` 这种短名字做关键字会误命中 `Interstate`、`Winter` 之类
/// 一堆无关字体；下载器写死的文件名足够精确。
fn find_exact_file(files: &[(usize, PathBuf)], file_name: &str) -> Option<Vec<u8>> {
    files
        .iter()
        .find(|(_, p)| p.file_name().and_then(|n| n.to_str()) == Some(file_name))
        .and_then(|(_, p)| std::fs::read(p).ok())
}

/// 找指定字重的阿里巴巴普惠体 3.0：`want` 里的关键字命中即算（如 "85-bold"）。
/// 文件名形如 `AlibabaPuHuiTi-3-55-Regular.ttf`，归一化后含 `alibabapuhuiti3`；
/// 只认 3.x，避免用户同时装了 2.0 时误选旧版。
fn find_puhuiti_weight(files: &[(usize, PathBuf)], want: &[&str]) -> Option<Vec<u8>> {
    let wanted: Vec<String> = want
        .iter()
        .map(|w| w.chars().filter(|c| !matches!(c, '-' | '_')).collect())
        .collect();
    let mut hits: Vec<&(usize, PathBuf)> = files
        .iter()
        .filter(|(_, p)| {
            let n = norm_name(p);
            (n.contains("alibabapuhuiti3") || n.contains("puhuiti3"))
                && wanted.iter().any(|w| n.contains(w))
        })
        .collect();
    hits.sort_by_key(|(d, p)| (*d, weight_score(&norm_name(p)), norm_name(p)));
    hits.into_iter().find_map(|(_, p)| std::fs::read(p).ok())
}

/// 系统彩色 Emoji 字体候选路径（按平台）。找到哪个用哪个，找不到就退回 egui 内置黑白 emoji 字体。
fn emoji_color_candidates() -> &'static [&'static str] {
    #[cfg(target_os = "macos")]
    {
        &["/System/Library/Fonts/Apple Color Emoji.ttc"]
    }
    #[cfg(target_os = "windows")]
    {
        &["C:\\Windows\\Fonts\\seguiemj.ttf"]
    }
    #[cfg(target_os = "linux")]
    {
        &[
            "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
            "/usr/share/fonts/noto-emoji/NotoColorEmoji.ttf",
        ]
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        &[]
    }
}

/// 注册系统彩色 emoji 字体（mmap 零拷贝）。Apple 的 ttc 有 190MB+，不能整文件读进内存。
/// 返回注册的字体 key；找不到字体或 mmap 失败返回 None。
fn register_emoji_color(fonts: &mut egui::FontDefinitions) -> Option<String> {
    use memmap2::Mmap;
    for path in emoji_color_candidates() {
        let Ok(file) = std::fs::File::open(path) else {
            continue;
        };
        // SAFETY: 系统字体文件在进程生命周期内不会被改写（由系统保护）。
        let Ok(mmap) = (unsafe { Mmap::map(&file) }) else {
            continue;
        };
        // 先校验一下确实是可解析的 sfnt（ttc 的 index=0 即第一个 face）。
        let blob: egui::epaint::text::FontData =
            egui::FontData::from_blob(std::sync::Arc::new(mmap), 0);
        if blob.bytes().len() < 12 {
            continue;
        }
        let key = "markd_emoji_color".to_string();
        fonts
            .font_data
            .insert(key.clone(), std::sync::Arc::new(blob));
        return Some(key);
    }
    None
}

fn register(fonts: &mut egui::FontDefinitions, key: &str, bytes: Vec<u8>) {
    fonts
        .font_data
        .insert(key.to_string(), Arc::new(egui::FontData::from_owned(bytes)));
}

/// 构造完整字体定义：扫一遍本机字体目录（含 `~/.markd/fonts/` 里的按需下载产物）。
///
/// 抽成纯函数便于测试字体族顺序，不依赖 egui Context；也可以直接拿来构造
/// `FontDefinitions` 交给别的渲染器（例如 resvg 的字体库）。
pub fn definitions() -> egui::FontDefinitions {
    definitions_from_files(&all_font_files(), &code_fonts())
}

/// 以给定字体文件清单构造字体定义；测试可传入临时文件模拟「装了 / 没装某字体」。
fn definitions_from_files(
    files: &[(usize, PathBuf)],
    sel: &CodeFontSelection,
) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let proportional = egui::FontFamily::Proportional;
    let monospace = egui::FontFamily::Monospace;
    let bold_family = egui::FontFamily::Name("markd-bold".into());
    let code_bold_family = egui::FontFamily::Name("markd-code-bold".into());

    // ---------------- 正文字体：普惠体 3.0 → 苹方 → 思源黑体 → 微软雅黑 ----------------
    let mut body_keys: Vec<String> = Vec::new();
    if let Some(bytes) = find_puhuiti_weight(files, &["55-regular", "regular"]) {
        register(&mut fonts, "markd_puhuiti", bytes);
        body_keys.push("markd_puhuiti".to_string());
    }
    for (key, keys) in [
        ("markd_pingfang", &["pingfang"][..]),
        (
            "markd_noto_sans_sc",
            &["notosanssc", "notosanscjk", "notosanshans"][..],
        ),
        ("markd_yahei", &["msyh"][..]),
    ] {
        if let Some(bytes) = find_font(files, keys) {
            register(&mut fonts, key, bytes);
            body_keys.push(key.to_string());
        }
    }

    // ---------------- 缺字兜底：系统中文字体 ----------------
    // 只有前面列出的中文字体都没找到时才加载，省一份几十 MB 的字体内存。
    // 必须在构造标题组合字族之前注册并加入正文字体链，标题的中文最终兜底才能包含它。
    if !body_keys.iter().any(|k| {
        matches!(
            k.as_str(),
            "markd_pingfang" | "markd_noto_sans_sc" | "markd_yahei"
        )
    }) && let Some(bytes) = find_font(
        files,
        &[
            "hiraginosansgb",
            "stheiti",
            "arialunicode",
            "wqymicrohei",
            "notosanscjk",
        ],
    ) {
        register(&mut fonts, "cjk_fallback", bytes);
        body_keys.push("cjk_fallback".to_string());
    }

    // ---------------- 代码字体：JetBrains Mono → Fira Code → Consolas → Menlo ----------------
    // JetBrains Mono 由 `font_download` 按需下载到 `~/.markd/fonts/`，不在安装包里；
    // 按精确文件名定位，没装就跳过，代码字体链回退到后面的等宽体。
    let mut mono_keys: Vec<String> = Vec::new();
    for (key, file_name) in [
        ("markd_jetbrains_mono", "JetBrainsMono-Regular.ttf"),
        ("markd_jetbrains_mono_bold", "JetBrainsMono-Bold.ttf"),
    ] {
        if let Some(bytes) = find_exact_file(files, file_name) {
            register(&mut fonts, key, bytes);
        }
    }
    if fonts.font_data.contains_key("markd_jetbrains_mono") {
        mono_keys.push("markd_jetbrains_mono".to_string());
    }
    for (key, keys) in [
        ("markd_fira_code", &["firacode"][..]),
        ("markd_consolas", &["consola"][..]),
        ("markd_menlo", &["menlo"][..]),
    ] {
        if let Some(bytes) = find_font(files, keys) {
            register(&mut fonts, key, bytes);
            mono_keys.push(key.to_string());
        }
    }

    // 代码字体族顺序：JetBrains Mono 在最前（英文/拉丁），普惠体 3.0 紧跟其后
    // 承接中文（注释、代码组标签、中文标识符），其余等宽与正文字体依次兜底。
    let mut code_keys = mono_keys.clone();
    if let Some(cjk) = body_keys.first() {
        let after_jetbrains = code_keys
            .iter()
            .position(|k| k == "markd_jetbrains_mono")
            .map(|i| i + 1)
            .unwrap_or(0);
        code_keys.insert(after_jetbrains, cjk.clone());
    }
    for key in body_keys.iter().skip(1) {
        if !code_keys.contains(key) {
            code_keys.push(key.clone());
        }
    }

    // 倒序插到族首，保证 code_keys[0] / body_keys[0] 最优。
    for key in body_keys.iter().rev() {
        fonts
            .families
            .entry(proportional.clone())
            .or_default()
            .insert(0, key.clone());
    }
    for key in code_keys.iter().rev() {
        fonts
            .families
            .entry(monospace.clone())
            .or_default()
            .insert(0, key.clone());
    }

    // 系统彩色 Emoji 字体（Apple Color Emoji / Segoe UI Emoji / Noto Color Emoji）：
    // 放到各字体族最前，emoji 码点优先命中彩色字体；它不含拉丁字形，普通文字会自动落到后面的字体。
    let emoji_key = register_emoji_color(&mut fonts);
    if let Some(ek) = emoji_key.as_ref() {
        for fam in [proportional.clone(), monospace.clone()] {
            let list = fonts.families.entry(fam).or_default();
            // 放在 egui 内置黑白 emoji 字体之前：正文/代码字体不含 emoji 字形，
            // 会自然落到这里；普通文字不会被 emoji 字体抢走（它只含 emoji 与少量符号）。
            match list
                .iter()
                .position(|k| k == "NotoEmoji-Regular" || k == "emoji-icon-font")
            {
                Some(pos) => list.insert(pos, ek.clone()),
                None => list.push(ek.clone()),
            }
        }
    }

    // 正文粗体：普惠体是静态字重，wght 轴无效，单独加载 Bold 文件并注册具名字族。
    let mut bold_list: Vec<String> = Vec::new();
    if let Some(bytes) = find_puhuiti_weight(files, &["85-bold", "75-semibold", "bold"]) {
        register(&mut fonts, "markd_puhuiti_bold", bytes);
        bold_list.push("markd_puhuiti_bold".to_string());
    }
    bold_list.extend(
        fonts
            .families
            .get(&proportional)
            .cloned()
            .unwrap_or_default(),
    );
    fonts.families.insert(bold_family.clone(), bold_list);

    // ---------------- 标题样式的组合字族（H1–H6 中/英文字体可分别选） ----------------
    // 每个具名字族 = 英文字体 → 中文字体 → 正文字体兜底链；粗体版优先用 Puhuiti Bold 兜底。
    // 族名与 `markd-core-theme::theme::heading_family_name` 的规则保持一致。
    let prop_list = fonts
        .families
        .get(&proportional)
        .cloned()
        .unwrap_or_default();
    let mono_list = fonts.families.get(&monospace).cloned().unwrap_or_default();
    let mut cjk_heading_key: std::collections::HashMap<&'static str, String> =
        std::collections::HashMap::new();
    if fonts.font_data.contains_key("markd_pingfang") {
        cjk_heading_key.insert("pf", "markd_pingfang".to_string());
    }
    for (slug, key, keys) in [
        ("song", "markd_heading_song", &["simsun", "songti"][..]),
        (
            "kai",
            "markd_heading_kai",
            &["kaiti", "stkaiti", "simkai"][..],
        ),
        (
            "shserif",
            "markd_heading_shserif",
            &[
                "sourcehanserifsc",
                "sourcehanserif",
                "notoserifsc",
                "notoserifcjk",
                "stsong",
            ][..],
        ),
    ] {
        if let Some(bytes) = find_font(files, keys) {
            register(&mut fonts, key, bytes);
            cjk_heading_key.insert(slug, key.to_string());
        }
    }
    let mut latin_heading_key: std::collections::HashMap<&'static str, String> =
        std::collections::HashMap::new();
    for (slug, key, keys) in [
        ("georgia", "markd_heading_georgia", &["georgia"][..]),
        (
            "times",
            "markd_heading_times",
            &["timesnewroman", "times"][..],
        ),
        ("arial", "markd_heading_arial", &["arial"][..]),
        (
            "helv",
            "markd_heading_helv",
            &["helveticaneue", "helvetica"][..],
        ),
    ] {
        if let Some(bytes) = find_font(files, keys) {
            register(&mut fonts, key, bytes);
            latin_heading_key.insert(slug, key.to_string());
        }
    }
    // 行业最通用的系统英文字体，作为所选英文字体（及 Arial）都缺字时的最终兜底。
    for (key, keys) in [
        ("markd_fallback_segoe", &["segoeui"][..]),
        ("markd_fallback_dejavu", &["dejavusans"][..]),
        ("markd_fallback_liberation", &["liberationsans"][..]),
    ] {
        if let Some(bytes) = find_font(files, keys) {
            register(&mut fonts, key, bytes);
            latin_heading_key.insert(key, key.to_string());
        }
    }
    // ---------------- 字体库：按需下载到 ~/.markd/fonts/ 的开源字体 ----------------
    // 按精确文件名定位，不走关键字匹配。字体键可能与正文链 / 代码链已有的键相同
    // （Noto Sans SC、Fira Code 下载后本来就会被那两条链扫到），此时只补 slug 映射，
    // 不重复注册同一份 16 MB 字体。
    for entry in crate::font_download::CATALOG {
        let Some(font) = entry.files.first() else {
            continue;
        };
        let key = entry.font_key;
        if !fonts.font_data.contains_key(key) {
            let Some(bytes) = find_exact_file(files, font.file_name) else {
                continue;
            };
            register(&mut fonts, key, bytes);
        }
        match entry.role {
            crate::font_download::Role::Cjk => {
                cjk_heading_key.insert(entry.slug, key.to_string());
            }
            crate::font_download::Role::Latin => {
                latin_heading_key.insert(entry.slug, key.to_string());
            }
        }
    }

    let bold_fallback = fonts
        .families
        .get(&bold_family)
        .cloned()
        .unwrap_or_else(|| prop_list.clone());
    // 默认标题字体（中英文都选「阿里巴巴普惠体」）缺失时，直接落到当前平台的系统默认字体：
    // - macOS：Helvetica Neue（系统西文默认）→ 苹方（系统中文默认）；
    // - Windows：Segoe UI（系统西文默认）→ 微软雅黑（系统中文默认）；
    // - Linux：DejaVu Sans / Liberation Sans → Noto Sans CJK / Noto Sans SC。
    // 这里只列出本机实际注册成功的字体键，缺失的项会自动被后续通用链兜底。
    let platform_latin_default_keys: &[&str] = {
        #[cfg(target_os = "macos")]
        {
            &["markd_heading_helv", "markd_heading_arial"]
        }
        #[cfg(target_os = "windows")]
        {
            &["markd_fallback_segoe", "markd_heading_arial"]
        }
        #[cfg(target_os = "linux")]
        {
            &[
                "markd_fallback_dejavu",
                "markd_fallback_liberation",
                "markd_heading_arial",
            ]
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            &["markd_heading_arial", "markd_fallback_dejavu"]
        }
    };
    let platform_cjk_default_keys: &[&str] = {
        #[cfg(target_os = "macos")]
        {
            &["markd_pingfang", "cjk_fallback"]
        }
        #[cfg(target_os = "windows")]
        {
            &["markd_yahei", "cjk_fallback"]
        }
        #[cfg(target_os = "linux")]
        {
            &["markd_noto_sans_sc", "cjk_fallback"]
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            &[
                "markd_noto_sans_sc",
                "markd_pingfang",
                "markd_yahei",
                "cjk_fallback",
            ]
        }
    };
    // 各平台行业最通用的系统字体（只取本机实际存在的）：
    // - 英文：Arial → Helvetica Neue → Segoe UI → DejaVu Sans → Liberation Sans；
    // - 中文：苹方 → 思源黑体 / Noto Sans CJK → 微软雅黑 → 系统中文兜底。
    let mut common_latin_keys: Vec<String> = Vec::new();
    for slug in [
        "arial",
        "helv",
        "markd_fallback_segoe",
        "markd_fallback_dejavu",
        "markd_fallback_liberation",
    ] {
        if let Some(key) = latin_heading_key.get(slug)
            && !common_latin_keys.iter().any(|k| k == key)
        {
            common_latin_keys.push(key.clone());
        }
    }
    let mut common_cjk_keys: Vec<String> = Vec::new();
    for key in [
        "markd_pingfang",
        "markd_noto_sans_sc",
        "markd_yahei",
        "cjk_fallback",
    ] {
        if fonts.font_data.contains_key(key) && !common_cjk_keys.iter().any(|k| k == key) {
            common_cjk_keys.push(key.to_string());
        }
    }
    // 「阿里巴巴普惠体」作为标题中/英文字体时的字体键：粗体优先用 Bold 文件，
    // 找不到 Bold 时退回 Regular，避免粗体标题把回退链跳过去。
    let ali_regular_key = fonts
        .font_data
        .contains_key("markd_puhuiti")
        .then(|| "markd_puhuiti".to_string());
    let ali_bold_key = fonts
        .font_data
        .contains_key("markd_puhuiti_bold")
        .then(|| "markd_puhuiti_bold".to_string())
        .or_else(|| ali_regular_key.clone());
    let song_key = cjk_heading_key.get("song").cloned();
    let push_unique = |list: &mut Vec<String>, key: &str| {
        if !list.iter().any(|k| k == key) {
            list.push(key.to_string());
        }
    };
    for cjk in ["ali", "pf", "song", "kai", "shserif", "shs", "nsc"] {
        for latin in [
            "ali", "georgia", "times", "arial", "helv", "mono", "inter", "firacode",
        ] {
            for bold in [false, true] {
                let mut list: Vec<String> = Vec::new();
                let ali_key = if bold {
                    &ali_bold_key
                } else {
                    &ali_regular_key
                };
                // 默认组合「普惠体中文 + 普惠体英文」且本机未安装普惠体：
                // 不绕道宋体/Arial，直接采用当前平台的系统默认字体。
                let use_platform_default = cjk == "ali" && latin == "ali" && ali_key.is_none();
                if use_platform_default {
                    for key in platform_latin_default_keys {
                        if fonts.font_data.contains_key(*key) {
                            push_unique(&mut list, key);
                        }
                    }
                    for key in platform_cjk_default_keys {
                        if fonts.font_data.contains_key(*key) {
                            push_unique(&mut list, key);
                        }
                    }
                }
                if latin == "mono" {
                    // 等宽英文在前，中文按「所选中文字体 → 宋体 → 通用系统中文字体」补齐。
                    for key in &mono_keys {
                        push_unique(&mut list, key);
                    }
                } else {
                    // 1) 所选英文字体。
                    match latin {
                        "ali" => {
                            if let Some(key) = ali_key {
                                push_unique(&mut list, key);
                            }
                        }
                        "georgia" | "times" | "arial" | "helv" | "inter" | "firacode" => {
                            if let Some(key) = latin_heading_key.get(latin) {
                                push_unique(&mut list, key);
                            }
                        }
                        _ => {}
                    }
                    // 2) 英文字体回退：Times New Roman 之后紧跟 Arial；
                    //    随后落到各平台最常见的系统英文字体。
                    if !use_platform_default {
                        for key in &common_latin_keys {
                            push_unique(&mut list, key);
                        }
                    }
                }
                if !use_platform_default {
                    // 3) 所选中文字体。
                    match cjk {
                        "ali" => {
                            if let Some(key) = ali_key {
                                push_unique(&mut list, key);
                            }
                        }
                        "pf" | "song" | "kai" | "shserif" | "shs" | "nsc" => {
                            if let Some(key) = cjk_heading_key.get(cjk) {
                                push_unique(&mut list, key);
                            }
                        }
                        _ => {}
                    }
                    // 4) 普惠体缺失（或所选其他中文字体缺失）时先退回宋体，
                    //    再落到各平台最常见的系统中文黑体（苹方 / Noto / 微软雅黑 / 系统兜底）。
                    if cjk == "ali"
                        && let Some(key) = &song_key
                    {
                        push_unique(&mut list, key);
                    }
                    for key in &common_cjk_keys {
                        push_unique(&mut list, key);
                    }
                }
                // 5) 正文字体链与 egui 内置字体作为最终兜底，保证任何机器都不缺字。
                let fallback = if bold { &bold_fallback } else { &prop_list };
                for key in fallback {
                    push_unique(&mut list, key);
                }
                if latin == "mono" {
                    for key in &mono_list {
                        push_unique(&mut list, key);
                    }
                }
                if list.is_empty() {
                    list = prop_list.clone();
                }
                let fam = egui::FontFamily::Name(
                    format!("markd-h{}-{}-{}", if bold { "b" } else { "r" }, cjk, latin).into(),
                );
                fonts.families.insert(fam, list);
            }
        }
    }

    // 代码粗体：语法高亮的关键字用 JetBrains Mono Bold；中文关键字回退到普惠体 Bold。
    // 同样不能用 wght 轴——JetBrains Mono 与普惠体都是静态字重。
    // Bold 文件已在上面的代码字体段按需注册；没装就只留回退链。
    let mut code_bold_list: Vec<String> = Vec::new();
    if fonts.font_data.contains_key("markd_jetbrains_mono_bold") {
        code_bold_list.push("markd_jetbrains_mono_bold".to_string());
    }
    if fonts.font_data.contains_key("markd_puhuiti_bold") {
        code_bold_list.push("markd_puhuiti_bold".to_string());
    }
    code_bold_list.extend(
        code_keys
            .iter()
            .filter(|k| k.as_str() != "markd_jetbrains_mono")
            .cloned(),
    );
    if let Some(ek) = emoji_key.as_ref() {
        match code_bold_list
            .iter()
            .position(|k| k == "NotoEmoji-Regular" || k == "emoji-icon-font")
        {
            Some(pos) => code_bold_list.insert(pos, ek.clone()),
            None => code_bold_list.push(ek.clone()),
        }
    }
    fonts
        .families
        .insert(code_bold_family.clone(), code_bold_list);

    // ---------------- 三处代码场景各自的字族 ----------------
    // 行内代码 / 代码块 / 代码组可以各选一套等宽字体：所选字体排最前，
    // 后面接默认代码链（JetBrains Mono → Fira Code → … → 中文兜底），
    // 所以选了本机没装的字体也不会缺字，只是看不出变化。
    // 粗体关键字仍走 `markd-code-bold`：字体库只下 Regular，egui 也不会合成粗体。
    for (scope, id) in [
        ("inline", sel.inline.as_str()),
        ("block", sel.block.as_str()),
        ("group", sel.group.as_str()),
    ] {
        let mut list: Vec<String> = Vec::new();
        if let Some(font) = CODE_FONTS.iter().find(|f| f.id == id)
            && let Some(path) = locate_code_font(files, font)
            && let Ok(bytes) = std::fs::read(&path)
        {
            // 同一份字体可能被三处同时选中，注册一次复用同一个键。
            let key = format!("markd_codefont_{}", font.id.replace('-', "_"));
            if !fonts.font_data.contains_key(&key) {
                register(&mut fonts, &key, bytes);
            }
            list.push(key);
        }
        for key in &code_keys {
            if !list.iter().any(|k| k == key) {
                list.push(key.clone());
            }
        }
        if let Some(ek) = emoji_key.as_ref() {
            match list
                .iter()
                .position(|k| k == "NotoEmoji-Regular" || k == "emoji-icon-font")
            {
                Some(pos) => list.insert(pos, ek.clone()),
                None => list.push(ek.clone()),
            }
        }
        fonts.families.insert(
            egui::FontFamily::Name(format!("markd-code-{scope}").into()),
            list,
        );
    }

    // ---------------- 思维导图可选字体：免费商用字体优先 ----------------
    // 系统里没装也注册空壳字族，回退到正文字体，避免切换字体时出现缺字。
    let proportional_fallback = fonts
        .families
        .get(&proportional)
        .cloned()
        .unwrap_or_default();
    for (family, keys) in MIND_FONT_FAMILIES {
        let key = format!("mindface_{}", family.trim_start_matches("markd-mm-"));
        let mut list: Vec<String> = Vec::new();
        if let Some(bytes) = find_font(files, keys) {
            register(&mut fonts, &key, bytes);
            list.push(key);
        }
        list.extend(proportional_fallback.iter().cloned());
        fonts
            .families
            .insert(egui::FontFamily::Name((*family).into()), list);
    }

    // Windows 系统粗体（微软雅黑 Bold）：没装普惠体时让加粗文字真的有字重
    if cfg!(target_os = "windows")
        && let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\msyhbd.ttc")
    {
        register(&mut fonts, "cjk_fallback_bold", bytes);
        for family in [&bold_family, &code_bold_family] {
            if let Some(list) = fonts.families.get_mut(family) {
                list.insert(0, "cjk_fallback_bold".to_string());
            }
        }
    }

    fonts
}

/// 把完整字体定义装进 egui。
///
/// 可以在后台线程重复调用：普惠体按需下载完成后重新调一次，新落盘的字体就会被扫进来。
/// 注意 `set_fonts` 会整体替换字体定义，此前通过 `Context::add_font` 动态注册的
/// 「系统字体」族（架构图字体下拉里的 `sys:*`）会被清掉，需要用户重新选一次。
pub fn install(ctx: &egui::Context) {
    reset_puhuiti_available_cache();
    reset_code_font_available_cache();
    ctx.set_fonts(definitions());
}

/// 普惠体可用性判定结果缓存。`None` = 还没扫过盘。
static PUHUITI_AVAILABLE: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);

/// 本机是否能用上阿里巴巴普惠体 3.0（系统字体目录或 `~/.markd/fonts/` 里有都行）。
///
/// 只比对文件名，不读字体内容——设置页每帧都可能问一次，不能为此读 8 MB 文件。
/// 结果按首次调用缓存；[`install`] 重新扫盘时会清掉缓存。
pub fn puhuiti_available() -> bool {
    if let Some(v) = *PUHUITI_AVAILABLE.lock().unwrap_or_else(|e| e.into_inner()) {
        return v;
    }
    let v = all_font_files().iter().any(|(_, p)| {
        let n = norm_name(p);
        (n.contains("alibabapuhuiti3") || n.contains("puhuiti3"))
            && (n.contains("55regular") || n.contains("regular"))
    });
    *PUHUITI_AVAILABLE.lock().unwrap_or_else(|e| e.into_inner()) = Some(v);
    v
}

fn reset_puhuiti_available_cache() {
    *PUHUITI_AVAILABLE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 在临时目录里造几个假字体文件，返回 `definitions_from_files` 需要的清单。
    /// 内容是垃圾字节——注册只看文件名，不解析；测试也不把定义装进 Context。
    fn fake_font_files(dir: &Path, names: &[&str]) -> Vec<(usize, PathBuf)> {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        names
            .iter()
            .map(|n| {
                let path = dir.join(n);
                std::fs::write(&path, b"fake-font").unwrap();
                (0usize, path)
            })
            .collect()
    }

    /// 装好 JetBrains Mono 时，代码字体族把它放在最前。
    /// 行内代码、代码块、代码组都走 FontFamily::Monospace，一处覆盖三处。
    #[test]
    fn code_font_family_puts_jetbrains_mono_first_when_installed() {
        let dir = std::env::temp_dir().join(format!(
            "markd_code_fonts_jb_{}_{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("t")
        ));
        let files = fake_font_files(
            &dir,
            &["JetBrainsMono-Regular.ttf", "JetBrainsMono-Bold.ttf"],
        );
        let defs = definitions_from_files(&files, &CodeFontSelection::default());
        let mono = defs.families.get(&egui::FontFamily::Monospace).unwrap();
        assert_eq!(
            mono.first().map(String::as_str),
            Some("markd_jetbrains_mono")
        );
        assert!(defs.font_data.contains_key("markd_jetbrains_mono"));
        // 粗体用独立字族（静态字重，wght 轴无效）。
        let bold = defs
            .families
            .get(&egui::FontFamily::Name("markd-code-bold".into()))
            .unwrap();
        assert_eq!(
            bold.first().map(String::as_str),
            Some("markd_jetbrains_mono_bold")
        );
        assert!(defs.font_data.contains_key("markd_jetbrains_mono_bold"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 三处代码场景各选一套字体时，各自的具名字族把所选字体排最前。
    #[test]
    fn code_scope_families_put_chosen_font_first() {
        let dir = std::env::temp_dir().join(format!(
            "markd_code_scope_{}_{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("t")
        ));
        let files = fake_font_files(
            &dir,
            &[
                "JetBrainsMono-Regular.ttf",
                "FiraCode-Regular.ttf",
                "Menlo.ttc",
            ],
        );
        let sel = CodeFontSelection {
            inline: "fira-code".to_string(),
            block: "menlo".to_string(),
            group: "jetbrains-mono".to_string(),
        };
        let defs = definitions_from_files(&files, &sel);
        let family = |n: &str| {
            defs.families
                .get(&egui::FontFamily::Name(n.to_string().into()))
                .cloned()
                .unwrap_or_default()
        };
        assert_eq!(
            family("markd-code-inline").first().map(String::as_str),
            Some("markd_codefont_fira_code")
        );
        assert_eq!(
            family("markd-code-block").first().map(String::as_str),
            Some("markd_codefont_menlo")
        );
        assert_eq!(
            family("markd-code-group").first().map(String::as_str),
            Some("markd_codefont_jetbrains_mono")
        );
        // 三处选同一字体只注册一份：inline 选 fira、group 选 jetbrains，
        // 各自一份；这里额外确认所选字体确实进了 font_data。
        assert!(defs.font_data.contains_key("markd_codefont_fira_code"));
        assert!(defs.font_data.contains_key("markd_codefont_menlo"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 选了本机没装的字体时回退到默认代码链：字族不能空，也不能残留不存在的字体键。
    #[test]
    fn code_scope_families_fall_back_when_chosen_font_missing() {
        let sel = CodeFontSelection {
            inline: "menlo".to_string(),
            block: "consolas".to_string(),
            group: "courier-new".to_string(),
        };
        let defs = definitions_from_files(&[], &sel);
        for name in ["markd-code-inline", "markd-code-block", "markd-code-group"] {
            let list = defs
                .families
                .get(&egui::FontFamily::Name(name.to_string().into()))
                .cloned()
                .unwrap_or_default();
            assert!(!list.is_empty(), "{name} 字族不能为空");
            assert!(
                !list.iter().any(|k| k.starts_with("markd_codefont_")),
                "{name} 不应包含未安装的字体键：{list:?}"
            );
        }
    }

    /// 配置里存了未知 / 空 id 时回落到默认，不 panic。
    #[test]
    fn unknown_code_font_id_falls_back_to_default() {
        assert_eq!(normalize_code_font_id("not-a-font"), DEFAULT_CODE_FONT);
        assert_eq!(normalize_code_font_id(""), DEFAULT_CODE_FONT);
        assert_eq!(normalize_code_font_id("fira-code"), "fira-code");
    }

    /// JetBrains Mono 按需下载、没装时不得注册，代码链回退到系统等宽体，
    /// 且粗体族里也不能残留一个不存在的字体键（那会让语法高亮关键字缺字）。
    #[test]
    fn code_font_family_falls_back_without_jetbrains_mono() {
        let defs = definitions_from_files(&[], &CodeFontSelection::default());
        assert!(!defs.font_data.contains_key("markd_jetbrains_mono"));
        assert!(!defs.font_data.contains_key("markd_jetbrains_mono_bold"));

        let mono = defs.families.get(&egui::FontFamily::Monospace).unwrap();
        assert!(!mono.iter().any(|k| k == "markd_jetbrains_mono"));

        let bold = defs
            .families
            .get(&egui::FontFamily::Name("markd-code-bold".into()))
            .unwrap();
        assert!(!bold.iter().any(|k| k == "markd_jetbrains_mono_bold"));
    }

    /// 架构图字体「未安装」标注：有兜底链的字体恒为可用，不误导用户。
    #[test]
    fn arch_font_available_treats_fallback_fonts_as_available() {
        for name in [
            "阿里巴巴普惠体",
            "阿里普惠体3",
            "等宽字体",
            "思源等宽",
            "衬线字体",
        ] {
            assert!(font_available(name), "「{name}」有兜底链，不应标注未安装");
        }
        // 未列出的装饰字体一律视为未安装。
        assert!(!font_available("优设标题圆"));
    }

    /// 标题默认组合字族的回退顺序：
    /// 中文 普惠体 → 宋体 → 系统通用中文字体；英文 Times New Roman → Arial → 系统通用英文字体；
    /// 最后仍有正文字体链与 egui 内置字体兜底。
    #[test]
    fn heading_family_falls_back_from_puhuiti_song_times_arial_to_system_fonts() {
        fn fake_files(tag: &str, names: &[&str]) -> (PathBuf, Vec<(usize, PathBuf)>) {
            let dir = std::env::temp_dir().join(format!(
                "markd_heading_fonts_{}_{}_{}",
                tag,
                std::process::id(),
                std::thread::current().name().unwrap_or("t")
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let files = names
                .iter()
                .map(|n| {
                    let path = dir.join(n);
                    std::fs::write(&path, b"fake-font").unwrap();
                    (0usize, path)
                })
                .collect();
            (dir, files)
        }
        fn family(defs: &egui::FontDefinitions, name: &str) -> Vec<String> {
            defs.families
                .get(&egui::FontFamily::Name(name.into()))
                .cloned()
                .unwrap_or_else(|| panic!("缺少标题字族 {name}"))
        }
        fn pos(list: &[String], key: &str) -> usize {
            list.iter()
                .position(|k| k == key)
                .unwrap_or_else(|| panic!("字族里缺少回退项 {key}：{list:?}"))
        }

        // 1) 普惠体和 Times 都没装：中文先退宋体，英文先退 Arial。
        let (dir, files) = fake_files(
            "missing_primary",
            &[
                "Songti.ttc",
                "Arial.ttf",
                "PingFang.ttc",
                "HelveticaNeue.ttc",
            ],
        );
        let defs = definitions_from_files(&files, &CodeFontSelection::default());
        let list = family(&defs, "markd-hb-ali-times");
        assert!(!list.iter().any(|k| k == "markd_heading_times"));
        assert!(!list.iter().any(|k| k == "markd_puhuiti_bold"));
        let arial = pos(&list, "markd_heading_arial");
        let song = pos(&list, "markd_heading_song");
        let pingfang = pos(&list, "markd_pingfang");
        assert!(arial < song && song < pingfang, "回退顺序不对：{list:?}");
        let _ = std::fs::remove_dir_all(dir);

        // 2) 全装：英文 Times → Arial → 系统英文字体；中文普惠体 → 宋体 → 系统中文字体。
        let (dir, files) = fake_files(
            "all_present",
            &[
                "AlibabaPuHuiTi-3-55-Regular.ttf",
                "AlibabaPuHuiTi-3-85-Bold.ttf",
                "Songti.ttc",
                "Times New Roman.ttf",
                "Arial.ttf",
                "PingFang.ttc",
                "HelveticaNeue.ttc",
            ],
        );
        let defs = definitions_from_files(&files, &CodeFontSelection::default());
        let list = family(&defs, "markd-hb-ali-times");
        let times = pos(&list, "markd_heading_times");
        let arial = pos(&list, "markd_heading_arial");
        let helv = pos(&list, "markd_heading_helv");
        let puhuiti = pos(&list, "markd_puhuiti_bold");
        let song = pos(&list, "markd_heading_song");
        let pingfang = pos(&list, "markd_pingfang");
        assert!(
            times < arial && arial < helv && helv < puhuiti && puhuiti < song && song < pingfang,
            "完整回退链顺序不对：{list:?}"
        );
        let regular = family(&defs, "markd-hr-ali-times");
        assert!(regular.iter().any(|k| k == "markd_puhuiti"));
        assert!(!regular.iter().any(|k| k == "markd_puhuiti_bold"));
        let _ = std::fs::remove_dir_all(dir);

        // 3) 连宋体/Arial 也没有：落到各平台最常见的系统字体，最后还有 egui 内置兜底。
        let (dir, files) = fake_files("only_common", &["PingFang.ttc", "HelveticaNeue.ttc"]);
        let defs = definitions_from_files(&files, &CodeFontSelection::default());
        let list = family(&defs, "markd-hb-ali-times");
        let helv = pos(&list, "markd_heading_helv");
        let pingfang = pos(&list, "markd_pingfang");
        assert!(helv < pingfang, "系统英文字体应在系统中文字体前：{list:?}");
        // 即使只跑 markd-core-font 单包测试（可能未启用 egui 内置默认字体），
        // 组合字族也绝不能为空，末尾至少还有 emoji / 图标兜底项。
        assert!(
            list.iter()
                .any(|k| k == "Ubuntu-Light" || k == "egui-icons" || k == "markd_emoji_color"),
            "最后应保留最终兜底字体项：{list:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 默认标题组合（中英文都是普惠体）：未安装普惠体时必须直接落到当前平台的系统默认字体，
    /// 不应先绕道宋体（macOS/Linux）或 Times New Roman。
    #[test]
    fn default_heading_family_falls_back_to_platform_system_fonts() {
        fn fake_files(tag: &str, names: &[&str]) -> (PathBuf, Vec<(usize, PathBuf)>) {
            let dir = std::env::temp_dir().join(format!(
                "markd_default_heading_{}_{}_{}",
                tag,
                std::process::id(),
                std::thread::current().name().unwrap_or("t")
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let files = names
                .iter()
                .map(|n| {
                    let path = dir.join(n);
                    std::fs::write(&path, b"fake-font").unwrap();
                    (0usize, path)
                })
                .collect();
            (dir, files)
        }
        fn list(defs: &egui::FontDefinitions, name: &str) -> Vec<String> {
            defs.families
                .get(&egui::FontFamily::Name(name.into()))
                .cloned()
                .unwrap_or_else(|| panic!("缺少标题字族 {name}"))
        }
        fn pos(list: &[String], key: &str) -> usize {
            list.iter()
                .position(|k| k == key)
                .unwrap_or_else(|| panic!("字族里缺少回退项 {key}：{list:?}"))
        }

        // 机器上有宋体/Arial 等干扰项，同时装有平台默认字体；未安装普惠体。
        let (dir, files) = fake_files(
            "platform",
            &[
                "Songti.ttc",
                "Arial.ttf",
                "AlibabaPuHuiTi-2-55-Regular.ttf",
                "PingFang.ttc",
                "HelveticaNeue.ttc",
                "msyh.ttc",
                "segoeui.ttf",
                "NotoSansCJK-Regular.ttc",
                "DejaVuSans.ttf",
            ],
        );
        let defs = definitions_from_files(&files, &CodeFontSelection::default());
        let bold = list(&defs, "markd-hb-ali-ali");
        let regular = list(&defs, "markd-hr-ali-ali");
        assert!(!bold.iter().any(|k| k == "markd_puhuiti_bold"));
        assert!(!regular.iter().any(|k| k == "markd_puhuiti"));

        #[cfg(target_os = "macos")]
        {
            assert_eq!(
                bold[0], "markd_heading_helv",
                "macOS 应先落系统西文字体：{bold:?}"
            );
            assert!(pos(&bold, "markd_heading_helv") < pos(&bold, "markd_pingfang"));
            assert!(
                !bold.iter().any(|k| k == "markd_heading_song"),
                "不应绕道宋体：{bold:?}"
            );
        }
        #[cfg(target_os = "windows")]
        {
            assert_eq!(
                bold[0], "markd_fallback_segoe",
                "Windows 应先落 Segoe UI：{bold:?}"
            );
            assert!(pos(&bold, "markd_fallback_segoe") < pos(&bold, "markd_yahei"));
            assert!(
                !bold.iter().any(|k| k == "markd_heading_song"),
                "不应绕道宋体：{bold:?}"
            );
        }
        #[cfg(target_os = "linux")]
        {
            assert_eq!(
                bold[0], "markd_fallback_dejavu",
                "Linux 应先落 DejaVu Sans：{bold:?}"
            );
            assert!(pos(&bold, "markd_fallback_dejavu") < pos(&bold, "markd_noto_sans_sc"));
            assert!(
                !bold.iter().any(|k| k == "markd_heading_song"),
                "不应绕道宋体：{bold:?}"
            );
        }
        let _ = std::fs::remove_dir_all(dir);

        // 安装普惠体后，默认标题字族仍以普惠体开头。
        let (dir, files) = fake_files(
            "with_ali",
            &[
                "AlibabaPuHuiTi-3-55-Regular.ttf",
                "AlibabaPuHuiTi-3-85-Bold.ttf",
                "PingFang.ttc",
                "HelveticaNeue.ttc",
            ],
        );
        let defs = definitions_from_files(&files, &CodeFontSelection::default());
        let bold = list(&defs, "markd-hb-ali-ali");
        assert_eq!(bold[0], "markd_puhuiti_bold");
        let regular = list(&defs, "markd-hr-ali-ali");
        assert_eq!(regular[0], "markd_puhuiti");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 未安装普惠体时，全部 112 个标题组合字族都必须带上系统中文回退，
    /// 否则普通段落（`markd-hr-ali-ali`）里的中文会整段变成缺字方框。
    #[test]
    fn all_heading_families_keep_cjk_fallback_without_puhuiti() {
        let dir = std::env::temp_dir().join(format!(
            "markd_heading_fonts_no_ali_{}_{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("t")
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<(usize, PathBuf)> = ["Songti.ttc", "PingFang.ttc", "HelveticaNeue.ttc"]
            .iter()
            .map(|n| {
                let path = dir.join(n);
                std::fs::write(&path, b"fake-font").unwrap();
                (0usize, path)
            })
            .collect();
        let defs = definitions_from_files(&files, &CodeFontSelection::default());
        assert!(!defs.font_data.contains_key("markd_puhuiti"));

        let mut checked = 0;
        for (family, list) in &defs.families {
            let egui::FontFamily::Name(name) = family else {
                continue;
            };
            if !name.starts_with("markd-h") {
                continue;
            }
            checked += 1;
            assert!(
                list.iter()
                    .any(|k| k == "markd_pingfang" || k == "cjk_fallback"),
                "{name} 缺少系统中文回退：{list:?}"
            );
        }
        assert_eq!(checked, 112, "应覆盖 7 中文字体 × 8 英文字体 × 2 字重");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 真实字体环境下，每个标题组合字族都能覆盖常用中文与拉丁字符。
    /// 机器上没有任何中文字体时跳过（CI 精简容器），有中文字体则必须全部可用。
    #[test]
    fn heading_families_render_common_chinese_with_real_fonts() {
        let defs = definitions();
        let has_cjk = [
            "markd_puhuiti",
            "markd_pingfang",
            "markd_noto_sans_sc",
            "markd_yahei",
            "cjk_fallback",
        ]
        .iter()
        .any(|k| defs.font_data.contains_key(*k));
        if !has_cjk {
            return;
        }
        let names: Vec<String> = defs
            .families
            .keys()
            .filter_map(|f| match f {
                egui::FontFamily::Name(n) if n.starts_with("markd-h") => Some(n.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(names.len(), 112);
        let ctx = egui::Context::default();
        ctx.set_fonts(defs);
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        for name in names {
            let id = egui::FontId::new(15.5, egui::FontFamily::Name(name.clone().into()));
            let ok = ctx.fonts_mut(|f| {
                f.has_glyphs(&id, "结实的垃圾袋理解啊 hklasjhdklsajdlk 你好中文，。")
            });
            assert!(ok, "{name} 缺字，中文/拉丁字符未全部命中字形");
        }
    }

    /// 普惠体查找必须锁定 3.0：同时装了 2.0 时不能按字母序误选旧版。
    #[test]
    fn puhuiti_lookup_only_accepts_version_3() {
        let dir = std::env::temp_dir().join(format!("markd_font_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let v2 = dir.join("AlibabaPuHuiTi-2-55-Regular.ttf");
        let v3 = dir.join("AlibabaPuHuiTi-3-55-Regular.ttf");
        std::fs::write(&v2, b"v2-font").unwrap();
        std::fs::write(&v3, b"v3-font").unwrap();

        let files = vec![(0usize, v2), (0usize, v3)];
        let got = find_puhuiti_weight(&files, &["55-regular", "regular"]).unwrap();
        assert_eq!(got, b"v3-font", "应选中普惠体 3.0 而不是 2.0");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
