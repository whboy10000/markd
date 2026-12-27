//! 回归：Mermaid 下拉里的每一个模板都必须画成图形，不能退回逐行代码文本。

use super::*;

/// 渲染一个块，返回 (画布上的文字, 图形整体高度)。
fn render_texts(block: &Block) -> (Vec<String>, f32) {
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 900.0));
    let outline: Vec<OutlineItem> = Vec::new();
    let folded: HashSet<usize> = HashSet::new();
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let mut height = 0.0;
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let mut env = RenderEnv {
                    theme: &theme,
                    ctx: &ctx,
                    images: &mut images,
                    base_dir: None,
                    outline: &outline,
                    actions: &mut actions,
                    max_width: 800.0,
                    cross_sel: None,
                    folded: &folded,
                    group_tab: 0,
                    code_wrap: false,
                    quote_first: true,
                    quote_last: true,
                };
                let resp = render_block(ui, 0, block, &mut env, false);
                height = resp.rect.height();
            });
        },
    );
    let texts = out
        .shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(ts) => Some(ts.galley.text().to_string()),
            _ => None,
        })
        .collect();
    out.textures_delta.clear();
    (texts, height)
}

/// 每个模板里必须真的画出来的关键文字，防止「没回退但画了张空白图」。
fn expected_texts(id: &str) -> &'static [&'static str] {
    match id {
        "flowchart" => &["开始", "执行发布", "结束"],
        "swimlane" => &["销售团队", "发现线索", "确认签约"],
        "block" => &["客户端", "API 网关", "数据库"],
        "architecture" => &["应用层", "Web 客户端", "用户数据库"],
        "c4" => &["系统上下文图", "Markdown 编辑器", "用户"],
        "mindmap" => &["Markdown 编辑器", "即时渲染", "Mermaid"],
        "class" => &["Animal", "makeSound()", "Dog"],
        "sequence" => &["用户", "点击登录", "返回 Token"],
        "state" => &["Idle", "Running", "启动"],
        "er" => &["CUSTOMER", "created_at", "下单"],
        "usecase" => &["在线商城", "浏览商品", "顾客"],
        "requirement" => &["loginReq", "用户可以使用账号密码登录", "satisfies"],
        "eventmodeling" => &["ShopUI", "AddToCart", "ItemAdded"],
        "gitgraph" => &["a3f82c1", "d4e8f3a", "b9d7e21", "feature"],
        "pie" => &["浏览器市场份额", "Chrome"],
        "xychart" => &["月度活跃用户", "1月", "1200"],
        "quadrant" => &["功能优先级", "核心编辑", "优先做"],
        "radar" => &["能力评估", "编程", "Alice"],
        "sankey" => &["流量来源", "注册", "官网"],
        "treemap" => &["磁盘占用", "项目 A", "420"],
        "packet" => &["TCP 头部", "Source Port", "Checksum"],
        "json" => &["service", "markd", "features"],
        "yaml" => &["name", "markd-docs", "runs-on"],
        "gantt" => &["项目排期", "需求分析", "预发布验证"],
        "timeline" => &["产品迭代", "2024", "原型上线"],
        "kanban" => &["待办", "编写 Mermaid 文档", "已完成"],
        "journey" => &["用户购物旅程", "浏览首页", "支付成功"],
        "ishikawa" => &["发布延迟", "流程", "构建机器不足"],
        "cynefin" => &["决策域", "Complex", "探索根因"],
        "venn" => &["团队技能交集", "前端", "全栈"],
        "wardley" => &["产品价值地图", "用户", "图表引擎"],
        "railroad-ir" => &["简单表达式", "let", "identifier"],
        "railroad-ebnf" => &["数字定义", "0", "9"],
        "railroad-abnf" => &["电子邮箱", "@", "local-part"],
        "railroad-peg" => &["计算器文法", "Term", "Factor"],
        "treeview" => &["markd", "crates", "README.md"],
        _ => &[],
    }
}

