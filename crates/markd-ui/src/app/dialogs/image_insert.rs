//! 「插入图片」弹窗：卡片样式参考 `markdown-toolbar.html#imgModal` 的三种来源弹窗。
//!
//! 本地图片（选择 / 拖入 / 预览 / 移除，始终写本地路径）、上传图床（选择本地图片上传到
//! 已配置的图床，成功后自动把文档链接替换为图床 URL）、截图粘贴（⌘V / Ctrl+V 或点击读取
//! 剪贴板截图预览）三个页签共用同一套卡片、底部提示与操作按钮。

use super::*;

#[cfg(test)]
thread_local! {
    /// 测试专用模拟剪贴板：避免并行测试直接访问 macOS NSPasteboard 抛异常。
    static TEST_CLIPBOARD_IMAGE: std::cell::RefCell<Option<egui::ColorImage>> =
        const { std::cell::RefCell::new(None) };
    static TEST_CLIPBOARD_TEXT: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

/// 测试注入系统剪贴板图片；传 `None` 模拟空剪贴板。
#[cfg(test)]
pub(in crate::app) fn set_test_clipboard_image(img: Option<egui::ColorImage>) {
    TEST_CLIPBOARD_IMAGE.with(|c| *c.borrow_mut() = img);
}

/// 测试注入系统剪贴板文本；传 `None` 模拟没有文本表示。
#[cfg(test)]
pub(in crate::app) fn set_test_clipboard_text(text: Option<String>) {
    TEST_CLIPBOARD_TEXT.with(|c| *c.borrow_mut() = text);
}

const BODY_W: f32 = 552.0;
const BODY_MIN_H: f32 = 196.0;
const FOOTER_H: f32 = 36.0;
const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;

/// 弹窗内一次交互后要执行的动作（收集到闭包外统一处理，避免借用冲突）。
#[derive(Clone)]
enum ImageDialogAction {
    None,
    Close,
    SwitchTab(ImageDialogTab),
    PickLocal,
    ClearLocal,
    ClearPaste,
    ReadPaste,
    Insert,
}

/// 与参考页 CSS 变量一一对应的弹窗调色板。
pub(super) struct ImPalette {
    pub(super) card: Color32,
    pub(super) card_border: Color32,
    pub(super) line: Color32,
    pub(super) pill: Color32,
    pub(super) pill_line: Color32,
    pub(super) hover_bg: Color32,
    pub(super) ink: Color32,
    pub(super) ink_soft: Color32,
    pub(super) muted: Color32,
    pub(super) primary: Color32,
    pub(super) primary2: Color32,
    pub(super) glow: Color32,
    pub(super) err: Color32,
    pub(super) mask: Color32,
    pub(super) dark: bool,
}

impl ImPalette {
    pub(super) fn new(dark: bool) -> Self {
        let rgba = Color32::from_rgba_unmultiplied;
        if dark {
            Self {
                card: rgba(22, 28, 47, 255),
                card_border: rgba(255, 255, 255, 33),
                line: rgba(255, 255, 255, 18),
                pill: rgba(255, 255, 255, 15),
                pill_line: rgba(255, 255, 255, 26),
                hover_bg: rgba(35, 43, 70, 255),
                ink: rgba(231, 235, 245, 255),
                ink_soft: rgba(170, 180, 204, 255),
                muted: rgba(107, 119, 150, 255),
                primary: rgba(139, 147, 255, 255),
                primary2: rgba(167, 139, 250, 255),
                glow: rgba(139, 147, 255, 71),
                err: rgba(244, 63, 94, 255),
                mask: rgba(4, 6, 16, 158),
                dark: true,
            }
        } else {
            Self {
                card: rgba(255, 255, 255, 255),
                card_border: rgba(20, 30, 60, 31),
                line: rgba(20, 30, 60, 18),
                pill: rgba(239, 242, 249, 255),
                pill_line: rgba(20, 30, 60, 23),
                hover_bg: rgba(255, 255, 255, 255),
                ink: rgba(27, 34, 51, 255),
                ink_soft: rgba(90, 100, 120, 255),
                muted: rgba(154, 163, 184, 255),
                primary: rgba(99, 102, 241, 255),
                primary2: rgba(139, 92, 246, 255),
                glow: rgba(99, 102, 241, 46),
                err: rgba(244, 63, 94, 255),
                mask: rgba(16, 22, 48, 92),
                dark: false,
            }
        }
    }

    pub(super) fn rgba(&self, c: Color32, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
    }
}

impl MarkdApp {
    /// 弹窗打开时的「截图粘贴」前置拦截：必须在编辑器面板渲染前调用（`update.rs`），
    /// 否则编辑器 TextEdit 会先一步吃掉 `Event::Paste` 把文本粘进后台文档。
    ///
    /// 三种入口都覆盖：
    /// - `Event::PasteImage`（winit 原生图片事件）；
    /// - `Event::Paste` / ⌘V（剪贴板同时带文字与图片时 winit 只发文本事件）；
    /// - 主动切到「截图粘贴」页或点击粘贴区（见下方 `SwitchTab` / `ReadPaste`）。
    pub(in crate::app) fn intercept_image_dialog_paste(&mut self, ctx: &egui::Context) {
        if !self.image_dialog.open {
            return;
        }
        let (paste_img, paste_text, v_pressed) = ctx.input(|i| {
            let paste_img = i.events.iter().find_map(|e| match e {
                egui::Event::PasteImage(img) => Some(img.as_ref().clone()),
                _ => None,
            });
            let has_paste_text = i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
            let v_pressed = i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::V,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command || modifiers.ctrl
                )
            });
            (paste_img, has_paste_text, v_pressed)
        });
        if paste_img.is_none() && !paste_text && !v_pressed {
            return;
        }

        if let Some(img) = paste_img {
            consume_paste_events(ctx);
            self.image_dialog.tab = ImageDialogTab::Paste;
            self.image_dialog.paste_cleared = false;
            self.set_paste_image(ctx, img);
            return;
        }

        let found = read_clipboard_color_image();
        match found {
            Some(img) => {
                consume_paste_events(ctx);
                self.image_dialog.tab = ImageDialogTab::Paste;
                self.image_dialog.paste_cleared = false;
                self.set_paste_image(ctx, img);
            }
            None if self.image_dialog.tab == ImageDialogTab::Paste => {
                // 在「截图粘贴」页明确粘贴了，但剪贴板没有图：吞掉文本粘贴并给出提示。
                consume_paste_events(ctx);
                self.notify(
                    ctx,
                    "剪贴板里还没有截图：请先截图（Mac ⌃⌘⇧4）或复制图片后再粘贴".to_string(),
                );
            }
            None => {
                // 本地 / 网络页粘贴纯文本（例如把图片链接粘进 URL 输入框）：原样放行。
            }
        }
    }

    /// 每帧在 `windows()` 里调用：弹窗打开时绘制 1:1 的 Modal 卡片。
    pub(super) fn image_insert_dialog(&mut self, ctx: &egui::Context) {
        if !self.image_dialog.open {
            return;
        }
        let dark = self.theme.kind.is_dark();
        let pal = ImPalette::new(dark);

        // 本地图片 / 上传图床页：都支持把本地图片文件直接拖进弹窗预览。
        if matches!(
            self.image_dialog.tab,
            ImageDialogTab::Local | ImageDialogTab::Host
        ) {
            let dropped = ctx.input(|i| i.raw.dropped_files.clone());
            if let Some(path) = dropped
                .into_iter()
                .find_map(|f| Some(f.path().to_path_buf()))
            {
                self.set_local_image(ctx, path);
            }
        }

        let mut action = ImageDialogAction::None;
        let modal = egui::Modal::new(egui::Id::unique("markd_image_insert_modal"))
            .backdrop_color(pal.mask)
            .frame(
                egui::Frame::new()
                    .fill(pal.card)
                    .stroke(egui::Stroke::new(1.0, pal.card_border))
                    .corner_radius(egui::CornerRadius::same(20))
                    .inner_margin(egui::Margin {
                        left: 24,
                        right: 24,
                        top: 22,
                        bottom: 18,
                    })
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 22],
                        blur: 56,
                        spread: 0,
                        color: if dark {
                            Color32::from_black_alpha(165)
                        } else {
                            Color32::from_rgba_unmultiplied(30, 40, 100, 66)
                        },
                    }),
            )
            .show(ctx, |ui| {
                self.image_dialog_ui(ui, ctx, &pal, &mut action);
            });

        if modal.backdrop_response.clicked() {
            action = ImageDialogAction::Close;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = ImageDialogAction::Close;
        }

        match action {
            ImageDialogAction::None => {}
            ImageDialogAction::Close => {
                self.image_dialog.open = false;
                self.image_dialog.paste_cleared = false;
            }
            ImageDialogAction::SwitchTab(tab) => {
                self.image_dialog.tab = tab;
                // 首次切到「截图粘贴」时，剪贴板里已有截图则直接预览，省一次按键。
                if tab == ImageDialogTab::Paste
                    && self.image_dialog.paste_image.is_none()
                    && !self.image_dialog.paste_cleared
                {
                    self.read_clipboard_to_paste(ctx, true);
                }
            }
            ImageDialogAction::PickLocal => self.pick_image_dialog_local(ctx),
            ImageDialogAction::ClearLocal => {
                self.image_dialog.local_path = None;
                self.image_dialog.local_name.clear();
                self.image_dialog.local_size = 0;
                self.image_dialog.local_svg_texture = None;
            }
            ImageDialogAction::ClearPaste => {
                self.image_dialog.paste_image = None;
                self.image_dialog.paste_texture = None;
                self.image_dialog.paste_bytes = 0;
                self.image_dialog.paste_cleared = true;
            }
            ImageDialogAction::ReadPaste => {
                self.image_dialog.paste_cleared = false;
                self.read_clipboard_to_paste(ctx, false);
            }
            ImageDialogAction::Insert => self.confirm_image_dialog(ctx),
        }
    }

    fn set_paste_image(&mut self, ctx: &egui::Context, img: egui::ColorImage) {
        self.image_dialog.paste_seq = self.image_dialog.paste_seq.wrapping_add(1);
        let seq = self.image_dialog.paste_seq;
        let bytes = png_encoded_size(&img).unwrap_or((img.size[0] * img.size[1] * 4) as u64);
        let tex = ctx.load_texture(
            format!("markd-image-paste-{seq}"),
            img.clone(),
            egui::TextureOptions::LINEAR,
        );
        let (w, h) = (img.size[0], img.size[1]);
        self.image_dialog.paste_image = Some(img);
        self.image_dialog.paste_texture = Some(tex);
        self.image_dialog.paste_bytes = bytes;
        self.status = format!("已读取剪贴板截图（{w}×{h}），点击「插入图片」完成插入");
    }

    /// 主动从系统剪贴板读取截图（或剪贴板里的图片文件路径），放进预览卡。
    /// `silent = true` 用于切页签时的自动尝试：剪贴板没有图片时不弹提示。
    fn read_clipboard_to_paste(&mut self, ctx: &egui::Context, silent: bool) {
        let found = read_clipboard_color_image();
        match found {
            Some(img) => {
                self.image_dialog.paste_cleared = false;
                self.set_paste_image(ctx, img);
            }
            None if !silent => {
                self.notify(
                    ctx,
                    "剪贴板里还没有截图：请先截图（Mac ⌃⌘⇧4）或复制图片后再粘贴".to_string(),
                );
            }
            None => {}
        }
    }

    fn pick_image_dialog_local(&mut self, ctx: &egui::Context) {
        let base = crate::image_insert::doc_dir(self.doc.path.as_deref());
        let mut dialog = rfd::FileDialog::new().set_title("选择图片").add_filter(
            "图片",
            &["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "ico"],
        );
        if base.is_dir() {
            dialog = dialog.set_directory(&base);
        }
        if let Some(p) = dialog.pick_file() {
            self.set_local_image(ctx, p);
        }
    }

    fn set_local_image(&mut self, ctx: &egui::Context, path: std::path::PathBuf) {
        let ok_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                matches!(
                    e.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico"
                )
            })
            .unwrap_or(false);
        if !ok_ext {
            self.status = "请选择图片文件".to_string();
            self.notify(ctx, "请选择图片文件".to_string());
            return;
        }
        let meta = match std::fs::metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                self.status = format!("无法读取图片：{e}");
                self.notify(ctx, format!("无法读取图片：{e}"));
                return;
            }
        };
        if meta.len() > MAX_IMAGE_BYTES {
            self.status = "图片不能超过 10 MB".to_string();
            self.notify(ctx, "图片不能超过 10 MB".to_string());
            return;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "image.png".to_string());
        // SVG 走 resvg 栅格化预览；位图仍由 ImageCache 解码，失败时给出提示但不崩溃。
        let is_svg = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("svg"))
            .unwrap_or(false);
        let svg_tex = if is_svg {
            match crate::icons::rasterize_svg_file(&path, 512) {
                Some(img) => Some(ctx.load_texture(
                    format!("markd-image-svg:{}", path.to_string_lossy()),
                    img,
                    egui::TextureOptions::LINEAR,
                )),
                None => {
                    self.status = "无法解析这张图片".to_string();
                    self.notify(ctx, "无法解析这张图片".to_string());
                    return;
                }
            }
        } else {
            if self.images.texture(ctx, &path).is_none() {
                self.status = "无法解析这张图片".to_string();
                self.notify(ctx, "无法解析这张图片".to_string());
                return;
            }
            None
        };
        self.image_dialog.local_svg_texture = svg_tex;
        self.image_dialog.local_name = name;
        self.image_dialog.local_size = meta.len();
        self.image_dialog.local_path = Some(path);
    }

    fn confirm_image_dialog(&mut self, ctx: &egui::Context) {
        match self.image_dialog.tab {
            ImageDialogTab::Local => {
                // 「本地图片」页签写的就是本地图片：即使全局图片模式是云端/共存，
                // 这里也不触发上传，直接在编辑器写本地图片路径。
                if let Some(path) = self.image_dialog.local_path.clone() {
                    self.image_dialog.open = false;
                    self.insert_image_path_with_mode(
                        &path,
                        ctx,
                        crate::workspace::ImageInsertMode::Local,
                    );
                }
            }
            ImageDialogTab::Host => {
                // 「上传图床」：本地选图 → 上传到当前图床 → 后台成功后替换为云端 URL。
                // 没配图床或配置不全时不插入本地占位、不关弹窗，只提示去配置。
                if self.image_dialog.local_path.is_none() {
                    return;
                }
                if self.image_host_for_upload(ctx).is_none() {
                    return;
                }
                if let Some(path) = self.image_dialog.local_path.clone() {
                    self.image_dialog.open = false;
                    self.insert_image_path_with_mode(
                        &path,
                        ctx,
                        crate::workspace::ImageInsertMode::Cloud,
                    );
                }
            }
            ImageDialogTab::Paste => {
                if let Some(img) = self.image_dialog.paste_image.clone() {
                    self.image_dialog.open = false;
                    self.insert_clipboard_image(&img, ctx);
                }
            }
        }
    }

    fn image_dialog_ui(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &ImPalette,
        action: &mut ImageDialogAction,
    ) {
        ui.set_width(BODY_W);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        ui.style_mut().interaction.selectable_labels = false;

        // 头部：logo + 标题/副标题；关闭按钮稍后按卡片坐标叠加。
        let (header_rect, _) =
            ui.allocate_exact_size(egui::vec2(BODY_W, 42.0), egui::Sense::hover());
        paint_dialog_header(ui.painter(), header_rect, pal);
        let close_rect = egui::Rect::from_min_size(
            egui::pos2(header_rect.right() - 20.0, header_rect.top() - 8.0),
            egui::vec2(30.0, 30.0),
        );

        ui.add_space(18.0);

        // 来源页签：3 列等宽网格，gap 8pt。
        let (tabs_rect, _) = ui.allocate_exact_size(egui::vec2(BODY_W, 42.0), egui::Sense::hover());
        let gap = 8.0;
        let col_w = (BODY_W - gap * 2.0) / 3.0;
        let tabs: [(ImageDialogTab, &str, IconKind); 3] = [
            (ImageDialogTab::Local, "本地图片", IconKind::Image),
            (ImageDialogTab::Host, "上传图床", IconKind::Cloud),
            (ImageDialogTab::Paste, "截图粘贴", IconKind::Clipboard),
        ];
        for (i, (tab, label, icon)) in tabs.iter().enumerate() {
            let rect = egui::Rect::from_min_size(
                egui::pos2(tabs_rect.left() + i as f32 * (col_w + gap), tabs_rect.top()),
                egui::vec2(col_w, 42.0),
            );
            let resp = ui
                .interact(
                    rect,
                    ui.make_persistent_id(("image_dialog_tab", label)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let selected = self.image_dialog.tab == *tab;
            let hovered = resp.hovered();
            paint_source_tab(ui.painter(), rect, pal, *icon, label, selected, hovered);
            if resp.clicked() {
                *action = ImageDialogAction::SwitchTab(*tab);
            }
        }

        ui.add_space(14.0);
        let body_top = ui.cursor().min.y;
        match self.image_dialog.tab {
            ImageDialogTab::Local => self.image_dialog_local_pane(ui, ctx, pal, action, false),
            ImageDialogTab::Host => self.image_dialog_local_pane(ui, ctx, pal, action, true),
            ImageDialogTab::Paste => self.image_dialog_paste_pane(ui, pal, action),
        }
        // .im-body{min-height:196px}
        let used = ui.cursor().min.y - body_top;
        if used < BODY_MIN_H {
            ui.add_space(BODY_MIN_H - used);
        }

        // 底部：margin-top 18 / border-top 1 / padding-top 15 / 高 36 按钮。
        ui.add_space(18.0);
        let foot_top = ui.cursor().min.y;
        ui.painter().line_segment(
            [
                egui::pos2(ui.cursor().min.x, foot_top + 0.5),
                egui::pos2(ui.cursor().min.x + BODY_W, foot_top + 0.5),
            ],
            egui::Stroke::new(1.0, pal.line),
        );
        ui.add_space(15.0);
        let (foot_rect, _) =
            ui.allocate_exact_size(egui::vec2(BODY_W, FOOTER_H), egui::Sense::hover());
        self.paint_image_dialog_footer(ui, foot_rect, pal, action);

        // 右上角关闭按钮（绝对定位：top 14 / right 14，30×30）。
        let close_resp = ui
            .interact(
                close_rect,
                ui.make_persistent_id("image_dialog_close"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        paint_close_button(ui.painter(), close_rect, pal, close_resp.hovered());
        if close_resp.clicked() {
            *action = ImageDialogAction::Close;
        }
    }

    fn image_dialog_local_pane(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &ImPalette,
        action: &mut ImageDialogAction,
        for_host: bool,
    ) {
        let has_local = self.image_dialog.local_path.is_some();
        if !has_local {
            let (drop_rect, resp) =
                ui.allocate_exact_size(egui::vec2(BODY_W, 158.0), egui::Sense::click());
            let dragging = ctx.input(|i| !i.raw.hovered_files.is_empty());
            let active = resp.hovered() || dragging;
            let hint = if for_host {
                if self.config.image_host.is_enabled() {
                    format!(
                        "目标图床：{} · 成功后自动替换为图床 URL",
                        self.config.image_host.platform_name()
                    )
                } else {
                    "尚未开启图床（到 设置 → 图像 → 平台 开启后再上传）".to_string()
                }
            } else {
                "支持 JPG / PNG / GIF / SVG / WebP，单张不超过 10 MB".to_string()
            };
            paint_drop_zone(
                ui.painter(),
                drop_rect,
                pal,
                active,
                if for_host {
                    IconKind::Cloud
                } else {
                    IconKind::Image
                },
                if for_host {
                    "点击选择本地图片上传图床，或将图片拖到此处"
                } else {
                    "点击选择图片，或将图片拖到此处"
                },
                &hint,
            );
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *action = ImageDialogAction::PickLocal;
            }
            return;
        }

        // #imFilePreview：居中大预览卡（min-height 196 / 圆角 15 / 缩略图 84×84）。
        let (card, _) = ui.allocate_exact_size(egui::vec2(BODY_W, 196.0), egui::Sense::hover());
        paint_big_preview_card(ui.painter(), card, pal);
        let thumb = egui::Rect::from_center_size(
            egui::pos2(card.center().x, card.center().y - 24.0),
            egui::vec2(84.0, 84.0),
        );
        if let Some(tex) = self.image_dialog.local_svg_texture.clone() {
            paint_thumbnail_cover(ui, thumb, &tex, 13);
        } else if let Some(path) = self.image_dialog.local_path.as_ref() {
            if let Some(tex) = self.images.texture(ctx, path) {
                paint_thumbnail_cover(ui, thumb, &tex, 13);
            }
        }
        let clear_rect = egui::Rect::from_min_size(
            egui::pos2(card.right() - 10.0 - 26.0, card.top() + 10.0),
            egui::vec2(26.0, 26.0),
        );
        let painter = ui.painter();
        let name = ellipsize(painter, &self.image_dialog.local_name, 12.5, 340.0);
        let name_g = painter.layout_no_wrap(
            name,
            egui::FontId::new(12.5, egui::FontFamily::Name("markd-bold".into())),
            pal.ink,
        );
        let size_g = painter.layout_no_wrap(
            fmt_size(self.image_dialog.local_size),
            egui::FontId::proportional(11.0),
            pal.muted,
        );
        let title_y = thumb.bottom() + 10.0;
        painter.galley(
            egui::pos2(card.center().x - name_g.size().x * 0.5, title_y),
            name_g.clone(),
            pal.ink,
        );
        painter.galley(
            egui::pos2(
                card.center().x - size_g.size().x * 0.5,
                title_y + name_g.size().y + 3.0,
            ),
            size_g,
            pal.muted,
        );
        let clear_resp = ui
            .interact(
                clear_rect,
                ui.make_persistent_id(if for_host {
                    "image_dialog_host_clear"
                } else {
                    "image_dialog_local_clear"
                }),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        paint_clear_button(ui.painter(), clear_rect, pal, clear_resp.hovered(), true);
        if clear_resp.clicked() {
            *action = ImageDialogAction::ClearLocal;
        }
    }

    fn image_dialog_paste_pane(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ImPalette,
        action: &mut ImageDialogAction,
    ) {
        if self.image_dialog.paste_texture.is_none() {
            let (drop_rect, resp) =
                ui.allocate_exact_size(egui::vec2(BODY_W, 158.0), egui::Sense::click());
            let resp_id = resp.id;
            let focused = ui.memory(|m| m.has_focus(resp_id));
            paint_drop_zone(
                ui.painter(),
                drop_rect,
                pal,
                resp.hovered() || focused,
                IconKind::File,
                "复制截图后，按 ⌘V / Ctrl+V 粘贴",
                "点击此处也可直接粘贴剪贴板截图，图片仅在本地预览",
            );
            let clicked = resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("立即读取剪贴板中的图片或截图")
                .clicked();
            if clicked {
                ui.memory_mut(|m| m.request_focus(resp_id));
                *action = ImageDialogAction::ReadPaste;
            }
            return;
        }

        // #imPastePreview：截图内容需要看清文字，使用等比缩放的大预览而不是 84×84 裁切小图标。
        let (card, _) = ui.allocate_exact_size(egui::vec2(BODY_W, 196.0), egui::Sense::hover());
        paint_big_preview_card(ui.painter(), card, pal);
        let mut re_read = false;
        if let Some(tex) = self.image_dialog.paste_texture.clone() {
            let [tw, th] = tex.size();
            let (tw, th) = (tw.max(1) as f32, th.max(1) as f32);
            let max_w = card.width() - 56.0;
            let max_h = 106.0;
            let scale = (max_w / tw).min(max_h / th);
            let disp = egui::vec2(tw * scale, th * scale).max(egui::vec2(1.0, 1.0));
            let thumb = egui::Rect::from_center_size(
                egui::pos2(card.center().x, card.top() + 12.0 + 106.0 * 0.5),
                disp,
            );
            ui.painter().rect_filled(
                thumb.expand(2.0),
                egui::CornerRadius::same(9),
                pal.card_border,
            );
            ui.painter().rect_filled(
                thumb.expand(1.0),
                egui::CornerRadius::same(8),
                Color32::WHITE,
            );
            ui.painter().image(
                tex.id(),
                thumb,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            // 点击大图可重新读取最新截图（提示浮层不拦截点击）。
            let img_resp = ui
                .interact(
                    thumb,
                    ui.make_persistent_id("image_dialog_paste_re_read"),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("点击重新读取剪贴板里的最新截图");
            if img_resp.clicked() {
                re_read = true;
            }
        }
        let clear_rect = egui::Rect::from_min_size(
            egui::pos2(card.right() - 10.0 - 26.0, card.top() + 10.0),
            egui::vec2(26.0, 26.0),
        );
        let dims = self
            .image_dialog
            .paste_image
            .as_ref()
            .map(|im| format!("{}×{}", im.size[0], im.size[1]))
            .unwrap_or_default();
        let painter = ui.painter();
        let name_g = painter.layout_no_wrap(
            if dims.is_empty() {
                "剪贴板截图".to_string()
            } else {
                format!("剪贴板截图 · {dims}")
            },
            egui::FontId::new(12.5, egui::FontFamily::Name("markd-bold".into())),
            pal.ink,
        );
        let size_g = painter.layout_no_wrap(
            fmt_size(self.image_dialog.paste_bytes),
            egui::FontId::proportional(11.0),
            pal.muted,
        );
        let title_y = card.top() + 136.0;
        painter.galley(
            egui::pos2(card.center().x - name_g.size().x * 0.5, title_y),
            name_g.clone(),
            pal.ink,
        );
        painter.galley(
            egui::pos2(
                card.center().x - size_g.size().x * 0.5,
                title_y + name_g.size().y + 3.0,
            ),
            size_g,
            pal.muted,
        );
        let clear_resp = ui
            .interact(
                clear_rect,
                ui.make_persistent_id("image_dialog_paste_clear"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        paint_clear_button(ui.painter(), clear_rect, pal, clear_resp.hovered(), true);
        if clear_resp.clicked() {
            *action = ImageDialogAction::ClearPaste;
        } else if re_read {
            *action = ImageDialogAction::ReadPaste;
        }
    }

    fn image_dialog_current_name(&self) -> Option<String> {
        match self.image_dialog.tab {
            ImageDialogTab::Local | ImageDialogTab::Host => self
                .image_dialog
                .local_path
                .as_ref()
                .map(|_| self.image_dialog.local_name.clone()),
            ImageDialogTab::Paste => self
                .image_dialog
                .paste_image
                .as_ref()
                .map(|_| "剪贴板截图".to_string()),
        }
    }

    fn paint_image_dialog_footer(
        &mut self,
        ui: &mut egui::Ui,
        foot: egui::Rect,
        pal: &ImPalette,
        action: &mut ImageDialogAction,
    ) {
        let selected = self.image_dialog_current_name();
        let hint = selected
            .as_ref()
            .map(|n| format!("已就绪：{n}"))
            .unwrap_or_else(|| "未选择图片".to_string());
        draw_text_center_left(
            ui.painter(),
            egui::pos2(foot.left(), foot.center().y),
            &hint,
            11.5,
            pal.muted,
        );

        let btn_font = egui::FontId::proportional(12.5);
        let cancel_w = ui
            .painter()
            .layout_no_wrap("取消".to_string(), btn_font.clone(), pal.ink_soft)
            .size()
            .x
            + 36.0;
        let insert_w = ui
            .painter()
            .layout_no_wrap("插入图片".to_string(), btn_font, pal.ink_soft)
            .size()
            .x
            + 36.0;
        let insert_rect = egui::Rect::from_min_size(
            egui::pos2(foot.right() - insert_w, foot.top()),
            egui::vec2(insert_w, FOOTER_H),
        );
        let cancel_rect = egui::Rect::from_min_size(
            egui::pos2(insert_rect.left() - 10.0 - cancel_w, foot.top()),
            egui::vec2(cancel_w, FOOTER_H),
        );

        let cancel_resp = ui
            .interact(
                cancel_rect,
                ui.make_persistent_id("image_dialog_cancel"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        paint_secondary_button(
            ui.painter(),
            cancel_rect,
            "取消",
            pal,
            cancel_resp.hovered(),
        );
        if cancel_resp.clicked() {
            *action = ImageDialogAction::Close;
        }

        let enabled = selected.is_some();
        let insert_resp = ui.interact(
            insert_rect,
            ui.make_persistent_id("image_dialog_insert"),
            if enabled {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            },
        );
        if enabled {
            insert_resp
                .clone()
                .on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        paint_primary_button(
            ui.painter(),
            insert_rect,
            "插入图片",
            pal,
            enabled,
            enabled && insert_resp.hovered(),
        );
        if enabled && insert_resp.clicked() {
            *action = ImageDialogAction::Insert;
        }
    }
}

// ============================ 绘制辅助 ============================

fn lerp_rgb(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        m(a.r(), b.r()),
        m(a.g(), b.g()),
        m(a.b(), b.b()),
        m(a.a(), b.a()),
    )
}

/// 参考页 135° 渐变（左上 → 右下），逐行条带 + 圆角底。
pub(super) fn paint_gradient(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: u8,
    c0: Color32,
    c1: Color32,
) {
    let r = radius as f32;
    let rows = rect.height().round().max(1.0) as usize;
    for i in 0..rows {
        let t = (i as f32 + 0.5) / rows as f32;
        let color = lerp_rgb(c0, c1, t);
        let inset = if (i as f32) < r {
            let d = r - i as f32 - 0.5;
            r - (r * r - d * d).max(0.0).sqrt()
        } else if i as f32 >= rows as f32 - r {
            let d = r - (rows as f32 - 1.0 - i as f32) - 0.5;
            r - (r * r - d * d).max(0.0).sqrt()
        } else {
            0.0
        };
        let x0 = rect.left() + inset + 0.3;
        let x1 = rect.right() - inset - 0.3;
        if x1 > x0 {
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(x0, rect.top() + i as f32),
                    egui::pos2(x1, rect.top() + i as f32 + 1.0),
                ),
                0,
                color,
            );
        }
    }
}

pub(crate) fn paint_soft_shadow(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: u8,
    color: Color32,
    offset_y: f32,
    blur: f32,
) {
    if color.a() == 0 {
        return;
    }
    let mut shape = egui::epaint::RectShape::filled(
        rect.translate(egui::vec2(0.0, offset_y)),
        egui::CornerRadius::same(radius),
        color,
    );
    shape.blur_width = blur;
    painter.add(egui::Shape::Rect(shape));
}

fn draw_text_center_left(
    painter: &egui::Painter,
    pos: egui::Pos2,
    text: &str,
    size: f32,
    color: Color32,
) {
    let font = egui::FontId::proportional(size);
    let galley = painter.layout_no_wrap(text.to_owned(), font, color);
    painter.galley(
        egui::pos2(pos.x, pos.y - galley.size().y * 0.5),
        galley,
        color,
    );
}

fn ellipsize(painter: &egui::Painter, text: &str, size: f32, max_w: f32) -> String {
    let font = egui::FontId::new(size, egui::FontFamily::Name("markd-bold".into()));
    if painter
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::BLACK)
        .size()
        .x
        <= max_w
    {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let next = format!("{out}{ch}…");
        if painter
            .layout_no_wrap(next.clone(), font.clone(), Color32::BLACK)
            .size()
            .x
            > max_w
        {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "…".to_string()
    } else {
        format!("{out}…")
    }
}

fn fmt_size(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.2} MB", n as f64 / 1024.0 / 1024.0)
    }
}

fn paint_dialog_header(painter: &egui::Painter, rect: egui::Rect, pal: &ImPalette) {
    let logo = egui::Rect::from_min_size(rect.min, egui::vec2(42.0, 42.0));
    paint_soft_shadow(painter, logo, 13, pal.glow, 8.0, 20.0);
    paint_gradient(painter, logo, 13, pal.primary, pal.primary2);
    // 顶部内高光
    painter.line_segment(
        [
            egui::pos2(logo.left() + 12.0, logo.top() + 1.0),
            egui::pos2(logo.right() - 12.0, logo.top() + 1.0),
        ],
        egui::Stroke::new(1.0, Color32::from_white_alpha(64)),
    );
    let icon = egui::Rect::from_center_size(logo.center(), egui::vec2(21.0, 21.0));
    paint_icon(painter, icon, IconKind::Image, Color32::WHITE, 1.8);

    let title_font = egui::FontId::new(16.5, egui::FontFamily::Name("markd-bold".into()));
    let title_color = pal.ink;
    let title = painter.layout_no_wrap("插入图片".to_string(), title_font, title_color);
    let sub_font = egui::FontId::proportional(12.0);
    let sub = painter.layout_no_wrap(
        "支持本地文件、网络链接与剪贴板截图".to_string(),
        sub_font,
        pal.muted,
    );
    let title_h = title.size().y;
    let total_h = title_h + 4.0 + sub.size().y;
    let x = logo.right() + 13.0;
    let y = rect.center().y - total_h * 0.5;
    painter.galley(egui::pos2(x, y), title, title_color);
    painter.galley(egui::pos2(x, y + title_h + 4.0), sub, pal.muted);
}

fn paint_source_tab(
    painter: &egui::Painter,
    rect: egui::Rect,
    pal: &ImPalette,
    icon: IconKind,
    label: &str,
    selected: bool,
    hovered: bool,
) {
    if selected {
        painter.rect_stroke(
            rect.expand(1.5),
            egui::CornerRadius::same(13),
            egui::Stroke::new(3.0, pal.glow),
            egui::StrokeKind::Middle,
        );
    }
    let fill = if selected { pal.hover_bg } else { pal.pill };
    painter.rect_filled(rect, egui::CornerRadius::same(11), fill);
    let border = if selected {
        pal.rgba(pal.primary, if pal.dark { 128 } else { 115 })
    } else {
        pal.pill_line
    };
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(11),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let color = if selected || hovered {
        pal.primary
    } else {
        pal.ink_soft
    };
    let font = if selected {
        egui::FontId::new(12.5, egui::FontFamily::Name("markd-bold".into()))
    } else {
        egui::FontId::proportional(12.5)
    };
    let galley = painter.layout_no_wrap(label.to_string(), font, color);
    let total_w = 16.0 + 8.0 + galley.size().x;
    let start_x = rect.center().x - total_w * 0.5;
    let icon_center = egui::pos2(start_x + 8.0, rect.center().y);
    let icon_rect = egui::Rect::from_center_size(icon_center, egui::vec2(16.0, 16.0));
    paint_icon(painter, icon_rect, icon, color, 1.7);
    painter.galley(
        egui::pos2(start_x + 24.0, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}

fn rounded_rect_points(rect: egui::Rect, radius: f32) -> Vec<egui::Pos2> {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let mut pts = Vec::new();
    let steps = 8;
    let corners = [
        (
            egui::pos2(rect.right() - r, rect.top() + r),
            -std::f32::consts::FRAC_PI_2,
        ),
        (egui::pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (
            egui::pos2(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::pos2(rect.left() + r, rect.top() + r),
            std::f32::consts::PI,
        ),
    ];
    for (c, a0) in corners {
        for i in 0..=steps {
            let a = a0 + std::f32::consts::FRAC_PI_2 * (i as f32 / steps as f32);
            pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    pts.push(pts[0]);
    pts
}

fn paint_drop_zone(
    painter: &egui::Painter,
    rect: egui::Rect,
    pal: &ImPalette,
    active: bool,
    icon: IconKind,
    title: &str,
    hint: &str,
) {
    if active {
        painter.rect_stroke(
            rect.expand(2.0),
            egui::CornerRadius::same(17),
            egui::Stroke::new(4.0, pal.glow),
            egui::StrokeKind::Middle,
        );
    }
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(15),
        if active { pal.hover_bg } else { pal.pill },
    );
    let border = if active { pal.primary } else { pal.card_border };
    let pts = rounded_rect_points(rect.shrink(0.8), 15.0);
    for shape in egui::Shape::dashed_line(&pts, egui::Stroke::new(1.6, border), 5.0, 4.0) {
        painter.add(shape);
    }

    // 内容垂直堆叠：icon(46) + 2 + gap9 + title + gap9 + hint。
    let title_font = egui::FontId::new(13.0, egui::FontFamily::Name("markd-bold".into()));
    let title_g = painter.layout_no_wrap(title.to_string(), title_font, pal.ink);
    let hint_g = painter.layout_no_wrap(
        hint.to_string(),
        egui::FontId::proportional(11.5),
        pal.muted,
    );
    let stack_h = 46.0 + 2.0 + 9.0 + title_g.size().y + 9.0 + hint_g.size().y;
    let top = rect.top() + ((rect.height() - stack_h) * 0.5).max(20.0);
    let ic_rect = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, top + 23.0),
        egui::vec2(46.0, 46.0),
    );
    paint_soft_shadow(
        painter,
        ic_rect,
        14,
        if pal.dark {
            Color32::from_black_alpha(90)
        } else {
            Color32::from_rgba_unmultiplied(40, 52, 110, 18)
        },
        2.0,
        7.0,
    );
    painter.rect_filled(ic_rect, egui::CornerRadius::same(14), pal.hover_bg);
    painter.rect_stroke(
        ic_rect,
        egui::CornerRadius::same(14),
        egui::Stroke::new(1.0, pal.pill_line),
        egui::StrokeKind::Inside,
    );
    paint_icon(
        painter,
        egui::Rect::from_center_size(ic_rect.center(), egui::vec2(22.0, 22.0)),
        icon,
        pal.primary,
        1.8,
    );
    let ty = ic_rect.bottom() + 2.0 + 9.0;
    painter.galley(
        egui::pos2(rect.center().x - title_g.size().x * 0.5, ty),
        title_g.clone(),
        pal.ink,
    );
    painter.galley(
        egui::pos2(
            rect.center().x - hint_g.size().x * 0.5,
            ty + title_g.size().y + 9.0,
        ),
        hint_g,
        pal.muted,
    );
}

fn paint_big_preview_card(painter: &egui::Painter, rect: egui::Rect, pal: &ImPalette) {
    painter.rect_filled(rect, egui::CornerRadius::same(15), pal.pill);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(15),
        egui::Stroke::new(1.0, pal.card_border),
        egui::StrokeKind::Inside,
    );
}

/// 方形缩略图：对齐参考页 `object-fit: cover`，居中裁切不拉伸。
fn paint_thumbnail_cover(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    tex: &egui::TextureHandle,
    radius: u8,
) {
    let size = tex.size();
    let (tw, th) = (size[0].max(1) as f32, size[1].max(1) as f32);
    let target = rect.width() / rect.height().max(1.0);
    let src = tw / th;
    let uv = if src > target {
        let w = target / src;
        egui::Rect::from_min_max(
            egui::pos2((1.0 - w) * 0.5, 0.0),
            egui::pos2((1.0 + w) * 0.5, 1.0),
        )
    } else if src < target {
        let h = src / target;
        egui::Rect::from_min_max(
            egui::pos2(0.0, (1.0 - h) * 0.5),
            egui::pos2(1.0, (1.0 + h) * 0.5),
        )
    } else {
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(radius), Color32::WHITE);
    let img = egui::Image::from_texture((tex.id(), egui::vec2(tw, th)))
        .uv(uv)
        .fit_to_exact_size(rect.size())
        .corner_radius(egui::CornerRadius::same(radius));
    ui.put(rect, img);
}

fn paint_clear_button(
    painter: &egui::Painter,
    rect: egui::Rect,
    pal: &ImPalette,
    hovered: bool,
    elevated: bool,
) {
    if hovered || elevated {
        paint_soft_shadow(
            painter,
            rect,
            8,
            if pal.dark {
                Color32::from_black_alpha(70)
            } else {
                Color32::from_rgba_unmultiplied(20, 30, 60, 22)
            },
            1.0,
            4.0,
        );
        painter.rect_filled(rect, egui::CornerRadius::same(8), pal.hover_bg);
    }
    let color = if hovered { pal.err } else { pal.muted };
    paint_icon(
        painter,
        egui::Rect::from_center_size(rect.center(), egui::vec2(14.0, 14.0)),
        IconKind::Close,
        color,
        2.0,
    );
}

pub(super) fn paint_close_button(
    painter: &egui::Painter,
    rect: egui::Rect,
    pal: &ImPalette,
    hovered: bool,
) {
    if hovered {
        painter.rect_filled(rect, egui::CornerRadius::same(9), pal.pill);
    }
    let color = if hovered { pal.primary } else { pal.muted };
    paint_icon(
        painter,
        egui::Rect::from_center_size(rect.center(), egui::vec2(15.0, 15.0)),
        IconKind::Close,
        color,
        2.0,
    );
}

pub(super) fn paint_secondary_button(
    painter: &egui::Painter,
    rect: egui::Rect,
    label: &str,
    pal: &ImPalette,
    hovered: bool,
) {
    let color = if hovered { pal.primary } else { pal.ink_soft };
    let border = if hovered {
        pal.primary
    } else {
        pal.card_border
    };
    if hovered {
        paint_soft_shadow(painter, rect, 11, pal.glow, 2.0, 10.0);
    }
    painter.rect_filled(rect, egui::CornerRadius::same(11), pal.hover_bg);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(11),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let g = painter.layout_no_wrap(label.to_string(), egui::FontId::proportional(12.5), color);
    painter.galley(
        egui::pos2(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        ),
        g,
        color,
    );
}

pub(super) fn paint_primary_button(
    painter: &egui::Painter,
    rect: egui::Rect,
    label: &str,
    pal: &ImPalette,
    enabled: bool,
    hovered: bool,
) {
    if enabled {
        let shadow = if hovered {
            Color32::from_rgba_unmultiplied(99, 102, 241, 128)
        } else {
            Color32::from_rgba_unmultiplied(99, 102, 241, 97)
        };
        paint_soft_shadow(
            painter,
            rect,
            11,
            shadow,
            if hovered { 10.0 } else { 8.0 },
            if hovered { 22.0 } else { 18.0 },
        );
        paint_gradient(painter, rect, 11, pal.primary, pal.primary2);
    } else {
        let c0 = pal.rgba(pal.primary, 128);
        let c1 = pal.rgba(pal.primary2, 128);
        paint_gradient(painter, rect, 11, c0, c1);
    }
    let text_color = Color32::from_white_alpha(if enabled { 255 } else { 128 });
    let g = painter.layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(12.5),
        text_color,
    );
    painter.galley(
        egui::pos2(
            rect.center().x - g.size().x * 0.5,
            rect.center().y - g.size().y * 0.5,
        ),
        g,
        text_color,
    );
}

#[derive(Clone, Copy)]
pub(super) enum IconKind {
    Image,
    Cloud,
    Clipboard,
    Close,
    File,
}

pub(super) fn paint_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    kind: IconKind,
    color: Color32,
    width: f32,
) {
    let s = rect.width().min(rect.height()) / 24.0;
    let c = rect.center();
    let p = |x: f32, y: f32| egui::pos2(c.x + (x - 12.0) * s, c.y + (y - 12.0) * s);
    let stroke = egui::Stroke::new(width * s.max(0.75), color);
    let round = egui::CornerRadius::same((3.0 * s).round().max(1.0) as u8);
    match kind {
        IconKind::Image => {
            let r = egui::Rect::from_min_max(p(3.0, 3.0), p(21.0, 21.0));
            painter.rect_stroke(r, round, stroke, egui::StrokeKind::Inside);
            painter.circle_stroke(p(8.5, 8.5), 1.5 * s, stroke);
            painter.add(egui::Shape::line(
                vec![p(21.0, 15.0), p(16.0, 10.0), p(5.0, 21.0)],
                stroke,
            ));
        }
        IconKind::Cloud => {
            // 云朵轮廓 + 内部向上箭头（上传图床）。
            let bez = |pts: [egui::Pos2; 4]| {
                egui::epaint::CubicBezierShape::from_points_stroke(
                    pts,
                    false,
                    Color32::TRANSPARENT,
                    stroke,
                )
            };
            painter.add(bez([
                p(6.2, 17.2),
                p(3.2, 17.2),
                p(2.6, 12.2),
                p(6.8, 11.2),
            ]));
            painter.add(bez([
                p(6.8, 11.2),
                p(7.4, 6.2),
                p(15.2, 5.6),
                p(16.8, 10.8),
            ]));
            painter.add(bez([
                p(16.8, 10.8),
                p(21.4, 10.4),
                p(21.2, 17.2),
                p(18.0, 17.2),
            ]));
            painter.line_segment([p(6.2, 17.2), p(18.0, 17.2)], stroke);
            painter.line_segment([p(12.0, 15.8), p(12.0, 10.6)], stroke);
            painter.add(egui::Shape::line(
                vec![p(9.6, 12.8), p(12.0, 10.6), p(14.4, 12.8)],
                stroke,
            ));
        }
        IconKind::Clipboard => {
            let clip = egui::Rect::from_min_max(p(8.0, 2.0), p(16.0, 6.0));
            painter.rect_stroke(
                clip,
                egui::CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
            let body = vec![
                p(16.0, 4.0),
                p(18.0, 4.0),
                p(20.0, 4.0),
                p(20.0, 6.0),
                p(20.0, 20.0),
                p(20.0, 22.0),
                p(18.0, 22.0),
                p(6.0, 22.0),
                p(4.0, 22.0),
                p(4.0, 20.0),
                p(4.0, 6.0),
                p(4.0, 4.0),
                p(6.0, 4.0),
                p(8.0, 4.0),
            ];
            painter.add(egui::Shape::line(body, stroke));
        }
        IconKind::Close => {
            painter.line_segment([p(6.0, 6.0), p(18.0, 18.0)], stroke);
            painter.line_segment([p(18.0, 6.0), p(6.0, 18.0)], stroke);
        }
        IconKind::File => {
            let pts = vec![
                p(14.0, 2.0),
                p(6.0, 2.0),
                p(6.0, 22.0),
                p(18.0, 22.0),
                p(18.0, 8.0),
                p(14.0, 2.0),
            ];
            painter.add(egui::Shape::line(pts, stroke));
            painter.add(egui::Shape::line(
                vec![p(14.0, 2.0), p(14.0, 8.0), p(20.0, 8.0)],
                stroke,
            ));
        }
    }
}

/// 统计 RGBA 像素编码成 PNG 后的实际文件大小（用于预览卡片展示，不再是未压缩内存大小）。
fn png_encoded_size(img: &egui::ColorImage) -> Option<u64> {
    use image::ImageEncoder as _;
    let mut rgba = Vec::with_capacity(img.size[0] * img.size[1] * 4);
    for px in &img.pixels {
        rgba.extend_from_slice(&px.to_srgba_unmultiplied());
    }
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(
            &rgba,
            img.size[0] as u32,
            img.size[1] as u32,
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(out.len() as u64)
}

/// 从系统剪贴板读取要粘贴的纯文本（eFrame 关闭 clipboard_shortcuts 后由应用层补齐
/// `Event::Paste`，让普通文本粘贴行为与 egui-winit 原生一致）。只在 UI 线程调用。
pub(in crate::app) fn read_clipboard_text_for_paste() -> Option<String> {
    #[cfg(test)]
    {
        return TEST_CLIPBOARD_TEXT.with(|c| c.borrow().clone());
    }
    #[cfg(not(test))]
    {
        let mut clip = arboard::Clipboard::new().ok()?;
        clip.get_text().ok()
    }
}

/// 从系统剪贴板读取图片，覆盖桌面常见的几种复制来源：
/// 1. 文件列表（Finder / 资源管理器 / 文件管理器里复制一张图片文件，剪贴板只有
///    `file://` URL，既没有位图也没有纯文本）；
/// 2. 位图数据（截图、浏览器/聊天软件里「复制图片」）；
/// 3. 文本形式的本地图片路径（`file://` URL、带引号的路径等）。
/// 只在 UI 线程调用。
pub(in crate::app) fn read_clipboard_color_image() -> Option<egui::ColorImage> {
    #[cfg(test)]
    {
        return TEST_CLIPBOARD_IMAGE.with(|c| c.borrow().clone());
    }
    #[cfg(not(test))]
    {
        let mut clip = arboard::Clipboard::new().ok()?;
        // 先看文件列表：Finder 复制图片文件时可能只放 file URL；若先取位图，
        // 某些来源给的是文件图标，会错误地把图标贴进文档。
        if let Ok(paths) = clip.get().file_list() {
            for path in paths {
                if !is_image_file_path(&path) {
                    continue;
                }
                if let Some(ci) = color_image_from_image_file(&path) {
                    return Some(ci);
                }
            }
        }
        if let Ok(data) = clip.get_image() {
            if let Some(ci) = color_image_from_rgba_bytes(data.width, data.height, &data.bytes) {
                return Some(ci);
            }
        }
        let text = clip.get_text().ok();
        if let Some(text) = text.as_deref() {
            if let Some(path) = image_path_from_clipboard_text(text) {
                if let Some(ci) = color_image_from_image_file(&path) {
                    return Some(ci);
                }
            }
        }
        // macOS 兜底：某些应用只写文件别名（没有文件列表对象，也没有文本）。
        // 仅在剪贴板没有可用文本时调用，普通文字粘贴不会额外拉起 osascript。
        if text.as_deref().map_or(true, |t| t.trim().is_empty()) {
            #[cfg(target_os = "macos")]
            if let Some(path) = macos_clipboard_file_path() {
                if let Some(ci) = color_image_from_image_file(&path) {
                    return Some(ci);
                }
            }
        }
        None
    }
}

/// 剪贴板文件列表里的路径是否是常见位图图片（按扩展名过滤，避免对普通文档
/// 尝试整文件解码）。
fn is_image_file_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico"
            )
        })
        .unwrap_or(false)
}

#[cfg(not(test))]
fn color_image_from_image_file(path: &std::path::Path) -> Option<egui::ColorImage> {
    let dyn_img = image::open(path).ok()?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    color_image_from_rgba_bytes(w as usize, h as usize, &rgba)
}

/// 读 macOS 剪贴板里的单个文件（Finder 复制图片得到的是 file URL 别名）。
#[cfg(all(target_os = "macos", not(test)))]
fn macos_clipboard_file_path() -> Option<std::path::PathBuf> {
    let out = std::process::Command::new("osascript")
        .args(["-e", "POSIX path of (the clipboard as alias)"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path.is_empty() {
        return None;
    }
    let p = std::path::PathBuf::from(path);
    p.is_file().then_some(p)
}

fn color_image_from_rgba_bytes(w: usize, h: usize, bytes: &[u8]) -> Option<egui::ColorImage> {
    if w == 0 || h == 0 || w.checked_mul(h)?.checked_mul(4)? != bytes.len() {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied([w, h], bytes))
}

/// 把剪贴板文本解析成本地存在的图片文件路径（支持 `file://` URL、引号包裹与百分号转义）。
fn image_path_from_clipboard_text(raw: &str) -> Option<std::path::PathBuf> {
    let t = raw.trim().trim_matches('"').trim_matches('\'');
    if t.is_empty() || t.contains('\n') {
        return None;
    }
    let t = t.strip_prefix("file://").unwrap_or(t);
    let decoded = markd_core::percent_decode(t);
    let path = std::path::PathBuf::from(decoded.as_str());
    if !path.is_file() {
        return None;
    }
    is_image_file_path(&path).then_some(path)
}

pub(in crate::app) fn consume_paste_events(ctx: &egui::Context) {
    ctx.input_mut(|i| {
        i.events.retain(|e| {
            !matches!(
                e,
                egui::Event::Paste(_)
                    | egui::Event::PasteImage(_)
                    | egui::Event::Key {
                        key: egui::Key::V,
                        pressed: true,
                        ..
                    }
            )
        });
    });
}

/// 测试桥：验证剪贴板文本里的本地图片文件路径解析。
#[cfg(test)]
pub(in crate::app) fn debug_image_path_from_clipboard_text(
    raw: &str,
) -> Option<std::path::PathBuf> {
    image_path_from_clipboard_text(raw)
}

#[cfg(test)]
mod paste_tests {
    use super::color_image_from_rgba_bytes;

    #[test]
    fn rgba_bytes_to_color_image_validates_length() {
        let ci = color_image_from_rgba_bytes(2, 1, &[255, 0, 0, 255, 0, 255, 0, 128]).unwrap();
        assert_eq!(ci.size, [2, 1]);
        assert_eq!(
            ci.pixels[0],
            egui::Color32::from_rgba_unmultiplied(255, 0, 0, 255)
        );
        assert!(color_image_from_rgba_bytes(2, 2, &[0; 4]).is_none());
        assert!(color_image_from_rgba_bytes(0, 2, &[]).is_none());
    }
}
