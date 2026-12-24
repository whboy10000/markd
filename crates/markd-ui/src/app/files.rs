//! 文件树与文件系统操作（新建、重命名、删除、粘贴、图片插入）。

use super::*;

/// 右键上传的图片来源：本地文件，或需要重新下载的云端图片。
pub(super) enum ImageUploadSource {
    Local { path: PathBuf, name: String },
    Remote { name: String },
}

impl MarkdApp {
    /// 把文件记进「最近打开」：最新在前、去重、最多 10 条。
    pub(super) fn push_recent(&mut self, path: &Path) {
        let s = path.to_string_lossy().to_string();
        self.config.recent.retain(|x| x != &s);
        self.config.recent.insert(0, s);
        self.config.recent.truncate(10);
        self.config.save();
    }

    /// 插入磁盘上的图片：按设置复制到文档旁的资源目录（默认 imgs/），
    /// 再在光标所在块之后插入 Markdown 图片链接。
    ///
    /// 显式指定模式插入磁盘图片：工具条的「本地图片」「云端图片」各传各的档位，
    /// 不被全局默认模式盖掉。
    pub(super) fn insert_image_path_with_mode(
        &mut self,
        src: &Path,
        ctx: &egui::Context,
        mode: crate::workspace::ImageInsertMode,
    ) {
        let (copy, assets, relative) = (
            self.config.insert_image_to_assets,
            self.config.image_assets_dir.clone(),
            self.config.image_relative,
        );
        match crate::image_insert::from_file(src, self.doc.path.as_deref(), copy, &assets, relative)
        {
            Ok(img) => {
                editor::insert_rendered_block(&mut self.doc, &mut self.editor, &img.markdown);
                self.on_changed();
                self.status = format!("已插入图片：{}", src.display());
                self.maybe_upload_image(&img, ctx, mode);
            }
            Err(e) => self.status = format!("插入图片失败：{e}"),
        }
    }

    /// 插入剪贴板图片：保存为 PNG 到文档旁的资源目录，再插入 Markdown 链接。
    pub(super) fn insert_clipboard_image(&mut self, img: &egui::ColorImage, ctx: &egui::Context) {
        let (assets, relative) = (
            self.config.image_assets_dir.clone(),
            self.config.image_relative,
        );
        match crate::image_insert::from_clipboard(
            img.size,
            &img.pixels,
            self.doc.path.as_deref(),
            &assets,
            relative,
        ) {
            Ok(img) => {
                editor::insert_rendered_block(&mut self.doc, &mut self.editor, &img.markdown);
                self.on_changed();
                self.status = "已插入剪贴板图片".to_string();
                self.maybe_upload_image(&img, ctx, self.config.effective_image_mode());
            }
            Err(e) => self.status = format!("插入剪贴板图片失败：{e}"),
        }
    }

