//! ACP 官方注册表（`agentclientprotocol.com/get-started/registry`）的内置目录。
//!
//! 数据以官方 `registry.json` 原样随包内置（`assets/acp_registry.json`），
//! 启动时解析成 [`RegistryAgent`]，供设置页做「本机检测 / 可安装引导」。
//! 这样不依赖网络也能列出官方支持的全部智能体。

use crate::types::AgentConfig;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Once, RwLock};
use std::time::Duration;

const REGISTRY_JSON: &str = include_str!("../assets/acp_registry.json");

/// ACP 官方注册表实时地址（客户端启动/设置页刷新时拉取并缓存）。
pub const REGISTRY_URL: &str =
    "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";
const FETCH_TIMEOUT: Duration = Duration::from_secs(8);

/// 官方注册表里的分发方式（用于界面标签与安装引导）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryInstallKind {
    Npx,
    Uvx,
    Binary,
}

impl RegistryInstallKind {
    pub fn label(self) -> &'static str {
        match self {
            RegistryInstallKind::Npx => "npx",
            RegistryInstallKind::Uvx => "uvx",
            RegistryInstallKind::Binary => "二进制",
        }
    }
}

/// 一个来自官方注册表的 ACP 智能体。
#[derive(Clone, Debug)]
pub struct RegistryAgent {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub kind: RegistryInstallKind,
    /// 默认启动命令（优先 npx/uvx，其次本机二进制）。
    pub command: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    /// 安装/运行引导命令（npx/uvx）或下载地址（二进制）。
    pub install_hint: String,
    /// 官网、仓库或下载页，供想手动安装的用户查看。
    pub install_url: Option<String>,
    /// 旧版兼容条目（如 opencode-v2、已归档的 Kimi CLI），不在「可安装」里推荐。
    pub legacy: bool,
    /// 用于本机 PATH 检测的可执行文件名（可能多个）。
    pub detect_commands: Vec<String>,
    /// 二进制分发在当前平台上的参数；有则检测到本机命令时优先使用它。
    binary_args: Option<Vec<String>>,
    binary_env: BTreeMap<String, String>,
    npx_args: Option<Vec<String>>,
    npx_env: BTreeMap<String, String>,
    uvx_args: Option<Vec<String>>,
    uvx_env: BTreeMap<String, String>,
}

impl RegistryAgent {
    /// 是否与配置里的某个智能体是同一条目（按 id / 别名 / 可执行文件名匹配）。
    pub fn matches_config(&self, agent: &AgentConfig) -> bool {
        if agent.id == self.id {
            return true;
        }
        if self.legacy && agent.id == "opencode" && self.id == "opencode-v2" {
            return true;
        }
        if aliases(&self.id).contains(&agent.id.as_str()) {
            return true;
        }
        self.detect_commands.iter().any(|c| c == &agent.command)
    }

    /// 生成写入 `AcpConfig.agents` 的配置。
    ///
    /// `detected_command` 是本机 PATH 上实际发现的命令；例如 Gemini CLI 在注册表里
    /// 只给了 `npx @google/gemini-cli`，但用户本机已全局安装 `gemini`，就直接用
    /// `gemini --acp` 启动。
    pub fn to_agent_config(&self, detected_command: Option<&str>) -> AgentConfig {
        let (command, args, env) = if let Some(cmd) = detected_command {
            if let Some(args) = &self.binary_args {
                (cmd.to_string(), args.clone(), self.binary_env.clone())
            } else if let Some(args) = &self.npx_args {
                (cmd.to_string(), args.clone(), self.npx_env.clone())
            } else if let Some(args) = &self.uvx_args {
                (cmd.to_string(), args.clone(), self.uvx_env.clone())
            } else {
                (cmd.to_string(), Vec::new(), BTreeMap::new())
            }
        } else {
            (self.command.clone(), self.args.clone(), self.env.clone())
        };
        AgentConfig {
            id: self.id.clone(),
            name: self.name.clone(),
            command,
            args,
            env,
            default_cwd: None,
            enabled: true,
            permission_mode: None,
        }
    }
}

fn aliases(id: &str) -> &'static [&'static str] {
    match id {
        "github-copilot-cli" => &["copilot"],
        "codebuddy-code" => &["codebuddy"],
        "qoder" => &["qoder"],
        "opencode" => &["opencode"],
        "opencode-v2" => &["opencode"],
        "claude-acp" => &["claude"],
        "kimi-code" => &["kimi-code"],
        _ => &[],
    }
}

