# Markd

[![License: PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/License-PolyForm_Noncommercial_1.0.0-blue)](./LICENSE)
[![CI](https://github.com/whboy10000/markd/actions/workflows/ci.yml/badge.svg)](https://github.com/whboy10000/markd/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/whboy10000/markd?display_name=tag&sort=date)](https://github.com/whboy10000/markd/releases/latest)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)](#快速开始)

**简体中文** · [English](README.en.md) · [用户手册](docs/MANUAL.md) · [已知限制](docs/MANUAL.md#20-已知限制)

纯 Rust + egui 从零实现的桌面 Markdown 编辑器。不套 Web 内核，不用 Tauri/Electron，不依赖现成的编辑器组件——从 Markdown 解析、公式与图表绘制，到 PDF 排版与屏幕上的每一个像素，都由 Markd 自己完成。

![Markd 浅色主题](assets/screenshots/main-light.png)

*浅色主题：标签栏、工具条选项卡、内容提示框与紧凑表格*

![Markd 深色主题](assets/screenshots/main-dark.png)

*深色主题：同一份文档，主题同时驱动正文、工具条与表格配色*

## 目录

- [为什么是 Markd](#为什么是-markd)
- [核心概念：Hybrid View](#核心概念hybrid-view)
- [功能一览](#功能一览)
- [导出与发布](#导出与发布)
- [快速开始](#快速开始)
- [快捷键](#快捷键)
- [架构](#架构)
- [性能：1000 万字单文件实测](#性能1000-万字单文件实测)
- [配置、字体与本地备份](#配置字体与本地备份)
- [构建与发布](#构建与发布)
- [许可](#许可)

## 为什么是 Markd

| 维度 | Markd | Electron / WebView 编辑器 |
| --- | --- | --- |
| 启动体积 | 单文件可执行，安装包 8–19 MB | 100 MB+，捆绑 Chromium |
| 内存占用 | 原生 GUI，几十 MB | 一个 Chromium 进程起步 |
| 渲染 | egui 立即模式，GPU 直出 | DOM + CSS 排版，间接层叠 |
| 长文档 | 1000 万字单文件可编辑（静置帧 18.6 ms） | 滚动 / 输入卡顿常见 |
| 解析 | 自研 AST，源码无损往返 | 经 HTML 中间层，格式易漂移 |
| 导出 | 自包含 HTML、浏览器打印、Pandoc 与**内置自研 PDF 引擎** | 通常依赖外部工具或打印对话框 |

几个值得单独一提的设计取舍：

- **源码是唯一真相**：文档始终是普通 `.md`，折叠、样式、思维导图配置都写在标准 Markdown / HTML 里，不塞私有二进制。
- **不依赖网络即可工作**：公式、Mermaid、思维导图与自研 PDF 全部本地绘制；字体与 Typst 引擎按需下载而非随包捆绑。
- **数据与备份全在本地**：配置在 `~/.markd/`，版本备份走 SQLite + zstd 差量快照，零云依赖。
- **原生 IPv4 / IPv6 双栈（创新点）**：不是等 IPv6-only 环境倒逼，而是从网络基础层原生双栈——统一出站 HTTP、短建连超时快速回退、可配置 IPv6 连通性自检与设置页状态提示，纯 IPv4 与纯 IPv6 环境都能直接使用。

## 核心概念：Hybrid View

**当前块显示源码，其余块实时渲染。** 点击任意段落进入编辑态，那一块变回 Markdown 源码供你精确修改字符；焦点移开，立即回到富文本。既有 Typora 式 WYSIWYG 的直观，又不会被自动格式化「吃掉」源文件里的细节——缩进、空行、原始标记顺序都原样保留。

跨块拖选时活动块保持编辑态，布局不跳动；行内代码、颜色、批注等标记在编辑态按需露出，光标依旧按源码字符下标工作。

## 功能一览

| 模块 | 一句话 | 关键能力 |
| --- | --- | --- |
| 编辑与语法 | 全量块级所见即所得，源码无损往返 | 标题 / 列表 / 表格 / 代码 / 公式 / 批注 / 内嵌 HTML / 提示框 |
| 图片与图床 | 粘贴即插，一键上云 | 手柄缩放、本地 / 云端 / 共存三档、8 家图床 |
| 公式与图表 | 全部本地自绘，零 Web 依赖 | RaTeX 公式、25+ Mermaid、原生思维导图画布 |
| 代码与工作区 | 从单文件到文件夹项目 | 460+ 语言别名、双链关系图、全文搜索、版本备份 |
| 导航与写作 | 快进快出，专注长文 | 大纲 / 命令面板 / 锚点、F8 专注 / F9 打字机、PTY 终端 |
| 外观与设置 | 明暗主题驱动全局配色 | 14 项颜色覆盖、7 类偏好设置、220+ 内置 SVG 图标 |
| 网络与 IPv6 | 原生双栈，IPv6 不通自动回退 | 全链路双栈 HTTP、IPv6 状态自检、双栈监听基础层 |

### 编辑与 Markdown 语法

- **块级**：ATX / Setext 标题、段落、引用与嵌套引用、有序 / 无序 / 嵌套 / 任务列表、GFM 表格（含对齐与图形化增删行列）、围栏代码块与代码组、数学公式、Mermaid、思维导图、图片、附件卡片（独占一段的 PDF / Word / Excel 链接）、脚注、YAML Front Matter、`[TOC]` 目录。
- **行内**：加粗、斜体、下划线、删除线、`==高亮==`、行内代码、链接、图片、上下标、自动链接、`[^1]` 脚注自动编号。
- **内嵌 HTML**：`<span style>` 颜色字号、`<div style>` 背景框、`<br>` 换行、`<hr>` 分割线、`<span data-note>` 批注；工具条「换行」在段落与表格单元格插真实换行，在标题 / 引用 / 列表插 `<br>`。
- **提示与批注**：`> [!NOTE]` / `[!TIP]` / `[!IMPORTANT]` / `[!CAUTION]` / `[!WARNING]` 五种 GitHub 风格提示框，编辑态回车自动续 `> `；`<span data-note="说明文字" data-tag="标签">正文</span>` 渲染为虚线下划线 + 悬停气泡，导出 HTML 带同款纯 CSS 交互（无需脚本）。
- **复制与粘贴**：右键「复制为 / 粘贴为」覆盖 Markdown、纯文本与 HTML；30+ 快捷键，`F1` 随时速查。

### 图片与图床

- **插入与缩放**：粘贴截图、菜单 / `Cmd + Ctrl + I`、拖拽文件；拖动右下角手柄缩放，宽度以 `{width=N}` 写回源码。
- **三档模式**：本地 / 云端 / 两者共存。共存时先本地可见、后台上传成功后换公网 URL，也可选择保留本地链接。
- **八家图床**：GitHub、Gitee、阿里云 OSS、七牛云 Kodo、火山引擎 TOS、百度智能云 BOS、华为云 OBS、腾讯云 COS；路径模板支持 `{year}` `{month}` `{day}` `{random}` `{filename}` 等占位符。
- **批量上云**：右键单张图片「上传到云端 / 上传覆盖」，工具页「图片上云」一键把全文本地图片换成长期有效的公网链接。

### 公式、图表与思维导图

- **公式**：行内 `$...$`、块级 `$$...$$`、围栏 `math`；行内按基线对齐，块级居中、超宽等比缩小。RaTeX 排版 → lyon 细分 → epaint `Mesh` 直上 GPU，**无 PNG、无纹理上传、无位图缓存**，形状按「公式串 × 字号 × 显示模式」缓存；另有公式工作室提供模板与实时预览。
- **Mermaid**：25+ 种图（flowchart / sequence / gantt / mindmap / sankey / kanban / C4 等）全部自绘，不调用 mermaid.js。
- **思维导图**：插入 → 思维导图打开可拖动、可缩放的画布编辑器，左侧缩进大纲、右侧实时预览；点选、双击改字、拖动节点自动吸附到兄弟槽位重排，支持向右 / 向左 / 双侧布局、**35 种节点形状**、51 套配色、字号 / 填充 / 边框 / 连线样式、画布背景与水印、外框 / 标注 / 概要 / 关系线，以及大纲折叠。文档里仍是一个普通的 `mindmap` 围栏（写 `mermaid` 也认）：

````markdown
```mindmap
mindmap
@style layout=both theme=ocean font=14
    root((Markd))
        编辑
            Hybrid View
            批注
        导出
            HTML
            PDF
```
````

![原生思维导图编辑器](assets/screenshots/mindmap.png)

可导出 PNG / JPG / SVG / PDF，也可导成大纲、表格、FreeMind (.mm)、Markdown、OPML 或可导入 PPT 的缩进文本。

### 代码与工作区

- **代码高亮**：自研词法着色，10 个配色族、多种行 / 块注释语法、十几种语言专用关键字表；460+ 语言别名下拉（点哪写哪进围栏，别名高亮等价），一键复制、按行数自动调宽的 VS Code 风格行号栏与当前行高亮。代码块外壳与内卡统一主题底色（浅色 `#EDF1FD`、深色 `#0D1427`），可自定义覆盖。
- **文件夹工作区**：4000 文件 / 6 万条目兜底扫描，配大纲跳转、`Cmd/Ctrl + Shift + O` 快速打开、`[[wiki-link]]` 双链关系图、全文搜索、写作统计、本地版本备份与恢复、拖拽打开。

### 导航与写作模式

- **导航**：大纲、命令面板（`Cmd/Ctrl + P`）、文档内查找 / 替换、工作区全文搜索、双向链接关系图；插入 → 锚点按 GitHub 规则生成标题 slug，支持本文 / 跨文件 / 自定义 id 与手写 `<a id="…">`，HTML 导出与 `[TOC]` 共用同一套锚点分配。
- **写作**：源码模式、专注模式 `F8`（只高亮当前段落）、打字机模式 `F9`（编辑行居中）、可配置间隔的自动保存。
- **PTY 终端**：`Cmd/Ctrl + J` 开关，支持彩色输出与备用屏（vim / less / htop），面板缩放自动同步行列（`SIGWINCH`）；终端聚焦时除 `Cmd/Ctrl + J` 外的应用快捷键让位给 shell。

### 外观与设置

浅色 / 深色两套主题同时驱动正文、语法与公式配色，14 项颜色可逐项覆盖；代码块、代码组与自研 PDF 导出共用同一套代码盒底色。偏好设置分 **通用 / 外观 / 编辑器 / 文件 / 图像 / Markdown / 导出** 七类，支持搜索、开关与「恢复默认」。macOS 原生菜单栏 + 自定义标题栏，220+ SVG 图标编译期嵌入、运行时一次栅格化。

### 网络与 IPv6 双栈

**把 IPv4 / IPv6 双栈做成桌面编辑器的原生能力，而不是补丁式兼容**，是 Markd 在本地优先编辑器里的一个差异化创新点：

- **统一双栈基础设施**：独立 `markd-core-net` crate 集中管理网络策略——所有出站 HTTP 显式启用 `IpFamily::Any`（同时解析 A / AAAA），并把单地址建连超时收紧到 3 秒；IPv6 路由不通或黑洞时快速回退 IPv4，不会被单一协议族拖慢。云端补全、ACP、账号服务、图床、云盘、字体与排版引擎下载、公式 OCR 等全部出站链路共用这一策略。
- **纯 IPv6 环境可用**：联网状态探测同时覆盖 IPv4 / IPv6 公共目标，纯 IPv6 机器不再被误判离线；FTP 保留 IPv6 解析与 EPSV 被动模式，并将控制连接建连上限收紧到 3 秒。
- **双栈监听能力**：提供 `bind_dual_stack`（绑定 `[::]:port` 并显式关闭 `IPV6_V6ONLY`，让 IPv6 与 IPv4 映射连接共用同一端口；系统不支持 IPv6 时回退 IPv4），可供本地预览 / 局域网协作等本地服务复用；仅限本机回环的内部 IPC（如 ACP 桥接）仍保持 `127.0.0.1`，不扩大暴露面。
- **状态透明、可配置**：设置 → 常规 → 网络协议展示三种状态（IPv6 已启用 / IPv6 未就绪（当前 IPv4）/ 当前使用 IPv4），探测在后台线程执行，不阻塞界面。检测地址默认 `[2400:3200::1]:443`，可改为任意 `[IPv6]:端口`、裸 IPv6 或能解析出 AAAA 记录的主机名并持久化；探测失败不影响主功能，版本行明确标注「支持 IPv6」。

## 导出与发布

Markd 提供四条互补的导出链路，按需求选择：

| 链路 | 入口 | 依赖 | 适合场景 |
| --- | --- | --- | --- |
| **自包含 HTML** | `Cmd/Ctrl + Shift + E` | 无 | 分享给非技术同事，或浏览器直接打印 |
| **PDF 导出（浏览器打印）** | 工具页「PDF 导出」 | 本机 Chrome / Edge / Chromium | 需要精细控制页眉页脚、页码、纸张、页边距与字体 |
| **自研 PDF** | 工具页「自研PDF」 | 无（纯 Rust 内置排版） | 按编辑态所见即所得样式直接排版，支持背景水印与元数据 |
| **Pandoc 导出** | 工具页「Pandoc 导出」 | 外部 Pandoc（未安装时引导安装）；PDF 需额外排版引擎 | Word / EPUB / LaTeX / 约 55 种格式，或用 Typst / XeLaTeX 做学术排版 |

- **自包含 HTML**：CSS、公式、代码高亮、Mermaid、表格样式全部内联，无外部资源依赖；可设置「导出 HTML 时内嵌图片」（把本地图片转 data URI）与「导出完成后打开文件」。独占一段的附件链接导出成带「下载 / 新标签页打开」的附件条，B 站视频围栏导出成可播放的 `<iframe>`，本地绝对路径转成 `file://`。
- **PDF 导出（工具页）**：点击后弹出与主题一致的配置窗口，可设置**导出路径**（默认与当前文档同名同目录，支持「浏览…」）、**纸张**（A4 / A3 / Letter / Legal / B5）、**方向**、**缩放**、**四边页边距**（含四边同步与紧凑 / 标准 / 宽松预设）、**字体**（预置栈或自定义 CSS `font-family`）、**正文字号与行距**、**页眉与页脚**、页眉字号、是否包含目录与打印背景，并附纸面预览。页眉页脚支持 `{title}`、`{date}`、`{page}`、`{total}` 四个占位符，每页重复显示。确认后由浏览器通过 CDP `Page.printToPDF` 打印（真实逐页页码与书签大纲，老版本浏览器自动降级为命令行打印）；配置保存在 `~/.markd/pdf_export.json`。
- **自研 PDF**：不依赖外部浏览器，弹窗配置纸张、方向、页边距、主题背景、页眉页脚、页码、背景水印与 PDF 元数据（标题 / 作者 / 主题 / 关键词），并设超时与最大页数 / 图片边长保护；选项保存在 `~/.markd/self_pdf.json`。排版引擎在 `markd-core-pdf` 中实现，代码块、公式、表格与主题配色按编辑态样式直接绘制。
- **Pandoc 导出**：配置窗口按「文字处理 / 演示文稿 / 网页 / 电子书 / 标记语言 / 学术与排版 / 数据与 AST / Wiki」分组选择约 55 种输出格式，填写保存目录与文件名。右列可配置**导出属性**：生成目录（`--toc`）、标题自动编号（`--number-sections`）、折行方式（`--wrap`）、资源搜索路径（`--resource-path`）、追加的额外参数；窗口下方给出格式、目标路径、属性与引擎的导出预览。除目录与文件名外，配置保存在 `~/.markd/pandoc_export.json`。
- **Pandoc 导出 PDF 的引擎选择**：可选首选引擎（自动 / Typst / XeLaTeX / WeasyPrint），优先级 **Typst > XeLaTeX > WeasyPrint**。检测到缺失时给出明确三选一——**一键安装 Typst**、**手动安装 / 选择本地引擎**、**暂不安装**（不装引擎也可改用工具页「PDF 导出」或先导出 HTML）。自动安装从官方 Releases 下载对应平台包，按固定 SHA-256 校验后解压到用户目录，写入「偏好设置 → 导出 → PDF 排版引擎路径」，并以 `--pdf-engine=<绝对路径>` 显式传给 Pandoc；安装或手动指定成功后保留本次导出属性并自动继续导出。用 Typst 排版含图片的文档时会自动追加 `--pdf-engine-opt=--root=/`，避免 Pandoc 抽取到系统临时目录的绝对路径被 Typst 当成项目根相对路径而报 `file not found`；若已自定义 `--pdf-engine-opt=--root=...` 则不重复追加。

## 快速开始

从 [Releases](https://github.com/whboy10000/markd/releases/latest) 下载对应安装包：

| 平台 | 文件 | 说明 |
| --- | --- | --- |
| macOS | `Markd-*-macos-intel.dmg` / `apple-silicon.dmg` / `universal.dmg` | 拖进 Applications；首次运行若提示「无法验证开发者」：`xattr -d com.apple.quarantine /Applications/Markd.app` |
| Windows | `Markd-*-windows-amd64-setup.exe` / `windows-arm64-setup.exe`（NSIS），以及同名 `.msi`（x64 / ARM64） | 安装向导可选目录，自动创建开始菜单与桌面快捷方式；MSI 适用于批量部署 |
| Linux | `Markd-*-linux-amd64.*` / `linux-arm64.*`：`.deb` / `.rpm` / `.tar.gz` / `.pkg.tar.zst`（Arch） | `sudo dpkg -i Markd-*.deb`、`sudo rpm -i Markd-*.rpm` 或 `sudo pacman -U Markd-*.pkg.tar.zst`；也可直接解压 `.tar.gz` |

三个平台的安装包都**不内置 Pandoc**（GPL 许可的独立程序）：首次使用「Pandoc 导出」时会自动检测，未安装则弹出引导页，可从 Pandoc 官网下载安装或选择本地可执行文件；安装包不含任何字体文件。

从源码运行需要 **Rust 1.85+**（workspace 使用 `edition = "2024"`）：

```bash
cargo run -p markd                      # 直接启动
cargo run -p markd -- path/to/note.md   # 打开指定文档
cargo build --release -p markd          # 产物：target/release/markd
```

Linux 构建依赖：

```bash
sudo apt-get install -y libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev \
  libxcb-xfixes0-dev libxrandr-dev libxi-dev libgl1-mesa-dev libegl1-mesa-dev \
  libwayland-dev libgtk-3-dev
```

## 快捷键

完整清单见 [用户手册 §14](docs/MANUAL.md#14-快捷键总表)，`F1` 在应用内也可随时查看。

| 快捷键 | 功能 |
| --- | --- |
| `Cmd/Ctrl + N` / `O` / `S` | 新建 / 打开 / 保存 |
| `Cmd/Ctrl + Shift + O` / `P` | 快速打开 / 命令面板 |
| `Cmd/Ctrl + Shift + S` / `E` | 另存为 / 导出 HTML |
| `Cmd/Ctrl + 0 … 6` | 段落 / 一至六级标题 |
| `Cmd/Ctrl + B` / `I` / `U` | 加粗 / 斜体 / 下划线 |
| `Cmd/Ctrl + Shift + H` | 高亮 `==…==` |
| ``Cmd/Ctrl + Shift + ` `` | 行内代码 |
| `Cmd/Ctrl + K` | 插入链接（弹窗填地址） |
| `Cmd/Ctrl + F` | 文档内查找 / 替换 |
| `Cmd/Ctrl + Z` / `Shift + Z` | 撤销 / 重做 |
| `Cmd + Option + C` / `B` | 代码块 / 公式块 |
| `Cmd + Option + T` / `Q` | 表格 / 引用 |
| `Cmd + Option + O` / `U` / `X` | 有序 / 无序 / 任务列表 |
| `Cmd/Ctrl + /` 或 `Cmd/Ctrl + E` | 切换源码模式 |
| `F8` / `F9` | 专注 / 打字机模式 |
| `Cmd/Ctrl + Shift + L` | 显示 / 隐藏侧边栏 |
| `Cmd/Ctrl + J` | 显示 / 隐藏终端 |
| `Cmd/Ctrl + ,` | 偏好设置 |
| `F1` | 快捷键一览 |

## 架构

Cargo workspace（41 个 crate），依赖整体向下、无循环，但有 3 处跨层例外（`markd-core-pdf` 复用 UI 绘图、`markd-ui-editor` 依赖 `markd-platform`、`markd-core-ast → markd-core-math → markd-core-theme`；详见 [AGENTS.md](AGENTS.md)）。下面按**职责分层**列出，表示各层角色而非严格的父子依赖树：

```text
markd (bin, markd-app)             入口、图标资源与系统事件
└─ markd-ui                        app / 窗口编排 / 全局动作分发
   ├─ 编辑与渲染   markd-ui-editor、markd-ui-render、markd-ui-code、markd-ui-table、
   │              markd-ui-livetable、markd-ui-shared
   ├─ 图形与图表   markd-ui-mindmap、markd-ui-chart、markd-ui-mermaid、
   │              markd-ui-architecture
   ├─ 功能面板     markd-ui-features、markd-ui-settings、markd-ui-terminal、
   │              markd-ui-image-insert、markd-ui-gitgraph、markd-ui-selbar、
   │              markd-ui-clipboard、markd-formula-ocr
   ├─ 基础组件     markd-ui-icons、markd-ui-color-picker、markd-ui-emoji
   ├─ 平台与字体   markd-platform、markd-core-font
   └─ 业务门面     markd-core
      ├─ 解析与主题 markd-core-ast → markd-core-math → markd-core-theme
      ├─ 文档与命令 markd-core-document、markd-core-command
      ├─ 网络基础   markd-core-net（IPv4/IPv6 双栈 HTTP、IPv6 自检、双栈监听）
      └─ 资源与导出 markd-core-media、markd-core-export、markd-core-pandoc、
                    markd-core-backup、markd-core-remote

markd-core-pdf                     自研 PDF 排版引擎：由 markd-ui 直接调用，
                                   位于 markd-core 之上，复用 markd-ui-chart /
                                   markd-ui-code / markd-ui-architecture 绘制所见即所得页面
```

各层职责：

| 层 | 职责 |
| --- | --- |
| `markd-app` / `markd-ui` | 入口、窗口与菜单、标签页、工具条、对话框与全局动作分发 |
| `markd-ui-*` | 编辑器视口、Hybrid View、渲染、语法高亮、表格与活表、拾色器、表情与选中工具条、思维导图、图表、设置、终端、图床与功能面板 |
| `markd-core-pdf` | 纯 Rust 自研 PDF 排版与绘制（文本、表格、代码块、公式、图片、水印），与 `markd-ui` 一样是 `markd-core` 的上层消费者 |
| `markd-formula-ocr` | Pix2Text-MFR 1.5 / ONNX Runtime 公式识别与识别弹窗 |
| `markd-core` | 业务门面，聚合解析、文档模型、命令、导出、媒体、Pandoc、备份与主题子 crate |
| `markd-core-*` 基础层 | `ast`（解析与无损往返）、`math`（公式引擎与公式库）、`theme`（配色）、`font`（字体）、`net`（IPv4/IPv6 双栈 HTTP、IPv6 连通性自检与双栈监听）、`backup`（本地版本备份）、`remote`（远程连接） |
| `markd-platform` | 原生菜单栏、文件关联、macOS 打开事件与显示器物理尺寸换算 |

## 性能：1000 万字单文件实测

**统计口径**：状态栏与写作统计里的「字符」= 各块**剥掉 Markdown 标记后**的非空白字符数（1000 万字混排语料：文件 10,000,045 Unicode 字符 / 18.5 MB，统计字符 5,946,715，约 59.5%）；「字数」= 按空白切词的词数 + 每个 CJK 字符计 1。

压测语料：10,000,045 Unicode 字符 / 18.5 MB / 241,046 个块 / 6,345 个标题（标题、段落、表格、代码块、公式、Mermaid 混排）。同一份语料（macOS x86_64，release 构建，视口宽 1280、ppf=2.0；2026-12-27 实测，测试机负载偏高，绝对耗时含系统波动，重点看量级与趋势）：

| 场景 | 优化前 | 现在 |
| --- | --- | --- |
| 冷启动首帧 | 13,862.9 ms | **132 ms**（自动生成语料 180 ms） |
| 静置一帧 | 5,703.8 ms（最差 9,042.6） | **18.6 ms**（最差 30.4） |
| 滚动一帧 | 3,864.4 ms（最差 8,446.7） | **29.4 ms**（最差 54.8） |
| 敲字一帧 | 3,471.1 ms（最差 3,583.0） | **36.3 ms**（最差 59.1） |
| 源码模式首帧 / 静置 / 滚动 | 冷首帧 6.6 s | **219 / 10.7 / 0.7 ms**（自动生成语料 306 / 6.8 / 0.7 ms） |
| 侧栏大纲首帧 / 静置 / 滚动 | — | **432 / 12.6 / 5.6 ms**（6,345 个标题，静置 44 个图元） |
| 每帧绘制图元 | 754,878 | **237**（4511 顶点，三角化 0.9 ms） |
| 打开流水线 | 读盘 44 + 解析 1,246 + 大纲 9.2 + 统计 290 ms | 整读 51 + 解析 **1,576** + 大纲 18.8 + 统计 0.0 ms；mmap 打开 **495 ms** |
| 导出 HTML | — | **5.8–5.9 s**（产出 30.8 MB） |
| 查找（全文扫一遍，并行 / 串行） | 216 ms（串行） | **25–37 ms / 216 ms** |
| 撤销 60 步 | — | 撤销栈仅 **5.7 KB**，全部撤销 **0.8 ms** |

每帧成本与文档总长无关，靠这几件事做到：

| 手段 | 关键数据 |
| --- | --- |
| 块排版表 + 视口裁剪，上下各留 24 块余量，高度用实测值自我收敛 | 静置 18.6 ms、滚动 29.4 ms |
| 打开时全文并行解析一次，此后按键只重解析当前块；大文件走 mmap | mmap 打开 495 ms；纯 `ast::parse` 约 0.5–1.6 s（随负载波动） |
| 撤销栈存 splice 差量（块号 + 旧文本 + 新文本），仅整篇替换退化为快照 | 200 条记录 3,300 MB → 0.09 MB；60 步差量 5.7 KB，全部撤销 0.8 ms |
| 统计按块增量求和，改一块只算一块 | 290 ms → 0.0 ms |
| 搜索按块分片并行（线程数取 `min(核数, 8)`），结果与串行逐字节一致 | 93.9 ms → 25–37 ms（串行 216 ms） |
| 语法高亮只作用可见块 | 暖帧 63.0 ms → 1.4 ms（10 万字语料，旧基线） |
| 源码模式按文档修订号缓存，并只排版视口附近约 200 行、上下占位撑开滚动区 | 冷首帧 6.6 s → **219 ms**；静置 10.7 ms、滚动 0.7 ms；整篇 `set_source` 兜底约 2.7–2.9 s |
| 侧栏虚拟列表 | 6,345 标题首帧 432 ms、静置 12.6 ms、滚动 5.6 ms |
| 显式宽度排版、图标一次栅格化、RaTeX 零栅格化 | 三项成本与规模无关 |
| 思维导图按「子树指纹」缓存布局，只重算改动分支，静止时不请求重绘 | 改一个节点只重排所在分支 |
| 工作区懒加载，仅在面板打开时后台扫描 | 启动不同步扫盘 |
| dev 构建只给依赖开 `opt-level = 3` | `cargo run` 可日用，自身仍可断点 |

块类型成本差异明显：同规模下富文本约 4.4 µs/块、公式约 3.0 µs/块、代码约 7.3 µs/块、表格约 27.7 µs/块（表格含多行控件，最贵）。

**真实文档拖入**：仓库自带夹具 `test_docs/markd-1000万字.md`（24.8 MB、460,319 块 / 43,488 个大纲项）按 16 ms/帧驱动完整 `MarkdApp::ui` 链路，冷态拖入 → 可交互 **1,204.7 ms**，热态 **716–780 ms**，挂载后首帧 13.7–23.9 ms；加载期间进度卡片始终可响应，不冻结。测试环境 load average 38–47，且只驱动应用逻辑帧，真实 GUI 需再叠加几毫秒到几十毫秒的 GPU 呈现延迟。

复现压测（需显式设置 `MARKD_STRESS=1`，日常 `cargo test` 不会跑）：

```bash
MARKD_STRESS=1 MARKD_STRESS_TARGET=10000000 MARKD_STRESS_KIND=mixed \
  cargo test --release -p markd-ui-editor stress_ -- --nocapture --test-threads=1
```

千万字量级仍有几处可感知代价：源码模式首次构建派生数据约 0.2–0.3 s，跨块改动触发整篇 `set_source` 兜底约 2.7–2.9 s；HTML 导出约 5.8–5.9 s（30.8 MB）；大纲页签 6,345 个标题的首帧行高测量约 0.4 s。更多分项数据与大文档建议见 [用户手册 §17](docs/MANUAL.md#17-性能表现与大文档建议)。

## 配置、字体与本地备份

应用配置保存在 `~/.markd/`，不写入项目目录：

| 路径 | 用途 |
| --- | --- |
| `config.json` | 主题、字体、字号、自动保存、图床令牌、Pandoc 与 PDF 设置等（权限 0600） |
| `folds.json` | 块折叠状态，按文档绝对路径记录 |
| `fonts/` | 自定义字体（优先 Regular 字重） |
| `assets/` | 未保存文档插入图片时的回退目录 |
| `attachments/` | 远程附件下载缓存，按地址哈希分目录 |
| `pdf_export.json` | 工具页「PDF 导出」的纸张、页边距、字体、页眉页脚等配置 |
| `pandoc_export.json` | Pandoc 导出的属性配置（目录、编号、折行、资源路径、额外参数） |
| `self_pdf.json` | 自研 PDF 导出的页面、页眉页脚、水印与元数据配置 |

**本地备份（备份恢复）** 完全本地、零云依赖，按平台标准应用数据目录存放（`directories::ProjectDirs` 的 `mark` 应用目录：macOS 为 `~/Library/Application Support/mark/`，Linux 为 `~/.local/share/mark/`，Windows 为 `%APPDATA%\mark\`）：

| 路径 | 用途 |
| --- | --- |
| `versions.db` | SQLite 版本索引（文档键、版本号、时间戳、类型、内容哈希、大小等） |
| `blobs/<sha256>.snap.zst` | 锚点全量快照（zstd 压缩） |
| `blobs/<sha256>.diff.zst` | 基于上一版本的字节级 Delta（zstd 二次压缩） |
| `config.toml` | 保留策略配置（锚点间隔、Delta 体积上限、每文档最大版本数、分层保留等） |

每次手动保存、另存为、自动保存或退出前保存成功后自动记录版本；相同内容按 SHA-256 去重。恢复只写入编辑器缓冲区，不直接覆盖磁盘源文件，用户确认保存后才会生成新版本，原历史链完整保留。

**默认打开应用（文件关联）** 安装包在 macOS / Windows / Linux 上都会声明 `.md`、`.markdown` 的文件关联；应用首次启动时也会自动设为默认打开方式。偏好设置 → 通用 →「默认打开应用」可勾选要处理的后缀、检查状态或重新设为默认；开发环境直接运行裸可执行文件时不会改写系统默认关联。

**字体按需下载**：正文默认使用 **阿里巴巴普惠体 3.0**，行内代码 / 代码块 / 代码组的英文字体是 **JetBrains Mono**。由于授权限制，安装包不含任何字体文件，首次启动时在后台从公共 CDN 下载并校验 SHA-256 后生效；系统已安装则直接识别，下载失败会回退到系统中文字体，可在「设置 → 字体库」查看原因并重试。

**Typst 一键安装**的可执行文件放在用户目录：
- macOS `~/Library/Application Support/Typst/bin`、
- Windows `%LOCALAPPDATA%\Programs\Typst\bin`、
- Linux `~/.local/bin`；也支持 `MARKD_TYPST_MIRROR` 自定义下载镜像。

## 构建与发布

GitHub Actions 自动构建与发布（`.github/workflows/` 拆分为 `ci.yml` / `test.yml` / `release.yml` / `release-macos.yml` / `release-linux.yml` / `release-windows.yml`）：PR 只跑 Ubuntu 测试（`cargo test --workspace --locked`），不编译三平台也不打安装包；push 到 `main` / `master`、推送 `v*` / `20*` 标签或手动触发时才在五个平台任务上 release 构建并打包（macOS Intel/Universal；Linux amd64、arm64；Windows amd64、arm64），产物上传为 Actions Artifacts；push 到主干会更新滚动 `latest` Release，标签会创建对应版本 Release——macOS 产出 Intel / Apple Silicon / 通用三种 DMG（`scripts/package-macos.sh`），Linux 产出 `.deb` / `.rpm` / `.tar.gz` / Arch `.pkg.tar.zst`（`scripts/package-linux.sh`），Windows 产出 NSIS 安装程序与 MSI（`scripts/package-windows.ps1`），三平台脚本本地与 CI 共用同一份逻辑，发布时统一生成 `SHA256SUMS.txt`。CI runner 版本固定（`ubuntu-26.04` / `ubuntu-26.04-arm` / `macos-15-intel` / `windows-latest` / `windows-11-arm`），不追 `*-latest` 以避免迁移横幅。

更详细的使用说明、场景配方与已知限制见 [用户手册](docs/MANUAL.md)。

## 许可

本项目基于 [PolyForm Noncommercial License 1.0.0](LICENSE) 发布：任何**非商业用途**（个人学习、研究、爱好项目、公益 / 教育 / 政府机构使用等）均可自由使用、修改与分发；**商业用途需要另行获得作者授权**。完整协议见 [`LICENSE`](LICENSE)。

商业授权范围与获取方式见 [`COMMERCIAL.md`](COMMERCIAL.md)（联系邮箱：<aurelianus@126.com>）；作为许可条件的许可心跳（遥测）采集范围、隐私说明与降级规则见 [`TELEMETRY.md`](TELEMETRY.md)。

第三方软件、依赖与素材的许可声明（含内置智能体 `markd-agent` 的 Apache-2.0 许可等）见 [`THIRD-PARTY-NOTICES`](THIRD-PARTY-NOTICES)。

Copyright (c) 2026 aurelianus
