//! PDF 排版引擎的运行时检测与 Typst 一键安装。
//!
//! Pandoc 只负责 Markdown → 中间格式（Typst / LaTeX / HTML）的语义转换，
//! 真正把中间格式排成 PDF 的是外部引擎。默认优先级：
//! **Typst > XeLaTeX > WeasyPrint**（Typst 中文开箱即用、安装体积最小）。
//!
//! 关键不变量：
//! 1. 检测走「`--version` 真跑一次」，不只看文件是否存在；
//! 2. 一键安装只写用户目录（不碰系统目录、不触发 UAC），装完立刻复验；
//! 3. 下载包按官方发布页固定版本的 SHA-256 校验，失败一律丢弃；
//! 4. 配置里记住可执行文件的**绝对路径**，导出时用 `--pdf-engine=<绝对路径>`
//!    显式传给 pandoc，避开「装好了但 PATH 没刷新」的经典坑。
//!
//! 本模块全部是阻塞式操作，必须在后台线程调用，不能占用 egui 的 UI 线程。

use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{BufReader, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// 主动取消安装时不该被当成失败弹给用户。
pub const INSTALL_CANCELLED: &str = "安装已取消";

/// 固定的 Typst 版本。锁定版本 + 锁定 SHA-256，避免 `@latest` 上游变更导致校验失败。
pub const TYPST_VERSION: &str = "0.15.1";

/// 手动安装入口（官方下载页与 releases 页）。
pub const TYPST_DOWNLOAD_PAGE: &str = "https://typst.dev/download";
pub const TYPST_RELEASES_PAGE: &str = "https://github.com/typst/typst/releases";
pub const XELATEX_DOWNLOAD_PAGE: &str = "https://tug.org/texlive/";
pub const WEASYPRINT_DOWNLOAD_PAGE: &str = "https://weasyprint.org/";

const GITHUB_RELEASE: &str = "https://github.com/typst/typst/releases/download/v0.15.1";

/// 单次网络请求超时。20 MB 包在慢网下也要留足时间。
const TIMEOUT: Duration = Duration::from_secs(300);
/// 下载流的最大字节数，防止异常响应把磁盘写满。
const MAX_DOWNLOAD_BYTES: u64 = 32 << 20;
/// 单个下载镜像的最大重试次数。
const MAX_ATTEMPTS: u32 = 2;

/// 引擎种类，顺序即默认优先级。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfEngineKind {
    Typst,
    Xelatex,
    Weasyprint,
}

impl PdfEngineKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Typst => "Typst",
            Self::Xelatex => "XeLaTeX",
            Self::Weasyprint => "WeasyPrint",
        }
    }

    /// 在 PATH 里探测的命令名。
    pub fn command(self) -> &'static str {
        match self {
            Self::Typst => "typst",
            Self::Xelatex => "xelatex",
            Self::Weasyprint => "weasyprint",
        }
    }

    /// 「查看手动安装方法」里给出的获取地址。
    pub fn manual_url(self) -> &'static str {
        match self {
            Self::Typst => TYPST_DOWNLOAD_PAGE,
            Self::Xelatex => XELATEX_DOWNLOAD_PAGE,
            Self::Weasyprint => WEASYPRINT_DOWNLOAD_PAGE,
        }
    }

    /// 优先级从高到低。
    pub const ORDER: [Self; 3] = [Self::Typst, Self::Xelatex, Self::Weasyprint];
}

/// 引擎的来源，便于 UI 告诉用户当前用的是哪一个。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineSource {
    /// 用户在设置里或一键安装后保存的绝对路径。
    Configured,
    /// 一键安装到用户目录的托管副本。
    Managed,
    /// 系统 PATH 里探测到的。
    Path,
}

/// 检测到的可用引擎。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedEngine {
    pub kind: PdfEngineKind,
    /// 传给 `--pdf-engine` 的路径（尽量是绝对路径）。
    pub path: String,
    pub source: EngineSource,
    /// `--version` 输出的首行，供 UI 展示。
    pub version: Option<String>,
}

