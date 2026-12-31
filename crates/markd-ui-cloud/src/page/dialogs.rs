//! 云盘弹窗：移动 / 复制 / 删除 / 标签 / 传输队列 / 冲突 / 版本对比，以及标签上传面板。

use super::settings_controls::{CsBtnKind, CsPal, cs_button, cs_icon_button, cs_label, cs_text_galley};
use crate::state::TransferTaskUi;
use super::style::*;
use super::*;

/// 云盘页弹窗：移动到 / 复制到 目标选择、删除确认、标签编辑。
/// 编辑器标签页首次手动上传本地文档时，全应用范围显示的「上传到」确认面板。
/// 默认填充设置里的默认同步目录，用户可改到任意云盘文件夹或现场新建。
pub fn tab_upload_dialog(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    let Some(dlg) = state.tab_upload_dialog.clone() else {
        return;
    };
    let mut open = true;
    let mut cancel = false;
    let mut confirm = false;
    let mut target = dlg.target_parent.clone();
    let mut new_folder = dlg.new_folder.clone();
    let mut new_fresh = dlg.new_folder_fresh;
    let mut create_folder: Option<String> = None;
    let choices = state.folder_choices.clone();
    let loading = state.folder_choices_loading;
    egui::Window::new("上传到云盘")
        .id(egui::Id::unique("cloud_tab_upload_dialog"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(440.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(
                RichText::new(format!("要上传：「{}」", dlg.name))
                    .size(13.0)
                    .color(theme.text),
            );
            ui.add_space(4.0);
            let target_label = if target.is_empty() {
                "根目录".to_string()
            } else {
                format!("根目录 / {}", target.replace('/', " / "))
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new("目标位置：").size(12.0).color(theme.dim));
                ui.label(
                    RichText::new(target_label)
                        .size(12.0)
                        .strong()
                        .color(theme.accent),
                );
            });
            ui.add_space(8.0);
            if loading {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(14.0).color(theme.accent));
                    ui.label(
                        RichText::new("正在读取云盘目录…")
                            .size(12.0)
                            .color(theme.dim),
                    );
                });
            }
            egui::ScrollArea::vertical()
                .id_salt("cloud_tab_upload_folders")
                .max_height(200.0)
                .show(ui, |ui| {
                    if ui.selectable_label(target.is_empty(), "根目录").clicked() {
                        target.clear();
                    }
                    for f in &choices {
                        let depth = f.matches('/').count();
                        let name = f.rsplit('/').next().unwrap_or(f.as_str());
                        let pad = "    ".repeat(depth);
                        let label = format!("{pad}{name}");
                        if ui.selectable_label(target == *f, label).clicked() {
                            target = f.clone();
                        }
                    }
                });
            ui.add_space(6.0);
            if btn(
                ui,
                theme,
                icons,
                Some("ui:add"),
                "在此新建文件夹",
                BtnStyle::Secondary,
                26.0,
            )
            .clicked()
            {
                new_folder = Some(String::new());
                new_fresh = true;
            }
            if let Some(mut nf) = new_folder.clone() {
                let mut cancel_nf = false;
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut nf)
                            .hint_text("新文件夹名称")
                            .desired_width(220.0),
                    );
                    if new_fresh {
                        resp.request_focus();
                        new_fresh = false;
                    }
                    let submitted =
                        resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (btn(ui, theme, icons, None, "创建", BtnStyle::Primary, 26.0).clicked()
                        || submitted)
                        && !nf.trim().is_empty()
                    {
                        create_folder = Some(nf.trim().to_string());
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 26.0).clicked() {
                        cancel_nf = true;
                    }
                });
                if cancel_nf {
                    new_folder = None;
                    new_fresh = false;
                } else if create_folder.is_none() {
                    new_folder = Some(nf);
                }
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new("上传后，这篇文档之后的自动同步会继续更新这里选中的云端文件。")
                    .size(11.5)
                    .color(theme.dim),
            );
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn(
                    ui,
                    theme,
                    icons,
                    None,
                    "上传到此处",
                    BtnStyle::Primary,
                    30.0,
                )
                .clicked()
                {
                    confirm = true;
                }
                if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                    cancel = true;
                }
            });
        });
    if !open || cancel {
        state.tab_upload_dialog = None;
    } else if let Some(d) = state.tab_upload_dialog.as_mut() {
        d.target_parent = target.clone();
        d.new_folder = new_folder.clone();
        d.new_folder_fresh = new_fresh;
        if let Some(name) = create_folder {
            let _ = state.create_folder_in_tab_upload_dialog(&name);
        } else if confirm {
            state.confirm_tab_upload_dialog();
        }
    }
}

