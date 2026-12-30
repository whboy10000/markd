//! Author: aurelianus <aurelianus@126.com>

//! 字体的按需下载：阿里巴巴普惠体 3.0 + 开源字体库。
//!
//! 这些字体**都不随安装包分发**：普惠体的官方授权只覆盖「下载、安装、使用」，
//! 把 TTF 打进安装包对外分发接近转授权，需要书面许可；字体库里的开源字体虽然
//! 允许打包，但统一走按需下载可以让安装包体积不随字体数量线性膨胀。
//! 首次需要时从公共 CDN 拉到本地缓存目录 `~/.markd/fonts/`，校验通过后由
//! [`crate::fonts::install`] 重新扫描注册——对用户而言就是「自行下载安装」。
//!
//! 下载是**阻塞式**的，必须在后台线程里调用（参考 `markd-core-media` 的附件下载）：
//! 网络请求不能占用 egui 的 UI 线程。
//!
//! 落盘目录就是 [`crate::fonts`] 扫描顺序里的第一项 `~/.markd/fonts/`。
//! 普惠体保持官方命名（`AlibabaPuHuiTi-3-55-Regular.ttf`），这样
//! `find_puhuiti_weight` 的「只认 3.x」关键字匹配能直接命中；
//! 字体库条目则由 [`crate::fonts`] 按**精确文件名**定位，不走关键字匹配
//! （像 `Inter` 这种短名字做关键字会误命中一堆无关字体）。

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// 一个可下载的字体文件：固定 URL + 固定 SHA-256。
///
/// SHA-256 是**完整性校验**的唯一依据：CDN 不可信、链路可能被劫持，
/// 校验不过一律丢弃，绝不注册进 egui。
pub struct RemoteFont {
    /// 落盘文件名。
    pub file_name: &'static str,
    /// 完整下载地址。版本号写死，不使用 `@latest`——CDN 上游随时可能换内容。
    pub url: &'static str,
    /// 期望的 SHA-256（小写十六进制）。
    pub sha256: &'static str,
    /// 期望字节数。下载前先比对 `Content-Length`，明显不符就直接失败，省流量。
    pub size: u64,
}

/// 字体库条目的用途：决定它注册进标题组合字族的中文侧还是英文侧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// 中文正文 / 标题字体。
    Cjk,
    /// 英文 / 西文字体。
    Latin,
}

/// 字体库里的一个可下载字体。
pub struct FontEntry {
    /// 稳定 id。
    pub id: &'static str,
    /// 下拉与字体库页里显示的名字，必须与 `markd-core-theme` 的字体下拉项一致。
    pub display: &'static str,
    /// 许可协议，展示在字体库页。
    pub license: &'static str,
    /// 用途（中文 / 英文）。
    pub role: Role,
    /// 标题组合字族名里用的 slug，必须与 `markd-core-theme` 的 slug 函数一致。
    pub slug: &'static str,
    /// 注册进 egui 的字体键。已存在的键（如正文链 / 代码链里的）会被复用，
    /// 避免同一份 16 MB 字体被注册两次。
    pub font_key: &'static str,
    /// 需要下载的文件（当前每个条目只有一个 Regular）。
    pub files: &'static [RemoteFont],
}

/// 阿里巴巴普惠体 3.0：只下正文与粗体用到的两个字重。
///
/// 55 Regular 约 8.1 MB、85 Bold 约 8.0 MB，合计约 16 MB。
/// 其余字重（35/45/65/75/95/105/115/RegularL3）当前代码路径用不到，不下载。
pub const PUHUITI_3: &[RemoteFont] = &[
    RemoteFont {
        file_name: "AlibabaPuHuiTi-3-55-Regular.ttf",
        url: "https://cdn.jsdelivr.net/npm/@fontpkg/alibaba-pu-hui-ti-3-0@3.1.2/AlibabaPuHuiTi-3-55-Regular.ttf",
        sha256: "be33bc8d45ced30fa5c542f6f056565baf85003d4e079522110d76016f8a04e2",
        size: 8_532_824,
    },
    RemoteFont {
        file_name: "AlibabaPuHuiTi-3-85-Bold.ttf",
        url: "https://cdn.jsdelivr.net/npm/@fontpkg/alibaba-pu-hui-ti-3-0@3.1.2/AlibabaPuHuiTi-3-85-Bold.ttf",
        sha256: "d50f483fd8d9f95f9edbecdc199aee5fa9ddc5db8027f0d80334c3f502af61c8",
        size: 8_371_268,
    },
];