/// 按文档 §3.1 的判定：目标命令能否成功执行 `--version`。
pub fn engine_available(cmd: &str) -> bool {
    probe_version(cmd).is_some()
}

/// 探测可执行文件的 `--version`。只认退出码成功。
pub(crate) fn probe_version(executable: &str) -> Option<String> {
    let out = Command::new(executable).arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().next().unwrap_or("").trim();
    if line.is_empty() {
        None
    } else {
        Some(line.to_string())
    }
}

/// 在 PATH 中解析命令的绝对路径；找不到时退回命令名本身。
pub(crate) fn resolve_in_path(name: &str) -> String {
    let Some(path_env) = std::env::var_os("PATH") else {
        return name.to_string();
    };
    for dir in std::env::split_paths(&path_env) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return candidate.to_string_lossy().to_string();
        }
        #[cfg(windows)]
        {
            let with_exe = dir.join(format!("{name}.exe"));
            if with_exe.is_file() {
                return with_exe.to_string_lossy().to_string();
            }
        }
    }
    name.to_string()
}

fn kind_from_path(path: &str) -> PdfEngineKind {
    let lower = path.to_lowercase();
    if lower.contains("weasyprint") {
        PdfEngineKind::Weasyprint
    } else if lower.contains("xelatex") {
        PdfEngineKind::Xelatex
    } else {
        PdfEngineKind::Typst
    }
}

/// 一键安装时使用的用户级目录，绝不写系统目录：
/// - Windows: `%LOCALAPPDATA%\Programs\Typst\bin`
/// - macOS: `~/Library/Application Support/Typst/bin`
/// - Linux: `~/.local/bin`
pub fn typst_install_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    #[cfg(windows)]
    {
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Local"));
        local.join("Programs").join("Typst").join("bin")
    }
    #[cfg(target_os = "macos")]
    {
        home.join("Library")
            .join("Application Support")
            .join("Typst")
            .join("bin")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        home.join(".local").join("bin")
    }
}

/// 当前平台下 Typst 可执行文件名。
pub fn typst_executable_name() -> &'static str {
    if cfg!(windows) { "typst.exe" } else { "typst" }
}

/// 一键安装的预期落盘路径（绝对路径）。
pub fn managed_typst_path() -> PathBuf {
    typst_install_dir().join(typst_executable_name())
}

/// 检测结果的短期缓存。设置页与导出弹窗是即时模式，每帧都会调用检测；
/// 不缓存的话每帧要起 2–3 个 `--version` 子进程。
type DetectCache = HashMap<String, (Instant, Option<DetectedEngine>)>;
static DETECT_CACHE: OnceLock<Mutex<DetectCache>> = OnceLock::new();
const DETECT_CACHE_TTL: Duration = Duration::from_secs(3);

/// 带短期缓存的检测；安装/手动指定引擎后应调用 [`invalidate_engine_cache`]。
pub fn detect_engine(configured: &str) -> Option<DetectedEngine> {
    let key = configured.trim().to_string();
    let cache = DETECT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock()
        && let Some((at, result)) = map.get(&key)
        && at.elapsed() < DETECT_CACHE_TTL
    {
        return result.clone();
    }
    let result = detect_engine_uncached(&key);
    if let Ok(mut map) = cache.lock() {
        map.insert(key, (Instant::now(), result.clone()));
    }
    result
}

/// 清空检测缓存，强制下一次重新探测系统。
pub fn invalidate_engine_cache() {
    if let Some(cache) = DETECT_CACHE.get()
        && let Ok(mut map) = cache.lock()
    {
        map.clear();
    }
}