pub(super) fn cloud_dialogs(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    // 上传到文件夹（手动上传确认）
    if let Some(dlg) = state.upload_dialog.clone() {
        let mut open = true;
        let mut cancel = false;
        let mut confirm = false;
        let mut target = dlg.target_parent.clone();
        let mut keep_root = dlg.keep_root_folder;
        let mut conflict = dlg.conflict;
        let mut new_folder = dlg.new_folder.clone();
        let mut new_fresh = dlg.new_folder_fresh;
        let mut create_folder: Option<String> = None;
        let choices = state.folder_choices.clone();
        let loading = state.folder_choices_loading;
        let has_dir = dlg.sources.iter().any(|p| p.is_dir());
        let file_count = dlg.sources.iter().filter(|p| p.is_file()).count();
        let dir_count = dlg.sources.iter().filter(|p| p.is_dir()).count();
        let summary = if has_dir {
            if dir_count == 1 && file_count == 0 {
                let name = dlg
                    .sources
                    .first()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "文件夹".into());
                format!("文件夹「{name}」")
            } else {
                format!("{file_count} 个文件、{dir_count} 个文件夹")
            }
        } else {
            format!("{file_count} 个文件")
        };
        egui::Window::new("上传到文件夹")
            .id(egui::Id::unique("cloud_upload_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(460.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(
                    RichText::new(format!("要上传：{summary}"))
                        .size(13.0)
                        .color(theme.text),
                );
                ui.add_space(4.0);
                let target_label = if target.is_empty() {
                    "根目录".to_string()
                } else {
                    format!("根目录 / {}", target.replace('/', " / "))
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("目标位置：").size(12.0).color(theme.dim));
                    ui.label(
                        RichText::new(target_label)
                            .size(12.0)
                            .strong()
                            .color(theme.accent),
                    );
                });
                ui.add_space(8.0);
                if loading {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(theme.accent));
                        ui.label(
                            RichText::new("正在读取云盘目录…")
                                .size(12.0)
                                .color(theme.dim),
                        );
                    });
                }
                egui::ScrollArea::vertical()
                    .id_salt("cloud_upload_folders")
                    .max_height(210.0)
                    .show(ui, |ui| {
                        if ui.selectable_label(target.is_empty(), "根目录").clicked() {
                            target.clear();
                        }
                        for f in &choices {
                            let depth = f.matches('/').count();
                            let name = f.rsplit('/').next().unwrap_or(f.as_str());
                            let pad = "    ".repeat(depth);
                            let label = format!("{pad}{name}");
                            if ui.selectable_label(target == *f, label).clicked() {
                                target = f.clone();
                            }
                        }
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if btn(
                        ui,
                        theme,
                        icons,
                        Some("ui:add"),
                        "在此新建文件夹",
                        BtnStyle::Secondary,
                        26.0,
                    )
                    .clicked()
                    {
                        new_folder = Some(String::new());
                        new_fresh = true;
                    }
                });
                if let Some(mut nf) = new_folder.clone() {
                    let mut cancel_nf = false;
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut nf)
                                .hint_text("新文件夹名称")
                                .desired_width(220.0),
                        );
                        if new_fresh {
                            resp.request_focus();
                            new_fresh = false;
                        }
                        let submitted =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if (btn(ui, theme, icons, None, "创建", BtnStyle::Primary, 26.0).clicked()
                            || submitted)
                            && !nf.trim().is_empty()
                        {
                            create_folder = Some(nf.trim().to_string());
                        }
                        if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 26.0).clicked()
                        {
                            cancel_nf = true;
                        }
                    });
                    if cancel_nf {
                        new_folder = None;
                        new_fresh = false;
                    } else if create_folder.is_none() {
                        new_folder = Some(nf);
                    }
                }
                ui.add_space(8.0);
                if has_dir {
                    ui.checkbox(
                        &mut keep_root,
                        "保留本地文件夹名称（例如上传「项目A」会放到 目标/项目A/…）",
                    );
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("同名文件：").size(12.0).color(theme.dim));
                    egui::ComboBox::from_id_salt("cloud_upload_conflict")
                        .width(150.0)
                        .selected_text(match conflict {
                            UploadConflictPolicy::KeepBoth => "保留两者（自动编号）",
                            UploadConflictPolicy::Overwrite => "覆盖已有文件",
                            UploadConflictPolicy::Skip => "跳过这些文件",
                        })
                        .show_ui(ui, |ui| {
                            for (p, label) in [
                                (UploadConflictPolicy::KeepBoth, "保留两者（自动编号）"),
                                (UploadConflictPolicy::Overwrite, "覆盖已有文件"),
                                (UploadConflictPolicy::Skip, "跳过这些文件"),
                            ] {
                                if ui.selectable_label(conflict == p, label).clicked() {
                                    conflict = p;
                                }
                            }
                        });
                });
                if state.is_official_active() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("官方云盘仅支持 Markdown 文件，其他格式会自动跳过。")
                            .size(11.5)
                            .color(theme.dim),
                    );
                }
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(
                        ui,
                        theme,
                        icons,
                        None,
                        "上传到此处",
                        BtnStyle::Primary,
                        30.0,
                    )
                    .clicked()
                    {
                        confirm = true;
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            state.upload_dialog = None;
        } else {
            // 先写回本帧在弹窗里的修改，再执行创建文件夹 / 确认上传等动作。
            if let Some(d) = state.upload_dialog.as_mut() {
                d.target_parent = target.clone();
                d.keep_root_folder = keep_root;
                d.conflict = conflict;
                d.new_folder = new_folder.clone();
                d.new_folder_fresh = new_fresh;
            }
            if let Some(name) = create_folder {
                let _ = state.create_folder_in_upload_dialog(&name);
            } else if confirm {
                state.confirm_upload_dialog();
            }
        }
    }

    // 移动到 / 复制到
    if let Some(dlg) = state.transfer_dialog.clone() {
        let mut open = true;
        let mut target = dlg.target.clone();
        let mut confirm = false;
        let mut cancel = false;
        let choices = state.folder_choices.clone();
        let loading = state.folder_choices_loading;
        let item_prefixes: Vec<String> = dlg
            .items
            .iter()
            .filter(|it| it.is_dir)
            .map(|it| format!("{}/", it.rel))
            .collect();
        let title = match dlg.mode {
            TransferMode::Move => "移动到",
            TransferMode::Copy => "复制到",
        };
        let item_count = dlg.items.len().max(1);
        egui::Window::new(title)
            .id(egui::Id::unique("cloud_transfer_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(420.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new(if item_count > 1 {
                        format!("将选中的 {item_count} 项{}目标文件夹", title)
                    } else {
                        format!("选择「{}」的目标文件夹", dlg.name)
                    })
                    .size(13.0)
                    .color(theme.text),
                );
                ui.add_space(8.0);
                if loading {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(16.0).color(theme.accent));
                        ui.label(
                            RichText::new("正在读取云盘目录…")
                                .size(12.0)
                                .color(theme.dim),
                        );
                    });
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("cloud_transfer_folders")
                        .max_height(220.0)
                        .show(ui, |ui| {
                            let root_selected = target.is_empty();
                            if ui
                                .selectable_label(root_selected, "根目录（云盘根）")
                                .clicked()
                            {
                                target.clear();
                            }
                            for f in &choices {
                                let blocked = dlg.items.iter().any(|it| {
                                    it.is_dir
                                        && !it.rel.is_empty()
                                        && (*f == it.rel
                                            || item_prefixes.iter().any(|p| f.starts_with(p)))
                                });
                                if blocked {
                                    continue;
                                }
                                let selected = target == *f;
                                if ui.selectable_label(selected, f).clicked() {
                                    target = f.clone();
                                }
                            }
                        });
                }
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let ok_label = if dlg.mode == TransferMode::Move {
                        "移动到这里"
                    } else {
                        "复制到这里"
                    };
                    if btn(ui, theme, icons, None, ok_label, BtnStyle::Primary, 30.0).clicked() {
                        confirm = true;
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            state.transfer_dialog = None;
        } else if confirm {
            state.confirm_transfer(target);
        } else if let Some(d) = state.transfer_dialog.as_mut() {
            d.target = target;
        }
    }

    // 删除确认
    if let Some(dlg) = state.delete_dialog.clone() {
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new(if dlg.is_dir {
            "删除文件夹"
        } else {
            "删除文件"
        })
        .id(egui::Id::unique("cloud_delete_dialog"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(360.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(
                RichText::new(format!("确定删除「{}」吗？", dlg.name))
                    .size(13.0)
                    .strong()
                    .color(theme.text),
            );
            ui.add_space(4.0);
            let desc = if dlg.is_dir {
                "文件夹及其中所有内容会移入回收站（默认保留 30 天，可随时恢复）。"
            } else {
                "文件会移入回收站（默认保留 30 天，可随时恢复）。"
            };
            ui.label(RichText::new(desc).size(12.0).color(theme.dim));
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn(
                    ui,
                    theme,
                    icons,
                    None,
                    "确认删除",
                    BtnStyle::DangerSoft,
                    30.0,
                )
                .clicked()
                {
                    confirm = true;
                }
                if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                    cancel = true;
                }
            });
        });
        if !open || cancel {
            state.delete_dialog = None;
        } else if confirm {
            state.delete_dialog = None;
            state.delete_entry(&dlg.file_id);
        }
    }

    // 标签编辑
    if let Some(dlg) = state.tag_dialog.clone() {
        let mut open = true;
        let mut draft = dlg.draft.clone();
        let mut save = false;
        let mut cancel = false;
        egui::Window::new("标签")
            .id(egui::Id::unique("cloud_tag_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(380.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(
                    RichText::new(format!("为「{}」设置标签", dlg.name))
                        .size(13.0)
                        .color(theme.text),
                );
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::singleline(&mut draft)
                        .hint_text("多个标签用空格或逗号分隔，例如：工作 重要")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("标签仅保存在本机（~/.markd/cloud/tags.json），不会写入云端。")
                        .size(11.0)
                        .color(theme.dim),
                );
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(ui, theme, icons, None, "保存", BtnStyle::Primary, 30.0).clicked() {
                        save = true;
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                        cancel = true;
                    }
                });
            });
        if !open || cancel {
            state.tag_dialog = None;
        } else if save {
            state.tag_dialog = None;
            state.save_tags(&dlg.file_id, &draft);
        } else if let Some(d) = state.tag_dialog.as_mut() {
            d.draft = draft;
        }
    }

    // 历史版本列表
    if let Some(dlg) = state.history_dialog.clone() {
        let mut open = true;
        let mut preview_req: Option<i64> = None;
        let mut compare_pair: Option<(i64, i64)> = None;
        egui::Window::new(format!("历史版本 · {}", dlg.name))
            .id(egui::Id::unique("cloud_history_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(440.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                if dlg.loading {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(16.0).color(theme.accent));
                        ui.label(RichText::new("正在读取历史版本…").size(12.0).color(theme.dim));
                    });
                } else if let Some(err) = &dlg.error {
                    ui.label(RichText::new(err).size(12.5).color(RED));
                    ui.add_space(4.0);
                    ui.label(RichText::new("自定义云盘（本地目录 / WebDAV / S3 / SFTP）会把历史版本保存在 .markd/versions/ 下。").size(11.0).color(theme.dim));
                } else if dlg.versions.is_empty() {
                    ui.label(RichText::new("这个文件还没有历史版本").size(12.5).color(theme.dim));
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("cloud_history_list")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            for v in &dlg.versions {
                                let (rect, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 38.0),
                                    Sense::click(),
                                );
                                if resp.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(6),
                                        alpha(theme.accent, if is_dark(theme) { 26 } else { 16 }),
                                    );
                                }
                                let time = chrono::DateTime::from_timestamp_millis(v.updated_at_ms)
                                    .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
                                    .unwrap_or_else(|| "—".to_string());
                                ui.painter().text(
                                    pos2(rect.left() + 10.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    format!("r{}", v.rev),
                                    FontId::proportional(13.0),
                                    theme.text,
                                );
                                ui.painter().text(
                                    pos2(rect.left() + 72.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    time,
                                    FontId::proportional(12.0),
                                    theme.dim,
                                );
                                ui.painter().text(
                                    pos2(rect.left() + 220.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    human_size(v.size),
                                    FontId::proportional(12.0),
                                    theme.dim,
                                );
                                ui.painter().text(
                                    pos2(rect.right() - 12.0, rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    "查看",
                                    FontId::proportional(12.5),
                                    theme.accent,
                                );
                                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    preview_req = Some(v.rev);
                                }
                            }
                        });
                    if dlg.versions.len() >= 2 {
                        let mut revs: Vec<i64> = dlg.versions.iter().map(|v| v.rev).collect();
                        revs.sort_unstable();
                        let prev = revs[revs.len() - 2];
                        let latest = revs[revs.len() - 1];
                        ui.add_space(6.0);
                        if ui.button(format!("对比最近两个版本（r{prev} → r{latest}）")).clicked() {
                            compare_pair = Some((prev, latest));
                        }
                    }
                }
            });
        if let Some(rev) = preview_req {
            state.preview_title = Some(format!("{} · 历史版本 r{rev}", dlg.name));
            state.read_version(&dlg.file_id, rev);
        }
        if let Some((from, to)) = compare_pair {
            state.compare_versions(&dlg.file_id, from, to);
            state.history_dialog = None;
        }
        if !open {
            state.history_dialog = None;
        }
    }
}

