//! 默认打开应用（文件关联）。
//!
//! 负责把 `.md` / `.markdown` 与 Markd 关联，并提供：
//! - 检查当前系统默认打开应用；
//! - 将用户勾选的扩展名设为 Markd 默认应用；
//! - 首次启动（等价于安装后的首次运行）自动尝试关联一次。
//!
//! 平台实现：
//! - macOS：LaunchServices（`LSSetDefaultRoleHandlerForContentType` + `lsregister`），仅在
//!   打包后的 `.app` 内生效，开发模式直接运行二进制时不会污染系统默认设置；
//! - Windows：写入 HKCU 下的 ProgID / Capabilities / Classes，并尝试清理受保护的
//!   UserChoice（Windows 10+ 可能拒绝，届时保留系统选择并在状态里如实反馈）；
//! - Linux：写入用户级 `.desktop`（若系统未安装）并调用 `xdg-mime default`。

use std::fmt;

/// 当前支持的 Markdown 扩展名（不带前导点，顺序与设置页一致）。
pub const MARKDOWN_EXTENSIONS: [&str; 2] = ["md", "markdown"];
/// macOS / Linux 桌面的文件名，也是 Linux 的 desktop id。
pub const APP_DESKTOP_ID: &str = "markd.desktop";
/// macOS Bundle Identifier，必须与 `packaging/macos/Info.plist` 保持一致。
pub const MAC_BUNDLE_ID: &str = "com.markd.editor";
/// Windows 下 Markd 注册的 ProgID，必须与安装器 `installer.nsi` 保持一致。
pub const WINDOWS_PROG_ID: &str = "Markd.md";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandlerState {
    /// 当前默认应用就是 Markd。
    Markd,
    /// 被其他应用占用，或尚未设置默认应用（`handler` 为 None）。
    Other,
    /// 查询失败 / 无法确定。
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionStatus {
    /// 不带点的扩展名，如 `md`。
    pub ext: String,
    pub state: HandlerState,
    /// 当前默认处理器的可读标识（bundle id / ProgId / desktop id），Markd 自身不填。
    pub handler: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssociationReport {
    pub items: Vec<ExtensionStatus>,
    /// 操作级错误（例如 xdg-mime 不存在、开发模式无法设置 macOS 默认应用）。
    pub error: Option<String>,
}

impl AssociationReport {
    pub fn all_markd(&self) -> bool {
        !self.items.is_empty() && self.items.iter().all(|s| s.state == HandlerState::Markd)
    }

    pub fn markd_count(&self) -> usize {
        self.items
            .iter()
            .filter(|s| s.state == HandlerState::Markd)
            .count()
    }

    /// 生成一句紧凑的中文状态描述，直接给设置页状态行展示。
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        for item in &self.items {
            let ext = format!(".{}", item.ext);
            parts.push(match item.state {
                HandlerState::Markd => format!("{ext} 已设为 Markd"),
                HandlerState::Other => match item
                    .handler
                    .as_deref()
                    .map(str::trim)
                    .filter(|h| !h.is_empty())
                {
                    Some(name) => format!("{ext} 当前由 {name} 打开"),
                    None => format!("{ext} 尚未设置默认应用"),
                },
                HandlerState::Unknown => format!("{ext} 状态未知"),
            });
        }
        let body = parts.join(" · ");
        match &self.error {
            Some(err) if body.is_empty() => err.clone(),
            Some(err) => format!("{body}（{err}）"),
            None => body,
        }
    }
}

impl fmt::Display for AssociationReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.summary())
    }
}

/// 按勾选状态整理本次要处理的扩展名（保序、去重）。
pub fn selected_extensions(md: bool, markdown: bool) -> Vec<&'static str> {
    let mut out = Vec::with_capacity(2);
    if md {
        out.push(MARKDOWN_EXTENSIONS[0]);
    }
    if markdown {
        out.push(MARKDOWN_EXTENSIONS[1]);
    }
    out
}

fn extension_status(ext: &str, state: HandlerState, handler: Option<String>) -> ExtensionStatus {
    ExtensionStatus {
        ext: ext.to_string(),
        state,
        handler,
    }
}