/// 开源字体库：用户点「下载」后按需拉取。
///
/// 全部来自 jsDelivr 的 npm 镜像——国内有节点，且版本号固定。
/// **不要**改成 `@latest`：上游换内容会让写死的 SHA-256 校验失败。
///
/// 只下 Regular：粗体走标题组合字族的回退链，不额外下载。
pub const CATALOG: &[FontEntry] = &[
    FontEntry {
        id: "source-han-sans-sc",
        display: "思源黑体",
        license: "SIL OFL 1.1",
        role: Role::Cjk,
        slug: "shs",
        font_key: "markd_dl_source_han_sans_sc",
        files: &[RemoteFont {
            file_name: "SourceHanSansSC-Regular.otf",
            url: "https://cdn.jsdelivr.net/npm/@fontpkg/source-han-sans-sc@2.5.3/SourceHanSansSC-Regular.otf",
            sha256: "f30df21e628fa1a05ae033b84f9a14169ba714fa6015137e7a6a36b7a2ef8543",
            size: 16_529_732,
        }],
    },
    FontEntry {
        id: "noto-sans-cjk-sc",
        display: "Noto Sans SC",
        license: "SIL OFL 1.1",
        role: Role::Cjk,
        slug: "nsc",
        // 复用正文链里的键：下载的文件本来就会被正文链的关键字匹配扫到，
        // 复用后不会为了标题字族再注册一份 16 MB 的副本。
        font_key: "markd_noto_sans_sc",
        files: &[RemoteFont {
            file_name: "NotoSansCJKsc-Regular.otf",
            url: "https://cdn.jsdelivr.net/npm/@fontpkg/noto-sans-cjk-sc@2.4.0/NotoSansCJKsc-Regular.otf",
            sha256: "2c76254f6fc379fddfce0a7e84fb5385bb135d3e399294f6eeb6680d0365b74b",
            size: 16_437_364,
        }],
    },
    FontEntry {
        id: "inter",
        display: "Inter",
        license: "SIL OFL 1.1",
        role: Role::Latin,
        slug: "inter",
        font_key: "markd_dl_inter",
        files: &[RemoteFont {
            file_name: "Inter.ttf",
            url: "https://cdn.jsdelivr.net/npm/typeface-inter@3.18.1/Inter%20Variable/Inter.ttf",
            sha256: "6aa6e01e5b9b75b5af9bd7b9f96e8e9b778354f66af819afee64defb0b7eac5b",
            size: 805_068,
        }],
    },
    FontEntry {
        id: "fira-code",
        display: "Fira Code",
        license: "SIL OFL 1.1",
        role: Role::Latin,
        slug: "firacode",
        // 复用代码链里的键，理由同 Noto Sans SC。
        font_key: "markd_fira_code",
        files: &[RemoteFont {
            file_name: "FiraCode-Regular.ttf",
            url: "https://cdn.jsdelivr.net/npm/firacode@6.2.0/distr/ttf/FiraCode-Regular.ttf",
            sha256: "5992ab9640e2df491b2f609467b1de60e8bc39b2c28db184342a0592d98f6117",
            size: 289_624,
        }],
    },
];

/// 单个文件的下载上限。清单里最大的文件是思源黑体 16.5 MB，
/// 留一半余量防止异常响应把磁盘写满。
const MAX_DOWNLOAD_BYTES: u64 = 24 << 20;

/// 全局超时。16 MB 的文件在慢网下也要能下完，不设太短。
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

/// 单个文件的最大尝试次数。连接被重置、读到一半断流这类抖动重试一次多半就好了。
const MAX_ATTEMPTS: u32 = 3;

