use super::*;
use markd_ui_architecture::{ArchitectureCanvas, ArchitectureGraph, ArchitectureStyle};
use std::sync::OnceLock;

/// 一个模板示例：标题 + 架构图源码（与文档围栏正文相同格式）。
#[derive(Clone, Copy, Debug)]
pub(crate) struct TemplateExample {
    pub title: &'static str,
    pub source: &'static str,
}

/// 模板分类（左侧叶子节点或顶部入口）。
#[derive(Clone, Debug)]
pub(crate) struct TemplateCategory {
    pub key: &'static str,
    pub label: &'static str,
    pub examples: Vec<TemplateExample>,
}

/// 左侧带图标的分类组，组内再分子分类。
#[derive(Clone, Debug)]
pub(crate) struct TemplateGroup {
    pub key: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub children: Vec<TemplateCategory>,
}

/// 模板弹窗的浏览状态。
#[derive(Clone, Debug)]
pub(crate) struct TemplateBrowserState {
    pub selected: String,
    pub query: String,
    pub expanded: Option<String>,
}

impl Default for TemplateBrowserState {
    fn default() -> Self {
        Self {
            selected: "community".to_string(),
            query: String::new(),
            expanded: None,
        }
    }
}

fn ex(title: &'static str, source: &'static str) -> TemplateExample {
    TemplateExample { title, source }
}

fn cat(
    key: &'static str,
    label: &'static str,
    items: &[(&'static str, &'static str)],
) -> TemplateCategory {
    TemplateCategory {
        key,
        label,
        examples: items.iter().map(|(t, s)| ex(t, s)).collect(),
    }
}

// ---------------------------------------------------------------------------
// 占位示例源码：形状都压在 640×380 以内，缩略预览能完整显示。
// ---------------------------------------------------------------------------

const SRC_FLOW: &str = "@node n0 30 80 96 46 rounded 开始\n\
@node n1 190 80 120 46 rect 收集需求\n\
@node n2 370 80 120 46 rect 方案评审\n\
@node n3 550 80 78 46 rounded 结束\n\
@edge n0 n1 bezier end -\n\
@edge n1 n2 bezier end -\n\
@edge n2 n3 bezier end -";

const SRC_FLOW2: &str = "@node n0 150 20 120 46 rounded 提交申请\n\
@node n1 150 110 140 66 diamond 资料齐全\n\
@node n2 20 240 130 46 rect 补充资料\n\
@node n3 320 240 130 46 rounded 审核通过\n\
@edge n0 n1 bezier end -\n\
@edge n1 n2 ortho end 否\n\
@edge n1 n3 ortho end 是\n\
@edge n2 n1 bezier end 重新提交";

const SRC_SWIM: &str = "@node n0 30 40 160 44 rect 用户填写\n\
@node n1 240 40 160 44 rect 主管审批\n\
@node n2 450 40 160 44 rect 财务复核\n\
@node n3 30 180 160 44 rounded 归档\n\
@node n4 240 180 160 44 rounded 通知结果\n\
@edge n0 n1 bezier end -\n\
@edge n1 n2 bezier end -\n\
@edge n2 n4 bezier end -\n\
@edge n4 n3 bezier end -";

const SRC_LAYERED: &str = "@node n0 30 130 100 46 rounded 客户端\n\
@node n1 230 60 140 46 rect 接入层\n\
@node n2 230 200 140 46 rect 网关\n\
@node n3 450 60 140 46 rect 应用服务\n\
@node n4 450 200 140 46 ellipse 数据存储\n\
@edge n0 n1 bezier end -\n\
@edge n0 n2 bezier end -\n\
@edge n1 n3 bezier end -\n\
@edge n2 n4 bezier end -";

const SRC_MICRO: &str = "@node n0 30 130 96 44 rounded 客户端\n\
@node n1 200 130 120 44 rect API 网关\n\
@node n2 400 40 130 44 rounded 用户服务\n\
@node n3 400 130 130 44 rounded 订单服务\n\
@node n4 400 220 130 44 rounded 支付服务\n\
@node n5 590 130 96 44 ellipse 消息队列\n\
@edge n0 n1 bezier end -\n\
@edge n1 n2 bezier end -\n\
@edge n1 n3 bezier end -\n\
@edge n1 n4 bezier end -\n\
@edge n3 n5 bezier end 事件";