/// 注册表里有 npx 条目但未写二进制路径时，常见全局安装命令名。
fn known_commands(id: &str) -> &'static [&'static str] {
    match id {
        "auggie" => &["auggie"],
        "bob" => &["bob"],
        "cline" => &["cline"],
        "codebuddy-code" => &["codebuddy"],
        "deepagents" => &["deepagents-acp"],
        "dimcode" => &["dimcode"],
        "dirac" => &["dirac"],
        "factory-droid" => &["droid"],
        "fast-agent" => &["fast-agent-mcp", "fast-agent-acp"],
        "gemini" => &["gemini"],
        "github-copilot-cli" => &["copilot"],
        "glm-acp-agent" => &["glm-acp-agent"],
        "grok-build" => &["grok"],
        "kimi-code" => &["kimi"],
        "minimax-code" => &["minimax"],
        "minion-code" => &["mcode"],
        "nova" => &["nova"],
        "pi-acp" => &["pi-acp"],
        "qoder" => &["qoderclicn", "qoder", "qodercli"],
        "qwen-code" => &["qwen"],
        _ => &[],
    }
}

#[derive(Deserialize, Default)]
struct RawNpx {
    package: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

#[derive(Deserialize, Default)]
struct RawUvx {
    package: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

#[derive(Deserialize, Default)]
struct RawBinary {
    #[serde(default)]
    archive: String,
    #[serde(default)]
    cmd: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

#[derive(Deserialize, Default)]
struct RawDistribution {
    npx: Option<RawNpx>,
    uvx: Option<RawUvx>,
    binary: Option<BTreeMap<String, RawBinary>>,
}

#[derive(Deserialize)]
struct RawAgent {
    id: String,
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    website: Option<String>,
    #[serde(default)]
    repository: Option<String>,
    #[serde(default)]
    distribution: RawDistribution,
}

#[derive(Deserialize, Default)]
struct RawRegistry {
    #[serde(default)]
    version: String,
    #[serde(default)]
    agents: Vec<RawAgent>,
}

/// 当前生效注册表的来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistrySource {
    Bundled,
    Cache,
    Remote,
}

impl RegistrySource {
    pub fn label(self) -> &'static str {
        match self {
            RegistrySource::Bundled => "内置快照",
            RegistrySource::Cache => "本地缓存",
            RegistrySource::Remote => "在线更新",
        }
    }
}

/// 供设置页显示当前注册表版本、来源与条目数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryStatus {
    pub source: RegistrySource,
    pub version: String,
    pub agent_count: usize,
    /// 最近一次同步时间（本地时间字符串）；内置快照为 None。
    pub updated_at: Option<String>,
}

struct ActiveRegistry {
    agents: Vec<RegistryAgent>,
    status: RegistryStatus,
}

fn cache_path() -> PathBuf {
    crate::types::default_config_path()
        .parent()
        .map(|dir| dir.join("registry.json"))
        .unwrap_or_else(|| PathBuf::from("registry.json"))
}

fn parse_registry_json(text: &str) -> Option<(Vec<RegistryAgent>, String)> {
    let raw: RawRegistry = serde_json::from_str(text).ok()?;
    if raw.agents.is_empty() {
        return None;
    }
    let agents = raw.agents.iter().map(build_agent).collect();
    Some((agents, raw.version))
}

fn load_cached_registry() -> Option<(Vec<RegistryAgent>, String, Option<String>)> {
    let path = cache_path();
    let text = std::fs::read_to_string(&path).ok()?;
    let (agents, version) = parse_registry_json(&text)?;
    let updated_at = std::fs::metadata(&path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        })
        .or_else(|| Some("未知".to_string()));
    Some((agents, version, updated_at))
}

fn builtin_registry() -> (Vec<RegistryAgent>, String) {
    parse_registry_json(REGISTRY_JSON).unwrap_or_else(|| (Vec::new(), String::new()))
}

fn initial_active() -> ActiveRegistry {
    if let Some((agents, version, updated_at)) = load_cached_registry() {
        let agent_count = agents.len();
        return ActiveRegistry {
            agents,
            status: RegistryStatus {
                source: RegistrySource::Cache,
                version,
                agent_count,
                updated_at,
            },
        };
    }
    let (agents, version) = builtin_registry();
    let agent_count = agents.len();
    ActiveRegistry {
        agents,
        status: RegistryStatus {
            source: RegistrySource::Bundled,
            version,
            agent_count,
            updated_at: None,
        },
    }
}

