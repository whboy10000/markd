//! 标签页管理、打开/保存文档与链接跳转。

use super::*;

/// 「插入 HTML 内嵌」弹窗的四个预设：按钮名 + 片段模板。
/// 模板就是文档里该写的原文（标准 HTML，别的渲染器照常识别），用户可在框里接着改。
pub(super) const HTML_PRESETS: [(&str, &str); 4] = [
    (
        "文字样式",
        r#"<span style="color:red; font-size:18px;">红色大号文字</span>"#,
    ),
    (
        "提示框",
        r#"<div style="background:#eee; padding:10px;">灰色背景提示框</div>"#,
    ),
    ("分割线", "<hr>"),
    ("换行", "<br>"),
];

/// 把正整数转成中文数字，用于未命名标签的默认名（新建标签页一 / 二 / …）。
/// 常用范围按中文习惯拼：11=十一、20=二十、21=二十一、101=一百零一。
/// 超出 999 直接退回阿拉伯数字，免得默认名长得离谱。
fn chinese_number(n: usize) -> String {
    const D: [&str; 10] = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
    if n == 0 {
        return "零".to_string();
    }
    if n > 999 {
        return n.to_string();
    }
    if n < 10 {
        return D[n].to_string();
    }
    if n < 20 {
        return format!("十{}", if n == 10 { "" } else { D[n - 10] });
    }
    if n < 100 {
        let (tens, ones) = (n / 10, n % 10);
        return format!(
            "{}{}{}",
            D[tens],
            "十",
            if ones == 0 { "" } else { D[ones] }
        );
    }
    let (hundreds, rest) = (n / 100, n % 100);
    let head = format!("{}百", D[hundreds]);
    if rest == 0 {
        return head;
    }
    if rest < 10 {
        return format!("{head}零{}", D[rest]);
    }
    format!("{head}{}", chinese_number(rest))
}

impl MarkdApp {
    /// 大纲显隐开关：正在显示时切回文件树（隐藏），否则显示大纲面板。
    pub(super) fn toggle_outline(&mut self) {
        let showing = self.config.show_sidebar && self.side_tab == SideTab::Outline;
        let (show_outline, tab) = outline_toggle(showing);
        self.config.show_outline = show_outline;
        self.side_tab = tab;
        if !showing {
            self.config.show_sidebar = true;
        }
        self.config.save();
    }

    /// 打开快速打开面板，路径默认填当前工作区。
    pub(super) fn open_quick_palette(&mut self) {
        self.palette.open_with(PaletteMode::Files);
        if self.palette.dir.is_empty() {
            self.palette.dir = self
                .root
                .as_ref()
                .map(|r| r.to_string_lossy().to_string())
                .unwrap_or_default();
        }
    }

    /// 生成新的标签编号。
    pub(super) fn next_tab_uid(&mut self) -> u64 {
        self.next_uid += 1;
        self.next_uid
    }

    /// 把当前活动标签的状态存回 tabs[active]，切标签/关标签前调用。
    /// 存完后 self.doc 等字段是空占位值，必须紧跟 load_tab。
    pub(super) fn stash_active(&mut self) {
        if self.active >= self.tabs.len() {
            return;
        }
        let tab = &mut self.tabs[self.active];
        tab.path = self.doc.path.clone();
        tab.state = Some(TabState {
            doc: std::mem::replace(&mut self.doc, Document::new("", None)),
            editor: std::mem::take(&mut self.editor),
            outline: std::mem::take(&mut self.outline),
            stats: std::mem::take(&mut self.stats_cache),
        });
    }

