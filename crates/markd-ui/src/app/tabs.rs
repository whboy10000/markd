//! 标签页管理、打开/保存文档与链接跳转。

use super::*;

/// 从取色器截到的窗口画面里，按鼠标所在位置采样一个像素（换算成物理像素坐标）。
fn sample_eyedropper_color(
    image: &std::sync::Arc<std::sync::Mutex<Option<egui::ColorImage>>>,
    ctx: &egui::Context,
    pos: egui::Pos2,
    screen: egui::Rect,
) -> Option<[u8; 3]> {
    let guard = image.lock().ok()?;
    let img = guard.as_ref()?;
    let [w, h] = img.size;
    if w == 0 || h == 0 {
        return None;
    }
    let ppp = ctx.pixels_per_point().max(0.1);
    let x = (((pos.x - screen.min.x) * ppp).floor() as isize).clamp(0, w as isize - 1) as usize;
    let y = (((pos.y - screen.min.y) * ppp).floor() as isize).clamp(0, h as isize - 1) as usize;
    let c = *img.pixels.get(y * w + x)?;
    Some([c.r(), c.g(), c.b()])
}

/// 「插入思维导图」弹窗的默认大纲：不写围栏，和预览一一对应。
pub(super) const MINDMAP_OUTLINE: &str = "中心主题\n    分支主题1\n    分支主题2\n    分支主题3\n    分支主题4\n    分支主题5\n    分支主题6";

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

