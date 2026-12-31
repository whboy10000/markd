//! 云功能设置弹窗（文档云同步 + 同步文件夹）。

use super::settings_controls::*;
use super::style::*;
use super::*;

/// 云功能设置弹窗：按 cloud-settings.html 设计稿还原的文档云同步 + 同步文件夹面板。
pub(super) fn cloud_settings_window(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    const WIN_W: f32 = 560.0;
    let pal = CsPal::new(theme);
    let mut close = false;
    let shadow_color = if is_dark(theme) {
        Color32::from_rgba_unmultiplied(0, 0, 0, 120)
    } else {
        Color32::from_rgba_unmultiplied(37, 99, 235, 46)
    };
    let win_frame = egui::Frame::new()
        .fill(pal.panel)
        .stroke(Stroke::new(
            1.0,
            if is_dark(theme) {
                pal.border_strong
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 242)
            },
        ))
        .corner_radius(24.0)
        .inner_margin(Margin::same(0))
        .shadow(egui::Shadow {
            offset: [0, 18],
            blur: 48,
            spread: 0,
            color: shadow_color,
        });
    egui::Window::new("cloud_feature_settings")
        .id(egui::Id::unique("cloud_feature_settings"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(win_frame)
        .default_width(WIN_W)
        .show(ctx, |ui| {
            ui.set_width(WIN_W);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // ── Header ──
            egui::Frame::new()
                .fill(pal.header_bg)
                .inner_margin(Margin {
                    left: 24,
                    right: 24,
                    top: 20,
                    bottom: 20,
                })
                .show(ui, |ui| {
                    ui.set_width(WIN_W - 48.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let (brand_rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                        ui.painter().rect_filled(brand_rect, CornerRadius::same(12), pal.brand);
                        if !is_dark(theme) {
                            // 顶部高光，接近设计稿的斜向渐变
                            ui.painter().rect_filled(
                                Rect::from_min_size(brand_rect.min + vec2(1.0, 1.0), vec2(38.0, 16.0)),
                                CornerRadius::same(11),
                                Color32::from_rgba_unmultiplied(255, 255, 255, 28),
                            );
                        }
                        paint_cloud_up_icon(ui, icons, brand_rect.shrink(9.0), Color32::WHITE, 22.0);
                        // 云朵里的上传小箭头
                        let c = brand_rect.center();
                        let arrow = Stroke::new(1.7, Color32::WHITE);
                        ui.painter().line_segment([c + vec2(0.0, 4.5), c + vec2(0.0, -1.0)], arrow);
                        ui.painter().line_segment([c + vec2(-2.8, 1.5), c + vec2(0.0, -1.3)], arrow);
                        ui.painter().line_segment([c + vec2(2.8, 1.5), c + vec2(0.0, -1.3)], arrow);
                        ui.add_space(13.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            cs_label(ui, "云功能设置", 17.0, pal.text, true);
                            cs_label(ui, "管理文档同步与本地目录", 11.5, pal.muted_text, false);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if cs_icon_button(ui, &pal, 32.0, true).clicked() {
                                close = true;
                            }
                        });
                    });
                });
            // Header 底部细分隔线
            {
                let (r, _) = ui.allocate_exact_size(vec2(WIN_W, 1.0), Sense::hover());
                ui.painter().rect_filled(r, 0.0, pal.border);
            }

            // ── Body（内容过高时内部滚动，避免超出窗口）──
            let max_body_h = (ctx.content_rect().height() - 150.0).max(360.0);
            egui::ScrollArea::vertical()
                .max_height(max_body_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(WIN_W);
                    egui::Frame::new()
                        .inner_margin(Margin {
                            left: 24,
                            right: 24,
                            top: 20,
                            bottom: 22,
                        })
                        .show(ui, |ui| {
                            ui.set_width(WIN_W - 48.0);
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                            doc_sync_card(ui, &pal, icons, state);
                            ui.add_space(14.0);
                            folder_sync_card(ui, &pal, icons, state);
                            ui.add_space(12.0);
                            // 底部说明
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;
                                cs_info_icon(ui, pal.muted_text);
                                let text_w = ui.available_width();
                                ui.allocate_ui_with_layout(
                                    vec2(text_w, 0.0),
                                    Layout::top_down(Align::LEFT),
                                    |ui| {
                                        ui.set_width(text_w);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            ui.spacing_mut().item_spacing.y = 2.0;
                                            cs_label(ui, "双向同步：本地删除会同步删除云端文件；云端删除会把本地文件移入本机回收站（", 11.0, pal.muted_text, false);
                                            cs_code_chip(ui, &pal, "~/.markd/cloud/trash/folder-sync/");
                                            cs_label(ui, "），可随时找回。", 11.0, pal.muted_text, false);
                                        });
                                    },
                                );
                            });
                        });
                });
        });
    if close {
        state.folder_panel_open = false;
    }
}

