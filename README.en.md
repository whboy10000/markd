# Markd

[![License: PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/License-PolyForm_Noncommercial_1.0.0-blue)](./LICENSE)
[![Build](https://github.com/whboy10000/markd/actions/workflows/build.yml/badge.svg)](https://github.com/whboy10000/markd/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/whboy10000/markd?display_name=tag&sort=date)](https://github.com/whboy10000/markd/releases/latest)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)](#quick-start)

[简体中文](README.md) · **English** · [User manual](docs/MANUAL.md) (Chinese)

A desktop Markdown editor built from scratch in pure Rust + egui. No web kernel, no Tauri/Electron, no off-the-shelf editor component — from Markdown parsing to every pixel on screen, Markd draws it all itself.

![Markd light theme](assets/screenshots/main-light.png)

*Light theme: callouts, annotation underlines, tables and in-place editing*

![Markd dark theme](assets/screenshots/main-dark.png)

*Dark theme: the same document, with syntax and math colors driven by the theme*

## Why Markd

| Dimension | Markd | Electron / WebView editors |
| --- | --- | --- |
| Binary size | Single-file executable, 8–19 MB installers | 100 MB+, bundles Chromium |
| Memory | Native GUI, tens of MB | One Chromium process to start |
| Rendering | egui immediate mode, straight to GPU | DOM + CSS layout, layered indirection |
| Long documents | 10-million-character files stay editable (1.5 ms idle frame) | Scrolling / typing stutter is common |
| Parsing | In-house AST, lossless round-trip | Round-trip through HTML, format drift |

## Hybrid View

**The current block shows source; every other block renders live.** Click any paragraph to edit it — that block turns into Markdown source so you can edit characters precisely; move focus away and it returns to rich text. You keep the intuitiveness of WYSIWYG editors like Typora without auto-formatting "eating" details in your source file — indentation, blank lines and original marker order all survive untouched.

## Native mind map

Insert → Mind Map opens a movable, resizable canvas editor: an indented outline on the left, a live preview on the right; click to select, double-click to rename, drag nodes around. On drop, a node snaps into its sibling slot and the tree re-layouts. You can switch between right / left / both-sides layouts, pick from **35 node shapes**, 51 palettes, font size, fill, border and connector styles, canvas background and watermarks, plus frames, annotations, summaries and relationship lines. The canvas supports panning, zooming and a collapsible outline.

In the document it remains a plain `mindmap` fence (`mermaid` is accepted too): the body is just an indented outline, and style directives live on an `@style` line — no proprietary binary format.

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

## Features

**Editing** Block-level WYSIWYG for headings, paragraphs, quotes, lists (including task lists), tables, code blocks, math, Mermaid, mind maps, images, attachments (a lone `PDF` / `Word` / `Excel` link), footnotes, YAML front matter and `[TOC]`; continuous cross-block drag selection (the active block stays in edit mode so layout doesn't jump); right-click "Copy as / Paste as" for Markdown, plain text and HTML; 30+ shortcuts with `F1` cheatsheet; inline `==highlight==` as a first-class marker alongside bold, italic, strikethrough and inline code, fully nestable. Font colors, five callout styles and annotations all use standard HTML tags. The toolbar's line-break button inserts a real newline in paragraphs and table cells (the break happens immediately, the caret lands at the start of the next line, and table writes turn it into `<br>`), and a `<br>` tag in headings / quotes / lists; clicking into that block reveals the raw tag (partial-source mode). Insert → Embedded HTML drops `<span style="color:red; font-size:18px">` coloured text, a `<div style="background:#eee; padding:10px">` box or an `<hr>` rule into the body — the file stays plain Markdown and these tags are standard HTML; other renderers keep the tag semantics, but whether the styles apply depends on the renderer. An attachment is just a normal Markdown link (other renderers still see a link); Markd draws it as a card by extension — local files open in the system default app, remote files are downloaded to `~/.markd/attachments` in the background and opened automatically.

**Callouts & annotations** Five GitHub-style callouts — `> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!CAUTION]`, `[!WARNING]` — each with its own icon and semantic color; the body inside is regular Markdown, and pressing Enter in edit mode continues the `> ` prefix. Annotations are written as `<span data-note="text" data-tag="label">content</span>`: rendered as a dashed underline, with a hover bubble showing the tag, note and metadata. Exported HTML ships the same pure-CSS interaction with no JavaScript.

**Images & image hosts** Paste a screenshot, use the menu / `Cmd + Ctrl + I`, or drag a file in; drag the lower-right handle to resize, and the width is written back as `{width=N}`. Image insertion has three modes — local / cloud / both. In "both" mode the image is local first, then uploaded in the background and swapped for a public URL; you can also choose to keep the local link. Eight hosts are supported: GitHub, Gitee, Alibaba Cloud OSS, Qiniu Kodo, Volcano Engine TOS, Baidu BOS, Huawei OBS and Tencent COS. Path templates accept `{year}` `{month}` `{day}` `{random}` `{filename}` and more. Right-click a single image to "Upload to cloud / Upload and replace"; the toolbar's "Images to cloud" action converts every local image in the document to a durable public link in one go.

**Markdown** Embedded HTML tags (`<span style>` color and size, `<div style>` background boxes, `<br>` breaks, `<hr>` rules, `<span data-note>` annotations), ATX / Setext headings, ordered / unordered / nested lists, nested quotes, links, images, horizontal rules, hard breaks; GFM tables with alignment, strikethrough, task lists and fenced code blocks; super / subscript, autolinks and auto-numbered `[^1]` footnotes; top-of-file YAML front matter rendered as its own code-block panel, never mixed into the body.

**Math & diagrams** Inline `$...$`, display `$$...$$` and fenced `math` syntaxes; inline math aligns to the text baseline, display math is centered and scales down uniformly when too wide. RaTeX lays LaTeX out into a display list, lyon tessellates it and epaint `Mesh` draws it straight to GPU — **no PNG, no texture upload, no bitmap cache**; shapes are cached by (formula, font size, display mode). 25+ Mermaid diagram types (flowchart / sequence / gantt / mindmap / sankey / kanban / C4 and more) are all self-rendered — no mermaid.js.

**Code & workspace** In-house lexical highlighting: 10 colour families (Rust / Python / JavaScript / C-like / Markup / CSS / data formats / Shell / SQL / generic), per-language line and block comment syntax, and dedicated keyword tables for Dockerfile, Makefile, CMake, Terraform, Nginx, Lua, Haskell, Ruby, Go, LaTeX, MATLAB, Julia, R, Elixir, Clojure, Solidity and GraphQL. A 460+ row language dropdown where every spelling is its own entry — `cpp`/`c++`/`cxx`/`cc`, `dart`/`flutter`, `yaml`/`yml`/`k8s`/`github-actions` — clicking a row writes exactly that spelling into the fence, and aliases highlight identically. One-click copy, a VS Code-style line-number gutter that widens with the line count, and current-line highlight. Folder workspaces scan with a 4,000-file / 60k-entry safety net, plus outline jumping, `Cmd/Ctrl+Shift+O` quick open, `[[wiki-link]]` backlink graph, full-text search, writing statistics, version snapshots and drag-to-open.

**Navigation & anchors** Outline jumping, command palette, in-document find / replace, workspace-wide search and a backlink graph. Insert → Anchor generates GitHub-compatible heading slugs and supports same-file jumps, cross-file jumps, custom ids and hand-written `<a id="…">`; HTML export and `[TOC]` share the same anchor allocation, so every table-of-contents entry lands in the right place.

**Writing & terminal** Source mode, focus mode `F8` (only the current paragraph stays bright), typewriter mode `F9` (the editing line stays centered) and configurable auto-save. A PTY-based interactive shell supports colored output and alternate-screen apps (vim / less / htop); panel resizing syncs rows and columns (`SIGWINCH`). When the terminal has focus, every app shortcut except `Cmd/Ctrl+J` is handed to the shell.

**Export** Self-contained HTML export with CSS, math, highlighting, Mermaid and table styles all inlined — printable to PDF from any browser. A lone attachment link exports as a file bar with "Download" and "Open in new tab"; a Bilibili video fence becomes a playable `<iframe>`; absolute local paths become `file://` URLs. **Pandoc 3.14 is bundled**, and the tool tab's "Pandoc export" offers about 55 output formats (Word, EPUB, LaTeX, reStructuredText, AsciiDoc and more). "Export PDF" drives headless Chrome / Edge / Chromium, adding a printed table of contents and PDF sidebar bookmarks automatically.

**Appearance & settings** Light / dark themes drive syntax and math colors, with 15 theme colors individually overridable. The settings window has nine icon-labelled categories, search, toggle switches and "Restore defaults". A macOS native menu bar plus custom title bar; 220+ SVG icons embedded at compile time and rasterized once at runtime.

## Quick start

Download the installer for your platform from [Releases](https://github.com/whboy10000/markd/releases/latest):

| Platform | File | Notes |
| --- | --- | --- |
| macOS | `Markd-*-macos-intel.dmg` / `apple-silicon.dmg` / `universal.dmg` | Drag Markd into Applications; on "cannot verify developer" run `xattr -d com.apple.quarantine /Applications/Markd.app` |
| Windows | `Markd-*-windows-setup.exe` | Install wizard with optional directory; Start-menu and desktop shortcuts created automatically |
| Linux | `Markd-*-linux-amd64.deb` / `.rpm` / `.tar.gz` | `sudo dpkg -i Markd-*.deb` or `sudo rpm -i Markd-*.rpm`; or run the binary straight from the tarball |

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

| Shortcut | Action |
| --- | --- |
| `Cmd/Ctrl + S` / `Shift + S` | Save / Save as |
| `Cmd/Ctrl + O` | Open file |
| `Cmd/Ctrl + Shift + O` | Quick open |
| `Cmd/Ctrl + N` | New document |
| `Cmd/Ctrl + P` | Command palette |
| `Cmd/Ctrl + ,` | Preferences |
| `Cmd/Ctrl + 1 / 2 / 3` | Heading level 1 / 2 / 3 |
| `Cmd/Ctrl + B / I / K` | Bold / Italic / Link (paste URL in a popup) |
| ``Cmd/Ctrl + Shift + ` `` | Inline code |
| ``Ctrl + Shift + ` `` | Strikethrough |
| `Cmd + Option + C` / `B` | Code block / Math block |
| `Cmd + Option + T` / `Q` | Table / Quote |
| `Cmd + Option + O` / `U` | Ordered / Unordered list |
| `Cmd/Ctrl + /` | Toggle source mode |
| `Cmd/Ctrl + F` | Full-text search |
| `Cmd/Ctrl + Shift + L` | Show / hide sidebar |
| `Cmd + Ctrl + 1` | Show outline |
| `F8` / `F9` | Focus / Typewriter mode |
| `Cmd/Ctrl + J` | Show / hide terminal |
| `Cmd/Ctrl + Z` / `Shift + Z` | Undo / Redo |
| `Cmd/Ctrl + Shift + E` | Export HTML |
| `F1` | Shortcut cheatsheet |

## Architecture

A Cargo workspace with strictly one-way dependencies. `markd-core` is the business facade, while `markd-ui` is split into small crates by UI responsibility:

```text
markd (bin)                 entry point + icon resources
└─ markd-ui                app / window orchestration / global action dispatch
   ├─ markd-ui-editor       editor viewport, Hybrid View, selection and input
   ├─ markd-ui-render       block rendering, inline widgets, image and attachment cards
   ├─ markd-ui-mindmap      native mind-map canvas, layout cache and SVG / bitmap export
   ├─ markd-ui-chart        self-rendered math and Mermaid
   ├─ markd-ui-settings     preferences window
   ├─ markd-ui-terminal     PTY terminal
   ├─ markd-ui-image-insert image insertion and image-host upload
   ├─ markd-ui-clipboard    clipboard access
   ├─ markd-ui-features     command palette, find, statistics and other panels
   ├─ markd-ui-icons        compile-time SVG icons
   ├─ markd-ui-shared       shared types between UI crates
   └─ markd-platform        macOS native menu bar (muda) / font loading
      └─ markd-core         facade: ast / document / command / export / media / pandoc / theme
```

`markd-core` is split by responsibility too: `markd-core-ast` (parsing and lossless round-trip), `markd-core-document` (block model and edit operations), `markd-core-command` (command table), `markd-core-export` (HTML export), `markd-core-media` (workspace, image hosts, attachments, config), `markd-core-pandoc` (Pandoc process wrapper) and `markd-core-theme` (colors and themes).

## Performance: measured on a 10-million-character file

Stress corpus: 10,000,045 Unicode characters / 18.5 MB / 241,046 blocks / 6,345 headings (headings, paragraphs, tables, code blocks, math and Mermaid mixed). Same corpus (macOS x86_64, release build, 1280 px viewport, ppf=2.0; measured 2026-12-27 on a heavily loaded machine, so absolute timings include system variance — look at orders of magnitude and trends):

| Scenario | Before | Now |
| --- | --- | --- |
| Cold first frame | 13,862.9 ms | **132 ms** (180 ms on generated corpus) |
| Idle frame | 5,703.8 ms (worst 9,042.6) | **18.6 ms** (worst 30.4) |
| Scroll frame | 3,864.4 ms (worst 8,446.7) | **29.4 ms** (worst 54.8) |
| Keypress frame | 3,471.1 ms (worst 3,583.0) | **36.3 ms** (worst 59.1) |
| Shapes per frame | 754,878 | **237** (4,511 vertices, tessellation 0.9 ms) |
| Open pipeline | read 44 + parse 1,246 + outline 9.2 + stats 290 ms | full read 51 + parse **1,576** + outline 18.8 + stats 0.0 ms; mmap open **495 ms** |

The point of all of this is that **per-frame cost does not scale with document length**:

| Technique | Key numbers |
| --- | --- |
| Block layout table + viewport culling, 24 blocks of margin above and below, heights converge on measured values | Idle 18.6 ms, scroll 29.4 ms |
| Full parallel parse once on open, later keystrokes re-parse only the current block; mmap for large files | mmap open 495 ms; pure `ast::parse` ~0.5–1.6 s depending on load |
| Undo stack stores splices (block index + old / new text); only a whole-document replacement degrades to a snapshot | 200 records 3,300 MB → 0.09 MB; 60 steps 5.7 KB, full undo 0.8 ms |
| Per-block incremental statistics, summed instead of recomputed | 290 ms → 0.0 ms |
| Parallel search sharded across blocks with `min(cores, 8)` threads, byte-identical to serial | 93.9 ms → 25–37 ms (serial 216 ms) |
| Syntax highlighting only for visible blocks | Warm frame 63.0 ms → 1.4 ms (100k-character corpus, old baseline) |
| Source mode caches by revision and lays out only ~200 lines near the viewport, with spacers keeping scroll length | Cold frame 6.6 s → **219 ms**; idle 10.7 ms, scroll 0.7 ms; whole-document `set_source` fallback ~2.7 s |
| Virtualized sidebar lists | 6,345 headings: first frame 432 ms, idle 12.6 ms, scroll 5.6 ms |
| Explicit-width layout, icons rasterized once, RaTeX zero rasterization | Three costs independent of document size |
| Mind-map layout cached by subtree fingerprint, only the changed branch re-laid out, no repaint requests while idle | Editing one node re-lays out only its branch |
| Lazy workspace, scanned in the background only when a panel opens | No synchronous scanning at startup |
| Dev builds optimize only dependencies with `opt-level = 3` | `cargo run` is day-to-day fast, own code stays debuggable |

Reproduce the measurements (they require `MARKD_STRESS=1`, so plain `cargo test` skips them):

```bash
MARKD_STRESS=1 MARKD_STRESS_TARGET=10000000 \
  cargo test --release -p markd-ui-editor stress -- --nocapture --test-threads=1
```

Reference point at 1M characters / 24,420 blocks (old baseline): open pipeline read 4.4 + parse 49.9 + outline 0.8 + stats 0.1 ms; idle 1.2 ms, scroll 4.0 ms, keypress 2.5 ms; 137 MB resident; HTML export 189.9 ms; full-text scan 2.6 ms parallel vs 9.9 ms serial. RSS was unavailable in this test environment, so the resident-memory figure was not updated.

A few costs remain perceptible at the ten-million-character scale: building source-mode derived data on first entry takes ~0.2–0.3 s, and a cross-block edit falling back to whole-document `set_source` takes ~2.7–2.9 s; HTML export takes ~5.8–5.9 s (30.8 MB); measuring first-frame row heights for 6,345 headings in the outline tab takes ~0.4 s. See `docs/MANUAL.md` §17 for the full breakdown and reproduction command.

### Dropping a real document: first-load latency

The "cold first frame 132 ms" above measures **one frame after the document is already installed in a tab** — it excludes reading, parsing and the progress overlay. Dropping a file into the editor takes a different end-to-end path: `handle_dropped_files` → `DocumentLoading::start` (files ≥ 10 MB are loaded on a background thread: mmap read, parallel parse, outline and fold restoration) → `poll_document_load` smoothly advances the progress card each frame → `install_loaded_document` → first document frame.

Measured on the bundled fixture `test_docs/markd-1000万字.md`: 24.8 MB, 14,074,671 Unicode characters, 10,084,905 counted characters, **460,319 blocks / 43,488 outline items** (roughly 2× the blocks and 7× the headings of the generated corpus above). With a release build, real drop events injected and the full `MarkdApp::ui` frame path driven at 16 ms/frame (60 fps):

| Scenario | Drop → interactive | Loading overlay frames | First document frame |
| --- | --- | --- | --- |
| Cold (first open, page cache cold) | **1,204.7 ms** | 36 frames | 23.9 ms |
| Warm (3 runs) | **716.0 / 779.6 / 769.3 ms** | 23–26 frames | 13.7–15.8 ms |

Open-pipeline breakdown for the same file: full read 57.2 ms, parallel parse 1,000.3 ms, `Document::new` 534.1 ms, outline 33.7 ms, stats 0.0 ms, source rewrite 43.5 ms; the mmap path actually used by background loading takes **735.0 ms**. So the background work finishes in ~0.74 s, and the extra ~0.3–0.5 s until the tab appears is the intentional progress-bar smoothing plus a ≥ 90 ms hold at 100% — not a parsing stall. The UI stays responsive with the progress card throughout.

Test machine load average was 38–47 (not idle); the driver exercises CPU-side app frames only, excluding wgpu/GPU presentation and window creation, so a real GUI adds a few to a few dozen milliseconds.

## Configuration & fonts

Configuration and version snapshots live under `~/.markd/` in the user directory, never inside the project folder:

| Path | Purpose |
| --- | --- |
| `config.json` | Theme, font, font size, auto-save, image-host tokens, Pandoc and PDF settings, etc. |
| `folds.json` | Block fold state, keyed by absolute document path |
| `fonts/` | Custom fonts (Regular weight preferred) |
| `assets/` | Where inserted images are written locally |
| `attachments/` | Remote attachment download cache, keyed by URL hash |
| `snapshots/` | Version snapshots (time machine), indexed by `snapshots/index.json` |

Body text uses **Alibaba PuHuiTi 3.0** by default. It is **not bundled with the installer** (the official license only covers downloading, installing and using the font): on first launch Markd downloads the 55 Regular and 85 Bold weights from a public CDN into `~/.markd/fonts/` in the background and verifies their SHA-256 before activating them; if the font is already installed on the system it is detected and nothing is downloaded. A failed download never blocks the app — body text falls back to PingFang / Source Han Sans / Microsoft YaHei and other system CJK fonts, and you can inspect the error and retry under *Settings → Font Library*. Manual installation still works: drop the font files into `~/.markd/fonts/` or a system font directory. Inline code / code blocks / code groups use **JetBrains Mono** for Latin text, downloaded on demand as well (Regular + Bold), with the same PuHuiTi fallback for Chinese. **The installer ships no font files at all** — every font is downloaded on demand from *Settings → Font Library* and activated after its SHA-256 is verified.

## Build

GitHub Actions builds on macOS / Windows / Linux automatically (`.github/workflows/build.yml`): every push to `main` / `master` and every PR runs compile & tests with artifacts uploaded as Actions Artifacts; pushing a `v*` / `20*` tag creates a Release automatically — macOS produces Intel / Apple Silicon / universal DMGs (`scripts/package-macos.sh`, same logic locally and in CI), Linux produces `.deb` / `.rpm` / `.tar.gz`, and Windows produces an NSIS installer. All three platforms bundle **Pandoc 3.14** via `scripts/fetch-pandoc.sh`; the third-party license text lives in `packaging/third-party/PANDOC-LICENSE.md`. CI runners are pinned (`ubuntu-26.04` / `macos-latest` / `windows-latest`) — we don't chase `*-latest` to avoid migration banners.

## License

This project is released under the [PolyForm Noncommercial License 1.0.0](LICENSE): any **noncommercial use** (personal study, research, hobby projects, use by charities / educational institutions / government bodies, etc.) may freely use, modify, and distribute the software; **commercial use requires separate authorization from the author**. See [`LICENSE`](LICENSE) for the full license text.

Copyright (c) 2026 aurelianus