const SRC_GRID: &str = "@node n0 30 30 150 64 rounded 关键业务\n\
@node n1 230 30 150 64 rounded 客户关系\n\
@node n2 430 30 150 64 rounded 价值主张\n\
@node n3 30 160 150 64 rounded 渠道通路\n\
@node n4 230 160 150 64 rounded 成本结构\n\
@node n5 430 160 150 64 rounded 收入来源\n\
@edge n0 n2 bezier end -\n\
@edge n1 n2 bezier end -\n\
@edge n3 n5 bezier end -\n\
@edge n4 n5 bezier end -";

const SRC_TREE: &str = "@node n0 230 20 140 46 rounded 总体目标\n\
@node n1 30 150 130 46 rect 方向一\n\
@node n2 230 150 130 46 rect 方向二\n\
@node n3 430 150 130 46 rect 方向三\n\
@node n4 30 290 120 44 ellipse 措施 A\n\
@node n5 230 290 120 44 ellipse 措施 B\n\
@node n6 430 290 120 44 ellipse 措施 C\n\
@edge n0 n1 bezier end -\n\
@edge n0 n2 bezier end -\n\
@edge n0 n3 bezier end -\n\
@edge n1 n4 bezier end -\n\
@edge n2 n5 bezier end -\n\
@edge n3 n6 bezier end -";

const SRC_HUB: &str = "@node n0 230 140 150 60 rounded 核心主题\n\
@node n1 30 40 120 46 rect 分支一\n\
@node n2 430 40 120 46 rect 分支二\n\
@node n3 30 250 120 46 rounded 分支三\n\
@node n4 430 250 120 46 rounded 分支四\n\
@edge n0 n1 bezier end -\n\
@edge n0 n2 bezier end -\n\
@edge n0 n3 bezier end -\n\
@edge n0 n4 bezier end -";

const SRC_TIMELINE: &str = "@node n0 20 90 86 44 rounded 阶段一\n\
@node n1 160 90 86 44 rounded 阶段二\n\
@node n2 300 90 86 44 rounded 阶段三\n\
@node n3 440 90 86 44 rounded 阶段四\n\
@node n4 580 90 86 44 rounded 阶段五\n\
@edge n0 n1 bezier end -\n\
@edge n1 n2 bezier end -\n\
@edge n2 n3 bezier end -\n\
@edge n3 n4 bezier end -";

const SRC_FLOOR: &str = "@node n0 30 30 230 140 rect 客厅\n\
@node n1 310 30 180 140 rect 主卧\n\
@node n2 30 220 150 130 rect 厨房\n\
@node n3 220 220 140 130 rect 卫生间\n\
@node n4 400 220 140 130 rect 阳台\n\
@edge n0 n1 bezier none -\n\
@edge n0 n2 bezier none -\n\
@edge n0 n3 bezier none -";

const SRC_CIRCUIT: &str = "@node n0 30 100 110 54 ellipse 电源输入\n\
@node n1 230 40 120 50 rect 保护电路\n\
@node n2 230 170 120 50 rect 控制芯片\n\
@node n3 440 100 110 54 ellipse 负载输出\n\
@edge n0 n1 ortho end -\n\
@edge n0 n2 ortho end -\n\
@edge n1 n3 ortho end -\n\
@edge n2 n3 ortho end -";

const SRC_NETWORK: &str = "@node n0 20 130 110 48 rounded 互联网\n\
@node n1 200 130 120 48 rect 防火墙\n\
@node n2 400 40 130 48 rect 核心交换机\n\
@node n3 400 220 130 48 rect 接入交换机\n\
@node n4 590 40 90 48 rounded 服务器\n\
@node n5 590 220 90 48 rounded 办公终端\n\
@edge n0 n1 bezier end -\n\
@edge n1 n2 bezier end -\n\
@edge n1 n3 bezier end -\n\
@edge n2 n4 bezier end -\n\
@edge n3 n5 bezier end -";