/// 把「节点序号 → 附加数据」按节点文字重新映射到新大纲。
/// 文字匹配优先；节点数量不变时按序号兜底，覆盖只改文字的重命名场景。
fn remap_node_items<T>(
    old_nodes: &[crate::render::MindNode],
    new_nodes: &[crate::render::MindNode],
    items: Vec<(usize, T)>,
) -> Vec<(usize, T)> {
    let same_count = old_nodes.len() == new_nodes.len();
    let mut used: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    for (idx, payload) in items {
        let Some(old) = old_nodes.get(idx) else {
            continue;
        };
        let mut found = new_nodes
            .iter()
            .position(|n| n.label == old.label && n.depth == old.depth && !used.contains(&n.line));
        if found.is_none() {
            found = new_nodes
                .iter()
                .position(|n| n.label == old.label && !used.contains(&n.line));
        }
        if found.is_none()
            && same_count
            && let Some(n) = new_nodes.get(idx)
            && n.depth == old.depth
            && !used.contains(&n.line)
        {
            found = Some(idx);
        }
        if let Some(i) = found {
            used.push(new_nodes[i].line);
            out.push((i, payload));
        }
    }
    out.sort_by_key(|(i, _)| *i);
    out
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
        self.persist_outline_mode_for_visibility(!showing);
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
        // 流式写入动画期间切换 / 关闭标签前先回滚当前文档，避免把文字写到另一篇文档。
        self.cancel_acp_stream_if_active();
        // 个人中心这类内置页面没有文档状态，占位 doc 不需要（也不能）暂存回标签。
        if self.tabs[self.active].kind != TabKind::Document {
            return;
        }
        let tab = &mut self.tabs[self.active];
        self.last_doc_tab_uid = Some(tab.uid);
        // 从文档标签切走（进入 MarkdAI / 个人中心或关闭文档）后，显式目标复位：
        // 下次从另一篇文档进入 MarkdAI 时自动跟随最近活动的文档。
        self.markd_ai_target_uid = None;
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
        if self
            .tabs
            .get(i)
            .is_some_and(|t| t.kind == TabKind::Document)
        {
            self.last_doc_tab_uid = Some(self.tabs[i].uid);
        }
        self.active = i;
        self.doc = st.doc;
        self.editor = st.editor;
        self.outline = st.outline;
        self.stats_cache = st.stats;
        self.stats_at = std::time::Instant::now();
        self.stats.tick(self.stats_cache.words);
        // 「我的书签」浮卡只在「打开一篇有内容的文档」时由 open_file 触发；
        // 新建空白标签、切换标签都不再弹出，避免空文档里冒出一张没用又干扰的书签卡。
        self.config.last_file = self
            .doc
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string());
        // 换了一篇文档：上一页的选区快捷栏与锚点都不能带过来。
        self.reset_selection_bar();
        // 块引用索引跟着当前文档惰性复位：没有 `![[...]]` 引用的大文档
        // 打开 / 切换时绝不扫描全文建索引，首帧才能保持毫秒级。
        self.reset_embed_index_for_active_doc();
    }

    /// 标签标题：已保存的用文件名，未保存的用「未命名-N」，个人中心固定「个人中心」。
    pub(super) fn tab_label(&self, i: usize) -> String {
        let Some(t) = self.tabs.get(i) else {
            return String::new();
        };
        match t.kind {
            TabKind::Profile => return "个人中心".to_string(),
            TabKind::MarkdAi => return "MarkdAI".to_string(),
            TabKind::Document => {}
        }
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
        match t.kind {
            TabKind::Profile => return "个人中心".to_string(),
            TabKind::MarkdAi => return "MarkdAI".to_string(),
            TabKind::Document => {}
        }
        let named = t.path.is_some() || t.state.as_ref().is_some_and(|s| s.doc.path.is_some());
        if named {
            self.tab_label(i)
        } else {
            format!("新建标签页{}", chinese_number(t.seq.max(1)))
        }
    }

    /// 标签页当前文档的内容修订号（活动标签的状态在 self.doc 里，其余在 TabState 里）。
    pub(super) fn tab_doc_rev(&self, i: usize) -> u64 {
        if i == self.active && i < self.tabs.len() {
            return self.doc.rev;
        }
        self.tabs
            .get(i)
            .and_then(|t| t.state.as_ref())
            .map(|s| s.doc.rev)
            .unwrap_or(0)
    }

    /// 标签页当前文档的 Markdown 源码（用于和刚上传的哈希比对是否对齐）。
    pub(super) fn tab_doc_source(&self, i: usize) -> String {
        if i == self.active && i < self.tabs.len() {
            return self.doc.source();
        }
        self.tabs
            .get(i)
            .and_then(|t| t.state.as_ref())
            .map(|s| s.doc.source())
            .unwrap_or_default()
    }

    /// 标签是否有未保存的修改（活动标签的状态在 self.doc 里）。
    pub(super) fn tab_dirty(&self, i: usize) -> bool {
        if self
            .tabs
            .get(i)
            .is_some_and(|t| t.kind != TabKind::Document)
        {
            return false;
        }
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
        // 从主界面点回当前标签、或切到别的标签：先收起快捷栏，
        // 载入的新页签若带有旧选区，也等用户重新选区后才再次出现。
        self.reset_selection_bar();
        if i == self.active {
            return;
        }
        self.toc_ctx_menu = None;
        self.stash_active();
        if self.tabs[i].kind != TabKind::Document {
            // 内置页面没有暂存的文档状态：先把上一个文档换出去，再挂上占位空文档。
            self.active = i;
            self.doc = Document::new("", None);
            self.editor = EditorState::default();
            self.outline.clear();
            self.stats_cache = Default::default();
            self.stats = WritingStats::new(0);
            self.reset_embed_index_for_active_doc();
            if self.tabs[i].kind == TabKind::Profile {
                self.profile.on_enter();
            }
            return;
        }
        self.load_tab(i);
    }

    /// 第 i 个标签是不是「个人中心」页。
    pub(super) fn is_profile_tab(&self, i: usize) -> bool {
        self.tabs.get(i).is_some_and(|t| t.kind == TabKind::Profile)
    }

    /// 当前前台是不是「个人中心」页（个人中心标签处于活动状态且不在主界面）。
    pub(super) fn profile_page_active(&self) -> bool {
        !self.home && self.is_profile_tab(self.active)
    }

    /// 第 i 个标签是不是「MarkdAI」页。
    pub(super) fn is_markd_ai_tab(&self, i: usize) -> bool {
        self.tabs.get(i).is_some_and(|t| t.kind == TabKind::MarkdAi)
    }

    /// 当前前台是不是「MarkdAI」页（MarkdAI 标签处于活动状态且不在主界面）。
    pub(super) fn markd_ai_page_active(&self) -> bool {
        !self.home && self.is_markd_ai_tab(self.active)
    }

    /// 打开（或切到）「MarkdAI」标签页：已存在就切过去，不存在就新建一个。
    pub(super) fn open_markd_ai_tab(&mut self) {
        if let Some(i) = self.tabs.iter().position(|t| t.kind == TabKind::MarkdAi) {
            self.switch_tab(i);
            self.home = false;
            return;
        }
        // 离开主界面 / 把当前文档的状态存回它的标签。
        self.home = false;
        if self.active < self.tabs.len() {
            self.stash_active();
        }
        let uid = self.next_tab_uid();
        self.tabs.push(Tab {
            uid,
            kind: TabKind::MarkdAi,
            path: None,
            seq: 0,
            state: None,
        });
        self.active = self.tabs.len() - 1;
        self.doc = Document::new("", None);
        self.editor = EditorState::default();
        self.outline.clear();
        self.stats_cache = Default::default();
        self.stats = WritingStats::new(0);
        self.toc_ctx_menu = None;
        self.close_tab_confirm = None;
        self.reset_selection_bar();
        self.reset_embed_index_for_active_doc();
        self.status = "已打开 MarkdAI".to_string();
    }

    /// 打开（或切到）「个人中心」标签页：已存在就切过去，不存在就新建一个；
    /// 类似 WPS，点已登录的账号入口会在这里新开一个内置页面标签。
    pub(super) fn open_profile_tab(&mut self) {
        if let Some(i) = self.tabs.iter().position(|t| t.kind == TabKind::Profile) {
            self.switch_tab(i);
            self.home = false;
            return;
        }
        // 离开主界面 / 把当前文档的状态存回它的标签（个人中心活动时 stash 是空操作）。
        self.home = false;
        if self.active < self.tabs.len() {
            self.stash_active();
        }
        let uid = self.next_tab_uid();
        self.tabs.push(Tab {
            uid,
            kind: TabKind::Profile,
            path: None,
            seq: 0,
            state: None,
        });
        self.active = self.tabs.len() - 1;
        self.doc = Document::new("", None);
        self.editor = EditorState::default();
        self.outline.clear();
        self.stats_cache = Default::default();
        self.stats = WritingStats::new(0);
        self.toc_ctx_menu = None;
        self.close_tab_confirm = None;
        self.reset_selection_bar();
        self.reset_embed_index_for_active_doc();
        self.profile.on_enter();
        self.status = "已打开个人中心".to_string();
    }

    /// 关闭「个人中心」标签（退出账号后调用）；没有打开时是空操作。
    pub(super) fn close_profile_tab_if_open(&mut self) {
        if let Some(i) = self.tabs.iter().position(|t| t.kind == TabKind::Profile) {
            self.close_tab_now(i);
            self.home = i == 0 && self.tabs.is_empty();
        }
    }

    /// 关闭第 i 个标签：有未保存修改时先弹「是否保存」确认窗，不直接丢弃。
    pub(super) fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if self.tab_dirty(i) {
            self.close_tab_confirm = Some(i);
            return;
        }
        self.close_tab_now(i);
    }

    /// 真正关闭第 i 个标签（用户已确认保存或放弃）；关掉活动标签后由右侧
    /// （没有则左侧）接手，全关则回首页。
    pub(super) fn close_tab_now(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        let was_active = i == self.active;
        let label = self.tab_label(i);
        let dirty = self.tab_dirty(i);
        let closing_uid = self.tabs[i].uid;
        let closing_doc = self.tabs[i].kind == TabKind::Document;
        // 关闭的正好是 MarkdAI 正在绑定的文档标签：先把进行中的写入回滚，避免流式任务
        // 之后落到别的文档或空占位上。
        if closing_doc
            && self.markd_ai_target_tab_uid() == Some(closing_uid)
            && self.markd_ai_acp.has_streaming_work()
        {
            self.cancel_markd_ai_stream_if_active();
        }
        // 关闭标签即丢弃其恢复点（无论保存或放弃），避免下次启动弹出幽灵草稿。
        // 个人中心不是文档，没有恢复点。
        if self.tabs[i].kind == TabKind::Document {
            let tab_key = super::lifecycle::doc_recovery_key(
                self.doc.path.as_deref().filter(|_| was_active).or_else(|| {
                    self.tabs[i].path.as_deref().or_else(|| {
                        self.tabs[i]
                            .state
                            .as_ref()
                            .and_then(|s| s.doc.path.as_deref())
                    })
                }),
                Some(self.tabs[i].uid),
            );
            let _ = self.recovery.remove(&tab_key);
            self.recovery_at.remove(&tab_key);
        }
        if was_active && self.tabs.len() == 1 {
            self.cancel_acp_stream_if_active();
            self.tabs.clear();
            self.last_doc_tab_uid = None;
            self.markd_ai_target_uid = None;
            self.doc = Document::new("", None);
            self.editor = EditorState::default();
            self.outline.clear();
            self.stats_cache = Default::default();
            self.active = 0;
            self.home = true;
            self.reset_selection_bar();
            self.reset_embed_index_for_active_doc();
            self.status = "已关闭全部标签".to_string();
            return;
        }
        if was_active {
            self.stash_active();
        }
        self.tabs.remove(i);
        if closing_doc && self.last_doc_tab_uid == Some(closing_uid) {
            self.last_doc_tab_uid = None;
        }
        if closing_doc && self.markd_ai_target_uid == Some(closing_uid) {
            self.markd_ai_target_uid = None;
        }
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

    /// 打开文件：已经开着的标签直接切过去；超大文档先走后台加载 + 进度条，
    /// 其余文件保持原来的同步打开。
    pub(super) fn open_file(&mut self, path: PathBuf) {
        // Markd 只接受 .md / .markdown：其他格式（包括通过打开对话框、
        // 系统「打开方式」或最近列表传入的文件）一律不打开，并弹出提示。
        if !super::util::is_markdown_path(&path) {
            let msg = super::util::UNSUPPORTED_FILE_TIP.to_string();
            self.status = msg.clone();
            self.pending_notice = Some(msg);
            return;
        }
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
            if self.apply_outline_mode(super::lifecycle::OutlineScene::OpenDocument) {
                self.config.save();
            }
            return;
        }
        // 1000 万字级文档：交给后台线程解析，主线程只画进度条。
        if super::document_loading::should_show_load_progress(&path) {
            self.start_document_load(path);
            return;
        }
        match workspace::read(&path) {
            Ok(text) => {
                let doc = Document::open(text, Some(path.clone()));
                let outline = doc.outline();
                let folded = editor::load_folds(&path, &doc);
                self.install_loaded_document(
                    path,
                    super::document_loading::LoadedDocument {
                        doc,
                        outline,
                        folded,
                    },
                );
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
            kind: TabKind::Document,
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
        // 新建文档按导航窗格三态落位：默认「关闭」不会带出文件树/大纲，
        // 只有设置为「打开」（或用户手动切换后）才展开大纲。
        if self.apply_outline_mode(super::lifecycle::OutlineScene::NewDocument) {
            self.config.save();
        }
        self.status = "已新建 Markdown 文档，Ctrl/Cmd+S 选择保存路径".to_string();
    }

    /// 保存：已有路径的文档直接原地写回（像 VS Code 一样，不再弹框）；
    /// 新建的未命名文档才需要先选保存路径。
    pub(super) fn save(&mut self) {
        if self.tabs.is_empty() || self.profile_page_active() || self.markd_ai_page_active() {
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
        if self.tabs.is_empty() || self.profile_page_active() || self.markd_ai_page_active() {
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
        let uid = self.tabs.get(self.active).map(|t| t.uid);
        // 另存为时 key 会从 untitled-<uid> 变成路径哈希，两个都要清掉。
        let old_key = super::lifecycle::doc_recovery_key(self.doc.path.as_deref(), uid);
        let new_key = super::lifecycle::doc_recovery_key(Some(&path), uid);
        self.doc.path = Some(path.clone());
        match self.doc.save() {
            Ok(()) => {
                if let Some(t) = self.tabs.get_mut(self.active) {
                    t.path = Some(path.clone());
                }
                let _ = self.recovery.remove(&old_key);
                let _ = self.recovery.remove(&new_key);
                self.recovery_at.remove(&old_key);
                self.recovery_at.remove(&new_key);
                let backup_err =
                    if self.config.backup_mode == markd_core::workspace::BackupMode::Off {
                        None
                    } else {
                        self.backup.record_saved(&path, &self.doc.source()).err()
                    };
                self.last_backup = now_secs();
                self.config.last_file = Some(path.to_string_lossy().to_string());
                self.push_recent(&path);
                self.refresh_tree();
                self.update_workspace_index_after_save(&path);
                // 折叠状态随文档路径一起落盘（覆盖「首次另存为」后才确定路径的情况）。
                editor::save_folds(&path, &self.doc, &self.editor.folded);
                // 云盘工作副本：保存后通知同步引擎（开启自动同步时立即上传）。
                self.cloud.notify_saved_path(&path, &self.config);
                // 本地文档：纳入周期自动云同步（新另存为的本地文件下一帧会立即上传一次）。
                self.cloud.observe_local_doc(&path);
                self.status = match backup_err {
                    Some(e) => format!("已保存，但{e}"),
                    None => "已保存".to_string(),
                };
            }
            Err(e) => self.status = format!("保存失败: {}", e),
        }
    }

    pub(super) fn set_workspace(&mut self, path: PathBuf) {
        if path.as_os_str().is_empty() {
            self.status = "工作空间路径不能为空".to_string();
            return;
        }
        // 用户填了一个还没建好的目录时按需创建，不再只允许选已有目录。
        if !path.is_dir() {
            if let Err(e) = std::fs::create_dir_all(&path) {
                self.status = format!("无法创建工作空间 {}：{e}", path.display());
                return;
            }
        }
        self.root = Some(path.clone());
        self.home_tree_root = Some(path.clone());
        self.expanded.insert(path.clone());
        self.config.workspace = Some(path.to_string_lossy().to_string());
        self.config.save();
        self.workspace_input = path.to_string_lossy().to_string();
        self.terminal.set_cwd(path.clone());
        self.refresh_tree();
        self.status = format!("工作空间: {}", path.display());
    }

    /// 主界面点击「工作空间」：使用用户配置的工作空间（默认 `$HOME/Markd`），
    /// 目录不存在时自动创建，然后刷新目录树供右侧显示。
    pub(super) fn activate_home_workspace(&mut self) {
        let path = workspace::resolve_workspace(self.config.workspace.as_deref());
        if !path.is_dir() {
            if let Err(e) = std::fs::create_dir_all(&path) {
                self.status = format!("无法创建工作空间 {}：{e}", path.display());
                return;
            }
        }
        self.root = Some(path.clone());
        self.home_tree_root = Some(path.clone());
        self.expanded.insert(path.clone());
        self.workspace_input = path.to_string_lossy().to_string();
        self.terminal.set_cwd(path.clone());
        self.refresh_tree();
        self.status = format!("工作空间: {}", path.display());
    }

    /// 主界面点击「桌面」或「文稿」：扫描对应的系统标准目录并显示内容。
    /// 不改动已配置的工作空间，只切换首页目录浏览的根。
    pub(super) fn activate_home_local_folder(&mut self, nav: usize) {
        let (label, path) = match nav {
            super::home::HOME_NAV_DESKTOP => ("桌面", workspace::desktop_dir()),
            super::home::HOME_NAV_DOCUMENTS => ("文稿", workspace::documents_dir()),
            _ => return,
        };
        self.home_tree_root = Some(path.clone());
        if path.is_dir() {
            self.expanded.insert(path.clone());
            self.home_tree = workspace::scan_explorer_tree(&path, &self.expanded);
            self.status = format!("{label}: {}", path.display());
        } else {
            self.home_tree.clear();
            self.status = format!("未找到{label}文件夹: {}", path.display());
        }
    }

    /// 打开工作空间设置对话框：输入框预填当前生效的工作空间路径。
    pub(super) fn open_workspace_settings(&mut self) {
        self.workspace_input = workspace::resolve_workspace(self.config.workspace.as_deref())
            .to_string_lossy()
            .to_string();
        self.workspace_dialog = true;
    }

    pub(super) fn export_html(&mut self) {
        match crate::export::export_html(
            self.doc.path.as_deref(),
            &self.doc.source(),
            &self.doc.title(),
            self.theme.kind.is_dark(),
        ) {
            Ok(_) => {
                self.status = "已导出 HTML".to_string();
                self.markd_ai_acp.record_audit(
                    &markd_acp::audit::event("export", "ok")
                        .action("html")
                        .target(
                            self.doc
                                .path
                                .as_ref()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default(),
                        ),
                );
            }
            Err(e) => {
                self.status = format!("导出失败: {}", e);
                self.markd_ai_acp.record_audit(
                    &markd_acp::audit::event("export", "error")
                        .action("html")
                        .error(e.to_string()),
                );
            }
        }
        self.maybe_run_pre_export_workflow();
    }

    /// P1/P2-C：设置里开启「导出前运行文档检查工作流」时，复用发布前检查执行器
    /// （本地离线检查 + 结果面板），不再跳转 MarkdAI 手动输入提示词。
    pub(super) fn maybe_run_pre_export_workflow(&mut self) {
        if cfg!(test) {
            return;
        }
        let settings = markd_acp::markd_ai::MarkdAiSettings::load();
        if !settings.workflows.run_before_export {
            return;
        }
        self.open_export_precheck_for(crate::app::export_ai::ExportPrecheckKind::None);
    }

    /// 打开 Pandoc 导出弹窗。格式默认值来自设置页，目录与文件名来自当前文档；
    /// 用户在弹窗里改的东西只作用于这一次导出。
    pub(super) fn open_pandoc_export_dialog(&mut self) {
        let format = crate::pandoc::format_by_id(&self.config.pandoc_format)
            .copied()
            .unwrap_or_else(|| *crate::pandoc::format_by_id("pdf").unwrap());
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
        self.pandoc_dialog.open_with_document(format.id, dir, name);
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
    ///
    /// 导出 PDF 时先做运行时引擎检测：缺失则弹出安装引导，绝不把 pandoc 的
    /// 原始报错（如 `pdflatex not found`）直接甩给用户。
    #[cfg(test)]
    pub(super) fn export_with_pandoc(
        &mut self,
        ctx: &egui::Context,
        format: crate::pandoc::ExportFormat,
        target: PathBuf,
    ) {
        self.export_with_pandoc_options(
            ctx,
            format,
            target,
            crate::pandoc::PandocExportOptions::default(),
            None,
        );
    }

    /// 带本次导出属性的 Pandoc 导出；PDF 格式按弹窗的首选引擎检测，缺失时弹安装引导。
    pub(super) fn export_with_pandoc_options(
        &mut self,
        ctx: &egui::Context,
        format: crate::pandoc::ExportFormat,
        target: PathBuf,
        options: crate::pandoc::PandocExportOptions,
        engine_override: Option<String>,
    ) {
        let pdf_engine = if format.id == "pdf" {
            if let Some(path) = engine_override {
                Some(path)
            } else {
                let detected = match engine_kind_from_choice(&self.pandoc_dialog.engine_choice) {
                    Some(kind) => {
                        crate::engine::detect_engine_kind(&self.config.pdf_engine_path, kind)
                    }
                    None => crate::engine::detect_engine(&self.config.pdf_engine_path),
                };
                match detected {
                    Some(engine) => {
                        if engine.source != crate::engine::EngineSource::Configured {
                            // 记住绝对路径，避开「装好了但 PATH 没刷新」的坑。
                            self.config.pdf_engine_path = engine.path.clone();
                            self.config.save();
                        }
                        Some(engine.path)
                    }
                    None => {
                        self.pdf_engine_dialog = PdfEngineInstallDialog {
                            open: true,
                            pending_target: Some(target),
                            pending_options: Some(options),
                            ..Default::default()
                        };
                        self.status = "导出 PDF 需要排版引擎，请选择安装方式".to_string();
                        return;
                    }
                }
            }
        } else {
            None
        };
        self.start_pandoc_request_with_options(ctx, format, target, pdf_engine, options);
    }

    /// 真正把转换投入后台线程；`pdf_engine` 为绝对路径时通过
    /// `--pdf-engine=<绝对路径>` 显式传给 pandoc，并携带本次导出属性。
    pub(super) fn start_pandoc_request_with_options(
        &mut self,
        ctx: &egui::Context,
        format: crate::pandoc::ExportFormat,
        target: PathBuf,
        pdf_engine: Option<String>,
        options: crate::pandoc::PandocExportOptions,
    ) {
        let extra_args = self
            .pandoc_dialog
            .merged_extra_args(&self.config.pandoc_extra_args);
        let request = crate::pandoc::PandocRequest {
            source: self.doc.source(),
            target: target.clone(),
            executable: crate::pandoc::resolve_executable(&self.config.pandoc_path),
            format,
            extra_args,
            pdf_engine,
            options,
        };
        self.pandoc.start(request, ctx);
        let mut export_event = markd_acp::audit::event("export", "ok")
            .action(format.id)
            .target(target.display().to_string());
        export_event.source = Some("pandoc".to_string());
        self.markd_ai_acp.record_audit(&export_event);
        self.status = format!("正在用 Pandoc 导出 {}…", format.label);
    }

    /// 每帧回收 Typst 一键安装进度；安装成功 → 记住绝对路径 → 复验 → 自动重试导出。
    pub(super) fn poll_pdf_engine_install(&mut self, ctx: &egui::Context) {
        use crate::app::pdf_engine_install::InstallEvent;
        while let Some(event) = self.pdf_engine_install.poll(ctx) {
            match event {
                InstallEvent::Progress { text, ratio } => {
                    self.pdf_engine_dialog.progress_text = text.clone();
                    self.pdf_engine_dialog.progress_ratio = ratio;
                    self.status = text;
                }
                InstallEvent::Done(path) => {
                    let path_str = path.to_string_lossy().to_string();
                    self.config.pdf_engine_path = path_str.clone();
                    self.config.save();
                    self.pdf_engine_dialog.progress_text.clear();
                    self.pdf_engine_dialog.error.clear();
                    crate::engine::invalidate_engine_cache();
                    match crate::engine::detect_engine_uncached(&path_str) {
                        Some(engine) => {
                            let target = self.pdf_engine_dialog.pending_target.take();
                            self.pdf_engine_dialog.open = false;
                            self.status =
                                format!("已安装 {}，正在继续导出 PDF…", engine.kind.label());
                            if let Some(target) = target {
                                let options = self
                                    .pdf_engine_dialog
                                    .pending_options
                                    .take()
                                    .unwrap_or_default();
                                self.start_pandoc_request_with_options(
                                    ctx,
                                    *crate::pandoc::format_by_id("pdf").unwrap(),
                                    target,
                                    Some(engine.path),
                                    options,
                                );
                            }
                        }
                        None => {
                            self.pdf_engine_dialog.error =
                                "安装后未能验证 Typst 可用，请重试或选择手动安装。".to_string();
                        }
                    }
                }
                InstallEvent::Failed(e) => {
                    self.pdf_engine_dialog.error = e.clone();
                    self.status = format!("Typst 安装失败：{e}");
                }
            }
        }
    }

    /// 手动安装或选择本地引擎后：写入绝对路径、复验并继续之前挂起的 PDF 导出。
    pub(super) fn confirm_manual_pdf_engine(&mut self, ctx: &egui::Context, path: String) {
        let path = path.trim().to_string();
        if path.is_empty() {
            return;
        }
        self.config.pdf_engine_path = path.clone();
        self.config.save();
        crate::engine::invalidate_engine_cache();
        match crate::engine::detect_engine_uncached(&path) {
            Some(engine) => {
                let target = self.pdf_engine_dialog.pending_target.take();
                self.pdf_engine_dialog.open = false;
                self.pdf_engine_dialog.error.clear();
                if let Some(target) = target {
                    let options = self
                        .pdf_engine_dialog
                        .pending_options
                        .take()
                        .unwrap_or_default();
                    self.start_pandoc_request_with_options(
                        ctx,
                        *crate::pandoc::format_by_id("pdf").unwrap(),
                        target,
                        Some(engine.path),
                        options,
                    );
                } else {
                    self.status = format!("已设置 PDF 排版引擎：{}", engine.kind.label());
                }
            }
            None => {
                self.pdf_engine_dialog.error =
                    "所选文件无法作为排版引擎运行（--version 检测失败），请重新选择。".to_string();
            }
        }
    }

    /// 工具页「PDF 导出」：先打开配置弹窗，让用户设置页面与排版并填写导出路径。
    pub(super) fn export_pdf(&mut self, ctx: &egui::Context) {
        if self.pdf.is_busy() {
            return;
        }
        let target = PdfExportDialog::default_target(&self.doc);
        self.pdf_export_dialog.open_with_target(target);
        ctx.request_repaint();
    }

    /// 保存对话框里的默认文件名（不含扩展名）。
    pub(super) fn pdf_default_file_stem(doc: &crate::document::Document) -> String {
        doc.path
            .as_deref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| doc.title())
    }

    /// 配置弹窗确认后发起导出：先探测本机浏览器，再构造打印请求。
    pub(super) fn export_pdf_to(
        &mut self,
        ctx: &egui::Context,
        target: PathBuf,
        options: crate::pdf::PdfOptions,
    ) {
        let engine = crate::pdf::resolve_engine(&self.config.pdf_browser_path);
        self.export_pdf_resolved(ctx, engine, target, options);
    }

    /// 按已探测到的浏览器继续发起导出；`None` 表示本机没有可用浏览器。
    pub(super) fn export_pdf_resolved(
        &mut self,
        ctx: &egui::Context,
        engine: Option<PathBuf>,
        target: PathBuf,
        options: crate::pdf::PdfOptions,
    ) {
        let Some(engine) = engine else {
            self.pdf_browser_prompt = true;
            self.status = crate::pdf::MISSING_BROWSER_MESSAGE.to_string();
            self.markd_ai_acp.record_audit(
                &markd_acp::audit::event("export", "error")
                    .action("pdf")
                    .target(target.display().to_string())
                    .error(crate::pdf::MISSING_BROWSER_MESSAGE),
            );
            ctx.request_repaint();
            return;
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
            options,
        };
        self.pdf_browser_prompt = false;
        self.pdf.start(request, ctx);
        let mut export_event = markd_acp::audit::event("export", "ok")
            .action("pdf")
            .target(target.display().to_string());
        export_event.source = Some("browser_print".to_string());
        self.markd_ai_acp.record_audit(&export_event);
        self.status = "正在生成 PDF…".to_string();
        self.maybe_run_pre_export_workflow();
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
        // 轻弹窗贴在光标右侧：优先取最近一帧的光标矩形，没有时再退回选区锚点。
        let anchor = self.editor.caret_anchor.or(self.editor.selbar_anchor);
        // 活动表格里的单元格选区优先：链接写到单元格草稿，不碰正文活动块。
        if matches!(
            self.doc.blocks.get(self.editor.active),
            Some(crate::ast::Block::Table { .. })
        ) && let Some((target, text)) = editor::table_cell_link_context(&self.editor)
        {
            self.link_dialog = LinkDialog {
                open: true,
                url: String::new(),
                text,
                target: None,
                table_target: Some(target),
                focus_text: true,
                focus_url: false,
                anchor,
                popup_rect: None,
                just_opened: true,
            };
            return;
        }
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
            table_target: None,
            focus_text: true,
            focus_url: false,
            anchor,
            popup_rect: None,
            just_opened: true,
        };
    }

    /// 链接弹窗点「插入」：按记住的选区把 [文字](URL) 写回文档。
    pub(super) fn confirm_link_dialog(&mut self) {
        if self.readonly_blocks_edit() {
            return;
        }
        let url = self.link_dialog.url.trim().to_string();
        if url.is_empty() {
            self.status = "请输入链接地址".to_string();
            self.link_dialog.focus_url = true;
            return;
        }
        let label = self.link_dialog.text.clone();
        if let Some(target) = self.link_dialog.table_target {
            if editor::table_cell_insert_link(&mut self.editor, target, &label, &url) {
                self.on_changed();
                self.status = format!("已插入链接 {}", url);
                self.link_dialog.open = false;
            }
            return;
        }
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
            search: String::new(),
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
        // 对齐参考页 anchorDlg：默认选中第一个标题（只有显式 <a id> 时选第一个锚点）。
        self.anchor_dialog.picked = self
            .anchor_dialog
            .anchors
            .iter()
            .position(|a| !a.explicit)
            .or(if self.anchor_dialog.anchors.is_empty() {
                None
            } else {
                Some(0)
            });
        self.anchor_dialog.loaded_file = file;
        self.anchor_dialog.loaded = true;
    }

    /// 锚点弹窗点「插入」：把选中的标题/自定义 id 写成链接。
    ///
    /// 本文件内跳转写 `#slug`，跨文件写相对路径 `笔记/某篇.md#slug`——都是
    /// GitHub / Typora / VS Code 认识的写法，粘到别处也能跳。
    pub(super) fn confirm_anchor_dialog(&mut self) {
        if self.readonly_blocks_edit() {
            return;
        }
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
        let node_exists = !custom.is_empty()
            && (self.doc.source().contains(&format!("id=\"{custom}\""))
                || self.doc.source().contains(&format!("id='{custom}'")));
        if insert_node && file.is_none() && !custom.is_empty() && !node_exists {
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
            error: None,
        };
    }

    /// 视频弹窗点「插入」：解析链接 → 插 ```video 围栏 → 卡片立刻以渲染态显示。
    pub(super) fn confirm_video_dialog(&mut self) {
        if self.readonly_blocks_edit() {
            return;
        }
        let raw = self.video_dialog.url.trim().to_string();
        if raw.is_empty() {
            self.status = "请先粘贴 B 站视频链接".to_string();
            self.video_dialog.error = Some("请先粘贴 B 站视频链接".to_string());
            self.video_dialog.focus_url = true;
            return;
        }
        let Some(src) = crate::video::parse_video(&raw) else {
            // 认不出就不动文档：插一个坏围栏只会得到一张永远取不到封面的卡片。
            self.status = "认不出 B 站视频链接（支持 BV/av/ep/ss 号或完整分享链接）".to_string();
            self.video_dialog.error =
                Some("暂未识别到 B 站视频，请检查链接或粘贴视频号".to_string());
            self.video_dialog.focus_url = true;
            return;
        };
        self.video_dialog.error = None;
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
            error: None,
        };
    }

    /// 弹窗点「插入」：写一条 `[文件名](地址)` 链接，卡片立刻以渲染态显示。
    ///
    /// 本地文件只写引用、不复制文件本身：附件动辄几十 MB，静默复制既占盘又会让
    /// UI 卡在拷贝上；要连文件一起带走，交给用户自己放进文档目录。
    pub(super) fn confirm_attachment_dialog(&mut self) {
        if self.readonly_blocks_edit() {
            return;
        }
        let raw = self.attachment_dialog.url.trim().to_string();
        if raw.is_empty() {
            self.status = "请先粘贴文件链接，或点「选择本地文件」".to_string();
            self.attachment_dialog.error = Some("请先粘贴文件链接，或选择一个本地文件".to_string());
            self.attachment_dialog.focus_url = true;
            return;
        }
        let url = self.attachment_target(&raw);
        let Some(kind) = crate::attachment::kind_of(&url) else {
            // 认不出类型就不动文档：插一条不是附件的链接只会得到一段普通文字。
            self.status =
                format!("认不出文件类型（需带扩展名，如 PDF/Word/Excel/PPT/压缩包）：{url}");
            self.attachment_dialog.error =
                Some("认不出文件类型，请确认地址带 .pdf / .docx 等扩展名".to_string());
            return;
        };
        self.attachment_dialog.error = None;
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

    /// 打开「字体颜色」调色板。刻意不重置 `rgb`：上次用过的颜色留作默认值，
    /// 于是「应用同色」这条开关路径很好用——再点一次就能把那段颜色去掉。
    pub(super) fn open_font_color_dialog(&mut self) {
        if self.readonly_blocks_edit() {
            return;
        }
        self.highlight_dialog.open = false;
        self.font_color_dialog.open = true;
        self.font_color_dialog.custom_open = false;
        self.font_color_dialog.eyedropper.active = false;
        self.font_color_dialog.eyedropper.capture_pending = false;
        self.font_color_dialog.eyedropper.skip_overlay_frame = false;
    }

    /// 工具条按钮再点一次收起调色板；收起时把焦点还给编辑区。
    pub(super) fn toggle_font_color_dialog(&mut self) {
        if self.font_color_dialog.open {
            self.font_color_dialog.open = false;
            self.font_color_dialog.custom_open = false;
            if self.editor.focus_req.is_none() {
                self.editor.focus_req = Some(self.editor.active);
            }
        } else {
            self.open_font_color_dialog();
        }
    }

    /// 打开工具条「高亮」颜色选择弹窗；与字体颜色弹窗互斥，避免两个浮层叠在一起。
    pub(super) fn open_highlight_dialog(&mut self) {
        if self.readonly_blocks_edit() {
            return;
        }
        self.font_color_dialog.open = false;
        self.font_color_dialog.custom_open = false;
        self.highlight_dialog.open = true;
    }

    /// 工具条「高亮」按钮再点一次收起弹窗；收起时把焦点还给编辑区。
    pub(super) fn toggle_highlight_dialog(&mut self) {
        if self.highlight_dialog.open {
            self.highlight_dialog.open = false;
            if self.editor.focus_req.is_none() {
                self.editor.focus_req = Some(self.editor.active);
            }
        } else {
            self.open_highlight_dialog();
        }
    }

    /// 默认高亮：沿用 `==…==` 标记（颜色跟随主题，支持再次触发取消）。
    pub(super) fn apply_default_highlight(&mut self) {
        if self.readonly_blocks_edit() {
            return;
        }
        self.highlight_dialog.open = false;
        let before = self.doc.source();
        editor::wrap(&mut self.doc, &mut self.editor, "==", "==", true);
        if self.doc.source() != before {
            self.on_changed();
            self.status = "已更新默认高亮".to_string();
            if self.editor.focus_req.is_none() {
                self.editor.focus_req = Some(self.editor.active);
            }
        } else {
            self.status = "先选中文字，或把光标放进段落/标题/列表再设高亮".to_string();
        }
    }

    /// 处理高亮弹窗返回的动作。
    pub(super) fn handle_highlight_action(&mut self, action: highlight_picker::HighlightAction) {
        match action {
            highlight_picker::HighlightAction::Default => self.apply_default_highlight(),
            highlight_picker::HighlightAction::Apply(rgb) => self.apply_highlight_rgb(rgb),
            highlight_picker::HighlightAction::Clear => self.clear_highlight(),
        }
    }

    /// 兼容旧入口与测试：用当前 `rgb` 应用颜色。
    #[allow(dead_code)]
    pub(super) fn confirm_font_color_dialog(&mut self) {
        if self.readonly_blocks_edit() {
            return;
        }
        let rgb = self.font_color_dialog.rgb;
        self.apply_font_color_rgb(rgb);
    }

    /// 调色板点色块 / 自定义页点「应用」：给选中文字（无选区则整行）包一层
    /// `<span style="color:#RRGGBB">`。
    ///
    /// 走的是 `editor::wrap_color`（加粗/高亮那条 `editor::wrap` 的换色专用版）：
    /// 选区、跨块拖选、无选区整块、标题/列表的块级前缀还原，以及「同色再点一次
    /// 取消」都自动沿用。额外做了两项清理：换色剥掉旧 color span 不再层层嵌套，
    /// 同色取消一次剥净所有嵌套；写出的又是标准 HTML，渲染态和导出与手写的
    /// `<span>` 完全一致。
    pub(super) fn apply_font_color_rgb(&mut self, rgb: [u8; 3]) {
        if self.readonly_blocks_edit() {
            return;
        }
        let [r, g, b] = rgb;
        self.font_color_dialog.rgb = rgb;
        self.font_color_dialog.open = false;
        self.font_color_dialog.custom_open = false;
        let open = format!("<span style=\"color:#{r:02x}{g:02x}{b:02x}\">");
        let before = self.doc.source();
        editor::wrap_color(&mut self.doc, &mut self.editor, &open, "</span>", true);
        if self.doc.source() == before {
            self.status = "先选中文字，或把光标放进段落/标题/列表再设颜色".to_string();
        } else {
            self.on_changed();
            self.status = format!("已应用字体颜色 #{r:02X}{g:02X}{b:02X}");
            if self.editor.focus_req.is_none() {
                self.editor.focus_req = Some(self.editor.active);
            }
        }
    }

    /// 选中文字快捷栏的高亮色块：写 `<span style="background:#RRGGBB">`。
    /// 与字体颜色共用 `wrap_impl` 的「同类 span 替换」逻辑，重复点同色即取消。
    pub(super) fn apply_highlight_rgb(&mut self, rgb: [u8; 3]) {
        if self.readonly_blocks_edit() {
            return;
        }
        let [r, g, b] = rgb;
        self.highlight_dialog.open = false;
        self.font_color_dialog.open = false;
        self.font_color_dialog.custom_open = false;
        let open = format!("<span style=\"background:#{r:02x}{g:02x}{b:02x}\">");
        let before = self.doc.source();
        editor::wrap_background(&mut self.doc, &mut self.editor, &open, "</span>", true);
        if self.doc.source() == before {
            self.status = "先选中文字，或把光标放进段落/标题/列表再设高亮".to_string();
        } else {
            self.on_changed();
            self.status = format!("已应用高亮颜色 #{r:02X}{g:02X}{b:02X}");
            if self.editor.focus_req.is_none() {
                self.editor.focus_req = Some(self.editor.active);
            }
        }
    }

    /// 高亮调色板的「清除高亮」：剥掉带 background 的行内 span；
    /// 若当前没有背景色 span 但处于 `==…==` 内，则一并去掉默认高亮标记。
    pub(super) fn clear_highlight(&mut self) {
        if self.readonly_blocks_edit() {
            return;
        }
        self.highlight_dialog.open = false;
        let before = self.doc.source();
        editor::clear_background(&mut self.doc, &mut self.editor);
        if self.doc.source() != before {
            self.on_changed();
            self.status = "已清除高亮".to_string();
            if self.editor.focus_req.is_none() {
                self.editor.focus_req = Some(self.editor.active);
            }
            return;
        }
        let fmt = super::toolbar_format::current_format(&self.doc, &self.editor);
        let whole_default = self
            .doc
            .blocks
            .get(self.editor.active)
            .map(|b| {
                let text = editor::block_buffer(b);
                let t = text.trim();
                t.chars().count() >= 4 && t.starts_with("==") && t.ends_with("==")
            })
            .unwrap_or(false);
        if fmt.highlight_default && whole_default && self.editor.sel.is_none() {
            editor::wrap(&mut self.doc, &mut self.editor, "==", "==", true);
            if self.doc.source() != before {
                self.on_changed();
                self.status = "已清除高亮".to_string();
                if self.editor.focus_req.is_none() {
                    self.editor.focus_req = Some(self.editor.active);
                }
                return;
            }
        }
        self.status = "当前文字没有高亮".to_string();
    }

    /// 调色板根部的「自动」：剥掉颜色 span，恢复默认字体颜色。
    pub(super) fn clear_font_color(&mut self) {
        if self.readonly_blocks_edit() {
            return;
        }
        self.font_color_dialog.open = false;
        self.font_color_dialog.custom_open = false;
        let before = self.doc.source();
        editor::clear_color(&mut self.doc, &mut self.editor);
        if self.doc.source() == before {
            self.status = "当前文字没有自定义字体颜色".to_string();
        } else {
            self.on_changed();
            self.status = "已恢复自动字体颜色".to_string();
            if self.editor.focus_req.is_none() {
                self.editor.focus_req = Some(self.editor.active);
            }
        }
    }

    /// 处理调色板返回的动作：套色 / 恢复自动 / 进入取色器模式。
    pub(super) fn handle_font_color_action(&mut self, action: font_color_picker::FontColorAction) {
        match action {
            font_color_picker::FontColorAction::Apply(rgb) => self.apply_font_color_rgb(rgb),
            font_color_picker::FontColorAction::Auto => self.clear_font_color(),
            font_color_picker::FontColorAction::Eyedropper => {
                self.font_color_dialog.open = false;
                self.font_color_dialog.custom_open = false;
                let eye = &mut self.font_color_dialog.eyedropper;
                eye.active = true;
                eye.capture_pending = true;
                eye.skip_overlay_frame = false;
                if let Ok(mut img) = eye.image.lock() {
                    *img = None;
                }
                self.status = "取色器：点击任意位置拾取颜色，Esc 取消".to_string();
            }
        }
    }

    /// 取色器进入后的第一帧先请求窗口截图；这一帧不画覆盖层，保证拍到的是干净界面。
    pub(super) fn poll_font_color_eyedropper_capture(&mut self, ctx: &egui::Context) {
        let eye = &mut self.font_color_dialog.eyedropper;
        if !eye.active || !eye.capture_pending {
            return;
        }
        eye.capture_pending = false;
        eye.skip_overlay_frame = true;
        let slot = eye.image.clone();
        let ctx_cb = ctx.clone();
        ctx.request_screenshot(move |image| {
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((*image).clone());
            }
            ctx_cb.request_repaint();
        });
    }

    /// 取色器覆盖层：显示取色提示与跟随鼠标的色环，点击任意位置采样，Esc 取消。
    pub(super) fn font_color_eyedropper_overlay(&mut self, ctx: &egui::Context) {
        if !self.font_color_dialog.eyedropper.active {
            return;
        }
        {
            let eye = &mut self.font_color_dialog.eyedropper;
            if eye.skip_overlay_frame {
                eye.skip_overlay_frame = false;
                return;
            }
        }
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        let screen = ctx.content_rect();
        let pointer = ctx.input(|i| i.pointer.hover_pos().or(i.pointer.latest_pos()));
        let image = self.font_color_dialog.eyedropper.image.clone();
        let mut clicked = false;
        egui::Area::new(egui::Id::unique("font_color_eyedropper_overlay"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                let painter = ui.painter();
                let hint = "点击任意位置拾取颜色 · Esc 取消";
                let galley = painter.layout_no_wrap(
                    hint.to_string(),
                    egui::FontId::proportional(12.5),
                    egui::Color32::WHITE,
                );
                let pill = egui::Rect::from_center_size(
                    egui::pos2(rect.center().x, rect.top() + 24.0),
                    galley.size() + egui::vec2(20.0, 10.0),
                );
                painter.rect_filled(
                    pill,
                    egui::CornerRadius::same(6),
                    egui::Color32::from_black_alpha(196),
                );
                painter.galley(
                    pill.center() - galley.size() * 0.5,
                    galley,
                    egui::Color32::WHITE,
                );
                if let Some(pos) = pointer {
                    let preview = sample_eyedropper_color(&image, ctx, pos, screen);
                    painter.circle_stroke(pos, 13.0, egui::Stroke::new(1.6, egui::Color32::WHITE));
                    painter.circle_stroke(
                        pos,
                        15.0,
                        egui::Stroke::new(1.0, egui::Color32::from_black_alpha(150)),
                    );
                    if let Some(rgb) = preview {
                        painter.circle_filled(
                            pos,
                            10.0,
                            egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                        );
                    } else {
                        painter.circle_filled(pos, 10.0, egui::Color32::from_black_alpha(60));
                    }
                    let tick = egui::Stroke::new(1.2, egui::Color32::from_black_alpha(150));
                    for (a, b) in [
                        (egui::vec2(-20.0, 0.0), egui::vec2(-17.0, 0.0)),
                        (egui::vec2(17.0, 0.0), egui::vec2(20.0, 0.0)),
                        (egui::vec2(0.0, -20.0), egui::vec2(0.0, -17.0)),
                        (egui::vec2(0.0, 17.0), egui::vec2(0.0, 20.0)),
                    ] {
                        painter.line_segment([pos + a, pos + b], tick);
                    }
                }
                if resp.clicked() {
                    clicked = true;
                }
            });
        if clicked {
            let rgb = pointer.and_then(|pos| sample_eyedropper_color(&image, ctx, pos, screen));
            if let Some(rgb) = rgb {
                self.font_color_dialog.eyedropper.active = false;
                self.font_color_dialog.eyedropper.capture_pending = false;
                self.font_color_dialog.eyedropper.skip_overlay_frame = false;
                if let Ok(mut guard) = self.font_color_dialog.eyedropper.image.lock() {
                    *guard = None;
                }
                self.apply_font_color_rgb(rgb);
                return;
            }
        }
        let cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if cancel {
            self.font_color_dialog.eyedropper.active = false;
            self.font_color_dialog.eyedropper.capture_pending = false;
            self.font_color_dialog.eyedropper.skip_overlay_frame = false;
            if let Ok(mut guard) = self.font_color_dialog.eyedropper.image.lock() {
                *guard = None;
            }
            self.status = "已取消取色".to_string();
        }
    }

    /// 新建导图时的初始样式：用户设置过默认样式就套用，否则系统默认。
    fn mindmap_style_for_new(&self) -> crate::render::MindStyle {
        match &self.config.mindmap_default_style {
            Some(line) if !line.trim().is_empty() => crate::render::parse_mind_style(line),
            _ => crate::render::default_mindmap_style(),
        }
    }

    /// 打开「插入思维导图」画布编辑器：默认给一棵可改的小树。
    pub(super) fn open_mindmap_dialog(&mut self) {
        let seq = self.mindmap_dialog.open_seq.wrapping_add(1);
        self.mindmap_dialog = MindMapDialog {
            open: true,
            text: MINDMAP_OUTLINE.to_string(),
            selected_line: Some(0),
            select_all: false,
            selected_lines: Vec::new(),
            editing_line: None,
            edit_buffer: String::new(),
            edit_mark_prefix: String::new(),
            edit_rect: None,
            drag: None,
            box_start: None,
            pan_start: None,
            pan_origin: egui::Vec2::ZERO,
            target_block: None,
            ribbon_tab: 0,
            outline_collapsed: true,
            open_seq: seq,
            pos: None,
            settings_open: false,
            skeleton_open: false,
            layout_open: true,
            spacing_branch_vertical: false,
            spacing_child_vertical: false,
            settings_tab: 0,
            text_open: true,
            shape_open: true,
            branch_open: true,
            canvas_scroll: egui::Vec2::ZERO,
            drag_scroll0: egui::Vec2::ZERO,
            canvas_centered: false,
            style: self.mindmap_style_for_new(),
            custom_styles: Vec::new(),
            focus_text: false,
            undo: Vec::new(),
            redo: Vec::new(),
            find_open: false,
            find: String::new(),
            replace: String::new(),
            zoom: 1.0,
            pan_mode: false,
            detached: true,
            prompt: None,
            prompt_text: String::new(),
            fill_hex: "FFFFFF".to_string(),
            text_hex: String::new(),
            recent_colors: Vec::new(),
            picker_more: false,
            picker_type: false,
            line_hex: "FFFFFF".to_string(),
            line_recent_colors: Vec::new(),
            line_picker_more: false,
            border_hex: "FFFFFF".to_string(),
            border_recent_colors: Vec::new(),
            border_picker_more: false,
            canvas_hex: "FFFFFF".to_string(),
            canvas_recent_colors: Vec::new(),
            canvas_picker_more: false,
            gap_branch_vertical: false,
            gap_child_vertical: false,
            relation_target: None,
            export_open: false,
            export_format: Default::default(),
            export_high_quality: true,
            export_watermark: Default::default(),
            export_watermark_text: String::new(),
            export_transparent: false,
            export_selected_only: true,
            export_preview_zoom: 1.0,
            image_menu_open: false,
            image_task: None,
            image_upload_task: None,
            image_notice: None,
        };
    }

    /// 打开已有思维导图块进行编辑。把 Mermaid 源码归一成「一行一节点」的大纲，
    /// 这样画布上报的行号与编辑器里的行号一一对应。
    pub(super) fn open_mindmap_dialog_for(&mut self, idx: usize) {
        let Some(crate::ast::Block::Diagram { code, .. }) = self.doc.blocks.get(idx) else {
            return;
        };
        let code = code.clone();
        let mut style = crate::render::parse_mind_style(&code);
        // 旧文档可能没有 @style 行，此时应沿用项目默认样式（实心卡片），
        // 否则 parse_mind_style 的 Logic 基底会让编辑界面和新建时不一致。
        if !code.lines().any(|l| l.trim_start().starts_with("@style")) {
            style = crate::render::default_mindmap_style();
        }
        // 旧文档里可能存着拖动坐标，打开编辑时先回到自动布局，避免节点重叠。
        style.clear_positions();
        let text = crate::render::parse_mindmap(&code)
            .iter()
            .map(|n| format!("{}{}", " ".repeat(n.depth * 4), n.label))
            .collect::<Vec<_>>()
            .join("\n");
        let fill_hex = style
            .fill
            .map(|c| format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()))
            .unwrap_or_else(|| "FFFFFF".to_string());
        let line_hex = style
            .line
            .map(|c| format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()))
            .unwrap_or_else(|| "FFFFFF".to_string());
        let border_hex = style
            .border
            .map(|c| format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()))
            .unwrap_or_else(|| "FFFFFF".to_string());
        let canvas_hex = style
            .bg
            .map(|c| format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()))
            .unwrap_or_else(|| "FFFFFF".to_string());
        let seq = self.mindmap_dialog.open_seq.wrapping_add(1);
        self.mindmap_dialog = MindMapDialog {
            open: true,
            text: if text.is_empty() {
                MINDMAP_OUTLINE.to_string()
            } else {
                text
            },
            selected_line: Some(0),
            select_all: false,
            selected_lines: Vec::new(),
            editing_line: None,
            edit_buffer: String::new(),
            edit_mark_prefix: String::new(),
            edit_rect: None,
            drag: None,
            box_start: None,
            pan_start: None,
            pan_origin: egui::Vec2::ZERO,
            target_block: Some(idx),
            ribbon_tab: 0,
            outline_collapsed: true,
            open_seq: seq,
            pos: None,
            settings_open: false,
            skeleton_open: false,
            layout_open: true,
            spacing_branch_vertical: false,
            spacing_child_vertical: false,
            settings_tab: 0,
            text_open: true,
            shape_open: true,
            branch_open: true,
            canvas_scroll: egui::Vec2::ZERO,
            drag_scroll0: egui::Vec2::ZERO,
            canvas_centered: false,
            style,
            custom_styles: self.mindmap_dialog.custom_styles.clone(),
            focus_text: false,
            undo: Vec::new(),
            redo: Vec::new(),
            find_open: false,
            find: String::new(),
            replace: String::new(),
            zoom: 1.0,
            pan_mode: false,
            detached: true,
            prompt: None,
            prompt_text: String::new(),
            fill_hex,
            text_hex: String::new(),
            recent_colors: Vec::new(),
            picker_more: false,
            picker_type: false,
            line_hex,
            line_recent_colors: Vec::new(),
            line_picker_more: false,
            border_hex,
            border_recent_colors: Vec::new(),
            border_picker_more: false,
            canvas_hex,
            canvas_recent_colors: Vec::new(),
            canvas_picker_more: false,
            gap_branch_vertical: false,
            gap_child_vertical: false,
            relation_target: None,
            export_open: false,
            export_format: Default::default(),
            export_high_quality: true,
            export_watermark: Default::default(),
            export_watermark_text: String::new(),
            export_transparent: false,
            export_selected_only: true,
            export_preview_zoom: 1.0,
            image_menu_open: false,
            image_task: None,
            image_upload_task: None,
            image_notice: None,
        };
    }

    /// Ctrl / Cmd + 单击：把节点加入或移出多选集合。
    pub(super) fn mindmap_toggle_selected_line(&mut self, line: usize) {
        let lines = &mut self.mindmap_dialog.selected_lines;
        if let Some(pos) = lines.iter().position(|&l| l == line) {
            lines.remove(pos);
        } else {
            lines.push(line);
            lines.sort_unstable();
        }
        self.mindmap_dialog.selected_line = Some(line);
        self.mindmap_dialog.select_all = false;
        self.mindmap_dialog.editing_line = None;
        self.mindmap_dialog.edit_rect = None;
    }

    /// 双击 / F2 / 右键「编辑主题」共用的行内编辑入口。
    pub(super) fn mindmap_begin_edit(&mut self, line: usize, rect: egui::Rect) {
        let raw = self
            .mindmap_dialog
            .text
            .lines()
            .nth(line)
            .unwrap_or("")
            .trim();
        // 标记前缀（如 `ri:circle`）在画布上是矢量图标，不该在编辑框里露出源码。
        // 把它记下来，提交时原样拼回；用户只编辑纯文字部分。
        let (_, _used, rest) = crate::render::split_leading_mark(raw);
        let prefix = raw[..raw.len() - rest.len()].trim_end().to_string();
        self.mindmap_dialog.selected_line = Some(line);
        self.mindmap_dialog.select_all = false;
        self.mindmap_dialog.editing_line = Some(line);
        self.mindmap_dialog.edit_buffer = rest.to_string();
        self.mindmap_dialog.edit_mark_prefix = prefix;
        self.mindmap_dialog.edit_rect = Some(rect);
    }

    /// 画布上双击节点后按 Enter 提交：只替换这一行的文字，缩进和结构不动。
    pub(super) fn mindmap_commit_edit(&mut self) {
        let Some(line) = self.mindmap_dialog.editing_line else {
            return;
        };
        let label = self.mindmap_dialog.edit_buffer.trim().to_string();
        let mut lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if let Some(target) = lines.get_mut(line) {
            let indent = Self::outline_indent(target.as_str());
            // 允许节点文字全部删空：用 `""` 占位保留这一行和它的层级。
            // 纯空行会被 parse_mindmap 跳过，节点会消失；`""` 经 mindmap_label
            // 解析为空串，节点仍在，布局有 min_w/min_h 保证空框可见可选。
            let body = if label.is_empty() {
                "\"\"".to_string()
            } else {
                label
            };
            // 编辑框里隐藏的标记前缀原样拼回，避免编辑一次就丢图标。
            let prefix = self.mindmap_dialog.edit_mark_prefix.clone();
            *target = format!(
                "{}{}{}{}",
                " ".repeat(indent),
                prefix,
                if prefix.is_empty() { "" } else { " " },
                body
            );
        }
        self.commit_outline(lines, line);
        self.mindmap_dialog.editing_line = None;
        self.mindmap_dialog.edit_buffer.clear();
        self.mindmap_dialog.edit_mark_prefix.clear();
        self.mindmap_dialog.edit_rect = None;
    }

    /// 拖动开始时把当前所有节点的位置固定下来，避免动一个节点时其它节点被自动布局带走。
    pub(super) fn mindmap_freeze_positions(
        &mut self,
        nodes: &[(usize, egui::Rect)],
        origin: egui::Vec2,
    ) {
        for &(line, rect) in nodes {
            // 节点矩形是屏幕坐标，样式里的手动坐标是画布内容坐标。
            // 中心节点也要冻结：否则拖动子节点时布局重算会把中心挪走。
            let center = rect.center().to_vec2() - origin;
            self.mindmap_dialog.style.set_position(line, center);
        }
    }

    /// 松手吸附：跨侧时并入目标侧的列，纵向贴到邻近兄弟节点，其它节点保持原位。
    pub(super) fn mindmap_drop_snap(
        &mut self,
        line: usize,
        drop: egui::Pos2,
        half: egui::Vec2,
        nodes: &[(usize, egui::Rect)],
        origin: egui::Vec2,
    ) {
        let content = |r: egui::Rect| egui::Rect::from_center_size(r.center() - origin, r.size());
        let root = nodes
            .iter()
            .find(|(l, _)| *l == 0)
            .map(|(_, r)| content(*r));
        let dragged = nodes
            .iter()
            .find(|(l, _)| *l == line)
            .map(|(_, r)| content(*r));
        let (Some(root), Some(_dragged)) = (root, dragged) else {
            self.mindmap_dialog.drag = None;
            return;
        };
        let drop = (drop - origin).to_vec2();
        let side = if drop.x < root.center().x {
            -1.0_f32
        } else {
            1.0
        };
        let lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        // 一级分支允许任意摆放，松手就停在落点，不再吸附到兄弟槽位。
        if lines
            .get(line)
            .is_some_and(|l| Self::outline_indent(l) == 4)
        {
            self.mindmap_move_node(line, drop, half, root.center().x);
            self.mindmap_dialog.drag = None;
            return;
        }
        let siblings = Self::mindmap_sibling_lines(&lines, line);
        let target = siblings
            .iter()
            .filter(|&&s| s != line)
            .filter_map(|s| {
                nodes
                    .iter()
                    .find(|(l, _)| *l == *s)
                    .map(|(_, r)| content(*r))
            })
            .find(|r| (r.center().x - root.center().x).signum() == side);
        let style = &self.mindmap_dialog.style;
        let target_x = target.map(|r| r.center().x).unwrap_or_else(|| {
            root.center().x + side * (root.width() / 2.0 + style.branch_gap_h + half.x)
        });
        let target_y = target
            .map(|r| {
                let dir = if drop.y < r.center().y { -1.0 } else { 1.0 };
                r.center().y + dir * (r.height() / 2.0 + style.branch_gap_v + half.y)
            })
            .unwrap_or(drop.y);
        self.mindmap_move_node(line, egui::vec2(target_x, target_y), half, root.center().x);
        self.mindmap_dialog.drag = None;
    }

    /// 拖动节点：坐标存进样式，随围栏一起落盘；左侧/右侧留 8pt 边距避免拖出画布。
    /// 一级分支连同整棵子树移动；跨过中心轴时子树左右镜像，不会留在反方向。
    pub(super) fn mindmap_move_node(
        &mut self,
        line: usize,
        center: egui::Vec2,
        half: egui::Vec2,
        root_x: f32,
    ) {
        let x = center.x.max(half.x + 8.0);
        let y = center.y.max(half.y + 8.0);
        let center = egui::vec2(x, y);
        let previous = self.mindmap_dialog.style.position_of(line);
        self.mindmap_dialog.style.set_position(line, center);
        let Some(previous) = previous else {
            return;
        };
        let delta = center - previous;
        if delta.length_sq() < 0.01 {
            return;
        }
        let lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if !lines
            .get(line)
            .is_some_and(|l| Self::outline_indent(l) == 4)
        {
            return;
        }
        let end = Self::outline_subtree_end(&lines, line);
        let old_side = if previous.x < root_x { -1.0 } else { 1.0 };
        let new_side = if center.x < root_x { -1.0 } else { 1.0 };
        let crossed = old_side != new_side;
        for child in line + 1..end {
            if let Some(pos) = self.mindmap_dialog.style.position_of(child) {
                let next = if crossed {
                    // 镜像到中心轴另一侧，孩子才会跟着一级分支换边。
                    egui::vec2(2.0 * root_x - pos.x, pos.y + delta.y)
                } else {
                    pos + delta
                };
                self.mindmap_dialog.style.set_position(child, next);
            }
        }
    }

    /// 选中节点在大纲树里的序号（用于摘要等以节点为单位的样式）。
    /// 选中行失效时回落到中心主题（序号 0）。
    pub(super) fn mindmap_selected_index(&self) -> usize {
        let Some(line) = self.mindmap_dialog.selected_line else {
            return 0;
        };
        crate::render::parse_mindmap(&self.mindmap_dialog.text)
            .iter()
            .position(|n| n.line == line)
            .unwrap_or(0)
    }

    /// 「摘要」：给选中主题挂一个括号气泡；文字留空则移除。
    pub(super) fn mindmap_add_summary(&mut self, text: &str) {
        let idx = self.mindmap_selected_index();
        self.mindmap_dialog.style.set_summary(idx, text);
    }

    /// 文字改动后，按节点文字把摘要重新锚定到新的节点序号。
    /// 文字匹配优先（插入 / 重排都能跟随节点）；节点数量没变时再按序号兜底，
    /// 覆盖「只改了一个节点的文字」这种重命名场景。
    pub(super) fn mindmap_remap_summaries(&mut self, old_text: &str) {
        if self.mindmap_dialog.style.summaries.is_empty() {
            return;
        }
        let old_nodes = crate::render::parse_mindmap(old_text);
        let new_nodes = crate::render::parse_mindmap(&self.mindmap_dialog.text);
        let items = std::mem::take(&mut self.mindmap_dialog.style.summaries);
        self.mindmap_dialog.style.summaries = remap_node_items(&old_nodes, &new_nodes, items);
    }

    /// 「标注」：给选中主题挂一个气泡；文字留空则移除。
    pub(super) fn mindmap_add_annotation(&mut self, text: &str) {
        let idx = self.mindmap_selected_index();
        self.mindmap_dialog.style.set_annotation(idx, text);
    }

    /// 标注同样按节点文字重新锚定。
    pub(super) fn mindmap_remap_annotations(&mut self, old_text: &str) {
        if self.mindmap_dialog.style.annotations.is_empty() {
            return;
        }
        let old_nodes = crate::render::parse_mindmap(old_text);
        let new_nodes = crate::render::parse_mindmap(&self.mindmap_dialog.text);
        let items = std::mem::take(&mut self.mindmap_dialog.style.annotations);
        self.mindmap_dialog.style.annotations = remap_node_items(&old_nodes, &new_nodes, items);
    }

    /// 节点标签同样按文字重新锚定，避免增删节点后标签挂到别的主题上。
    pub(super) fn mindmap_remap_tags(&mut self, old_text: &str) {
        if self.mindmap_dialog.style.tags.is_empty() {
            return;
        }
        let old_nodes = crate::render::parse_mindmap(old_text);
        let new_nodes = crate::render::parse_mindmap(&self.mindmap_dialog.text);
        let items = std::mem::take(&mut self.mindmap_dialog.style.tags);
        self.mindmap_dialog.style.tags = remap_node_items(&old_nodes, &new_nodes, items);
    }

    /// 外框同样按节点文字重新锚定，避免增删节点后框到别的主题上。
    pub(super) fn mindmap_remap_frames(&mut self, old_text: &str) {
        if self.mindmap_dialog.style.frames.is_empty() {
            return;
        }
        let old_nodes = crate::render::parse_mindmap(old_text);
        let new_nodes = crate::render::parse_mindmap(&self.mindmap_dialog.text);
        let items: Vec<(usize, ())> = std::mem::take(&mut self.mindmap_dialog.style.frames)
            .into_iter()
            .map(|i| (i, ()))
            .collect();
        self.mindmap_dialog.style.frames = remap_node_items(&old_nodes, &new_nodes, items)
            .into_iter()
            .map(|(i, _)| i)
            .collect();
    }

    /// 关联线两端都要按节点文字重新锚定，避免增删节点后连到别的主题上。
    pub(super) fn mindmap_remap_relations(&mut self, old_text: &str) {
        if self.mindmap_dialog.style.relations.is_empty() {
            return;
        }
        let old_nodes = crate::render::parse_mindmap(old_text);
        let new_nodes = crate::render::parse_mindmap(&self.mindmap_dialog.text);
        let remap = |idx: usize| -> Option<usize> {
            let old = old_nodes.get(idx)?;
            let same_count = old_nodes.len() == new_nodes.len();
            new_nodes
                .iter()
                .position(|n| n.label == old.label && n.depth == old.depth)
                .or_else(|| new_nodes.iter().position(|n| n.label == old.label))
                .or_else(|| {
                    same_count
                        .then_some(idx)
                        .filter(|&i| new_nodes.get(i).is_some_and(|n| n.depth == old.depth))
                })
        };
        let items = std::mem::take(&mut self.mindmap_dialog.style.relations);
        let mut out: Vec<crate::render::MindRelation> = Vec::new();
        for rel in items {
            let (Some(from), Some(to)) = (remap(rel.from), remap(rel.to)) else {
                continue;
            };
            if from == to {
                continue;
            }
            if let Some(entry) = out
                .iter_mut()
                .find(|r| (r.from == from && r.to == to) || (r.from == to && r.to == from))
            {
                entry.label = rel.label;
            } else {
                out.push(crate::render::MindRelation {
                    from,
                    to,
                    label: rel.label,
                });
            }
        }
        out.sort_by_key(|r| (r.from.min(r.to), r.from.max(r.to)));
        self.mindmap_dialog.style.relations = out;
    }

    /// 「导出图片」弹窗的内容来源：整张画布，或当前选中主题的子树。
    /// 子树导出会同时裁掉子树之外的摘要 / 外框 / 标注 / 关联。
    pub(super) fn mindmap_export_doc(
        &self,
        selected_only: bool,
    ) -> (String, crate::render::MindStyle) {
        let code = &self.mindmap_dialog.text;
        let style = &self.mindmap_dialog.style;
        if !selected_only {
            return (code.clone(), style.clone());
        }
        let nodes = crate::render::parse_mindmap(code);
        if nodes.is_empty() {
            return (code.clone(), style.clone());
        }
        let root = self.mindmap_selected_index().min(nodes.len() - 1);
        let keep: Vec<usize> = (0..nodes.len())
            .filter(|&i| {
                let mut cur = Some(i);
                while let Some(c) = cur {
                    if c == root {
                        return true;
                    }
                    cur = nodes[c].parent;
                }
                false
            })
            .collect();
        if keep.len() == nodes.len() {
            return (code.clone(), style.clone());
        }
        let mut map = vec![None; nodes.len()];
        let root_depth = nodes[root].depth;
        let mut text = String::new();
        for (new_i, &old_i) in keep.iter().enumerate() {
            map[old_i] = Some(new_i);
            text.push_str(&"    ".repeat(nodes[old_i].depth - root_depth));
            text.push_str(&nodes[old_i].label);
            text.push('\n');
        }
        let remap = |i: usize| map.get(i).copied().flatten();
        let mut sub = style.clone();
        sub.collapsed.clear();
        sub.positions.clear();
        sub.summaries = style
            .summaries
            .iter()
            .filter_map(|(i, t)| remap(*i).map(|n| (n, t.clone())))
            .collect();
        sub.frames = style.frames.iter().filter_map(|i| remap(*i)).collect();
        sub.annotations = style
            .annotations
            .iter()
            .filter_map(|(i, t)| remap(*i).map(|n| (n, t.clone())))
            .collect();
        sub.node_styles = style
            .node_styles
            .iter()
            .filter_map(|(i, s)| remap(*i).map(|n| (n, s.clone())))
            .collect();
        sub.node_bold = style
            .node_bold
            .iter()
            .filter_map(|(i, b)| remap(*i).map(|n| (n, *b)))
            .collect();
        sub.relations = style
            .relations
            .iter()
            .filter_map(|r| {
                let from = remap(r.from)?;
                let to = remap(r.to)?;
                (from != to).then(|| crate::render::MindRelation {
                    from,
                    to,
                    label: r.label.clone(),
                })
            })
            .collect();
        (text.trim_end().to_string(), sub)
    }

    /// 「复制为图片」：把导出 SVG 栅格化后放进系统剪贴板（2 倍分辨率）。
    pub(super) fn mindmap_copy_export(&mut self, svg: &str) {
        let Some((w, h, rgba)) = crate::render::rasterize_svg(svg, 2.0) else {
            self.status = "复制图片失败：无法渲染".to_string();
            return;
        };
        let bytes = crate::render::straight_rgba(&rgba);
        let result = arboard::Clipboard::new().and_then(|mut clipboard| {
            clipboard.set_image(arboard::ImageData {
                width: w as usize,
                height: h as usize,
                bytes: std::borrow::Cow::Owned(bytes),
            })
        });
        self.status = match result {
            Ok(()) => "已复制为图片".to_string(),
            Err(e) => format!("复制图片失败：{e}"),
        };
    }

    /// 「导出」：SVG 直接写文件，PNG / JPG 先栅格化再编码；高清 = 2 倍分辨率。
    pub(super) fn mindmap_save_export(
        &mut self,
        svg: &str,
        format: MindExportFormat,
        high_quality: bool,
    ) {
        let (ext, kind) = match format {
            MindExportFormat::Png => ("png", "PNG 图片"),
            MindExportFormat::Jpg => ("jpg", "JPEG 图片"),
            MindExportFormat::Svg => ("svg", "SVG 矢量图"),
        };
        let Some(path) = rfd::FileDialog::new()
            .set_title("导出思维导图")
            .set_file_name(format!("mindmap.{ext}"))
            .add_filter(kind, &[ext])
            .save_file()
        else {
            return;
        };
        let bytes = match format {
            MindExportFormat::Svg => Some(svg.as_bytes().to_vec()),
            MindExportFormat::Png | MindExportFormat::Jpg => {
                let scale = if high_quality { 2.0 } else { 1.0 };
                crate::render::rasterize_svg(svg, scale).and_then(|(w, h, rgba)| {
                    if format == MindExportFormat::Png {
                        crate::render::encode_png(w, h, &rgba)
                    } else {
                        crate::render::encode_jpeg(w, h, &rgba)
                    }
                })
            }
        };
        match bytes {
            Some(bytes) => match std::fs::write(&path, bytes) {
                Ok(()) => self.status = format!("已导出图片：{}", path.display()),
                Err(e) => self.status = format!("导出图片失败：{e}"),
            },
            None => self.status = "导出图片失败：无法渲染".to_string(),
        }
    }

    /// 「复位位置」：清掉所有手动坐标，回到自动布局并重新居中画布。
    pub(super) fn mindmap_reset_positions(&mut self) {
        self.mindmap_dialog.style.clear_positions();
        self.mindmap_dialog.drag = None;
        self.mindmap_dialog.drag_scroll0 = egui::Vec2::ZERO;
        self.mindmap_dialog.canvas_scroll = egui::Vec2::ZERO;
        self.mindmap_dialog.canvas_centered = false;
    }

    /// 拖动节点时自动吸附：横向贴近同层节点就对齐到那一列，纵向贴近兄弟就对齐到那一行。
    /// 阈值之外的坐标保持自由，避免强拽时被“吸住”。
    pub(super) fn mindmap_snap_node_center(
        &self,
        line: usize,
        center: egui::Vec2,
        nodes: &[(usize, egui::Rect)],
        origin: egui::Vec2,
    ) -> egui::Vec2 {
        let lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if line >= lines.len() {
            return center;
        }
        let indent = Self::outline_indent(lines[line].as_str());
        let siblings = Self::mindmap_sibling_lines(&lines, line);
        let mut snapped = center;
        // 列对齐：同缩进（同一层）的节点共用 x。
        let mut best_x = 40.0f32;
        for (other, rect) in nodes {
            if *other == line || *other >= lines.len() {
                continue;
            }
            if Self::outline_indent(lines[*other].as_str()) != indent {
                continue;
            }
            let other_center = rect.center().to_vec2() - origin;
            let dx = (other_center.x - center.x).abs();
            if dx < best_x {
                best_x = dx;
                snapped.x = other_center.x;
            }
        }
        // 行对齐：同一父节点下的兄弟节点，吸附最近的槽位。
        let mut best_y = 18.0f32;
        for sibling in siblings {
            if sibling == line {
                continue;
            }
            if let Some((_, rect)) = nodes.iter().find(|(l, _)| *l == sibling) {
                let other_center = rect.center().to_vec2() - origin;
                let dy = (other_center.y - center.y).abs();
                if dy < best_y {
                    best_y = dy;
                    snapped.y = other_center.y;
                }
            }
        }
        snapped
    }

    /// 大纲里某一行的缩进（4 空格 = 一级；tab 也按 4 算，与解析器一致）。
    fn outline_indent(line: &str) -> usize {
        line.chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum()
    }

    /// 当前选中行的子树范围：从该行到下一个缩进不超过它的非空行之前。
    fn outline_subtree_end(lines: &[String], at: usize) -> usize {
        let indent = Self::outline_indent(lines[at].as_str());
        let mut end = at + 1;
        while end < lines.len() {
            let line = lines[end].trim();
            if !line.is_empty() && Self::outline_indent(lines[end].as_str()) <= indent {
                break;
            }
            end += 1;
        }
        end
    }

    /// 与拖拽节点同一父节点下的兄弟行（含自己）。用于松手时判断吸附到哪个槽位。
    fn mindmap_sibling_lines(lines: &[String], at: usize) -> Vec<usize> {
        let indent = Self::outline_indent(lines[at].as_str());
        if indent == 0 {
            return lines
                .iter()
                .enumerate()
                .filter(|(_, l)| !l.trim().is_empty() && Self::outline_indent(l.as_str()) == 0)
                .map(|(i, _)| i)
                .collect();
        }
        let parent = (0..at).rev().find(|&j| {
            !lines[j].trim().is_empty() && Self::outline_indent(lines[j].as_str()) < indent
        });
        let parent_indent = parent
            .map(|j| Self::outline_indent(lines[j].as_str()))
            .unwrap_or(0);
        let end = (at + 1..lines.len())
            .find(|&j| {
                !lines[j].trim().is_empty()
                    && Self::outline_indent(lines[j].as_str()) <= parent_indent
            })
            .unwrap_or(lines.len());
        let start = parent.map(|p| p + 1).unwrap_or(0);
        (start..end)
            .filter(|&j| {
                !lines[j].trim().is_empty() && Self::outline_indent(lines[j].as_str()) == indent
            })
            .collect()
    }

    /// 拖拽松手：按落点 y 吸附到兄弟槽位，整棵子树跟着移动，然后清掉手动坐标，
    /// 让自动布局把它排成等距固定版式（截图里那种上下对称的树）。
    #[allow(dead_code)]
    pub(super) fn mindmap_drop_node(
        &mut self,
        line: usize,
        drop_y: f32,
        nodes: &[(usize, egui::Rect)],
    ) {
        let lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if line >= lines.len() {
            self.mindmap_dialog.drag = None;
            return;
        }
        let siblings = Self::mindmap_sibling_lines(&lines, line);
        let Some(from) = siblings.iter().position(|&i| i == line) else {
            self.mindmap_dialog.drag = None;
            return;
        };
        // 落点上方有几个兄弟，就吸附到第几个槽位（被拖的那个不算）。
        let mut to = 0usize;
        for &s in &siblings {
            if s == line {
                continue;
            }
            if nodes
                .iter()
                .find(|(i, _)| *i == s)
                .is_some_and(|(_, r)| r.center().y < drop_y)
            {
                to += 1;
            }
        }
        let subtree_end = Self::outline_subtree_end(&lines, line);
        let block: Vec<String> = lines[line..subtree_end].to_vec();
        let mut rest = lines.clone();
        rest.drain(line..subtree_end);
        let insert_at = if to <= from {
            // 往上移：插在目标兄弟之前，前面的行号不会因删除而变化。
            siblings[to]
        } else if to + 1 < siblings.len() {
            // 往下移：to 是「剩下兄弟里第几个在上面」，所以插在它的下一个之前。
            siblings[to + 1].saturating_sub(block.len())
        } else {
            // 拖到最后：追加到末尾。
            rest.len()
        };
        for (k, text) in block.into_iter().enumerate() {
            rest.insert(insert_at + k, text);
        }
        self.commit_outline(rest, insert_at);
        // 关键：不保留任意坐标，自动布局立刻把整棵树排回固定槽位。
        self.mindmap_dialog.style.clear_positions();
        self.mindmap_dialog.drag = None;
    }

    /// 结构按钮共用的写回：改完重建文本，并把选中行钳在合法范围内。
    fn commit_outline(&mut self, lines: Vec<String>, selected: usize) {
        // 结构或文字变了就回到自动布局，避免残留的拖动坐标让节点叠在一起。
        self.mindmap_dialog.style.clear_positions();
        let old = self.mindmap_dialog.text.clone();
        self.mindmap_dialog.text = lines.join("\n");
        self.mindmap_remap_summaries(&old);
        self.mindmap_remap_frames(&old);
        self.mindmap_remap_annotations(&old);
        // 节点样式（含图片）也要按文字重新锚定，否则插入节点后旧样式会挂错。
        if !self.mindmap_dialog.style.node_styles.is_empty() {
            let old_nodes = crate::render::parse_mindmap(&old);
            let new_nodes = crate::render::parse_mindmap(&self.mindmap_dialog.text);
            let items = std::mem::take(&mut self.mindmap_dialog.style.node_styles);
            self.mindmap_dialog.style.node_styles = remap_node_items(&old_nodes, &new_nodes, items);
        }
        self.mindmap_dialog.selected_line = Some(selected.min(lines.len().saturating_sub(1)));
    }

    /// 记录一次撤销快照；连续拖拽 / 输入时按帧粒度回退。
    pub(super) fn mindmap_record_undo(&mut self, prev: &str) {
        if prev == self.mindmap_dialog.text {
            return;
        }
        if self.mindmap_dialog.undo.last().is_some_and(|s| s == prev) {
            return;
        }
        self.mindmap_dialog.undo.push(prev.to_string());
        if self.mindmap_dialog.undo.len() > 120 {
            self.mindmap_dialog.undo.remove(0);
        }
        self.mindmap_dialog.redo.clear();
    }

    pub(super) fn mindmap_undo(&mut self) {
        let Some(prev) = self.mindmap_dialog.undo.pop() else {
            self.status = "没有可撤销的操作".to_string();
            return;
        };
        let current = std::mem::replace(&mut self.mindmap_dialog.text, prev);
        self.mindmap_dialog.redo.push(current);
        self.mindmap_dialog.selected_line = Some(0);
        self.mindmap_dialog.selected_lines.clear();
        self.mindmap_dialog.select_all = false;
        self.mindmap_dialog.style.clear_positions();
        self.mindmap_dialog.editing_line = None;
    }

    pub(super) fn mindmap_redo(&mut self) {
        let Some(next) = self.mindmap_dialog.redo.pop() else {
            self.status = "没有可重做的操作".to_string();
            return;
        };
        let current = std::mem::replace(&mut self.mindmap_dialog.text, next);
        self.mindmap_dialog.undo.push(current);
        self.mindmap_dialog.selected_line = Some(0);
        self.mindmap_dialog.selected_lines.clear();
        self.mindmap_dialog.select_all = false;
        self.mindmap_dialog.style.clear_positions();
        self.mindmap_dialog.editing_line = None;
    }

    /// 查找：从当前选中行往后找，命中后把选中行切到那一行。
    pub(super) fn mindmap_find_next(&mut self) {
        let needle = self.mindmap_dialog.find.trim().to_lowercase();
        if needle.is_empty() {
            self.status = "请输入要查找的文字".to_string();
            return;
        }
        let lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            return;
        }
        let start = self
            .mindmap_dialog
            .selected_line
            .unwrap_or(0)
            .min(lines.len() - 1);
        for k in 0..lines.len() {
            let i = (start + k) % lines.len();
            if lines[i].to_lowercase().contains(&needle) {
                self.mindmap_dialog.selected_line = Some(i);
                self.status = format!("找到：第 {} 行", i + 1);
                return;
            }
        }
        self.status = format!("没有找到「{}」", self.mindmap_dialog.find.trim());
    }

    /// 只替换当前行（或往后第一个命中的行）里的第一处内容。
    pub(super) fn mindmap_replace_one(&mut self) {
        let find = self.mindmap_dialog.find.clone();
        let rep = self.mindmap_dialog.replace.clone();
        if find.is_empty() {
            self.status = "请输入要查找的文字".to_string();
            return;
        }
        let mut lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            return;
        }
        let start = self
            .mindmap_dialog
            .selected_line
            .unwrap_or(0)
            .min(lines.len() - 1);
        for k in 0..lines.len() {
            let i = (start + k) % lines.len();
            let lower = lines[i].to_lowercase();
            let Some(pos) = lower.find(&find.to_lowercase()) else {
                continue;
            };
            let end = pos + find.to_lowercase().len();
            let (Some(before), Some(after)) = (lines[i].get(..pos), lines[i].get(end..)) else {
                continue;
            };
            lines[i] = format!("{before}{rep}{after}");
            self.commit_outline(lines, i);
            self.status = format!("已替换第 {} 行的第一处", i + 1);
            return;
        }
        self.status = format!("没有找到「{find}」");
    }

    pub(super) fn mindmap_replace_all(&mut self) {
        let find = self.mindmap_dialog.find.clone();
        let rep = self.mindmap_dialog.replace.clone();
        if find.is_empty() {
            self.status = "请输入要查找的文字".to_string();
            return;
        }
        let needle = find.to_lowercase();
        let mut out = String::new();
        let mut rest = self.mindmap_dialog.text.as_str();
        let mut count = 0usize;
        loop {
            let Some(pos) = rest.to_lowercase().find(&needle) else {
                out.push_str(rest);
                break;
            };
            let end = pos + needle.len();
            let (Some(before), Some(after)) = (rest.get(..pos), rest.get(end..)) else {
                out.push_str(rest);
                break;
            };
            out.push_str(before);
            out.push_str(&rep);
            count += 1;
            rest = after;
        }
        if count == 0 {
            self.status = format!("没有找到「{find}」");
            return;
        }
        self.mindmap_dialog.text = out;
        self.status = format!("已替换 {count} 处");
    }

    /// 在选中节点下插入一个带前缀的子节点（标注 / 超链接 / 概要共用）。
    pub(super) fn mindmap_insert_child_label(&mut self, prefix: &str, text: &str) {
        let mut lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            lines.push("中心主题".to_string());
        }
        let at = self
            .mindmap_dialog
            .selected_line
            .unwrap_or(0)
            .min(lines.len() - 1);
        let indent = Self::outline_indent(lines[at].as_str()) + 4;
        let text = text.trim();
        let label = if text.is_empty() {
            format!("{prefix}新节点")
        } else {
            format!("{prefix}{text}")
        };
        lines.insert(at + 1, format!("{}{label}", " ".repeat(indent)));
        self.commit_outline(lines, at + 1);
    }

    /// 插入图片节点：文字作为图片说明，图片来源（data URI / 图床 URL）挂在节点样式上。
    /// 与架构图插入图片同款交互——这里只负责落到思维导图的数据模型。
    pub(super) fn mindmap_insert_image_node(&mut self, source: &str, caption: &str) {
        self.mindmap_insert_child_label("🖼 ", caption);
        let idx = self.mindmap_selected_index();
        self.mindmap_dialog.style.set_node_style(
            idx,
            crate::render::MindNodeStyle {
                fill: egui::Color32::WHITE,
                border: None,
                border_width: 0.0,
                text_color: None,
                dashed: false,
                image: Some(source.to_string()),
            },
        );
    }

    /// 图标：去掉已有 emoji 前缀后换成新的；空串 = 清除图标。
    pub(super) fn mindmap_apply_icon(&mut self, icon: &str) {
        let mut lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            return;
        }
        let at = self
            .mindmap_dialog
            .selected_line
            .unwrap_or(0)
            .min(lines.len() - 1);
        let label = lines[at].trim_start();
        // 去掉已有标记前缀：emoji / ① / → 等符号，以及 Jan..Dec、Sun..Sat。
        let rest = if let Some((head, tail)) = label.split_once(' ') {
            // ri:token 是矢量图标标记，也要能被替换；带颜色后缀时取名字查表。
            let is_ri = head.strip_prefix("ri:").is_some_and(|rest| {
                let name = rest.split_once(':').map(|(n, _)| n).unwrap_or(rest);
                crate::render::ri_icon(name).is_some()
            });
            let is_symbol = head.chars().any(|c| !c.is_ascii() && !c.is_alphanumeric());
            let is_time = matches!(
                head,
                "Jan"
                    | "Feb"
                    | "Mar"
                    | "Apr"
                    | "May"
                    | "Jun"
                    | "Jul"
                    | "Aug"
                    | "Sep"
                    | "Oct"
                    | "Nov"
                    | "Dec"
                    | "Sun"
                    | "Mon"
                    | "Tue"
                    | "Wed"
                    | "Thu"
                    | "Fri"
                    | "Sat"
            );
            // 进度标记是分数符号，属于数字字符，需要单独识别才能被替换。
            let is_progress = matches!(head, "⅛" | "¼" | "⅜" | "½" | "⅝" | "¾" | "⅞");
            if (is_ri || is_symbol || is_time || is_progress) && !tail.trim().is_empty() {
                tail.trim_start()
            } else {
                label
            }
        } else {
            label
        };
        let prefix = &lines[at][..lines[at].len() - label.len()];
        let label = if icon.is_empty() {
            rest.to_string()
        } else {
            format!("{icon} {rest}")
        };
        lines[at] = format!("{prefix}{label}");
        self.commit_outline(lines, at);
    }

    /// 离线「AI 伴写」：给选中节点补三个通用子主题，不依赖网络。
    pub(super) fn mindmap_ai_expand(&mut self) {
        let mut lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            lines.push("中心主题".to_string());
        }
        let at = self
            .mindmap_dialog
            .selected_line
            .unwrap_or(0)
            .min(lines.len() - 1);
        let indent = Self::outline_indent(lines[at].as_str()) + 4;
        for (k, label) in ["背景", "关键点", "下一步"].into_iter().enumerate() {
            lines.insert(at + 1 + k, format!("{}{label}", " ".repeat(indent)));
        }
        self.commit_outline(lines, at + 1);
        self.status = "AI 伴写（离线模板）：已补全 3 个子主题".to_string();
    }

    /// 给选中节点加一个子节点，并选中它，接着可以直接在左侧改文字。
    pub(super) fn mindmap_add_child(&mut self) {
        let mut lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            lines.push("中心主题".to_string());
        }
        let at = self
            .mindmap_dialog
            .selected_line
            .unwrap_or(0)
            .min(lines.len() - 1);
        let indent = Self::outline_indent(lines[at].as_str()) + 4;
        lines.insert(at + 1, format!("{}新节点", " ".repeat(indent)));
        // 孙子节点超过两个时自动折叠父分支，画布上显示带数量的圆形徽标。
        let parent_indent = indent - 4;
        let child_count = lines
            .iter()
            .skip(at + 1)
            .take_while(|line| Self::outline_indent(line) > parent_indent)
            .filter(|line| Self::outline_indent(line) == indent)
            .count();
        self.commit_outline(lines, at + 1);
        if at != 0 && child_count > 2 {
            let style = &mut self.mindmap_dialog.style;
            if !style.collapsed.contains(&at) {
                style.collapsed.push(at);
                style.collapsed.sort_unstable();
            }
        }
    }

    /// 在选中节点所在子树之后加同级节点。
    pub(super) fn mindmap_add_sibling(&mut self) {
        let mut lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            lines.push("中心主题".to_string());
        }
        let at = self
            .mindmap_dialog
            .selected_line
            .unwrap_or(0)
            .min(lines.len() - 1);
        let indent = Self::outline_indent(lines[at].as_str());
        let end = Self::outline_subtree_end(&lines, at);
        lines.insert(end, format!("{}新节点", " ".repeat(indent)));
        self.commit_outline(lines, end);
    }

    /// 在选中节点上方插入一个父主题：新节点占据原位置，原节点及其子树下降一级。
    pub(super) fn mindmap_add_parent(&mut self) {
        let mut lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            lines.push("中心主题".to_string());
        }
        let at = self
            .mindmap_dialog
            .selected_line
            .unwrap_or(0)
            .min(lines.len() - 1);
        let indent = Self::outline_indent(lines[at].as_str());
        if indent == 0 {
            self.status = "中心主题不能再加父主题".to_string();
            return;
        }
        let end = Self::outline_subtree_end(&lines, at);
        for line in &mut lines[at..end] {
            line.insert_str(0, "    ");
        }
        lines.insert(at, format!("{}新节点", " ".repeat(indent)));
        self.commit_outline(lines, at);
    }

    /// 删除选中节点及其子树；删空时保留一个根节点，免得预览变成空白框。
    pub(super) fn mindmap_remove(&mut self) {
        let mut lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            return;
        }
        let mut targets: Vec<usize> = if self.mindmap_dialog.selected_lines.is_empty() {
            vec![self.mindmap_dialog.selected_line.unwrap_or(0)]
        } else {
            self.mindmap_dialog.selected_lines.clone()
        };
        targets.retain(|&l| l > 0 && l < lines.len());
        targets.sort_unstable_by(|a, b| b.cmp(a));
        targets.dedup();
        let first = targets.iter().copied().min().unwrap_or(0);
        // 从后往前删，行号不会因前面的删除而失效；子树里的重复项一并跳过。
        for at in targets {
            if at >= lines.len() {
                continue;
            }
            let end = Self::outline_subtree_end(&lines, at);
            lines.drain(at..end);
        }
        if lines.is_empty() {
            lines.push("中心主题".to_string());
        }
        self.mindmap_dialog.selected_lines.clear();
        let selected = first.min(lines.len() - 1);
        self.commit_outline(lines, selected);
    }

    /// 升级/降级：选中节点连同子树一起缩进。根节点不能升到负缩进。
    pub(super) fn mindmap_shift(&mut self, delta: i32) {
        let mut lines: Vec<String> = self
            .mindmap_dialog
            .text
            .lines()
            .map(str::to_string)
            .collect();
        if lines.is_empty() {
            return;
        }
        let at = self
            .mindmap_dialog
            .selected_line
            .unwrap_or(0)
            .min(lines.len() - 1);
        let indent = Self::outline_indent(lines[at].as_str());
        if delta < 0 && indent == 0 {
            self.status = "根节点不能再升级".to_string();
            return;
        }
        let end = Self::outline_subtree_end(&lines, at);
        for line in &mut lines[at..end] {
            if line.trim().is_empty() {
                continue;
            }
            let old = Self::outline_indent(line.as_str());
            let new = (old as i32 + delta * 4).max(0) as usize;
            let rest = line.trim_start();
            *line = format!("{}{rest}", " ".repeat(new));
        }
        self.commit_outline(lines, at);
    }

    /// 弹窗点「插入 / 完成」：大纲 + 样式包回标准 ```mermaid mindmap 围栏。
    /// 新建时整块插入；从渲染快的「编辑」进来时原地替换那一块。
    pub(super) fn confirm_mindmap_dialog(&mut self) {
        if self.readonly_blocks_edit() {
            return;
        }
        let mut body = self.mindmap_dialog.text.trim().to_string();
        if body.is_empty() {
            self.status = "请先写思维导图大纲，或用默认的中心主题".to_string();
            self.mindmap_dialog.focus_text = true;
            return;
        }
        // 允许从别处粘来完整 Mermaid 源码：去掉重复的 `mindmap` 头行即可。
        if body
            .lines()
            .next()
            .is_some_and(|l| l.trim().eq_ignore_ascii_case("mindmap"))
        {
            body = body
                .lines()
                .skip(1)
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_string();
        }
        if self.mindmap_dialog.editing_line.is_some() {
            self.mindmap_commit_edit();
            body = self.mindmap_dialog.text.trim().to_string();
        }
        // 写入文档前不保留临时拖动坐标，保证下次打开是干净的自动布局。
        self.mindmap_dialog.style.clear_positions();
        let styled = crate::render::with_mind_style(&body, &self.mindmap_dialog.style);
        // 原生思维导图围栏，不再写成 Mermaid。
        let source = format!("```mindmap\n{styled}\n```");
        if let Some(idx) = self.mindmap_dialog.target_block {
            if matches!(
                self.doc.blocks.get(idx),
                Some(crate::ast::Block::Diagram { .. })
            ) {
                self.doc.record();
                self.doc.edit_block(idx, &source);
                self.editor.active = idx;
                self.on_changed();
                self.status = "思维导图已更新".to_string();
            } else {
                self.status = "原思维导图块已经不在了，改为插入新的一块".to_string();
                editor::insert_rendered_block(&mut self.doc, &mut self.editor, &source);
                self.on_changed();
            }
        } else {
            editor::insert_rendered_block(&mut self.doc, &mut self.editor, &source);
            self.on_changed();
            self.status = "已插入思维导图：点这一块右上「编辑」可继续改".to_string();
        }
        self.mindmap_dialog.open = false;
        self.mindmap_dialog.detached = false;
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
            open_external_url(url);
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

/// 把外部链接交给系统默认浏览器打开。测试环境只记录不拉起浏览器，
/// 避免跑界面测试时真的弹出网页窗口。
pub(crate) fn open_external_url(url: &str) {
    if cfg!(test) {
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", url])
        .spawn();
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

/// 文档在块引用索引 / 弹窗左侧列表里的显示名：优先文件名，其次首个标题，
/// 都没有时退回「未命名文档」。
fn embed_doc_name(doc: &Document, _seq: usize) -> String {
    if let Some(p) = &doc.path
        && let Some(stem) = p.file_stem()
    {
        let s = stem.to_string_lossy().trim().to_string();
        if !s.is_empty() {
            return s;
        }
    }
    if let Some((_, title)) = doc.blocks.iter().find_map(|b| b.heading()) {
        let t = title.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    "未命名文档".to_string()
}

fn embed_updated_label(path: Option<&Path>) -> String {
    let Some(path) = path else {
        return "刚刚更新".to_string();
    };
    let Ok(meta) = std::fs::metadata(path) else {
        return "刚刚更新".to_string();
    };
    let Ok(modified) = meta.modified() else {
        return "刚刚更新".to_string();
    };
    let Ok(age) = SystemTime::now().duration_since(modified) else {
        return "刚刚更新".to_string();
    };
    let secs = age.as_secs();
    if secs < 60 {
        "刚刚更新".to_string()
    } else if secs < 3600 {
        format!("{} 分钟前更新", secs / 60)
    } else if secs < 86400 {
        format!("{} 小时前更新", secs / 3600)
    } else {
        format!("{} 天前更新", secs / 86400)
    }
}

impl MarkdApp {
    fn embed_signature(&self) -> Vec<(u64, u64, Option<PathBuf>)> {
        let mut sig: Vec<(u64, u64, Option<PathBuf>)> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if i == self.active {
                    (t.uid, self.doc.rev, self.doc.path.clone())
                } else {
                    let rev = t.state.as_ref().map(|s| s.doc.rev).unwrap_or(0);
                    (t.uid, rev, t.path.clone())
                }
            })
            .collect();
        sig.push((u64::MAX, 0, self.root.clone()));
        sig
    }

    /// 当前文档切换后复位索引：先把签名记成当前状态避免每帧重试，
    /// 只有文档里真的出现块引用（或块引用弹窗开着）才在下一帧重建。
    pub(super) fn reset_embed_index_for_active_doc(&mut self) {
        self.embed_index = std::sync::Arc::new(crate::embed::EmbedIndex::default());
        self.embed_index_sig = self.embed_signature();
        let has_refs = self.doc.blocks.iter().any(|b| b.source().contains("[["));
        self.embed_index_dirty = has_refs || self.embed_dialog.open;
        self.embed_index_at = std::time::Instant::now();
    }

    /// 重建全库块引用索引（当前文档 + 其它已打开标签 + 工作区 Markdown 文件）。
    pub(super) fn refresh_embed_index(&mut self) {
        let mut docs: Vec<crate::embed::EmbedDocEntry> = Vec::new();
        let active_name = embed_doc_name(
            &self.doc,
            self.tabs.get(self.active).map(|t| t.seq).unwrap_or(1),
        );
        docs.push(crate::embed::extract_from_document(
            &self.doc,
            &active_name,
            embed_updated_label(self.doc.path.as_deref()),
        ));
        let mut open_paths: HashSet<PathBuf> = HashSet::new();
        if let Some(p) = &self.doc.path {
            open_paths.insert(p.clone());
        }
        for (i, t) in self.tabs.iter().enumerate() {
            if i == self.active {
                continue;
            }
            if let Some(st) = &t.state {
                let name = embed_doc_name(&st.doc, t.seq);
                docs.push(crate::embed::extract_from_document(
                    &st.doc,
                    &name,
                    embed_updated_label(st.doc.path.as_deref()),
                ));
                if let Some(p) = &st.doc.path {
                    open_paths.insert(p.clone());
                }
            } else if let Some(p) = &t.path {
                // 活动页 state 为 None；此处不会命中活动页（上面已跳过）。
                open_paths.insert(p.clone());
            }
        }
        if let Some(root) = self.root.clone() {
            let mut files: Vec<PathBuf> = workspace::collect_markdown(&root)
                .into_iter()
                .filter(|p| !open_paths.contains(p))
                .collect();
            files.sort();
            for p in files.into_iter().take(80) {
                let Ok(text) = workspace::read(&p) else {
                    continue;
                };
                let name = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "未命名文档".to_string());
                docs.push(crate::embed::extract_from_text(
                    &name,
                    Some(p.clone()),
                    &text,
                    embed_updated_label(Some(&p)),
                ));
            }
        }
        // 重名文档追加序号，保证语法里的文档名能唯一映射到条目。
        let mut seen: HashMap<String, usize> = HashMap::new();
        for d in &mut docs {
            let base = d.name.clone();
            let n = seen.entry(base.clone()).or_insert(0);
            *n += 1;
            if *n > 1 {
                d.name = format!("{base} ({n})");
            }
        }
        self.embed_index = std::sync::Arc::new(crate::embed::build_index(docs));
        self.embed_index_sig = self.embed_signature();
        self.embed_index_dirty = false;
        self.embed_index_at = std::time::Instant::now();
    }

    /// 每帧渲染前调用：按需刷新索引并把 `Arc<EmbedIndex>` 注入 egui 临时数据，
    /// 渲染层绘制块引用卡片时从这里读取目标块内容。
    pub(super) fn sync_embed_index(&mut self, ctx: &egui::Context) {
        let sig = self.embed_signature();
        let any_refs = self.embed_index.reference_count() > 0;
        let active_typing_embed = self
            .doc
            .blocks
            .get(self.editor.active)
            .is_some_and(|b| b.source().contains("[["));
        let sig_changed = sig != self.embed_index_sig;
        let due = self.embed_index_dirty
            || self.embed_index_sig.is_empty()
            || (sig_changed && (any_refs || active_typing_embed || self.embed_dialog.open));
        if due {
            // 连续输入时把重建压到 250ms 一次，避免每个按键都全库扫描。
            let now = std::time::Instant::now();
            if self.embed_index_dirty || now.duration_since(self.embed_index_at).as_millis() >= 250
            {
                self.refresh_embed_index();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(260));
            }
        }
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(crate::embed::INDEX_CACHE_KEY),
                std::sync::Arc::clone(&self.embed_index),
            );
        });
    }

    /// 打开「插入块嵌入」弹窗（工具条插入页「块嵌入」按钮）。
    pub(super) fn open_embed_dialog(&mut self) {
        self.embed_dialog = EmbedDialog {
            open: true,
            block_ref: false,
            doc: 0,
            filter: EmbedFilter::All,
            query: String::new(),
            selected: String::new(),
            focus_search: true,
        };
        self.embed_index_dirty = true;
        self.refresh_embed_index();
    }

    /// 打开「插入块引用」弹窗（工具条插入页「块引用」按钮）。
    pub(super) fn open_block_ref_dialog(&mut self) {
        self.embed_dialog = EmbedDialog {
            open: true,
            block_ref: true,
            doc: 0,
            filter: EmbedFilter::All,
            query: String::new(),
            selected: String::new(),
            focus_search: true,
        };
        self.embed_index_dirty = true;
        self.refresh_embed_index();
    }

    /// 把一条 `![[文档#目标]]` 作为渲染态卡片插到活动块后面；
    /// 活动块本来是空段落时直接替换它（对齐参考页行为，不留下多余空行）。
    pub(super) fn insert_embed_syntax(&mut self, syntax: &str) {
        if self.readonly_blocks_edit() {
            return;
        }
        let trimmed = syntax.trim();
        if crate::embed::parse_embed_syntax(trimmed).is_none() {
            self.status = "块引用语法无效：需要 ![[文档名#^块ID]] 或 ![[文档名#标题]]".to_string();
            return;
        }
        let idx = self
            .editor
            .active
            .min(self.doc.blocks.len().saturating_sub(1));
        let active_empty = matches!(
            self.doc.blocks.get(idx),
            Some(crate::ast::Block::Paragraph { source, .. }) if source.as_str().trim().is_empty()
        );
        if active_empty {
            self.doc.record();
            self.doc.edit_block(idx, trimmed);
            self.doc.insert_block_after(idx, "");
            self.editor.note_block_inserted(idx + 1);
            self.editor.active = idx + 1;
            self.editor.enter_blanks.insert(idx + 1);
            self.editor.focus_req = Some(idx + 1);
            self.editor.scroll_req = Some(idx + 1);
            self.editor.scroll_top = false;
            self.editor.last_cursor = 0;
            self.editor.sel = None;
            self.editor.last_sel = None;
        } else {
            editor::insert_rendered_block(&mut self.doc, &mut self.editor, trimmed);
        }
        self.on_changed();
        self.embed_index_dirty = true;
        self.embed_dialog.open = false;
        self.status = format!("已插入块嵌入 {trimmed}");
    }

    /// 把一条 `[[文档#目标]]` 行内块引用插到光标处。
    pub(super) fn insert_block_ref_syntax(&mut self, syntax: &str) {
        if self.readonly_blocks_edit() {
            return;
        }
        let trimmed = syntax.trim();
        if crate::embed::parse_block_ref_syntax(trimmed).is_none() {
            self.status = "块引用语法无效：需要 [[文档名#^块ID]] 或 [[文档名#标题]]".to_string();
            return;
        }
        if !editor::insert_inline_tag(&mut self.doc, &mut self.editor, trimmed) {
            self.status = "当前位置无法插入块引用，请把光标放到段落或标题中".to_string();
            return;
        }
        self.on_changed();
        self.embed_index_dirty = true;
        self.embed_dialog.open = false;
        self.status = format!("已插入块引用 {trimmed}");
    }

    /// 弹窗每帧绘制入口（在 `windows()` 里调用）。
    pub(super) fn embed_dialog_modal(&mut self, ctx: &egui::Context) {
        if !self.embed_dialog.open {
            return;
        }
        if self.embed_index_dirty {
            self.refresh_embed_index();
        }
        let action = crate::app::dialogs::embed_dialog::show(
            ctx,
            &self.theme,
            &self.embed_index,
            self.embed_dialog.open,
            &mut self.embed_dialog,
        );
        match action {
            crate::app::dialogs::embed_dialog::EmbedDialogAction::None => {}
            crate::app::dialogs::embed_dialog::EmbedDialogAction::Close => {
                self.embed_dialog.open = false;
            }
            crate::app::dialogs::embed_dialog::EmbedDialogAction::Copy(syntax) => {
                ctx.copy_text(syntax.clone());
                self.status = format!("已复制块引用语法 {syntax}");
            }
            crate::app::dialogs::embed_dialog::EmbedDialogAction::Confirm(syntax) => {
                if self.embed_dialog.block_ref {
                    self.insert_block_ref_syntax(&syntax);
                } else {
                    self.insert_embed_syntax(&syntax);
                }
            }
        }
    }

    /// 卡片右上角删除：整块移除（单块文档留空段落）。
    pub(super) fn remove_embed_block(&mut self, idx: usize) {
        if self.readonly_blocks_edit() {
            return;
        }
        if idx >= self.doc.blocks.len() {
            return;
        }
        self.doc.record();
        if self.doc.blocks.len() > 1 {
            self.doc.remove_block(idx);
            self.editor.note_block_removed(idx);
        } else {
            self.doc.edit_block(idx, "");
        }
        let n = self.doc.blocks.len();
        self.editor.active = self.editor.active.min(n.saturating_sub(1));
        self.on_changed();
        self.embed_index_dirty = true;
        self.status = "已移除块引用".to_string();
    }

    /// 卡片「查看来源」：在当前文档 / 其它标签 / 工作区文件里定位源块并跳转。
    pub(super) fn jump_to_embed_source(&mut self, syntax: &str) {
        let Some(r) = crate::embed::parse_embed_syntax(syntax)
            .or_else(|| crate::embed::parse_block_ref_syntax(syntax))
        else {
            return;
        };
        if self.embed_index.docs.is_empty() || self.embed_index_dirty {
            self.refresh_embed_index();
        }
        let key = format!("{}#{}", r.doc, r.target);
        let Some(&(di, block_idx)) = self.embed_index.locations.get(&key) else {
            self.status = format!(
                "找不到引用来源：{}（文档或块可能已改名 / 未在工作区）",
                r.target
            );
            return;
        };
        let Some(target_doc) = self.embed_index.docs.get(di).cloned() else {
            return;
        };
        let active_name = embed_doc_name(
            &self.doc,
            self.tabs.get(self.active).map(|t| t.seq).unwrap_or(1),
        );
        let is_current = target_doc.name == active_name
            && (target_doc.path == self.doc.path
                || target_doc.path.is_none() && self.doc.path.is_none());
        let find_block = |doc: &Document| -> usize {
            if let Some(id) = r.block_id() {
                doc.block_ids
                    .iter()
                    .position(|x| x == id)
                    .unwrap_or(block_idx)
            } else {
                doc.blocks
                    .iter()
                    .position(|b| {
                        matches!(b, crate::ast::Block::Heading { .. })
                            && b.plain().trim() == r.target
                    })
                    .unwrap_or(block_idx)
            }
        };
        if is_current {
            let bi = find_block(&self.doc);
            self.home = false;
            self.jump_to_block(bi);
            self.status = format!("已定位来源块 {}#{}", r.doc, r.target);
            return;
        }
        // 其它已打开的未命名标签：按文档名匹配切过去。
        if target_doc.path.is_none() {
            let target_name = target_doc.name.clone();
            if let Some((ti, _)) = self.tabs.iter().enumerate().find(|(i, t)| {
                *i != self.active
                    && t.state
                        .as_ref()
                        .is_some_and(|s| embed_doc_name(&s.doc, t.seq) == target_name)
            }) {
                self.switch_tab(ti);
                let bi = find_block(&self.doc);
                self.jump_to_block(bi);
                self.status = format!("已定位来源块 {}#{}", r.doc, r.target);
            }
            return;
        }
        // 有路径的文档：open_file 会复用已打开标签页或从磁盘打开新标签。
        if let Some(path) = target_doc.path.clone() {
            self.open_file(path);
            let bi = find_block(&self.doc);
            self.jump_to_block(bi);
            self.status = format!("已定位来源块 {}#{}", r.doc, r.target);
        }
    }
}