    /// 把 tabs[i] 暂存的状态换进活动字段。
    pub(super) fn load_tab(&mut self, i: usize) {
        let Some(st) = self.tabs.get_mut(i).and_then(|t| t.state.take()) else {
            return;
        };
        self.active = i;
        self.doc = st.doc;
        self.editor = st.editor;
        self.outline = st.outline;
        self.stats_cache = st.stats;
        self.stats_at = std::time::Instant::now();
        self.stats.tick(self.stats_cache.words);
        self.config.last_file = self
            .doc
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string());
    }

    /// 标签标题：已保存的用文件名，未保存的用「未命名-N」。
    pub(super) fn tab_label(&self, i: usize) -> String {
        let Some(t) = self.tabs.get(i) else {
            return String::new();
        };
        let path = t
            .path
            .clone()
            .or_else(|| t.state.as_ref().and_then(|s| s.doc.path.clone()));
        match path {
            Some(p) => p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "未命名".to_string()),
            None => format!("未命名-{}", t.seq.max(1)),
        }
    }

    /// 标题栏标签的显示名：未命名文档按新建顺序叫「新建标签页一 / 二 / …」，
    /// 已保存的沿用文件名。序号来自 Tab.seq（新建时递增），关掉旧标签后新建
    /// 不会重用同名，避免两个标签都叫「新建标签页一」。
    pub(super) fn tab_display_label(&self, i: usize) -> String {
        let Some(t) = self.tabs.get(i) else {
            return String::new();
        };
        let named = t.path.is_some() || t.state.as_ref().is_some_and(|s| s.doc.path.is_some());
        if named {
            self.tab_label(i)
        } else {
            format!("新建标签页{}", chinese_number(t.seq.max(1)))
        }
    }

    /// 标签是否有未保存的修改（活动标签的状态在 self.doc 里）。
    pub(super) fn tab_dirty(&self, i: usize) -> bool {
        if i == self.active && i < self.tabs.len() {
            return self.doc.dirty;
        }
        self.tabs
            .get(i)
            .and_then(|t| t.state.as_ref())
            .map(|s| s.doc.dirty)
            .unwrap_or(false)
    }

    /// 切换到第 i 个标签；首页随之退出。
    pub(super) fn switch_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        self.home = false;
        if i == self.active {
            return;
        }
        self.stash_active();
        self.load_tab(i);
    }

    /// 关闭第 i 个标签；关掉活动标签后由右侧（没有则左侧）接手，全关则回首页。
    pub(super) fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        let was_active = i == self.active;
        let label = self.tab_label(i);
        let dirty = self.tab_dirty(i);
        if was_active && self.tabs.len() == 1 {
            self.tabs.clear();
            self.doc = Document::new("", None);
            self.editor = EditorState::default();
            self.outline.clear();
            self.stats_cache = Default::default();
            self.active = 0;
            self.home = true;
            self.status = "已关闭全部标签".to_string();
            return;
        }
        if was_active {
            self.stash_active();
        }
        self.tabs.remove(i);
        if was_active {
            let next = i.min(self.tabs.len() - 1);
            self.load_tab(next);
        } else if i < self.active {
            self.active -= 1;
        }
        self.status = if dirty {
            format!("已关闭 {}（未保存的修改已丢弃）", label)
        } else {
            format!("已关闭 {}", label)
        };
    }

    /// 打开文件：已经开着的标签直接切过去，否则新建一个标签。
    pub(super) fn open_file(&mut self, path: PathBuf) {
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| t.path.as_deref() == Some(path.as_path()))
        {
            self.switch_tab(i);
            self.status = format!(
                "已切换到 {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            );
            return;
        }
        match workspace::read(&path) {
            Ok(text) => {
                self.home = false;
                self.push_recent(&path);
                self.stash_active();
                let doc = Document::open(text, Some(path.clone()));
                let mut editor = EditorState {
                    focus_req: Some(0),
                    ..Default::default()
                };
                // 还原上次保存的折叠状态。
                editor.folded = editor::load_folds(&path, &doc);
                let outline = doc.outline();
                let uid = self.next_tab_uid();
                self.tabs.push(Tab {
                    uid,
                    path: Some(path.clone()),
                    seq: 0,
                    state: Some(TabState {
                        doc,
                        editor,
                        outline,
                        stats: Default::default(),
                    }),
                });
                let i = self.tabs.len() - 1;
                self.load_tab(i);
                self.refresh_stats();
                self.refresh_tree();
                self.config.last_file = Some(path.to_string_lossy().to_string());
                self.config.save();
            }
            Err(e) => self.status = format!("打开失败: {}", e),
        }
    }

    /// 新建标签页：先在内存里建空白文档，Ctrl/Cmd+S 时才问保存路径。
    pub(super) fn new_document(&mut self) {
        self.untitled_seq += 1;
        self.stash_active();
        let editor = EditorState {
            focus_req: Some(0),
            ..Default::default()
        };
        let uid = self.next_tab_uid();
        self.tabs.push(Tab {
            uid,
            path: None,
            seq: self.untitled_seq,
            state: Some(TabState {
                doc: Document::new("", None),
                editor,
                outline: Vec::new(),
                stats: Default::default(),
            }),
        });
        let i = self.tabs.len() - 1;
        self.load_tab(i);
        self.home = false;
        self.status = "已新建 Markdown 文档，Ctrl/Cmd+S 选择保存路径".to_string();
    }

    /// 保存：已有路径的文档直接原地写回（像 VS Code 一样，不再弹框）；
    /// 新建的未命名文档才需要先选保存路径。
    pub(super) fn save(&mut self) {
        if self.tabs.is_empty() {
            self.status = "没有可保存的文档".to_string();
            return;
        }
        if let Some(p) = self.doc.path.clone() {
            self.save_to(p);
            return;
        }
        self.save_as();
    }

    /// 另存为：总是弹保存位置选择框（原生对话框），选好路径再写盘。
    pub(super) fn save_as(&mut self) {
        if self.tabs.is_empty() {
            self.status = "没有可保存的文档".to_string();
            return;
        }
        let current = self
            .doc
            .path
            .clone()
            .or_else(|| self.tabs.get(self.active).and_then(|t| t.path.clone()));
        let default_name = current
            .as_ref()
            .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_else(|| format!("{}.md", self.tab_label(self.active)));
        let start_dir = current
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .or_else(|| self.root.clone());
        let mut dialog = rfd::FileDialog::new()
            .set_title("选择保存路径")
            .add_filter("Markdown", &["md", "markdown"])
            .set_file_name(default_name);
        if let Some(d) = start_dir.filter(|p| p.is_dir()) {
            dialog = dialog.set_directory(d);
        }
        match dialog.save_file() {
            Some(p) => self.save_to(p),
            None => self.status = "已取消保存".to_string(),
        }
    }

    /// 把当前文档写到指定路径，并同步标签、最近打开、文件树。
    pub(super) fn save_to(&mut self, path: PathBuf) {
        let path = with_md_ext(path);
        self.doc.path = Some(path.clone());
        match self.doc.save() {
            Ok(()) => {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.path = Some(path.clone());
                }
                self.snapshots.capture(&self.doc);
                self.config.last_file = Some(path.to_string_lossy().to_string());
                self.push_recent(&path);
                self.refresh_tree();
                // 折叠状态随文档路径一起落盘（覆盖「首次另存为」后才确定路径的情况）。
                editor::save_folds(&path, &self.doc, &self.editor.folded);
                self.status = "已保存".to_string();
            }
            Err(e) => self.status = format!("保存失败: {}", e),
        }
    }

    pub(super) fn set_workspace(&mut self, path: PathBuf) {
        if !path.is_dir() {
            self.status = format!("不是有效目录: {}", path.display());
            return;
        }
        self.root = Some(path.clone());
        self.expanded.insert(path.clone());
        self.config.workspace = Some(path.to_string_lossy().to_string());
        self.config.save();
        self.workspace_input = path.to_string_lossy().to_string();
        self.terminal.set_cwd(path.clone());
        self.refresh_tree();
        self.status = format!("工作区: {}", path.display());
    }

    pub(super) fn export_html(&mut self) {
        match crate::export::export_html(
            self.doc.path.as_deref(),
            &self.doc.source(),
            &self.doc.title(),
            self.theme.kind.is_dark(),
        ) {
            Ok(_) => self.status = "已导出 HTML".to_string(),
            Err(e) => self.status = format!("导出失败: {}", e),
        }
    }

    /// 打开 Pandoc 导出弹窗。格式默认值来自设置页，目录与文件名来自当前文档；
    /// 用户在弹窗里改的东西只作用于这一次导出。
    pub(super) fn open_pandoc_export_dialog(&mut self) {
        let format = crate::pandoc::format_by_id(&self.config.pandoc_format)
            .copied()
            .unwrap_or_else(|| *crate::pandoc::format_by_id("html5").unwrap());
        let (dir, name) = match self.doc.path.as_deref() {
            Some(p) => (
                p.parent()
                    .map(|d| d.to_string_lossy().to_string())
                    .unwrap_or_default(),
                p.file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
            ),
            None => (String::new(), self.doc.title()),
        };
        self.pandoc_dialog = PandocExportDialog {
            open: true,
            format_id: format.id.to_string(),
            dir,
            name,
        };
    }

    /// 弹窗里填写的目录/文件名 → 实际落盘路径。扩展名始终由格式决定，
    /// 文件名留空时用 `untitled`，目录留空时落到当前工作目录。
    pub(super) fn pandoc_export_target(
        dir: &str,
        name: &str,
        format: &crate::pandoc::ExportFormat,
    ) -> PathBuf {
        let base = if dir.trim().is_empty() {
            PathBuf::from(".")
        } else {
            PathBuf::from(dir.trim())
        };
        let stem = name.trim();
        base.join(format!(
            "{}.{}",
            if stem.is_empty() { "untitled" } else { stem },
            format.ext
        ))
    }

    /// 用外部 pandoc 异步导出：源文、目标路径和参数都在进线程前克隆好，
    /// 界面不需要等 pandoc 退出。重复点击会让旧任务作废。
    /// 格式与目标路径来自弹窗，可执行路径、额外参数来自设置页。
    pub(super) fn export_with_pandoc(
        &mut self,
        ctx: &egui::Context,
        format: crate::pandoc::ExportFormat,
        target: PathBuf,
    ) {
        let request = crate::pandoc::PandocRequest {
            source: self.doc.source(),
            target: target.clone(),
            executable: crate::pandoc::resolve_executable(&self.config.pandoc_path),
            format,
            extra_args: self
                .config
                .pandoc_extra_args
                .split_whitespace()
                .map(str::to_string)
                .collect(),
        };
        self.pandoc.start(request, ctx);
        self.status = format!("正在用 Pandoc 导出 {}…", format.label);
    }

    /// 导出 PDF：复用项目自己的 HTML 渲染，再交给本机浏览器无头打印。
    /// 浏览器检测不到时直接给出可操作提示，不启动后台线程。
    pub(super) fn export_pdf(&mut self, ctx: &egui::Context) {
        let Some(engine) = crate::pdf::resolve_engine(&self.config.pdf_browser_path) else {
            self.status = "找不到 Chrome / Edge / Chromium：请安装其一，或在「偏好设置 → 导出」里指定浏览器路径。".to_string();
            return;
        };
        let target = match self.doc.path.as_deref() {
            Some(p) => p.with_extension("pdf"),
            None => match std::env::current_dir() {
                Ok(d) => d.join("untitled.pdf"),
                Err(e) => {
                    self.status = format!("确定 PDF 导出路径失败：{e}");
                    return;
                }
            },
        };
        let request = crate::pdf::PdfRequest {
            source: self.doc.source(),
            title: self.doc.title(),
            target: target.clone(),
            base_dir: self
                .doc
                .path
                .as_deref()
                .and_then(|p| p.parent())
                .map(|p| p.to_path_buf()),
            engine: engine.to_string_lossy().to_string(),
        };
        self.pdf.start(request, ctx);
        self.status = "正在生成 PDF…".to_string();
    }

    pub(super) fn next_theme(&mut self) {
        let all = ThemeKind::ALL;
        let i = all
            .iter()
            .position(|t| *t == self.config.theme)
            .unwrap_or(0);
        self.config.set_theme(all[(i + 1) % all.len()]);
        self.rebuild_theme();
        self.config.save();
        self.status = format!("主题: {}", self.theme.kind.name());
    }

    /// 打开「插入链接」弹窗：先把当前选区取出来存好，确认时再写回 Markdown。
    pub(super) fn open_link_dialog(&mut self) {
        let sel = editor::selection_text(&self.doc, &self.editor);
        let (text, target) = match sel {
            Some((idx, a, z, text)) => (text, Some((idx, a, z))),
            None => (String::new(), None),
        };
        self.link_dialog = LinkDialog {
            open: true,
            url: String::new(),
            text,
            target,
            focus_url: true,
        };
    }

    /// 链接弹窗点「插入」：按记住的选区把 [文字](URL) 写回文档。
    pub(super) fn confirm_link_dialog(&mut self) {
        let url = self.link_dialog.url.trim().to_string();
        if url.is_empty() {
            self.status = "请先粘贴或输入链接地址".to_string();
            self.link_dialog.focus_url = true;
            return;
        }
        let label = self.link_dialog.text.clone();
        let target = self.link_dialog.target;
        if editor::insert_link(&mut self.doc, &mut self.editor, target, &label, &url) {
            self.on_changed();
            self.status = format!("已插入链接 {}", url);
            self.link_dialog.open = false;
        }
    }

    /// 打开「插入锚点」弹窗：先记住选区，再算好本文的锚点列表。
    pub(super) fn open_anchor_dialog(&mut self) {
        let sel = editor::selection_text(&self.doc, &self.editor);
        let (text, target) = match sel {
            Some((idx, a, z, text)) => (text, Some((idx, a, z))),
            None => (String::new(), None),
        };
        self.anchor_dialog = AnchorDialog {
            open: true,
            text,
            target,
            file: None,
            anchors: Vec::new(),
            loaded_file: None,
            files: Vec::new(),
            loaded: false,
            picked: None,
            custom: String::new(),
            insert_node: false,
            focus_text: true,
        };
    }

    /// 锚点弹窗的目标列表：本文档直接算，其它文件读盘再解析。
    /// 文件读不出来时列表留空（只保留「自定义锚点」那条路），不打断用户。
    pub(super) fn load_anchor_targets(&mut self) {
        let file = self.anchor_dialog.file.clone();
        // 目标文件只在切换时扫一次：`collect_markdown` 是真实的目录遍历。
        let base = self
            .doc
            .path
            .as_deref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        self.anchor_dialog.files = self
            .anchor_files()
            .into_iter()
            .take(300)
            .map(|p| {
                let name = match &base {
                    Some(dir) => crate::image_insert::relative_to(dir, &p),
                    None => p.to_string_lossy().to_string(),
                };
                (p, name)
            })
            .collect();
        let blocks = match &file {
            None => Some(self.doc.blocks.clone()),
            Some(p) => workspace::read(p).ok().map(|text| crate::ast::parse(&text)),
        };
        // 目标文件自己列不出来的时候，别把「本文标题」混进去：用户会以为选的是那个文件。
        self.anchor_dialog.anchors = blocks
            .as_deref()
            .map(crate::anchor::collect)
            .unwrap_or_default();
        self.anchor_dialog.picked = None;
        self.anchor_dialog.loaded_file = file;
        self.anchor_dialog.loaded = true;
    }

    /// 锚点弹窗点「插入」：把选中的标题/自定义 id 写成链接。
    ///
    /// 本文件内跳转写 `#slug`，跨文件写相对路径 `笔记/某篇.md#slug`——都是
    /// GitHub / Typora / VS Code 认识的写法，粘到别处也能跳。
    pub(super) fn confirm_anchor_dialog(&mut self) {
        // 先把弹窗里要用的值取出来（后面要借 `self` 的其它字段）。
        let custom = crate::anchor::normalize_id(&self.anchor_dialog.custom);
        let picked = self
            .anchor_dialog
            .picked
            .and_then(|i| self.anchor_dialog.anchors.get(i))
            .cloned();
        let typed = self.anchor_dialog.text.trim().to_string();
        let file = self.anchor_dialog.file.clone();
        let insert_node = self.anchor_dialog.insert_node;
        let target = self.anchor_dialog.target;

        let (slug, title) = if !custom.is_empty() {
            (custom.clone(), picked.map(|a| a.title).unwrap_or_default())
        } else if let Some(a) = picked {
            (a.slug.clone(), a.title.clone())
        } else {
            self.status = "先选一个标题，或填一个自定义锚点名".to_string();
            return;
        };
        let href = match &file {
            None => format!("#{slug}"),
            Some(p) => format!("{}#{slug}", self.attachment_target(&p.to_string_lossy())),
        };
        // 显示文字：用户填了就用它；否则用标题原文，显式锚点（没有标题）退回用 id。
        let mut label = typed;
        if label.is_empty() {
            label = if title.trim().is_empty() {
                slug.clone()
            } else {
                title
            };
        }
        // 自定义锚点可以顺手把节点写进本文：`<a id="…"></a>`，别的编辑器也认。
        let mut target = target;
        if insert_node && file.is_none() && !custom.is_empty() {
            let tag = format!("<a id=\"{custom}\"></a>");
            if !editor::insert_inline_tag(&mut self.doc, &mut self.editor, &tag) {
                self.status = "锚点节点要插在有文字的地方：先点进段落、标题或列表".to_string();
                return;
            }
            // 节点已经插在光标处，链接顺势排在它后面。
            target = None;
        }
        if !editor::insert_link(&mut self.doc, &mut self.editor, target, &label, &href) {
            self.status = "这一块放不下链接：代码块 / 表格里请先点进正文".to_string();
            return;
        }
        self.on_changed();
        self.status = format!("已插入锚点链接 {href}");
        self.anchor_dialog.open = false;
    }

    /// 跳到某个块：滚到视野顶部并把光标放进去（与大纲 / 搜索结果同一口径）。
    pub(super) fn jump_to_block(&mut self, block: usize) {
        if self.doc.blocks.is_empty() {
            return;
        }
        let block = block.min(self.doc.blocks.len() - 1);
        self.home = false;
        self.editor.active = block;
        self.editor.scroll_req = Some(block);
        self.editor.scroll_top = true;
        self.editor.focus_req = Some(block);
        self.editor.last_cursor = 0;
        self.editor.caret_req = Some((block, 0));
        self.editor.cross_sel = None;
    }

    /// 跳到一个 fragment（`#锚点` 里 `#` 后面的部分）。
    /// 找不到时把候选写进状态栏，用户能看出是锚点对不上而不是点击没反应。
    pub(super) fn jump_to_anchor(&mut self, frag: &str) -> bool {
        match crate::anchor::resolve(&self.doc.blocks, frag) {
            Some(block) => {
                self.jump_to_block(block);
                self.status = format!("已跳到锚点 #{frag}");
                true
            }
            None => {
                self.status = format!("本文档里没有锚点 #{frag}（标题改名或文件不是同一份？）");
                false
            }
        }
    }

    /// 工作区里可选的 Markdown 文件（跨文件锚点的下拉），按相对路径排序。
    pub(super) fn anchor_files(&self) -> Vec<PathBuf> {
        let Some(root) = self.root.clone() else {
            return Vec::new();
        };
        let mut files = workspace::collect_markdown(&root);
        files.retain(|p| Some(p.as_path()) != self.doc.path.as_deref());
        files.sort();
        files
    }

    /// 打开「插入视频」弹窗：链接要能解析成 B 站视频才插，所以先让用户粘贴。
    pub(super) fn open_video_dialog(&mut self) {
        self.video_dialog = VideoDialog {
            open: true,
            url: String::new(),
            focus_url: true,
        };
    }

    /// 视频弹窗点「插入」：解析链接 → 插 ```video 围栏 → 卡片立刻以渲染态显示。
    pub(super) fn confirm_video_dialog(&mut self) {
        let raw = self.video_dialog.url.trim().to_string();
        if raw.is_empty() {
            self.status = "请先粘贴 B 站视频链接".to_string();
            self.video_dialog.focus_url = true;
            return;
        }
        let Some(src) = crate::video::parse_video(&raw) else {
            // 认不出就不动文档：插一个坏围栏只会得到一张永远取不到封面的卡片。
            self.status = "认不出 B 站视频链接（支持 BV/av/ep/ss 号或完整分享链接）".to_string();
            return;
        };
        editor::insert_rendered_block(
            &mut self.doc,
            &mut self.editor,
            &crate::video::video_block(&src),
        );
        self.on_changed();
        self.status = format!("已插入视频 {}（导出 HTML 后可在页面内播放）", src.id());
        self.video_dialog.open = false;
    }

    /// 打开「插入文件」弹窗：本地文件与远程链接共用一个地址框。
    pub(super) fn open_attachment_dialog(&mut self) {
        self.attachment_dialog = AttachmentDialog {
            open: true,
            url: String::new(),
            name: String::new(),
            focus_url: true,
        };
    }

    /// 弹窗点「插入」：写一条 `[文件名](地址)` 链接，卡片立刻以渲染态显示。
    ///
    /// 本地文件只写引用、不复制文件本身：附件动辄几十 MB，静默复制既占盘又会让
    /// UI 卡在拷贝上；要连文件一起带走，交给用户自己放进文档目录。
    pub(super) fn confirm_attachment_dialog(&mut self) {
        let raw = self.attachment_dialog.url.trim().to_string();
        if raw.is_empty() {
            self.status = "请先粘贴文件链接，或点「选择本地文件」".to_string();
            self.attachment_dialog.focus_url = true;
            return;
        }
        let url = self.attachment_target(&raw);
        let Some(kind) = crate::attachment::kind_of(&url) else {
            // 认不出类型就不动文档：插一条不是附件的链接只会得到一段普通文字。
            self.status =
                format!("认不出文件类型（需带扩展名，如 PDF/Word/Excel/PPT/压缩包）：{url}");
            return;
        };
        let inferred = crate::attachment::name_of(&url);
        let typed = self.attachment_dialog.name.trim().to_string();
        let name = if typed.is_empty() { inferred } else { typed };
        let md = crate::attachment::attachment_link(&name, &url);
        editor::insert_rendered_block(&mut self.doc, &mut self.editor, &md);
        self.on_changed();
        self.status = format!(
            "已插入{}附件 {name}（点卡片下载预览，或新标签页打开）",
            kind.describe()
        );
        self.attachment_dialog.open = false;
    }

    /// 打开「字体颜色」弹窗。刻意不重置 `rgb`：上次用过的颜色留作默认值，
    /// 于是「应用同色」这条开关路径很好用——再点一次就能把那段颜色去掉。
    pub(super) fn open_font_color_dialog(&mut self) {
        self.font_color_dialog.open = true;
    }

    /// 弹窗点「应用」：给选中文字（无选区则整行）包一层 `<span style="color:#RRGGBB">`。
    ///
    /// 走的是 `editor::wrap_color`（加粗/高亮那条 `editor::wrap` 的换色专用版）：
    /// 选区、跨块拖选、无选区整块、标题/列表的块级前缀还原，以及「同色再点一次
    /// 取消」都自动沿用。额外做了两项清理：换色剥掉旧 color span 不再层层嵌套，
    /// 同色取消一次剥净所有嵌套；写出的又是标准 HTML，渲染态和导出与手写的
    /// `<span>` 完全一致。
    pub(super) fn confirm_font_color_dialog(&mut self) {
        let [r, g, b] = self.font_color_dialog.rgb;
        let open = format!("<span style=\"color:#{r:02x}{g:02x}{b:02x}\">");
        let before = self.doc.source();
        editor::wrap_color(&mut self.doc, &mut self.editor, &open, "</span>", true);
        self.font_color_dialog.open = false;
        if self.doc.source() == before {
            self.status = "先选中文字，或把光标放进段落/标题/列表再设颜色".to_string();
        } else {
            self.on_changed();
            self.status = format!("已应用字体颜色 #{r:02X}{g:02X}{b:02X}");
        }
    }

    /// 打开「批注」弹窗：先把选中的文字和选区记下来，避免点工具条失焦后选区被清掉。
    /// 默认标签用「批注」，用户可改成「设计要点」这类短标签，气泡顶部会显示它。
    pub(super) fn open_comment_dialog(&mut self) {
        let sel = editor::selection_text(&self.doc, &self.editor);
        let target = sel.map(|(idx, a, z, _)| (idx, a, z));
        self.comment_dialog = CommentDialog {
            open: true,
            tag: "批注".to_string(),
            note: String::new(),
            target,
            focus_note: true,
        };
    }

    /// 批注弹窗点「插入」：写 `<span data-note="…" data-tag="…">文字</span>`。
    ///
    /// 走 `editor::wrap_annotation`（换色那条路的批注版）：只选了可见文字时
    /// 扩展到整段已有批注再替换，不会层层嵌套；同标签同内容再点一次即取消。
    /// 属性内容用 `html_style::escape_attr` 转义——`>` 会骗过 AST 的标签收尾，
    /// 引号会截断属性，换行会破坏单行标签。
    pub(super) fn confirm_comment_dialog(&mut self) {
        let note = self.comment_dialog.note.trim().to_string();
        if note.is_empty() {
            self.status = "请先写批注内容".to_string();
            self.comment_dialog.focus_note = true;
            return;
        }
        let tag = {
            let t = self.comment_dialog.tag.trim();
            if t.is_empty() {
                "批注".to_string()
            } else {
                t.to_string()
            }
        };
        let open = format!(
            "<span data-note=\"{}\" data-tag=\"{}\">",
            crate::html_style::escape_attr(&note),
            crate::html_style::escape_attr(&tag),
        );
        // 点工具条会让编辑框失焦、实时 sel 被清空；用打开时记住的选区恢复，
        // 这样即便 last_sel 被别的操作覆盖，批注也落在用户当初选的那段文字上。
        if let Some((idx, a, z)) = self.comment_dialog.target {
            if self.doc.blocks.get(idx).is_some() {
                self.editor.active = idx;
                self.editor.sel = Some((a, z));
                self.editor.last_sel = Some((idx, a, z));
            }
        }
        let before = self.doc.source();
        editor::wrap_annotation(&mut self.doc, &mut self.editor, &open, "</span>", true);
        self.comment_dialog.open = false;
        if self.doc.source() == before {
            self.status = "先选中文字，或把光标放进段落/标题/列表再插入批注".to_string();
        } else {
            self.on_changed();
            self.status = format!("已插入批注：{tag}");
        }
    }

    /// 打开「插入 HTML 内嵌」弹窗：预填最常用的文字样式模板，四个预设可随时替换。
    pub(super) fn open_html_dialog(&mut self) {
        self.html_dialog = HtmlDialog {
            open: true,
            text: HTML_PRESETS[0].1.to_string(),
            focus_text: true,
        };
    }

    /// 弹窗点「插入」：按 `html_drop` 的判定落文档——单行行内片段插到光标处，
    /// div / hr / 跨行片段整块插入。认不出标签就拒绝，绝不往正文里写字面尖括号。
    pub(super) fn confirm_html_dialog(&mut self) {
        let raw = self.html_dialog.text.trim().to_string();
        if raw.is_empty() {
            self.status = "请先写一段 HTML 片段，或点上方的预设".to_string();
            self.html_dialog.focus_text = true;
            return;
        }
        let Some(drop) = crate::html_style::html_drop(&raw) else {
            self.status = "只支持 <span> <div> <br> <hr> 四种标签，且要成对写完整".to_string();
            return;
        };
        // 行内片段走光标处，块级片段整块插入；状态栏说清落点，用户才知道为什么
        // 有时插在字中间、有时另起一块。
        let describe = match drop {
            crate::html_style::HtmlDrop::Inline => {
                if !editor::insert_inline_tag(&mut self.doc, &mut self.editor, &raw) {
                    self.status = "行内片段要插在有文字的地方：先点进段落、标题、列表或表格单元格"
                        .to_string();
                    return;
                }
                "插到光标处"
            }
            crate::html_style::HtmlDrop::Block => {
                editor::insert_rendered_block(&mut self.doc, &mut self.editor, &raw);
                "整块插入"
            }
        };
        self.on_changed();
        self.status =
            format!("已{describe} HTML 片段：点这一块进编辑态可直接改标签，导出 HTML 原样保留");
        self.html_dialog.open = false;
    }

    /// 附件地址落文档前的形状：远程链接原样；本地绝对路径尽量转成相对文档的
    /// 相对路径（文档整目录搬走也不会断）；用户手写的相对路径原样保留。
    pub(super) fn attachment_target(&self, raw: &str) -> String {
        if crate::image_host::is_remote(raw) || raw.contains("://") {
            return raw.to_string();
        }
        let p = std::path::PathBuf::from(raw);
        if !p.is_absolute() {
            return raw.to_string();
        }
        match self.doc.path.as_ref().and_then(|d| d.parent()) {
            Some(dir) if !dir.as_os_str().is_empty() => crate::image_insert::relative_to(dir, &p),
            // 未保存的文档没有「相对」可言，只能写绝对路径。
            _ => p.to_string_lossy().to_string(),
        }
    }

    /// 点链接：外链交给浏览器；`#锚点` 在本文内跳；`路径.md#锚点` 打开那个文件再跳。
    ///
    /// 锚点解析放宽到四种写法（slug / 标题原文 / 百分号编码 / 显式 `<a id>`），
    /// 所以 Typora、Obsidian、GitHub 导出的文档互相跳都能用。跳到别的文件时先
    /// `open_file`（可能只是切标签页），再在新文档上解析 fragment。
    pub(super) fn open_link(&mut self, url: &str) {
        let url = url.trim();
        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
            #[cfg(target_os = "macos")]
            let _ = std::process::Command::new("open").arg(url).spawn();
            #[cfg(target_os = "linux")]
            let _ = std::process::Command::new("xdg-open").arg(url).spawn();
            #[cfg(target_os = "windows")]
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", url])
                .spawn();
            self.status = format!("已打开链接 {url}");
            return;
        }
        // 拆 fragment：`#锚点` 是本文内跳转，`路径#锚点` 是跨文件跳转。
        let (path_part, frag) = match url.split_once('#') {
            Some((p, f)) => (p, Some(f)),
            None => (url, None),
        };
        if path_part.is_empty() {
            let Some(frag) = frag.filter(|f| !f.trim().is_empty()) else {
                self.status = "链接里没有锚点".to_string();
                return;
            };
            self.jump_to_anchor(frag);
            return;
        }
        let Some(p) = crate::attachment::local_path(
            self.doc.path.as_ref().and_then(|x| x.parent()),
            path_part,
        ) else {
            self.status = format!("认不出链接地址 {url}");
            return;
        };
        if !p.is_file() {
            self.status = format!("目标不存在: {}", p.display());
            return;
        }
        if p.extension()
            .map(|e| e.eq_ignore_ascii_case("md"))
            .unwrap_or(false)
        {
            self.open_file(p);
            // 文件可能只是切了标签页，也可能新开了一张——两种情况 self.doc 都已是目标文档。
            if let Some(frag) = frag.filter(|f| !f.trim().is_empty()) {
                self.jump_to_anchor(frag);
            }
        } else if let Err(e) = open_with_default_app(&p) {
            self.status = format!("打开附件失败: {e}");
        } else {
            self.status = format!("已用系统默认程序打开 {}", p.display());
        }
    }
}