const SRC_CLOUD: &str = "@node n0 30 130 110 48 rounded 用户请求\n\
@node n1 210 130 120 48 rect 负载均衡\n\
@node n2 410 40 140 48 rounded 云服务器\n\
@node n3 410 130 140 48 rounded 容器集群\n\
@node n4 410 220 140 48 ellipse 云数据库\n\
@edge n0 n1 bezier end -\n\
@edge n1 n2 bezier end -\n\
@edge n1 n3 bezier end -\n\
@edge n3 n4 bezier end -";

const SRC_TABLE: &str = "@node n0 30 30 150 50 rect 目标一\n\
@node n1 230 30 150 50 rect 目标二\n\
@node n2 430 30 150 50 rect 目标三\n\
@node n3 30 150 150 50 rounded 关键结果\n\
@node n4 230 150 150 50 rounded 关键结果\n\
@node n5 430 150 150 50 rounded 关键结果\n\
@edge n0 n3 bezier end -\n\
@edge n1 n4 bezier end -\n\
@edge n2 n5 bezier end -";

const SRC_ER: &str = "@node n0 30 40 130 52 rect 用户\n\
@node n1 250 40 130 52 rect 订单\n\
@node n2 470 40 130 52 rect 商品\n\
@node n3 130 200 110 54 ellipse 用户 ID\n\
@node n4 350 200 110 54 ellipse 订单 ID\n\
@edge n0 n1 bezier end 1:N\n\
@edge n1 n2 bezier end 1:N\n\
@edge n0 n3 bezier none -\n\
@edge n1 n4 bezier none -";

/// 顶部固定入口：推荐模板 / 最近使用 / 个人模板 / 社区精选。
fn top_categories() -> &'static [TemplateCategory] {
    static TOP: OnceLock<Vec<TemplateCategory>> = OnceLock::new();
    TOP.get_or_init(|| {
        vec![
            cat(
                "recommend",
                "推荐模板",
                &[
                    ("三层架构图", SRC_LAYERED),
                    ("订单处理流程", SRC_FLOW),
                    ("项目里程碑计划", SRC_TIMELINE),
                    ("UML 组件图", SRC_HUB),
                ],
            ),
            cat(
                "recent",
                "最近使用",
                &[
                    ("用户注册流程", SRC_FLOW2),
                    ("企业网络拓扑", SRC_NETWORK),
                    ("季度经营看板", SRC_GRID),
                ],
            ),
            cat(
                "personal",
                "个人模板",
                &[("我的架构草图", SRC_MICRO), ("个人读书笔记", SRC_TREE)],
            ),
            cat(
                "community",
                "社区精选",
                &[
                    ("业务战略执行模型BEM", SRC_LAYERED),
                    ("营销和运营的商业模式画布", SRC_GRID),
                    ("小红书商业模式", SRC_FLOW2),
                    ("武汉三日游攻略", SRC_TIMELINE),
                    ("医美产业链", SRC_TREE),
                    ("UML组件图", SRC_HUB),
                ],
            ),
        ]
    })
}