/// 区块 1：文档云同步（设计稿 Card 1）。
pub(super) fn doc_sync_card(
    ui: &mut Ui,
    pal: &CsPal,
    _icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    cs_card(ui, pal, |ui| {
        let cur_on = state.doc_sync_enabled;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            cs_label(ui, "文档云同步", 15.0, pal.text, true);
            ui.add_space(8.0);
            cs_badge(ui, pal, "自动上云");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if cs_switch(ui, pal, "doc_sync", cur_on) {
                    state.set_doc_sync(!cur_on);
                }
                ui.add_space(9.0);
                let label = if cur_on { "已开启" } else { "未开启" };
                let color = if cur_on {
                    pal.success_deep
                } else {
                    pal.muted_text
                };
                cs_label(ui, label, 11.5, color, true);
            });
        });
        ui.add_space(9.0);
        cs_wrapped(
            ui,
            pal,
            "本地打开的文档按间隔静默上传；云端文档保存即同步；点标签页小云可立即手动上传。",
            12.5,
            pal.secondary,
        );
        cs_divider(ui, pal, 17.0, 15.0);

        // 自动同步间隔
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 42.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    cs_label(ui, "自动同步间隔", 12.5, pal.secondary, false);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let cur = state.doc_sync_interval_secs;
                        let opts = vec![
                            "30 秒".to_string(),
                            "1 分钟".to_string(),
                            "5 分钟".to_string(),
                            "15 分钟".to_string(),
                        ];
                        let idx = match cur {
                            0..=45 => 0,
                            46..=90 => 1,
                            91..=450 => 2,
                            _ => 3,
                        };
                        if let Some(picked) = cs_dropdown(ui, pal, &opts[idx], 92.0, 31.0, &opts) {
                            let secs = [30u64, 60, 300, 900][picked];
                            if secs != cur {
                                state.set_doc_sync_interval(secs);
                            }
                        }
                    });
                },
            );
        });

        // 默认同步目录（设计稿分段控件；选「新文档首次同步」时可展开自定义云端目录）
        let mut selected = if state.doc_sync_custom_segment { 1 } else { 0 };
        let old_selected = selected;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 42.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    cs_label(ui, "默认同步目录", 12.5, pal.secondary, false);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        cs_segmented(ui, pal, &mut selected, &["本地文档", "新文档首次同步"]);
                    });
                },
            );
        });
        if selected != old_selected {
            state.doc_sync_custom_segment = selected == 1;
            if selected == 0 {
                if state.doc_sync_folder != "本地文档" {
                    state.doc_sync_folder = "本地文档".to_string();
                    state.mark_doc_sync_folder_changed();
                }
            }
        }
        if state.doc_sync_custom_segment {
            ui.add_space(2.0);
            let full_w = ui.available_width();
            let resp = cs_input(
                ui,
                pal,
                &mut state.doc_sync_folder,
                "云端目录，例如：笔记/项目（留空 = 云盘根目录）",
                full_w,
                31.0,
                false,
            );
            if resp.changed() {
                state.mark_doc_sync_folder_changed();
            } else if resp.lost_focus() {
                state.mark_doc_sync_folder_changed();
            }
            ui.add_space(4.0);
        }
        cs_divider(ui, pal, 17.0, 15.0);

        // 上传目标条
        egui::Frame::new()
            .fill(pal.dest_bg)
            .stroke(Stroke::new(1.0, pal.dest_border))
            .corner_radius(12)
            .inner_margin(Margin::symmetric(13, 10))
            .show(ui, |ui| {
                ui.set_width((ui.available_width()).max(0.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 9.0;
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    ui.painter()
                        .rect_filled(icon_rect, CornerRadius::same(8), pal.surface);
                    paint_cloud_up_icon(ui, _icons, icon_rect.shrink(6.0), pal.brand, 15.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        cs_label(ui, "上传到", 12.0, pal.muted_text, false);
                        cs_label(ui, &state.active_name(), 12.0, pal.text, true);
                        cs_label(ui, "/ 我的设备", 12.0, pal.muted_text, false);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let dev = state.device_id();
                        let short: String = dev.chars().take(8).collect();
                        let label = format!("设备 {short}");
                        let g = ui.painter().layout_no_wrap(
                            label,
                            FontId::monospace(10.5),
                            pal.muted_text,
                        );
                        let (r, _) = ui.allocate_exact_size(
                            vec2(g.size().x + 16.0, g.size().y + 8.0),
                            Sense::hover(),
                        );
                        ui.painter()
                            .rect_filled(r, CornerRadius::same(7), pal.surface);
                        ui.painter().rect_stroke(
                            r,
                            CornerRadius::same(7),
                            Stroke::new(1.0, pal.border),
                            StrokeKind::Inside,
                        );
                        ui.painter().galley(
                            pos2(r.left() + 8.0, r.center().y - g.size().y * 0.5),
                            g,
                            pal.muted_text,
                        );
                    });
                });
            });
    });
}