/// 第二轮增强弹窗：批量删除确认、传输队列、冲突中心、历史版本 diff。
/// 「同步详情」弹窗：展示最近一次同步涉及的文件清单（文件名 + 所在目录 + 动作），
/// 而不是把用户带去「云功能设置」。
pub(super) fn sync_detail_dialog(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    if !state.sync_detail_open {
        return;
    }
    let mut open = true;
    let detail = state.last_sync_detail.clone();
    let syncing = state.syncing || state.uploading > 0;
    let pending = state.sync_state.pending_uploads + state.sync_state.pending_downloads;
    let provider_name = detail
        .as_ref()
        .map(|d| state.provider_label(&d.provider_id))
        .unwrap_or_else(|| state.active_name());
    let mut close_clicked = false;
    egui::Window::new("同步详情")
        .id(egui::Id::unique("cloud_sync_detail_dialog"))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(520.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(520.0);
            if syncing {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(14.0).color(theme.accent));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("正在同步「{provider_name}」…"))
                            .size(12.5)
                            .color(theme.text),
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("待处理变更 {pending} 项，完成后这里会列出本次同步的文件。"))
                        .size(11.5)
                        .color(theme.dim),
                );
            } else if let Some(d) = &detail {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("云盘「{provider_name}」"))
                            .size(12.5)
                            .strong()
                            .color(theme.text),
                    );
                    ui.label(
                        RichText::new(format!("· 完成于 {}", fmt_time(d.at_ms)))
                            .size(11.5)
                            .color(theme.dim),
                    );
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    stat_pill(ui, "上传", d.uploaded, GREEN);
                    stat_pill(ui, "应用变更", d.applied, Color32::from_rgb(37, 99, 235));
                    stat_pill(
                        ui,
                        "冲突副本",
                        d.conflicts.len(),
                        Color32::from_rgb(217, 119, 6),
                    );
                });
                if !d.errors.is_empty() {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(alpha(RED, 18))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(format!("同步过程中有 {} 项错误：", d.errors.len()))
                                    .size(12.0)
                                    .strong()
                                    .color(RED),
                            );
                            for err in &d.errors {
                                ui.label(RichText::new(format!("· {err}")).size(11.5).color(RED));
                            }
                        });
                }
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                if d.files.is_empty() {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("本次同步没有文件变更，所有文件均为最新。")
                            .size(12.5)
                            .color(theme.dim),
                    );
                    ui.add_space(10.0);
                } else {
                    ui.label(
                        RichText::new(format!("本次同步涉及 {} 个文件", d.files.len()))
                            .size(12.0)
                            .color(theme.dim),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("cloud_sync_detail_files")
                        .max_height(340.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                            for (idx, f) in d.files.iter().enumerate() {
                                let (rect, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 48.0),
                                    Sense::hover(),
                                );
                                let p = ui.painter().clone();
                                if idx % 2 == 0 {
                                    p.rect_filled(
                                        rect,
                                        CornerRadius::same(6),
                                        alpha(theme.dim, 10),
                                    );
                                }
                                let (fg, pill_fill) = match f.action {
                                    markd_core_cloud::SyncFileAction::Upload => {
                                        (GREEN, alpha(GREEN, 24))
                                    }
                                    markd_core_cloud::SyncFileAction::Download => (
                                        Color32::from_rgb(37, 99, 235),
                                        Color32::from_rgba_unmultiplied(37, 99, 235, 24),
                                    ),
                                    markd_core_cloud::SyncFileAction::Update => {
                                        (theme.accent, alpha(theme.accent, 24))
                                    }
                                    markd_core_cloud::SyncFileAction::Delete => (RED, alpha(RED, 24)),
                                    markd_core_cloud::SyncFileAction::Conflict => (
                                        Color32::from_rgb(217, 119, 6),
                                        Color32::from_rgba_unmultiplied(217, 119, 6, 26),
                                    ),
                                };
                                let pill_text = f.action.label();
                                let pill_w = p
                                    .layout_no_wrap(
                                        pill_text.to_string(),
                                        FontId::proportional(11.0),
                                        fg,
                                    )
                                    .size()
                                    .x
                                    + 16.0;
                                let pill_rect = Rect::from_min_size(
                                    pos2(rect.right() - 10.0 - pill_w, rect.center().y - 10.0),
                                    vec2(pill_w, 20.0),
                                );
                                p.rect_filled(pill_rect, CornerRadius::same(10), pill_fill);
                                p.text(
                                    pill_rect.center(),
                                    Align2::CENTER_CENTER,
                                    pill_text,
                                    FontId::proportional(11.0),
                                    fg,
                                );
                                p.circle_filled(
                                    pos2(rect.left() + 12.0, rect.top() + 17.0),
                                    3.5,
                                    fg,
                                );
                                let name_w = pill_rect.left() - rect.left() - 34.0;
                                let name = ellipsis_galley(ui, &f.name, 13.0, theme.text, name_w);
                                p.galley(pos2(rect.left() + 22.0, rect.top() + 8.0), name, theme.text);
                                let dir = match f.rel_path.rsplit_once('/') {
                                    Some((parent, _)) if !parent.is_empty() => {
                                        format!("{parent}/")
                                    }
                                    _ => "根目录".to_string(),
                                };
                                let sub = ellipsis_galley(ui, &dir, 11.0, theme.dim, name_w);
                                p.galley(pos2(rect.left() + 22.0, rect.top() + 27.0), sub, theme.dim);
                            }
                        });
                }
            } else {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(if pending > 0 {
                        format!("待同步：{pending} 项变更待处理，同步完成后这里会列出具体文件。")
                    } else {
                        "最近还没有同步记录，所有文件均为最新。".to_string()
                    })
                    .size(12.5)
                    .color(theme.dim),
                );
                ui.add_space(6.0);
            }
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn(ui, theme, icons, None, "关闭", BtnStyle::Secondary, 30.0).clicked() {
                    close_clicked = true;
                }
            });
        });
    if !open || close_clicked {
        state.sync_detail_open = false;
    }
}