/// 检测顺序：设置里记住的绝对路径 > 托管副本 > PATH（Typst > xelatex > weasyprint）。
///
/// `configured` 无效（比如用户手动删了文件）时自动往下回退，不打断导出。
pub fn detect_engine_uncached(configured: &str) -> Option<DetectedEngine> {
    let configured = configured.trim();
    if !configured.is_empty()
        && let Some(version) = probe_version(configured)
    {
        return Some(DetectedEngine {
            kind: kind_from_path(configured),
            path: configured.to_string(),
            source: EngineSource::Configured,
            version: Some(version),
        });
    }

    let managed = managed_typst_path();
    if let Some(version) = probe_version(&managed.to_string_lossy()) {
        return Some(DetectedEngine {
            kind: PdfEngineKind::Typst,
            path: managed.to_string_lossy().to_string(),
            source: EngineSource::Managed,
            version: Some(version),
        });
    }

    for kind in PdfEngineKind::ORDER {
        let cmd = kind.command();
        if let Some(version) = probe_version(cmd) {
            return Some(DetectedEngine {
                kind,
                path: resolve_in_path(cmd),
                source: EngineSource::Path,
                version: Some(version),
            });
        }
    }
    None
}

/// 按指定种类检测引擎：用于用户在导出弹窗里显式选择 Typst / XeLaTeX / WeasyPrint。
pub fn detect_engine_kind(configured: &str, kind: PdfEngineKind) -> Option<DetectedEngine> {
    let configured = configured.trim();
    if !configured.is_empty()
        && kind_from_path(configured) == kind
        && let Some(version) = probe_version(configured)
    {
        return Some(DetectedEngine {
            kind,
            path: configured.to_string(),
            source: EngineSource::Configured,
            version: Some(version),
        });
    }
    if kind == PdfEngineKind::Typst {
        let managed = managed_typst_path();
        if let Some(version) = probe_version(&managed.to_string_lossy()) {
            return Some(DetectedEngine {
                kind,
                path: managed.to_string_lossy().to_string(),
                source: EngineSource::Managed,
                version: Some(version),
            });
        }
    }
    let cmd = kind.command();
    if let Some(version) = probe_version(cmd) {
        return Some(DetectedEngine {
            kind,
            path: resolve_in_path(cmd),
            source: EngineSource::Path,
            version: Some(version),
        });
    }
    None
}

/// 生成传给 pandoc 的 `--pdf-engine=<绝对路径>`。
pub fn pdf_engine_arg(path: &str) -> String {
    format!("--pdf-engine={}", path.trim())
}

/// 当前平台对应的 Typst 官方发行包。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypstPackage {
    /// 官方发布资产文件名。
    pub asset: &'static str,
    pub archive: ArchiveKind,
    /// 官方发布页资产的 SHA-256（小写十六进制）。
    pub sha256: &'static str,
    /// 期望字节数，用于提前识别错包/截断。
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveKind {
    TarXz,
    Zip,
}

/// 按 `(OS, ARCH)` 选官方 Releases 包；不支持的平台返回 None。
pub fn typst_package() -> Option<TypstPackage> {
    let pkg = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => TypstPackage {
            asset: "typst-aarch64-apple-darwin.tar.xz",
            archive: ArchiveKind::TarXz,
            sha256: "48f62ed034aa3a7978309579ac6ca00045e2ef0da73114e8af27cfd8e74dc05a",
            size: 14_438_168,
        },
        ("macos", "x86_64") => TypstPackage {
            asset: "typst-x86_64-apple-darwin.tar.xz",
            archive: ArchiveKind::TarXz,
            sha256: "7f9fdd9584866245de9a79e0add8f9236fae6f40a8a45e2c4771ccc14db4e0fa",
            size: 15_635_600,
        },
        ("windows", "x86_64") => TypstPackage {
            asset: "typst-x86_64-pc-windows-msvc.zip",
            archive: ArchiveKind::Zip,
            sha256: "19ce3551153c2fe7ee9fa2f95208310c8f4d3209fedb699e0333faf8913f6736",
            size: 22_463_684,
        },
        ("windows", "aarch64") => TypstPackage {
            asset: "typst-aarch64-pc-windows-msvc.zip",
            archive: ArchiveKind::Zip,
            sha256: "4ab28e1b71ec3184d38d580ab797f499b6770d952b6b19167be5cea5c2662e14",
            size: 21_246_627,
        },
        ("linux", "x86_64") => TypstPackage {
            asset: "typst-x86_64-unknown-linux-musl.tar.xz",
            archive: ArchiveKind::TarXz,
            sha256: "a6d077d0a95eed5a2eba715b2dae06be954f624ccbf85758a03f389ded33118c",
            size: 17_462_992,
        },
        ("linux", "aarch64") => TypstPackage {
            asset: "typst-aarch64-unknown-linux-musl.tar.xz",
            archive: ArchiveKind::TarXz,
            sha256: "5aa8d74a3d906e60ea12a66ac2f37f8eef1b14cbad7182a745e393a10c23dcee",
            size: 16_216_812,
        },
        _ => return None,
    };
    Some(pkg)
}