/// 第 2、3 次尝试前的等待（指数退避）。数组长度必须是 `MAX_ATTEMPTS - 1`。
const RETRY_BACKOFF: [std::time::Duration; 2] = [
    std::time::Duration::from_secs(1),
    std::time::Duration::from_secs(3),
];

/// 字体缓存目录：`~/.markd/fonts/`。
///
/// 与 [`crate::fonts`] 的扫描顺序第一项保持一致——下载完无需额外配置，
/// 下一次 [`crate::fonts::install`] 就会扫到。
pub fn cache_dir() -> PathBuf {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".markd").join("fonts")
}

/// 某个字体文件是否已经完整落盘（存在且大小与 SHA-256 都对得上）。
///
/// 大小对不上基本就是上次下载中断的残骸，直接当作未安装处理。
/// 完整校验要读整个文件（最大 16.5 MB），只在决定是否下载时调用。
pub fn is_installed(font: &RemoteFont) -> bool {
    let path = cache_dir().join(font.file_name);
    let Ok(meta) = std::fs::metadata(&path) else {
        return false;
    };
    if meta.len() != font.size {
        return false;
    }
    std::fs::read(&path)
        .map(|bytes| sha256_hex(&bytes) == font.sha256)
        .unwrap_or(false)
}

/// 只比对文件大小、不算 SHA-256 的快速判定。
///
/// 设置页每帧都要知道每个条目装没装，不能为此读 16 MB 字体。
/// 落盘路径只经过 [`download_one`]，它写完必然校验通过才 rename，
/// 所以「大小对得上」实际上就等于「已装好」；真要严格校验用 [`is_installed`]。
pub fn looks_installed(font: &RemoteFont) -> bool {
    std::fs::metadata(cache_dir().join(font.file_name))
        .map(|m| m.len() == font.size)
        .unwrap_or(false)
}

/// JetBrains Mono：代码块 / 代码组 / 行内代码的英文字体。
///
/// Regular 供正文代码，Bold 供语法高亮关键字（`markd-code-bold` 具名字族）。
/// 两个都是静态字重，`wght` 轴对它们无效，所以必须分开下。
pub const JETBRAINS_MONO: &[RemoteFont] = &[
    RemoteFont {
        file_name: "JetBrainsMono-Regular.ttf",
        url: "https://cdn.jsdelivr.net/gh/JetBrains/JetBrainsMono@v2.304/fonts/ttf/JetBrainsMono-Regular.ttf",
        sha256: "a0bf60ef0f83c5ed4d7a75d45838548b1f6873372dfac88f71804491898d138f",
        size: 273_900,
    },
    RemoteFont {
        file_name: "JetBrainsMono-Bold.ttf",
        url: "https://cdn.jsdelivr.net/gh/JetBrains/JetBrainsMono@v2.304/fonts/ttf/JetBrainsMono-Bold.ttf",
        sha256: "5590990c82e097397517f275f430af4546e1c45cff408bde4255dad142479dcb",
        size: 277_828,
    },
];

/// 核心字体：启动时发现缺失就在后台自动下载，不等用户去点。
///
/// 都是界面默认就要用的字体（正文中文 / 代码英文），缺了会明显掉观感，
/// 所以不像 [`CATALOG`] 那样等用户主动触发。
pub struct CoreFont {
    /// 字体库页与下载状态里显示的名字。
    pub display: &'static str,
    /// 许可协议，展示在字体库页。
    pub license: &'static str,
    pub files: &'static [RemoteFont],
}

pub const CORE_FONTS: &[CoreFont] = &[
    CoreFont {
        display: "阿里巴巴普惠体 3.0",
        license: "阿里巴巴普惠体法律声明",
        files: PUHUITI_3,
    },
    CoreFont {
        display: "JetBrains Mono",
        license: "SIL OFL 1.1",
        files: JETBRAINS_MONO,
    },
];

/// 核心字体是否已装好（快速判定，供设置页每帧轮询）。
pub fn core_looks_installed(core: &CoreFont) -> bool {
    core.files.iter().all(looks_installed)
}