/// 左侧分类组：每个子分类都带有占位示例，后续可直接往列表里追加。
pub(crate) fn template_groups() -> &'static [TemplateGroup] {
    static GROUPS: OnceLock<Vec<TemplateGroup>> = OnceLock::new();
    GROUPS.get_or_init(|| {
        vec![
            TemplateGroup {
                key: "general",
                label: "通用",
                icon: "◇",
                children: vec![
                    cat(
                        "flowchart",
                        "流程图",
                        &[
                            ("订单处理流程", SRC_FLOW),
                            ("用户注册流程", SRC_FLOW2),
                            ("审批流程图", SRC_SWIM),
                        ],
                    ),
                    cat(
                        "mindmap",
                        "思维导图",
                        &[("项目规划思维导图", SRC_HUB), ("目标拆解导图", SRC_TREE)],
                    ),
                    cat(
                        "architecture",
                        "架构图",
                        &[
                            ("三层架构图", SRC_LAYERED),
                            ("微服务拓扑图", SRC_MICRO),
                            ("云上部署架构", SRC_CLOUD),
                        ],
                    ),
                    cat(
                        "diagrams",
                        "常用图示",
                        &[("四象限分析", SRC_GRID), ("核心关系图", SRC_HUB)],
                    ),
                    cat(
                        "charts",
                        "图表",
                        &[("月度数据看板", SRC_GRID), ("趋势阶段图", SRC_TIMELINE)],
                    ),
                    cat(
                        "research",
                        "科研汇报",
                        &[("课题研究框架", SRC_TREE), ("实验流程汇报", SRC_FLOW)],
                    ),
                ],
            },
            TemplateGroup {
                key: "engineering",
                label: "工程",
                icon: "⚙",
                children: vec![
                    cat(
                        "floorplan",
                        "房屋平面图",
                        &[("两室一厅平面图", SRC_FLOOR), ("办公室平面布局", SRC_FLOOR)],
                    ),
                    cat(
                        "circuit",
                        "电路工程",
                        &[("供电电路拓扑", SRC_CIRCUIT), ("信号回路图", SRC_CIRCUIT)],
                    ),
                    cat(
                        "process",
                        "工艺流程",
                        &[("生产工艺流程", SRC_FLOW2), ("质检工艺流程", SRC_SWIM)],
                    ),
                ],
            },
            TemplateGroup {
                key: "it",
                label: "IT",
                icon: "▣",
                children: vec![
                    cat(
                        "software",
                        "软件",
                        &[("UML 组件图", SRC_HUB), ("模块依赖图", SRC_TREE)],
                    ),
                    cat(
                        "database",
                        "数据库",
                        &[("ER 关系模型", SRC_ER), ("服务与数据库", SRC_MICRO)],
                    ),
                    cat(
                        "network",
                        "网络图",
                        &[("企业网络拓扑", SRC_NETWORK), ("机房网络部署", SRC_NETWORK)],
                    ),
                    cat(
                        "cloud",
                        "云服务",
                        &[("云上部署架构", SRC_CLOUD), ("服务调用拓扑", SRC_CLOUD)],
                    ),
                ],
            },
            TemplateGroup {
                key: "business",
                label: "商务",
                icon: "▤",
                children: vec![
                    cat(
                        "pm",
                        "项目管理",
                        &[("项目里程碑计划", SRC_TIMELINE), ("项目组织架构", SRC_TREE)],
                    ),
                    cat(
                        "sheet",
                        "表格",
                        &[("季度经营看板", SRC_GRID), ("OKR 对齐表", SRC_TABLE)],
                    ),
                    cat(
                        "quality",
                        "质量管理",
                        &[("质量闭环流程", SRC_FLOW), ("问题追溯流程", SRC_FLOW2)],
                    ),
                    cat(
                        "strategy",
                        "战略规划",
                        &[("战略执行模型", SRC_LAYERED), ("年度规划蓝图", SRC_TREE)],
                    ),
                    cat(
                        "market",
                        "市场分析",
                        &[("竞品分析矩阵", SRC_GRID), ("用户画像洞察", SRC_HUB)],
                    ),
                    cat(
                        "canvas",
                        "分析画布",
                        &[("商业模式画布", SRC_GRID), ("目标拆解画布", SRC_TABLE)],
                    ),
                ],
            },
            TemplateGroup {
                key: "education",
                label: "教育科学",
                icon: "✎",
                children: vec![
                    cat(
                        "science",
                        "科学",
                        &[("实验研究流程", SRC_FLOW), ("知识体系结构", SRC_TREE)],
                    ),
                    cat(
                        "preschool",
                        "学前教育",
                        &[("幼儿园一日流程", SRC_TIMELINE), ("家园共育结构", SRC_HUB)],
                    ),
                ],
            },
            TemplateGroup {
                key: "more",
                label: "更多",
                icon: "⋯",
                children: vec![
                    cat(
                        "other",
                        "其他",
                        &[("会议纪要模板", SRC_TABLE), ("活动策划流程", SRC_FLOW2)],
                    ),
                    cat(
                        "life",
                        "生活娱乐",
                        &[("旅行计划路线", SRC_TIMELINE), ("聚会筹备清单", SRC_TREE)],
                    ),
                    cat(
                        "knowledge",
                        "综合整理",
                        &[("读书笔记结构", SRC_TREE), ("个人知识地图", SRC_HUB)],
                    ),
                ],
            },
        ]
    })
}