/// 构造下载地址列表：环境变量镜像（可选）→ GitHub 官方 → 备用镜像。
///
/// 国内访问 GitHub Releases 常超时，因此准备备用源；所有源都过 SHA-256 校验，
/// 镜像不可信也不会造成执行风险。用户可用 `MARKD_TYPST_MIRROR` 指定自定义镜像：
/// - 含 `{url}` 占位符：替换为完整的官方下载地址；
/// - 含 `github.com`：直接替换官方域名前缀；
/// - 其余（如 `https://ghproxy.net`）：按代理前缀拼 `{mirror}/{官方 URL}`。
pub fn typst_download_urls(asset: &str) -> Vec<String> {
    let official = format!("{GITHUB_RELEASE}/{asset}");
    let mut urls = Vec::new();
    if let Ok(mirror) = std::env::var("MARKD_TYPST_MIRROR") {
        let mirror = mirror.trim().trim_end_matches('/');
        if !mirror.is_empty() {
            urls.push(apply_mirror(&official, mirror));
        }
    }
    urls.push(official.clone());
    for proxy in ["https://ghproxy.net", "https://ghfast.top"] {
        urls.push(format!("{proxy}/{official}"));
    }
    urls
}

fn apply_mirror(official: &str, mirror: &str) -> String {
    if mirror.contains("{url}") {
        mirror.replace("{url}", official)
    } else if mirror.contains("github.com") {
        official.replacen("https://github.com", mirror, 1)
    } else {
        format!("{}/{official}", mirror.trim_end_matches('/'))
    }
}

/// 一键安装的阶段与进度。UI 按阶段展示中文提示与进度条。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallProgress {
    /// 正在从某个源下载；`total` 为 0 时表示未知总长度。
    Downloading { url: String, done: u64, total: u64 },
    /// 下载完成，正在校验 SHA-256。
    Verifying,
    /// 校验通过，正在解压到用户目录。
    Extracting,
    /// 解压完成，正在运行 `--version` 复验。
    Checking,
}

/// 手动安装说明（「查看手动安装方法」面板展示）。
pub fn manual_install_hint() -> String {
    format!(
        "1. 打开 {TYPST_DOWNLOAD_PAGE} 下载 Typst {TYPST_VERSION}（或到 {TYPST_RELEASES_PAGE} 选对应平台包）。\n\
         2. 解压得到 typst（Windows 为 typst.exe），放到任意固定目录，不要依赖 PATH 刷新。\n\
         3. 在「Pandoc 导出」弹窗里选 PDF 后指定该可执行文件，或在下方直接指定。\n\
         也支持系统已安装的 XeLaTeX / WeasyPrint；优先级为 Typst > XeLaTeX > WeasyPrint。"
    )
}