fn active_registry() -> &'static RwLock<ActiveRegistry> {
    static ACTIVE: LazyLock<RwLock<ActiveRegistry>> =
        LazyLock::new(|| RwLock::new(initial_active()));
    &ACTIVE
}

/// 当前生效的注册表状态（来源、版本、条目数与最近同步时间）。
pub fn registry_status() -> RegistryStatus {
    active_registry()
        .read()
        .map(|a| a.status.clone())
        .unwrap_or(RegistryStatus {
            source: RegistrySource::Bundled,
            version: String::new(),
            agent_count: 0,
            updated_at: None,
        })
}

/// 构造 HTTP 客户端：8 秒超时；环境变量没有代理时在 macOS 上补读系统代理，
/// 与字体下载同一口径，避免从 Dock 启动拿不到 shell 代理变量。
fn build_http_agent() -> ureq::Agent {
    let mut builder = markd_core_net::dual_stack_builder!().timeout_global(Some(FETCH_TIMEOUT));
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
    let text = String::from_utf8_lossy(&out.stdout);
    let field = |key: &str| -> Option<String> {
        text.lines().find_map(|line| {
            let (k, v) = line.trim().split_once(':')?;
            if k.trim() == key {
                Some(v.trim().to_string())
            } else {
                None
            }
        })
    };
    let pick = |enable: &str, host: &str, port: &str| -> Option<String> {
        if field(enable).as_deref() != Some("1") {
            return None;
        }
        Some(format!("http://{}:{}", field(host)?, field(port)?))
    };
    pick("HTTPSEnable", "HTTPSProxy", "HTTPSPort")
        .or_else(|| pick("HTTPEnable", "HTTPProxy", "HTTPPort"))
}

#[cfg(not(target_os = "macos"))]
fn system_proxy_uri() -> Option<String> {
    None
}