/// 核心字体占用的磁盘空间（字节）。
pub fn core_size(core: &CoreFont) -> u64 {
    core.files.iter().map(|f| f.size).sum()
}

/// 核心字体是否都已就位。
pub fn all_installed() -> bool {
    CORE_FONTS.iter().all(|c| c.files.iter().all(is_installed))
}

/// 字体库条目是否已装好（所有文件都在）。
pub fn entry_installed(entry: &FontEntry) -> bool {
    entry.files.iter().all(is_installed)
}

/// 字体库条目的快速判定：只看文件大小，供设置页每帧轮询。
pub fn entry_looks_installed(entry: &FontEntry) -> bool {
    entry.files.iter().all(looks_installed)
}

/// 条目占用的磁盘空间（字节），用于字体库页展示。
pub fn entry_size(entry: &FontEntry) -> u64 {
    entry.files.iter().map(|f| f.size).sum()
}

/// 按 id 查字体库条目。
pub fn entry_by_id(id: &str) -> Option<&'static FontEntry> {
    CATALOG.iter().find(|e| e.id == id)
}

/// 下载进度：`(第几个文件, 已下载字节, 该文件总字节)`。
pub type Progress<'a> = &'a mut dyn FnMut(usize, u64, u64);

/// 后台下载的实时状态，供设置页轮询展示。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// 是否有后台线程正在下载。
    pub running: bool,
    /// 正在下载的字体显示名；空闲时为 `None`。
    pub label: Option<&'static str>,
    /// 当前正在下第几个文件。
    pub file_index: usize,
    /// 当前文件已下载字节。
    pub done: u64,
    /// 当前文件总字节。
    pub total: u64,
    /// 最近一次失败原因；成功后清空。
    pub last_error: Option<String>,
}

static STATUS: std::sync::Mutex<Status> = std::sync::Mutex::new(Status {
    running: false,
    label: None,
    file_index: 0,
    done: 0,
    total: 0,
    last_error: None,
});

/// 当前下载状态快照。
pub fn status() -> Status {
    STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_status(f: impl FnOnce(&mut Status)) {
    let mut s = STATUS.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut s);
}

/// 抢占下载权：同一时刻只允许一个下载任务。
fn acquire(label: &'static str) -> bool {
    let mut s = STATUS.lock().unwrap_or_else(|e| e.into_inner());
    if s.running {
        return false;
    }
    *s = Status {
        running: true,
        label: Some(label),
        ..Status::default()
    };
    true
}

fn finish(result: &Result<(), String>) {
    match result {
        Ok(()) => set_status(|s| *s = Status::default()),
        Err(e) => set_status(|s| {
            s.running = false;
            s.done = 0;
            s.total = 0;
            s.last_error = Some(e.clone());
        }),
    }
}

/// 下载普惠体缺失的字重，成功后重新注册进 egui。
///
/// **阻塞**：必须在后台线程调用。启动时用它静默补齐核心字体。
pub fn download_and_install(ctx: &egui::Context, progress: Progress) -> Result<(), String> {
    let Some(first) = CORE_FONTS.first() else {
        return Ok(());
    };
    if !acquire(first.display) {
        return Err("已有下载任务在进行中".to_string());
    }
    let mut result = Ok(());
    for core in CORE_FONTS {
        // 状态里的 label 要跟着当前这个核心字体走，设置页据此判断哪一行在转圈。
        set_status(|s| {
            s.label = Some(core.display);
            s.file_index = 0;
            s.done = 0;
            s.total = 0;
        });
        let todo: Vec<&'static RemoteFont> =
            core.files.iter().filter(|f| !is_installed(f)).collect();
        let mut wrapped = |index: usize, done: u64, total: u64| {
            set_status(|s| {
                s.file_index = index;
                s.done = done;
                s.total = total;
            });
            progress(index, done, total);
        };
        if let Err(e) = download_files(&todo, &mut wrapped) {
            result = Err(e);
            break;
        }
    }
    if result.is_ok() {
        // 重新扫盘注册：新落盘的字体进正文链、代码链与全部标题组合字族。
        crate::fonts::install(ctx);
    }
    finish(&result);
    result
}