/// 检查指定扩展名当前的默认打开应用。
pub fn check(exts: &[&str]) -> AssociationReport {
    #[cfg(target_os = "macos")]
    {
        return macos::check(exts);
    }
    #[cfg(target_os = "windows")]
    {
        return windows::check(exts);
    }
    #[cfg(target_os = "linux")]
    {
        return linux::check(exts);
    }
    #[allow(unreachable_code)]
    AssociationReport {
        items: exts
            .iter()
            .map(|ext| extension_status(ext, HandlerState::Unknown, None))
            .collect(),
        error: Some("当前平台暂不支持自动设置默认打开应用".to_string()),
    }
}

/// 把本次勾选的扩展名设为 Markd 默认应用，并返回设置后的状态检查结果。
pub fn set_default(exts: &[&str]) -> AssociationReport {
    if exts.is_empty() {
        return AssociationReport {
            items: Vec::new(),
            error: Some("请先勾选至少一个格式".to_string()),
        };
    }
    #[cfg(target_os = "macos")]
    {
        return macos::set_default(exts);
    }
    #[cfg(target_os = "windows")]
    {
        return windows::set_default(exts);
    }
    #[cfg(target_os = "linux")]
    {
        return linux::set_default(exts);
    }
    #[allow(unreachable_code)]
    AssociationReport {
        items: exts
            .iter()
            .map(|ext| extension_status(ext, HandlerState::Unknown, None))
            .collect(),
        error: Some("当前平台暂不支持自动设置默认打开应用".to_string()),
    }
}

/// 安装后的首次启动调用：尝试把 `.md` 与 `.markdown` 关联到 Markd。
///
/// 只会由调用方在 `Config.file_assoc_initialized == false` 时执行一次，
/// 之后用户手动改回其他应用不会被 Markd 再次覆盖。
pub fn associate_on_first_launch() -> Result<(), String> {
    let report = set_default(&MARKDOWN_EXTENSIONS);
    if let Some(err) = report.error {
        return Err(err);
    }
    if report.all_markd() {
        Ok(())
    } else {
        Err(report.summary())
    }
}

