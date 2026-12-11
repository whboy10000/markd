//! 「插入 Git 图」独立弹窗。
//!
//! 弹窗编辑的是原生 ` ```gitgraph ` 围栏正文，左侧事件列表与右侧实时预览
//! 共用自研的 `markd-ui-gitgraph` 解析与绘制，不经过 Mermaid 渲染器。

use super::*;
use chrono::NaiveDate;

/// 新建时的示例历史：一条主干 + 一条开发分支 + 一次合并。
pub(super) const GIT_GRAPH_SAMPLE: &str = "commit 初始提交\nbranch develop\ncheckout develop\ncommit 功能开发\ncheckout main\nmerge develop 合并 develop\ncolor main #2563EB\ncolor develop #D69E00";

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

/// 本地仓库默认临时目录（Git Init / 关联拉取的目标）。
fn default_local_repo_dir() -> String {
    std::env::temp_dir()
        .join("markd-local-repo")
        .to_string_lossy()
        .to_string()
}

/// 远程仓库默认临时目录（初始化远程 / 关联的源）。
fn default_remote_repo_dir() -> String {
    std::env::temp_dir()
        .join("markd-remote.git")
        .to_string_lossy()
        .to_string()
}

/// 关联时的远程源默认路径：优先用用户实际初始化过的远程目录。
fn preferred_remote_source(d: &GitGraphDialog) -> String {
    if d.remote_init_dir.trim().is_empty() {
        default_remote_repo_dir()
    } else {
        d.remote_init_dir.clone()
    }
}

/// 从画布源码提取本地分支名（含仓库引用 @branch、手工 branch 事件、当前分支）。
/// 空仓库时磁盘没有真实分支引用，但画布源码里仍有 main 等信息，
/// 弹窗必须把它们列出来，否则下拉框显示"（无分支）"。
fn canvas_local_branches(d: &GitGraphDialog) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let graph = crate::render::parse_gitgraph(&d.text);
    // 当前分支优先（用户最可能推它）
    if !graph.current_branch.trim().is_empty() {
        names.push(graph.current_branch.trim().to_string());
    }
    for r in &graph.refs {
        if !r.is_remote
            && !r.name.eq_ignore_ascii_case("head")
            && !names.iter().any(|n| n.eq_ignore_ascii_case(&r.name))
        {
            names.push(r.name.clone());
        }
    }
    // 手工 branch 事件（可能还没落盘成 ref）
    for line in d.text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("branch ")
            && let Some(name) = rest.split_whitespace().next()
            && !name.is_empty()
            && !names.iter().any(|n| n.eq_ignore_ascii_case(name))
        {
            names.push(name.to_string());
        }
    }
    if names.is_empty() {
        names.push("main".to_string());
    }
    names
}

/// 点「增/联/克」按钮时预填默认路径，用户无需手抄目录。
/// 本地仓库目录与远程临时目录自动衔接：关联拉取直接指向两端。
pub(super) fn fill_remote_defaults(d: &mut GitGraphDialog, kind: &str) {
    match kind {
        "add" => {
            if d.remote_name.trim().is_empty() {
                d.remote_name = "origin".to_string();
            }
            if d.remote_url.trim().is_empty() {
                d.remote_url = preferred_remote_source(d);
            }
        }
        "link" => {
            if d.clone_url.trim().is_empty() {
                d.clone_url = preferred_remote_source(d);
            }
            if d.clone_target.trim().is_empty() {
                d.clone_target = if d.repo_path.trim().is_empty() {
                    default_local_repo_dir()
                } else {
                    d.repo_path.clone()
                };
            }
        }
        "clone" => {
            if d.clone_url.trim().is_empty() {
                d.clone_url = preferred_remote_source(d);
            }
            if d.clone_target.trim().is_empty() {
                d.clone_target = default_local_repo_dir();
            }
        }
        _ => {}
    }
}

/// 与思维导图一致的格子按钮：图标在上、文字在下。
fn ribbon_button(ui: &mut egui::Ui, icon: &str, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(60.0, 48.0), egui::Sense::click());
    let visuals = &ui.visuals().widgets;
    let fill = if resp.is_pointer_button_down_on() {
        visuals.active.bg_fill
    } else if resp.hovered() {
        visuals.hovered.bg_fill
    } else {
        visuals.inactive.bg_fill
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(6), fill);
    let fg = if resp.hovered() {
        visuals.hovered.text_color()
    } else {
        visuals.inactive.text_color()
    };
    ui.painter().text(
        rect.center() - egui::vec2(0.0, 8.0),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(16.0),
        fg,
    );
    ui.painter().text(
        rect.center() + egui::vec2(0.0, 14.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.0),
        fg,
    );
    resp.clicked()
}

/// 「远程」页签：把原弹窗里的远程操作平铺到功能区。
/// 上半区是仓库状态与 fetch 时间，下半区是按钮 + 输入框。
fn remote_ribbon(ui: &mut egui::Ui, d: &mut GitGraphDialog, theme: &Theme) {
    let mut fetch_clicked = false;
    let mut pull_clicked = false;

    let repo_display = if d.repo_path.trim().is_empty() {
        "（未初始化/导入仓库）".to_string()
    } else {
        d.repo_path.clone()
    };
    let remotes: Vec<crate::render::RemoteInfo> = if d.repo_path.trim().is_empty() {
        Vec::new()
    } else {
        crate::render::list_remotes(std::path::Path::new(d.repo_path.trim())).unwrap_or_default()
    };

    ui.vertical(|ui| {
        // 格子按钮（图标在上、文字在下），与插入工具栏风格一致；
        // 需要填路径的「增/关联/克隆」点击后弹窗输入。
        ui.horizontal_wrapped(|ui| {
            if ribbon_button(ui, "取", "fetch") {
                fetch_clicked = true;
            }
            if ribbon_button(ui, "拉", "pull") {
                pull_clicked = true;
            }
            if ribbon_button(ui, "推", "push") {
                // 打开推送弹窗，让用户选本地分支 → 远程分支名。
                d.push_dialog_open = true;
                if d.push_local_branch.trim().is_empty() {
                    // 合并磁盘分支与画布分支：空仓库时磁盘没有引用，
                    // 但画布源码里有 main，必须能选到。
                    let mut branches = if d.repo_path.trim().is_empty() {
                        Vec::new()
                    } else {
                        crate::render::list_local_branches(std::path::Path::new(d.repo_path.trim()))
                            .unwrap_or_default()
                    };
                    for b in canvas_local_branches(d) {
                        if !branches.iter().any(|x| x.eq_ignore_ascii_case(&b)) {
                            branches.push(b);
                        }
                    }
                    if let Some(cur) = branches.first() {
                        d.push_local_branch = cur.clone();
                        d.push_remote_branch = cur.clone();
                    }
                }
                if d.push_remote_name.trim().is_empty() {
                    d.push_remote_name = remotes
                        .first()
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| "origin".to_string());
                }
            }
            if ribbon_button(ui, "增", "remote add") {
                d.remote_add_dialog_open = true;
                fill_remote_defaults(d, "add");
            }
            if ribbon_button(ui, "联", "关联拉取") {
                d.link_pull_dialog_open = true;
                fill_remote_defaults(d, "link");
            }
            if ribbon_button(ui, "克", "clone") {
                d.clone_dialog_open = true;
                fill_remote_defaults(d, "clone");
            }
            if ribbon_button(ui, "查", "查看关联") {
                d.remote_view_open = true;
            }
            if ribbon_button(ui, "远", "初始化远程") {
                d.remote_init_open = true;
                if d.remote_init_dir.trim().is_empty() {
                    d.remote_init_dir = default_remote_repo_dir();
                }
            }
        });
        // 状态行
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("仓库：").small());
            ui.label(egui::RichText::new(&repo_display).small().color(theme.accent));
            ui.separator();
            ui.label(
                egui::RichText::new(&d.last_fetch_label)
                    .small()
                    .color(theme.dim),
            );
        });
        let remote_list = if remotes.is_empty() {
            "（无远程）".to_string()
        } else {
            remotes
                .iter()
                .map(|r| format!("{} → {}", r.name, r.url))
                .collect::<Vec<_>>()
                .join("  ·  ")
        };
        ui.label(egui::RichText::new(remote_list).small().color(theme.dim));
    });

    // fetch / pull / push 不需要路径，直接执行。
    if fetch_clicked || pull_clicked {
        let name = remotes
            .first()
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "origin".to_string());
        if fetch_clicked {
            run_remote_op(d, |p| crate::render::fetch(p, &name));
        } else {
            run_remote_op(d, |p| crate::render::pull(p, &name));
        }
    }
}

/// 远程操作弹窗：add / 关联拉取 / clone 共用，填完路径再执行。
fn remote_path_dialogs(ui: &egui::Context, d: &mut GitGraphDialog, theme: &Theme) {
    // 1) remote add：填名称 + 地址
    if d.remote_add_dialog_open {
        let mut open = true;
        let mut name = d.remote_name.clone();
        let mut url = d.remote_url.clone();
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new("添加远程")
            .id(egui::Id::unique("git_graph_remote_add_dialog"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ui, |ui| {
                ui.label("远程名称");
                ui.text_edit_singleline(&mut name);
                ui.label("远程地址（https:// 或本地路径）");
                ui.text_edit_singleline(&mut url);
                ui.separator();
                if ui.button("添加").clicked() {
                    confirm = true;
                }
                if ui.button("取消").clicked() {
                    cancel = true;
                }
            });
        if cancel {
            open = false;
        }
        d.remote_name = name;
        d.remote_url = url;
        d.remote_add_dialog_open = open;
        if confirm {
            let name = d.remote_name.clone();
            let url = d.remote_url.clone();
            run_remote_op(d, |p| crate::render::add_remote(p, &name, &url));
            d.remote_add_dialog_open = false;
        }
    }

    // 2) 关联拉取 / clone：填仓库地址 + 本地目录
    for (is_open, is_link, title) in [
        (&mut d.link_pull_dialog_open, true, "关联远程并拉取"),
        (&mut d.clone_dialog_open, false, "克隆仓库"),
    ] {
        if !*is_open {
            continue;
        }
        let mut open = true;
        let mut source = d.clone_url.clone();
        let mut target = d.clone_target.clone();
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new(title)
            .id(egui::Id::unique(format!("git_graph_path_dialog_{is_link}")))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ui, |ui| {
                ui.label(if is_link {
                    "远程地址（https:// 或本地仓库路径）"
                } else {
                    "仓库地址（https:// 或本地路径）"
                });
                ui.text_edit_singleline(&mut source);
                ui.label("本地目录（不存在则新建；关联拉取时已存在则 fetch）");
                ui.text_edit_singleline(&mut target);
                ui.separator();
                ui.label(
                    egui::RichText::new(if is_link {
                        "将远程内容下载到本地并自动显示；已有本地仓库则关联 + fetch。"
                    } else {
                        "把远程仓库完整克隆到本地目录并自动显示。"
                    })
                    .small()
                    .color(theme.dim),
                );
                if ui.button(title).clicked() {
                    confirm = true;
                }
                if ui.button("取消").clicked() {
                    cancel = true;
                }
            });
        if cancel {
            open = false;
        }
        d.clone_url = source;
        d.clone_target = target;
        *is_open = open;
        if confirm {
            let source = d.clone_url.clone();
            let target = d.clone_target.clone();
            if source.trim().is_empty() {
                d.repo_hint = "请先填写仓库地址".to_string();
            } else if target.trim().is_empty() {
                d.repo_hint = "请填写本地目录路径".to_string();
            } else {
                let dir = std::path::PathBuf::from(target.trim());
                let result = if is_link {
                    crate::render::link_and_pull(source.trim(), &dir, "origin")
                } else {
                    crate::render::clone(source.trim(), &dir)
                };
                match result {
                    Ok(msg) => {
                        d.repo_hint = msg;
                        d.repo_path = dir.to_string_lossy().to_string();
                        d.last_fetch_label = crate::render::last_fetch_label(&dir);
                        if let Ok(graph) = crate::render::load_repo(&dir, 200) {
                            d.text = crate::render::gitgraph_to_source(&graph);
                            d.selected_line = Some(0);
                        }
                    }
                    Err(err) => d.repo_hint = err,
                }
            }
            *is_open = false;
        }
    }
}

