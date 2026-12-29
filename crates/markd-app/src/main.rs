//! Author: aurelianus <aurelianus@126.com>

//! Markd —— 纯 Rust Markdown 编辑器入口。

// Windows 发布版声明为 GUI 子系统：不分配控制台，双击/快捷方式启动只有应用窗口，
// 也不会因为控制台被关掉而杀掉应用。debug 构建仍保留终端，方便看日志。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

/// 把图标编进二进制：Windows / Linux 的任务栏图标直接用它，
/// macOS 的 Dock 图标仍只认 .app 包里的 AppIcon.icns（系统不支持从可执行文件取图标）。
fn app_icon() -> egui::IconData {
    let bytes = include_bytes!("../../../assets/app-icon/icon.png");
    match image::load_from_memory(bytes) {
        Ok(img) => {
            let img = img.to_rgba8();
            let (width, height) = img.dimensions();
            egui::IconData {
                rgba: img.into_raw(),
                width,
                height,
            }
        }
        Err(_) => egui::IconData {
            rgba: Vec::new(),
            width: 0,
            height: 0,
        },
    }
}

fn main() -> eframe::Result<()> {
    // 打包成 .app 后没有终端，panic 会直接闪退、看不出原因。
    // 挂个钩子把信息与调用栈写进 ~/.markd/panic.log，方便事后排查。
    std::panic::set_hook(Box::new(|info| {
        use std::io::Write;
        let dir = std::env::var("HOME")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join(".markd");
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("panic.log"))
        {
            let _ = writeln!(f, "---- {info}");
            let _ = writeln!(f, "{}", std::backtrace::Backtrace::force_capture());
        }
    }));
    // `markd mcp-bridge`：作为 ACP Agent 启动的本地 MCP 工具子进程运行（不弹窗口）。
    // Agent 调用 markd_* 工具时，经本机回环连接主进程的编辑器桥，由主线程写入当前文档。
    if std::env::args().nth(1).as_deref() == Some("mcp-bridge") {
        markd_ui_acp::bridge::run_stdio_bridge();
        return Ok(());
    }
    // Finder 右键「打开方式 Markd」/ 双击关联文件不会走命令行参数，而是发送
    // kAEOpenDocuments Apple Event；必须在创建 NSApplication / 进入事件循环前接管。
    markd_ui::macos_open::install();
    let initial = std::env::args().nth(1).map(PathBuf::from);
    #[allow(unused_mut)]
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1300.0, 700.0])
        .with_min_inner_size([720.0, 480.0])
        .with_icon(app_icon())
        .with_title("Markd");
    // 让窗口内容延伸到标题栏下方，菜单栏这一行即充当自定义标题栏，
    // 系统红绿灯浮在最左侧、快捷按钮紧随其右。
    #[cfg(target_os = "macos")]
    {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        // 渲染后端统一为 wgpu（macOS / iOS 走 Metal，Windows 走 DX12/Vulkan，Linux 走 Vulkan），
        // 不再依赖 OpenGL / glow。eframe 侧关闭 default-features 后仅保留 wgpu 特性。
        renderer: eframe::Renderer::Wgpu,
        // 公式与图表把字形轮廓细分成 epaint Mesh 直接上 GPU：Mesh 顶点既不做 feathering
        // 也不做像素吸附，是这套 UI 里唯一依赖 MSAA 抗锯齿的内容。4x MSAA 继续保留，
        // 否则小字号公式边缘会出现锯齿。
        multisampling: 4,
        // 剪贴板快捷键由 Markd 自己接管（见 app::actions::handle_shortcuts）：
        // egui-winit 默认会把 ⌘/Ctrl+V 提前转成 Event::Paste，但剪贴板里只有
        // «class furl»（在 Finder / 桌面复制图片文件）时，文本与位图两条路都读不到，
        // 它会直接把这次粘贴按键吞掉，应用层根本收不到任何事件。关掉转换后原始
        // 按键会正常送到应用层，由我们识别图片文件并插入。
        clipboard_shortcuts: false,
        wgpu_options: {
            let mut cfg = eframe::WgpuConfiguration::default();
            // 性能优先：固定选高性能适配器（独显 / Apple Silicon Metal），并直接把
            // 适配器允许的全部 limits 交给设备，避免大纹理/大图集被默认上限卡住。
            cfg.surface = eframe::SurfaceConfig::HIGH_THROUGHPUT;
            if let eframe::egui_wgpu::WgpuSetup::CreateNew(ref mut setup) = cfg.wgpu_setup {
                setup.power_preference = eframe::wgpu::PowerPreference::HighPerformance;
                setup.device_descriptor =
                    std::sync::Arc::new(|adapter| eframe::wgpu::DeviceDescriptor {
                        label: Some("Markd wgpu device"),
                        required_features: eframe::wgpu::Features::empty(),
                        required_limits: adapter.limits(),
                        memory_hints: eframe::wgpu::MemoryHints::Performance,
                        ..Default::default()
                    });
            }
            cfg
        },
        ..Default::default()
    };
    eframe::run_native(
        "Markd",
        options,
        Box::new(move |cc| {
            markd_core_font::fonts::install(&cc.egui_ctx);
            spawn_core_font_download(cc.egui_ctx.clone());
            Ok(Box::new(markd_ui::app::MarkdApp::new(cc, initial.clone())) as Box<dyn eframe::App>)
        }),
    )
}

/// 核心字体（阿里巴巴普惠体 3.0、JetBrains Mono）都不随包分发。
/// 首次启动时在后台把缺的拉到 `~/.markd/fonts/`，校验通过后重新注册进 egui。
///
/// 失败不打断启动：正文回退到苹方 / 思源黑体 / 微软雅黑 / 系统中文兜底，
/// 代码回退到 Fira Code / Consolas / Menlo；用户可以在「设置 → 字体库」里
/// 看到失败原因并手动重试。
fn spawn_core_font_download(ctx: egui::Context) {
    // 核心字体都齐了就别白起线程。
    if markd_core_font::font_download::all_installed() {
        return;
    }
    std::thread::Builder::new()
        .name("markd-font-download".to_string())
        .spawn(move || {
            // 进度由 `font_download` 写进全局状态，设置页轮询即可，这里不需要回调。
            let mut noop = |_: usize, _: u64, _: u64| {};
            if let Err(e) = markd_core_font::font_download::download_and_install(&ctx, &mut noop) {
                eprintln!("核心字体下载失败：{e}");
            }
            ctx.request_repaint();
        })
        .ok();
}