// ============================================================ macOS

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use std::ffi::{CString, c_char, c_void};
    use std::path::{Path, PathBuf};

    const UTF8: u32 = 0x0800_0100;
    const ROLE_ALL: u32 = 0xFFFF_FFFF;
    const MD_UTI: &str = "net.daringfireball.markdown";
    const LSR_REGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

    #[allow(non_snake_case)]
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            c_str: *const c_char,
            encoding: u32,
        ) -> *const c_void;
        fn CFStringGetCString(
            s: *const c_void,
            buffer: *mut c_char,
            buffer_size: isize,
            encoding: u32,
        ) -> u8;
        fn CFRelease(cf: *const c_void);
    }

    #[allow(non_snake_case)]
    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn LSSetDefaultRoleHandlerForContentType(
            content_type: *const c_void,
            role_mask: u32,
            handler: *const c_void,
        ) -> i32;
        fn LSCopyDefaultRoleHandlerForContentType(
            content_type: *const c_void,
            role_mask: u32,
        ) -> *const c_void;
    }

    /// 带 `CFRelease` 的 CFString 句柄。
    struct CfString(*const c_void);

    impl CfString {
        fn new(s: &str) -> Result<Self, String> {
            let c = CString::new(s).map_err(|_| "字符串包含 NUL 字节".to_string())?;
            let ptr = unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8) };
            if ptr.is_null() {
                Err(format!("无法创建 CFString：{s}"))
            } else {
                Ok(Self(ptr))
            }
        }

        fn to_string(&self) -> Option<String> {
            let mut buf = [0u8; 1024];
            let ok = unsafe {
                CFStringGetCString(
                    self.0,
                    buf.as_mut_ptr() as *mut c_char,
                    buf.len() as isize,
                    UTF8,
                )
            };
            if ok == 0 {
                return None;
            }
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            String::from_utf8(buf[..end].to_vec()).ok()
        }
    }

    impl Drop for CfString {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) };
        }
    }

    fn uti_for(_ext: &str) -> &'static str {
        // Info.plist 的 UTImportedTypeDeclarations 把 .md 与 .markdown 都映射到同一个 UTI，
        // 所以设置/查询这个 UTI 就同时覆盖两个扩展名。
        MD_UTI
    }

    /// 当前可执行文件是否在 `.app` 包内；开发模式（cargo run / target/debug/markd）返回 None。
    fn current_app_bundle() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        exe.ancestors()
            .skip(1)
            .take(5)
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
            .map(Path::to_path_buf)
    }

    /// 让 LaunchServices 重新读取 `.app` 的 Info.plist，注册文档类型声明。
    fn register_bundle() -> Result<(), String> {
        let Some(bundle) = current_app_bundle() else {
            return Err(
                "当前是开发模式（未打包为 Markd.app），请运行打包后的应用再设置默认打开方式"
                    .to_string(),
            );
        };
        let status = std::process::Command::new(LSR_REGISTER)
            .arg("-f")
            .arg(&bundle)
            .status()
            .map_err(|e| format!("无法调用 lsregister 注册应用：{e}"))?;
        if !status.success() {
            return Err(format!("lsregister 注册应用失败（{}）", status));
        }
        Ok(())
    }

    fn default_handler(ext: &str) -> Result<Option<String>, String> {
        let uti = CfString::new(uti_for(ext))?;
        let ptr = unsafe { LSCopyDefaultRoleHandlerForContentType(uti.0, ROLE_ALL) };
        if ptr.is_null() {
            return Ok(None);
        }
        let owned = CfString(ptr);
        Ok(owned.to_string())
    }

    fn set_handler(ext: &str) -> Result<(), String> {
        let uti = CfString::new(uti_for(ext))?;
        let handler = CfString::new(super::MAC_BUNDLE_ID)?;
        let status = unsafe { LSSetDefaultRoleHandlerForContentType(uti.0, ROLE_ALL, handler.0) };
        if status == 0 {
            Ok(())
        } else {
            Err(format!("LaunchServices 返回错误码 {status}"))
        }
    }

    pub(super) fn check(exts: &[&str]) -> AssociationReport {
        let mut items = Vec::new();
        let mut error = None;
        for &ext in exts {
            match default_handler(ext) {
                Ok(Some(id)) if id == super::MAC_BUNDLE_ID => {
                    items.push(extension_status(ext, HandlerState::Markd, None));
                }
                Ok(Some(id)) => {
                    items.push(extension_status(ext, HandlerState::Other, Some(id)));
                }
                Ok(None) => {
                    items.push(extension_status(ext, HandlerState::Other, None));
                }
                Err(e) => {
                    error.get_or_insert(e);
                    items.push(extension_status(ext, HandlerState::Unknown, None));
                }
            }
        }
        AssociationReport { items, error }
    }

    pub(super) fn set_default(exts: &[&str]) -> AssociationReport {
        if let Err(e) = register_bundle() {
            return AssociationReport {
                items: exts
                    .iter()
                    .map(|ext| extension_status(ext, HandlerState::Unknown, None))
                    .collect(),
                error: Some(e),
            };
        }
        let mut error = None;
        for &ext in exts {
            if let Err(e) = set_handler(ext) {
                error.get_or_insert(e);
            }
        }
        let mut report = check(exts);
        if report.error.is_none() {
            report.error = error;
        }
        report
    }
}

// ============================================================ Windows

#[cfg(target_os = "windows")]
mod windows {
    use super::*;