/// 从官方 CDN 拉取最新注册表并写入本地缓存；失败时保持当前目录不变。
/// 网络请求可能耗时，设置页应在后台线程调用。
pub fn refresh_registry() -> Result<RegistryStatus, String> {
    let mut resp = build_http_agent()
        .get(REGISTRY_URL)
        .header("User-Agent", "markd/1.0 (acp registry)")
        .call()
        .map_err(|e| format!("请求失败：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("读取响应失败：{e}"))?;
    let (agents, version) = parse_registry_json(&text)
        .ok_or_else(|| "返回的注册表不是有效 JSON 或没有智能体条目".to_string())?;
    let path = cache_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建缓存目录失败：{e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &text).map_err(|e| format!("写入注册表缓存失败：{e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("保存注册表缓存失败：{e}"))?;
    let updated_at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let agent_count = agents.len();
    let status = RegistryStatus {
        source: RegistrySource::Remote,
        version,
        agent_count,
        updated_at: Some(updated_at),
    };
    if let Ok(mut active) = active_registry().write() {
        active.agents = agents;
        active.status = status.clone();
    }
    Ok(status)
}

fn platform_key() -> &'static str {
    if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "darwin-aarch64"
        } else {
            "darwin-x86_64"
        }
    } else if cfg!(target_os = "windows") {
        "windows-x86_64"
    } else if cfg!(target_arch = "aarch64") {
        "linux-aarch64"
    } else {
        "linux-x86_64"
    }
}

fn binary_for_platform(map: &BTreeMap<String, RawBinary>) -> Option<&RawBinary> {
    let key = platform_key();
    map.get(key).or_else(|| {
        // Linux musl 等平台回退同架构的 gnu 条目，避免直接落到其他系统。
        let prefix = key.split('-').next().unwrap_or("");
        map.iter()
            .find(|(k, _)| k.starts_with(prefix) && k.contains(key.split('-').nth(1).unwrap_or("")))
            .map(|(_, v)| v)
    })
}

fn cmd_basename(cmd: &str) -> String {
    let normalized = cmd.trim_start_matches("./");
    Path::new(normalized)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(normalized)
        .to_string()
}

fn build_agent(raw: &RawAgent) -> RegistryAgent {
    let dist = &raw.distribution;
    let binary = dist.binary.as_ref().and_then(binary_for_platform);
    let legacy = raw.id == "opencode-v2" || raw.id == "kimi";

    let mut detect_commands: Vec<String> = known_commands(&raw.id)
        .iter()
        .map(|s| s.to_string())
        .collect();
    if let Some(bin) = binary {
        let name = cmd_basename(&bin.cmd);
        if !name.is_empty() && !detect_commands.contains(&name) {
            detect_commands.push(name);
        }
    }

    let npx_args = dist.npx.as_ref().map(|n| n.args.clone());
    let npx_env = dist.npx.as_ref().map(|n| n.env.clone()).unwrap_or_default();
    let uvx_args = dist.uvx.as_ref().map(|u| u.args.clone());
    let uvx_env = dist.uvx.as_ref().map(|u| u.env.clone()).unwrap_or_default();
    let binary_args = binary.map(|b| b.args.clone());
    let binary_env = binary.map(|b| b.env.clone()).unwrap_or_default();

    let (kind, command, args, env, install_hint) = if let Some(n) = &dist.npx {
        let args = n.args.clone();
        let mut launch = vec!["-y".to_string(), n.package.clone()];
        launch.extend(args.iter().cloned());
        let hint = format!("npx {}", launch.join(" "));
        (
            RegistryInstallKind::Npx,
            "npx".to_string(),
            launch,
            n.env.clone(),
            hint,
        )
    } else if let Some(u) = &dist.uvx {
        let args = u.args.clone();
        let mut launch = vec![u.package.clone()];
        launch.extend(args.iter().cloned());
        let hint = format!("uvx {}", launch.join(" "));
        (
            RegistryInstallKind::Uvx,
            "uvx".to_string(),
            launch,
            u.env.clone(),
            hint,
        )
    } else if let Some(b) = binary {
        let cmd = cmd_basename(&b.cmd);
        let hint = if b.archive.is_empty() {
            raw.website
                .clone()
                .or_else(|| raw.repository.clone())
                .unwrap_or_default()
        } else {
            b.archive.clone()
        };
        (
            RegistryInstallKind::Binary,
            cmd,
            b.args.clone(),
            b.env.clone(),
            hint,
        )
    } else {
        (
            RegistryInstallKind::Binary,
            raw.id.clone(),
            Vec::new(),
            BTreeMap::new(),
            raw.website.clone().unwrap_or_default(),
        )
    };

    let install_url = raw
        .website
        .clone()
        .or_else(|| raw.repository.clone())
        .or_else(|| {
            if kind == RegistryInstallKind::Binary && !install_hint.is_empty() {
                Some(install_hint.clone())
            } else {
                None
            }
        });

    RegistryAgent {
        id: raw.id.clone(),
        name: raw.name.clone(),
        description: raw.description.clone(),
        version: raw.version.clone(),
        kind,
        command,
        args,
        env,
        install_hint,
        install_url,
        legacy,
        detect_commands,
        binary_args,
        binary_env,
        npx_args,
        npx_env,
        uvx_args,
        uvx_env,
    }
}

/// 按官方注册表 id 取内置的官方图标 SVG 字节。
pub fn icon_svg(id: &str) -> Option<&'static [u8]> {
    crate::registry_icons::icon_svg(id)
}

/// 为配置里的智能体找官方图标：优先按 id 直接匹配，其次按别名/命令映射到注册表条目。
pub fn icon_svg_for_agent(agent: &AgentConfig) -> Option<&'static [u8]> {
    if let Some(svg) = icon_svg(&agent.id) {
        return Some(svg);
    }
    registry_agents()
        .iter()
        .find(|reg| reg.matches_config(agent))
        .and_then(|reg| icon_svg(&reg.id))
}

/// 去掉重复目录（含空串），保持原有优先级顺序。
fn dedupe_dirs(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::new();
    dirs.into_iter()
        .filter(|d| !d.as_os_str().is_empty() && seen.insert(d.clone()))
        .collect()
}

