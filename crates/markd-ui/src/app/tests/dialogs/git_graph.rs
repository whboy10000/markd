//! Git 历史图弹窗、远端操作与提交编辑测试。
use super::super::harness::*;
use super::super::*;

#[test]
fn insert_tab_git_graph_button_opens_dialog_and_writes_native_fence() {
    assert!(
        Command::all().contains(&Command::GitGraph),
        "命令面板应含「插入 Git 图」"
    );
    assert_eq!(Command::GitGraph.label(), "插入 Git 图…");

    fn label_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<egui::Pos2> {
        shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let c = t.pos + t.galley.rect.center().to_vec2();
                (c.y > TOOLBOX_AREA_TOP && c.y < TOP_BARS_HEIGHT).then_some(c)
            }
            _ => None,
        })
    }
    fn click(ctx: &egui::Context, app: &mut MarkdApp, frame: &mut eframe::Frame, p: egui::Pos2) {
        for ev in [
            vec![egui::Event::PointerMoved(p)],
            vec![pointer_button(p, true)],
            vec![pointer_button(p, false)],
        ] {
            run_real_frame_stable_ext(ctx, app, frame, ev);
        }
        for _ in 0..2 {
            run_real_frame_stable_ext(ctx, app, frame, vec![]);
        }
    }

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.doc = Document::new("第一段文字", None);
    app.home = false;
    app.toolbar_tab = ToolbarTab::Start;
    app.editor.active = 0;

    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(
        label_pos(&shapes, "Git 图").is_none(),
        "「Git 图」只应出现在图表选项卡"
    );

    app.toolbar_tab = ToolbarTab::Charts;
    let (shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    let p = label_pos(&shapes, "Git 图").expect("图表页应有「Git 图」盒子");
    click(&ctx, &mut app, &mut frame, p);

    assert!(app.git_graph_dialog.open, "点盒子应打开 Git 图弹窗");
    assert!(
        app.git_graph_dialog.text.starts_with("commit 初始提交"),
        "弹窗应预填可编辑的提交事件：{:?}",
        app.git_graph_dialog.text
    );

    app.confirm_git_graph_dialog();
    assert!(!app.git_graph_dialog.open, "确认后应关窗");
    let src = app.doc.source();
    assert!(
        src.starts_with("第一段文字\n```gitgraph\ncommit 初始提交"),
        "应整块插入原生 ```gitgraph 围栏：{src:?}"
    );
    assert!(src.contains("color develop #D69E00"), "示例里应带分支颜色");
    assert!(src.trim_end().ends_with("```"), "围栏应闭合");

    let blocks = crate::ast::parse(&src);
    assert!(
        blocks.iter().any(|b| matches!(
            b,
            crate::ast::Block::Diagram {
                kind: crate::ast::DiagramKind::GitGraph,
                ..
            }
        )),
        "AST 应把 gitgraph 围栏识别成原生 Git 图：{blocks:?}"
    );
}
#[test]
fn git_graph_dialog_edits_existing_block_in_place() {
    let mut app = test_app();
    app.doc = Document::new("前言\n```gitgraph\ncommit 旧提交\n```\n后记", None);
    assert_eq!(app.doc.blocks.len(), 3);

    app.open_git_graph_dialog_for(1);
    assert!(app.git_graph_dialog.open);
    assert_eq!(app.git_graph_dialog.target_block, Some(1));
    assert_eq!(app.git_graph_dialog.text, "commit 旧提交");

    app.git_graph_dialog.text = "commit 新提交\nbranch dev\ncommit 开发".to_string();
    app.confirm_git_graph_dialog();

    let src = app.doc.source();
    assert!(
        src.contains("```gitgraph\ncommit 新提交"),
        "应原地更新：{src:?}"
    );
    assert!(!src.contains("旧提交"));
    assert_eq!(app.doc.blocks.len(), 3, "不该多出一个块");
}
#[test]
fn git_graph_dialog_opens_detached_by_default() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();

    assert!(app.git_graph_dialog.open);
    assert!(app.git_graph_dialog.detached, "打开即应是独立窗口");
    assert!(!app.git_graph_dialog.geometry_applied);
    // 子 viewport 的形状不出现在主 ctx 的 shapes 里，这里验证主帧不被打断。
    run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    assert!(app.git_graph_dialog.open, "独立窗口不应打断主帧");
    assert!(
        app.git_graph_dialog.geometry_applied,
        "窗口几何只允许在打开的第一帧应用一次，否则 builder.patch 每帧移动窗口会闪"
    );
}
#[test]
fn git_graph_dialog_layout_has_canvas_and_insert_panel() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    // 测试钩子：子 viewport 的文字不进主 ctx shapes，这里临时改回嵌入态检查布局。
    app.git_graph_dialog.detached = false;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    for want in [
        "开始",
        "插入",
        "样式",
        "事件大纲",
        "画布",
        "插入功能",
        "插入 Git 图",
        "取消",
        "导入仓库",
        "变基",
        "压缩", // 提交压缩按钮
        "远端",
        "远程",      // 新增的远程页签
        "模式:画布", // 提交模式开关，默认画布模式
    ] {
        assert!(
            labels.contains(&want),
            "Git 图弹窗缺少「{want}」：{labels:?}"
        );
    }
}
#[test]
fn git_graph_remote_tab_exposes_remote_actions() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    app.git_graph_dialog.detached = false;
    app.git_graph_dialog.ribbon_tab = 3; // 远程页签

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for want in [
        "fetch",
        "pull",
        "push",
        "remote add",
        "关联拉取",
        "clone",
        "查看关联",
        "初始化远程",
    ] {
        assert!(
            labels.iter().any(|l| l.contains(want)),
            "远程页签缺少「{want}」按钮：{labels:?}"
        );
    }
    // 远程页签不该再出现「远程仓库」弹窗标题
    assert!(
        !labels.iter().any(|l| l == "远程仓库"),
        "远程操作不应再依赖弹窗"
    );
}
#[test]
fn commit_action_writes_all_fields_to_source() {
    use crate::app::dialogs::git_graph::commit_action;

    let mut app = test_app();
    app.open_git_graph_dialog();
    let d = &mut app.git_graph_dialog;
    d.detached = false;
    d.commit_mode_real = false;
    d.text = "commit 初始提交".to_string();
    commit_action(d, "修复登录", "张三", "2026-12-11 10:30", "a1b2c3d4");

    assert!(
        d.text
            .contains("commit 修复登录|张三|2026-12-11 10:30|a1b2c3d4"),
        "源码应含四字段：{}",
        d.text
    );
    // 解析后字段各归其位
    let g = crate::render::parse_gitgraph(&d.text);
    let last = &g.commits[g.commits.len() - 1];
    assert_eq!(last.message, "修复登录");
    assert_eq!(last.author, "张三");
    assert_eq!(last.time, "2026-12-11 10:30");
    assert_eq!(last.id, "a1b2c3d4");
}
#[test]
fn git_graph_commit_dialog_shows_all_fields() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    let d = &mut app.git_graph_dialog;
    d.detached = false;
    d.commit_dialog_open = true;
    d.commit_dialog_message = "修复登录".to_string();
    d.commit_dialog_author = "张三".to_string();
    d.commit_dialog_time = "2026-12-11 10:30".to_string();
    d.commit_dialog_id = "a1b2c3d4".to_string();

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for want in [
        "新建提交",
        "提交说明",
        "提交作者",
        "提交时间",
        "提交 ID",
        "换一个",
        "修复登录",
        "张三",
        "a1b2c3d4",
    ] {
        assert!(
            labels.iter().any(|l| l.contains(want)),
            "提交弹窗缺少「{want}」：{labels:?}"
        );
    }
}
#[test]
fn git_graph_push_dialog_shows_branch_selection() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    let d = &mut app.git_graph_dialog;
    d.detached = false;
    d.ribbon_tab = 3;
    d.push_dialog_open = true;
    d.push_local_branch = "feature/login".to_string();
    d.push_remote_branch = "feature/login".to_string();
    d.push_remote_name = "origin".to_string();

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for want in [
        "推送分支到远程",
        "本地分支",
        "远程名称",
        "推送到远程的分支名",
        "feature/login",
        "推送",
    ] {
        assert!(
            labels.iter().any(|l| l.contains(want)),
            "推送弹窗缺少「{want}」：{labels:?}"
        );
    }
}
#[test]
fn git_graph_remote_view_dialog_shows_tracking_relations() {
    // 用临时仓库而非开发者本机路径：CI 上没有 Desktop/testgitgraph，
    // 硬编码路径会让测试在 CI 挂掉（本地却能过）。
    let root = std::env::temp_dir().join(format!(
        "markd-remote-view-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    ));
    let local = root.join("local");
    let remote = root.join("origin.git");
    let _ = std::fs::remove_dir_all(&root);
    crate::render::init_repo(&local).expect("建本地仓库");
    crate::render::init_bare_repo(&remote).expect("建远程仓库");
    crate::render::add_remote(&local, "origin", remote.to_string_lossy().as_ref())
        .expect("关联远程");
    // 造一个提交并 push，建立真实的分支跟踪关系，
    // 否则 track_statuses 为空，弹窗不渲染"本地分支/远程跟踪分支"表头。
    crate::render::commit_to_repo(&local, "初始提交").expect("造提交");
    crate::render::push(&local, "origin").expect("push 建立跟踪");

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    let d = &mut app.git_graph_dialog;
    d.detached = false;
    d.ribbon_tab = 3;
    d.repo_path = local.to_string_lossy().to_string();
    d.remote_view_open = true;

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<String> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    for want in [
        "本地仓库",
        "已关联的远程",
        "分支跟踪关系",
        "origin",
        "本地分支",
        "远程跟踪分支",
    ] {
        assert!(
            labels.iter().any(|l| l.contains(want)),
            "关联弹窗缺少「{want}」：{labels:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}
#[test]
fn git_graph_footer_stays_visible_with_many_commits() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    app.git_graph_dialog.detached = false;
    app.git_graph_dialog.text = (0..40)
        .map(|i| format!("commit 提交{i}"))
        .collect::<Vec<_>>()
        .join("\n");

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(labels.contains(&"取消"), "提交很多时底部取消按钮不能消失");
    assert!(
        labels.contains(&"插入 Git 图"),
        "提交很多时底部插入按钮不能消失"
    );
}
#[test]
fn git_graph_insert_panel_has_scroll_when_node_selected() {
    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    app.git_graph_dialog.detached = false;
    app.git_graph_dialog.text = (0..40)
        .map(|i| format!("commit 提交{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    // 选中节点 -> 右侧「节点详情」展开，内容高度超过窗口。
    app.git_graph_dialog.selected_commit = Some(0);

    // 用 940×640 矮窗口复现右侧栏溢出（独立窗口默认尺寸）。
    use eframe::App as _;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(940.0, 640.0),
        )),
        ..Default::default()
    };
    let mut shapes = Vec::new();
    for _ in 0..6 {
        let mut out = ctx.run_ui(input.clone(), |root| {
            let mut root = egui::Ui::new(
                root.ctx().clone(),
                egui::Id::unique("git_graph_scroll_root"),
                egui::UiBuilder::new(),
            );
            app.ui(&mut root, &mut frame);
        });
        out.textures_delta.clear();
        shapes = out.shapes;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    // 右侧栏顶部的编辑框仍可见（未被顶出），底部按钮也没被挤掉。
    assert!(labels.contains(&"节点详情"), "选中后节点详情应在右侧栏显示");
    assert!(
        labels.contains(&"+ 提交"),
        "右侧栏内容不应被整块裁掉（输入框已隐藏，改查其后的按钮）"
    );
    assert!(
        labels.contains(&"取消") && labels.contains(&"插入 Git 图"),
        "右侧栏溢出时底部按钮不能被顶出窗口"
    );
}
#[test]
fn git_graph_apply_squash_rewrites_source() {
    use crate::app::dialogs::git_graph::apply_squash;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit c0\ncommit c1\ncommit c2\ncommit c3".to_string();

    let hint = apply_squash(&mut app.git_graph_dialog, "main", 3, "合并提交");
    assert!(hint.contains("压缩"), "提示应说明压缩结果：{hint}");

    let g = crate::render::parse_gitgraph(&app.git_graph_dialog.text);
    // 4 个提交压缩最近 3 个 → 2 个提交
    assert_eq!(g.commits.len(), 2, "压缩后应只剩 c0 + 新提交");
    let tip = g.ref_commit("main").expect("main 应存在");
    assert_eq!(g.commits[tip].message, "合并提交");
    assert_eq!(g.commits[tip].parents.len(), 1);
    assert_eq!(g.commits[g.commits[tip].parents[0]].message, "c0");
}
#[test]
fn git_graph_apply_rebase_rewrites_source() {
    use crate::app::dialogs::git_graph::apply_rebase;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit c0\ncommit c1\nbranch feature\ncommit f1\ncommit f2\ncheckout main\ncommit c2\ncommit c3".to_string();

    let hint = apply_rebase(&mut app.git_graph_dialog, "feature", "main");
    assert!(hint.contains("变基"), "提示应说明变基结果：{hint}");

    let g = crate::render::parse_gitgraph(&app.git_graph_dialog.text);
    let main_tip = g.ref_commit("main").expect("main 应存在");
    let f2 = g.ref_commit("feature").expect("feature 应存在");
    let f1 = g.commits[f2].parents[0];
    assert_eq!(
        g.commits[f1].parents[0], main_tip,
        "feature 链应接到 main tip"
    );
    assert_eq!(g.commits[f1].message, "f1");
    assert_eq!(g.commits[f2].message, "f2");
}
#[test]
fn git_graph_apply_fast_forward_after_rebase() {
    use crate::app::dialogs::git_graph::{apply_fast_forward, apply_rebase};

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit c0\ncommit c1\nbranch feature\ncommit f1\ncommit f2\ncheckout main\ncommit c2\ncommit c3".to_string();

    apply_rebase(&mut app.git_graph_dialog, "feature", "main");
    assert!(apply_fast_forward(
        &mut app.git_graph_dialog,
        "feature",
        "main"
    ));

    let g = crate::render::parse_gitgraph(&app.git_graph_dialog.text);
    assert_eq!(g.ref_commit("main"), g.ref_commit("feature"));
}
#[test]
fn git_graph_dialog_rejects_empty_history() {
    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "branch dev\ncolor dev #123456".to_string();
    app.confirm_git_graph_dialog();
    assert!(app.git_graph_dialog.open, "校验失败时弹窗应保持打开");
    assert!(app.doc.source().is_empty(), "校验失败时不应改动文档");
    assert!(app.status.contains("至少需要一个提交"));
}
#[test]
fn git_graph_dialog_accepts_imported_dag_source() {
    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "@commit aa|张三|2026-12-08|A\n@commit bb|李四|2026-12-09|B\n@parent bb aa\n@branch main bb".to_string();
    app.confirm_git_graph_dialog();

    assert!(!app.git_graph_dialog.open);
    let src = app.doc.source();
    assert!(src.contains("```gitgraph\n@commit aa|张三|2026-12-08|A"));
    assert!(src.contains("@parent bb aa"));
    assert!(src.trim_end().ends_with("```"));
}
#[test]
fn git_graph_import_date_range_parses_bounds() {
    use crate::app::dialogs::git_graph::parse_date_range;

    assert_eq!(parse_date_range("", "").unwrap(), (None, None));
    let (since, until) = parse_date_range("2026-12-08", "2026-12-09").unwrap();
    let since = since.expect("起始应有值");
    let until = until.expect("结束应有值");
    assert!(until > since);
    // 结束取当天 23:59:59，与起始 00:00:00 相差不到两天。
    assert!(until - since < 2 * 24 * 3600);
    assert!(parse_date_range("2026/12/08", "").is_err());
}
#[test]
fn git_graph_node_detail_writes_back_to_commit_source() {
    use crate::app::dialogs::git_graph::apply_commit_detail;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text =
        "@commit aa|old|t|旧说明\n@commit bb|b|t|B\n@parent bb aa\n@branch main bb".to_string();
    app.git_graph_dialog.selected_commit = Some(0);
    app.git_graph_dialog.detail_message = "新说明".to_string();
    app.git_graph_dialog.detail_author = "张三".to_string();
    app.git_graph_dialog.detail_time = "2026-12-08 22:00".to_string();

    apply_commit_detail(&mut app.git_graph_dialog);

    let src = app.git_graph_dialog.text;
    assert!(src.contains("@commit aa|张三|2026-12-08 22:00|新说明"));
    assert!(src.contains("@parent bb aa"), "父关系不能被详情写回冲掉");
    assert!(
        src.contains("@branch main bb"),
        "分支引用不能被详情写回冲掉"
    );
}
#[test]
fn git_graph_new_commit_after_selected_advances_branch_ref() {
    use crate::app::dialogs::git_graph::insert_commit_after_selected;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "@commit aa|a|t|A\n@branch main aa".to_string();
    app.git_graph_dialog.selected_commit = Some(0);
    app.git_graph_dialog.add_message = "新提交".to_string();

    insert_commit_after_selected(&mut app.git_graph_dialog);

    let src = &app.git_graph_dialog.text;
    assert!(src.contains("@commit n1|本地|刚刚|新提交"));
    assert!(
        src.contains("@parent n1 aa"),
        "新提交的父节点应是选中的提交"
    );
    assert!(src.contains("@branch main n1"), "分支引用应推进到新提交");
    assert!(!src.contains("@branch main aa"), "旧引用应被替换");
    assert_eq!(app.git_graph_dialog.selected_commit, Some(1));
}
#[test]
fn git_graph_checkout_picker_lists_branches_main_first() {
    use crate::app::dialogs::git_graph::branch_names;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text =
        "commit A\nbranch dev\ncommit B\nbranch feature\ncommit C".to_string();

    assert_eq!(
        branch_names(&app.git_graph_dialog),
        vec!["main", "dev", "feature"]
    );
}
#[test]
fn git_graph_new_commit_on_main_leaves_other_branch_untouched() {
    use crate::app::dialogs::git_graph::insert_commit_after_selected;

    let mut app = test_app();
    app.open_git_graph_dialog();
    // 新建的 dev 还没有自己的提交，和 main 指向同一个提交。
    app.git_graph_dialog.text = "@commit aa|a|t|A\n@branch main aa\n@branch dev aa".to_string();
    app.git_graph_dialog.selected_commit = Some(0);

    insert_commit_after_selected(&mut app.git_graph_dialog);

    let src = &app.git_graph_dialog.text;
    assert!(src.contains("@parent n1 aa"));
    assert!(src.contains("@branch main n1"), "main 应前进到新提交");
    assert!(src.contains("@branch dev aa"), "dev 应保持在原提交不动");
}
#[test]
fn git_graph_checkout_appends_after_all_events() {
    use crate::app::dialogs::git_graph::append_checkout;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text =
        "commit A\nbranch dev\ncheckout main\ncommit B\ncolor main #2563EB".to_string();
    app.git_graph_dialog.selected_line = Some(0);

    append_checkout(&mut app.git_graph_dialog, "dev");

    let src = &app.git_graph_dialog.text;
    assert!(
        src.lines().nth(4) == Some("checkout dev"),
        "切换分支必须追加在最后一条事件之后、color 之前"
    );
    let graph = crate::render::parse_gitgraph(src);
    assert_eq!(graph.current_branch, "dev");
}
#[test]
fn git_graph_new_commit_follows_current_branch_not_selected_node() {
    use crate::app::dialogs::git_graph::insert_commit_after_selected;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "@commit aa|a|t|A\n@commit bb|b|t|B\n@parent bb aa\n@branch main bb\n@branch dev aa\ncheckout dev".to_string();
    // 画布上选中的是 main 的根提交，但当前分支是 dev。
    app.git_graph_dialog.selected_commit = Some(0);

    insert_commit_after_selected(&mut app.git_graph_dialog);

    let src = &app.git_graph_dialog.text;
    assert!(
        src.contains("@parent n2 aa"),
        "新提交应接在当前 dev 的 tip 上"
    );
    assert!(src.contains("@branch dev n2"), "dev 引用应前进");
    assert!(src.contains("@branch main bb"), "main 引用不应被带走");
}
#[test]
fn git_graph_merge_picker_excludes_current_and_writes_real_merge() {
    use crate::app::dialogs::git_graph::{append_merge, merge_candidates};

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit A\nbranch develop\ncommit B\ncheckout main".to_string();

    assert_eq!(merge_candidates(&app.git_graph_dialog), vec!["develop"]);
    append_merge(&mut app.git_graph_dialog, "develop", "合并 develop");

    let src = &app.git_graph_dialog.text;
    assert!(src.trim_end().ends_with("merge develop 合并 develop"));
    let graph = crate::render::parse_gitgraph(src);
    let merge = graph.commits.last().expect("应有合并提交");
    assert_eq!(merge.parents.len(), 2, "真正合并应有两个父节点");
}
#[test]
fn git_graph_new_branch_extends_chosen_source_branch() {
    use crate::app::dialogs::git_graph::append_branch;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit A\nbranch develop\ncommit B\ncheckout main".to_string();

    append_branch(&mut app.git_graph_dialog, "feature", "develop");

    let src = &app.git_graph_dialog.text;
    assert!(src.contains("checkout develop\nbranch feature"));
    let graph = crate::render::parse_gitgraph(src);
    assert_eq!(graph.current_branch, "feature");
    assert_eq!(
        graph.ref_commit("feature"),
        graph.ref_commit("develop"),
        "feature 应从 develop 的 tip 延伸"
    );
}
#[test]
fn git_graph_init_resets_canvas_to_single_main_node() {
    use crate::app::dialogs::git_graph::git_init;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text = "commit A\nbranch dev\ncommit B".to_string();

    git_init(&mut app.git_graph_dialog);

    let graph = crate::render::parse_gitgraph(&app.git_graph_dialog.text);
    assert_eq!(graph.commits.len(), 1);
    assert_eq!(graph.refs.len(), 1);
    assert_eq!(graph.refs[0].name, "main");
    assert_eq!(graph.refs[0].commit, 0);
    assert_eq!(graph.current_branch, "main");
    assert_eq!(app.git_graph_dialog.selected_commit, Some(0));
}
#[test]
fn git_graph_footer_stays_visible_after_git_init() {
    use crate::app::dialogs::git_graph::git_init;

    let ctx = egui::Context::default();
    let mut app = test_app();
    let mut frame = eframe::Frame::_new_kittest();
    app.home = false;
    app.open_git_graph_dialog();
    app.git_graph_dialog.detached = false;
    app.git_graph_dialog.text = (0..40)
        .map(|i| format!("commit 提交{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    git_init(&mut app.git_graph_dialog);

    let (mut shapes, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
    for _ in 0..4 {
        let (next, _) = run_real_frame_stable_ext(&ctx, &mut app, &mut frame, vec![]);
        shapes = next;
    }
    let labels: Vec<&str> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(labels.contains(&"取消"), "Git Init 后取消按钮不能消失");
    assert!(
        labels.contains(&"插入 Git 图"),
        "Git Init 后插入按钮不能消失"
    );
}
#[test]
fn git_graph_append_tag_targets_selected_commit() {
    use crate::app::dialogs::git_graph::append_tag;

    let mut app = test_app();
    app.open_git_graph_dialog();
    app.git_graph_dialog.text =
        "@commit aa|a|t|A\n@commit bb|b|t|B\n@parent bb aa\n@branch main bb".to_string();
    app.git_graph_dialog.selected_commit = Some(1);

    append_tag(&mut app.git_graph_dialog, "2026.12.7.1");

    let src = &app.git_graph_dialog.text;
    assert!(src.contains("@tag bb 2026.12.7.1"));
    let graph = crate::render::parse_gitgraph(src);
    assert_eq!(
        graph.tags,
        vec![("bb".to_string(), "2026.12.7.1".to_string())]
    );
}
