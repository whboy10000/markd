//! 图片特色小工具：Base64 内联切换、外部链接健康检查。
//!
//! 所有重活（读文件 / 下载 / Base64 编解码 / HTTP HEAD）都在后台线程完成，
//! 主线程只负责把结果写回文档和更新状态。

use super::*;

/// 待转换为 Base64 的图片来源。
enum InlineSource {
    Local(PathBuf),
    Remote,
}

/// 一次 Base64 内联切换任务。
enum InlineImageTask {
    ToBase64 {
        old_url: String,
        source: InlineSource,
    },
    ToLocal {
        old_url: String,
        doc_path: Option<PathBuf>,
        assets: String,
        relative: bool,
    },
}

struct InlineImageResult {
    old_url: String,
    result: Result<String, String>,
    summary: String,
}

/// 一批 Base64 内联切换任务的状态（app 持有接收端逐帧回收结果）。
pub(super) struct ImageInlineJob {
    tab_uid: u64,
    total: usize,
    done: usize,
    failed: usize,
    first_error: Option<String>,
    rx: std::sync::mpsc::Receiver<InlineImageResult>,
}

impl MarkdApp {
    fn inline_source_for_url(&self, url: &str) -> Result<InlineSource, String> {
        if crate::image_host::is_remote(url) {
            return Ok(InlineSource::Remote);
        }
        let base = self.doc.path.as_deref().and_then(|p| p.parent());
        let path = crate::attachment::local_path(base, url)
            .filter(|p| p.is_file())
            .ok_or_else(|| format!("找不到本地图片：{url}"))?;
        Ok(InlineSource::Local(path))
    }

    /// 右键单图：本地 / 远程图 → Base64 内联；已经是 data URI 则还原成资源目录里的本地图片。
    pub(super) fn toggle_image_inline(
        &mut self,
        url: &str,
        ctx: &egui::Context,
    ) {
        let task = if crate::data_uri::is_data_image(url) {
            InlineImageTask::ToLocal {
                old_url: url.to_string(),
                doc_path: self.doc.path.clone(),
                assets: self.config.image_assets_dir.clone(),
                relative: self.config.image_relative,
            }
        } else {
            match self.inline_source_for_url(url) {
                Ok(source) => InlineImageTask::ToBase64 {
                    old_url: url.to_string(),
                    source,
                },
                Err(e) => {
                    self.notify(ctx, e);
                    return;
                }
            }
        };
        let msg = if crate::data_uri::is_data_image(url) {
            "正在把内联图片还原为本地文件…"
        } else {
            "正在把图片转为 Base64 内联…"
        };
        self.spawn_inline_tasks(vec![task], ctx);
        self.status = msg.to_string();
    }

    /// 工具条「Base64 内联」：整篇一键切换。
    /// 只要文档里还有非内联图片，就把所有图片转成 Base64；全部已是 Base64 时还原为本地文件。
    pub(super) fn toggle_all_images_inline(&mut self, ctx: &egui::Context) {
        let urls = document_image_urls(&self.doc);
        if urls.is_empty() {
            self.notify(ctx, "当前文档没有图片".to_string());
            return;
        }
        let all_inline = urls
            .iter()
            .all(|u| crate::data_uri::is_data_image(u));
        let mut tasks = Vec::new();
        for url in urls {
            if crate::data_uri::is_data_image(&url) {
                if all_inline {
                    tasks.push(InlineImageTask::ToLocal {
                        old_url: url,
                        doc_path: self.doc.path.clone(),
                        assets: self.config.image_assets_dir.clone(),
                        relative: self.config.image_relative,
                    });
                }
                continue;
            }
            match self.inline_source_for_url(&url) {
                Ok(source) => tasks.push(InlineImageTask::ToBase64 {
                    old_url: url,
                    source,
                }),
                Err(e) => {
                    self.notify(ctx, e);
                }
            }
        }
        if tasks.is_empty() {
            self.notify(ctx, "没有可切换的图片（内联图片仍在文档中）".to_string());
            return;
        }
        let n = tasks.len();
        self.spawn_inline_tasks(tasks, ctx);
        self.status = if all_inline {
            format!("正在后台把 {n} 张 Base64 图片还原为本地文件…")
        } else {
            format!("正在后台把 {n} 张图片转为 Base64 内联（单文件可离线分享）…")
        };
    }