    fn run_reg(args: &[&str]) -> Result<String, String> {
        let output = std::process::Command::new("reg")
            .args(args)
            .output()
            .map_err(|e| format!("无法调用 reg.exe：{e}"))?;
        if !output.status.success() {
            return Err(format!(
                "reg.exe 执行失败：{}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn reg_query(key: &str, value_name: Option<&str>) -> Result<Option<String>, String> {
        let mut args = vec!["query", key];
        match value_name {
            Some(name) => args.extend(["/v", name]),
            None => args.push("/ve"),
        }
        let out = match run_reg(&args) {
            Ok(out) => out,
            Err(_) => return Ok(None),
        };
        Ok(parse_reg_sz(&out, value_name.unwrap_or("(Default)")))
    }

    /// 从 `reg query` 输出中提取 `REG_SZ` 值。
    pub(super) fn parse_reg_sz(output: &str, value_name: &str) -> Option<String> {
        for line in output.lines() {
            let t = line.trim();
            if !t.starts_with(value_name) {
                continue;
            }
            if let Some(pos) = t.find("REG_SZ") {
                let v = t[pos + "REG_SZ".len()..].trim();
                return if v.is_empty() {
                    None
                } else {
                    Some(v.to_string())
                };
            }
        }
        None
    }

    fn reg_add(key: &str, value_name: Option<&str>, value: &str) -> Result<(), String> {
        let mut args = vec!["add", key];
        match value_name {
            Some(name) => args.extend(["/v", name]),
            None => args.push("/ve"),
        }
        args.extend(["/d", value, "/f"]);
        run_reg(&args).map(|_| ())
    }

    fn reg_delete_key(key: &str) {
        let _ = std::process::Command::new("reg")
            .args(["delete", key, "/f"])
            .output();
    }

    fn user_choice_key(ext: &str) -> String {
        format!(
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{ext}\UserChoice"
        )
    }

    fn query_handler(ext: &str) -> Result<Option<String>, String> {
        if let Some(prog_id) = reg_query(&user_choice_key(ext), Some("ProgId"))? {
            return Ok(Some(prog_id));
        }
        reg_query(&format!(r"HKCU\Software\Classes\.{ext}"), None)
    }

    pub(super) fn check(exts: &[&str]) -> AssociationReport {
        let mut items = Vec::new();
        let mut error = None;
        for &ext in exts {
            match query_handler(ext) {
                Ok(Some(prog_id)) if prog_id.eq_ignore_ascii_case(WINDOWS_PROG_ID) => {
                    items.push(extension_status(ext, HandlerState::Markd, None));
                }
                Ok(Some(prog_id)) => {
                    items.push(extension_status(ext, HandlerState::Other, Some(prog_id)));
                }
                Ok(None) => items.push(extension_status(ext, HandlerState::Other, None)),
                Err(e) => {
                    error.get_or_insert(e);
                    items.push(extension_status(ext, HandlerState::Unknown, None));
                }
            }
        }
        AssociationReport { items, error }
    }

    fn register_markd() -> Result<(), String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("无法获取当前程序路径：{e}"))?
            .to_string_lossy()
            .into_owned();
        let prog = WINDOWS_PROG_ID;
        let classes = format!(r"HKCU\Software\Classes\{prog}");
        reg_add(&classes, None, "Markdown Document")?;
        reg_add(
            &format!(r"{classes}\DefaultIcon"),
            None,
            &format!("\"{exe}\",0"),
        )?;
        reg_add(
            &format!(r"{classes}\shell\open\command"),
            None,
            &format!("\"{exe}\" \"%1\""),
        )?;

        // 让 Markd 出现在 Windows「默认应用 / 按文件类型选择默认应用」列表里。
        let caps = r"HKCU\Software\Markd\Capabilities";
        reg_add(caps, Some("ApplicationName"), "Markd")?;
        reg_add(
            caps,
            Some("ApplicationDescription"),
            "Markd Markdown 编辑器",
        )?;
        reg_add(&format!(r"{caps}\FileAssociations"), Some(".md"), prog)?;
        reg_add(
            &format!(r"{caps}\FileAssociations"),
            Some(".markdown"),
            prog,
        )?;
        reg_add(
            r"HKCU\Software\RegisteredApplications",
            Some("Markd"),
            r"Software\Markd\Capabilities",
        )?;
        Ok(())
    }

    pub(super) fn set_default(exts: &[&str]) -> AssociationReport {
        if let Err(e) = register_markd() {
            return AssociationReport {
                items: exts
                    .iter()
                    .map(|ext| extension_status(ext, HandlerState::Unknown, None))
                    .collect(),
                error: Some(e),
            };
        }
        let mut error = None;
        for &ext in exts {
            if let Err(e) = reg_add(
                &format!(r"HKCU\Software\Classes\.{ext}"),
                None,
                WINDOWS_PROG_ID,
            ) {
                error.get_or_insert(e);
                continue;
            }
            // Windows 10+ 的 UserChoice 带哈希保护，通常拒绝程序改写；尝试移除，
            // 成功时上面的 Classes 关联立即生效，失败则保留系统选择并在状态中反馈。
            reg_delete_key(&user_choice_key(ext));
        }
        let mut report = check(exts);
        if report.error.is_none() {
            report.error = error;
        }
        report
    }
}

// ============================================================ Linux

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::path::PathBuf;