/// 同步详情顶部统计小胶囊：`标签 数值`。
fn stat_pill(ui: &mut egui::Ui, label: &str, value: usize, color: Color32) {
    let text = format!("{label} {value}");
    let g = ui
        .painter()
        .layout_no_wrap(text, FontId::proportional(11.5), color);
    let (rect, _) = ui.allocate_exact_size(vec2(g.size().x + 18.0, 22.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(11), alpha(color, 20));
    ui.painter()
        .galley(pos2(rect.center().x - g.size().x * 0.5, rect.center().y - g.size().y * 0.5), g, color);
}

pub(super) fn cloud_enhancement_dialogs(
    ctx: &egui::Context,
    theme: &Theme,
    icons: &mut IconCache,
    state: &mut CloudUiState,
) {
    // 批量删除确认
    if let Some(dlg) = state.batch_delete_dialog.clone() {
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new("批量删除")
            .id(egui::Id::unique("cloud_batch_delete_dialog"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(400.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.label(
                    RichText::new(format!("将选中的 {} 项移入回收站？", dlg.items.len()))
                        .size(13.0)
                        .color(theme.text),
                );
                ui.add_space(6.0);
                let preview: Vec<String> = dlg
                    .items
                    .iter()
                    .take(5)
                    .map(|i| format!("· {}（{}）", i.name, i.rel))
                    .collect();
                for line in preview {
                    ui.label(RichText::new(line).size(12.0).color(theme.dim));
                }
                if dlg.items.len() > 5 {
                    ui.label(
                        RichText::new(format!("… 以及另外 {} 项", dlg.items.len() - 5))
                            .size(12.0)
                            .color(theme.dim),
                    );
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new("删除后可在「回收站」中恢复（默认保留 30 天）。")
                        .size(11.5)
                        .color(theme.dim),
                );
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(
                        ui,
                        theme,
                        icons,
                        None,
                        "移入回收站",
                        BtnStyle::DangerSoft,
                        30.0,
                    )
                    .clicked()
                    {
                        confirm = true;
                    }
                    if btn(ui, theme, icons, None, "取消", BtnStyle::Secondary, 30.0).clicked() {
                        cancel = true;
                    }
                });
            });
        if confirm {
            state.confirm_batch_delete();
        } else if !open || cancel {
            state.batch_delete_dialog = None;
        }
    }

    // 传输 / 后台任务中心
    if state.transfer_panel_open {
        transfer_center_dialog(ctx, theme, state);
    }

    // 冲突中心
    if state.conflict_center_open {
        let mut open = true;
        let records = state.conflicts.clone();
        let unresolved = records.iter().filter(|c| !c.resolved).count();
        egui::Window::new("同步冲突中心")
            .id(egui::Id::unique("cloud_conflict_center"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(520.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(
                    RichText::new(format!(
                        "未处理 {unresolved} 条 · 冲突副本会保留在同一文件夹中"
                    ))
                    .size(12.0)
                    .color(theme.dim),
                );
                ui.add_space(6.0);
                if records.is_empty() {
                    ui.label(RichText::new("没有同步冲突").size(12.5).color(theme.dim));
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("cloud_conflict_center_list")
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for (idx, rec) in records.iter().enumerate() {
                                let (rect, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 62.0),
                                    Sense::hover(),
                                );
                                let p = ui.painter().clone();
                                p.line_segment(
                                    [
                                        pos2(rect.left(), rect.bottom()),
                                        pos2(rect.right(), rect.bottom()),
                                    ],
                                    Stroke::new(1.0, alpha(theme.dim, 45)),
                                );
                                let title = format!(
                                    "冲突副本：{}  {}",
                                    rec.conflict.copy_name,
                                    if rec.resolved { "（已处理）" } else { "" }
                                );
                                p.text(
                                    pos2(rect.left() + 6.0, rect.top() + 15.0),
                                    Align2::LEFT_CENTER,
                                    title,
                                    FontId::proportional(12.5),
                                    if rec.resolved { theme.dim } else { theme.text },
                                );
                                p.text(
                                    pos2(rect.left() + 6.0, rect.top() + 33.0),
                                    Align2::LEFT_CENTER,
                                    format!("原文件 ID：{}", rec.conflict.file_id),
                                    FontId::proportional(10.5),
                                    theme.dim,
                                );
                                ui.scope_builder(
                                    UiBuilder::new().max_rect(Rect::from_min_max(
                                        pos2(rect.right() - 218.0, rect.top() + 8.0),
                                        pos2(rect.right() - 4.0, rect.top() + 38.0),
                                    )),
                                    |ui| {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if !rec.resolved
                                                    && btn(
                                                        ui,
                                                        theme,
                                                        icons,
                                                        None,
                                                        "删除副本",
                                                        BtnStyle::DangerSoft,
                                                        24.0,
                                                    )
                                                    .clicked()
                                                {
                                                    state.delete_entry(&rec.conflict.copy_file_id);
                                                    state.resolve_conflict(idx);
                                                }
                                                if !rec.resolved
                                                    && btn(
                                                        ui,
                                                        theme,
                                                        icons,
                                                        None,
                                                        "打开副本",
                                                        BtnStyle::Secondary,
                                                        24.0,
                                                    )
                                                    .clicked()
                                                {
                                                    state.open_file(&rec.conflict.copy_file_id);
                                                }
                                                if !rec.resolved
                                                    && btn(
                                                        ui,
                                                        theme,
                                                        icons,
                                                        None,
                                                        "已处理",
                                                        BtnStyle::Secondary,
                                                        24.0,
                                                    )
                                                    .clicked()
                                                {
                                                    state.resolve_conflict(idx);
                                                }
                                            },
                                        );
                                    },
                                );
                            }
                        });
                }
                ui.add_space(6.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn(
                        ui,
                        theme,
                        icons,
                        None,
                        "清除已处理",
                        BtnStyle::Secondary,
                        30.0,
                    )
                    .clicked()
                    {
                        state.clear_resolved_conflicts();
                    }
                });
            });
        if !open {
            state.conflict_center_open = false;
        }
    }

    // 历史版本对比
    if let Some(diff) = state.version_diff.clone() {
        let mut open = true;
        egui::Window::new(format!("版本对比 · r{} → r{}", diff.from_rev, diff.to_rev))
            .id(egui::Id::unique("cloud_version_diff"))
            .collapsible(false)
            .resizable(true)
            .default_width(640.0)
            .default_height(420.0)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&diff.summary).size(12.5).color(theme.accent));
                    ui.label(
                        RichText::new("绿色为新增，红色为删除")
                            .size(11.5)
                            .color(theme.dim),
                    );
                });
                ui.add_space(6.0);
                egui::ScrollArea::both()
                    .id_salt("cloud_version_diff_scroll")
                    .auto_shrink([false, false])
                    .max_height(340.0)
                    .show(ui, |ui| {
                        for line in &diff.lines {
                            let (bg, fg, sign) = match line.kind {
                                DiffKind::Same => (Color32::TRANSPARENT, theme.text, " "),
                                DiffKind::Added => (
                                    Color32::from_rgba_unmultiplied(34, 197, 94, 28),
                                    Color32::from_rgb(22, 130, 68),
                                    "+",
                                ),
                                DiffKind::Removed => (
                                    Color32::from_rgba_unmultiplied(239, 68, 68, 26),
                                    Color32::from_rgb(190, 58, 58),
                                    "-",
                                ),
                            };
                            egui::Frame::new()
                                .fill(bg)
                                .inner_margin(Margin::symmetric(6, 1))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!("{sign} {}", line.text))
                                                .monospace()
                                                .size(12.0)
                                                .color(fg),
                                        )
                                        .wrap(),
                                    );
                                });
                        }
                    });
            });
        if !open {
            state.version_diff = None;
        }
    }
}