/// 下载字体库里的一个条目，成功后重新注册进 egui。
///
/// **阻塞**：必须在后台线程调用。设置页的「下载」按钮用它。
pub fn download_entry_and_install(
    ctx: &egui::Context,
    entry: &'static FontEntry,
    progress: Progress,
) -> Result<(), String> {
    if !acquire(entry.display) {
        return Err("已有下载任务在进行中".to_string());
    }
    let todo: Vec<&'static RemoteFont> = entry.files.iter().filter(|f| !is_installed(f)).collect();
    let result = {
        let mut wrapped = |index: usize, done: u64, total: u64| {
            set_status(|s| {
                s.file_index = index;
                s.done = done;
                s.total = total;
            });
            progress(index, done, total);
        };
        download_files(&todo, &mut wrapped)
    };
    if result.is_ok() {
        crate::fonts::install(ctx);
    }
    finish(&result);
    result
}

/// 把给定清单里的字体文件全部下载到缓存目录（不负责注册进 egui）。
fn download_files(files: &[&'static RemoteFont], progress: Progress) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let dir = cache_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建字体目录失败：{e}"))?;
    for (i, font) in files.iter().enumerate() {
        download_one(font, &dir, i, progress)?;
    }
    Ok(())
}

fn download_one(
    font: &RemoteFont,
    dir: &Path,
    index: usize,
    progress: Progress,
) -> Result<(), String> {
    let dest = dir.join(font.file_name);
    let tmp = dir.join(format!("{}.part", font.file_name));

    // 网络抖动（连接被重置、读到一半断流）很常见，尤其是走代理或跨境链路时，
    // 所以整个「请求 + 写盘 + 校验」重试几轮，而不是一次失败就放弃。
    let mut last_err = String::new();
    for attempt in 1..=MAX_ATTEMPTS {
        if attempt > 1 {
            std::thread::sleep(RETRY_BACKOFF[(attempt - 2) as usize]);
        }
        let _ = std::fs::remove_file(&tmp);
        match download_once(font, &tmp, index, progress) {
            Ok(()) => {
                std::fs::rename(&tmp, &dest).map_err(|e| {
                    let _ = std::fs::remove_file(&tmp);
                    format!("落盘 {} 失败：{e}", font.file_name)
                })?;
                return Ok(());
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                last_err = e;
            }
        }
    }
    Err(format!(
        "{}（已重试 {MAX_ATTEMPTS} 次）。请检查网络或系统代理后到「设置 → 字体库」重试。",
        last_err
    ))
}

/// 单次下载尝试：发请求、写临时文件、校验 SHA-256。失败时临时文件由调用方清掉。
fn download_once(
    font: &RemoteFont,
    tmp: &Path,
    index: usize,
    progress: Progress,
) -> Result<(), String> {
    let agent = build_agent();
    let mut resp = agent
        .get(font.url)
        .header("User-Agent", "markd/1.0 (font download)")
        .call()
        .map_err(|e| format!("下载 {} 失败：{e}", font.file_name))?;
    if !resp.status().is_success() {
        return Err(format!(
            "下载 {} 失败：HTTP {}",
            font.file_name,
            resp.status().as_u16()
        ));
    }

    // Content-Length 与期望值明显不符时提前失败，避免下完才发现拿错了文件。
    if let Some(len) = resp.headers().get("content-length")
        && let Ok(len) = len.to_str().unwrap_or("").parse::<u64>()
        && len != font.size
    {
        return Err(format!(
            "{} 大小不符：期望 {} 字节，CDN 返回 {len} 字节",
            font.file_name, font.size
        ));
    }

    let mut reader = resp.body_mut().as_reader();
    let digest = write_and_hash(&mut reader, tmp, font.size, |done| {
        progress(index, done, font.size);
    })
    .map_err(|e| format!("写入 {} 失败：{e}", font.file_name))?;

    if digest != font.sha256 {
        return Err(format!(
            "{} 校验失败：SHA-256 为 {digest}，期望 {}。文件已丢弃。",
            font.file_name, font.sha256
        ));
    }
    Ok(())
}

/// 构造 HTTP 客户端。
///
/// ureq 的默认配置只从环境变量（`ALL_PROXY` / `HTTPS_PROXY`）读代理，而 macOS 从
/// Dock / Finder 启动的 GUI 应用拿不到 shell 环境变量，ureq 也不读「系统设置 → 网络 →
/// 代理」。国内直连 jsDelivr 经常被重置连接（`Connection reset by peer`），
/// 所以这里在环境变量没设代理时显式读一次系统代理。
fn build_agent() -> ureq::Agent {
    let mut builder = markd_core_net::dual_stack_builder!().timeout_global(Some(TIMEOUT));
    if ureq::Proxy::try_from_env().is_none()
        && let Some(uri) = system_proxy_uri()
        && let Ok(proxy) = ureq::Proxy::new(&uri)
    {
        builder = builder.proxy(Some(proxy));
    }
    builder.build().into()
}

/// 系统代理 URI（`http://host:port`）。
///
/// macOS 走 `scutil --proxy`（系统自带，无额外依赖）；其余平台返回 `None`，
/// 沿用 ureq 的环境变量行为。只认静态 HTTP/HTTPS 代理：PAC 自动配置需要执行
/// 脚本、SOCKS 需要额外 feature，这里都不处理。
#[cfg(target_os = "macos")]
fn system_proxy_uri() -> Option<String> {
    let out = std::process::Command::new("/usr/sbin/scutil")
        .arg("--proxy")
        .output()
        .ok()?;
    parse_scutil_proxy(&String::from_utf8_lossy(&out.stdout))
}

/// 解析 `scutil --proxy` 的输出，取静态 HTTP/HTTPS 代理。
///
/// 纯函数，便于用构造的输出做单测，不依赖本机代理设置。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_scutil_proxy(text: &str) -> Option<String> {
    let field = |key: &str| -> Option<String> {
        text.lines().find_map(|line| {
            let rest = line.trim().strip_prefix(key)?.trim_start();
            let value = rest.strip_prefix(':')?.trim();
            (!value.is_empty()).then(|| value.to_string())
        })
    };
    let pick = |enable: &str, host: &str, port: &str| -> Option<String> {
        if field(enable).as_deref() != Some("1") {
            return None;
        }
        Some(format!("http://{}:{}", field(host)?, field(port)?))
    };
    // HTTPS 走 CONNECT，优先用它；没单独配就退回 HTTP 代理。
    pick("HTTPSEnable", "HTTPSProxy", "HTTPSPort")
        .or_else(|| pick("HTTPEnable", "HTTPProxy", "HTTPPort"))
}