fn find_category(key: &str) -> Option<&'static TemplateCategory> {
    if let Some(c) = top_categories().iter().find(|c| c.key == key) {
        return Some(c);
    }
    template_groups()
        .iter()
        .flat_map(|g| g.children.iter())
        .find(|c| c.key == key)
}

fn collect_search(query: &str) -> Vec<TemplateExample> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    for c in top_categories() {
        for ex in &c.examples {
            if ex.title.to_lowercase().contains(&q)
                && !out.iter().any(|e: &TemplateExample| e.title == ex.title)
            {
                out.push(*ex);
            }
        }
    }
    for g in template_groups() {
        for c in &g.children {
            for ex in &c.examples {
                if ex.title.to_lowercase().contains(&q)
                    && !out.iter().any(|e: &TemplateExample| e.title == ex.title)
                {
                    out.push(*ex);
                }
            }
        }
    }
    out
}

impl ArchitectureDialog {
    /// 打开模板选择弹窗（每次打开回到默认的「社区精选」）。
    pub(crate) fn open_template_dialog(&mut self) {
        self.template_dialog = true;
        self.template_state = TemplateBrowserState::default();
    }

    /// 模板选择弹窗：左侧分类，右侧示例卡片网格，上方带搜索框。
    pub(crate) fn draw_template_modal(&mut self, ctx: &egui::Context) {
        if !self.template_dialog {
            return;
        }
        let mut state = std::mem::take(&mut self.template_state);
        let mut window_open = true;
        let mut close = false;
        let mut picked: Option<TemplateExample> = None;
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        let dark = ui_dark(ctx);
        let accent = egui::Color32::from_rgb(37, 99, 235);
        let side_bg = if dark {
            egui::Color32::from_rgb(27, 31, 39)
        } else {
            egui::Color32::from_rgb(247, 248, 251)
        };
        let main_bg = if dark {
            egui::Color32::from_rgb(22, 25, 32)
        } else {
            egui::Color32::WHITE
        };
        let card_bg = if dark {
            egui::Color32::from_rgb(34, 38, 48)
        } else {
            egui::Color32::from_rgb(245, 247, 250)
        };
        let border = if dark {
            egui::Color32::from_rgb(58, 65, 80)
        } else {
            egui::Color32::from_rgb(228, 232, 240)
        };
        let text_color = if dark {
            egui::Color32::from_rgb(230, 235, 245)
        } else {
            egui::Color32::from_rgb(30, 41, 59)
        };
        let dim = egui::Color32::from_rgb(148, 163, 184);

        let mut preview_style = ArchitectureStyle::default();
        preview_style.background = egui::Color32::WHITE;
        preview_style.grid = egui::Color32::from_rgb(241, 244, 248);
        preview_style.grid_step = 14.0;

        egui::Window::new("插入模板")
            .id(egui::Id::NULL.with("markd_architecture_template_browser"))
            .open(&mut window_open)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(960.0, 600.0))
            .frame(
                egui::Frame::new()
                    .inner_margin(egui::Margin::same(0))
                    .corner_radius(12.0)
                    .fill(main_bg),
            )
            .show(ctx, |ui| {
                ui.set_min_size(egui::vec2(960.0, 600.0));
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                ui.horizontal(|ui| {
                    // 左侧分类栏
                    let (side_rect, _) =
                        ui.allocate_exact_size(egui::vec2(190.0, 600.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        side_rect,
                        egui::CornerRadius {
                            nw: 12,
                            sw: 12,
                            ne: 0,
                            se: 0,
                        },
                        side_bg,
                    );
                    let mut side_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(side_rect.shrink2(egui::vec2(8.0, 10.0)))
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    egui::ScrollArea::vertical()
                        .id_salt("arch_template_sidebar_scroll")
                        .auto_shrink([false, false])
                        .show(&mut side_ui, |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                            for c in top_categories() {
                                let selected = state.selected == c.key;
                                if template_side_item(
                                    ui,
                                    Some(template_top_icon(c.key)),
                                    c.label,
                                    selected,
                                    accent,
                                    text_color,
                                    dim,
                                ) {
                                    state.selected = c.key.to_string();
                                }
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(6.0);
                            for g in template_groups() {
                                let expanded = state.expanded.as_deref() == Some(g.key);
                                let (head_rect, head_resp) = ui.allocate_exact_size(
                                    egui::vec2(174.0, 34.0),
                                    egui::Sense::click(),
                                );
                                if head_resp.hovered() {
                                    ui.painter().rect_filled(
                                        head_rect,
                                        6.0,
                                        if dark {
                                            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 14)
                                        } else {
                                            egui::Color32::from_rgb(238, 241, 247)
                                        },
                                    );
                                }
                                let p = ui.painter_at(head_rect);
                                p.text(
                                    egui::pos2(head_rect.left() + 12.0, head_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    g.icon,
                                    egui::FontId::proportional(14.0),
                                    text_color,
                                );
                                p.text(
                                    egui::pos2(head_rect.left() + 34.0, head_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    g.label,
                                    egui::FontId::proportional(13.5),
                                    text_color,
                                );
                                p.text(
                                    egui::pos2(head_rect.right() - 14.0, head_rect.center().y),
                                    egui::Align2::CENTER_CENTER,
                                    if expanded { "⌄" } else { "›" },
                                    egui::FontId::proportional(14.0),
                                    dim,
                                );
                                if head_resp.clicked() {
                                    if expanded {
                                        state.expanded = None;
                                    } else {
                                        state.expanded = Some(g.key.to_string());
                                        if let Some(first) = g.children.first() {
                                            state.selected = first.key.to_string();
                                        }
                                    }
                                }
                                if expanded {
                                    for child in &g.children {
                                        let selected = state.selected == child.key;
                                        if template_side_item(
                                            ui,
                                            None,
                                            child.label,
                                            selected,
                                            accent,
                                            text_color,
                                            dim,
                                        ) {
                                            state.selected = child.key.to_string();
                                        }
                                    }
                                }
                            }
                        });

                    // 右侧内容区
                    let right_w = 960.0 - 190.0;
                    let mut right_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(egui::Rect::from_min_size(
                                egui::pos2(side_rect.right(), side_rect.top()),
                                egui::vec2(right_w, 600.0),
                            ))
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(18, 12))
                        .show(&mut right_ui, |ui| {
                            ui.set_width(right_w - 36.0);
                            ui.set_height(576.0);
                            ui.horizontal(|ui| {
                                let row_w = ui.available_width();
                                ui.allocate_ui_with_layout(
                                    egui::vec2(row_w - 30.0, 30.0),
                                    egui::Layout::centered_and_justified(
                                        egui::Direction::LeftToRight,
                                    ),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new("插入模板")
                                                .size(16.0)
                                                .strong()
                                                .color(text_color),
                                        );
                                    },
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("✕").size(14.0).color(dim),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    close = true;
                                }
                            });
                            ui.add_space(6.0);
                            // 搜索框
                            let (search_rect, _) = ui
                                .allocate_exact_size(egui::vec2(360.0, 34.0), egui::Sense::hover());
                            let sp = ui.painter_at(search_rect);
                            sp.rect_filled(search_rect, 8.0, card_bg);
                            sp.rect_stroke(
                                search_rect,
                                8.0,
                                egui::Stroke::new(1.0, border),
                                egui::StrokeKind::Inside,
                            );
                            let mag =
                                egui::pos2(search_rect.left() + 15.0, search_rect.center().y - 1.0);
                            sp.circle_stroke(mag, 4.2, egui::Stroke::new(1.4, dim));
                            sp.line_segment(
                                [mag + egui::vec2(3.0, 3.0), mag + egui::vec2(6.5, 6.5)],
                                egui::Stroke::new(1.4, dim),
                            );
                            let mut search_ui = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(egui::Rect::from_min_max(
                                        egui::pos2(
                                            search_rect.left() + 28.0,
                                            search_rect.top() + 6.0,
                                        ),
                                        egui::pos2(
                                            search_rect.right() - 8.0,
                                            search_rect.bottom() - 6.0,
                                        ),
                                    ))
                                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                            );
                            search_ui.add(
                                egui::TextEdit::singleline(&mut state.query)
                                    .frame(egui::Frame::NONE)
                                    .hint_text(egui::RichText::new("搜索绘图...").color(dim))
                                    .desired_width(f32::INFINITY)
                                    .text_color(text_color),
                            );
                            ui.add_space(8.0);

                            let searching = !state.query.trim().is_empty();
                            let current = find_category(&state.selected);
                            let (heading, examples): (String, Vec<TemplateExample>) = if searching {
                                ("搜索结果".to_string(), collect_search(&state.query))
                            } else {
                                let c = current.unwrap_or_else(|| &top_categories()[3]);
                                (c.label.to_string(), c.examples.clone())
                            };
                            ui.label(
                                egui::RichText::new(heading)
                                    .size(16.0)
                                    .strong()
                                    .color(text_color),
                            );
                            ui.add_space(6.0);

                            egui::ScrollArea::vertical()
                                .id_salt("arch_template_cards_scroll")
                                .auto_shrink([false, false])
                                .max_height(468.0)
                                .show(ui, |ui| {
                                    if examples.is_empty() {
                                        ui.add_space(24.0);
                                        ui.label(
                                            egui::RichText::new("没有找到匹配的模板")
                                                .size(13.0)
                                                .color(dim),
                                        );
                                        return;
                                    }
                                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 10.0);
                                    ui.horizontal_wrapped(|ui| {
                                        for example in examples {
                                            let (rect, resp) = ui.allocate_exact_size(
                                                egui::vec2(228.0, 162.0),
                                                egui::Sense::click(),
                                            );
                                            if resp.hovered() {
                                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            let p = ui.painter_at(rect);
                                            p.rect_filled(rect, 10.0, card_bg);
                                            p.rect_stroke(
                                                rect,
                                                10.0,
                                                egui::Stroke::new(
                                                    if resp.hovered() { 1.5 } else { 1.0 },
                                                    if resp.hovered() { accent } else { border },
                                                ),
                                                egui::StrokeKind::Inside,
                                            );
                                            let preview_rect = egui::Rect::from_min_size(
                                                rect.min + egui::vec2(8.0, 8.0),
                                                egui::vec2(212.0, 108.0),
                                            );
                                            p.rect_filled(preview_rect, 7.0, egui::Color32::WHITE);
                                            let graph =
                                                ArchitectureGraph::from_source(example.source);
                                            let mut preview_ui = ui.new_child(
                                                egui::UiBuilder::new()
                                                    .max_rect(preview_rect.shrink(1.0))
                                                    .layout(egui::Layout::top_down(
                                                        egui::Align::Min,
                                                    )),
                                            );
                                            let _ = ArchitectureCanvas::draw_readonly(
                                                &mut preview_ui,
                                                &graph,
                                                &preview_style,
                                                preview_rect.size(),
                                            );
                                            // 右侧圆点点缀色条（与参考图风格一致）。
                                            for i in 0..4 {
                                                p.circle_filled(
                                                    egui::pos2(
                                                        rect.right() - 14.0,
                                                        rect.bottom() - 14.0 - i as f32 * 7.0,
                                                    ),
                                                    1.8,
                                                    [
                                                        egui::Color32::from_rgb(59, 130, 246),
                                                        egui::Color32::from_rgb(16, 185, 129),
                                                        egui::Color32::from_rgb(245, 158, 11),
                                                        egui::Color32::from_rgb(239, 68, 68),
                                                    ][i],
                                                );
                                            }
                                            let galley = p.layout(
                                                example.title.to_string(),
                                                egui::FontId::proportional(13.5),
                                                text_color,
                                                196.0,
                                            );
                                            p.galley(
                                                egui::pos2(
                                                    rect.left() + 12.0,
                                                    preview_rect.bottom() + 10.0,
                                                ),
                                                galley,
                                                text_color,
                                            );
                                            let resp = resp.on_hover_text(example.title);
                                            if resp.clicked() {
                                                picked = Some(example);
                                            }
                                        }
                                    });
                                });
                        });
                });
            });
        if let Some(example) = picked {
            self.apply_template_example(example);
            self.template_dialog = false;
            self.template_state = TemplateBrowserState::default();
        } else if close || !window_open {
            self.template_dialog = false;
            self.template_state = TemplateBrowserState::default();
        } else {
            self.template_state = state;
        }
    }

    /// 用选中的示例替换当前画布（可撤销）。
    pub(crate) fn apply_template_example(&mut self, example: TemplateExample) {
        let graph = ArchitectureGraph::from_source(example.source);
        if graph.node_count() == 0 {
            return;
        }
        self.canvas.push_history(&self.graph);
        self.graph = graph;
        self.canvas.clear_selection();
        self.image_notice = Some(format!("已应用模板「{}」", example.title));
    }
}