    const MIME_TYPES: [&str; 2] = ["text/markdown", "text/x-markdown"];

    fn xdg_query_default(mime: &str) -> Result<String, String> {
        let output = std::process::Command::new("xdg-mime")
            .args(["query", "default", mime])
            .output()
            .map_err(|e| format!("无法调用 xdg-mime：{e}"))?;
        if !output.status.success() {
            return Err(format!(
                "xdg-mime 查询失败：{}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Ok(parse_xdg_default_output(&String::from_utf8_lossy(
            &output.stdout,
        )))
    }

    pub(super) fn parse_xdg_default_output(out: &str) -> String {
        out.lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("")
            .to_string()
    }

    pub(super) fn is_markd_handler(handler: &str) -> bool {
        handler == APP_DESKTOP_ID || handler.ends_with(&format!("/{APP_DESKTOP_ID}"))
    }

    fn query_handler() -> Result<Option<String>, String> {
        let mut last_err = None;
        for mime in MIME_TYPES {
            match xdg_query_default(mime) {
                Ok(h) if is_markd_handler(&h) => return Ok(Some(APP_DESKTOP_ID.to_string())),
                Ok(h) if !h.is_empty() => return Ok(Some(h)),
                Ok(_) => {}
                Err(e) => last_err = Some(e),
            }
        }
        if let Some(e) = last_err {
            return Err(e);
        }
        Ok(None)
    }

