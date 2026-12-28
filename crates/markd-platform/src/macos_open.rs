//! macOS Finder「右键 → 打开方式 / 双击关联文件」入口。
//!
//! Finder 不会把文件路径作为命令行参数传给进程，而是向 AppKit 派发打开文档事件。
//! winit 的 `NSApplicationDelegate` 没实现 `application:openFiles:` /
//! `application:openURLs:`，AppKit 默认转交给 `NSDocumentController`，于是弹出
//! “Markd cannot open files in the Markdown format”。
//!
//! 这里在启动最早阶段交换 `NSApplication setDelegate:`，在 winit 设置 delegate 的瞬间
//! 给 delegate 类动态补上这两个方法；收到的路径放入队列，由 `MarkdApp` 在下一帧通过
//! 正常的 `open_file` 流程打开（与拖入文件一致）。

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static PENDING: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
static WAKE_CTX: OnceLock<Mutex<Option<egui::Context>>> = OnceLock::new();

fn pending() -> &'static Mutex<Vec<PathBuf>> {
    PENDING.get_or_init(|| Mutex::new(Vec::new()))
}

fn wake_ctx() -> &'static Mutex<Option<egui::Context>> {
    WAKE_CTX.get_or_init(|| Mutex::new(None))
}

/// 注册用于唤醒重绘的 egui 上下文（由 `MarkdApp` 启动时调用）。
pub fn register_repaint_ctx(ctx: &egui::Context) {
    if let Ok(mut slot) = wake_ctx().lock() {
        *slot = Some(ctx.clone());
    }
}

/// 取出 Finder 通过「打开方式」传来的待打开文件。
pub fn take_pending_files() -> Vec<PathBuf> {
    pending()
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}

fn push_pending(paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    if let Ok(mut q) = pending().lock() {
        q.extend(paths);
    }
    if let Ok(slot) = wake_ctx().lock() {
        if let Some(ctx) = slot.as_ref() {
            ctx.request_repaint();
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::push_pending;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{class, msg_send, sel};
    use std::ffi::{c_char, CStr};
    use std::sync::atomic::{AtomicBool, Ordering};

    static SWIZZLED: AtomicBool = AtomicBool::new(false);

    unsafe extern "C" {
        fn object_getClass(obj: *mut AnyObject) -> *mut AnyClass;
        fn class_getInstanceMethod(cls: *mut AnyClass, name: Sel) -> *mut std::ffi::c_void;
        fn method_exchangeImplementations(m1: *mut std::ffi::c_void, m2: *mut std::ffi::c_void);
        fn class_addMethod(
            cls: *mut AnyClass,
            name: Sel,
            imp: Imp,
            types: *const c_char,
        ) -> bool;
    }

    unsafe fn ns_string_to_string(obj: *mut AnyObject) -> Option<String> {
        if obj.is_null() {
            return None;
        }
        let ptr: *const c_char = unsafe { msg_send![obj, UTF8String] };
        if ptr.is_null() {
            None
        } else {
            Some(unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned())
        }
    }

    unsafe fn collect_paths(array: *mut AnyObject, is_urls: bool) {
        if array.is_null() {
            return;
        }
        let count: usize = unsafe { msg_send![array, count] };
        let mut paths = Vec::new();
        for i in 0..count {
            let obj: *mut AnyObject = unsafe { msg_send![array, objectAtIndex: i] };
            if obj.is_null() {
                continue;
            }
            let path = if is_urls {
                let ns_path: *mut AnyObject = unsafe { msg_send![obj, path] };
                unsafe { ns_string_to_string(ns_path) }
            } else {
                unsafe { ns_string_to_string(obj) }
            };
            if let Some(p) = path.filter(|p| !p.is_empty()) {
                paths.push(std::path::PathBuf::from(p));
            }
        }
        push_pending(paths);
    }

    unsafe extern "C" fn application_open_files(
        _this: *mut AnyObject,
        _cmd: Sel,
        _sender: *mut AnyObject,
        files: *mut AnyObject,
    ) {
        unsafe { collect_paths(files, false) }
    }

    unsafe extern "C" fn application_open_urls(
        _this: *mut AnyObject,
        _cmd: Sel,
        _sender: *mut AnyObject,
        urls: *mut AnyObject,
    ) {
        unsafe { collect_paths(urls, true) }
    }

    unsafe fn patch_delegate(delegate: *mut AnyObject) {
        if delegate.is_null() {
            return;
        }
        let cls = unsafe { object_getClass(delegate) };
        if cls.is_null() {
            return;
        }
        let types = c"v@:@@";
        unsafe {
            class_addMethod(
                cls,
                sel!(application:openFiles:),
                std::mem::transmute::<
                    unsafe extern "C" fn(*mut AnyObject, Sel, *mut AnyObject, *mut AnyObject),
                    Imp,
                >(application_open_files),
                types.as_ptr(),
            )
        };
        unsafe {
            class_addMethod(
                cls,
                sel!(application:openURLs:),
                std::mem::transmute::<
                    unsafe extern "C" fn(*mut AnyObject, Sel, *mut AnyObject, *mut AnyObject),
                    Imp,
                >(application_open_urls),
                types.as_ptr(),
            )
        };
    }

    /// 在 winit 设置 NSApplication delegate 的瞬间同步补上 openFiles/openURLs，
    /// 否则 AppKit 在启动阶段（delegate 还没轮到 MarkdApp::new 时）就会把文件交给
    /// NSDocumentController，弹出 "cannot open files in the Markdown format"。
    unsafe extern "C" fn markd_set_delegate(
        app: *mut AnyObject,
        _cmd: Sel,
        delegate: *mut AnyObject,
    ) {
        unsafe {
            let _: () = msg_send![app, markd_setDelegate: delegate];
            patch_delegate(delegate);
        }
    }

    pub fn install() {
        if !SWIZZLED.swap(true, Ordering::Relaxed) {
            unsafe {
                let app_cls = class!(NSApplication) as *const AnyClass as *mut AnyClass;
                let types = c"v@:@";
                let added = class_addMethod(
                    app_cls,
                    sel!(markd_setDelegate:),
                    std::mem::transmute::<
                        unsafe extern "C" fn(*mut AnyObject, Sel, *mut AnyObject),
                        Imp,
                    >(markd_set_delegate),
                    types.as_ptr(),
                );
                let orig =
                    class_getInstanceMethod(app_cls, sel!(setDelegate:));
                let mine = class_getInstanceMethod(app_cls, sel!(markd_setDelegate:));
                if added && !orig.is_null() && !mine.is_null() {
                    method_exchangeImplementations(orig, mine);
                }
            }
        }
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if !app.is_null() {
                let delegate: *mut AnyObject = msg_send![app, delegate];
                patch_delegate(delegate);
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    pub fn install() {}
}

/// 安装 macOS「用 Markd 打开」文件接收器。
/// 非 macOS 为空实现，可安全地在入口处无条件调用。
pub fn install() {
    imp::install();
}