#[cfg(not(target_os = "macos"))]
fn system_proxy_uri() -> Option<String> {
    None
}

/// 边写临时文件边算 SHA-256，返回十六进制摘要。
fn write_and_hash(
    reader: &mut dyn Read,
    tmp: &Path,
    expect: u64,
    mut on_progress: impl FnMut(u64),
) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};

    let mut file = std::fs::File::create(tmp)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    on_progress(0);
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > MAX_DOWNLOAD_BYTES {
            return Err(std::io::Error::other(format!(
                "响应超过上限 {MAX_DOWNLOAD_BYTES} 字节"
            )));
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
        on_progress(total);
    }
    if total != expect {
        return Err(std::io::Error::other(format!(
            "下载不完整：{total} / {expect} 字节"
        )));
    }
    file.flush()?;
    Ok(hex(&hasher.finalize()))
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_fonts() -> Vec<&'static RemoteFont> {
        CORE_FONTS
            .iter()
            .flat_map(|c| c.files.iter())
            .chain(CATALOG.iter().flat_map(|e| e.files.iter()))
            .collect()
    }

    /// 清单里的 SHA-256 必须是 64 位小写十六进制，且 URL 固定版本号。
    #[test]
    fn manifest_entries_are_well_formed() {
        for font in all_fonts() {
            assert_eq!(
                font.sha256.len(),
                64,
                "{} 的 SHA-256 长度不对",
                font.file_name
            );
            assert!(
                font.sha256
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
                "{} 的 SHA-256 必须是小写十六进制",
                font.file_name
            );
            assert!(
                font.url.starts_with("https://"),
                "{} 必须走 HTTPS",
                font.file_name
            );
            assert!(
                !font.url.contains("@latest"),
                "{} 不允许用 @latest：上游换内容会导致校验失败",
                font.file_name
            );
            assert!(
                font.size > 0 && font.size <= MAX_DOWNLOAD_BYTES,
                "{} 的大小超出下载上限",
                font.file_name
            );
        }
    }

    /// 普惠体文件名归一化后必须能被 `find_puhuiti_weight` 的关键字命中。
    #[test]
    fn puhuiti_file_names_match_lookup_keywords() {
        for font in PUHUITI_3 {
            let norm: String = font
                .file_name
                .to_lowercase()
                .chars()
                .filter(|c| !matches!(c, ' ' | '-' | '_'))
                .collect();
            assert!(
                norm.contains("alibabapuhuiti3"),
                "{} 归一化后不含 alibabapuhuiti3：{norm}",
                font.file_name
            );
            assert!(
                norm.contains("55regular") || norm.contains("85bold"),
                "{} 归一化后不含字重关键字：{norm}",
                font.file_name
            );
        }
    }

    /// 字体库条目的 id / slug / 字体键必须唯一，且文件名互不冲突。
    #[test]
    fn catalog_entries_are_unique() {
        let mut ids = std::collections::HashSet::new();
        let mut slugs = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for e in CATALOG {
            assert!(ids.insert(e.id), "id 重复：{}", e.id);
            assert!(slugs.insert(e.slug), "slug 重复：{}", e.slug);
            assert!(!e.files.is_empty(), "{} 没有文件", e.id);
            for f in e.files {
                assert!(names.insert(f.file_name), "文件名冲突：{}", f.file_name);
            }
        }
    }

    #[test]
    fn cache_dir_is_the_first_scanned_font_dir() {
        let dir = cache_dir();
        assert!(dir.ends_with(std::path::Path::new(".markd").join("fonts")));
    }

    #[test]
    fn hex_encodes_lowercase() {
        assert_eq!(hex(&[0x00, 0x0f, 0xff]), "000fff");
    }

    /// 边写边算的摘要必须与标准 SHA-256 一致（"abc" 的官方测试向量）。
    #[test]
    fn write_and_hash_matches_known_sha256_vector() {
        let dir = std::env::temp_dir().join(format!("markd_font_dl_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tmp = dir.join("vector.bin");
        let mut input = std::io::Cursor::new(b"abc".to_vec());
        let digest = write_and_hash(&mut input, &tmp, 3, |_| {}).unwrap();
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(std::fs::read(&tmp).unwrap(), b"abc");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 字节数与期望不符（下载被截断）必须报错，不能把残缺文件当成功。
    #[test]
    fn write_and_hash_rejects_truncated_body() {
        let dir = std::env::temp_dir().join(format!("markd_font_dl_trunc_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tmp = dir.join("trunc.bin");
        let mut input = std::io::Cursor::new(b"abc".to_vec());
        let err = write_and_hash(&mut input, &tmp, 100, |_| {}).unwrap_err();
        assert!(err.to_string().contains("下载不完整"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `scutil --proxy` 解析：优先 HTTPS 代理，没配就退回 HTTP，全没开则不返回。
    #[test]
    fn parses_scutil_proxy_output() {
        let https = "\
<dictionary> {
  ExceptionsList : <array> {
    0 : 127.0.0.1
  }
  HTTPEnable : 1
  HTTPPort : 7897
  HTTPProxy : 127.0.0.1
  HTTPSEnable : 1
  HTTPSPort : 7897
  HTTPSProxy : 127.0.0.1
  SOCKSEnable : 1
  SOCKSPort : 7897
}
";
        assert_eq!(
            parse_scutil_proxy(https).as_deref(),
            Some("http://127.0.0.1:7897")
        );

        let http_only = "\
  HTTPEnable : 1
  HTTPPort : 8080
  HTTPProxy : 10.0.0.1
  HTTPSEnable : 0
";
        assert_eq!(
            parse_scutil_proxy(http_only).as_deref(),
            Some("http://10.0.0.1:8080")
        );

        // 全没开（或者只开了 SOCKS / PAC）时不返回，交给 ureq 走直连或环境变量。
        let off = "\
  HTTPEnable : 0
  HTTPSEnable : 0
  SOCKSEnable : 1
  SOCKSPort : 7897
  ProxyAutoConfigEnable : 1
";
        assert_eq!(parse_scutil_proxy(off), None);

        // 字段缺失（没有 Port）也不能 panic 或拼出半个 URI。
        let broken = "\
  HTTPSEnable : 1
  HTTPSProxy : 127.0.0.1
";
        assert_eq!(parse_scutil_proxy(broken), None);
    }

    /// 清单里的字体在本机缓存目录不存在时必须判为未安装（不联网、不读盘内容）。
    #[test]
    fn unknown_font_is_not_installed() {
        const BOGUS: RemoteFont = RemoteFont {
            file_name: "MarkdDoesNotExist-Regular.ttf",
            url: "https://example.invalid/x.ttf",
            sha256: "0000000000000000000000000000000000000000000000000000000000000000",
            size: 123,
        };
        assert!(!is_installed(&BOGUS));
    }

    /// 真实联网下载 + 校验 + 落盘 + 重新注册的端到端验证。
    ///
    /// 默认 `#[ignore]`：会拉 16 MB，且依赖 CDN 可达，不适合放进常规测试。
    /// 手动验证：`HOME=$(mktemp -d) cargo test -p markd-core-font -- --ignored`
    #[test]
    #[ignore = "需要联网并下载约 16 MB"]
    fn downloads_and_verifies_puhuiti_from_cdn() {
        let ctx = egui::Context::default();
        let mut noop = |_: usize, _: u64, _: u64| {};
        download_and_install(&ctx, &mut noop).expect("下载应当成功");

        for font in PUHUITI_3 {
            let path = cache_dir().join(font.file_name);
            assert!(path.exists(), "{} 没有落盘", font.file_name);
            assert_eq!(
                std::fs::metadata(&path).unwrap().len(),
                font.size,
                "{} 大小不符",
                font.file_name
            );
            assert!(is_installed(font), "{} 校验未通过", font.file_name);
        }
        assert!(all_installed());
        // 重新注册后正文链里必须真的用上了普惠体。
        assert!(crate::fonts::puhuiti_available());

        // 全部就位后再调一次应当直接成功且不重新下载。
        download_and_install(&ctx, &mut noop).expect("已安装时应当直接成功");
    }

    /// 字体库条目真实下载 + 校验 + 落盘 + 注册的端到端验证。
    ///
    /// 手动验证：`HOME=$(mktemp -d) cargo test -p markd-core-font -- --ignored`
    #[test]
    #[ignore = "需要联网并下载约 34 MB"]
    fn downloads_and_registers_catalog_entries() {
        let ctx = egui::Context::default();
        let mut noop = |_: usize, _: u64, _: u64| {};
        for entry in CATALOG {
            assert!(!entry_installed(entry), "{} 初始应当未安装", entry.id);
            download_entry_and_install(&ctx, entry, &mut noop)
                .unwrap_or_else(|e| panic!("{} 下载失败：{e}", entry.id));
            assert!(entry_installed(entry), "{} 下载后应当已安装", entry.id);
            for f in entry.files {
                let path = cache_dir().join(f.file_name);
                assert_eq!(
                    std::fs::metadata(&path).unwrap().len(),
                    f.size,
                    "{} 大小不符",
                    f.file_name
                );
            }
        }
    }
}