fn ui_dark(ctx: &egui::Context) -> bool {
    ctx.global_style().visuals.dark_mode
}

fn template_top_icon(key: &str) -> &'static str {
    match key {
        "recommend" => "☆",
        "recent" => "◷",
        "personal" => "▤",
        "community" => "◉",
        _ => "◇",
    }
}

#[allow(clippy::too_many_arguments)]
fn template_side_item(
    ui: &mut egui::Ui,
    icon: Option<&str>,
    label: &str,
    selected: bool,
    accent: egui::Color32,
    text_color: egui::Color32,
    dim: egui::Color32,
) -> bool {
    let dark = ui.visuals().dark_mode;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(174.0, 36.0), egui::Sense::click());
    let p = ui.painter_at(rect);
    if selected {
        p.rect_filled(
            rect,
            7.0,
            if dark {
                egui::Color32::from_rgba_unmultiplied(59, 130, 246, 40)
            } else {
                egui::Color32::from_rgb(232, 240, 255)
            },
        );
    } else if resp.hovered() {
        p.rect_filled(
            rect,
            7.0,
            if dark {
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 14)
            } else {
                egui::Color32::from_rgb(238, 241, 247)
            },
        );
    }
    let fg = if selected { accent } else { text_color };
    let mut text_x = rect.left() + 12.0;
    if let Some(icon) = icon {
        p.text(
            egui::pos2(rect.left() + 18.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            icon,
            egui::FontId::proportional(14.0),
            if selected { accent } else { dim },
        );
        text_x = rect.left() + 36.0;
    }
    p.text(
        egui::pos2(text_x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.5),
        fg,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// 测试用：把全部顶层入口与分组子分类展开成 (标签, [(标题, 源码)]) 清单。
#[cfg(test)]
pub(crate) fn template_debug_categories() -> Vec<(String, Vec<(String, &'static str)>)> {
    let mut out = Vec::new();
    for c in top_categories() {
        out.push((
            c.label.to_string(),
            c.examples
                .iter()
                .map(|e| (e.title.to_string(), e.source))
                .collect(),
        ));
    }
    for g in template_groups() {
        assert!(!g.children.is_empty(), "分组 {} 应有子分类", g.label);
        for c in &g.children {
            out.push((
                c.label.to_string(),
                c.examples
                    .iter()
                    .map(|e| (e.title.to_string(), e.source))
                    .collect(),
            ));
        }
    }
    out
}
