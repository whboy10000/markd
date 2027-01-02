# Markd

[![License: PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/License-PolyForm_Noncommercial_1.0.0-blue)](./LICENSE)
[![CI](https://github.com/whboy10000/markd/actions/workflows/ci.yml/badge.svg)](https://github.com/whboy10000/markd/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/whboy10000/markd?display_name=tag&sort=date)](https://github.com/whboy10000/markd/releases/latest)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)](#quick-start)

[简体中文](README.md) · **English** · [User manual](docs/MANUAL.md) (Chinese) · [Known limitations](docs/MANUAL.md#20-已知限制)

A desktop Markdown editor built from scratch in pure Rust + egui. No web kernel, no Tauri/Electron, no off-the-shelf editor component — from Markdown parsing, math and diagram rendering, to PDF layout and every pixel on screen, Markd draws it all itself.

![Markd light theme](assets/screenshots/main-light.png)

*Light theme: tab strip, toolbar tabs, callouts and compact tables*

![Markd dark theme](assets/screenshots/main-dark.png)

*Dark theme: the same document, with body, toolbar and table colors driven by the theme*

## Contents

- [Why Markd](#why-markd)
- [Core concept: Hybrid View](#core-concept-hybrid-view)
- [Features](#features)
- [Exporting & publishing](#exporting--publishing)
- [Quick start](#quick-start)
- [Shortcuts](#shortcuts)
- [Architecture](#architecture)
- [Performance: measured on a 10-million-character file](#performance-measured-on-a-10-million-character-file)
- [Configuration, fonts & local backups](#configuration-fonts--local-backups)
- [Build & release](#build--release)
- [License](#license)

## Why Markd

| Dimension | Markd | Electron / WebView editors |
| --- | --- | --- |
| Binary size | Single-file executable, 8–19 MB installers | 100 MB+, bundles Chromium |
| Memory | Native GUI, tens of MB | One Chromium process to start |
| Rendering | egui immediate mode, straight to GPU | DOM + CSS layout, layered indirection |
| Long documents | 10-million-character files stay editable (18.6 ms idle frame) | Scrolling / typing stutter is common |
| Parsing | In-house AST, lossless round-trip | Round-trip through HTML, format drift |
| Export | Self-contained HTML, browser printing, Pandoc and a **built-in native PDF engine** | Usually relies on external tools or a print dialog |

A few design choices worth calling out:

- **The source file is the single source of truth**: documents stay plain `.md`; folding, styles and mind-map configuration live in standard Markdown / HTML, with no proprietary binary format.
- **Works offline**: math, Mermaid, mind maps and native PDF output are all drawn locally; fonts and the Typst engine are downloaded on demand rather than bundled.
- **All data and backups stay local**: configuration lives in `~/.markd/`, and version history uses SQLite plus zstd delta snapshots — zero cloud dependency.
- **Native IPv4 / IPv6 dual stack (innovation)**: dual-stack networking is built into the foundation rather than bolted on for IPv6-only environments — unified outbound HTTP, fast fallback with short connect timeouts, a configurable IPv6 reachability self-check and settings status, working out of the box on IPv4-only and IPv6-only networks alike.

## Core concept: Hybrid View

**The current block shows source; every other block renders live.** Click any paragraph to edit it — that block turns into Markdown source so you can edit characters precisely; move focus away and it returns to rich text. You keep the intuitiveness of WYSIWYG editors like Typora without auto-formatting "eating" details in your source file — indentation, blank lines and original marker order all survive untouched.

During cross-block drag selection the active block stays in edit mode so the layout doesn't jump; inline code, colors and annotation markers are revealed only as needed while the caret still works on source character indices.

## Features

| Area | At a glance | Highlights |
| --- | --- | --- |
| Editing & syntax | Full block-level WYSIWYG, lossless round-trip | Headings / lists / tables / code / math / annotations / embedded HTML / callouts |
| Images & hosts | Paste and insert, one-click upload to cloud | Resize handle, local / cloud / both modes, 8 image hosts |
| Math & diagrams | Everything drawn locally, zero web runtime | RaTeX math, 25+ Mermaid types, native mind-map canvas |
| Code & workspace | From a single note to a folder of documents | 460+ language aliases, backlink graph, full-text search, version backups |
| Navigation & writing | Fast movement, focus on long-form writing | Outline / palette / anchors, F8 focus / F9 typewriter, PTY terminal |
| Appearance & settings | One theme drives every color | 14 overridable colors, 7 preference categories, 220+ built-in SVG icons |
| Network & IPv6 | Native dual stack with automatic fallback | Dual-stack HTTP on every outbound path, IPv6 status self-check, dual-stack listener foundation |

### Editing & Markdown syntax

- **Blocks**: ATX / Setext headings, paragraphs, quotes and nested quotes, ordered / unordered / nested / task lists, GFM tables (with alignment and graphical row / column operations), fenced code blocks and code groups, math, Mermaid, mind maps, images, attachment cards (a lone `PDF` / `Word` / `Excel` link), footnotes, YAML front matter and `[TOC]`.
- **Inline**: bold, italic, underline, strikethrough, `==highlight==`, inline code, links, images, super / subscript, autolinks and auto-numbered `[^1]` footnotes.
- **Embedded HTML**: `<span style>` color and size, `<div style>` background boxes, `<br>` breaks, `<hr>` rules and `<span data-note>` annotations. The toolbar's line-break button inserts a real newline in paragraphs and table cells, and `<br>` in headings / quotes / lists.
- **Callouts & annotations**: five GitHub-style callouts — `> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!CAUTION]`, `[!WARNING]` — each with its own icon and semantic color, with Enter continuing the `> ` prefix in edit mode. `<span data-note="text" data-tag="label">content</span>` renders as a dashed underline with a hover bubble; exported HTML ships the same pure-CSS interaction with no JavaScript.
- **Copy & paste**: right-click "Copy as / Paste as" for Markdown, plain text and HTML; 30+ shortcuts with an `F1` cheatsheet.

### Images & image hosts

- **Insert & resize**: paste a screenshot, use the menu / `Cmd + Ctrl + I`, or drag a file in; drag the lower-right handle to resize, and the width is written back as `{width=N}`.
- **Three modes**: local / cloud / both. In "both" mode the image is local first, then uploaded in the background and swapped for a public URL; you can also choose to keep the local link.
- **Eight hosts**: GitHub, Gitee, Alibaba Cloud OSS, Qiniu Kodo, Volcano Engine TOS, Baidu BOS, Huawei OBS and Tencent COS. Path templates accept `{year}`, `{month}`, `{day}`, `{random}`, `{filename}` and more.
- **Bulk upload**: right-click a single image to "Upload to cloud / Upload and replace"; the toolbar's "Images to cloud" action converts every local image in the document to a durable public link in one go.

### Math, diagrams & mind maps

- **Math**: inline `$...$`, display `$$...$$` and fenced `math` syntaxes; inline math aligns to the text baseline, display math is centered and scales down uniformly when too wide. RaTeX lays LaTeX out into a display list, lyon tessellates it and epaint `Mesh` draws it straight to GPU — **no PNG, no texture upload, no bitmap cache**; shapes are cached by (formula, font size, display mode). A formula studio provides templates and live preview.
- **Mermaid**: 25+ diagram types (flowchart / sequence / gantt / mindmap / sankey / kanban / C4 and more) are all self-rendered — no mermaid.js.
- **Mind map**: Insert → Mind Map opens a movable, resizable canvas editor: an indented outline on the left, a live preview on the right; click to select, double-click to rename, drag nodes around and snap them into sibling slots. Supports right / left / both-sides layouts, **35 node shapes**, 51 palettes, font size, fill, border and connector styles, canvas background and watermarks, frames, annotations, summaries and relationship lines, plus a collapsible outline. In the document it remains a plain `mindmap` fence (`mermaid` is accepted too):

````markdown
```mindmap
mindmap
@style layout=both theme=ocean font=14
    root((Markd))
        Editing
            Hybrid View
            Annotations
        Export
            HTML
            PDF
```
````

![Native mind map editor](assets/screenshots/mindmap.png)

The export tab writes PNG / JPG / SVG / PDF, and can also export the same map as an outline, table, FreeMind (.mm), Markdown, OPML or PPT-friendly indented text.

### Code & workspace

- **Syntax highlighting**: in-house lexical coloring with 10 colour families, per-language line and block comment syntax, and dedicated keyword tables for a dozen-plus languages. A 460+ row language dropdown where every spelling is its own entry — clicking a row writes exactly that spelling into the fence, and aliases highlight identically. One-click copy, a VS Code-style line-number gutter that widens with the line count, and current-line highlight. Code-block shells and inner cards share the theme's code background (light `#EDF1FD`, dark `#0D1427`), overridable per user preference.
- **Folder workspaces**: 4,000-file / 60k-entry safety net, plus outline jumping, `Cmd/Ctrl+Shift+O` quick open, `[[wiki-link]]` backlink graph, full-text search, writing statistics, local version backups and drag-to-open.

### Navigation & writing modes

- **Navigation**: outline, command palette (`Cmd/Ctrl + P`), in-document find / replace, workspace-wide search and backlink graph. Insert → Anchor generates GitHub-compatible heading slugs and supports same-file jumps, cross-file jumps, custom ids and hand-written `<a id="…">`; HTML export and `[TOC]` share the same anchor allocation.
- **Writing**: source mode, focus mode `F8` (only the current paragraph stays bright), typewriter mode `F9` (the editing line stays centered) and configurable auto-save.
- **PTY terminal**: toggle with `Cmd/Ctrl + J`, supports colored output and alternate-screen apps (vim / less / htop); panel resizing syncs rows and columns (`SIGWINCH`). When the terminal has focus, every app shortcut except `Cmd/Ctrl + J` is handed to the shell.

### Appearance & settings

Light / dark themes drive body text, syntax and math colors, with 14 colors individually overridable; code blocks, code groups and native PDF export share the same code-box background. The settings window has seven icon-labelled categories (**General / Appearance / Editor / Files / Images / Markdown / Export**) with search, toggles and "Restore defaults". A macOS native menu bar plus custom title bar; 220+ SVG icons embedded at compile time and rasterized once at runtime.

### Network & IPv6 dual stack

**Treating IPv4 / IPv6 dual-stack networking as a native capability rather than a compatibility patch** is one of Markd's differentiating innovations among local-first editors:

- **Unified dual-stack foundation**: a dedicated `markd-core-net` crate owns the network policy — every outbound HTTP client explicitly enables `IpFamily::Any` (resolving both A and AAAA records) with a 3-second per-address connect timeout, so unreachable or blackholed IPv6 falls back to IPv4 quickly. Cloud completion, ACP, account services, image hosts, cloud drives, font / typesetting-engine downloads and formula OCR all share the same policy.
- **Works on IPv6-only networks**: connectivity probes cover both IPv4 and IPv6 public targets, so IPv6-only machines are no longer misclassified as offline. FTP retains IPv6 resolution and EPSV passive mode, with control connections capped at 3 seconds.
- **Dual-stack listening**: `bind_dual_stack` binds `[::]:port` with `IPV6_V6ONLY` explicitly disabled so IPv6 and IPv4-mapped connections share one port (falling back to IPv4 when the system lacks IPv6), ready for local preview / LAN collaboration services. Loopback-only internal IPC (such as the ACP bridge) stays on `127.0.0.1` to avoid widening its exposure.
- **Transparent and configurable**: Settings → General → Network Protocol shows three states (IPv6 enabled / IPv6 not ready (using IPv4) / using IPv4), probed on a background thread so the UI never blocks. The probe target defaults to `[2400:3200::1]:443` and can be changed to any `[IPv6]:port`, bare IPv6 address or hostname with AAAA records, persisted across launches. A failed probe never affects core features, and the version line explicitly says "Supports IPv6".

## Exporting & publishing

Markd offers four complementary export paths — pick the one that fits the job:

| Path | Entry point | Dependencies | Best for |
| --- | --- | --- | --- |
| **Self-contained HTML** | `Cmd/Ctrl + Shift + E` | None | Sharing with non-technical colleagues, or browser printing |
| **PDF export (browser print)** | Tools tab → "PDF export" | Local Chrome / Edge / Chromium | Fine control over headers, footers, page numbers, paper, margins and fonts |
| **Native PDF** | Tools tab → "Native PDF" | None (pure Rust layout engine) | WYSIWYG layout matching the editor, with background watermarks and metadata |
| **Pandoc export** | Tools tab → "Pandoc export" | External Pandoc (guided install if missing); PDF also needs a typesetting engine | Word, EPUB, LaTeX and ~55 other formats, or academic typesetting via Typst / XeLaTeX |

- **Self-contained HTML**: CSS, math, highlighting, Mermaid and table styles are all inlined with no external resources; you can embed local images as data URIs ("Embed images when exporting HTML") and open the result automatically. A lone attachment link exports as a file bar with "Download" and "Open in new tab"; a Bilibili video fence becomes a playable `<iframe>`; absolute local paths become `file://` URLs.
- **PDF export (Tools tab)**: clicking opens a theme-matched configuration dialog with **export path** (defaults to the current document's folder and name, with a "Browse…" button), **paper size** (A4 / A3 / Letter / Legal / B5), **orientation**, **scale**, **four margins** (with sync and Compact / Standard / Roomy presets), **font** (preset stacks or custom CSS `font-family`), **body size and line height**, **header and footer**, header font size, table of contents and print background options, plus a paper preview. Headers and footers support `{title}`, `{date}`, `{page}` and `{total}` placeholders, repeated on every page. Confirmation prints via CDP `Page.printToPDF` (real per-page page numbers and an outline, falling back to command-line printing on older browsers); settings persist in `~/.markd/pdf_export.json`.
- **Native PDF**: no external browser required. The dialog configures paper size, orientation, margins, theme background, headers / footers, page numbers, background watermark and PDF metadata (title / author / subject / keywords), with timeout and max-page / max-image-size guards; settings persist in `~/.markd/self_pdf.json`. The layout engine in `markd-core-pdf` renders code blocks, math, tables and theme colors directly in the editor's style.
- **Pandoc export**: the dialog groups ~55 output formats into Word processing / Presentations / Web / E-books / Markup / Academic & typesetting / Data & AST / Wiki, with a destination directory and file name. Export properties on the right include **table of contents** (`--toc`), **numbered headings** (`--number-sections`), **line wrapping** (`--wrap`), **resource search path** (`--resource-path`) and **extra arguments**; a preview below shows the format, target path, properties and engine. All options except directory and file name persist in `~/.markd/pandoc_export.json`.
- **Pandoc PDF engines**: pick a preferred engine (Auto / Typst / XeLaTeX / WeasyPrint), with priority **Typst > XeLaTeX > WeasyPrint**. If none is detected you get an explicit three-way choice — **install Typst automatically**, **install manually / pick a local engine**, or **skip for now** (you can still use the Tools tab's PDF export or export HTML instead). Automatic installation downloads the platform package from official Releases, verifies a pinned SHA-256, unpacks it into the user directory, writes the absolute path into *Preferences → Export → PDF typesetting engine path*, and passes `--pdf-engine=<absolute path>` to Pandoc; after installation or manual selection the pending export resumes with your chosen properties intact. For images, Typst automatically receives `--pdf-engine-opt=--root=/`: Pandoc extracts images to temporary absolute paths while Typst treats leading `/` as project-root-relative, which otherwise causes `file not found`; a custom `--pdf-engine-opt=--root=...` is never duplicated.

## Quick start

Download the installer for your platform from [Releases](https://github.com/whboy10000/markd/releases/latest):

| Platform | File | Notes |
| --- | --- | --- |
| macOS | `Markd-*-macos-intel.dmg` / `apple-silicon.dmg` / `universal.dmg` | Drag Markd into Applications; on "cannot verify developer" run `xattr -d com.apple.quarantine /Applications/Markd.app` |
| Windows | `Markd-*-windows-amd64-setup.exe` / `windows-arm64-setup.exe` (NSIS), plus matching `.msi` (x64 / ARM64) | Install wizard with optional directory; Start-menu and desktop shortcuts created automatically; MSI for managed deployment |
| Linux | `Markd-*-linux-amd64.*` / `linux-arm64.*`: `.deb` / `.rpm` / `.tar.gz` / `.pkg.tar.zst` (Arch) | `sudo dpkg -i Markd-*.deb`, `sudo rpm -i Markd-*.rpm` or `sudo pacman -U Markd-*.pkg.tar.zst`; or run the binary straight from the tarball |

None of the installers bundle **Pandoc** (a separate GPL program): the first time you use Pandoc export, Markd detects it automatically and, if it is missing, opens a guide to download it from pandoc.org or pick a local executable. No font files are shipped.

Building from source requires **Rust 1.85+** (the workspace uses `edition = "2024"`):

```bash
cargo run -p markd                      # launch directly
cargo run -p markd -- path/to/note.md   # open a specific document
cargo build --release -p markd          # output: target/release/markd
```

Linux build dependencies:

```bash
sudo apt-get install -y libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev \
  libxcb-xfixes0-dev libxrandr-dev libxi-dev libgl1-mesa-dev libegl1-mesa-dev \
  libwayland-dev libgtk-3-dev
```

## Shortcuts

See [User manual §14](docs/MANUAL.md#14-快捷键总表) for the complete list; `F1` also shows it inside the app.

| Shortcut | Action |
| --- | --- |
| `Cmd/Ctrl + N` / `O` / `S` | New / Open / Save |
| `Cmd/Ctrl + Shift + O` / `P` | Quick open / Command palette |
| `Cmd/Ctrl + Shift + S` / `E` | Save as / Export HTML |
| `Cmd/Ctrl + 0 … 6` | Paragraph / Heading levels 1–6 |
| `Cmd/Ctrl + B` / `I` / `U` | Bold / Italic / Underline |
| `Cmd/Ctrl + Shift + H` | Highlight `==…==` |
| ``Cmd/Ctrl + Shift + ` `` | Inline code |
| `Cmd/Ctrl + K` | Insert link (paste URL in a popup) |
| `Cmd/Ctrl + F` | In-document find / replace |
| `Cmd/Ctrl + Z` / `Shift + Z` | Undo / Redo |
| `Cmd + Option + C` / `B` | Code block / Math block |
| `Cmd + Option + T` / `Q` | Table / Quote |
| `Cmd + Option + O` / `U` / `X` | Ordered / Unordered / Task list |
| `Cmd/Ctrl + /` or `Cmd/Ctrl + E` | Toggle source mode |
| `F8` / `F9` | Focus / Typewriter mode |
| `Cmd/Ctrl + Shift + L` | Show / hide sidebar |
| `Cmd/Ctrl + J` | Show / hide terminal |
| `Cmd/Ctrl + ,` | Preferences |
| `F1` | Shortcut cheatsheet |

## Architecture

A Cargo workspace of 41 crates with strictly one-way dependencies. Grouped below **by responsibility**, not as a strict parent/child dependency tree:

```text
markd (bin, markd-app)             entry point, icon resources and system events
└─ markd-ui                        app / window orchestration / global action dispatch
   ├─ Editing & rendering   markd-ui-editor, markd-ui-render, markd-ui-code, markd-ui-table,
   │                        markd-ui-shared
   ├─ Diagrams & charts     markd-ui-mindmap, markd-ui-chart, markd-ui-mermaid,
   │                        markd-ui-architecture, markd-ui-livetable
   ├─ Feature panels        markd-ui-features, markd-ui-settings, markd-ui-terminal,
   │                        markd-ui-image-insert, markd-ui-gitgraph, markd-ui-selbar,
   │                        markd-ui-clipboard, markd-formula-ocr
   ├─ Platform & fonts      markd-platform, markd-ui-icons, markd-core-font
   └─ Business facade       markd-core
      ├─ Parsing & theme    markd-core-ast → markd-core-math → markd-core-theme
      ├─ Document & command markd-core-document, markd-core-command
      ├─ Network foundation markd-core-net (IPv4/IPv6 dual-stack HTTP, IPv6 probe, dual-stack listener)
      └─ Media & export     markd-core-media, markd-core-export, markd-core-pandoc,
                            markd-core-backup, markd-core-remote

markd-core-pdf                     native PDF layout engine, called directly by markd-ui;
                                   sits above markd-core and reuses markd-ui-chart /
                                   markd-ui-code / markd-ui-architecture to paint WYSIWYG pages
```

| Layer | Responsibility |
| --- | --- |
| `markd-app` / `markd-ui` | Entry point, windows and menus, tabs, toolbars, dialogs and global action dispatch |
| `markd-ui-*` | Editor viewport, Hybrid View, rendering, syntax highlighting, table toolbar and image export, mind maps, diagrams, settings, terminal, image hosts and feature panels |
| `markd-core-pdf` | Pure-Rust native PDF layout and drawing (text, tables, code blocks, math, images, watermarks); a peer consumer of `markd-core` alongside `markd-ui` |
| `markd-core` | Business facade aggregating AST, document model, commands, export, media, Pandoc, backups and themes |
| `markd-core-*` foundations | `ast` (parsing and lossless round-trip), `math` (formula engine and library), `theme` (colors), `font` (fonts), `net` (IPv4/IPv6 dual-stack HTTP, IPv6 reachability probe and dual-stack listener), `backup` (local version backups), `remote` (remote connections) |

## Performance: measured on a 10-million-character file

**Counting convention**: "characters" in the status bar and writing statistics = non-whitespace characters **after stripping Markdown markers** (in the 10M-character mixed corpus: 10,000,045 Unicode characters / 18.5 MB on disk, 5,946,715 counted characters, ~59.5%). "Words" = whitespace-delimited words plus one per CJK character.

Stress corpus: 10,000,045 Unicode characters / 18.5 MB / 241,046 blocks / 6,345 headings (headings, paragraphs, tables, code blocks, math and Mermaid mixed). Same corpus (macOS x86_64, release build, 1280 px viewport, ppf=2.0; measured 2026-12-27 on a heavily loaded machine, so absolute timings include system variance — look at orders of magnitude and trends):

| Scenario | Before | Now |
| --- | --- | --- |
| Cold first frame | 13,862.9 ms | **132 ms** (180 ms on generated corpus) |
| Idle frame | 5,703.8 ms (worst 9,042.6) | **18.6 ms** (worst 30.4) |
| Scroll frame | 3,864.4 ms (worst 8,446.7) | **29.4 ms** (worst 54.8) |
| Keypress frame | 3,471.1 ms (worst 3,583.0) | **36.3 ms** (worst 59.1) |
| Source mode first / idle / scroll | Cold frame 6.6 s | **219 / 10.7 / 0.7 ms** (generated corpus 306 / 6.8 / 0.7 ms) |
| Sidebar outline first / idle / scroll | — | **432 / 12.6 / 5.6 ms** (6,345 headings, 44 shapes idle) |
| Shapes per frame | 754,878 | **237** (4,511 vertices, tessellation 0.9 ms) |
| Open pipeline | read 44 + parse 1,246 + outline 9.2 + stats 290 ms | full read 51 + parse **1,576** + outline 18.8 + stats 0.0 ms; mmap open **495 ms** |
| Export HTML | — | **5.8–5.9 s** (30.8 MB output) |
| Search (full scan, parallel / serial) | 216 ms (serial) | **25–37 ms / 216 ms** |
| Undo 60 steps | — | Undo stack **5.7 KB**, full undo **0.8 ms** |

The point of all of this is that **per-frame cost does not scale with document length**:

| Technique | Key numbers |
| --- | --- |
| Block layout table + viewport culling, 24 blocks of margin above and below, heights converge on measured values | Idle 18.6 ms, scroll 29.4 ms |
| Full parallel parse once on open, later keystrokes re-parse only the current block; mmap for large files | mmap open 495 ms; pure `ast::parse` ~0.5–1.6 s depending on load |
| Undo stack stores splices (block index + old / new text); only a whole-document replacement degrades to a snapshot | 200 records 3,300 MB → 0.09 MB; 60 steps 5.7 KB, full undo 0.8 ms |
| Per-block incremental statistics, summed instead of recomputed | 290 ms → 0.0 ms |
| Parallel search sharded across blocks with `min(cores, 8)` threads, byte-identical to serial | 93.9 ms → 25–37 ms (serial 216 ms) |
| Syntax highlighting only for visible blocks | Warm frame 63.0 ms → 1.4 ms (100k-character corpus, old baseline) |
| Source mode caches by revision and lays out only ~200 lines near the viewport, with spacers keeping scroll length | Cold frame 6.6 s → **219 ms**; idle 10.7 ms, scroll 0.7 ms; whole-document `set_source` fallback ~2.7–2.9 s |
| Virtualized sidebar lists | 6,345 headings: first frame 432 ms, idle 12.6 ms, scroll 5.6 ms |
| Explicit-width layout, icons rasterized once, RaTeX zero rasterization | Three costs independent of document size |
| Mind-map layout cached by subtree fingerprint, only the changed branch re-laid out, no repaint requests while idle | Editing one node re-lays out only its branch |
| Lazy workspace, scanned in the background only when a panel opens | No synchronous scanning at startup |
| Dev builds optimize only dependencies with `opt-level = 3` | `cargo run` is day-to-day fast, own code stays debuggable |

Block-type costs differ noticeably at the same scale: rich text ~4.4 µs/block, math ~3.0 µs/block, code ~7.3 µs/block, tables ~27.7 µs/block (tables are the most expensive due to multi-line widgets).

**Dropping a real document**: on the bundled fixture `test_docs/markd-1000万字.md` (24.8 MB, 460,319 blocks / 43,488 outline items), driving the full `MarkdApp::ui` frame path at 16 ms/frame, a cold drop becomes interactive in **1,204.7 ms** and warm drops in **716–780 ms**, with the first document frame at 13.7–23.9 ms; the progress card stays responsive throughout. The test machine's load average was 38–47 and the driver exercises CPU-side frames only, so a real GUI adds a few to a few dozen milliseconds of GPU presentation.

Reproduce the measurements (they require `MARKD_STRESS=1`, so plain `cargo test` skips them):

```bash
MARKD_STRESS=1 MARKD_STRESS_TARGET=10000000 MARKD_STRESS_KIND=mixed \
  cargo test --release -p markd-ui-editor stress_ -- --nocapture --test-threads=1
```

A few costs remain perceptible at the ten-million-character scale: building source-mode derived data on first entry takes ~0.2–0.3 s, a cross-block edit falling back to whole-document `set_source` takes ~2.7–2.9 s, HTML export takes ~5.8–5.9 s (30.8 MB), and measuring first-frame row heights for 6,345 headings in the outline tab takes ~0.4 s. More breakdowns and large-document advice live in [User manual §17](docs/MANUAL.md#17-性能表现与大文档建议).

## Configuration, fonts & local backups

Configuration lives in `~/.markd/` in the user directory, never inside the project folder:

| Path | Purpose |
| --- | --- |
| `config.json` | Theme, font, font size, auto-save, image-host tokens, Pandoc and PDF settings (mode 0600) |
| `folds.json` | Block fold state, keyed by absolute document path |
| `fonts/` | Custom fonts (Regular weight preferred) |
| `assets/` | Fallback directory for images inserted into unsaved documents |
| `attachments/` | Remote attachment download cache, keyed by URL hash |
| `pdf_export.json` | Paper, margins, font, headers / footers and other Tools-tab PDF export settings |
| `pandoc_export.json` | Pandoc export properties (TOC, numbering, wrapping, resource path, extra args) |
| `self_pdf.json` | Native PDF page, header / footer, watermark and metadata settings |

**Local backups** are completely local with zero cloud dependency, stored in the platform's standard application data directory (`directories::ProjectDirs` `mark` directory: `~/Library/Application Support/mark/` on macOS, `~/.local/share/mark/` on Linux, `%APPDATA%\mark\` on Windows):

| Path | Purpose |
| --- | --- |
| `versions.db` | SQLite version index (document key, version number, timestamp, type, content hash, size, etc.) |
| `blobs/<sha256>.snap.zst` | Anchor full snapshot (zstd compressed) |
| `blobs/<sha256>.diff.zst` | Byte-level delta from the previous version (zstd compressed again) |
| `config.toml` | Retention policy (anchor interval, max delta size, per-document version cap, tiered retention) |

A version is recorded after every successful manual save, Save As, auto-save or pre-exit save; identical content is deduplicated by SHA-256. Restoring only writes into the editor buffer rather than overwriting the file on disk — the source file changes only after you confirm a save, and the history chain stays intact.

**Default app association**: installers declare `.md` and `.markdown` file associations on macOS / Windows / Linux, and the app sets itself as the default handler on first launch. *Preferences → General → Default application* lets you pick extensions, check status or re-apply the association; running a bare development binary never changes system associations.

**Fonts on demand**: body text uses **Alibaba PuHuiTi 3.0** by default, and Latin text in inline code / code blocks / code groups uses **JetBrains Mono**. Due to licensing, **no font files ship with the installer**: on first launch Markd downloads them in the background, verifies SHA-256 and activates them; if already installed on the system they are detected, and a failed download falls back to system CJK fonts with the reason and a retry button under *Settings → Font Library*.

**Typst automatic installation** puts the executable in the user directory: `~/Library/Application Support/Typst/bin` on macOS, `%LOCALAPPDATA%\Programs\Typst\bin` on Windows and `~/.local/bin` on Linux. Set `MARKD_TYPST_MIRROR` to use a custom download mirror.

## Build & release

GitHub Actions builds and releases automatically (`.github/workflows/` split into `ci.yml` / `test.yml` / `release.yml` / `release-macos.yml` / `release-linux.yml` / `release-windows.yml`): pull requests only run the Ubuntu test suite (`cargo test --workspace --locked`); release builds and packaging run across five jobs for pushes to `main` / `master`, `v*` / `20*` tags, or manual dispatch (macOS Intel/Universal; Linux amd64 and arm64; Windows amd64 and arm64), with artifacts uploaded as Actions Artifacts. Pushes to main update the rolling `latest` release, and tags create a release for that version — macOS produces Intel / Apple Silicon / universal DMGs (`scripts/package-macos.sh`), Linux produces `.deb` / `.rpm` / `.tar.gz` / Arch `.pkg.tar.zst` (`scripts/package-linux.sh`), and Windows produces NSIS installers and MSI packages (`scripts/package-windows.ps1`). All three packaging scripts are shared between local builds and CI, and a single `SHA256SUMS.txt` is generated at release time. CI runners are pinned (`ubuntu-26.04` / `ubuntu-26.04-arm` / `macos-15-intel` / `windows-latest` / `windows-11-arm`) — we don't chase `*-latest` to avoid migration banners.

For detailed walkthroughs, recipes and known limitations, see the [User manual](docs/MANUAL.md) (Chinese).

## License

This project is released under the [PolyForm Noncommercial License 1.0.0](LICENSE): any **noncommercial use** (personal study, research, hobby projects, use by charities / educational institutions / government bodies, etc.) may freely use, modify, and distribute the software; **commercial use requires separate authorization from the author**. See [`LICENSE`](LICENSE) for the full license text.

For commercial licensing scope, how to obtain a license and contact details, see [`COMMERCIAL.md`](COMMERCIAL.md) (Chinese); see [`TELEMETRY.md`](TELEMETRY.md) for the license-condition heartbeat (telemetry), its data scope and degradation rules.

Third-party software, dependencies and assets (including the Apache-2.0 license of the bundled `markd-agent`) are listed in [`THIRD-PARTY-NOTICES`](THIRD-PARTY-NOTICES).

Copyright (c) 2026 aurelianus