/// 「查看关联」弹窗：展示本地仓库与远程仓库的关联关系。
/// 列出每个远程（名称/URL），以及本地分支 → 远程跟踪分支的对应关系与领先/落后。
fn remote_view_dialog(ui: &egui::Context, d: &mut GitGraphDialog, theme: &Theme) {
    if !d.remote_view_open {
        return;
    }
    let mut open = true;
    let mut refresh = false;
    let mut close_clicked = false;

    // 取数据（只读，不改动 d）。
    let (repo_display, remotes, statuses, fetch_label) = if d.repo_path.trim().is_empty() {
        (
            "（未初始化/导入仓库）".to_string(),
            Vec::new(),
            Vec::new(),
            String::new(),
        )
    } else {
        let path = std::path::Path::new(d.repo_path.trim());
        let remotes = crate::render::list_remotes(path).unwrap_or_default();
        let remote_name = remotes
            .first()
            .map(|r| r.name.clone())
            .unwrap_or_else(|| "origin".to_string());
        let statuses = crate::render::track_statuses(path, &remote_name).unwrap_or_default();
        (
            d.repo_path.clone(),
            remotes,
            statuses,
            d.last_fetch_label.clone(),
        )
    };

    egui::Window::new("本地 ↔ 远程 关联关系")
        .id(egui::Id::unique("git_graph_remote_view_dialog"))
        .open(&mut open)
        .resizable(true)
        .default_size(egui::vec2(520.0, 420.0))
        .collapsible(false)
        .show(ui, |ui| {
            ui.label(egui::RichText::new("本地仓库").strong());
            ui.label(egui::RichText::new(&repo_display).small().color(theme.accent));
            ui.label(egui::RichText::new(&fetch_label).small().color(theme.dim));
            ui.separator();

            ui.label(egui::RichText::new("已关联的远程").strong());
            if remotes.is_empty() {
                ui.label(
                    egui::RichText::new("（无远程；点「增」添加，或「关联拉取」下载远程）")
                        .small()
                        .color(theme.dim),
                );
            } else {
                for r in &remotes {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&r.name).small().strong());
                        ui.label(egui::RichText::new("→").small().color(theme.dim));
                        ui.label(egui::RichText::new(&r.url).small());
                    });
                }
            }
            ui.separator();

            ui.label(egui::RichText::new("分支跟踪关系").strong());
            if statuses.is_empty() {
                ui.label(
                    egui::RichText::new("（无分支跟踪信息）")
                        .small()
                        .color(theme.dim),
                );
            } else {
                egui::Grid::new("git_graph_track_grid")
                    .num_columns(4)
                    .spacing(egui::vec2(12.0, 6.0))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("本地分支").small().strong());
                        ui.label(egui::RichText::new("远程跟踪分支").small().strong());
                        ui.label(egui::RichText::new("状态").small().strong());
                        ui.label(egui::RichText::new("提交").small().strong());
                        ui.end_row();
                        for st in &statuses {
                            ui.label(egui::RichText::new(&st.local).small());
                            ui.label(egui::RichText::new(&st.remote).small());
                            let (state, color) = if st.ahead == 0 && st.behind == 0 {
                                ("已同步".to_string(), theme.accent)
                            } else if st.behind == 0 {
                                (format!("领先 ↑{}", st.ahead), theme.accent)
                            } else if st.ahead == 0 {
                                (format!("落后 ↓{}", st.behind), egui::Color32::from_rgb(0xA0, 0x55, 0x9E))
                            } else {
                                (
                                    format!("偏离 ↑{} ↓{}", st.ahead, st.behind),
                                    egui::Color32::from_rgb(0xA0, 0x55, 0x9E),
                                )
                            };
                            ui.label(egui::RichText::new(state).small().color(color));
                            let ids = format!(
                                "{} → {}",
                                &st.local_oid.to_string()[..7.min(st.local_oid.to_string().len())],
                                st.remote_oid
                                    .map(|o| o.to_string()[..7.min(o.to_string().len())].to_string())
                                    .unwrap_or_else(|| "无".to_string())
                            );
                            ui.label(egui::RichText::new(ids).small().color(theme.dim));
                            ui.end_row();
                        }
                    });
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("刷新").clicked() {
                    refresh = true;
                }
                if ui.button("关闭").clicked() {
                    close_clicked = true;
                }
            });
        });
    if close_clicked {
        open = false;
    }
    d.remote_view_open = open;
    // 「刷新」重新读取仓库状态到画布与状态栏。
    if refresh && !d.repo_path.trim().is_empty() {
        let path = std::path::PathBuf::from(d.repo_path.trim());
        d.last_fetch_label = crate::render::last_fetch_label(&path);
        if let Ok(graph) = crate::render::load_repo(&path, 200) {
            d.text = crate::render::gitgraph_to_source(&graph);
            d.selected_line = Some(0);
        }
        d.repo_hint = "关联关系已刷新".to_string();
    }
}