/// 区块 2：同步文件夹（设计稿 Card 2 + 现有文件夹关联管理）。
pub(super) fn folder_sync_card(
    ui: &mut Ui,
    pal: &CsPal,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    let links = state.folder_links.clone();
    let enabled_count = links.iter().filter(|l| l.link.enabled).count();
    let total = links.len();
    let any_enabled = enabled_count > 0;

    cs_card(ui, pal, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            cs_label(ui, "同步文件夹", 15.0, pal.text, true);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if cs_icon_button(ui, pal, 26.0, false).clicked() {
                    state.folder_section_open = !state.folder_section_open;
                }
                ui.add_space(10.0);
                let mut on = any_enabled;
                if cs_switch(ui, pal, "folder_sync", on) {
                    on = !on;
                    if total == 0 {
                        state.folder_section_open = true;
                    } else {
                        for item in &links {
                            if item.link.enabled != on {
                                state.folder_set_enabled(&item.link.id, on);
                            }
                        }
                    }
                }
                ui.add_space(9.0);
                let (status, color) = if total == 0 {
                    ("未开启".to_string(), pal.muted_text)
                } else if any_enabled {
                    ("已开启".to_string(), pal.success_deep)
                } else {
                    ("已暂停".to_string(), pal.muted_text)
                };
                cs_label(ui, &status, 11.5, color, true);
            });
        });
        ui.add_space(9.0);
        cs_wrapped(
            ui,
            pal,
            "指定一个本地文件夹，与云端目录保持双向同步；本地增删会同步到云端，云端改动也会同步回本地。",
            12.5,
            pal.secondary,
        );
        ui.add_space(14.0);

        // 状态横幅
        let linked = total > 0;
        let status_bg = if linked { pal.linked_bg } else { pal.banner_bg };
        let status_border = if linked {
            pal.linked_border
        } else {
            pal.banner_border
        };
        let mut sync_all_clicked = false;
        egui::Frame::new()
            .fill(status_bg)
            .stroke(Stroke::new(1.0, status_border))
            .corner_radius(12)
            .inner_margin(Margin::symmetric(13, 11))
            .show(ui, |ui| {
                ui.set_width((ui.available_width()).max(0.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                    ui.painter()
                        .rect_filled(icon_rect, CornerRadius::same(8), pal.surface);
                    if linked {
                        icons.paint_ui(
                            ui,
                            icon_rect.shrink(7.0),
                            "arch:folder-4-line",
                            15.0,
                            pal.success_deep,
                        );
                    } else {
                        icons.paint_ui(
                            ui,
                            icon_rect.shrink(7.0),
                            "arch:folder-4-line",
                            15.0,
                            pal.brand,
                        );
                    }
                    let btn_reserved = if linked { 74.0 } else { 0.0 };
                    let content_w = (ui.available_width() - btn_reserved - 4.0).max(80.0);
                    ui.allocate_ui_with_layout(
                        vec2(content_w, 42.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_width(content_w);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let title = if linked {
                                if total == 1 {
                                    let l = &links[0];
                                    let state_txt = if l.link.enabled {
                                        "已关联："
                                    } else {
                                        "同步已暂停："
                                    };
                                    format!("{state_txt}{}", l.link.local_root)
                                } else {
                                    format!(
                                        "已关联 {} 个文件夹（{} 个已开启）",
                                        total, enabled_count
                                    )
                                }
                            } else {
                                "还没有关联的文件夹，在下方选择本地文件夹和云端目录即可开启。"
                                    .to_string()
                            };
                            if linked {
                                let max_w = (ui.available_width() - 4.0).max(80.0);
                                let g = ellipsis_galley(ui, &title, 12.0, pal.text, max_w);
                                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                                ui.painter().galley(r.min, g, pal.text);
                            } else {
                                cs_wrapped(ui, pal, &title, 12.0, pal.secondary);
                            }
                            if linked {
                                let l = &links[0];
                                let provider_name = state.provider_label(&l.link.provider_id);
                                let cloud_dir = if l.link.cloud_root.is_empty() {
                                    "根目录".to_string()
                                } else {
                                    l.link.cloud_root.clone()
                                };
                                let latest =
                                    links.iter().map(|x| x.last_sync_ms).max().unwrap_or(0);
                                let last = if latest > 0 {
                                    fmt_time(latest)
                                } else {
                                    "尚未同步".to_string()
                                };
                                let sub = if total == 1 {
                                    format!("{provider_name} / {cloud_dir} · 上次同步 {last}")
                                } else {
                                    format!("共 {total} 个目录 · 最近同步 {last}")
                                };
                                let max_w = (ui.available_width() - 4.0).max(80.0);
                                let g = ellipsis_galley(ui, &sub, 11.0, pal.muted_text, max_w);
                                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                                ui.painter().galley(r.min, g, pal.muted_text);
                            }
                        },
                    );
                    if linked {
                        ui.vertical_centered(|ui| {
                            if cs_button(ui, pal, "立即同步", CsBtnKind::BrandOutline, 26.0)
                                .clicked()
                            {
                                sync_all_clicked = true;
                            }
                        });
                    }
                });
            });
        if sync_all_clicked {
            for item in &links {
                if item.link.enabled && !item.syncing {
                    state.folder_sync_now(&item.link.id);
                }
            }
        }

        // 已有链接管理列表（保留多文件夹管理能力）
        if linked {
            ui.add_space(8.0);
            for (i, item) in links.iter().enumerate() {
                if i > 0 {
                    ui.add_space(6.0);
                }
                folder_link_row(ui, pal, icons, state, item);
            }
        }

        // 折叠/展开
        if !state.folder_section_open {
            return;
        }
        cs_divider(ui, pal, 17.0, 15.0);
        cs_label(ui, "新增同步文件夹", 12.5, pal.text, true);
        ui.add_space(12.0);

        // 云盘
        cs_label(ui, "云盘", 11.5, pal.secondary, true);
        ui.add_space(6.0);
        let mut options: Vec<(String, String)> = vec![(
            OFFICIAL_PROVIDER_ID.to_string(),
            "Markd 官方云盘".to_string(),
        )];
        for (c, _) in &state.providers {
            options.push((c.id.clone(), c.name.clone()));
        }
        if state.folder_draft_provider.is_empty() {
            state.folder_draft_provider = state.active_id().to_string();
        }
        if !options
            .iter()
            .any(|(id, _)| *id == state.folder_draft_provider)
        {
            state.folder_draft_provider = options[0].0.clone();
        }
        let names: Vec<String> = options.iter().map(|(_, n)| n.clone()).collect();
        let cur_idx = options
            .iter()
            .position(|(id, _)| *id == state.folder_draft_provider)
            .unwrap_or(0);
        if let Some(picked) = cs_dropdown(ui, pal, &names[cur_idx], 168.0, 35.0, &names) {
            state.folder_draft_provider = options[picked].0.clone();
        }
        ui.add_space(11.0);

        // 云端目录
        cs_label(ui, "云端目录", 11.5, pal.secondary, true);
        ui.add_space(6.0);
        let full_w = ui.available_width();
        let _ = cs_input(
            ui,
            pal,
            &mut state.folder_draft_cloud,
            "留空 = 云盘根目录，例如：笔记 / 项目",
            full_w,
            35.0,
            false,
        );
        ui.add_space(11.0);

        // 本地文件夹
        cs_label(ui, "本地文件夹", 11.5, pal.secondary, true);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let picker_label = "选择文件夹...";
            let btn_w = cs_text_galley(ui, picker_label, 12.5, pal.text, true)
                .size()
                .x
                + 28.0;
            let input_w = (full_w - btn_w - 8.0).max(120.0);
            let _ = cs_input(
                ui,
                pal,
                &mut state.folder_draft_local,
                "本机文件夹的绝对路径，例如：/Users/me/笔记",
                input_w,
                35.0,
                true,
            );
            if cs_button(ui, pal, picker_label, CsBtnKind::Outline, 35.0).clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    state.folder_draft_local = dir.to_string_lossy().to_string();
                    if state.folder_draft_cloud.trim().is_empty() {
                        if let Some(name) = dir.file_name() {
                            state.folder_draft_cloud = name.to_string_lossy().to_string();
                        }
                    }
                }
            }
        });

        // 校验提示
        let local_trim = state.folder_draft_local.trim().to_string();
        let local_ok = !local_trim.is_empty() && std::path::Path::new(&local_trim).is_dir();
        if !local_trim.is_empty() && !local_ok {
            ui.add_space(5.0);
            cs_label(ui, "这个路径不存在或不是文件夹", 11.5, pal.danger, false);
        }

        // 操作行
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_enabled_ui(local_ok, |ui| {
                if cs_button(ui, pal, "开启同步", CsBtnKind::Primary, 35.0).clicked() {
                    let provider = state.folder_draft_provider.clone();
                    let cloud = state.folder_draft_cloud.trim().to_string();
                    state.folder_add(provider, cloud, local_trim.clone());
                    state.folder_draft_cloud.clear();
                    state.folder_draft_local.clear();
                }
            });
            if cs_button(ui, pal, "清空", CsBtnKind::Text, 35.0).clicked() {
                state.folder_draft_cloud.clear();
                state.folder_draft_local.clear();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let hint = "自动每 10 秒轮询一次，也可随时手动立即同步";
                let max_w = ui.available_width().max(80.0);
                let g = ellipsis_galley(ui, hint, 10.5, pal.muted_text, max_w);
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, pal.muted_text);
            });
        });
    });
}