    fn spawn_inline_tasks(&mut self, tasks: Vec<InlineImageTask>, ctx: &egui::Context) {
        let total = tasks.len();
        let (tx, rx) = std::sync::mpsc::channel();
        let tab_uid = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
        self.image_inline_jobs.push(ImageInlineJob {
            tab_uid,
            total,
            done: 0,
            failed: 0,
            first_error: None,
            rx,
        });
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            for task in tasks {
                let (old_url, result, summary) = match task {
                    InlineImageTask::ToBase64 { old_url, source } => {
                        let loaded = match source {
                            InlineSource::Local(path) => std::fs::read(&path).map_err(|e| {
                                format!("读取本地图片失败：{e}")
                            }).map(|bytes| {
                                let name = path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_else(|| "image.png".to_string());
                                (bytes, name)
                            }),
                            InlineSource::Remote => {
                                crate::image_host::fetch_remote_bytes(&old_url).map(|bytes| {
                                    let name = crate::image_host::name_from_url(&old_url);
                                    (bytes, name)
                                })
                            }
                        };
                        let (result, summary) = match loaded {
                            Ok((bytes, name)) if !bytes.is_empty() => {
                                let mime =
                                    crate::data_uri::mime_for_bytes_or_name(&bytes, &name);
                                let uri = crate::data_uri::encode_data_uri(mime, &bytes);
                                let summary = format!(
                                    "已转为 Base64 内联：{name}（{} → {}）",
                                    crate::optimize::human_size(bytes.len()),
                                    crate::optimize::human_size(uri.len())
                                );
                                (Ok(uri), summary)
                            }
                            Ok(_) => (Err("图片内容为空".to_string()), String::new()),
                            Err(e) => (Err(e), String::new()),
                        };
                        (old_url, result, summary)
                    }
                    InlineImageTask::ToLocal {
                        old_url,
                        doc_path,
                        assets,
                        relative,
                    } => {
                        let (result, summary) = match crate::data_uri::decode_data_uri(&old_url) {
                            Some(decoded) => {
                                let ext = crate::data_uri::ext_for_mime(&decoded.mime);
                                match crate::image_insert::from_bytes(
                                    &decoded.bytes,
                                    ext,
                                    doc_path.as_deref(),
                                    &assets,
                                    relative,
                                ) {
                                    Ok(img) => {
                                        let summary = format!("已还原为本地图片：{}", img.url);
                                        (Ok(img.url), summary)
                                    }
                                    Err(e) => {
                                        (Err(format!("还原图片失败：{e}")), String::new())
                                    }
                                }
                            }
                            None => {
                                (Err("Base64 内联图片无法解码".to_string()), String::new())
                            }
                        };
                        (old_url, result, summary)
                    }
                };
                let _ = tx.send(InlineImageResult {
                    old_url,
                    result,
                    summary,
                });
                ctx2.request_repaint();
            }
        });
    }

    pub(super) fn poll_image_inline_jobs(&mut self, ctx: &egui::Context) {
        if self.image_inline_jobs.is_empty() {
            return;
        }
        let mut results: Vec<(u64, InlineImageResult, usize)> = Vec::new();
        let mut finished: Vec<(u64, usize, usize, usize, Option<String>)> = Vec::new();
        let active_uid = self.tabs.get(self.active).map(|t| t.uid).unwrap_or(0);
        let mut i = 0usize;
        while i < self.image_inline_jobs.len() {
            let mut closed = false;
            loop {
                let msg = self.image_inline_jobs[i].rx.try_recv();
                match msg {
                    Ok(r) => {
                        let job = &mut self.image_inline_jobs[i];
                        job.done += 1;
                        if let Err(e) = &r.result {
                            job.failed += 1;
                            if job.first_error.is_none() {
                                job.first_error = Some(e.clone());
                            }
                        }
                        results.push((job.tab_uid, r, job.total));
                        if job.tab_uid != active_uid {
                            // 切到别的标签了：只确认后台跑完，不擅自改当前文档。
                            continue;
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        closed = true;
                        break;
                    }
                }
            }
            if closed {
                let job = self.image_inline_jobs.remove(i);
                finished.push((
                    job.tab_uid,
                    job.total,
                    job.done,
                    job.failed,
                    job.first_error,
                ));
            } else {
                i += 1;
            }
        }
        for (tab_uid, r, total) in results {
            if tab_uid != active_uid {
                continue;
            }
            match r.result {
                Ok(new_url) => {
                    if editor::replace_image_url(&mut self.doc, &r.old_url, &new_url) {
                        self.on_changed();
                        self.image_health.remove(&r.old_url);
                        self.status = r.summary;
                    } else {
                        self.status = format!(
                            "图片内联切换完成，但文档里已找不到原链接：{}",
                            r.old_url
                        );
                    }
                    ctx.request_repaint();
                }
                Err(e) => {
                    self.status = format!("图片内联切换失败：{e}");
                    if total == 1 {
                        self.notify(ctx, format!("图片内联切换失败：{e}"));
                    }
                }
            }
        }
        for (tab_uid, total, done, failed, first_error) in finished {
            if tab_uid != active_uid || total <= 1 {
                continue;
            }
            let mut msg = format!(
                "图片 Base64 内联切换完成：成功 {} 张，失败 {} 张",
                done.saturating_sub(failed),
                failed
            );
            if let Some(e) = first_error {
                msg.push_str(&format!("；首个错误：{e}"));
            }
            self.status = msg.clone();
            self.notify(ctx, msg);
        }
    }

    // ---------------- 外部图片链接健康检查 ----------------

    fn remote_image_urls(&self) -> Vec<String> {
        document_image_urls(&self.doc)
            .into_iter()
            .filter(|u| crate::image_host::is_remote(u))
            .collect()
    }

    /// 发布当前健康状态到 egui 数据，供渲染层画失效徽标。
    pub(super) fn publish_image_health(&self, ctx: &egui::Context) {
        crate::render::set_image_link_health(ctx, self.image_health.clone());
    }

    /// 手动检查当前文档里的全部外部图片链接（工具条「链接检查」/ 右键重新检测）。
    pub(super) fn check_image_links_now(&mut self, ctx: &egui::Context) {
        let remote = self.remote_image_urls();
        self.image_health_last_urls = remote.clone();
        if remote.is_empty() {
            self.notify(ctx, "当前文档没有需要检查的外部图片链接".to_string());
            return;
        }
        let urls: Vec<String> = remote
            .into_iter()
            .filter(|u| !self.image_health_inflight.contains(u))
            .collect();
        if urls.is_empty() {
            self.notify(ctx, "图片链接正在检查中，请稍候…".to_string());
            return;
        }
        let n = urls.len();
        self.spawn_image_link_checks(urls, true, false, ctx);
        self.status = format!("正在后台检查 {n} 个外部图片链接…");
    }

    /// 右键单图「重新检测链接」：检测完成时弹一条明确通知。
    pub(super) fn check_single_image_link(&mut self, url: &str, ctx: &egui::Context) {
        if !crate::image_host::is_remote(url) {
            self.notify(ctx, "只有外部 http(s) 图片链接需要检测".to_string());
            return;
        }
        if self.image_health_inflight.contains(url) {
            self.notify(ctx, "这个链接正在检测中，请稍候…".to_string());
            return;
        }
        self.image_health_last_urls = self.remote_image_urls();
        self.spawn_image_link_checks(vec![url.to_string()], true, true, ctx);
        self.status = format!("正在检测图片链接：{url}");
    }

    fn spawn_image_link_checks(
        &mut self,
        urls: Vec<String>,
        manual_summary: bool,
        notify_single: bool,
        ctx: &egui::Context,
    ) {
        let total = urls.len();
        if manual_summary {
            self.image_health_manual_scan = true;
        }
        for url in urls {
            self.image_health_inflight.insert(url.clone());
            self.image_health
                .insert(url.clone(), crate::render::ImageLinkHealth::Checking);
            let (tx, rx) = std::sync::mpsc::channel();
            self.image_health_checks.push(rx);
            let ctx2 = ctx.clone();
            let single = notify_single && total == 1;
            std::thread::spawn(move || {
                let res = crate::image_host::check_remote_image_link(&url);
                let _ = tx.send((url, res, single));
                ctx2.request_repaint();
            });
        }
    }

    pub(super) fn poll_image_health(&mut self, ctx: &egui::Context) {
        if self.image_health_checks.is_empty() {
            return;
        }
        let had = self.image_health_checks.len();
        let mut updates = Vec::new();
        self.image_health_checks.retain(|rx| match rx.try_recv() {
            Ok(v) => {
                updates.push(v);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
                true
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
        });
        for (url, res, notify_single) in updates {
            self.image_health_inflight.remove(&url);
            // 文档里已经删掉/换掉的旧链接：结果直接丢弃，不把过期状态留在表里。
            let still_in_doc = self.image_health_last_urls.contains(&url);
            if !still_in_doc {
                self.image_health.remove(&url);
                continue;
            }
            match res {
                crate::image_host::ImageLinkCheck::Ok(_) => {
                    self.image_health
                        .insert(url.clone(), crate::render::ImageLinkHealth::Ok);
                    if notify_single {
                        self.notify(ctx, format!("图片链接正常：{url}"));
                    }
                }
                crate::image_host::ImageLinkCheck::Broken { reason, .. } => {
                    self.image_health.insert(
                        url.clone(),
                        crate::render::ImageLinkHealth::Failed(reason.clone()),
                    );
                    if notify_single {
                        self.notify(ctx, format!("图片链接已失效：{url}（{reason}）"));
                    }
                }
            }
        }
        if had > 0
            && self.image_health_checks.is_empty()
            && self.image_health_inflight.is_empty()
            && self.image_health_manual_scan
        {
            self.image_health_manual_scan = false;
            let urls = self.remote_image_urls();
            let total = urls.len();
            let broken = urls
                .iter()
                .filter(|u| {
                    matches!(
                        self.image_health.get(*u),
                        Some(crate::render::ImageLinkHealth::Failed(_))
                    )
                })
                .count();
            let msg = format!("图片链接检查完成：{total} 个外部链接，{broken} 个失效");
            self.status = msg.clone();
            self.notify(ctx, msg);
        }
    }

    /// 每帧调用：文档里的外链集合变化时防抖并扫描；正式构建下还会定期复检。
    pub(super) fn tick_image_health(&mut self, ctx: &egui::Context) {
        let remote = self.remote_image_urls();
        let now = ctx.input(|i| i.time);
        if remote != self.image_health_last_urls {
            self.image_health_last_urls = remote.clone();
            let keep: HashSet<String> = remote.iter().cloned().collect();
            self.image_health
                .retain(|u, _| keep.contains(u) || self.image_health_inflight.contains(u));
            self.image_health_next_scan = Some(now + 1.5);
        }
        #[cfg(not(test))]
        {
            if !self.config.image_link_check {
                return;
            }
            if self.image_health_next_scan.is_none() {
                self.image_health_next_scan = Some(now + 8.0);
            }
            if let Some(at) = self.image_health_next_scan
                && now >= at
            {
                let urls: Vec<String> = remote
                    .into_iter()
                    .filter(|u| !self.image_health_inflight.contains(u))
                    .collect();
                if !urls.is_empty() {
                    self.spawn_image_link_checks(urls, false, false, ctx);
                }
                self.image_health_next_scan = Some(now + 300.0);
            }
        }
        #[cfg(test)]
        {
            let _ = (ctx, now);
        }
    }
}