/// 「初始化远程仓库」弹窗：建裸仓库，并与当前本地仓库关联。
/// 这样本地空仓库和远程空仓库就连通了，之后画提交就能 push 同步。
fn remote_init_dialog(ui: &egui::Context, d: &mut GitGraphDialog, theme: &Theme) {
    if !d.remote_init_open {
        return;
    }
    let mut open = true;
    let mut dir = d.remote_init_dir.clone();
    let mut confirm = false;
    let mut cancel = false;
    egui::Window::new("初始化远程仓库")
        .id(egui::Id::unique("git_graph_remote_init_dialog"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .show(ui, |ui| {
            ui.label("远程仓库目录（将创建为裸仓库，不存在会自动新建）");
            ui.text_edit_singleline(&mut dir);
            ui.separator();
            ui.label(
                egui::RichText::new("创建后会自动关联到当前本地仓库（origin）。")
                    .small()
                    .color(theme.dim),
            );
            ui.horizontal(|ui| {
                if ui.button("创建并关联").clicked() {
                    confirm = true;
                }
                if ui.button("取消").clicked() {
                    cancel = true;
                }
            });
        });
    d.remote_init_dir = dir.clone();
    if cancel {
        open = false;
    }
    if confirm {
        let target = std::path::PathBuf::from(d.remote_init_dir.trim());
        if d.remote_init_dir.trim().is_empty() {
            d.repo_hint = "请填写远程仓库目录".to_string();
        } else {
            match crate::render::init_bare_repo(&target) {
                Ok(msg) => {
                    let mut hint = msg;
                    // 当前有关联的本地仓库时，自动把新裸仓库关联为 origin。
                    if !d.repo_path.trim().is_empty() {
                        match crate::render::add_remote(
                            std::path::Path::new(d.repo_path.trim()),
                            "origin",
                            target.to_string_lossy().as_ref(),
                        ) {
                            Ok(link) => hint.push_str(&format!("；{link}")),
                            Err(err) => hint.push_str(&format!("；自动关联失败：{err}")),
                        }
                    } else {
                        hint.push_str("；请再点「Git Init」初始化本地仓库并关联");
                    }
                    d.repo_hint = hint;
                    // 关联成功后必须重新读取仓库：画布显示的是 d.text 源码快照，
                    // 不 reload 就看不到刚 fetch 出来的 origin/* 远程分支。
                    if !d.repo_path.trim().is_empty() {
                        let path = std::path::PathBuf::from(d.repo_path.trim());
                        d.last_fetch_label = crate::render::last_fetch_label(&path);
                        match crate::render::load_repo(&path, 200) {
                            Ok(graph) => {
                                d.text = crate::render::gitgraph_to_source(&graph);
                                d.selected_line = Some(0);
                            }
                            Err(_) => {
                                // 本地+远程都是空仓库（还没有提交）：画一个虚拟的
                                // "初始化仓库"节点，同时挂 main 与 origin/main 标记，
                                // 让用户看出两端已就位并关联。
                                d.text = crate::render::empty_repo_source("main", "origin", "main");
                                d.selected_line = Some(0);
                            }
                        }
                    }
                }
                Err(err) => d.repo_hint = err,
            }
        }
        open = false;
    }
    d.remote_init_open = open;
}

/// 「推送分支」弹窗：选本地分支 + 远程分支名，支持改名推送。
fn push_dialog(ui: &egui::Context, d: &mut GitGraphDialog, theme: &Theme) {
    if !d.push_dialog_open {
        return;
    }
    let mut open = true;
    let mut local = d.push_local_branch.clone();
    let mut remote_branch = d.push_remote_branch.clone();
    let mut remote_name = d.push_remote_name.clone();
    let mut confirm = false;
    let mut cancel = false;

    // 与按钮预填同源：磁盘分支 + 画布源码分支（空仓库时磁盘无引用）。
    let mut branches = if d.repo_path.trim().is_empty() {
        Vec::new()
    } else {
        crate::render::list_local_branches(std::path::Path::new(d.repo_path.trim()))
            .unwrap_or_default()
    };
    for b in canvas_local_branches(d) {
        if !branches.iter().any(|x| x.eq_ignore_ascii_case(&b)) {
            branches.push(b);
        }
    }

    egui::Window::new("推送分支到远程")
        .id(egui::Id::unique("git_graph_push_dialog"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .show(ui, |ui| {
            ui.label("本地分支");
            egui::ComboBox::from_id_salt("push_local_branch")
                .selected_text(if local.is_empty() { "（无分支）" } else { &local })
                .show_ui(ui, |ui| {
                    for b in &branches {
                        if ui
                            .selectable_value(&mut local, b.clone(), b)
                            .clicked()
                        {
                            // 改选本地分支时，远程名跟着变（除非用户已手动改过）
                            if remote_branch == d.push_remote_branch {
                                remote_branch = b.clone();
                            }
                        }
                    }
                });
            ui.label("远程名称");
            ui.text_edit_singleline(&mut remote_name);
            ui.label("推送到远程的分支名（可与本地不同）");
            ui.text_edit_singleline(&mut remote_branch);
            ui.separator();
            ui.label(
                egui::RichText::new("推送前会先把画布上未落盘的提交写入磁盘。")
                    .small()
                    .color(theme.dim),
            );
            ui.horizontal(|ui| {
                if ui.button("推送").clicked() {
                    confirm = true;
                }
                if ui.button("取消").clicked() {
                    cancel = true;
                }
            });
        });

    d.push_local_branch = local.clone();
    d.push_remote_branch = remote_branch.clone();
    d.push_remote_name = remote_name.clone();
    if cancel {
        open = false;
    }
    if confirm {
        if d.repo_path.trim().is_empty() {
            d.repo_hint = "请先 Git Init 或导入仓库".to_string();
        } else if local.trim().is_empty() || remote_branch.trim().is_empty() {
            d.repo_hint = "请填写本地分支与远程分支名".to_string();
        } else {
            let path = std::path::PathBuf::from(d.repo_path.trim());
            let source = d.text.clone();
            // 先把画布未落盘的提交/分支重放到磁盘
            match crate::render::sync_pending_commits(&path, &source) {
                Ok(0) => {}
                Ok(n) => d.repo_hint = format!("已将画布上 {n} 个事件写入磁盘，准备 push…"),
                Err(err) => {
                    d.repo_hint = err;
                    d.push_dialog_open = false;
                    return;
                }
            }
            let rb = remote_branch.clone();
            let lb = local.clone();
            let rn = remote_name.clone();
            run_remote_op(d, |p| crate::render::push_to(p, &rn, &lb, &rb));
        }
        open = false;
    }
    d.push_dialog_open = open;
}

fn is_color_directive_for(line: &str, name: &str) -> bool {
    let Some(rest) = line.trim().strip_prefix("color ") else {
        return false;
    };
    rest.split_whitespace()
        .next()
        .is_some_and(|n| n.eq_ignore_ascii_case(name))
}

/// 从源码里读出所有车道名：main 永远在，branch 行追加。
fn lane_names(text: &str) -> Vec<String> {
    let mut names = vec!["main".to_string()];
    for line in lines(text) {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        if lower.starts_with("branch ") {
            let name = trimmed[7..]
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string();
            if !name.is_empty() && !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                names.push(name);
            }
        }
    }
    names
}

/// 底部状态条口径：提交数含合并点，分支数含 main。
fn event_stats(text: &str) -> (usize, usize) {
    let commits = lines(text)
        .iter()
        .filter(|l| {
            let x = l.trim().to_lowercase();
            x.starts_with("@commit ") || x.starts_with("commit") || x.starts_with("merge ")
        })
        .count();
    (commits, lane_names(text).len())
}

/// 把 YYYY-MM-DD 日期框转成闭区间 Unix 秒；起始取 00:00:00，结束取 23:59:59。
pub(crate) fn parse_date_range(
    since: &str,
    until: &str,
) -> Result<(Option<i64>, Option<i64>), String> {
    fn one(s: &str, end_of_day: bool) -> Result<Option<i64>, String> {
        let s = s.trim();
        if s.is_empty() {
            return Ok(None);
        }
        let date = NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .map_err(|_| format!("日期「{s}」应写成 YYYY-MM-DD"))?;
        let time = if end_of_day {
            date.and_hms_opt(23, 59, 59)
        } else {
            date.and_hms_opt(0, 0, 0)
        }
        .ok_or_else(|| format!("日期「{s}」无效"))?;
        Ok(Some(time.and_utc().timestamp()))
    }
    Ok((one(since, false)?, one(until, true)?))
}

/// 选一个本地仓库目录，读提交历史并转成可继续编辑的 DAG 源码。
fn import_repo(d: &mut GitGraphDialog) {
    let (since, until) = match parse_date_range(&d.since_date, &d.until_date) {
        Ok(bounds) => bounds,
        Err(err) => {
            d.repo_hint = err;
            return;
        }
    };
    let Some(dir) = rfd::FileDialog::new()
        .set_title("选择 Git 仓库目录")
        .pick_folder()
    else {
        d.repo_hint = "已取消选择".to_string();
        return;
    };
    d.repo_path = dir.to_string_lossy().to_string();
    d.last_fetch_label = crate::render::last_fetch_label(&dir);
    match crate::render::load_repo_filtered(&dir, 200, since, until) {
        Ok(graph) => {
            let count = graph.commits.len();
            d.text = crate::render::gitgraph_to_source(&graph);
            d.selected_line = Some(0);
            let range = match (
                d.since_date.trim().is_empty(),
                d.until_date.trim().is_empty(),
            ) {
                (false, false) => format!("（{} ~ {}）", d.since_date.trim(), d.until_date.trim()),
                (false, true) => format!("（{} 起）", d.since_date.trim()),
                (true, false) => format!("（{} 止）", d.until_date.trim()),
                (true, true) => String::new(),
            };
            d.repo_hint = format!("{} · 已读取 {count} 个提交{range}", dir.display());
        }
        Err(err) => d.repo_hint = format!("读取失败：{err}"),
    }
}

/// 执行远程操作并刷新图与提示。path 为空时提示先导入仓库。
fn run_remote_op(
    d: &mut GitGraphDialog,
    op: impl FnOnce(&std::path::Path) -> Result<String, String>,
) {
    if d.repo_path.trim().is_empty() {
        // 画布里若还带着 origin/* 引用，说明之前关联过仓库只是路径丢了，
        // 给出可操作的恢复提示；否则就是纯画布编辑，还没关联任何仓库。
        let has_remote_ref = d.text.lines().any(|l| {
            l.trim_start().starts_with("@branch origin/")
                || l.trim_start().starts_with("branch origin/")
        });
        d.repo_hint = if has_remote_ref {
            "画布数据来自已关联的仓库，但本地路径已丢失；请点「导入仓库」重新选择该本地目录后再 push".to_string()
        } else {
            "当前没有关联仓库：请先点「Git Init」初始化，或「关联拉取」连接远程仓库".to_string()
        };
        return;
    }
    let path = std::path::PathBuf::from(d.repo_path.trim());
    match op(&path) {
        Ok(msg) => {
            d.repo_hint = msg;
            d.last_fetch_label = crate::render::last_fetch_label(&path);
            // 操作后重新读取，让 ahead/behind 与远程 ref 立即刷新。
            if let Ok(graph) = crate::render::load_repo(&path, 200) {
                d.text = crate::render::gitgraph_to_source(&graph);
                d.selected_line = Some(0);
            }
        }
        Err(err) => d.repo_hint = err,
    }
}

/// 源码里已有的分支：main 排最前，其余按出现顺序。
pub(crate) fn branch_names(d: &GitGraphDialog) -> Vec<String> {
    let graph = crate::render::parse_gitgraph(&d.text);
    let mut names: Vec<String> = graph.refs.into_iter().map(|r| r.name).collect();
    names.sort_by(|a, b| {
        let a_main = a.eq_ignore_ascii_case("main");
        let b_main = b.eq_ignore_ascii_case("main");
        b_main.cmp(&a_main)
    });
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

/// 初始化画布：清空当前图，只留一个 main 根节点。
pub(crate) fn git_init(d: &mut GitGraphDialog) {
    d.text = "commit 初始化仓库".to_string();
    d.selected_line = Some(0);
    d.selected_commit = Some(0);
    d.editing_line = None;
    d.edit_buffer.clear();
    d.add_name.clear();
    d.add_message.clear();
    d.detail_message = "初始化仓库".to_string();
    d.detail_author.clear();
    d.detail_time.clear();
    d.tooltip_pos = None;
    d.tooltip_until = None;
    d.repo_hint.clear();
    // 画布初始化后不再对应任何磁盘仓库，清掉旧路径，
    // 避免远程操作误作用到上一次导入的仓库。
    d.repo_path.clear();
    d.last_fetch_label.clear();
    d.checkout_picker_open = false;
    d.merge_picker_open = false;
    d.branch_picker_open = false;
    d.rebase_picker_open = false;
}

/// checkout 是全局状态变更，必须放在所有事件之后，否则后面的事件会把它覆盖。
/// color 指令只是样式，插在它们前面即可。
pub(crate) fn append_checkout(d: &mut GitGraphDialog, name: &str) {
    insert_event(d, format!("checkout {name}"));
}

/// 合并的源分支候选：排除当前分支，否则 `merge main` 只会生成普通提交。
pub(crate) fn merge_candidates(d: &GitGraphDialog) -> Vec<String> {
    let current = crate::render::parse_gitgraph(&d.text).current_branch;
    branch_names(d)
        .into_iter()
        .filter(|name| !name.eq_ignore_ascii_case(&current))
        .collect()
}

pub(crate) fn append_merge(d: &mut GitGraphDialog, source: &str, message: &str) {
    let msg = if message.trim().is_empty() {
        "合并"
    } else {
        message.trim()
    };
    insert_event(d, format!("merge {source} {msg}"));
}

/// 把 source 分支变基到 target 之上：重接分支链后写回 DAG 源码。
/// 返回人类可读的结果提示；失败时保持源码不变。
pub(crate) fn apply_rebase(d: &mut GitGraphDialog, source: &str, target: &str) -> String {
    let graph = crate::render::parse_gitgraph(&d.text);
    match crate::render::rebase_graph(&graph, source, target) {
        Ok(result) => {
            if result.replayed == 0 {
                format!("「{source}」已基于「{target}」最新提交，无需变基")
            } else {
                d.text = crate::render::gitgraph_to_source(&result.graph);
                d.selected_line = Some(0);
                d.selected_commit = result.graph.ref_commit(source);
                d.detail_message.clear();
                d.detail_author.clear();
                d.detail_time.clear();
                d.tooltip_pos = None;
                d.tooltip_until = None;
                format!(
                    "已把「{source}」的 {} 个提交变基到「{target}」之上",
                    result.replayed
                )
            }
        }
        Err(err) => err,
    }
}

/// 压缩分支最近 N 个提交为一个，写回画布源码。
/// 返回人类可读结果提示；失败时源码不变。
pub(crate) fn apply_squash(
    d: &mut GitGraphDialog,
    branch: &str,
    count: usize,
    message: &str,
) -> String {
    let graph = crate::render::parse_gitgraph(&d.text);
    match crate::render::squash_commits(&graph, branch, count, message) {
        Ok(result) => {
            d.text = crate::render::gitgraph_to_source(&result.graph);
            d.selected_line = Some(0);
            d.selected_commit = result.graph.ref_commit(branch);
            d.detail_message.clear();
            d.detail_author.clear();
            d.detail_time.clear();
            d.tooltip_pos = None;
            d.tooltip_until = None;
            format!("已把「{branch}」最近 {} 个提交压缩为 1 个", result.squashed)
        }
        Err(err) => err,
    }
}

/// 把 source 分支快进合并进 target（target 已是 source 祖先时）。
/// 返回是否成功快进。
pub(crate) fn apply_fast_forward(d: &mut GitGraphDialog, source: &str, target: &str) -> bool {
    let graph = crate::render::parse_gitgraph(&d.text);
    let Some(merged) = crate::render::fast_forward_merge(&graph, source, target) else {
        return false;
    };
    d.text = crate::render::gitgraph_to_source(&merged);
    d.selected_line = Some(0);
    true
}

/// 给当前选中的提交打版本标签。
pub(crate) fn append_tag(d: &mut GitGraphDialog, version: &str) {
    let Some(version) = version.trim().split_whitespace().next() else {
        return;
    };
    let Some(idx) = d.selected_commit else {
        return;
    };
    let graph = crate::render::parse_gitgraph(&d.text);
    let Some(commit) = graph.commits.get(idx) else {
        return;
    };
    insert_event(d, format!("@tag {} {}", commit.id, version));
}

/// 新分支必须从选中的源分支延伸：先切到源分支，再创建分支。
pub(crate) fn append_branch(d: &mut GitGraphDialog, name: &str, source: &str) {
    let source = if source.trim().is_empty() {
        "main"
    } else {
        source.trim()
    };
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    if !crate::render::parse_gitgraph(&d.text)
        .current_branch
        .eq_ignore_ascii_case(source)
    {
        insert_event(d, format!("checkout {source}"));
    }
    insert_event(d, format!("branch {name}"));
}

/// 所有快捷事件都追加到事件流末尾（color 样式行之前）。
/// 大纲里的选中行只用于编辑/删除，不能当插入点——否则新提交会插到旧事件中间，
/// 当前分支状态被后面的 checkout 覆盖，看起来就像提交没跟上。
fn insert_event(d: &mut GitGraphDialog, event: String) {
    let mut ls = lines(&d.text);
    let at = ls
        .iter()
        .position(|l| l.trim().to_lowercase().starts_with("color "))
        .unwrap_or(ls.len());
    ls.insert(at, event);
    d.selected_line = Some(at);
    d.text = ls.join("\n");
}

/// 提交动作按「提交模式」分流：
/// - 画布编辑模式：只往源码插一行，纯画图，不碰磁盘；
/// - 真实仓库模式：做真实 git commit 并刷新画布显示本地+远程。
pub(crate) fn commit_action(
    d: &mut GitGraphDialog,
    message: &str,
    author: &str,
    time: &str,
    id: &str,
) {
    if !d.commit_mode_real {
        // 画布模式：把四个字段写进同一行源码（| 分隔），UI 显示时各归其位。
        let clean = |s: &str| s.trim().replace('|', " ");
        let line = format!(
            "commit {}|{}|{}|{}",
            clean(message),
            clean(author),
            clean(time),
            clean(id)
        );
        insert_event(d, line);
        d.repo_hint = "画布模式：已添加到源码（未写入磁盘仓库）".to_string();
        return;
    }
    if d.repo_path.trim().is_empty() {
        d.repo_hint = "真实仓库模式需要先「Git Init」初始化或「导入仓库」".to_string();
        return;
    }
    let path = std::path::PathBuf::from(d.repo_path.trim());
    match crate::render::commit_to_repo(&path, message) {
        Ok(msg) => {
            d.repo_hint = format!("仓库模式：{msg}");
            // 真实提交后重新读取仓库：画布显示本地 + 远程真实状态。
            if let Ok(graph) = crate::render::load_repo(&path, 200) {
                d.text = crate::render::gitgraph_to_source(&graph);
                d.selected_line = Some(0);
            }
        }
        Err(err) => d.repo_hint = err,
    }
}

/// 打开提交弹窗，并预填默认值：说明沿用输入框、作者取系统用户、
/// 时间取当前、ID 随机 8 位。
fn open_commit_dialog(d: &mut GitGraphDialog) {
    d.commit_dialog_open = true;
    if d.commit_dialog_message.trim().is_empty() && !d.add_message.trim().is_empty() {
        d.commit_dialog_message = d.add_message.trim().to_string();
    }
    if d.commit_dialog_message.trim().is_empty() {
        d.commit_dialog_message = "新提交".to_string();
    }
    if d.commit_dialog_author.trim().is_empty() {
        d.commit_dialog_author = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_else(|_| "Markd 用户".to_string());
    }
    if d.commit_dialog_time.trim().is_empty() {
        d.commit_dialog_time = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    }
    if d.commit_dialog_id.trim().is_empty() {
        d.commit_dialog_id = crate::render::random_commit_id();
    }
}

/// 提交弹窗：填写说明 / 作者 / 时间 / ID 后提交。
fn commit_dialog(ui: &egui::Context, d: &mut GitGraphDialog, theme: &Theme) {
    if !d.commit_dialog_open {
        return;
    }
    let mut open = true;
    let mut msg = d.commit_dialog_message.clone();
    let mut author = d.commit_dialog_author.clone();
    let mut time = d.commit_dialog_time.clone();
    let mut id = d.commit_dialog_id.clone();
    let mut confirm = false;
    let mut cancel = false;
    let mut regen = false;
    egui::Window::new("新建提交")
        .id(egui::Id::unique("git_graph_commit_dialog"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .show(ui, |ui| {
            ui.label("提交说明");
            ui.text_edit_singleline(&mut msg);
            ui.label("提交作者");
            ui.text_edit_singleline(&mut author);
            ui.label("提交时间（YYYY-MM-DD HH:MM）");
            ui.text_edit_singleline(&mut time);
            ui.label("提交 ID（8 位数字字母，画布展示用）");
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut id);
                if ui.button("换一个").clicked() {
                    regen = true;
                }
            });
            ui.separator();
            ui.label(
                egui::RichText::new(if d.commit_mode_real {
                    "仓库模式：作者/时间取仓库配置，ID 由 git 生成；此处填写仅画布可见。"
                } else {
                    "画布模式：以上四项都会写入画布源码，不会写入磁盘仓库。"
                })
                .small()
                .color(theme.dim),
            );
            ui.horizontal(|ui| {
                if ui.button("提交").clicked() {
                    confirm = true;
                }
                if ui.button("取消").clicked() {
                    cancel = true;
                }
            });
        });
    if regen {
        id = crate::render::random_commit_id();
    }
    d.commit_dialog_message = msg.clone();
    d.commit_dialog_author = author.clone();
    d.commit_dialog_time = time.clone();
    d.commit_dialog_id = id.clone();
    if confirm {
        if msg.trim().is_empty() {
            d.repo_hint = "提交说明不能为空".to_string();
        } else {
            commit_action(d, &msg, &author, &time, &id);
            // 提交后清空，下次打开重新生成默认值
            d.commit_dialog_message.clear();
            d.commit_dialog_id.clear();
        }
        open = false;
    } else if cancel {
        open = false;
    }
    d.commit_dialog_open = open;
}

fn commit_edit(d: &mut GitGraphDialog) {
    let Some(i) = d.editing_line else {
        return;
    };
    let mut ls = lines(&d.text);
    if let Some(line) = ls.get_mut(i) {
        *line = d.edit_buffer.trim().to_string();
        d.text = ls.join("\n");
    }
    d.editing_line = None;
    d.edit_buffer.clear();
}

fn remove_selected(d: &mut GitGraphDialog) {
    let Some(i) = d.selected_line else {
        return;
    };
    let mut ls = lines(&d.text);
    if i >= ls.len() {
        return;
    }
    ls.remove(i);
    d.selected_line = Some(i.saturating_sub(1).min(ls.len().saturating_sub(1)));
    d.text = ls.join("\n");
}

fn apply_lane_color(d: &mut GitGraphDialog) {
    let name = d.lane_name.trim();
    if name.is_empty() {
        return;
    }
    let [r, g, b] = d.lane_rgb;
    let directive = format!("color {name} #{r:02X}{g:02X}{b:02X}");
    let mut ls = lines(&d.text);
    ls.retain(|l| !is_color_directive_for(l, name));
    ls.push(directive);
    d.text = ls.join("\n");
}

/// 在选中的提交之后追加一个新提交：更新分支引用，并把选中态移到新节点。
pub(crate) fn insert_commit_after_selected(d: &mut GitGraphDialog) {
    let Some(idx) = d.selected_commit else {
        return;
    };
    let graph = crate::render::parse_gitgraph(&d.text);
    // 当前分支存在时永远从它的 tip 继续，即使画布上选中的是 main 的节点；
    // 没有当前分支信息才退回选中提交。
    let parent_idx = graph.ref_commit(&graph.current_branch).unwrap_or(idx);
    let Some(parent) = graph.commits.get(parent_idx) else {
        return;
    };
    let parent_id = parent.id.clone();
    // 一个提交可能同时挂着 main 和刚建好还没提交的分支引用。
    // 优先推进当前分支；否则按车道选，避免在 main 上提交误伤其它分支。
    let layout = crate::render::assign_lanes(&graph);
    let lane = layout.lanes.get(parent_idx).copied().unwrap_or(0);
    let here: Vec<&str> = graph
        .refs
        .iter()
        .filter(|r| r.commit == parent_idx)
        .map(|r| r.name.as_str())
        .collect();
    let is_main =
        |name: &str| name.eq_ignore_ascii_case("main") || name.eq_ignore_ascii_case("master");
    let target = here
        .iter()
        .copied()
        .find(|n| n.eq_ignore_ascii_case(&graph.current_branch))
        .or_else(|| {
            if lane == 0 {
                here.iter().copied().find(|n| is_main(n))
            } else {
                here.iter().copied().find(|n| !is_main(n))
            }
        })
        .or_else(|| here.first().copied());
    let moving_refs: Vec<String> = target.into_iter().map(str::to_string).collect();

    let mut id = format!("n{}", graph.commits.len());
    while graph.id_index(&id).is_some() {
        id.push('x');
    }
    let message = if d.add_message.trim().is_empty() {
        "新提交"
    } else {
        d.add_message.trim()
    };
    let author = if d.detail_author.trim().is_empty() {
        "本地"
    } else {
        d.detail_author.trim()
    };
    let time = if d.detail_time.trim().is_empty() {
        "刚刚"
    } else {
        d.detail_time.trim()
    };

    let mut out = lines(&crate::render::gitgraph_to_source(&graph));
    let moved = if moving_refs.is_empty() {
        vec!["main".to_string()]
    } else {
        moving_refs
    };
    out.retain(|l| {
        let lower = l.trim().to_lowercase();
        !moved
            .iter()
            .any(|name| lower.starts_with(&format!("@branch {} ", name.to_lowercase())))
    });
    out.push(format!("@commit {id}|{author}|{time}|{message}"));
    out.push(format!("@parent {id} {parent_id}"));
    for name in &moved {
        out.push(format!("@branch {name} {id}"));
    }

    d.text = out.join("\n");
    d.selected_commit = Some(graph.commits.len());
    d.detail_message = message.to_string();
    d.detail_author = author.to_string();
    d.detail_time = time.to_string();
}

fn clean_detail(s: &str) -> String {
    s.replace('|', " ").replace(['\r', '\n'], " ")
}

/// 把详情面板里的三个字段写回 @commit 行；手工事件图会先整体转成 DAG 源码。
pub(crate) fn apply_commit_detail(d: &mut GitGraphDialog) {
    let Some(idx) = d.selected_commit else {
        return;
    };
    let graph = crate::render::parse_gitgraph(&d.text);
    let Some(commit) = graph.commits.get(idx) else {
        return;
    };
    let id = commit.id.clone();
    let prefix = format!("@commit {id}|");
    let replacement = format!(
        "@commit {}|{}|{}|{}",
        id,
        clean_detail(&d.detail_author),
        clean_detail(&d.detail_time),
        clean_detail(&d.detail_message)
    );
    let mut ls = lines(&d.text);
    if let Some(pos) = ls.iter().position(|l| l.trim().starts_with(&prefix)) {
        ls[pos] = replacement;
    } else {
        let mut converted = lines(&crate::render::gitgraph_to_source(&graph));
        if let Some(pos) = converted.iter().position(|l| l.trim().starts_with(&prefix)) {
            converted[pos] = replacement;
            ls = converted;
        }
    }
    d.text = ls.join("\n");
}

impl MarkdApp {
    /// 新建 Git 图：给一段能直接渲染的示例历史，用户在此基础上增删改。
    pub(crate) fn open_git_graph_dialog(&mut self) {
        let seq = self.git_graph_dialog.open_seq.wrapping_add(1);
        self.git_graph_dialog = GitGraphDialog {
            open: true,
            text: GIT_GRAPH_SAMPLE.to_string(),
            selected_line: Some(0),
            lane_name: "main".to_string(),
            lane_rgb: [37, 99, 235],
            outline_open: true,
            insert_panel_open: true,
            detached: true,
            geometry_applied: false,
            open_seq: seq,
            ..Default::default()
        };
    }

    /// 编辑文档里已有的原生 Git 图块；找不到就不打开。
    pub(crate) fn open_git_graph_dialog_for(&mut self, idx: usize) {
        let Some(crate::ast::Block::Diagram { kind, code, .. }) = self.doc.blocks.get(idx) else {
            return;
        };
        if *kind != crate::ast::DiagramKind::GitGraph {
            return;
        }
        let code = code.clone();
        let seq = self.git_graph_dialog.open_seq.wrapping_add(1);
        self.git_graph_dialog = GitGraphDialog {
            open: true,
            text: code,
            selected_line: Some(0),
            lane_name: "main".to_string(),
            lane_rgb: [37, 99, 235],
            outline_open: true,
            insert_panel_open: true,
            target_block: Some(idx),
            detached: true,
            geometry_applied: false,
            open_seq: seq,
            ..Default::default()
        };
    }

    /// 确认：把事件序列写成原生 ```gitgraph 围栏。
    pub(crate) fn confirm_git_graph_dialog(&mut self) {
        let body = self.git_graph_dialog.text.trim().to_string();
        let has_commit = body.lines().any(|l| {
            let x = l.trim().to_lowercase();
            x.starts_with("@commit ") || x.starts_with("commit") || x.starts_with("merge ")
        });
        if !has_commit {
            self.status = "Git 图至少需要一个提交或合并事件".to_string();
            return;
        }
        let source = format!("```gitgraph\n{body}\n```");
        if let Some(idx) = self.git_graph_dialog.target_block {
            if matches!(
                self.doc.blocks.get(idx),
                Some(crate::ast::Block::Diagram {
                    kind: crate::ast::DiagramKind::GitGraph,
                    ..
                })
            ) {
                self.doc.record();
                self.doc.edit_block(idx, &source);
                self.editor.active = idx;
                self.on_changed();
                self.status = "Git 图已更新".to_string();
            } else {
                editor::insert_rendered_block(&mut self.doc, &mut self.editor, &source);
                self.on_changed();
                self.status = "原 Git 图块已经不在了，改为插入新的一块".to_string();
            }
        } else {
            editor::insert_rendered_block(&mut self.doc, &mut self.editor, &source);
            self.on_changed();
            self.status = "已插入 Git 图：点这一块右上「编辑」可继续改".to_string();
        }
        self.git_graph_dialog.open = false;
    }

    /// Git 图编辑器始终以 eframe 子 viewport 打开，可直接拖到主窗口之外。
    /// `detached` 保留为内部/测试开关：测试需要检查主 ctx 的形状时才临时置 false。
    pub(crate) fn show_git_graph_dialog(&mut self, ctx: &egui::Context) {
        if !self.git_graph_dialog.open {
            return;
        }
        enum Op {
            Confirm,
            Cancel,
        }
        let mut op: Option<Op> = None;
        let mut close_child = false;
        let detached = self.git_graph_dialog.detached;
        let saved_pos = self.config.git_graph_window_pos;
        let saved_size = self.config.git_graph_window_size;
        let apply_geometry = !self.git_graph_dialog.geometry_applied;
        let applied_this_frame = apply_geometry;
        let mut remembered_pos: Option<[f32; 2]> = None;
        let mut remembered_size: Option<[f32; 2]> = None;
        {
            let theme = &self.theme;
            let d = &mut self.git_graph_dialog;
            let seq = d.open_seq;
            // 先抄出 open：content 闭包会独占 &mut d，后面还要把 X 关闭结果写回。
            let mut open_flag = d.open;

            let mut content = |ui: &mut egui::Ui| {
                // 先记下窗口真实可用区。egui 在内容溢出时会用 `max_rect |= min_rect`
                // 把 ui.max_rect() 撑大；Git Init 后右侧「节点详情」面板变高正是这种情况。
                // 底部按钮若按渲染后的 max_rect 定位就会被推到可视区之外（表现为消失）。
                let window_rect = ui.max_rect();

                // 标题行：左侧标题，右侧关闭。
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Git 图").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("✕").size(15.0)).frame(false),
                            )
                            .on_hover_text("关闭")
                            .clicked()
                        {
                            op = Some(Op::Cancel);
                        }
                    });
                });
                ui.separator();

                // 页签居中，与思维导图一致：开始 / 样式 / 插入 / 导出。
                ui.horizontal(|ui| {
                    let labels = ["开始", "样式", "插入", "远程", "导出"];
                    let width = labels.len() as f32 * 78.0;
                    ui.add_space(((ui.available_width() - width) * 0.5).max(0.0));
                    for (i, label) in labels.iter().enumerate() {
                        let resp =
                            ui.add(egui::Button::new(egui::RichText::new(*label)).frame(false));
                        if resp.clicked() {
                            d.ribbon_tab = i;
                        }
                        if d.ribbon_tab == i {
                            let r = resp.rect;
                            ui.painter().line_segment(
                                [
                                    egui::pos2(r.left(), r.bottom()),
                                    egui::pos2(r.right(), r.bottom()),
                                ],
                                egui::Stroke::new(2.0, theme.accent),
                            );
                        }
                        ui.add_space(12.0);
                    }
                });
                ui.separator();

                // 顶部功能区：图标在上、文字在下的格子按钮，整行居中。
                // 不能用 horizontal_centered：它会吃掉剩余高度，把下面两个面板标题挤出可视区。
                let estimated_width = match d.ribbon_tab {
                    0 => 12.0 * 60.0 + 11.0 * 6.0,
                    1 => 430.0,
                    2 => 3.0 * 60.0 + 2.0 * 6.0,
                    3 => 640.0, // 远程面板：按钮 + 输入框多行，留足避免右侧裁切
                    _ => 2.0 * 60.0 + 6.0,
                };
                ui.horizontal(|ui| {
                    ui.add_space(((ui.available_width() - estimated_width) * 0.5).max(0.0));
                    ui.horizontal_wrapped(|ui| match d.ribbon_tab {
                        0 => {
                            if ribbon_button(ui, "初", "Git Init") {
                                // 不再直接清空画布：弹窗让用户输入要初始化的目录，
                                // 真实创建本地仓库，后续远程操作才有落点。
                                d.git_init_picker_open = true;
                                if d.git_init_dir.trim().is_empty() {
                                    d.git_init_dir = default_local_repo_dir();
                                }
                            }
                            if ribbon_button(ui, "改", "改行")
                                && let Some(i) = d.selected_line
                                && let Some(line) = lines(&d.text).get(i)
                            {
                                d.editing_line = Some(i);
                                d.edit_buffer = line.clone();
                            }
                            if ribbon_button(ui, "删", "删除") {
                                remove_selected(d);
                            }
                            if ribbon_button(ui, "+", "提交") {
                                open_commit_dialog(d);
                            }
                            // 提交模式开关：画布编辑（只改源码） / 真实仓库（git commit 落盘）。
                            if ribbon_button(
                                ui,
                                if d.commit_mode_real { "库" } else { "画" },
                                if d.commit_mode_real {
                                    "模式:仓库"
                                } else {
                                    "模式:画布"
                                },
                            ) {
                                d.commit_mode_real = !d.commit_mode_real;
                                d.repo_hint = if d.commit_mode_real {
                                    "已切到「真实仓库」模式：点提交会 git commit 落盘".to_string()
                                } else {
                                    "已切到「画布编辑」模式：点提交只改源码，不碰磁盘".to_string()
                                };
                            }
                            if ribbon_button(ui, "合", "合并") {
                                d.merge_picker_open = true;
                            }
                            if ribbon_button(ui, "基", "变基") {
                                let current = crate::render::parse_gitgraph(&d.text).current_branch;
                                d.rebase_source = if current.is_empty() {
                                    "main".to_string()
                                } else {
                                    current
                                };
                                d.rebase_target = "main".to_string();
                                d.rebase_picker_open = true;
                            }
                            if ribbon_button(ui, "压", "压缩") {
                                let current = crate::render::parse_gitgraph(&d.text).current_branch;
                                d.squash_branch = if current.is_empty() {
                                    "main".to_string()
                                } else {
                                    current
                                };
                                d.squash_count = "2".to_string();
                                d.squash_message.clear();
                                d.squash_picker_open = true;
                            }
                            if ribbon_button(ui, "远", "远端") {
                                d.ribbon_tab = 3; // 切到「远程」页签
                            }
                            if ribbon_button(ui, "主", "切 main") {
                                append_checkout(d, "main");
                            }
                            if ribbon_button(
                                ui,
                                "纲",
                                if d.outline_open {
                                    "隐大纲"
                                } else {
                                    "大纲"
                                },
                            ) {
                                d.outline_open = !d.outline_open;
                            }
                            if ribbon_button(
                                ui,
                                "栏",
                                if d.insert_panel_open {
                                    "隐功能"
                                } else {
                                    "功能"
                                },
                            ) {
                                d.insert_panel_open = !d.insert_panel_open;
                            }
                        }
                        1 => {
                            ui.label("分支颜色");
                            let names = lane_names(&d.text);
                            if !names.iter().any(|n| n.eq_ignore_ascii_case(&d.lane_name)) {
                                d.lane_name = "main".to_string();
                            }
                            egui::ComboBox::from_id_salt(format!("git_graph_lane_{seq}"))
                                .selected_text(&d.lane_name)
                                .show_ui(ui, |ui| {
                                    for name in &names {
                                        ui.selectable_value(&mut d.lane_name, name.clone(), name);
                                    }
                                });
                            ui.color_edit_button_srgb(&mut d.lane_rgb);
                            if ui.button("应用颜色").clicked() {
                                apply_lane_color(d);
                            }
                            for rgb in [
                                [37, 99, 235],
                                [214, 158, 0],
                                [30, 170, 78],
                                [168, 85, 247],
                                [234, 100, 40],
                                [20, 160, 170],
                            ] {
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(18.0, 18.0),
                                    egui::Sense::click(),
                                );
                                ui.painter().rect_filled(
                                    rect,
                                    egui::CornerRadius::same(3),
                                    egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                                );
                                if resp.clicked() {
                                    d.lane_rgb = rgb;
                                    apply_lane_color(d);
                                }
                            }
                        }
                        2 => {
                            if ribbon_button(ui, "分", "分支") {
                                d.branch_source =
                                    crate::render::parse_gitgraph(&d.text).current_branch;
                                if d.add_name.trim().is_empty() {
                                    d.add_name = "feature".to_string();
                                }
                                d.branch_kind = "feature".to_string();
                                d.branch_picker_open = true;
                            }
                            if ribbon_button(ui, "切", "切换") {
                                d.checkout_picker_open = true;
                            }
                            if ribbon_button(ui, "标", "Git Tag") {
                                d.tag_version.clear();
                                d.tag_picker_open = true;
                            }
                        }
                        3 => remote_ribbon(ui, d, theme),
                        _ => {
                            if ribbon_button(ui, "复", "复制源码") {
                                ui.ctx().copy_text(d.text.clone());
                                d.repo_hint = "源码已复制到剪贴板".to_string();
                            }
                            if ribbon_button(ui, "导", "导入仓库") {
                                import_repo(d);
                            }
                        }
                    });
                });
                ui.separator();

                // 主区：左事件大纲 + 中画布 + 右插入功能栏。
                // 底部按钮固定占 52pt（含分隔线），不能让画布把主区撑高吃掉它们。
                let footer_h = 52.0;
                let main_h = (ui.available_height() - footer_h).max(120.0);
                ui.horizontal_top(|ui| {
                    if d.outline_open {
                        ui.allocate_ui_with_layout(
                            egui::vec2(180.0, main_h),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("事件大纲").strong());
                                    ui.label(
                                        egui::RichText::new("最新在上").small().color(theme.dim),
                                    );
                                });
                                egui::ScrollArea::vertical()
                                    .id_salt(format!("git_graph_events_{seq}"))
                                    .auto_shrink(false)
                                    .show(ui, |ui| {
                                        let ls = lines(&d.text);
                                        // 大纲和画布同向：最新事件在上面，旧事件在下面。
                                        // color 是样式指令不是事件，从大纲隐藏；
                                        // i 仍是源码里的真实行号，编辑/删除不会错位。
                                        for (i, line) in
                                            ls.iter().enumerate().rev().filter(|(_, l)| {
                                                !l.trim().to_lowercase().starts_with("color ")
                                            })
                                        {
                                            if d.editing_line == Some(i) {
                                                ui.horizontal(|ui| {
                                                    ui.text_edit_singleline(&mut d.edit_buffer);
                                                    if ui.button("保存").clicked() {
                                                        commit_edit(d);
                                                    }
                                                });
                                            } else {
                                                let resp = ui.selectable_label(
                                                    d.selected_line == Some(i),
                                                    line,
                                                );
                                                if resp.clicked() {
                                                    d.selected_line = Some(i);
                                                }
                                                if resp.double_clicked() {
                                                    d.selected_line = Some(i);
                                                    d.editing_line = Some(i);
                                                    d.edit_buffer = line.clone();
                                                }
                                            }
                                        }
                                    });
                            },
                        );
                    }
                    let right_w = if d.insert_panel_open { 230.0 } else { 0.0 };
                    let canvas_w = (ui.available_width() - right_w - 6.0).max(260.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(canvas_w, main_h),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("画布").strong());
                                if d.selected_commit.is_some() {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.button("＋ 新提交").clicked() {
                                                insert_commit_after_selected(d);
                                            }
                                        },
                                    );
                                }
                            });
                            egui::ScrollArea::both()
                                .id_salt(format!("git_graph_preview_{seq}"))
                                .auto_shrink(false)
                                .show(ui, |ui| {
                                    let code = d.text.clone();
                                    // 给画布一个比可视区更大的内容尺寸，少提交时也能上下/左右滑动，
                                    // 和思维导图画布的手感一致。
                                    let rows = crate::render::parse_gitgraph(&code).commits.len();
                                    let min_h = (rows as f32 * 34.0 + 200.0).max(main_h + 160.0);
                                    ui.set_min_size(egui::vec2(canvas_w.max(1200.0), min_h));
                                    let table = crate::render::draw_gitgraph_table(
                                        ui,
                                        &code,
                                        theme,
                                        d.selected_commit,
                                    );
                                    if let Some(idx) = table.clicked {
                                        d.selected_commit = Some(idx);
                                        d.tooltip_pos = table.clicked_pos;
                                        d.tooltip_until = Some(
                                            std::time::Instant::now()
                                                + std::time::Duration::from_secs(6),
                                        );
                                        let graph = crate::render::parse_gitgraph(&code);
                                        if let Some(c) = graph.commits.get(idx) {
                                            d.detail_message = c.message.clone();
                                            d.detail_author = c.author.clone();
                                            d.detail_time = c.time.clone();
                                        }
                                    }
                                });
                        },
                    );
                    if d.insert_panel_open {
                        ui.allocate_ui_with_layout(
                            egui::vec2(right_w, main_h),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| {
                                ui.label(egui::RichText::new("插入功能").strong());
                                egui::Frame::new()
                                    .fill(theme.panel)
                                    .corner_radius(6.0)
                                    .inner_margin(10.0)
                                    .show(ui, |ui| {
                                        // 右侧栏内容在 Git Init / 选中节点后会变高，
                                        // 独立滚动避免「导入仓库」等底部按钮被挤出可视区。
                                        egui::ScrollArea::vertical()
                                            .id_salt(format!("git_graph_insert_panel_{seq}"))
                                            .auto_shrink(false)
                                            .show(ui, |ui| {
                                                if let Some(idx) = d.selected_commit {
                                                    let graph =
                                                        crate::render::parse_gitgraph(&d.text);
                                                    if let Some(commit) = graph.commits.get(idx) {
                                                        let refs: Vec<&str> = graph
                                                            .refs
                                                            .iter()
                                                            .filter(|r| r.commit == idx)
                                                            .map(|r| r.name.as_str())
                                                            .collect();
                                                        ui.label(
                                                            egui::RichText::new("节点详情")
                                                                .strong(),
                                                        );
                                                        ui.label(
                                                            egui::RichText::new(format!(
                                                                "{} · {} 个父节点",
                                                                commit.id,
                                                                commit.parents.len()
                                                            ))
                                                            .small()
                                                            .color(theme.dim),
                                                        );
                                                        if !refs.is_empty() {
                                                            ui.label(
                                                                egui::RichText::new(
                                                                    refs.join(" / "),
                                                                )
                                                                .small()
                                                                .color(theme.accent),
                                                            );
                                                        }
                                                        ui.label("说明");
                                                        ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut d.detail_message,
                                                            )
                                                            .desired_width(190.0),
                                                        );
                                                        ui.label("作者");
                                                        ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut d.detail_author,
                                                            )
                                                            .desired_width(190.0),
                                                        );
                                                        ui.label("时间");
                                                        ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut d.detail_time,
                                                            )
                                                            .desired_width(190.0),
                                                        );
                                                        ui.horizontal(|ui| {
                                                            if ui.button("保存详情").clicked() {
                                                                apply_commit_detail(d);
                                                            }
                                                            if ui.button("取消选中").clicked() {
                                                                d.selected_commit = None;
                                                            }
                                                        });
                                                        ui.separator();
                                                    }
                                                }
                                                ui.label("分支 / 提交名");
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut d.add_name)
                                                        .hint_text("feature / main")
                                                        .desired_width(190.0),
                                                );
                                                ui.label("提交说明 / 标签");
                                                ui.add(
                                                    egui::TextEdit::singleline(&mut d.add_message)
                                                        .hint_text("例如：修复登录")
                                                        .desired_width(190.0),
                                                );
                                                ui.separator();
                                                ui.label("导入时间范围（YYYY-MM-DD）");
                                                ui.horizontal(|ui| {
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut d.since_date,
                                                        )
                                                        .hint_text("起始")
                                                        .desired_width(86.0),
                                                    );
                                                    ui.label("至");
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut d.until_date,
                                                        )
                                                        .hint_text("结束")
                                                        .desired_width(86.0),
                                                    );
                                                });
                                                if ui.button("+ 提交").clicked() {
                                                    open_commit_dialog(d);
                                                }
                                                if ui.button("+ 分支").clicked() {
                                                    d.branch_source =
                                                        crate::render::parse_gitgraph(&d.text)
                                                            .current_branch;
                                                    if d.add_name.trim().is_empty() {
                                                        d.add_name = "feature".to_string();
                                                    }
                                                    d.branch_kind = "feature".to_string();
                                                    d.branch_picker_open = true;
                                                }
                                                if ui.button("切换分支").clicked() {
                                                    d.checkout_picker_open = true;
                                                }
                                                if ui.button("合并分支").clicked() {
                                                    d.merge_picker_open = true;
                                                }
                                                ui.separator();
                                                if ui.button("导入仓库").clicked() {
                                                    import_repo(d);
                                                }
                                                if !d.repo_hint.is_empty() {
                                                    ui.label(
                                                        egui::RichText::new(&d.repo_hint)
                                                            .small()
                                                            .color(theme.dim),
                                                    );
                                                }
                                            });
                                    });
                            },
                        );
                    }
                });
                ui.separator();

                // 底部功能区：左侧统计，右侧「取消 / 插入 Git 图」。
                // 钉在「进入内容时」的窗口底边，不能用此刻的 ui.max_rect()——
                // 主区内容（Git Init 后详情面板变高、提交变多等）溢出时会把 max_rect
                // 撑大到可视区之外，footer 跟着被推下去就不显示了。
                let footer_rect = egui::Rect::from_min_max(
                    egui::pos2(window_rect.left(), window_rect.bottom() - footer_h),
                    window_rect.max,
                );
                let mut footer_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(footer_rect)
                        .layout(egui::Layout::top_down(egui::Align::Center)),
                );
                footer_ui.horizontal(|ui| {
                    let (commits, branches) = event_stats(&d.text);
                    ui.label(format!("提交 {commits} · 分支 {branches}"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new("插入 Git 图")
                                    .min_size(egui::vec2(110.0, 32.0))
                                    .corner_radius(6.0),
                            )
                            .clicked()
                        {
                            if d.editing_line.is_some() {
                                commit_edit(d);
                            }
                            op = Some(Op::Confirm);
                        }
                        if ui
                            .add(
                                egui::Button::new("取消")
                                    .min_size(egui::vec2(68.0, 32.0))
                                    .corner_radius(6.0),
                            )
                            .clicked()
                        {
                            op = Some(Op::Cancel);
                        }
                    });
                });

                // 新建分支弹窗：名字 + 从哪个分支延伸（默认当前标记的分支）。
                let mut branch_open = d.branch_picker_open;
                if branch_open {
                    let candidates = branch_names(d);
                    let mut name = d.add_name.clone();
                    let mut source = d.branch_source.clone();
                    let mut kind = d.branch_kind.clone();
                    if source.trim().is_empty() {
                        source = crate::render::parse_gitgraph(&d.text).current_branch;
                    }
                    let mut create = false;
                    let mut cancel = false;
                    egui::Window::new("新建分支")
                        .id(ui.scope_id().with("git_graph_branch_picker"))
                        .open(&mut branch_open)
                        .resizable(false)
                        .collapsible(false)
                        .show(ui.ctx(), |ui| {
                            ui.label("分支类型");
                            ui.horizontal_wrapped(|ui| {
                                for option in ["main", "develop", "feature"] {
                                    if ui
                                        .selectable_label(kind.eq_ignore_ascii_case(option), option)
                                        .clicked()
                                    {
                                        kind = option.to_string();
                                        let preset = name.trim().is_empty()
                                            || ["main", "develop", "feature"]
                                                .iter()
                                                .any(|k| name.eq_ignore_ascii_case(k));
                                        if preset {
                                            name = option.to_string();
                                        }
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            ui.label("分支名");
                            ui.text_edit_singleline(&mut name);
                            ui.add_space(6.0);
                            ui.label("从哪个分支延伸");
                            ui.horizontal_wrapped(|ui| {
                                for candidate in &candidates {
                                    if ui
                                        .selectable_label(
                                            source.eq_ignore_ascii_case(candidate),
                                            candidate,
                                        )
                                        .clicked()
                                    {
                                        source = candidate.clone();
                                    }
                                }
                            });
                            ui.separator();
                            ui.label(format!(
                                "将从 {} 创建 {}",
                                if source.trim().is_empty() {
                                    "main"
                                } else {
                                    &source
                                },
                                if name.trim().is_empty() {
                                    "（未命名）"
                                } else {
                                    name.trim()
                                }
                            ));
                            ui.horizontal(|ui| {
                                if ui.button("创建分支").clicked() && !name.trim().is_empty() {
                                    create = true;
                                }
                                if ui.button("取消").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                    d.add_name = name.clone();
                    d.branch_source = source.clone();
                    d.branch_kind = kind;
                    if create {
                        append_branch(d, &name, &source);
                        branch_open = false;
                    } else if cancel {
                        branch_open = false;
                    }
                }
                d.branch_picker_open = branch_open;

                // 切换分支选择窗：从源码已有分支里挑，选中后写 checkout 事件。
                let mut picker_open = d.checkout_picker_open;
                if picker_open {
                    let names = branch_names(d);
                    let mut picked: Option<String> = None;
                    egui::Window::new("切换分支")
                        .id(ui.scope_id().with("git_graph_checkout_picker"))
                        .open(&mut picker_open)
                        .resizable(false)
                        .collapsible(false)
                        .show(ui.ctx(), |ui| {
                            ui.label("选择要切换到的分支");
                            ui.separator();
                            if names.is_empty() {
                                ui.label("还没有分支，先用「+ 分支」创建一条");
                            }
                            for name in names {
                                if ui.button(&name).clicked() {
                                    picked = Some(name);
                                }
                            }
                        });
                    if let Some(name) = picked {
                        append_checkout(d, &name);
                        picker_open = false;
                    }
                }
                d.checkout_picker_open = picker_open;

                // 合并选择窗：明确显示把哪个分支合并到当前分支，
                // 避免再写出 merge main 这种只有单父节点的「假合并」。
                let mut merge_open = d.merge_picker_open;
                if merge_open {
                    let current = crate::render::parse_gitgraph(&d.text).current_branch;
                    let candidates = merge_candidates(d);
                    let mut picked: Option<String> = None;
                    egui::Window::new("合并分支")
                        .id(ui.scope_id().with("git_graph_merge_picker"))
                        .open(&mut merge_open)
                        .resizable(false)
                        .collapsible(false)
                        .show(ui.ctx(), |ui| {
                            ui.label(format!(
                                "当前分支：{}",
                                if current.is_empty() { "main" } else { &current }
                            ));
                            ui.label("选择要合并进来的分支");
                            ui.separator();
                            if candidates.is_empty() {
                                ui.label("没有其它分支可合并，先用「+ 分支」创建一条");
                            }
                            for name in candidates {
                                if ui.button(&name).clicked() {
                                    picked = Some(name);
                                }
                            }
                        });
                    if let Some(name) = picked {
                        let msg = d.add_message.clone();
                        append_merge(d, &name, &msg);
                        merge_open = false;
                    }
                }
                d.merge_picker_open = merge_open;

                // 变基弹窗：把 source 的独有提交接到 target 的 tip 之后，
                // source 成为一条直线，target 引用保持不动。
                let mut rebase_open = d.rebase_picker_open;
                if rebase_open {
                    let names = branch_names(d);
                    let mut source = d.rebase_source.clone();
                    let mut target = d.rebase_target.clone();
                    let mut ff = d.rebase_fast_forward;
                    let mut confirm = false;
                    let mut cancel = false;
                    egui::Window::new("变基（Rebase）")
                        .id(ui.scope_id().with("git_graph_rebase_picker"))
                        .open(&mut rebase_open)
                        .resizable(false)
                        .collapsible(false)
                        .show(ui.ctx(), |ui| {
                            ui.label("把哪个分支的提交接到目标分支之后");
                            ui.label("变基分支");
                            egui::ComboBox::from_id_salt(ui.scope_id().with("rebase_source_combo"))
                                .selected_text(source.clone())
                                .show_ui(ui, |ui| {
                                    for name in &names {
                                        ui.selectable_value(&mut source, name.clone(), name);
                                    }
                                });
                            ui.label("目标分支（保持不动）");
                            egui::ComboBox::from_id_salt(ui.scope_id().with("rebase_target_combo"))
                                .selected_text(target.clone())
                                .show_ui(ui, |ui| {
                                    for name in &names {
                                        ui.selectable_value(&mut target, name.clone(), name);
                                    }
                                });
                            ui.separator();
                            ui.checkbox(&mut ff, "变基后快进合并（让两个分支完全一致）");
                            ui.label(format!("将把「{source}」变基到「{target}」之上"));
                            ui.horizontal(|ui| {
                                if ui.button("开始变基").clicked() {
                                    confirm = true;
                                }
                                if ui.button("取消").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                    d.rebase_source = source.clone();
                    d.rebase_target = target.clone();
                    d.rebase_fast_forward = ff;
                    if confirm {
                        let mut hint = apply_rebase(d, &source, &target);
                        // 变基成功后按勾选快进：把 target 移到 source tip，两者指向同一提交。
                        if !hint.contains("无需变基") && ff {
                            if apply_fast_forward(d, &source, &target) {
                                hint.push_str(&format!("；已将「{target}」快进到同一提交"));
                            }
                        }
                        d.repo_hint = hint;
                        rebase_open = false;
                    } else if cancel {
                        rebase_open = false;
                    }
                }
                d.rebase_picker_open = rebase_open;

                // 压缩提交弹窗：选分支 + 数量 + 新说明，先看预览再执行。
                let mut squash_open = d.squash_picker_open;
                if squash_open {
                    let mut branch = d.squash_branch.clone();
                    let mut count = d.squash_count.clone();
                    let mut msg = d.squash_message.clone();
                    let mut confirm = false;
                    let mut cancel = false;
                    let graph = crate::render::parse_gitgraph(&d.text);
                    let names: Vec<String> = graph
                        .refs
                        .iter()
                        .filter(|r| !r.is_remote && !r.name.eq_ignore_ascii_case("head"))
                        .map(|r| r.name.clone())
                        .collect();
                    let n = count.trim().parse::<usize>().unwrap_or(0);
                    // 预览：分支 tip 沿 first-parent 最近 n 条提交说明
                    let mut preview: Vec<String> = Vec::new();
                    if let Some(tip) = graph.ref_commit(&branch) {
                        let mut cur = Some(tip);
                        while let Some(i) = cur {
                            preview.push(graph.commits[i].message.clone());
                            if preview.len() >= n && n > 0 {
                                break;
                            }
                            cur = graph.commits[i].parents.first().copied();
                        }
                    }
                    egui::Window::new("压缩提交（Squash）")
                        .id(ui.scope_id().with("git_graph_squash_picker"))
                        .open(&mut squash_open)
                        .resizable(false)
                        .collapsible(false)
                        .show(ui.ctx(), |ui| {
                            ui.label("要压缩哪个分支");
                            egui::ComboBox::from_id_salt(ui.scope_id().with("squash_branch_combo"))
                                .selected_text(branch.clone())
                                .show_ui(ui, |ui| {
                                    for name in &names {
                                        ui.selectable_value(&mut branch, name.clone(), name);
                                    }
                                });
                            ui.label("压缩最近几个提交（至少 2 个）");
                            ui.text_edit_singleline(&mut count);
                            ui.label("压缩后的提交说明（留空沿用最旧那条）");
                            ui.text_edit_singleline(&mut msg);
                            ui.separator();
                            if !preview.is_empty() && n >= 2 {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "将把以下 {} 条压缩为 1 条：",
                                        preview.len()
                                    ))
                                    .small(),
                                );
                                for (i, m) in preview.iter().enumerate() {
                                    ui.label(
                                        egui::RichText::new(format!("  {}. {m}", i + 1))
                                            .small()
                                            .color(theme.dim),
                                    );
                                }
                            }
                            ui.label(
                                egui::RichText::new("注意：若提交被其它分支引用，那些分支会改指向压缩后的提交。")
                                    .small()
                                    .color(theme.dim),
                            );
                            ui.horizontal(|ui| {
                                if ui.button("压缩").clicked() {
                                    confirm = true;
                                }
                                if ui.button("取消").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                    d.squash_branch = branch.clone();
                    d.squash_count = count.clone();
                    d.squash_message = msg.clone();
                    if confirm {
                        d.repo_hint = apply_squash(d, &branch, n, &msg);
                        squash_open = false;
                    } else if cancel {
                        squash_open = false;
                    }
                }
                d.squash_picker_open = squash_open;

                // Git Init 弹窗：输入目录 → 真实创建本地仓库并清空画布。
                // 这样「关联远程并拉取」就有明确的本地仓库落点。
                let mut init_open = d.git_init_picker_open;
                if init_open {
                    let mut dir = d.git_init_dir.clone();
                    let mut confirm = false;
                    let mut cancel = false;
                    egui::Window::new("Git Init · 初始化本地仓库")
                        .id(ui.scope_id().with("git_graph_init_picker"))
                        .open(&mut init_open)
                        .resizable(false)
                        .collapsible(false)
                        .show(ui.ctx(), |ui| {
                            ui.label("选择要初始化的目录（不存在会自动创建）");
                            ui.text_edit_singleline(&mut dir);
                            ui.separator();
                            ui.label(
                                egui::RichText::new("初始化后该目录成为本地仓库，可用「远端」关联并拉取。")
                                    .small()
                                    .color(theme.dim),
                            );
                            ui.horizontal(|ui| {
                                if ui.button("初始化").clicked() {
                                    confirm = true;
                                }
                                if ui.button("取消").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                    d.git_init_dir = dir.clone();
                    if confirm {
                        let target = std::path::PathBuf::from(dir.trim());
                        if dir.trim().is_empty() {
                            d.repo_hint = "请填写要初始化的目录".to_string();
                        } else {
                            match crate::render::init_repo(&target) {
                                Ok(msg) => {
                                    git_init(d);
                                    d.repo_path = target.to_string_lossy().to_string();
                                    d.last_fetch_label = crate::render::last_fetch_label(&target);
                                    d.repo_hint = msg;
                                }
                                Err(err) => d.repo_hint = err,
                            }
                        }
                        init_open = false;
                    } else if cancel {
                        init_open = false;
                    }
                }
                d.git_init_picker_open = init_open;

                // 远程路径弹窗：add / 关联拉取 / clone 填路径。
                remote_path_dialogs(ui.ctx(), d, theme);
                remote_view_dialog(ui.ctx(), d, theme);
                remote_init_dialog(ui.ctx(), d, theme);
                push_dialog(ui.ctx(), d, theme);
                commit_dialog(ui.ctx(), d, theme);

                // Git Tag 弹窗：给当前选中的提交打版本标签。
                let mut tag_open = d.tag_picker_open;
                if tag_open {
                    let graph = crate::render::parse_gitgraph(&d.text);
                    let selected = d
                        .selected_commit
                        .and_then(|i| graph.commits.get(i))
                        .map(|c| format!("{} · {}", c.id, c.message))
                        .unwrap_or_else(|| "未选中提交".to_string());
                    let tag_just_opened = d.tag_version.is_empty();
                    let mut version = d.tag_version.clone();
                    let mut confirm = false;
                    let mut cancel = false;
                    egui::Window::new("Git Tag")
                        .id(ui.scope_id().with("git_graph_tag_picker"))
                        .open(&mut tag_open)
                        .resizable(false)
                        .collapsible(false)
                        .show(ui.ctx(), |ui| {
                            ui.label(format!("目标提交：{selected}"));
                            ui.label("版本号");
                            let response = ui.text_edit_singleline(&mut version);
                            if tag_just_opened {
                                response.request_focus();
                            }
                            ui.horizontal(|ui| {
                                if ui.button("打标签").clicked() && !version.trim().is_empty() {
                                    confirm = true;
                                }
                                if ui.button("取消").clicked() {
                                    cancel = true;
                                }
                            });
                        });
                    d.tag_version = version.clone();
                    if confirm {
                        append_tag(d, &version);
                        d.tag_version.clear();
                        tag_open = false;
                    } else if cancel {
                        tag_open = false;
                    }
                }
                d.tag_picker_open = tag_open;

                // 点击节点后的轻提示：几秒后自动消失，不占右侧面板。
                if let Some(until) = d.tooltip_until {
                    if std::time::Instant::now() >= until {
                        d.tooltip_pos = None;
                        d.tooltip_until = None;
                    } else if let (Some(pos), Some(idx)) = (d.tooltip_pos, d.selected_commit) {
                        let graph = crate::render::parse_gitgraph(&d.text);
                        if let Some(commit) = graph.commits.get(idx) {
                            let refs: Vec<&str> = graph
                                .refs
                                .iter()
                                .filter(|r| r.commit == idx)
                                .map(|r| r.name.as_str())
                                .collect();
                            let tip_id = ui.make_persistent_id("git_graph_commit_tip");
                            egui::Tooltip::always_open(
                                ui.ctx().clone(),
                                ui.layer_id(),
                                tip_id,
                                pos,
                            )
                            .width(320.0)
                            .gap(10.0)
                            .show(|tip| {
                                tip.label(
                                    egui::RichText::new(format!("提交 {}", commit.id)).strong(),
                                );
                                tip.label(&commit.message);
                                tip.label(
                                    egui::RichText::new(format!(
                                        "{} · {} · {} 个父节点",
                                        commit.author,
                                        if commit.time.is_empty() {
                                            "时间未知"
                                        } else {
                                            &commit.time
                                        },
                                        commit.parents.len()
                                    ))
                                    .small()
                                    .color(theme.dim),
                                );
                                if !refs.is_empty() {
                                    tip.label(
                                        egui::RichText::new(format!("分支：{}", refs.join(" / ")))
                                            .small()
                                            .color(theme.accent),
                                    );
                                }
                            });
                        }
                    }
                }
            };

            if detached {
                let viewport_id = egui::ViewportId::from_hash_of("markd_git_graph_viewport");
                let mut builder = egui::ViewportBuilder::default()
                    .with_title("Git 图")
                    .with_min_inner_size([720.0, 480.0])
                    .with_resizable(true);
                // 只在打开的第一帧带上保存的几何。每帧都把当前 outer_rect 当
                // with_position 回喂，会让 builder.patch 不停发移动命令，窗口就会闪。
                if apply_geometry {
                    if let Some([x, y]) = saved_pos {
                        builder = builder.with_position(egui::pos2(x, y));
                    }
                    builder = builder.with_inner_size(saved_size.unwrap_or([940.0, 640.0]));
                }
                ctx.show_viewport_immediate(viewport_id, builder, |vctx, _| {
                    // 记住原生窗口的真实几何：outer_rect 才是带标题栏的窗口位置，
                    // inner_rect 是内容区尺寸。用错一个会导致每帧往上挪一点。
                    let info = vctx.input(|i| i.viewport().clone());
                    if let Some(outer) = info.outer_rect {
                        remembered_pos = Some([outer.min.x, outer.min.y]);
                    }
                    if let Some(inner) = info.inner_rect {
                        remembered_size = Some([inner.width(), inner.height()]);
                    }
                    // 关闭按钮的 close_requested 属于子 viewport，必须从 vctx 读；
                    // 从主 ctx 读会把主窗口的关闭误当成关掉这个弹窗。
                    if info.close_requested() {
                        close_child = true;
                        return;
                    }
                    // 原生子窗口默认清屏色是黑的，先铺一层窗口底色防黑边。
                    let bg = vctx.style().visuals.window_fill;
                    vctx.layer_painter(egui::LayerId::background()).rect_filled(
                        vctx.content_rect(),
                        0.0,
                        bg,
                    );
                    egui::CentralPanel::default().show(vctx, |ui| content(ui));
                });
            } else {
                egui::Window::new("插入 Git 图")
                    .id(egui::Id::NULL.with("markd_git_graph").with(seq))
                    .open(&mut open_flag)
                    .default_size(egui::vec2(940.0, 700.0))
                    .min_size(egui::vec2(720.0, 560.0))
                    .resizable(true)
                    .collapsible(false)
                    .show(ctx, |ui| content(ui));
                d.open = open_flag;
            }
        }
        self.git_graph_dialog.geometry_applied = true;
        // 应用旧几何的那一帧不回写：此时 viewport 刚被移动/缩放，读到的是过渡值。
        // 之后只有移动/缩放超过 2pt 才写盘，避免亚像素抖动反复触发。
        let pos_changed = !applied_this_frame
            && remembered_pos.is_some_and(|p| {
                saved_pos
                    .is_none_or(|old| (old[0] - p[0]).abs() > 2.0 || (old[1] - p[1]).abs() > 2.0)
            });
        let size_changed = !applied_this_frame
            && remembered_size.is_some_and(|s| {
                saved_size
                    .is_none_or(|old| (old[0] - s[0]).abs() > 2.0 || (old[1] - s[1]).abs() > 2.0)
            });
        if pos_changed || size_changed {
            if pos_changed {
                self.config.git_graph_window_pos = remembered_pos;
            }
            if size_changed {
                self.config.git_graph_window_size = remembered_size;
            }
            self.config.save();
        }
        if close_child {
            self.git_graph_dialog.open = false;
            self.git_graph_dialog.detached = false;
            return;
        }
        if let Some(op) = op {
            match op {
                Op::Confirm => self.confirm_git_graph_dialog(),
                Op::Cancel => self.git_graph_dialog.open = false,
            }
        }
    }
}

#[cfg(test)]
mod prefill_tests {
    use super::*;

    #[test]
    fn fill_remote_defaults_uses_temp_dirs_and_local_repo() {
        let mut d = GitGraphDialog::default();
        let local = std::env::temp_dir().join("markd-local-repo");
        let remote = std::env::temp_dir().join("markd-remote.git");
        d.repo_path = local.to_string_lossy().to_string();
        d.remote_init_dir = remote.to_string_lossy().to_string();

        // 关联拉取：源=远程临时目录，目标=当前本地仓库
        fill_remote_defaults(&mut d, "link");
        assert_eq!(d.clone_url, remote.to_string_lossy().to_string());
        assert_eq!(d.clone_target, local.to_string_lossy().to_string());

        // 不覆盖用户已填的值
        d.clone_url = "custom-url".to_string();
        fill_remote_defaults(&mut d, "link");
        assert_eq!(d.clone_url, "custom-url");

        // 无本地仓库时目标用本地临时目录
        let mut d2 = GitGraphDialog::default();
        fill_remote_defaults(&mut d2, "clone");
        assert_eq!(d2.clone_url, default_remote_repo_dir());
        assert_eq!(d2.clone_target, default_local_repo_dir());

        // remote add：名称 origin + 远程源
        let mut d3 = GitGraphDialog::default();
        fill_remote_defaults(&mut d3, "add");
        assert_eq!(d3.remote_name, "origin");
        assert_eq!(d3.remote_url, default_remote_repo_dir());
    }
}