/// 遍历 Mermaid 下拉的全部模板：首行关键字若被原样画出来，说明走了代码回退分支。
#[test]
fn all_mermaid_templates_render_graphics() {
    let mut missing: Vec<String> = Vec::new();
    for d in markd_ui_mermaid::all_diagrams() {
        let tpl = d.template;
        let label = d.name_zh;
        let doc = crate::document::Document::new(tpl, None);
        assert_eq!(doc.blocks.len(), 1, "{label} 应解析为单块");
        let first = tpl.lines().nth(1).unwrap_or_default().trim().to_lowercase();
        let (texts, height) = render_texts(&doc.blocks[0]);
        assert!(height > 40.0, "{label} 应画出有高度的图形，实际 {height}");
        // 思维导图会把 `mindmap` 作为图内眉题画出，不算回退。
        if d.id != "mindmap" && texts.iter().any(|t| t.trim().to_lowercase() == first) {
            missing.push(format!("{label}({})", d.id));
        }
        for need in expected_texts(d.id) {
            assert!(
                texts.iter().any(|t| t.contains(need)),
                "{label}({}) 的图形里应出现 {need:?}，实际文字：{texts:?}",
                d.id
            );
        }
    }
    assert!(
        missing.is_empty(),
        "以下图类型仍回退为代码文本，需要实现渲染：{missing:?}"
    );
}

/// Git 图矢量快照（人工核对连线几何用）：
/// `MARKD_GIT_SVG=/tmp/git.svg cargo test -p markd-ui-render git_svg_snapshot -- --nocapture`
/// 未设置环境变量时跳过，不影响常规测试。
#[test]
fn git_svg_snapshot() {
    let Some(path) = std::env::var_os("MARKD_GIT_SVG") else {
        return;
    };
    let tpl = markd_ui_mermaid::template_for("gitgraph").unwrap();
    let doc = crate::document::Document::new(tpl, None);
    let theme = Theme::get(ThemeKind::Light);
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 900.0));
    let outline: Vec<OutlineItem> = Vec::new();
    let folded: HashSet<usize> = HashSet::new();
    let mut images = ImageCache::new();
    let mut actions: Vec<Action> = Vec::new();
    let mut h = 0.0f32;
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let mut env = RenderEnv {
                    theme: &theme,
                    ctx: &ctx,
                    images: &mut images,
                    base_dir: None,
                    outline: &outline,
                    actions: &mut actions,
                    max_width: 800.0,
                    cross_sel: None,
                    folded: &folded,
                    group_tab: 0,
                    code_wrap: false,
                    quote_first: true,
                    quote_last: true,
                };
                h = render_block(ui, 0, &doc.blocks[0], &mut env, false)
                    .rect
                    .height();
            });
        },
    );
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="820" height="{:.0}"><rect width="820" height="{:.0}" fill="#ffffff"/>"##,
        h + 20.0,
        h + 20.0
    );
    for cs in &out.shapes {
        match &cs.shape {
            egui::Shape::LineSegment { points, stroke } => {
                svg.push_str(&format!(
                    r##"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="rgb({},{},{})" stroke-opacity="{:.2}" stroke-width="{:.1}"/>"##,
                    points[0].x, points[0].y, points[1].x, points[1].y,
                    stroke.color.r(), stroke.color.g(), stroke.color.b(),
                    stroke.color.a() as f64 / 255.0, stroke.width
                ));
            }
            egui::Shape::Circle(c) => {
                let s = &c.stroke;
                svg.push_str(&format!(
                    r##"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="rgb({},{},{})" stroke="rgb({},{},{})" stroke-width="{:.1}"/>"##,
                    c.center.x, c.center.y, c.radius,
                    c.fill.r(), c.fill.g(), c.fill.b(),
                    s.color.r(), s.color.g(), s.color.b(), s.width
                ));
            }
            egui::Shape::Rect(r) => {
                let c = r.fill;
                if c.a() > 0 {
                    svg.push_str(&format!(
                        r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="5" fill="rgb({},{},{})"/>"##,
                        r.rect.left(), r.rect.top(), r.rect.width(), r.rect.height(),
                        c.r(), c.g(), c.b()
                    ));
                }
            }
            egui::Shape::Text(t) => {
                let deg = t.angle * 180.0 / std::f32::consts::PI;
                let color = t.override_text_color.unwrap_or(t.fallback_color);
                let text = t.galley.text().replace('&', "&amp;").replace('<', "&lt;");
                svg.push_str(&format!(
                    r##"<text x="{:.1}" y="{:.1}" font-size="13" fill="rgb({},{},{})" transform="rotate({deg:.1} {:.1} {:.1})">{}</text>"##,
                    t.pos.x, t.pos.y + 11.0, color.r(), color.g(), color.b(),
                    t.pos.x, t.pos.y, text
                ));
            }
            _ => {}
        }
    }
    svg.push_str("</svg>");
    std::fs::write(&path, svg).expect("写 SVG 失败");
    out.textures_delta.clear();
    println!("##V 已写出 {}", std::path::PathBuf::from(&path).display());
}