/// 下载 → SHA-256 校验 → 解压到用户目录 → `--version` 复验。
///
/// **阻塞**：必须在后台线程调用。`progress` 会被频繁回调（下载期间约每 100ms 一次），
/// 调用方只需保留最新值即可，不必逐条渲染。`is_cancelled` 在每个关键节点检查。
pub fn install_typst(
    mut progress: impl FnMut(InstallProgress),
    is_cancelled: impl Fn() -> bool,
) -> Result<PathBuf, String> {
    if is_cancelled() {
        return Err(INSTALL_CANCELLED.to_string());
    }
    let pkg = typst_package().ok_or_else(|| {
        format!(
            "当前平台（{}/{}）暂无 Typst 一键安装包，请按「手动安装方法」自行安装。",
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    })?;
    let urls = typst_download_urls(pkg.asset);
    let tmp = std::env::temp_dir().join(format!("markd-typst-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("创建临时目录失败：{e}"))?;
    let archive_path = tmp.join(pkg.asset);

    let result = (|| -> Result<PathBuf, String> {
        let mut last_err = String::new();
        let mut downloaded = false;
        for url in &urls {
            if is_cancelled() {
                return Err(INSTALL_CANCELLED.to_string());
            }
            progress(InstallProgress::Downloading {
                url: url.clone(),
                done: 0,
                total: pkg.size,
            });
            match download_once(url, &archive_path, pkg, &mut progress, &is_cancelled) {
                Ok(()) => {
                    downloaded = true;
                    break;
                }
                Err(e) if e == INSTALL_CANCELLED => return Err(e),
                Err(e) => last_err = e,
            }
        }
        if !downloaded {
            return Err(format!(
                "下载 Typst {} 失败：{last_err}\n请检查网络或代理；也可打开 {} 手动安装。",
                TYPST_VERSION, TYPST_DOWNLOAD_PAGE
            ));
        }

        progress(InstallProgress::Extracting);
        if is_cancelled() {
            return Err(INSTALL_CANCELLED.to_string());
        }
        let binary = extract_typst_binary(&archive_path, pkg.archive)?;

        let dir = typst_install_dir();
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("创建用户安装目录 {} 失败：{e}", dir.display()))?;
        let dest = dir.join(typst_executable_name());
        let staging = dir.join(format!(".typst-{}.tmp", std::process::id()));
        std::fs::write(&staging, &binary).map_err(|e| format!("写入 Typst 可执行文件失败：{e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("设置 Typst 可执行权限失败：{e}"))?;
        }
        std::fs::rename(&staging, &dest).map_err(|e| {
            let _ = std::fs::remove_file(&staging);
            format!("安装 Typst 到 {} 失败：{e}", dest.display())
        })?;

        progress(InstallProgress::Checking);
        let abs = std::fs::canonicalize(&dest).unwrap_or(dest);
        let path_str = abs.to_string_lossy().to_string();
        if probe_version(&path_str).is_none() {
            let _ = std::fs::remove_file(&abs);
            return Err("Typst 安装后无法运行 --version，已清理本次写入的文件。".to_string());
        }
        Ok(abs)
    })();

    let _ = std::fs::remove_dir_all(&tmp);
    result
}

/// 单次源下载：边写边算 SHA-256，大小与摘要都必须与清单一致。
fn download_once(
    url: &str,
    dest: &Path,
    pkg: TypstPackage,
    progress: &mut impl FnMut(InstallProgress),
    is_cancelled: &impl Fn() -> bool,
) -> Result<(), String> {
    let mut last_err = String::new();
    for attempt in 1..=MAX_ATTEMPTS {
        if attempt > 1 {
            std::thread::sleep(Duration::from_secs(1));
        }
        if is_cancelled() {
            return Err(INSTALL_CANCELLED.to_string());
        }
        match download_attempt(url, dest, pkg, progress, is_cancelled) {
            Ok(()) => return Ok(()),
            Err(e) if e == INSTALL_CANCELLED => return Err(e),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

fn download_attempt(
    url: &str,
    dest: &Path,
    pkg: TypstPackage,
    progress: &mut impl FnMut(InstallProgress),
    is_cancelled: &impl Fn() -> bool,
) -> Result<(), String> {
    let agent = build_agent();
    let mut resp = agent
        .get(url)
        .header("User-Agent", "markd/typst-installer")
        .call()
        .map_err(|e| format!("连接下载源失败：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下载源返回 HTTP {}", resp.status().as_u16()));
    }
    if let Some(len) = resp.headers().get("content-length")
        && let Ok(len) = len.to_str().unwrap_or("").parse::<u64>()
        && len != pkg.size
    {
        return Err(format!(
            "安装包大小不符：期望 {} 字节，下载源返回 {len} 字节",
            pkg.size
        ));
    }

    let mut reader = resp.body_mut().as_reader();
    let mut file = std::fs::File::create(dest).map_err(|e| format!("写入临时包失败：{e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    let mut last_report = Instant::now();
    loop {
        if is_cancelled() {
            return Err(INSTALL_CANCELLED.to_string());
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("读取下载内容失败：{e}"))?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > MAX_DOWNLOAD_BYTES || total > pkg.size + 1 {
            return Err("下载内容超出预期大小，已中止。".to_string());
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("写入临时包失败：{e}"))?;
        hasher.update(&buf[..n]);
        if last_report.elapsed() >= Duration::from_millis(100) {
            progress(InstallProgress::Downloading {
                url: url.to_string(),
                done: total,
                total: pkg.size,
            });
            last_report = Instant::now();
        }
    }
    file.flush().map_err(|e| format!("刷新临时包失败：{e}"))?;
    drop(file);

    progress(InstallProgress::Verifying);
    if total != pkg.size {
        return Err(format!(
            "安装包不完整：期望 {} 字节，实际 {} 字节",
            pkg.size, total
        ));
    }
    let digest = hex(&hasher.finalize());
    if digest != pkg.sha256 {
        return Err(format!(
            "SHA-256 校验失败：实际 {digest}，期望 {}。文件已丢弃。",
            pkg.sha256
        ));
    }
    Ok(())
}

/// 从官方包里只取 typst 可执行文件；不按包内路径写盘，避免路径穿越。
fn extract_typst_binary(archive: &Path, kind: ArchiveKind) -> Result<Vec<u8>, String> {
    let name = typst_executable_name();
    match kind {
        ArchiveKind::TarXz => {
            let compressed = std::fs::read(archive).map_err(|e| format!("读取压缩包失败：{e}"))?;
            let mut tar_bytes = Vec::new();
            lzma_rs::xz_decompress(&mut BufReader::new(Cursor::new(compressed)), &mut tar_bytes)
                .map_err(|e| format!("解压 .tar.xz 失败：{e}"))?;
            let mut ar = tar::Archive::new(Cursor::new(tar_bytes));
            for entry in ar
                .entries()
                .map_err(|e| format!("读取 tar 条目失败：{e}"))?
            {
                let mut entry = entry.map_err(|e| format!("读取 tar 条目失败：{e}"))?;
                let is_binary = entry
                    .path()
                    .ok()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                    .is_some_and(|n| n == name);
                if is_binary {
                    let mut bytes = Vec::new();
                    entry
                        .read_to_end(&mut bytes)
                        .map_err(|e| format!("提取 typst 可执行文件失败：{e}"))?;
                    if bytes.is_empty() {
                        return Err("安装包里的 typst 可执行文件为空。".to_string());
                    }
                    return Ok(bytes);
                }
            }
            Err(format!("安装包里找不到 {name}。"))
        }
        ArchiveKind::Zip => {
            let file = std::fs::File::open(archive).map_err(|e| format!("打开 zip 包失败：{e}"))?;
            let mut zip =
                zip::ZipArchive::new(file).map_err(|e| format!("读取 zip 包失败：{e}"))?;
            for i in 0..zip.len() {
                let mut entry = zip
                    .by_index(i)
                    .map_err(|e| format!("读取 zip 条目失败：{e}"))?;
                let Some(enclosed) = entry.enclosed_name() else {
                    continue;
                };
                if enclosed.file_name().is_some_and(|n| n == name) {
                    let mut bytes = Vec::new();
                    entry
                        .read_to_end(&mut bytes)
                        .map_err(|e| format!("提取 {name} 失败：{e}"))?;
                    if bytes.is_empty() {
                        return Err(format!("安装包里的 {name} 为空。"));
                    }
                    return Ok(bytes);
                }
            }
            Err(format!("安装包里找不到 {name}。"))
        }
    }
}

/// 构造 HTTP 客户端：环境变量代理优先；macOS GUI 从 Dock 启动时拿不到 shell
/// 环境变量，再补一次系统代理读取（与字体下载一致）。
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

#[cfg(target_os = "macos")]
fn system_proxy_uri() -> Option<String> {
    let out = std::process::Command::new("/usr/sbin/scutil")
        .arg("--proxy")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_scutil_proxy(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(not(target_os = "macos"))]
fn system_proxy_uri() -> Option<String> {
    None
}

/// 解析 `scutil --proxy` 输出，只取静态 HTTP 代理。
#[cfg(target_os = "macos")]
fn parse_scutil_proxy(text: &str) -> Option<String> {
    let mut enable = false;
    let mut host = None;
    let mut port = None;
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "HTTPEnable" => enable = value == "1",
            "HTTPProxy" => host = Some(value),
            "HTTPPort" => port = Some(value),
            _ => {}
        }
    }
    if enable {
        match (host, port) {
            (Some(h), Some(p)) if !h.is_empty() => Some(format!("http://{h}:{p}")),
            _ => None,
        }
    } else {
        None
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_priority_order_starts_with_typst() {
        assert_eq!(
            PdfEngineKind::ORDER,
            [
                PdfEngineKind::Typst,
                PdfEngineKind::Xelatex,
                PdfEngineKind::Weasyprint
            ]
        );
        assert_eq!(PdfEngineKind::Typst.command(), "typst");
        assert_eq!(PdfEngineKind::Xelatex.command(), "xelatex");
        assert_eq!(PdfEngineKind::Weasyprint.command(), "weasyprint");
    }

    #[test]
    fn pdf_engine_arg_uses_equals_form() {
        assert_eq!(
            pdf_engine_arg("/Users/me/Library/Application Support/Typst/bin/typst"),
            "--pdf-engine=/Users/me/Library/Application Support/Typst/bin/typst"
        );
    }

    #[test]
    fn typst_package_matches_current_platform() {
        let pkg = typst_package().expect("当前测试平台应有官方包");
        assert_eq!(pkg.sha256.len(), 64);
        assert!(
            pkg.sha256
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert!(pkg.size > 1_000_000);
        let urls = typst_download_urls(pkg.asset);
        assert_eq!(urls.len(), 3, "默认应有 GitHub 与两个备用镜像");
        assert!(urls[0].ends_with(pkg.asset));
        assert!(urls[0].contains(TYPST_VERSION));
        assert!(urls.iter().all(|u| u.ends_with(pkg.asset)));
    }

    #[test]
    fn mirror_mappings_cover_proxy_and_placeholder_forms() {
        let official = format!("{GITHUB_RELEASE}/typst-x86_64-apple-darwin.tar.xz");
        assert_eq!(
            apply_mirror(&official, "https://ghproxy.net"),
            format!("https://ghproxy.net/{official}")
        );
        assert_eq!(apply_mirror(&official, "{url}"), official);
        assert_eq!(
            apply_mirror(&official, "https://mirror.example.com/{url}"),
            format!("https://mirror.example.com/{official}")
        );
        assert_eq!(
            apply_mirror(&official, "https://mirror.example.com/github.com"),
            official.replacen(
                "https://github.com",
                "https://mirror.example.com/github.com",
                1
            )
        );
    }

    #[test]
    fn kind_from_path_recognizes_engines() {
        assert_eq!(kind_from_path("/opt/typst"), PdfEngineKind::Typst);
        assert_eq!(
            kind_from_path("C:\\tex\\xelatex.exe"),
            PdfEngineKind::Xelatex
        );
        assert_eq!(
            kind_from_path("/usr/local/bin/weasyprint"),
            PdfEngineKind::Weasyprint
        );
    }

    #[test]
    fn configured_bogus_path_falls_back_to_path_detection() {
        // 不假设本机装了什么，只要求无效的配置路径不会导致检测panic或误判为可用。
        assert!(!engine_available("definitely-not-a-real-typst-xyz"));
        let _ = detect_engine("definitely-not-a-real-typst-xyz");
    }

    #[cfg(unix)]
    #[test]
    fn extract_typst_binary_from_local_tar_xz() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("markd-engine-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let inner = dir.join("typst-test-target");
        std::fs::create_dir_all(&inner).unwrap();
        let script = inner.join("typst");
        std::fs::write(&script, "#!/bin/sh\necho 'typst 0.0.0-test'\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let archive = dir.join("bundle.tar.xz");
        let status = std::process::Command::new("tar")
            .args(["-cJf"])
            .arg(&archive)
            .arg("-C")
            .arg(&dir)
            .arg("typst-test-target")
            .status()
            .expect("系统 tar 应可用");
        assert!(status.success());
        let bytes = extract_typst_binary(&archive, ArchiveKind::TarXz).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("0.0.0-test"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 真实一键安装 + Pandoc 端到端导 PDF 验证（默认 ignore）。
    /// 手动运行：`cargo test -p markd-core-pandoc install_typst_and_compile_pdf_with_pandoc -- --ignored --nocapture`
    #[test]
    #[ignore = "需要联网下载约 15 MB 并写入用户目录"]
    fn install_typst_and_compile_pdf_with_pandoc() {
        let mut last_progress = None;
        let path =
            install_typst(|p| last_progress = Some(p), || false).expect("一键安装 Typst 应成功");
        assert!(path.is_file(), "安装后应存在可执行文件");
        eprintln!(
            "installed: {} / progress: {:?}",
            path.display(),
            last_progress
        );
        let detected = detect_engine_uncached(&path.to_string_lossy())
            .expect("安装后的引擎应能通过 --version 检测");
        assert_eq!(detected.source, EngineSource::Configured);
        assert_eq!(detected.kind, PdfEngineKind::Typst);

        // 本机装了 pandoc 时顺带验证真实 PDF 编译链路。
        if let Ok(mut child) = Command::new("pandoc")
            .args([
                "--from=markdown",
                "--to=pdf",
                "-o",
                "/tmp/markd-install-typst-e2e.pdf",
                &crate::engine::pdf_engine_arg(&path.to_string_lossy()),
            ])
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            use std::io::Write;
            child
                .stdin
                .take()
                .unwrap()
                .write_all("# 中文标题\n\n正文 **加粗**。\n".as_bytes())
                .unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(
                out.status.success(),
                "pandoc 应成功：{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let bytes = std::fs::read("/tmp/markd-install-typst-e2e.pdf").unwrap();
            assert!(bytes.starts_with(b"%PDF-"), "应生成合法 PDF");
            let _ = std::fs::remove_file("/tmp/markd-install-typst-e2e.pdf");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn parse_scutil_proxy_handles_static_http_proxy() {
        let text = "\
  HTTPEnable : 1
  HTTPProxy : 10.0.0.1
  HTTPPort : 7897
  SOCKSEnable : 1
";
        assert_eq!(
            parse_scutil_proxy(text).as_deref(),
            Some("http://10.0.0.1:7897")
        );
    }
}