// ---------------------------------------------------------------------------

/// 传输队列弹窗：与云功能设置同一套设计语言（无系统标题栏、圆角卡片、主题色徽标）。
fn transfer_center_dialog(ctx: &egui::Context, theme: &Theme, state: &mut CloudUiState) {
    const WIN_W: f32 = 520.0;
    let pal = CsPal::new(theme);
    let tasks = state.transfers.clone();
    let active = tasks
        .iter()
        .filter(|t| matches!(t.state, TransferTaskState::Running | TransferTaskState::Queued))
        .count();
    let done = tasks.iter().filter(|t| t.state == TransferTaskState::Done).count();
    let failed = tasks.iter().filter(|t| t.state == TransferTaskState::Failed).count();

    let shadow = if is_dark(theme) {
        Color32::from_rgba_unmultiplied(0, 0, 0, 120)
    } else {
        Color32::from_rgba_unmultiplied(37, 99, 235, 40)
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
        .corner_radius(18.0)
        .inner_margin(Margin::same(0))
        .shadow(egui::Shadow {
            offset: [0, 16],
            blur: 44,
            spread: 0,
            color: shadow,
        });

    let mut close_clicked = false;
    let mut clear_clicked = false;
    egui::Window::new("传输队列")
        .id(egui::Id::unique("cloud_transfer_center"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .frame(win_frame)
        .default_width(WIN_W)
        .show(ctx, |ui| {
            ui.set_width(WIN_W);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // ── 头部：图标 + 标题 + 进行中计数 + 关闭 ──
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 20,
                    right: 16,
                    top: 18,
                    bottom: 14,
                })
                .show(ui, |ui| {
                    ui.set_width(WIN_W - 36.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        let (tile, _) = ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
                        ui.painter().rect_filled(tile, CornerRadius::same(11), pal.brand_soft);
                        ui.painter().rect_stroke(
                            tile,
                            CornerRadius::same(11),
                            Stroke::new(1.0, pal.brand_border),
                            StrokeKind::Inside,
                        );
                        paint_dicon(
                            ui.painter(),
                            tile.shrink(10.0),
                            DIcon::Upload,
                            pal.brand,
                            2.0,
                        );
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                            cs_label(ui, "传输队列", 16.5, pal.text, true);
                            let sub = if active > 0 {
                                format!("{active} 个任务进行中 · 共 {} 条记录", tasks.len())
                            } else {
                                format!("当前没有进行中的任务 · 共 {} 条记录", tasks.len())
                            };
                            cs_label(ui, &sub, 11.5, pal.muted_text, false);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if cs_icon_button(ui, &pal, 30.0, true).clicked() {
                                close_clicked = true;
                            }
                        });
                    });
                });
            dialog_divider(ui, WIN_W, pal.border);

            // ── 任务列表 / 空状态 ──
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 20,
                    right: 20,
                    top: 14,
                    bottom: 16,
                })
                .show(ui, |ui| {
                    ui.set_width(WIN_W - 40.0);
                    if tasks.is_empty() {
                        transfer_empty_state(ui, &pal);
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("cloud_transfer_center_list")
                            .max_height(336.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing = vec2(0.0, 8.0);
                                for t in &tasks {
                                    transfer_task_card(ui, &pal, t);
                                }
                            });
                    }
                });
            dialog_divider(ui, WIN_W, pal.border);

            // ── 底栏：统计 + 清除已完成 / 关闭 ──
            egui::Frame::new()
                .fill(if is_dark(theme) {
                    pal.header_bg
                } else {
                    pal.surface_soft
                })
                .inner_margin(Margin {
                    left: 20,
                    right: 20,
                    top: 12,
                    bottom: 14,
                })
                .show(ui, |ui| {
                    ui.set_width(WIN_W - 40.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
                        let stats = if tasks.is_empty() {
                            "暂无任务记录".to_string()
                        } else {
                            format!(
                                "进行中 {active} · 已完成 {done}{}",
                                if failed > 0 {
                                    format!(" · 失败 {failed}")
                                } else {
                                    String::new()
                                }
                            )
                        };
                        cs_label(ui, &stats, 11.5, pal.muted_text, false);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if cs_button(ui, &pal, "关闭", CsBtnKind::Primary, 30.0).clicked() {
                                close_clicked = true;
                            }
                            ui.add_space(8.0);
                            if cs_button(ui, &pal, "清除已完成", CsBtnKind::Outline, 30.0).clicked() {
                                clear_clicked = true;
                            }
                        });
                    });
                });
        });
    if clear_clicked {
        state.clear_finished_transfers();
    }
    if close_clicked {
        state.transfer_panel_open = false;
    }
}