/// 常见工具的用户级 / 系统级安装目录。
///
/// 从 Dock / Finder / 开始菜单启动的 GUI 进程只继承系统精简 PATH，拿不到用户在
/// shell 里配置的目录（例如 Kimi Code 官方安装器写入 `~/.kimi-code/bin` 的 `kimi`），
/// 所以需要显式补齐这些常见安装位置，才能正确检测并启动已安装的智能体。
fn extra_tool_dirs_for(home: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = home {
        for rel in [
            ".local/bin",
            "bin",
            ".kimi-code/bin",
            ".qoder-cn/entry",
            ".bun/bin",
            ".cargo/bin",
            ".npm-global/bin",
            ".volta/bin",
            ".deno/bin",
            "go/bin",
            "Library/pnpm",
            ".local/share/pnpm",
            ".fnm/current/bin",
        ] {
            dirs.push(home.join(rel));
        }
        // nvm 安装的 node 全局命令（npx / opencode / copilot 等）。
        let nvm_node = home.join(".nvm/versions/node");
        if let Ok(entries) = std::fs::read_dir(&nvm_node) {
            let mut bins: Vec<PathBuf> = entries
                .filter_map(|e| e.ok())
                .map(|e| e.path().join("bin"))
                .filter(|bin| bin.is_dir())
                .collect();
            bins.sort();
            bins.reverse();
            dirs.extend(bins);
        }
    }
    if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/opt/local/bin"));
    } else if cfg!(target_os = "windows") {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("pnpm"));
        }
    } else {
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin"));
        dirs.push(PathBuf::from("/usr/bin"));
    }
    dedupe_dirs(dirs)
}

fn base_search_dirs() -> &'static [PathBuf] {
    static DIRS: LazyLock<Vec<PathBuf>> = LazyLock::new(|| {
        let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|v| std::env::split_paths(&v).collect())
            .unwrap_or_default();
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from);
        dirs.extend(extra_tool_dirs_for(home.as_deref()));
        dedupe_dirs(dirs)
    });
    &DIRS
}

/// 登录交互 shell 解析出的 PATH 目录（后台线程探测，结果到达前为空）。
static SHELL_PATH_DIRS: LazyLock<RwLock<Vec<PathBuf>>> = LazyLock::new(|| RwLock::new(Vec::new()));
static SHELL_PATH_PROBE: Once = Once::new();

/// 首次需要查命令时启动后台探测：读取登录交互 shell 的 PATH，拿到用户在
/// `.zshrc` / `.bashrc` 里额外追加的目录（不阻塞 UI 线程）。
fn ensure_shell_path_probe() {
    SHELL_PATH_PROBE.call_once(|| {
        #[cfg(not(target_os = "windows"))]
        {
            let _ = std::thread::Builder::new()
                .name("markd-shell-path".to_string())
                .spawn(|| {
                    let dirs = probe_login_shell_path();
                    if !dirs.is_empty()
                        && let Ok(mut guard) = SHELL_PATH_DIRS.write()
                    {
                        *guard = dirs;
                    }
                });
        }
    });
}

/// 运行登录交互 shell 读取 `$PATH`（带超时，避免卡在启动脚本上）。
#[cfg(not(target_os = "windows"))]
fn probe_login_shell_path() -> Vec<PathBuf> {
    use std::io::Read;
    use std::process::{Command, Stdio};

    let default_shell = if cfg!(target_os = "macos") {
        "/bin/zsh"
    } else {
        "/bin/sh"
    };
    let shell = std::env::var_os("SHELL")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| std::ffi::OsString::from(default_shell));
    let mut child = match Command::new(&shell)
        .args([
            "-l",
            "-i",
            "-c",
            "printf '__MARKD_PATH__%s__MARKD_END__' \"$PATH\"",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return Vec::new(),
    };
    let deadline = std::time::Instant::now() + Duration::from_millis(2500);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Vec::new();
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Vec::new();
            }
        }
    }
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut out);
    }
    parse_shell_path_output(&out)
}

/// 从 shell 输出里提取标记之间的 PATH（忽略 rc 文件可能打印的其他内容）。
fn parse_shell_path_output(out: &str) -> Vec<PathBuf> {
    const BEGIN: &str = "__MARKD_PATH__";
    const END: &str = "__MARKD_END__";
    let Some(start) = out.find(BEGIN) else {
        return Vec::new();
    };
    let rest = &out[start + BEGIN.len()..];
    let Some(end) = rest.find(END) else {
        return Vec::new();
    };
    let sep = if cfg!(windows) { ';' } else { ':' };
    dedupe_dirs(
        rest[..end]
            .split(sep)
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(PathBuf::from)
            .collect(),
    )
}