    fn exec_escape(path: &str) -> String {
        let escaped = path.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{escaped}\"")
    }

    fn user_desktop_path() -> Option<PathBuf> {
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|h| PathBuf::from(h).join(".local/share"))
            })?;
        Some(data_home.join("applications").join(APP_DESKTOP_ID))
    }

    fn system_desktop_exists() -> bool {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(d) = std::env::var_os("XDG_DATA_DIRS").filter(|v| !v.is_empty()) {
            dirs.extend(std::env::split_paths(&d));
        } else {
            dirs.push(PathBuf::from("/usr/local/share"));
            dirs.push(PathBuf::from("/usr/share"));
        }
        dirs.into_iter()
            .any(|d| d.join("applications").join(APP_DESKTOP_ID).is_file())
    }

    /// 系统尚未安装 desktop 文件（例如直接运行解压后的二进制）时，写一份用户级条目，
    /// 保证 xdg-mime 指向的 `markd.desktop` 真实存在、能被文件管理器识别。
    fn ensure_desktop_entry() -> Result<(), String> {
        if system_desktop_exists() {
            return Ok(());
        }
        let Some(path) = user_desktop_path() else {
            return Err("无法确定用户应用目录（XDG_DATA_HOME / HOME 均未设置）".to_string());
        };
        let exe = std::env::current_exe()
            .map_err(|e| format!("无法获取当前程序路径：{e}"))?
            .to_string_lossy()
            .into_owned();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建 {} 失败：{e}", parent.display()))?;
        }
        let content = format!(
            "[Desktop Entry]\nType=Application\nName=Markd\nComment=A Rust + egui Markdown editor\nIcon=markd\nExec={} %f\nTerminal=false\nCategories=Office;TextEditor;\nMimeType=text/markdown;text/x-markdown;\nKeywords=markdown;editor;\n",
            exec_escape(&exe)
        );
        std::fs::write(&path, content).map_err(|e| format!("写入 {} 失败：{e}", path.display()))?;
        Ok(())
    }

    fn xdg_set_default(mime: &str) -> Result<(), String> {
        let output = std::process::Command::new("xdg-mime")
            .args(["default", APP_DESKTOP_ID, mime])
            .output()
            .map_err(|e| format!("无法调用 xdg-mime：{e}"))?;
        if !output.status.success() {
            return Err(format!(
                "xdg-mime 设置失败：{}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Ok(())
    }

    pub(super) fn check(exts: &[&str]) -> AssociationReport {
        let mut items = Vec::new();
        let mut error = None;
        for &ext in exts {
            match query_handler() {
                Ok(Some(id)) if id == APP_DESKTOP_ID => {
                    items.push(extension_status(ext, HandlerState::Markd, None));
                }
                Ok(Some(id)) => {
                    items.push(extension_status(ext, HandlerState::Other, Some(id)));
                }
                Ok(None) => items.push(extension_status(ext, HandlerState::Other, None)),
                Err(e) => {
                    error.get_or_insert(e);
                    items.push(extension_status(ext, HandlerState::Unknown, None));
                }
            }
        }
        AssociationReport { items, error }
    }

    pub(super) fn set_default(exts: &[&str]) -> AssociationReport {
        if let Err(e) = ensure_desktop_entry() {
            return AssociationReport {
                items: exts
                    .iter()
                    .map(|ext| extension_status(ext, HandlerState::Unknown, None))
                    .collect(),
                error: Some(e),
            };
        }
        let mut error = None;
        for mime in MIME_TYPES {
            if let Err(e) = xdg_set_default(mime) {
                error.get_or_insert(e);
            }
        }
        let mut report = check(exts);
        if report.error.is_none() {
            report.error = error;
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_extensions_respects_checkboxes() {
        assert_eq!(selected_extensions(true, true), vec!["md", "markdown"]);
        assert_eq!(selected_extensions(true, false), vec!["md"]);
        assert_eq!(selected_extensions(false, true), vec!["markdown"]);
        assert!(selected_extensions(false, false).is_empty());
    }

    #[test]
    fn report_summary_covers_all_states_and_errors() {
        let report = AssociationReport {
            items: vec![
                extension_status("md", HandlerState::Markd, None),
                extension_status("markdown", HandlerState::Other, Some("Typora.app".into())),
            ],
            error: None,
        };
        assert_eq!(
            report.summary(),
            ".md 已设为 Markd · .markdown 当前由 Typora.app 打开"
        );
        assert!(!report.all_markd());
        assert_eq!(report.markd_count(), 1);

        let ok = AssociationReport {
            items: vec![
                extension_status("md", HandlerState::Markd, None),
                extension_status("markdown", HandlerState::Markd, None),
            ],
            error: None,
        };
        assert!(ok.all_markd());

        let failed = AssociationReport {
            items: Vec::new(),
            error: Some("系统不支持".into()),
        };
        assert_eq!(failed.summary(), "系统不支持");

        let other_none = AssociationReport {
            items: vec![extension_status("md", HandlerState::Other, None)],
            error: None,
        };
        assert_eq!(other_none.summary(), ".md 尚未设置默认应用");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_launchservices_query_is_available() {
        // 只读查询，不修改系统默认应用；验证 CoreServices FFI 链接与返回结构正常。
        let report = check(&MARKDOWN_EXTENSIONS);
        assert_eq!(report.items.len(), 2);
        assert!(
            report
                .items
                .iter()
                .all(|s| s.ext == "md" || s.ext == "markdown")
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn parse_reg_sz_reads_value_after_type() {
        let out = "\r\nHKEY_CURRENT_USER\\Software\\Classes\\.md\r\n    (Default)    REG_SZ    Markd.md\r\n\r\n";
        assert_eq!(
            windows::parse_reg_sz(out, "(Default)").as_deref(),
            Some("Markd.md")
        );
        let out2 = "    ProgId    REG_SZ    Typora.md\r\n";
        assert_eq!(
            windows::parse_reg_sz(out2, "ProgId").as_deref(),
            Some("Typora.md")
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn parse_xdg_default_trims_blank_lines() {
        assert_eq!(
            linux::parse_xdg_default_output("\n  markd.desktop  \n"),
            "markd.desktop"
        );
        assert_eq!(linux::parse_xdg_default_output("   \n"), "");
        assert!(linux::is_markd_handler("markd.desktop"));
        assert!(!linux::is_markd_handler("typora.desktop"));
    }
}
