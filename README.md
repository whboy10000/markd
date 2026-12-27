# Markd

[![License: PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/License-PolyForm_Noncommercial_1.0.0-blue)](./LICENSE)
[![Build](https://github.com/whboy10000/markd/actions/workflows/build.yml/badge.svg)](https://github.com/whboy10000/markd/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/whboy10000/markd?display_name=tag&sort=date)](https://github.com/whboy10000/markd/releases/latest)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)](#快速开始)

**简体中文** · [English](README.en.md) · [用户手册](docs/MANUAL.md)

纯 Rust + egui 从零实现的桌面 Markdown 编辑器。不套 Web 内核，不用 Tauri/Electron，不依赖现成的编辑器组件——从 Markdown 解析到屏幕上的每一个像素，都由 Markd 自己绘制。

![Markd 浅色主题](assets/screenshots/main-light.png)

*浅色主题：内容提示框、批注下划线、表格与选区编辑*

![Markd 深色主题](assets/screenshots/main-dark.png)

*深色主题：同一份文档，主题同时驱动正文、语法与公式配色*

## 为什么是 Markd

| 维度 | Markd | Electron / WebView 编辑器 |
| --- | --- | --- |
| 启动体积 | 单文件可执行，安装包 8–19 MB | 100 MB+，捆绑 Chromium |
| 内存占用 | 原生 GUI，几十 MB | 一个 Chromium 进程起步 |
| 渲染 | egui 立即模式，GPU 直出 | DOM + CSS 排版，间接层叠 |
| 长文档 | 1000 万字单文件可编辑（静置帧 1.5 ms） | 滚动 / 输入卡顿常见 |
| 解析 | 自研 AST，源码无损往返 | 经 HTML 中间层，格式易漂移 |

## Hybrid View

**当前块显示源码，其余块实时渲染。** 点击任意段落进入编辑态，那一块变回 Markdown 源码供你精确修改字符；焦点移开，立即回到富文本。既有 Typora 式 WYSIWYG 的直观，又不会被自动格式化「吃掉」源文件里的细节——缩进、空行、原始标记顺序都原样保留。

## 原生思维导图

插入 → 思维导图会打开一个可拖动、可缩放的画布编辑器：左侧是缩进大纲，右侧实时预览，可点选、双击改字、拖动节点；松手时节点自动吸附到兄弟槽位重排，也可直接切换向右 / 向左 / 双侧布局。编辑器提供 **35 种节点形状**、51 套配色、字号 / 填充 / 边框 / 连线样式、画布背景与水印，以及外框、标注、概要、关系线；画布支持平移、缩放与大纲折叠。

文档里仍是一个普通的 `mindmap` 围栏（写 `mermaid` 也认），正文就是缩进大纲，样式写在 `@style` 行，不写私有二进制：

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

导出一栏支持 PNG / JPG / SVG / PDF，也能把同一张图导成大纲、表格、FreeMind (.mm)、Markdown、OPML 或可导入 PPT 的缩进文本。

## 功能

**编辑** 标题、段落、引用、列表（含任务列表）、表格、代码块、公式、Mermaid、思维导图、图片、附件（独占一段的 PDF / Word / Excel 链接）、脚注、YAML Front Matter、`[TOC]` 的全量块级所见即所得；跨块连续拖选（活动块在拖拽期间保持编辑态，布局不跳动）；右键「复制为 / 粘贴为」覆盖 Markdown、纯文本、HTML；30+ 快捷键，`F1` 随时速查；行内 `==高亮==` 与加粗、斜体、删除线、行内代码同级可嵌套；字体颜色、五级内容提示框与批注都走标准 HTML 标签。工具条「换行」按钮在普通段落和表格单元格里插真实换行（编辑态即刻断行、光标落到下一行行首，表格写回源码时自动转成 `<br>`），标题 / 引用 / 列表里插 `<br>` 标签，点进这一段时标签原样露出可改（部分源码模式）；「插入 → HTML 内嵌」把 `<span style="color:red; font-size:18px">` 的彩色大字、`<div style="background:#eee; padding:10px">` 的提示框和 `<hr>` 分割线插进正文——文件仍是普通 Markdown，这些标签是标准 HTML；其它渲染器保留标签语义，但样式是否生效取决于目标渲染器。附件在文档里就是一个普通 Markdown 链接（别的渲染器照旧当链接读），Markd 按扩展名画成附件卡片：本地文件点开即交系统默认程序，远程文件后台下载到 `~/.markd/attachments` 后自动打开。

**内容提示与批注** `> [!NOTE]` / `[!TIP]` / `[!IMPORTANT]` / `[!CAUTION]` / `[!WARNING]` 五种 GitHub 风格提示框，各有图标与语义色，框内照常写 Markdown，编辑态回车自动续 `> ` 前缀。批注写成 `<span data-note="说明文字" data-tag="标签">正文</span>`：渲染态是虚线下划线，悬停弹出带标签、正文与元信息的气泡；导出的 HTML 带同款纯 CSS 交互，不需要脚本。

**图片与图床** 粘贴截图、菜单 / `Cmd + Ctrl + I`、拖拽文件三种插入方式，拖动右下角手柄即可缩放，宽度以 `{width=N}` 写回源码。图片插入分「本地模式 / 云端模式 / 两者共存」三档：共存时先本地可见、后台上传成功后换公网 URL，也可设置保留本地链接。支持 GitHub、Gitee、阿里云 OSS、七牛云 Kodo、火山引擎 TOS、百度智能云 BOS、华为云 OBS、腾讯云 COS 八家图床，路径模板支持 `{year}` `{month}` `{day}` `{random}` `{filename}` 等占位符；右键单张图片可「上传到云端 / 上传覆盖」，工具页「图片上云」一键把全文本地图片换成长期有效的公网链接。

**Markdown** 内嵌 HTML 标签（`<span style>` 颜色字号、`<div style>` 背景框、`<br>` 换行、`<hr>` 分割线、`<span data-note>` 批注）、ATX / Setext 标题、有序 / 无序 / 嵌套列表、嵌套引用、链接、图片、水平线、硬换行；GFM 表格（含对齐）、删除线、任务列表、围栏代码块；上下标、自动链接、`[^1]` 脚注自动编号；顶部 YAML Front Matter 按代码块面板独立渲染，不混入正文。

**公式与图表** 行内 `$...$`、块级 `$$...$$`、围栏 `math` 三种语法，行内按文字基线对齐、块级居中超宽等比缩小。RaTeX 把 LaTeX 排版成显示列表，lyon 细分后交给 epaint `Mesh` 直上 GPU——**无 PNG、无纹理上传、无位图缓存**；形状按「公式串 × 字号 × 显示模式」缓存。Mermaid 25+ 种图（flowchart / sequence / gantt / mindmap / sankey / kanban / C4 等）全部自绘，不调用 mermaid.js。

**代码与工作区** 自研词法高亮：10 个配色族、多种行注释与块注释语法、十几种语言专用关键字表；460+ 语言别名下拉，点谁写谁进围栏，高亮等价；一键复制、VS Code 风格行号栏（按行数动态调宽）、当前行高亮。文件夹工作区按 4000 文件 / 6 万条目兜底扫描，配大纲跳转、`Cmd/Ctrl+Shift+O` 快速打开、`[[wiki-link]]` 双链关系图、全文搜索、写作统计、本地版本备份与恢复、拖拽打开。

**导航与锚点** 大纲跳转、命令面板、文档内查找 / 替换、工作区全文搜索、双向链接关系图。插入 → 锚点可按 GitHub 规则生成标题 slug，支持本文跳转、跨文件跳转、自定义 id 与手写 `<a id="…">`；导出 HTML 与 `[TOC]` 共用同一套锚点分配，点目录能直接跳到位。

**写作与终端** 源码模式、专注模式 `F8`（只高亮当前段落）、打字机模式 `F9`（编辑行居中）、可配置间隔的自动保存。PTY 交互终端支持彩色输出与备用屏（vim / less / htop），面板缩放自动同步行列（`SIGWINCH`）；终端聚焦时除 `Cmd/Ctrl+J` 外的应用快捷键让位给 shell。

**导出** 自包含 HTML 导出，CSS、公式、高亮、Mermaid、表格样式全部内联，可直接用浏览器打印为 PDF；独占一段的附件链接导出成带「下载 / 新标签页打开」的附件条，B 站视频围栏导出成可播放的 `<iframe>`，本地绝对路径转成 `file://`。随包内置 **Pandoc 3.14**，工具页「Pandoc 导出」提供约 55 种输出格式（Word、EPUB、LaTeX、reStructuredText、AsciiDoc 等）；「PDF 导出」调用本机 Chrome / Edge / Chromium 无头打印，自动加纸面目录与 PDF 侧边栏书签。

**外观与设置** 浅色 / 深色两套主题随语法与公式配色切换，15 项主题颜色可逐项覆盖；偏好设置窗口分九个带图标的分类，支持搜索、拨动开关与「恢复默认」。macOS 原生菜单栏 + 自定义标题栏，220+ SVG 图标编译期嵌入、运行时一次栅格化。

## 快速开始

从 [Releases](https://github.com/whboy10000/markd/releases/latest) 下载对应安装包：

| 平台 | 文件 | 说明 |
| --- | --- | --- |
| macOS | `Markd-*-macos-intel.dmg` / `apple-silicon.dmg` / `universal.dmg` | 拖进 Applications；首次运行若提示「无法验证开发者」：`xattr -d com.apple.quarantine /Applications/Markd.app` |
| Windows | `Markd-*-windows-setup.exe` | 安装向导可选目录，自动创建开始菜单与桌面快捷方式 |
| Linux | `Markd-*-linux-amd64.deb` / `.rpm` / `.tar.gz` | `sudo dpkg -i Markd-*.deb` 或 `sudo rpm -i Markd-*.rpm`；也可直接解压二进制 |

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

| 快捷键 | 功能 |
| --- | --- |
| `Cmd/Ctrl + S` / `Shift + S` | 保存 / 另存为 |
| `Cmd/Ctrl + O` | 打开文件 |
| `Cmd/Ctrl + Shift + O` | 快速打开 |
| `Cmd/Ctrl + N` | 新建文档 |
| `Cmd/Ctrl + P` | 命令面板 |
| `Cmd/Ctrl + ,` | 偏好设置 |
| `Cmd/Ctrl + 1 / 2 / 3` | 一级 / 二级 / 三级标题 |
| `Cmd/Ctrl + B / I / K` | 加粗 / 斜体 / 链接（弹窗粘贴地址） |
| ``Cmd/Ctrl + Shift + ` `` | 行内代码 |
| ``Ctrl + Shift + ` `` | 删除线 |
| `Cmd + Option + C` / `B` | 代码块 / 公式块 |
| `Cmd + Option + T` / `Q` | 表格 / 引用 |
| `Cmd + Option + O` / `U` | 有序 / 无序列表 |
| `Cmd/Ctrl + /` | 切换源码模式 |
| `Cmd/Ctrl + F` | 全文搜索 |
| `Cmd/Ctrl + Shift + L` | 显示 / 隐藏侧边栏 |
| `Cmd + Ctrl + 1` | 显示大纲 |
| `F8` / `F9` | 专注 / 打字机模式 |
| `Cmd/Ctrl + J` | 显示 / 隐藏终端 |
| `Cmd/Ctrl + Z` / `Shift + Z` | 撤销 / 重做 |
| `Cmd/Ctrl + Shift + E` | 导出 HTML |
| `F1` | 快捷键一览 |

## 架构

Cargo workspace，依赖严格单向。`markd-core` 是业务门面，`markd-ui` 按界面职责继续拆成细粒度 crate：

```text
markd (bin)                 入口 + 图标资源
└─ markd-ui                 app / 窗口编排 / 全局动作分发
   ├─ markd-ui-editor       编辑器视口、Hybrid View、选区与输入
   ├─ markd-ui-render       块级渲染、行内控件、图片与附件卡片
   ├─ markd-ui-mindmap      原生思维导图画布、布局缓存与 SVG / 位图导出
   ├─ markd-ui-chart        公式与 Mermaid 自绘
   ├─ markd-ui-settings     偏好设置窗口
   ├─ markd-ui-terminal     PTY 终端
   ├─ markd-ui-image-insert 图片插入与图床上传
   ├─ markd-ui-clipboard    剪贴板读写
   ├─ markd-ui-features     命令面板、查找、统计等功能面板
   ├─ markd-ui-icons        编译期 SVG 图标
    ├─ markd-ui-shared       跨 UI crate 的公共类型
    ├─ markd-core-font       字体加载与普惠体按需下载
    └─ markd-platform        macOS 原生菜单栏（muda）/ 显示器物理尺寸换算
      └─ markd-core         门面：ast / document / command / export / media / pandoc / theme
```

`markd-core` 内部同样按职责拆开：`markd-core-ast`（解析与无损往返）、`markd-core-document`（块模型与编辑操作）、`markd-core-command`（命令表）、`markd-core-export`（HTML 导出）、`markd-core-media`（工作区、图床、附件、配置）、`markd-core-pandoc`（Pandoc 进程封装）、`markd-core-theme`（配色与主题）。

## 性能：1000 万字单文件实测

压测语料：10,000,045 Unicode 字符 / 18.5 MB / 241,046 个块 / 6,345 个标题（标题、段落、表格、代码块、公式、Mermaid 混排）。同一份语料（macOS x86_64，release 构建，视口宽 1280、ppf=2.0；2026-12-27 实测，测试机负载偏高，绝对耗时含系统波动，重点看量级与趋势）：

| 场景 | 优化前 | 现在 |
| --- | --- | --- |
| 冷启动首帧 | 13,862.9 ms | **132 ms**（自动生成语料 180 ms） |
| 静置一帧 | 5,703.8 ms（最差 9,042.6） | **18.6 ms**（最差 30.4） |
| 滚动一帧 | 3,864.4 ms（最差 8,446.7） | **29.4 ms**（最差 54.8） |
| 敲字一帧 | 3,471.1 ms（最差 3,583.0） | **36.3 ms**（最差 59.1） |
| 每帧绘制图元 | 754,878 | **237**（4511 顶点，三角化 0.9 ms） |
| 打开流水线 | 读盘 44 + 解析 1,246 + 大纲 9.2 + 统计 290 ms | 整读 51 + 解析 **1,576** + 大纲 18.8 + 统计 0.0 ms；mmap 打开 **495 ms** |

每帧成本与文档总长无关，靠这几件事做到：

| 手段 | 关键数据 |
| --- | --- |
| 块排版表 + 视口裁剪，上下各留 24 块余量，高度用实测值自我收敛 | 静置 18.6 ms、滚动 29.4 ms |
| 打开时全文并行解析一次，此后按键只重解析当前块；大文件走 mmap | mmap 打开 495 ms；纯 `ast::parse` 约 0.5–1.6 s（随负载波动） |
| 撤销栈存 splice 差量（块号 + 旧文本 + 新文本），仅整篇替换退化为快照 | 200 条记录 3,300 MB → 0.09 MB；60 步差量 5.7 KB，全部撤销 0.8 ms |
| 统计按块增量求和，改一块只算一块 | 290 ms → 0.0 ms |
| 搜索按块分片并行（线程数取 `min(核数, 8)`），结果与串行逐字节一致 | 93.9 ms → 25–37 ms（串行 216 ms） |
| 语法高亮只作用可见块 | 暖帧 63.0 ms → 1.4 ms（10 万字语料，旧基线） |
| 源码模式按文档修订号缓存，并只排版视口附近约 200 行、上下占位撑开滚动区 | 冷首帧 6.6 s → **219 ms**；静置 10.7 ms、滚动 0.7 ms；整篇 `set_source` 兜底约 2.7 s |
| 侧栏虚拟列表 | 6,345 标题首帧 432 ms、静置 12.6 ms、滚动 5.6 ms |
| 显式宽度排版、图标一次栅格化、RaTeX 零栅格化 | 三项成本与规模无关 |
| 思维导图按「子树指纹」缓存布局，只重算改动分支，静止时不请求重绘 | 改一个节点只重排所在分支 |
| 工作区懒加载，仅在面板打开时后台扫描 | 启动不同步扫盘 |
| dev 构建只给依赖开 `opt-level = 3` | `cargo run` 可日用，自身仍可断点 |

复现压测（需显式设置 `MARKD_STRESS=1`，日常 `cargo test` 不会跑）：

```bash
MARKD_STRESS=1 MARKD_STRESS_TARGET=10000000 \
  cargo test --release -p markd-ui-editor stress -- --nocapture --test-threads=1
```

中小体量参考（1M 字 / 24,420 块，旧基线）：打开流水线读盘 4.4 + 解析 49.9 + 大纲 0.8 + 统计 0.1 ms，静置 1.2 ms、滚动 4.0 ms、敲字 2.5 ms，常驻 137 MB，HTML 导出 189.9 ms，搜索并行 2.6 ms / 串行 9.9 ms。本次测试环境无法读取进程 RSS，故未更新常驻内存数字。

千万字量级仍有几处可感知代价：源码模式首次构建派生数据约 0.2–0.3 s，跨块改动触发整篇 `set_source` 兜底约 2.7–2.9 s；HTML 导出约 5.8–5.9 s（30.8 MB）；大纲页签 6,345 个标题的首帧行高测量约 0.4 s。更多分项数据与复现方式见 `docs/MANUAL.md` §17。

### 真实文档拖入：首次加载耗时

上面表格里的「冷启动首帧 132 ms」量的是**文档已挂进标签页之后**画一帧的时间，不含读盘、解析与进度浮层。把真实文档拖进编辑器走的是另一条端到端路径：`handle_dropped_files` → `DocumentLoading::start`（超过 10 MB 阈值即在后台线程做 mmap 读盘、并行解析、大纲与折叠恢复）→ 每帧 `poll_document_load` 平滑推进进度卡片 → `install_loaded_document` → 首帧渲染。

实测文档为仓库自带夹具 `test_docs/markd-1000万字.md`：24.8 MB、14,074,671 Unicode 字符、统计正文 10,084,905 字符、**460,319 块 / 43,488 个大纲项**（比上面自造语料多约 2 倍块、7 倍标题）。以 release 构建注入真实拖放事件、按 16 ms/帧（60fps）驱动完整 `MarkdApp::ui` 帧路径，结果：

| 场景 | 拖入 → 可交互 | 进度浮层帧数 | 挂载后首帧 |
| --- | --- | --- | --- |
| 冷态（首次，页缓存冷） | **1,204.7 ms** | 36 帧 | 23.9 ms |
| 热态（3 次） | **716.0 / 779.6 / 769.3 ms** | 23–26 帧 | 13.7–15.8 ms |

同一份文件的打开流水线分项：整读 57.2 ms、并行解析 1,000.3 ms、`Document::new` 534.1 ms、大纲 33.7 ms、统计 0.0 ms、源码回写 43.5 ms；后台加载实际使用的 mmap 路径为 **735.0 ms**。可见后台约 0.74 s 完成，到挂载多出的约 0.3–0.5 s 来自进度条平滑追赶与「满格停留至少 90 ms」的刻意 UX 设计，不是解析阻塞；加载期间界面始终可响应进度卡片，不冻结。

测试环境 load average 38–47（非空闲）；上述驱动的是应用逻辑帧，不含 wgpu/GPU 呈现与窗口创建，真实 GUI 需再叠加几毫秒到几十毫秒的呈现延迟。

## 配置、字体与本地备份

应用配置保存在 `~/.markd/`，不写入项目目录：

| 路径 | 用途 |
| --- | --- |
| `config.json` | 主题、字体、字号、自动保存、图床令牌、Pandoc 与 PDF 设置等 |
| `folds.json` | 块折叠状态，按文档绝对路径记录 |
| `fonts/` | 自定义字体（优先 Regular 字重） |
| `assets/` | 插入图片写入的本地资产目录 |
| `attachments/` | 远程附件下载缓存，按地址哈希分目录 |

**本地备份（备份恢复）** 完全本地、零云依赖，按平台标准应用数据目录存放（`directories::ProjectDirs` 的 `mark` 应用目录：macOS 为 `~/Library/Application Support/mark/`，Linux 为 `~/.local/share/mark/`，Windows 为 `%APPDATA%\mark\`）：

| 路径 | 用途 |
| --- | --- |
| `versions.db` | SQLite 版本索引（文档键、版本号、时间戳、类型、内容哈希、大小等） |
| `blobs/<sha256>.snap.zst` | 锚点全量快照（zstd 压缩） |
| `blobs/<sha256>.diff.zst` | 基于上一版本的字节级 Delta（zstd 二次压缩） |
| `config.toml` | 保留策略配置（锚点间隔、Delta 体积上限、每文档最大版本数、分层保留等） |

每次手动保存、另存为、自动保存或退出前保存成功后自动记录版本；相同内容按 SHA-256 去重。恢复只写入编辑器缓冲区，不直接覆盖磁盘源文件，用户确认保存后才会生成新版本，原历史链完整保留。

**默认打开应用（文件关联）** 安装包在 macOS / Windows / Linux 上都会声明 `.md`、`.markdown` 的文件关联；应用首次启动时也会自动把这两类后缀设为 Markd 的默认打开方式，之后双击文档即可直接进入 Markd。偏好设置 → 通用 →「默认打开应用」可勾选要处理的后缀、查看当前关联状态（「检查状态」）或重新设为默认（「设为默认」）；取消勾选不会撤销系统已有的默认设置。开发环境直接运行裸可执行文件时不会改写系统默认关联。

正文默认使用 **阿里巴巴普惠体 3.0**。它**不随安装包分发**（官方授权只覆盖下载 / 安装 / 使用）：首次启动时会在后台从公共 CDN 下载 55 Regular 与 85 Bold 到 `~/.markd/fonts/` 并校验 SHA-256，校验通过后自动生效；系统里已经装过则直接识别，不再下载。下载失败不影响使用，正文会回退到苹方 / 思源黑体 / 微软雅黑等系统中文字体，也可以在「设置 → 字体库」里查看失败原因并重试。手动安装同样有效：把字体文件放进 `~/.markd/fonts/` 或系统字体目录即可。行内代码 / 代码块 / 代码组的英文字体是 **JetBrains Mono**，同样按需下载（Regular + Bold）；中文回退到普惠体 3.0。**安装包不含任何字体文件**，全部字体都在「设置 → 字体库」里按需下载，校验 SHA-256 后生效。

## 构建

GitHub Actions 在 macOS / Windows / Linux 三平台自动构建（`.github/workflows/build.yml`）：push 到 `main` / `master` 或提 PR 时编译并测试，产物上传为 Actions Artifacts；推送 `v*` / `20*` 标签时自动创建 Release——macOS 产出 Intel / Apple Silicon / 通用三种 DMG（`scripts/package-macos.sh`，本地与 CI 同一份逻辑），Linux 产出 `.deb` / `.rpm` / `.tar.gz`，Windows 产出 NSIS 安装程序。三个平台都通过 `scripts/fetch-pandoc.sh` 随包分发 **Pandoc 3.14**，第三方授权文本在 `packaging/third-party/PANDOC-LICENSE.md`。CI runner 版本固定（`ubuntu-26.04` / `macos-latest` / `windows-latest`），不追 `*-latest` 以避免迁移横幅。

## 许可

本项目基于 [PolyForm Noncommercial License 1.0.0](LICENSE) 发布：任何**非商业用途**（个人学习、研究、爱好项目、公益 / 教育 / 政府机构使用等）均可自由使用、修改与分发；**商业用途需要另行获得作者授权**。完整协议见 [`LICENSE`](LICENSE)。

Copyright (c) 2026 aurelianus