/// 弹窗内横向分隔线（贯穿整窗宽度）。
fn dialog_divider(ui: &mut egui::Ui, width: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    let y = rect.center().y.round() + 0.5;
    ui.painter().line_segment(
        [pos2(rect.left(), y), pos2(rect.right(), y)],
        Stroke::new(1.0, color),
    );
}

/// 传输队列空状态：柔和圆形图标 + 标题 + 说明。
fn transfer_empty_state(ui: &mut egui::Ui, pal: &CsPal) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 176.0), Sense::hover());
    let p = ui.painter().clone();
    let center = pos2(rect.center().x, rect.top() + 56.0);
    p.circle_filled(center, 30.0, pal.surface_soft);
    p.circle_stroke(center, 30.0, Stroke::new(1.0, pal.border));
    paint_dicon(
        &p,
        Rect::from_center_size(center + vec2(0.0, 0.5), vec2(24.0, 24.0)),
        DIcon::History,
        pal.muted_text,
        1.8,
    );
    let title_g = cs_text_galley(ui, "暂无传输任务", 13.5, pal.secondary, true);
    p.galley(
        pos2(
            rect.center().x - title_g.size().x * 0.5,
            rect.top() + 101.0,
        ),
        title_g,
        pal.secondary,
    );
    let desc_g = cs_text_galley(ui, "上传、下载或同步文件时，任务会显示在这里", 11.5, pal.muted_text, false);
    p.galley(
        pos2(
            rect.center().x - desc_g.size().x * 0.5,
            rect.top() + 126.0,
        ),
        desc_g,
        pal.muted_text,
    );
}