/// 一条已关联的同步文件夹：保持多连接管理能力，外观沿用设计稿的浅色圆角卡片风格。
pub(super) fn folder_link_row(
    ui: &mut Ui,
    pal: &CsPal,
    icons: &mut IconCache,
    state: &mut CloudUiState,
    item: &markd_core_cloud::worker::FolderLinkStatus,
) {
    let link = &item.link;
    let local_name = std::path::Path::new(&link.local_root)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| link.local_root.clone());
    let cloud_display = if link.cloud_root.is_empty() {
        "云盘根目录".to_string()
    } else {
        link.cloud_root.clone()
    };
    let provider_name = state.provider_label(&link.provider_id);
    let paused = !link.enabled;

    egui::Frame::new()
        .fill(pal.surface_soft)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width((ui.available_width()).max(0.0));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                ui.painter()
                    .rect_filled(r, CornerRadius::same(8), pal.surface);
                icons.paint_ui(
                    ui,
                    r.shrink(6.0),
                    "arch:folder-4-line",
                    14.0,
                    if paused { pal.muted_text } else { pal.brand },
                );
                let confirming_now =
                    state.folder_confirm_remove.as_deref() == Some(link.id.as_str());
                let actions_w = if confirming_now { 126.0 } else { 190.0 };
                let text_w = (ui.available_width() - actions_w - 4.0).max(120.0);
                ui.allocate_ui_with_layout(
                    vec2(text_w, 34.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(text_w);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let g = ellipsis_galley(
                                ui,
                                &ellipsis_str(&local_name, 16),
                                12.5,
                                pal.text,
                                text_w * 0.62,
                            );
                            let (tr, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                            ui.painter().galley(tr.min, g, pal.text);
                            let (tag, color) = if paused {
                                ("已暂停", pal.muted_text)
                            } else if item.syncing {
                                ("同步中…", pal.brand_deep)
                            } else if item.last_sync_ms == 0 {
                                ("等待首次同步", pal.brand_deep)
                            } else if item.ok {
                                ("已同步", pal.success_deep)
                            } else {
                                ("同步异常", pal.danger)
                            };
                            cs_tag(ui, pal, tag, color);
                        });
                        let path_line = format!(
                            "本地 {} ⇄ 云端 {} / {}",
                            ellipsis_str(&link.local_root, 20),
                            provider_name,
                            cloud_display
                        );
                        let g = ellipsis_galley(ui, &path_line, 10.5, pal.muted_text, text_w);
                        let (pr, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                        ui.painter().galley(pr.min, g, pal.muted_text);
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let confirming =
                        state.folder_confirm_remove.as_deref() == Some(link.id.as_str());
                    if confirming {
                        if cs_button(ui, pal, "确认解除", CsBtnKind::DangerSoft, 24.0).clicked()
                        {
                            state.folder_remove(&link.id);
                        }
                        if cs_button(ui, pal, "取消", CsBtnKind::Text, 24.0).clicked() {
                            state.folder_confirm_remove = None;
                        }
                    } else {
                        if cs_button(ui, pal, "解除关联", CsBtnKind::DangerText, 24.0).clicked()
                        {
                            state.folder_confirm_remove = Some(link.id.clone());
                        }
                        let toggle_label = if paused { "恢复" } else { "暂停" };
                        if cs_button(ui, pal, toggle_label, CsBtnKind::Text, 24.0).clicked() {
                            state.folder_set_enabled(&link.id, paused);
                        }
                        ui.add_enabled_ui(!item.syncing, |ui| {
                            if cs_button(ui, pal, "立即同步", CsBtnKind::BrandOutline, 24.0)
                                .clicked()
                            {
                                state.folder_sync_now(&link.id);
                            }
                        });
                    }
                });
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (color, text) = if paused {
                    (
                        pal.muted_text,
                        format!(
                            "已暂停自动同步 · 最近一次：{}",
                            if item.summary.is_empty() {
                                "尚未同步".into()
                            } else {
                                item.summary.clone()
                            }
                        ),
                    )
                } else if item.syncing {
                    (pal.brand_deep, "正在对齐本地与云端…".to_string())
                } else if item.last_sync_ms == 0 {
                    (pal.muted_text, "尚未同步，点击「立即同步」开始".to_string())
                } else {
                    (
                        if item.ok {
                            pal.success_deep
                        } else {
                            pal.danger
                        },
                        format!("{} · {}", fmt_time(item.last_sync_ms), item.summary),
                    )
                };
                let (dot, _) = ui.allocate_exact_size(vec2(7.0, 14.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 2.6, color);
                let g = ellipsis_galley(ui, &text, 10.5, color, ui.available_width().max(80.0));
                let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                ui.painter().galley(r.min, g, color);
            });
        });
}

/// 路径过长时中间省略（保留首尾便于辨认）。
pub(super) fn ellipsis_str(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 8 {
        return s.to_string();
    }
    let head = (max_chars - 1) / 2;
    let tail = max_chars - 1 - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(chars[chars.len() - tail..].iter());
    out
}