/// 某条裸命令在候选目录里对应的可执行文件名（Windows 兼容 PATHEXT）。
fn command_candidates(command: &str) -> Vec<String> {
    #[cfg(target_os = "windows")]
    {
        if Path::new(command).extension().is_some() {
            return vec![command.to_string()];
        }
        let mut names = vec![command.to_string()];
        let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string());
        for ext in exts.split(';').map(str::trim).filter(|e| !e.is_empty()) {
            names.push(format!("{command}{}", ext.to_ascii_lowercase()));
        }
        names
    }
    #[cfg(not(target_os = "windows"))]
    {
        vec![command.to_string()]
    }
}

fn find_in_dirs(command: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let names = command_candidates(command);
    for dir in dirs {
        for name in &names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// 解析命令对应的可执行文件路径：含路径分隔符的直接看文件，裸命令按本机检测目录查找。
pub fn resolve_command(command: &str) -> Option<PathBuf> {
    let cmd = command.trim();
    if cmd.is_empty() {
        return None;
    }
    let path = Path::new(cmd);
    if path.is_absolute() || cmd.contains('/') || cmd.contains('\\') {
        return path.is_file().then(|| path.to_path_buf());
    }
    ensure_shell_path_probe();
    if let Some(found) = find_in_dirs(cmd, base_search_dirs()) {
        return Some(found);
    }
    if let Ok(dirs) = SHELL_PATH_DIRS.read()
        && let Some(found) = find_in_dirs(cmd, &dirs)
    {
        return Some(found);
    }
    None
}

/// 检查命令是否在本机可执行（环境 PATH + 常见工具安装目录 + 登录 shell 的 PATH）。
pub fn command_on_path(command: &str) -> bool {
    resolve_command(command).is_some()
}

/// 供智能体子进程使用的 PATH：环境 PATH + 常见工具目录 + 登录 shell 解析出的 PATH。
pub fn agent_search_dirs() -> Vec<PathBuf> {
    ensure_shell_path_probe();
    let mut dirs = base_search_dirs().to_vec();
    if let Ok(shell) = SHELL_PATH_DIRS.read() {
        dirs.extend(shell.iter().cloned());
    }
    dedupe_dirs(dirs)
}

/// 官方注册表全部条目（原始顺序，含旧版兼容条目）。返回当前生效版本的快照。
pub fn registry_agents() -> Vec<RegistryAgent> {
    active_registry()
        .read()
        .map(|a| a.agents.clone())
        .unwrap_or_default()
}

/// 不含旧版/归档条目的可安装候选。
pub fn installable_registry_agents() -> Vec<RegistryAgent> {
    registry_agents()
        .into_iter()
        .filter(|a| !a.legacy)
        .collect()
}

/// 按 id 查一个注册表条目。
pub fn registry_agent(id: &str) -> Option<RegistryAgent> {
    registry_agents().into_iter().find(|a| a.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_parses_all_official_entries() {
        // 用内置快照断言，避免本机 ~/.markd/acp/registry.json 缓存更新后影响单测。
        let (agents, version) = builtin_registry();
        assert_eq!(version, "1.0.0");
        assert_eq!(agents.len(), 46, "内置官方注册表应有 46 条");
        let usable = agents.iter().filter(|a| !a.legacy).count();
        assert_eq!(usable, 44, "排除 2 个旧版兼容条目后应有 44 条");
        for want in [
            "Claude Agent",
            "Codex",
            "Gemini CLI",
            "GitHub Copilot",
            "Codebuddy Code",
            "Cursor",
            "Qoder CLI",
            "OpenCode",
            "Qwen Code",
            "Factory Droid",
            "Mistral Vibe",
            "Kimi Code",
            "Kiro CLI",
            "Cline",
            "goose",
            "Auggie CLI",
        ] {
            assert!(agents.iter().any(|a| a.name == want), "注册表应包含 {want}");
        }
    }

    #[test]
    fn every_bundled_registry_agent_has_official_icon() {
        let (agents, _) = builtin_registry();
        for agent in &agents {
            let svg = icon_svg(&agent.id).unwrap_or_else(|| panic!("缺少 {} 的官方图标", agent.id));
            let text = String::from_utf8_lossy(svg);
            assert!(text.contains("<svg"), "{} 的图标不是合法 SVG", agent.id);
        }
        // 别名 id 也能映射到对应官方图标（Copilot 配置 id 为 copilot）。
        let copilot = crate::types::AgentConfig::copilot();
        assert!(icon_svg_for_agent(&copilot).is_some());
    }

    #[test]
    fn registry_builds_launch_and_install_guidance() {
        let gemini = registry_agent("gemini").unwrap();
        assert_eq!(gemini.kind, RegistryInstallKind::Npx);
        assert_eq!(gemini.command, "npx");
        assert_eq!(
            gemini.args,
            vec![
                "-y".to_string(),
                "@google/gemini-cli@0.74.1".to_string(),
                "--acp".to_string()
            ]
        );
        assert!(
            gemini
                .install_hint
                .starts_with("npx -y @google/gemini-cli@")
        );
        assert!(gemini.detect_commands.iter().any(|c| c == "gemini"));

        // 本机已安装 gemini 命令时，生成配置应直接走该命令而不是 npx。
        let cfg = gemini.to_agent_config(Some("gemini"));
        assert_eq!(cfg.command, "gemini");
        assert_eq!(cfg.args, vec!["--acp".to_string()]);
        assert_eq!(cfg.id, "gemini");

        let fast = registry_agent("fast-agent").unwrap();
        assert_eq!(fast.kind, RegistryInstallKind::Uvx);
        assert!(fast.install_hint.starts_with("uvx fast-agent-acp=="));

        let amp = registry_agent("amp-acp").unwrap();
        assert_eq!(amp.kind, RegistryInstallKind::Binary);
        assert!(!amp.install_hint.is_empty(), "二进制条目应有下载地址");
    }

    #[test]
    fn malformed_registry_json_is_rejected() {
        assert!(parse_registry_json("not json").is_none());
        assert!(parse_registry_json("{}").is_none());
        assert!(parse_registry_json(r#"{"version":"1","agents":[]}"#).is_none());
        let ok = r#"{"version":"9","agents":[{"id":"x","name":"X","distribution":{"npx":{"package":"p","args":["--acp"]}}}]}"#;
        let (agents, version) = parse_registry_json(ok).unwrap();
        assert_eq!(version, "9");
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].command, "npx");
        assert_eq!(agents[0].install_hint, "npx -y p --acp");
    }

    #[test]
    #[ignore = "需要联网访问 ACP 官方 CDN；手动运行验证实时更新"]
    fn live_refresh_registry_fetches_official_registry() {
        let status = refresh_registry().expect("应能从官方 CDN 拉取注册表");
        assert_eq!(status.source, RegistrySource::Remote);
        assert!(
            status.agent_count >= 40,
            "条目数异常：{}",
            status.agent_count
        );
        assert!(status.updated_at.is_some());
        assert!(registry_agent("gemini").is_some());
    }

    #[test]
    fn registry_matches_existing_builtin_configs() {
        let cfg = crate::types::AcpConfig::default();
        for agent in cfg.agents.iter() {
            assert!(
                registry_agents().iter().any(|r| r.matches_config(agent)),
                "内置智能体 {} 应能对上注册表条目",
                agent.id
            );
        }
    }

    /// GUI 启动时拿不到用户 shell 的 PATH，常见安装目录必须显式覆盖（含 Kimi Code）。
    #[test]
    fn extra_tool_dirs_cover_kimi_code_installer_location() {
        let home = Path::new("/tmp/fake-home");
        let dirs = extra_tool_dirs_for(Some(home));
        assert!(
            dirs.contains(&home.join(".kimi-code/bin")),
            "应包含 Kimi Code 安装目录：{dirs:?}"
        );
        assert!(dirs.contains(&home.join(".local/bin")));
    }

    #[test]
    fn find_in_dirs_locates_command_in_kimi_dir() {
        let base = std::env::temp_dir().join(format!("markd-acp-dirs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let bin = base.join(".kimi-code/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("kimi"), b"#!/bin/sh\n").unwrap();
        let dirs = extra_tool_dirs_for(Some(&base));
        assert_eq!(find_in_dirs("kimi", &dirs), Some(bin.join("kimi")));
        assert!(find_in_dirs("definitely-missing-cmd", &dirs).is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn shell_path_output_is_parsed_between_markers() {
        let sep = if cfg!(windows) { ';' } else { ':' };
        let out = format!(
            "welcome{begin}/usr/bin{sep}/opt/homebrew/bin{sep}{sep}/usr/local/bin{end}tail",
            begin = "__MARKD_PATH__",
            end = "__MARKD_END__",
        );
        let dirs = parse_shell_path_output(&out);
        assert_eq!(
            dirs,
            vec![
                PathBuf::from("/usr/bin"),
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/usr/local/bin"),
            ]
        );
        assert!(parse_shell_path_output("no markers").is_empty());
    }
}