/// 单条传输任务卡片：状态图标 + 类型徽标 + 标题 + 右侧状态 + 详情 + 可选进度条。
fn transfer_task_card(ui: &mut egui::Ui, pal: &CsPal, t: &TransferTaskUi) {
    let fg = match t.state {
        TransferTaskState::Running => pal.brand,
        TransferTaskState::Queued => pal.muted_text,
        TransferTaskState::Done => pal.success,
        TransferTaskState::Failed => pal.danger,
        TransferTaskState::Canceled => pal.muted_text,
    };
    let progress = t.progress.filter(|(_, total)| *total > 0);
    let card_h = if progress.is_some() { 76.0 } else { 62.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), card_h), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, CornerRadius::same(12), pal.surface_soft);
    p.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(
            1.0,
            if resp.hovered() {
                pal.border_strong
            } else {
                pal.border
            },
        ),
        StrokeKind::Inside,
    );

    // 左侧状态图标块
    let tile = Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(34.0, 34.0));
    p.rect_filled(tile, CornerRadius::same(10), alpha(fg, if is_dark_ui(pal) { 38 } else { 20 }));
    let icon_rect = tile.shrink(8.0);
    match t.state {
        TransferTaskState::Done => {
            paint_dicon(&p, icon_rect, DIcon::Check, fg, 2.2);
        }
        TransferTaskState::Failed => {
            let st = Stroke::new(1.8, fg);
            let c = icon_rect.center();
            let d = icon_rect.width() * 0.26;
            p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], st);
            p.line_segment([c + vec2(d, -d), c + vec2(-d, d)], st);
        }
        TransferTaskState::Canceled => {
            let c = icon_rect.center();
            let d = icon_rect.width() * 0.26;
            p.line_segment([c + vec2(-d, 0.0), c + vec2(d, 0.0)], Stroke::new(1.8, fg));
        }
        TransferTaskState::Running | TransferTaskState::Queued => {
            let icon = if t.kind.contains("下载") {
                DIcon::Download
            } else if t.kind.contains("上传") {
                DIcon::Upload
            } else {
                DIcon::Refresh
            };
            paint_dicon(&p, icon_rect, icon, fg, 2.0);
        }
    }

    // 右侧状态文字
    let right = rect.right() - 14.0;
    let state_g = cs_text_galley(
        ui,
        t.state.label(),
        11.5,
        if t.state == TransferTaskState::Failed {
            pal.danger
        } else {
            fg
        },
        t.state == TransferTaskState::Running,
    );
    let state_w = state_g.size().x;
    p.galley(
        pos2(right - state_w, rect.top() + 13.0),
        state_g,
        fg,
    );

    // 第一行：类型徽标 + 标题
    let text_x = tile.right() + 11.0;
    let kind_g = cs_text_galley(ui, &t.kind, 10.5, fg, true);
    let badge_w = kind_g.size().x + 12.0;
    let badge = Rect::from_min_size(pos2(text_x, rect.top() + 11.0), vec2(badge_w, 18.0));
    p.rect_filled(badge, CornerRadius::same(6), alpha(fg, if is_dark_ui(pal) { 34 } else { 22 }));
    p.galley(
        pos2(badge.center().x - kind_g.size().x * 0.5, badge.center().y - kind_g.size().y * 0.5),
        kind_g,
        fg,
    );
    let title_x = badge.right() + 7.0;
    let title_max = (right - state_w - 8.0 - title_x).max(40.0);
    let title = ellipsis_galley(ui, &t.title, 13.0, pal.text, title_max);
    let title_y = rect.top() + 21.0 - title.size().y * 0.5;
    p.galley(pos2(title_x, title_y), title.clone(), pal.text);
    p.galley(pos2(title_x + 0.3, title_y), title, pal.text);

    // 第二行：详情 / 进度文字
    let detail = if let Some((done, total)) = progress {
        format!(
            "{} · {:.0}%（{} / {}）",
            t.detail,
            done as f32 / total.max(1) as f32 * 100.0,
            human_size(done),
            human_size(total)
        )
    } else {
        t.detail.clone()
    };
    let detail_max = (right - text_x).max(60.0);
    let detail_g = ellipsis_galley(
        ui,
        &detail,
        11.5,
        if t.state == TransferTaskState::Running {
            pal.secondary
        } else {
            pal.muted_text
        },
        detail_max,
    );
    p.galley(pos2(text_x, rect.top() + 35.0), detail_g, pal.muted_text);

    // 可选进度条
    if let Some((done, total)) = progress {
        let track = Rect::from_min_max(
            pos2(text_x, rect.bottom() - 15.0),
            pos2(right, rect.bottom() - 11.0),
        );
        p.rect_filled(track, CornerRadius::same(2), pal.muted);
        let ratio = (done as f32 / total.max(1) as f32).clamp(0.0, 1.0);
        let fill_w = (track.width() * ratio).max(4.0).min(track.width());
        if ratio > 0.0 {
            let fill = Rect::from_min_size(track.min, vec2(fill_w, track.height()));
            p.rect_filled(fill, CornerRadius::same(2), fg);
        }
    }
}

/// 判断当前配色是否为深色（依据文字亮度，避免额外传 Theme）。
fn is_dark_ui(pal: &CsPal) -> bool {
    pal.text.r() > 200
}