    /// 直接 Ctrl+V 粘贴剪贴板图片：立刻把 `images/image-*.png` 的 Markdown 插入文档，
    /// 由后台线程创建 `images/` 并编码写盘。渲染层从 images 目录加载这份副本；
    /// 若文档目录不可写，后台自动回退到 `~/.markd/assets/images/` 并替换为绝对链接。
    pub(super) fn insert_clipboard_image_async(
        &mut self,
        img: &egui::ColorImage,
        ctx: &egui::Context,
    ) {
        let job = match crate::image_insert::prepare_clipboard_image(
            img.size,
            &img.pixels,
            self.doc.path.as_deref(),
            crate::image_insert::CLIPBOARD_ASSETS_DIR,
            true,
        ) {
            Ok(job) => job,
            Err(e) => {
                self.status = format!("插入剪贴板图片失败：{e}");
                return;
            }
        };
        let old_url = job.image.url.clone();
        let link = old_url.clone();
        let markdown = job.image.markdown.clone();
        editor::insert_rendered_block(&mut self.doc, &mut self.editor, &markdown);
        self.on_changed();
        self.status = format!("已插入剪贴板图片：{link}（正在保存到 images/…）");

        let (tx, rx) = std::sync::mpsc::channel();
        let tab_uid = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
        let mode = self.config.effective_image_mode();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let result = crate::image_insert::finish_clipboard_image(job)
                .map_err(|e| e.to_string());
            let _ = tx.send(result);
            ctx2.request_repaint();
        });
        self.clipboard_image_saves.push(ClipboardImageSave {
            tab_uid,
            old_url,
            mode,
            rx,
        });
    }

    /// 每帧收一下直接粘贴图片的后台落盘结果：通常只是通知重绘让纹理从 images/ 重新加载；
    /// 若发生只读回退，则把文档里的相对链接替换成后台实际写入的绝对路径。
    pub(super) fn poll_clipboard_image_saves(&mut self, ctx: &egui::Context) {
        if self.clipboard_image_saves.is_empty() {
            return;
        }
        let mut done = Vec::new();
        self.clipboard_image_saves.retain(|job| match job.rx.try_recv() {
            Ok(result) => {
                done.push((
                    job.tab_uid,
                    job.old_url.clone(),
                    job.mode,
                    result,
                ));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(16));
                true
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
        });
        let active_uid = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
        for (tab_uid, old_url, mode, result) in done {
            match result {
                Ok(img) => {
                    if active_uid == tab_uid && img.url != old_url {
                        if editor::replace_image_url(&mut self.doc, &old_url, &img.url) {
                            self.on_changed();
                        }
                    }
                    let shown = img
                        .path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| img.url.clone());
                    self.status = format!("已保存剪贴板图片：{shown}");
                    self.maybe_upload_image(&img, ctx, mode);
                    ctx.request_repaint();
                }
                Err(e) => {
                    self.status = format!("保存剪贴板图片失败：{e}");
                    self.notify(ctx, format!("保存剪贴板图片失败：{e}"));
                }
            }
        }
    }

    /// 弹窗里的「选择本地文件…」：只把路径填回地址框，不直接落文档——
    /// 显示名可能还想改，而且用户选完也可能改主意。
    pub(super) fn pick_attachment_file(&mut self) {
        let base = crate::image_insert::doc_dir(self.doc.path.as_deref());
        let mut dialog = rfd::FileDialog::new()
            .set_title("选择要插入的文件")
            .add_filter(
                "常见文档",
                &[
                    "pdf", "doc", "docx", "xls", "xlsx", "csv", "ppt", "pptx", "epub", "mobi",
                    "zip", "rar", "7z", "txt", "json", "mp3", "mp4",
                ],
            )
            .add_filter("所有文件", &["*"]);
        if base.is_dir() {
            dialog = dialog.set_directory(&base);
        }
        match dialog.pick_file() {
            Some(p) => {
                self.attachment_dialog.url = p.to_string_lossy().to_string();
                self.attachment_dialog.focus_url = false;
                self.status = format!("已选择 {}，点「插入」写进文档", p.display());
            }
            None => self.status = "已取消选择文件".to_string(),
        }
    }

    /// 点附件卡片：本机有的直接交给系统程序打开；远程的先下到 `~/.markd/attachments`
    /// 再打开。文档里的相对路径和绝对路径都先按文档目录解析。
    pub(super) fn preview_attachment(&mut self, url: &str, ctx: &egui::Context) {
        let base = self.doc.path.as_ref().and_then(|p| p.parent());
        let local = crate::attachment::local_path(base, url);
        if let Some(p) = local.as_ref().filter(|p| p.is_file()) {
            self.open_attachment_file(p);
            return;
        }
        if !crate::image_host::is_remote(url) {
            self.status = format!(
                "找不到本地文件：{}",
                local
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| url.to_string())
            );
            return;
        }
        let cached = crate::attachment::cached_path(url);
        if cached.is_file() {
            self.open_attachment_file(&cached);
            return;
        }
        if self.images.is_downloading(url) {
            self.status = "这个附件正在下载，稍等片刻".to_string();
            return;
        }
        self.spawn_attachment_download(url, ctx);
    }

    /// 把本机文件交给系统默认程序（PDF → 预览，Office 文档 → 对应套件）。
    fn open_attachment_file(&mut self, path: &Path) {
        match super::tabs::open_with_default_app(path) {
            Ok(()) => self.status = format!("已用系统默认程序打开 {}", path.display()),
            Err(e) => self.status = format!("打开附件失败: {e}"),
        }
    }

    /// 起一个后台下载线程：下完由 [`Self::poll_file_downloads`] 收尾并打开。
    /// 附件动辄几十 MB，同步下载等于把界面冻住。
    fn spawn_attachment_download(&mut self, url: &str, ctx: &egui::Context) {
        let url = url.to_string();
        let dest = crate::attachment::cached_path(&url);
        let Some(dir) = dest.parent().map(|p| p.to_path_buf()) else {
            self.status = format!("附件地址里没有文件名：{url}");
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.file_downloads.push((url.clone(), rx));
        self.images.begin_download(&url);
        self.status = format!("正在下载附件 {}…", crate::attachment::name_of(&url));
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let result = std::fs::create_dir_all(&dir)
                .map_err(|e| format!("创建下载目录失败：{e}"))
                .and_then(|()| {
                    crate::attachment::download(&url, &dest)
                        .map(|_| dest.clone())
                        .map_err(|e| e.to_string())
                });
            let _ = tx.send(result);
            ctx2.request_repaint();
        });
    }

    /// 每帧收后台下载结果。成败都要摘掉「下载中」标记，卡片才会把按钮变回「打开」；
    /// 线程意外断开（下载函数 panic）也要摘，否则那一栏永远挂着。
    pub(super) fn poll_file_downloads(&mut self, ctx: &egui::Context) {
        if self.file_downloads.is_empty() {
            return;
        }
        let mut done = Vec::new();
        self.file_downloads.retain(|(url, rx)| match rx.try_recv() {
            Ok(r) => {
                done.push((url.clone(), r));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
                true
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                done.push((url.clone(), Err("下载线程意外结束".to_string())));
                false
            }
        });
        for (url, result) in done {
            self.images.end_download(&url);
            match result {
                // 用户点卡片就是要看这个文件：下完顺手打开，不用再点第二次。
                Ok(path) => match super::tabs::open_with_default_app(&path) {
                    Ok(()) => self.notify(ctx, format!("附件已下载并打开：{}", path.display())),
                    Err(e) => self.notify(
                        ctx,
                        format!("附件已下载到 {}，打开失败：{e}", path.display()),
                    ),
                },
                Err(e) => self.notify(ctx, format!("附件下载失败：{e}")),
            }
        }
    }

    /// 「云端模式 / 两者共存」时，把刚插入的图片交给后台线程上传。
    /// 上传在后台进行，UI 不卡顿；完成后由 [`Self::poll_image_uploads`] 替换链接。
    /// 「本地模式」不上传；没选平台时给出提示并保留刚写好的本地链接。
    fn maybe_upload_image(
        &mut self,
        img: &crate::image_insert::InsertedImage,
        ctx: &egui::Context,
        mode: crate::workspace::ImageInsertMode,
    ) {
        if !mode.uploads() {
            return;
        }
        // 显式选了「云端图片」却没配图床：图片照常插入，但写本地链接，
        // 并把「需要配置云端」说清楚，别让用户以为已经上传成功。
        if !self.config.image_host.is_enabled() {
            let msg = if mode == crate::workspace::ImageInsertMode::Cloud {
                "未配置图床平台：已按本地图片插入（文档写本地链接）。到「设置 → 图像 → 平台」配置云端后，才能上传云端链接。"
            } else {
                "云端/共存模式：还没选图床平台，图片已保留本地链接（设置 → 图像 → 平台）"
            };
            self.notify(ctx, msg.to_string());
            return;
        }
        let Some(cfg) = self.image_host_for_upload(ctx) else {
            return;
        };
        let Some(path) = img.path.clone() else {
            return;
        };
        // 决定要在这里固定：上传期间用户改了设置，也不该改变这次插入的结果。
        let replace =
            mode != crate::workspace::ImageInsertMode::Both || !self.config.image_both_keep_local;
        self.spawn_upload(cfg, img.url.clone(), img.alt.clone(), path, replace, ctx);
    }

    /// 三种上传入口共用的配置校验：没选平台 / 配置不全时只提示，不启动线程。
    pub(super) fn image_host_for_upload(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<crate::image_host::ImageHostConfig> {
        if !self.config.image_host.is_enabled() {
            self.notify(
                ctx,
                "请先在「设置 → 图像 → 平台」里选一个图床平台（图片已保留原链接）".to_string(),
            );
            return None;
        }
        let cfg = crate::image_host::ImageHostConfig::from_config(&self.config);
        if let Err(e) = cfg.validate() {
            self.notify(
                ctx,
                format!("图床配置不完整：{e}（图片已保留原链接，未上传）"),
            );
            return None;
        }
        Some(cfg)
    }

    /// 解析右键图片的实际来源，顺便把「本地文件不存在」挡在起线程之前。
    pub(super) fn image_upload_source(&self, url: &str) -> Result<ImageUploadSource, String> {
        if crate::image_host::is_remote(url) {
            return Ok(ImageUploadSource::Remote {
                name: crate::image_host::name_from_url(url),
            });
        }
        let base = self.doc.path.as_deref().and_then(|p| p.parent());
        let path = crate::attachment::local_path(base, url)
            .filter(|p| p.is_file())
            .ok_or_else(|| format!("找不到本地图片：{url}（请检查文档旁的资源目录）"))?;
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "image.png".to_string());
        Ok(ImageUploadSource::Local { path, name })
    }

    /// 图片右键菜单「上传到云端 / 上传覆盖」：
    /// 本地图片读磁盘文件；云端图片重新下载字节后上传，成功后把文档里的旧链接换成新链接。
    pub(super) fn reupload_image(&mut self, url: &str, ctx: &egui::Context) {
        let Some(cfg) = self.image_host_for_upload(ctx) else {
            return;
        };
        let old_url = url.to_string();
        let source = match self.image_upload_source(&old_url) {
            Ok(s) => s,
            Err(e) => {
                self.notify(ctx, e);
                return;
            }
        };
        match source {
            ImageUploadSource::Local { path, name } => {
                self.status = format!("正在上传图片到图床：{name}…");
                self.spawn_upload(cfg, old_url, name, path, true, ctx);
            }
            ImageUploadSource::Remote { name } => {
                self.status = format!("正在重新上传图片到图床：{name}…");
                self.spawn_remote_reupload(cfg, old_url, name, ctx);
            }
        }
    }

    /// 云端图片「上传覆盖」：下载当前 URL 的内容，交给图床重新上传。
    /// 下载与上传都在后台线程，结果走 `poll_image_uploads` 统一替换链接。
    fn spawn_remote_reupload(
        &mut self,
        cfg: crate::image_host::ImageHostConfig,
        old_url: String,
        name: String,
        ctx: &egui::Context,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.image_uploads.push(rx);
        let tab_uid = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let result = crate::image_host::fetch_remote_bytes(&old_url)
                .and_then(|bytes| crate::image_host::upload(&cfg, &name, &bytes));
            let _ = tx.send(ImageUpload {
                tab_uid,
                old_url,
                name,
                replace: true,
                result,
            });
            ctx2.request_repaint();
        });
    }

    /// 一键把当前文档里所有本地图片上传到图床，并把文档里的链接换成云端 URL。
    /// 这是显式的一次性转换操作：即使全局是「本地模式」也照做，
    /// 因为用户就是想把这篇 MD 变成可单独分享、图片仍可见的版本。
    pub(super) fn upload_local_images(&mut self, ctx: &egui::Context) {
        let Some(cfg) = self.image_host_for_upload(ctx) else {
            return;
        };
        let base = self.doc.path.as_deref().and_then(|p| p.parent());
        let mut urls: Vec<String> = Vec::new();
        for b in &self.doc.blocks {
            for inl in crate::document::block_inlines(b) {
                collect_image_urls(inl, &mut urls);
            }
        }
        urls.sort();
        urls.dedup();
        let mut jobs: Vec<(String, PathBuf)> = Vec::new();
        for url in urls {
            if crate::image_host::is_remote(&url) {
                continue;
            }
            if let Some(p) = crate::attachment::local_path(base, &url)
                && p.is_file()
            {
                jobs.push((url, p));
            }
        }
        if jobs.is_empty() {
            self.notify(ctx, "当前文档没有需要上传的本地图片".to_string());
            return;
        }
        let n = jobs.len();
        // 批量上传在同一个后台线程里顺序执行，并留一点间隔：
        // 图床 API 有频率限制，一次并发几十个请求容易被拒绝。
        let jobs: Vec<(String, String, PathBuf)> = jobs
            .into_iter()
            .map(|(url, path)| {
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "image".to_string());
                (url, name, path)
            })
            .collect();
        self.spawn_bulk_upload(cfg, jobs, ctx);
        self.status = format!("正在一键上传 {n} 张本地图片到图床，完成后替换文档链接…");
    }

    fn spawn_bulk_upload(
        &mut self,
        cfg: crate::image_host::ImageHostConfig,
        jobs: Vec<(String, String, PathBuf)>,
        ctx: &egui::Context,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.image_uploads.push(rx);
        let tab_uid = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            for (old_url, name, path) in jobs {
                let result = std::fs::read(&path)
                    .map_err(|e| format!("读取图片失败：{e}"))
                    .and_then(|bytes| {
                        crate::image_host::upload(&cfg, &path.to_string_lossy(), &bytes)
                    });
                let _ = tx.send(ImageUpload {
                    tab_uid,
                    old_url,
                    name,
                    replace: true,
                    result,
                });
                ctx2.request_repaint();
                // 留一点间隔，避免触发图床的频率限制。
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        });
    }

    fn spawn_upload(
        &mut self,
        cfg: crate::image_host::ImageHostConfig,
        old_url: String,
        name: String,
        path: PathBuf,
        replace: bool,
        ctx: &egui::Context,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.image_uploads.push(rx);
        let tab_uid = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let result = std::fs::read(&path)
                .map_err(|e| format!("读取图片失败：{e}"))
                .and_then(|bytes| crate::image_host::upload(&cfg, &path.to_string_lossy(), &bytes));
            let _ = tx.send(ImageUpload {
                tab_uid,
                old_url,
                name,
                replace,
                result,
            });
            ctx2.request_repaint();
        });
    }

    /// 每帧收一下后台上传结果：按发起时固定的 `replace` 决定要不要换链接。
    pub(super) fn poll_image_uploads(&mut self, ctx: &egui::Context) {
        if self.image_uploads.is_empty() {
            return;
        }
        let mut done = Vec::new();
        self.image_uploads.retain(|rx| match rx.try_recv() {
            Ok(u) => {
                done.push(u);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
                true
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
        });
        for u in done {
            let active_uid = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
            match u.result {
                Ok(url) => {
                    if !u.replace {
                        // 「两者共存 + 保留本地链接」：云端地址只提示，不写进文档。
                        self.notify(ctx, format!("图片已上传到图床：{url}（文档保留本地链接）"));
                    } else if active_uid != u.tab_uid {
                        // 上传期间切到了别的标签：不擅自改当前文档，把地址提示出来。
                        self.notify(ctx, format!("图片已上传：{url}"));
                    } else if editor::replace_image_url(&mut self.doc, &u.old_url, &url) {
                        self.on_changed();
                        self.notify(ctx, format!("已上传到图床：{}", u.name));
                    } else {
                        // 上传期间链接被手动改掉：把地址告诉用户，不强行覆盖。
                        self.notify(ctx, format!("图片已上传：{url}"));
                    }
                }
                Err(e) => self.notify(ctx, format!("图片上传失败：{e}（已保留本地图片）")),
            }
        }
    }

    pub(super) fn refresh_tree(&mut self) {
        if let Some(r) = &self.root {
            self.tree = workspace::scan_tree(r, &self.expanded);
        } else {
            self.tree.clear();
        }
        if let Some(r) = self.home_tree_root.clone() {
            self.home_tree = workspace::scan_explorer_tree(&r, &self.expanded);
        } else if let Some(r) = &self.root {
            self.home_tree = workspace::scan_explorer_tree(r, &self.expanded);
        } else {
            self.home_tree.clear();
        }
        // 链接图按需生成（打开关系图时），这里不再同步扫盘。
        self.link_docs.clear();
    }

    // ---------------- 文件树右键菜单的文件操作 ----------------

    /// 复制文件路径（绝对或相对工作区根）。
    pub(super) fn copy_file_path(&mut self, p: &Path, relative: bool, ctx: &egui::Context) {
        let text = if relative {
            self.root
                .as_ref()
                .and_then(|r| p.strip_prefix(r).ok())
                .map(|s| s.display().to_string())
                .unwrap_or_else(|| p.display().to_string())
        } else {
            p.display().to_string()
        };
        ctx.copy_text(text.clone());
        self.notify(ctx, format!("已复制：{text}"));
    }

    /// 在系统文件管理器中定位文件（Finder / 资源管理器）。
    pub(super) fn reveal_in_system(&self, p: &Path) {
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg("-R").arg(p).spawn();
        }
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer")
                .arg(format!("/select,{}", p.display()))
                .spawn();
        }
        #[cfg(target_os = "linux")]
        {
            let dir = p.parent().unwrap_or(p);
            let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
        }
    }

    /// 关闭所有指向该路径的标签（从后往前，避免下标漂移）。
    pub(super) fn close_tabs_with_path(&mut self, p: &Path) {
        for i in (0..self.tabs.len()).rev() {
            if self.tabs[i].path.as_deref() == Some(p) {
                self.close_tab(i);
            }
        }
    }

    pub(super) fn fs_delete(&mut self, p: &Path) {
        let result = if p.is_dir() {
            std::fs::remove_dir_all(p)
        } else {
            std::fs::remove_file(p)
        };
        match result {
            Ok(_) => {
                self.close_tabs_with_path(p);
                self.file_clipboard = None;
                self.refresh_tree();
                self.status = format!("已删除 {}", p.display());
            }
            Err(e) => self.status = format!("删除失败：{e}"),
        }
    }

    pub(super) fn fs_rename(&mut self, p: &Path, new_name: &str) {
        let name = new_name.trim();
        if name.is_empty() {
            return;
        }
        let Some(parent) = p.parent() else {
            return;
        };
        let target = parent.join(name);
        if target.exists() {
            self.status = format!("已存在同名文件：{}", target.display());
            return;
        }
        if std::fs::rename(p, &target).is_err() {
            self.status = "重命名失败".to_string();
            return;
        }
        // 打开的标签与最近打开列表同步改路径
        for t in self.tabs.iter_mut() {
            if t.path.as_deref() == Some(p) {
                t.path = Some(target.clone());
            }
        }
        if self.doc.path.as_deref() == Some(p) {
            self.doc.path = Some(target.clone());
        }
        let old = p.display().to_string();
        let new = target.display().to_string();
        if let Some(r) = self.config.recent.iter_mut().find(|x| x.as_str() == old) {
            *r = new;
        }
        self.config.save();
        self.refresh_tree();
        self.status = format!("已重命名为 {}", name);
    }

    pub(super) fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            let to = dst.join(e.file_name());
            if e.file_type()?.is_dir() {
                Self::copy_dir_recursive(&e.path(), &to)?;
            } else {
                std::fs::copy(e.path(), to)?;
            }
        }
        Ok(())
    }

    /// 粘贴剪贴板里的文件/文件夹到目标目录；同名自动追加 (2) (3)…
    /// 剪切的文件若正被打开，标签路径同步改到新位置（内容不丢）。
    pub(super) fn fs_paste(&mut self, dest_dir: &Path) {
        let Some((src, cut)) = self.file_clipboard.take() else {
            return;
        };
        let Some(name) = src.file_name().map(|n| n.to_os_string()) else {
            return;
        };
        let mut dest = dest_dir.join(name);
        if dest.exists() {
            let stem = src
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let ext = src
                .extension()
                .map(|s| format!(".{}", s.to_string_lossy()))
                .unwrap_or_default();
            let mut n = 2;
            loop {
                dest = dest_dir.join(format!("{stem} ({n}){ext}"));
                if !dest.exists() {
                    break;
                }
                n += 1;
            }
        }
        let result = if src.is_dir() {
            Self::copy_dir_recursive(&src, &dest)
        } else {
            std::fs::copy(&src, &dest).map(|_| ())
        };
        match result {
            Ok(_) => {
                if cut {
                    let _ = std::fs::remove_dir_all(&src).or_else(|_| std::fs::remove_file(&src));
                    for t in self.tabs.iter_mut() {
                        if t.path.as_deref() == Some(src.as_path()) {
                            t.path = Some(dest.clone());
                        }
                    }
                    if self.doc.path.as_deref() == Some(src.as_path()) {
                        self.doc.path = Some(dest.clone());
                    }
                }
                self.refresh_tree();
                self.status = format!("已粘贴到 {}", dest.display());
            }
            Err(e) => self.status = format!("粘贴失败：{e}"),
        }
    }

    /// 新建文件（并打开）/ 新建文件夹。
    pub(super) fn fs_new(&mut self, dir: &Path, is_dir: bool, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let target = dir.join(name);
        let result = if is_dir {
            std::fs::create_dir_all(&target)
        } else {
            std::fs::File::create(&target).map(|_| ())
        };
        match result {
            Ok(_) => {
                self.refresh_tree();
                self.status = format!("已创建 {}", target.display());
                if !is_dir {
                    self.open_file(target);
                }
            }
            Err(e) => self.status = format!("创建失败：{e}"),
        }
    }

    /// 后台线程构建双向链接关系图，算完回填并唤醒界面。
    pub(super) fn spawn_link_graph(&mut self, ctx: &egui::Context) {
        let Some(r) = self.root.clone() else {
            self.link_docs.clear();
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.link_rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let m = build_link_graph(Some(&r));
            let _ = tx.send(m);
            ctx.request_repaint();
        });
    }

    pub(super) fn files(&self) -> Vec<PathBuf> {
        self.root
            .as_ref()
            .map(|r| workspace::collect_markdown(r))
            .unwrap_or_default()
    }

    /// 快速打开：按面板里指定的目录扫描 MD 文件，用缓存避免每帧遍历磁盘。
    pub(super) fn quick_open_files(&mut self) -> Vec<PathBuf> {
        let dir = self.palette.dir.trim().to_string();
        if dir.is_empty() {
            return self.files();
        }
        let root = PathBuf::from(&dir);
        if !root.is_dir() {
            return Vec::new();
        }
        if dir != self.quick_cache_dir {
            self.quick_cache_dir = dir;
            self.quick_cache = workspace::collect_markdown(&root);
        }
        self.quick_cache.clone()
    }
}

/// 递归收集行内图片地址（图片可能嵌在加粗、链接等行内样式里）。
fn collect_image_urls(inl: &crate::ast::Inline, out: &mut Vec<String>) {
    use crate::ast::Inline;
    match inl {
        Inline::Image { url, .. } => out.push(url.clone()),
        Inline::Strong(v) | Inline::Emph(v) | Inline::Strike(v) | Inline::Highlight(v) => {
            for i in v {
                collect_image_urls(i, out);
            }
        }
        Inline::Underline { content, .. } => {
            for i in content {
                collect_image_urls(i, out);
            }
        }
        Inline::Link { label, .. } => {
            for i in label {
                collect_image_urls(i, out);
            }
        }
        _ => {}
    }
}