/// 用系统默认程序打开一个本地文件（PDF 交给预览、Office 文档交给对应套件）。
///
/// 走 `spawn` 而不是 `status`：`xdg-open` 会一直挂着到目标程序退出，
/// 同步等待等于把界面冻住。
pub(crate) fn open_with_default_app(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "linux")]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        // 空标题参数不能省：`start` 会把第一个带引号的参数当窗口标题，
        // 缺了它，含空格的路径就被当成标题而不是要打开的文件。
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]).arg(path);
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    return Err(std::io::Error::other("当前平台不支持打开外部文件"));
    cmd.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 未命名标签的默认名序号用中文数字，覆盖常用范围。
    #[test]
    fn chinese_number_covers_common_counts() {
        assert_eq!(chinese_number(1), "一");
        assert_eq!(chinese_number(2), "二");
        assert_eq!(chinese_number(9), "九");
        assert_eq!(chinese_number(10), "十");
        assert_eq!(chinese_number(11), "十一");
        assert_eq!(chinese_number(20), "二十");
        assert_eq!(chinese_number(21), "二十一");
        assert_eq!(chinese_number(99), "九十九");
        assert_eq!(chinese_number(100), "一百");
        assert_eq!(chinese_number(101), "一百零一");
        assert_eq!(chinese_number(999), "九百九十九");
        // 超出常用范围退回阿拉伯数字，避免默认名长得离谱。
        assert_eq!(chinese_number(1000), "1000");
    }
}
