use super::*;
use egui::{Id, Pos2, Rect, UiBuilder};

/// 跑三帧设置窗口（让 Window/ScrollArea 布局稳定），最后一帧注入 events。
/// root Ui 用固定 Id：按下与松开必须算同一个控件，点击类测试依赖这一点。
/// 设置窗口的帧回放器：所有帧跑在同一个 Context 里。
/// 弹窗、焦点这类状态存在 egui 的内存里，每帧新建 Context 的写法点不开下拉，
/// 所以交互类测试必须用这个。
struct Frames {
    ctx: egui::Context,
    theme: Theme,
}

impl Frames {
    fn new() -> Self {
        Self {
            ctx: egui::Context::default(),
            theme: Theme::get(ThemeKind::Light),
        }
    }

    /// 跑一帧，返回这一帧的形状。
    fn frame(
        &mut self,
        s: &mut Settings,
        cfg: &mut Config,
        events: Vec<egui::Event>,
    ) -> Vec<egui::epaint::ClippedShape> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 800.0))),
            events,
            ..Default::default()
        };
        let Self { ctx, theme } = self;
        let mut out = ctx.run_ui(input, |root| {
            let ui = egui::Ui::new(
                root.clone(),
                Id::unique("settings_test_root"),
                UiBuilder::new(),
            );
            let ctx = ui.ctx().clone();
            let _ = s.show(&ctx, theme, cfg);
        });
        out.textures_delta.clear();
        std::mem::take(&mut out.shapes)
    }

    /// 连跑 `count` 帧空帧（让 Window / ScrollArea 布局稳定），返回最后一帧。
    fn idle(
        &mut self,
        s: &mut Settings,
        cfg: &mut Config,
        count: usize,
    ) -> Vec<egui::epaint::ClippedShape> {
        let mut shapes = Vec::new();
        for _ in 0..count {
            shapes = self.frame(s, cfg, Vec::new());
        }
        shapes
    }
}

/// 三帧：前两帧静默，最后一帧注入 events。
fn frames(
    s: &mut Settings,
    cfg: &mut Config,
    events: Vec<egui::Event>,
) -> Vec<egui::epaint::ClippedShape> {
    let mut h = Frames::new();
    let mut shapes = Vec::new();
    for i in 0..3 {
        let ev = if i == 2 { events.clone() } else { Vec::new() };
        shapes = h.frame(s, cfg, ev);
    }
    shapes
}

/// 以「该页 + 传入配置」渲染一页。
fn render(page: Page, cfg: &mut Config) -> Vec<egui::epaint::ClippedShape> {
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(page);
    frames(&mut s, cfg, Vec::new())
}

/// 在 `at` 所在的那块滚动区滚轮向下 `d` 像素。
fn scroll_down(at: Pos2, d: f32) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(at),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            // 内容被推上去才是「往下看」，所以是负 y。
            delta: egui::vec2(0.0, -d),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Default::default(),
        },
    ]
}

/// 相邻两帧之间内容滚动了多少：同一帧内所有文字都是刚性平移，所以把两帧同名文字的
/// y 差全列出来，出现次数最多的那个就是位移。导航栏与底部按钮不跟着滚，它们的差是 0，
/// 被「只认 4pt 以上」筛掉。
fn shift_between(prev: &[egui::epaint::ClippedShape], cur: &[egui::epaint::ClippedShape]) -> f32 {
    let ys = |sh: &[egui::epaint::ClippedShape], name: &str| -> Vec<f32> {
        sh.iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos.y),
                _ => None,
            })
            .collect()
    };
    let mut votes: std::collections::HashMap<i32, usize> = Default::default();
    let mut names: Vec<String> = Vec::new();
    for cs in cur {
        if let egui::Shape::Text(t) = &cs.shape {
            let n = t.galley.text().to_string();
            if !names.contains(&n) {
                names.push(n);
            }
        }
    }
    for n in &names {
        for py in ys(prev, n) {
            for cy in ys(cur, n) {
                let d = py - cy;
                if d > 4.0 {
                    *votes.entry((d * 10.0).round() as i32).or_default() += 1;
                }
            }
        }
    }
    votes
        .into_iter()
        .max_by_key(|(d, n)| (*n, -*d))
        .map(|(d, _)| d as f32 / 10.0)
        .unwrap_or(0.0)
}

/// 默认窗口 900×600，遇到图床表单、外观页 14 行取色器这类长列表时一帧仍画不全，
/// 折到页面下方的文字根本进不了绘制列表（导航栏 12 行在更矮时也会截）。这些测试要验的是
/// 「整页渲染了哪些项、各项各占一行」，与一眼能看到多少无关，所以把内容区和导航栏
/// 都逐段滚一遍，按每帧位移把文字折算回同一套文档 y 坐标，拼成一份「整页绘制结果」。
fn render_whole_page(page: Page, cfg: &mut Config) -> Vec<egui::epaint::ClippedShape> {
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(page);
    render_whole_page_with(&mut s, page, cfg)
}

/// 与 `render_whole_page` 相同，但允许调用方预先配置 `Settings`（勾选状态、状态报告等）。
fn render_whole_page_with(
    s: &mut Settings,
    page: Page,
    cfg: &mut Config,
) -> Vec<egui::epaint::ClippedShape> {
    s.open = true;
    s.page = Some(page);
    let mut h = Frames::new();
    let mut out = stitch(scroll_shots(&mut h, s, cfg, egui::pos2(600.0, 200.0)));
    // 搜索框下方新增了用户卡片，导航滚动区整体下移；取侧栏中部较稳妥的位置滚轮。
    out.extend(stitch(scroll_shots(
        &mut h,
        s,
        cfg,
        egui::pos2(110.0, 380.0),
    )));
    if page == Page::Table {
        // 表格页顶部钉着实时预览，属性列表在下方自己的滚动区里：
        // 鼠标滚轮要落在属性区，才能把整页属性拼齐。
        out.extend(stitch(scroll_shots(
            &mut h,
            s,
            cfg,
            egui::pos2(600.0, 460.0),
        )));
    }
    out
}

/// 从当前位置把 `at` 那块滚动区滚到底，返回每一帧的绘制结果（含起始帧）。
fn scroll_shots(
    h: &mut Frames,
    s: &mut Settings,
    cfg: &mut Config,
    at: Pos2,
) -> Vec<Vec<egui::epaint::ClippedShape>> {
    // 每帧滚 200pt：比行高（≈27pt）大得多，也比一屏小，相邻两帧必有一段重叠可供比对。
    const STEP: f32 = 200.0;
    let mut shots = vec![h.idle(s, cfg, 1)];
    let mut still = 0;
    for _ in 0..40 {
        let last = shots.last().expect("至少有一帧");
        let f = h.frame(s, cfg, scroll_down(at, STEP));
        // 滚动比鼠标慢一帧生效，所以「这一帧和上一帧一字不差」出现两次才算到底。
        still = if texts(&f) == texts(last) {
            still + 1
        } else {
            0
        };
        shots.push(f);
        if still >= 2 {
            break;
        }
    }
    shots
}

/// 把逐帧滚动的结果折算回同一套文档 y 坐标。
fn stitch(shots: Vec<Vec<egui::epaint::ClippedShape>>) -> Vec<egui::epaint::ClippedShape> {
    let (first, rest) = shots.split_first().expect("至少有一帧");
    let mut out = first.clone();
    let mut acc = 0.0;
    let mut prev = first;
    for cur in rest {
        acc += shift_between(prev, cur);
        for cs in cur {
            let egui::Shape::Text(t) = &cs.shape else {
                continue;
            };
            let name = t.galley.text().to_string();
            // 上一帧里同位置已有这条文字：那是导航栏/底部按钮，不跟着滚，已在 out 里。
            let anchored = prev.iter().any(|p| match &p.shape {
                egui::Shape::Text(pt) => {
                    pt.galley.text() == name && (pt.pos.y - t.pos.y).abs() < 0.5
                }
                _ => false,
            });
            if anchored {
                continue;
            }
            let mut moved = cs.clone();
            if let egui::Shape::Text(mt) = &mut moved.shape {
                mt.pos.y += acc;
            }
            out.push(moved);
        }
        prev = cur;
    }
    out
}

/// 某个文本第一次出现的位置（整个窗口范围内找）。
fn find_pos(shapes: &[egui::epaint::ClippedShape], name: &str) -> Option<Pos2> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
        _ => None,
    })
}

/// 这一帧里所有文本，用于断言「某段文字根本没出现」。
fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

/// 在 `name` 那块文字上点一下：移动 + 按下 + 松开。
fn click_at(shapes: &[egui::epaint::ClippedShape], name: &str) -> Vec<egui::Event> {
    // 点文字中心而不是左上角落点偏移：不同字体下字高/宽度不同，
    // 固定 +6,+5 在任一轴上都可能落到按钮外。
    let p = shapes
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect(name);
    vec![
        egui::Event::PointerMoved(p),
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ]
}

fn find_y(shapes: &[egui::epaint::ClippedShape], name: &str) -> Option<f32> {
    shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos.y),
        _ => None,
    })
}

/// 图片模式默认「两者共存」，且三档都能在设置里显示。
#[test]
fn image_mode_row_shows_both_by_default_and_all_three_options() {
    let mut cfg = Config::default();
    let shapes = render_whole_page(Page::Images, &mut cfg);
    assert!(find_pos(&shapes, "图片模式").is_some(), "应有图片模式一行");
    assert!(
        find_pos(&shapes, "共存模式保留本地链接").is_some(),
        "共存模式应能设置上传后保留本地链接"
    );
    assert!(
        find_pos(&shapes, "两者共存").is_some(),
        "新配置默认两者共存，{:?}",
        texts(&shapes)
    );
    for (mode, label) in [
        (ImageInsertMode::Cloud, "云端模式"),
        (ImageInsertMode::Local, "本地模式"),
    ] {
        cfg.image_insert_mode = mode;
        let shapes = render_whole_page(Page::Images, &mut cfg);
        assert!(
            find_pos(&shapes, label).is_some(),
            "切到 {label} 后下拉应显示它，{:?}",
            texts(&shapes)
        );
    }
}

/// 图像页应有独立的「压缩与优化」分区，四个控件默认开启 / 质量 85。
#[test]
fn image_compression_section_is_visible_and_defaults_are_safe() {
    let mut cfg = Config::default();
    assert!(cfg.image_compress_on_insert);
    assert!(cfg.image_upload_optimize);
    assert!(cfg.image_upload_webp);
    assert_eq!(cfg.image_webp_quality, 85);
    let shapes = render_whole_page(Page::Images, &mut cfg);
    for label in [
        "压缩与优化",
        "插入图片时后台压缩",
        "上传图床前自动优化",
        "上传前转 WebP",
        "WebP 质量",
    ] {
        assert!(
            find_pos(&shapes, label).is_some(),
            "图像页缺少「{label}」：{:?}",
            texts(&shapes)
        );
    }
}

/// 图床各字段（用户名/仓库/分支/目录/令牌）应各占一行。
#[test]
fn image_host_fields_are_on_separate_rows() {
    let mut cfg = Config::default();
    cfg.image_host = crate::image_host::ImageHostKind::Gitee;
    let shapes = render_whole_page(Page::Images, &mut cfg);
    let ys: Vec<f32> = ["用户名", "仓库", "分支", "目录", "保存路径", "令牌"]
        .iter()
        .filter_map(|n| find_y(&shapes, n))
        .collect();
    assert_eq!(ys.len(), 6, "未找到全部图床字段标签：{ys:?}");
    for w in ys.windows(2) {
        assert!(w[1] - w[0] > 10.0, "字段应各占一行：{ys:?}");
    }
}

/// 令牌输入框的空值提示要按平台分开写：GitHub 必须点出 Contents 写权限。
#[test]
fn token_hint_names_the_permission_github_needs() {
    let mut cfg = Config {
        image_host: crate::image_host::ImageHostKind::Github,
        ..Default::default()
    };
    let shapes = render_whole_page(Page::Images, &mut cfg);
    let gh = find_y(&shapes, "GitHub 令牌（需 Contents 写权限）");
    assert!(
        gh.is_some(),
        "GitHub 应提示令牌权限，实际文本里没有那条提示"
    );
    // 同一份渲染里不能同时挂着 Gitee 的提示（否则平台分支没生效）。
    assert!(
        find_y(&shapes, "Gitee 私人令牌").is_none(),
        "选 GitHub 时不该显示 Gitee 的提示"
    );
    let mut cfg = Config {
        image_host: crate::image_host::ImageHostKind::Gitee,
        ..Default::default()
    };
    let shapes = render_whole_page(Page::Images, &mut cfg);
    assert!(
        find_y(&shapes, "Gitee 私人令牌").is_some(),
        "Gitee 分支要显示自己的提示"
    );
    assert!(
        find_y(&shapes, "GitHub 令牌（需 Contents 写权限）").is_none(),
        "选 Gitee 时不该显示 GitHub 的提示"
    );
}

/// GitHub 平台多一个「jsDelivr 加速访问」开关，默认关闭；其它仓库平台不显示。
#[test]
fn github_form_shows_jsdelivr_switch_only_for_github() {
    use crate::image_host::ImageHostKind;
    let mut cfg = Config {
        image_host: ImageHostKind::Github,
        ..Default::default()
    };
    assert!(!cfg.image_host_github_jsdelivr, "jsDelivr 加速默认关闭");
    let shapes = render_whole_page(Page::Images, &mut cfg);
    let y = find_y(&shapes, "jsDelivr 加速访问");
    assert!(
        y.is_some(),
        "GitHub 平台应显示 jsDelivr 加速开关：{:?}",
        texts(&shapes)
    );
    // 开关应排在令牌等表单行的下方，而不是夹在某两行字段中间。
    let token_y = find_y(&shapes, "令牌").expect("GitHub 表单应有令牌一行");
    assert!(y.unwrap() > token_y, "jsDelivr 开关应排在表单下方");
    for kind in [ImageHostKind::Gitee, ImageHostKind::Oss, ImageHostKind::Qiniu] {
        let mut other = Config {
            image_host: kind,
            ..Default::default()
        };
        let s = render_whole_page(Page::Images, &mut other);
        assert!(
            find_y(&s, "jsDelivr 加速访问").is_none(),
            "{} 不该出现 jsDelivr 开关",
            kind.label()
        );
    }
}

/// OSS 表单换成地域/存储空间/两把 AccessKey，仓库平台那几行不该出现。
#[test]
fn oss_form_shows_oss_fields_instead_of_repo_fields() {
    let mut cfg = Config {
        image_host: crate::image_host::ImageHostKind::Oss,
        ..Default::default()
    };
    let shapes = render_whole_page(Page::Images, &mut cfg);
    let names = [
        "地域",
        "存储空间",
        "AccessKey ID",
        "AccessKey Secret",
        "目录",
        "保存路径",
    ];
    let ys: Vec<f32> = names.iter().filter_map(|n| find_y(&shapes, n)).collect();
    assert_eq!(ys.len(), names.len(), "未找到全部 OSS 字段标签：{ys:?}");
    for w in ys.windows(2) {
        assert!(w[1] - w[0] > 10.0, "字段应各占一行：{ys:?}");
    }
    for gone in ["用户名", "仓库", "分支", "令牌"] {
        assert!(find_y(&shapes, gone).is_none(), "OSS 表单不该有 {gone}");
    }
    // 防空转：同一批标签在 Gitee 下必须反过来。
    let mut cfg2 = Config {
        image_host: crate::image_host::ImageHostKind::Gitee,
        ..Default::default()
    };
    let s2 = render_whole_page(Page::Images, &mut cfg2);
    assert!(find_y(&s2, "用户名").is_some(), "Gitee 应显示用户名");
    assert!(
        find_y(&s2, "AccessKey Secret").is_none(),
        "Gitee 不该显示 AccessKey 行"
    );
}

/// 七牛表单换成区域/空间名称/两把密钥/访问域名，仓库与 OSS 的行都不该出现；
/// 说明文字要点出「时钟不准会 401」与「测试域名只能 http」这两个实测会踩的坑。
#[test]
fn qiniu_form_shows_qiniu_fields_and_warns_about_the_test_domain() {
    use crate::image_host::ImageHostKind;
    let mut cfg = Config {
        image_host: ImageHostKind::Qiniu,
        ..Default::default()
    };
    let shapes = render_whole_page(Page::Images, &mut cfg);
    let names = [
        "区域",
        "空间名称",
        "AccessKey",
        "SecretKey",
        "访问域名",
        "目录",
        "保存路径",
    ];
    let ys: Vec<f32> = names.iter().filter_map(|n| find_y(&shapes, n)).collect();
    assert_eq!(ys.len(), names.len(), "未找到全部七牛字段标签：{ys:?}");
    for w in ys.windows(2) {
        assert!(w[1] - w[0] > 10.0, "字段应各占一行：{ys:?}");
    }
    for gone in ["用户名", "仓库", "分支", "令牌", "地域", "存储空间"] {
        assert!(find_y(&shapes, gone).is_none(), "七牛表单不该有 {gone}");
    }
    let says = |needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    assert!(says("时钟"), "七牛说明要点出上传凭证依赖本机时钟：{ys:?}");
    assert!(says("http://"), "七牛说明要交代测试域名只能走 http");
    // 防空转：换回 OSS / Gitee，同一批标签必须反过来。
    let mut oss = Config {
        image_host: ImageHostKind::Oss,
        ..Default::default()
    };
    let s = render_whole_page(Page::Images, &mut oss);
    assert!(find_y(&s, "存储空间").is_some(), "OSS 仍应显示存储空间");
    assert!(
        find_y(&s, "访问域名").is_none(),
        "OSS 不该出现七牛的访问域名"
    );
    assert!(
        find_y(&s, "区域").is_none(),
        "OSS 用的是「地域」不是「区域」"
    );
    let mut gitee = Config {
        image_host: ImageHostKind::Gitee,
        ..Default::default()
    };
    let s = render_whole_page(Page::Images, &mut gitee);
    assert!(
        find_y(&s, "SecretKey").is_none(),
        "Gitee 不该显示七牛的 SecretKey"
    );
    assert!(find_y(&s, "区域").is_none(), "Gitee 不该显示七牛的区域");
}

/// 火山引擎 TOS 表单换成 地域/存储桶/AccessKey/Secret Access Key，
/// 仓库平台、OSS 与七牛的行都不该出现；说明里要交代签名依赖本机时间。
#[test]
fn volc_form_shows_tos_fields_instead_of_the_other_platforms() {
    use crate::image_host::ImageHostKind;
    let mut cfg = Config {
        image_host: ImageHostKind::Volcengine,
        ..Default::default()
    };
    let shapes = render_whole_page(Page::Images, &mut cfg);
    let names = [
        "地域",
        "存储桶",
        "AccessKey",
        "Secret Access Key",
        "目录",
        "保存路径",
    ];
    let ys: Vec<f32> = names.iter().filter_map(|n| find_y(&shapes, n)).collect();
    assert_eq!(ys.len(), names.len(), "未找到全部火山字段标签：{ys:?}");
    for w in ys.windows(2) {
        assert!(w[1] - w[0] > 10.0, "字段应各占一行：{ys:?}");
    }
    for gone in [
        "用户名",
        "仓库",
        "分支",
        "令牌",
        "存储空间",
        "AccessKey ID",
        "AccessKey Secret",
        "区域",
        "空间名称",
        "访问域名",
    ] {
        assert!(find_y(&shapes, gone).is_none(), "火山表单不该有 {gone}");
    }
    let says = |needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    assert!(says("TOS4-HMAC-SHA256"), "说明要点出签名方案");
    assert!(says("时钟"), "说明要交代签名依赖本机时间");
    assert!(says("tos-"), "说明要给出地址拼法，便于核对桶与地域配对");
    // 防空转：换回 OSS 与七牛，同一批标签必须反过来。
    let mut oss = Config {
        image_host: ImageHostKind::Oss,
        ..Default::default()
    };
    let s = render_whole_page(Page::Images, &mut oss);
    assert!(find_y(&s, "存储空间").is_some(), "OSS 仍应显示存储空间");
    assert!(find_y(&s, "存储桶").is_none(), "OSS 不该出现火山的存储桶");
    assert!(
        find_y(&s, "Secret Access Key").is_none(),
        "OSS 用的是 AccessKey Secret"
    );
    let mut qiniu = Config {
        image_host: ImageHostKind::Qiniu,
        ..Default::default()
    };
    let s = render_whole_page(Page::Images, &mut qiniu);
    assert!(find_y(&s, "访问域名").is_some(), "七牛仍应显示访问域名");
    assert!(
        find_y(&s, "Secret Access Key").is_none(),
        "七牛用的是 SecretKey"
    );
}

/// 百度 BOS 表单同样是 地域/存储桶/AccessKey/Secret Access Key 四行，
/// 但与火山 TOS 的标签一字不差，所以这里靠说明文案与占位符把两个平台分开，
/// 而不是只看标签在不在（那样两个平台会同时通过，等于没测）。
#[test]
fn bos_form_shows_baidu_help_and_not_the_other_platforms() {
    use crate::image_host::ImageHostKind;
    let mut cfg = Config {
        image_host: ImageHostKind::Baidu,
        ..Default::default()
    };
    let shapes = render_whole_page(Page::Images, &mut cfg);
    let names = [
        "地域",
        "存储桶",
        "AccessKey",
        "Secret Access Key",
        "目录",
        "保存路径",
    ];
    let ys: Vec<f32> = names.iter().filter_map(|n| find_y(&shapes, n)).collect();
    assert_eq!(ys.len(), names.len(), "未找到全部百度字段标签：{ys:?}");
    for w in ys.windows(2) {
        assert!(w[1] - w[0] > 10.0, "字段应各占一行：{ys:?}");
    }
    for gone in [
        "用户名",
        "仓库",
        "分支",
        "令牌",
        "存储空间",
        "AccessKey ID",
        "AccessKey Secret",
        "区域",
        "空间名称",
        "访问域名",
    ] {
        assert!(find_y(&shapes, gone).is_none(), "百度表单不该有 {gone}");
    }
    let says = |needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    assert!(says("bce-auth-v1"), "说明要点出百度的签名方案");
    assert!(says("bcebos.com"), "说明要给出百度的地址拼法");
    assert!(says("华北-北京"), "地域占位符该给百度的控制台写法");
    assert!(!says("TOS4-HMAC-SHA256"), "百度的表单不该出现火山的签名名");
    assert!(!says("华北2"), "百度的表单不该出现火山的地域写法");
    // 防空转：切到火山（标签完全相同的那个平台）与七牛，上述特征必须反过来。
    let mut volc = Config {
        image_host: ImageHostKind::Volcengine,
        ..Default::default()
    };
    let v = render_whole_page(Page::Images, &mut volc);
    let vsays = |needle: &str| {
        v.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    assert!(vsays("TOS4-HMAC-SHA256"), "火山仍应说自己的签名");
    assert!(!vsays("bce-auth-v1"), "火山表单不该出现百度的签名名");
    assert!(find_y(&v, "存储桶").is_some(), "火山的存储桶行还在");
    let mut qiniu = Config {
        image_host: ImageHostKind::Qiniu,
        ..Default::default()
    };
    let q = render_whole_page(Page::Images, &mut qiniu);
    assert!(
        find_y(&q, "Secret Access Key").is_none(),
        "七牛用的是 SecretKey，不是 Secret Access Key"
    );
    assert!(find_y(&q, "访问域名").is_some(), "七牛仍应显示访问域名");
}

/// 华为云 OBS 表单是 区域/桶名/访问密钥 ID/秘密访问密钥 四行。
/// 「区域」这个标签七牛也用，所以互斥断言挑华为独有的三项，再加说明文案里的域名形态。
#[test]
fn obs_form_shows_huawei_fields_instead_of_the_other_platforms() {
    use crate::image_host::ImageHostKind;
    let mut cfg = Config {
        image_host: ImageHostKind::Huawei,
        ..Default::default()
    };
    let shapes = render_whole_page(Page::Images, &mut cfg);
    let names = [
        "区域",
        "桶名",
        "访问密钥 ID",
        "秘密访问密钥",
        "目录",
        "保存路径",
    ];
    let ys: Vec<f32> = names.iter().filter_map(|n| find_y(&shapes, n)).collect();
    assert_eq!(ys.len(), names.len(), "未找到全部华为字段标签：{ys:?}");
    for w in ys.windows(2) {
        assert!(w[1] - w[0] > 10.0, "字段应各占一行：{ys:?}");
    }
    for gone in [
        "用户名",
        "仓库",
        "分支",
        "令牌",
        "存储空间",
        "AccessKey Secret",
        "空间名称",
        "访问域名",
        "存储桶",
        "Secret Access Key",
    ] {
        assert!(find_y(&shapes, gone).is_none(), "华为表单不该有 {gone}");
    }
    let says = |needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    assert!(says("OBS"), "说明要点出华为的服务名");
    assert!(says("myhuaweicloud"), "说明要给出地址拼法");
    assert!(says("cn-east-3"), "区域占位符该给华为的区域编码写法");
    assert!(says("15 分钟"), "说明要交代 Date 头允许的时钟偏差");
    // 防空转：切到同样有「区域」行的七牛，与用「存储桶」的火山，特征必须反过来。
    let mut qiniu = Config {
        image_host: ImageHostKind::Qiniu,
        ..Default::default()
    };
    let q = render_whole_page(Page::Images, &mut qiniu);
    assert!(find_y(&q, "区域").is_some(), "七牛也有区域行");
    assert!(find_y(&q, "秘密访问密钥").is_none(), "七牛用的是 SecretKey");
    assert!(!q.iter().any(|cs| match &cs.shape {
        egui::Shape::Text(t) => t.galley.text().contains("myhuaweicloud"),
        _ => false,
    }));
    let mut volc = Config {
        image_host: ImageHostKind::Volcengine,
        ..Default::default()
    };
    let v = render_whole_page(Page::Images, &mut volc);
    assert!(find_y(&v, "存储桶").is_some(), "火山仍应显示存储桶");
    assert!(find_y(&v, "桶名").is_none(), "火山的标签不是桶名");
}

/// 外观页按参考页有四项：主题分段、导航窗格三态、强调色圆点、紧凑工具栏开关。
#[test]
fn appearance_tab_has_theme_accent_and_compact_rows() {
    let mut cfg = Config::default();
    let shapes = render_whole_page(Page::Appearance, &mut cfg);
    let ts = texts(&shapes);
    for name in [
        "主题",
        "导航窗格",
        "强调色",
        "紧凑工具栏",
        "浅色",
        "深色",
        "跟随系统",
        "打开",
        "关闭",
        "默认",
    ] {
        assert!(ts.iter().any(|t| t == name), "外观页缺少「{name}」：{ts:?}");
    }
    for desc in [
        "界面明暗，可跟随系统外观。",
        "控制左侧文档大纲的显示状态；「打开」始终展开，「关闭」始终收起，「默认」按新建/拖入文件偏好决定并默认收起。",
        "用于选中态、开关与主要按钮。",
        "减小按钮间距，一屏显示更多工具。",
    ] {
        assert!(
            !ts.iter().any(|t| t == desc),
            "外观页说明应收进悬停提示，不再平铺「{desc}」：{ts:?}"
        );
    }
    assert!(
        ts.iter().filter(|t| t.as_str() == "?").count() >= 4,
        "每行设置项应带问号帮助图标：{ts:?}"
    );
    assert!(
        !ts.iter().any(|t| t == "自定义颜色"),
        "外观页按参考页不再显示自定义颜色网格：{ts:?}"
    );
    for moved in ["代码块背景色", "代码块阴影"] {
        assert!(
            !ts.iter().any(|t| t == moved),
            "「{moved}」已迁到高级页，外观页不应再出现：{ts:?}"
        );
    }
}

/// 高级页应包含行内代码 / 代码块 / 代码组三组；行内代码有样式、配色与圆角配比控件。
#[test]
fn advanced_page_groups_inline_code_code_block_and_code_group() {
    let mut cfg = Config::default();
    let shapes = render_whole_page(Page::Advanced, &mut cfg);
    let ts = texts(&shapes);
    for name in [
        "行内代码",
        "默认样式",
        "文字颜色",
        "背景色",
        "边框",
        "圆角",
        "字重",
        "代码块",
        "代码块背景色",
        "代码块阴影",
        "代码组",
    ] {
        assert!(ts.iter().any(|t| t == name), "高级页缺少「{name}」：{ts:?}");
    }
    assert!(
        ts.iter().any(|t| t == "跟随主题"),
        "默认样式应默认显示「跟随主题」：{ts:?}"
    );
}

/// 高级页选择行内代码预设与自定义圆角：写入默认样式并同步弹窗初始选中项。
#[test]
fn advanced_inline_code_style_and_radius_write_config() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Advanced);
    let mut h = Frames::new();
    let frame = h.idle(&mut s, &mut cfg, 4);
    assert_eq!(cfg.inline_code_prefs.default_style, "theme");

    // 展开默认样式下拉并选「描边」。
    h.frame(&mut s, &mut cfg, click_at(&frame, "跟随主题"));
    let opened = h.idle(&mut s, &mut cfg, 2);
    assert!(
        texts(&opened).iter().any(|t| t == "描边"),
        "下拉应展开样式选项：{:?}",
        texts(&opened)
    );
    h.frame(&mut s, &mut cfg, click_at(&opened, "描边"));
    // 下拉有关闭淡出动画（0.2s），要多跑几帧等它彻底消失，否则残留浮层会盖住圆角行。
    let _ = h.idle(&mut s, &mut cfg, 16);
    assert_eq!(cfg.inline_code_prefs.default_style, "outline");
    assert_eq!(cfg.inline_code_prefs.last, "outline");

    // 圆角行靠近滚动区下缘，先往下滚一点让它完整露出再点「胶囊」。
    h.frame(
        &mut s,
        &mut cfg,
        scroll_down(egui::pos2(600.0, 300.0), 100.0),
    );
    let scrolled = h.idle(&mut s, &mut cfg, 2);
    h.frame(&mut s, &mut cfg, click_at(&scrolled, "胶囊"));
    let _ = h.idle(&mut s, &mut cfg, 2);
    assert_eq!(cfg.inline_code_prefs.default_style, "custom");
    assert_eq!(cfg.inline_code_prefs.last, "__custom__");
    let custom = cfg
        .inline_code_prefs
        .default_custom
        .as_ref()
        .expect("自定义默认样式应保存参数");
    assert_eq!(custom.radius, 999);
}

/// 点主题分段里的「深色」/「跟随系统」：配置要立刻切换。
#[test]
fn appearance_theme_segmented_writes_config() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Appearance);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    let click = click_at(&before, "深色");
    h.frame(&mut s, &mut cfg, click);
    h.frame(&mut s, &mut cfg, Vec::new());
    assert_eq!(cfg.theme, ThemeKind::Dark, "点「深色」应写入深色主题");
    assert!(!cfg.theme_follow_system);

    let before = h.idle(&mut s, &mut cfg, 2);
    let click = click_at(&before, "跟随系统");
    h.frame(&mut s, &mut cfg, click);
    h.frame(&mut s, &mut cfg, Vec::new());
    assert!(cfg.theme_follow_system, "点「跟随系统」应打开跟随位");
}

/// 导航窗格三态分段：打开 / 关闭 / 默认都能写入配置；默认值是「关闭」。
#[test]
fn appearance_outline_mode_segmented_writes_config() {
    let mut cfg = Config::default();
    assert_eq!(cfg.outline_mode, crate::workspace::OutlineMode::Closed);
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Appearance);
    let mut h = Frames::new();
    for (label, expected) in [
        ("打开", crate::workspace::OutlineMode::Open),
        ("默认", crate::workspace::OutlineMode::Auto),
        ("关闭", crate::workspace::OutlineMode::Closed),
    ] {
        let before = h.idle(&mut s, &mut cfg, 35);
        let click = click_at(&before, label);
        h.frame(&mut s, &mut cfg, click);
        h.frame(&mut s, &mut cfg, Vec::new());
        assert_eq!(cfg.outline_mode, expected, "点「{label}」应写入对应三态");
    }
}

/// 强调色圆点：6 个渐变圆，点第二个写入对应的 Accent 覆盖色；点回第一个清除覆盖。
#[test]
fn appearance_accent_dots_write_color_override() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Appearance);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 4);
    let mut centers: Vec<Pos2> = before
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Mesh(m) if m.vertices.len() == 29 => {
                let r =
                    egui::Rect::from_points(&m.vertices.iter().map(|v| v.pos).collect::<Vec<_>>());
                Some(r.center())
            }
            _ => None,
        })
        .collect();
    centers.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert_eq!(
        centers.len(),
        6,
        "应画出 6 个强调色圆点，实际 {}",
        centers.len()
    );
    assert!(
        centers.windows(2).all(|w| (w[1].y - w[0].y).abs() < 0.1),
        "六个圆点应在同一行：{centers:?}"
    );
    let p = centers[1];
    let click = vec![
        egui::Event::PointerMoved(p),
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, click);
    h.frame(&mut s, &mut cfg, Vec::new());
    assert_eq!(
        cfg.color_overrides.get(ThemeColor::Accent),
        Some([0x3b, 0x82, 0xf6]),
        "点第二个蓝点应写入蓝色强调色覆盖"
    );

    h.idle(&mut s, &mut cfg, 2);
    let p = centers[0];
    let click = vec![
        egui::Event::PointerMoved(p),
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, click);
    h.frame(&mut s, &mut cfg, Vec::new());
    assert_eq!(
        cfg.color_overrides.get(ThemeColor::Accent),
        None,
        "点回第一个默认紫点应清除覆盖、跟随主题默认强调色"
    );
}

/// 高级页「代码块 → 代码块背景色」：默认显示「默认底色」，可点开面板选预设色写入覆盖并恢复默认。
#[test]
fn advanced_code_bg_control_picks_preset_and_resets() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Advanced);
    let mut h = Frames::new();
    // 高级页上方是行内代码分组，代码块分组在下方，先滚到「默认底色」进入视口。
    let mut before = h.idle(&mut s, &mut cfg, 4);
    assert!(
        texts(&render_whole_page(Page::Advanced, &mut cfg))
            .iter()
            .any(|t| t == "代码块背景色"),
        "高级页应有「代码块背景色」设置项"
    );
    assert!(
        texts(&render_whole_page(Page::Advanced, &mut cfg))
            .iter()
            .any(|t| t == "代码块阴影"),
        "高级页应有「代码块阴影」设置项"
    );
    for _ in 0..30 {
        if find_pos(&before, "默认底色").is_some() {
            break;
        }
        before = h.frame(
            &mut s,
            &mut cfg,
            scroll_down(Pos2::new(600.0, 300.0), 120.0),
        );
    }
    find_pos(&before, "默认底色").expect("默认按钮应显示「默认底色」");
    // 再多滚两把，把这一行带到滚动区中部，避免贴在底栏下方点不到。
    for _ in 0..2 {
        before = h.frame(
            &mut s,
            &mut cfg,
            scroll_down(Pos2::new(600.0, 300.0), 120.0),
        );
    }
    let mut last_y = None;
    for _ in 0..40 {
        let now = h.frame(&mut s, &mut cfg, Vec::new());
        let y = find_y(&now, "默认底色").expect("滚到下方后按钮应仍在视口内");
        if last_y.is_some_and(|p: f32| (y - p).abs() < 0.01) {
            before = now;
            break;
        }
        last_y = Some(y);
        before = now;
    }

    // 点按钮打开统一拾色器浮层
    h.frame(&mut s, &mut cfg, click_at(&before, "默认底色"));
    let opened = h.idle(&mut s, &mut cfg, 2);
    assert!(
        texts(&opened).iter().any(|t| t == "样本") && texts(&opened).iter().any(|t| t == "基本"),
        "浮层应为统一拾色器小窗口（样本 + 基本色板），实际：{:?}",
        texts(&opened)
    );
    // 点「基本」色板里的蓝色块 #379FF3（弹窗淡入动画期间 fill 带透明度，
    // 这里按反预乘后的 RGB 匹配色块）。
    let target = [55u8, 159, 243];
    let swatch = opened
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.fill.to_srgba_unmultiplied()[..3]
                    .iter()
                    .zip(target)
                    .all(|(a, b)| (*a as i16 - b as i16).abs() <= 3)
                    && r.rect.width() > 20.0
                    && r.rect.height() > 10.0 =>
            {
                Some(r.rect.center())
            }
            _ => None,
        })
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("样本色板应出现 #379FF3 色块");
    let ev = vec![
        egui::Event::PointerMoved(swatch),
        egui::Event::PointerButton {
            pos: swatch,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: swatch,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 2);
    assert_eq!(
        cfg.color_overrides.get(ThemeColor::CodeBg),
        Some([55, 159, 243]),
        "点样本色块应写入 #379FF3 覆盖"
    );
    let picked = h.idle(&mut s, &mut cfg, 2);
    assert!(
        texts(&picked).iter().any(|t| t == "#379FF3"),
        "按钮色值应同步为 #379FF3"
    );
    // 面板里的「恢复默认」清掉覆盖
    let reset = picked
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "恢复默认" => Some(t.pos),
            _ => None,
        })
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .expect("选中覆盖后浮层应出现恢复默认");
    let p = reset + egui::vec2(8.0, 5.0);
    let ev = vec![
        egui::Event::PointerMoved(p),
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 2);
    assert_eq!(cfg.color_overrides.get(ThemeColor::CodeBg), None);
    let reset_done = h.idle(&mut s, &mut cfg, 2);
    assert!(
        texts(&reset_done).iter().any(|t| t == "默认底色"),
        "恢复默认后按钮应回到「默认底色」"
    );
}

/// 紧凑工具栏开关：常规页里点一下就把配置翻成 true。
#[test]
fn appearance_compact_toolbar_toggle_flips_config() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Appearance);
    let mut h = Frames::new();
    let shapes = h.idle(&mut s, &mut cfg, 3);
    let title_y = find_y(&shapes, "紧凑工具栏").expect("应有紧凑工具栏这一行");
    let rect = switch_rects(&shapes)
        .into_iter()
        .find(|r| (r.center().y - title_y).abs() < 24.0)
        .expect("紧凑工具栏行应有一个开关");
    let click = vec![
        egui::Event::PointerMoved(rect.center()),
        egui::Event::PointerButton {
            pos: rect.center(),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: rect.center(),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, click);
    h.frame(&mut s, &mut cfg, Vec::new());
    assert!(cfg.compact_toolbar, "点紧凑工具栏开关应写入 true");
}

/// 腾讯云 COS 表单是 地域/存储桶/SecretId/SecretKey 四行。
/// 「地域」与百度重合、「SecretKey」与七牛重合，所以特征取 SecretId 与说明文案里的
/// 域名形态、签名串字段名；再切到华为/百度做反向对照，防两个平台同时通过的空转。
#[test]
fn cos_form_shows_tencent_fields_instead_of_the_other_platforms() {
    use crate::image_host::ImageHostKind;
    let mut cfg = Config {
        image_host: ImageHostKind::Tencent,
        ..Default::default()
    };
    let shapes = render_whole_page(Page::Images, &mut cfg);
    let names = [
        "地域",
        "存储桶",
        "SecretId",
        "SecretKey",
        "目录",
        "保存路径",
    ];
    let ys: Vec<f32> = names.iter().filter_map(|n| find_y(&shapes, n)).collect();
    assert_eq!(ys.len(), names.len(), "未找到全部腾讯字段标签：{ys:?}");
    for w in ys.windows(2) {
        assert!(w[1] - w[0] > 10.0, "字段应各占一行：{ys:?}");
    }
    for gone in [
        "用户名",
        "仓库",
        "分支",
        "令牌",
        "存储空间",
        "空间名称",
        "访问域名",
        "桶名",
        "访问密钥 ID",
        "秘密访问密钥",
        "Secret Access Key",
        "AccessKey",
    ] {
        assert!(find_y(&shapes, gone).is_none(), "腾讯表单不该有 {gone}");
    }
    let says = |needle: &str| {
        shapes.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    assert!(says("myqcloud"), "说明要给出地址拼法");
    assert!(says("q-sign-algorithm"), "说明应点出 v5 签名串的字段");
    assert!(
        says("名称-APPID"),
        "腾讯的桶名必须带 APPID 后缀，说明要交代"
    );
    assert!(says("ap-nanjing"), "地域占位符该给腾讯的区域编码写法");
    assert!(says("10000 秒"), "说明要交代签名时间窗");
    assert!(!says("myhuaweicloud"), "腾讯页不该混进华为的域名");
    assert!(!says("TOS4"), "腾讯页不该混进火山的签名名");
    assert!(!says("bce-auth-v1"), "腾讯页不该混进百度的签名名");
    // 标签一字相同不够：把两把值写进各自的字段，输入框里必须显示腾讯那一份，
    // 否则说明「地域」这行连错了配置项。
    let mut bound = Config {
        image_host: ImageHostKind::Tencent,
        ..Default::default()
    };
    bound.image_host_cos_region = "腾讯地域值-MARKER".into();
    bound.image_host_obs_region = "华为地域值-MARKER".into();
    let bs = render_whole_page(Page::Images, &mut bound);
    let says2 = |needle: &str| {
        bs.iter().any(|cs| match &cs.shape {
            egui::Shape::Text(t) => t.galley.text().contains(needle),
            _ => false,
        })
    };
    assert!(
        says2("腾讯地域值-MARKER"),
        "「地域」行应绑定 image_host_cos_region"
    );
    assert!(!says2("华为地域值-MARKER"), "腾讯页不该画华为的区域字段");
    // 反向对照：华为仍显示自己的「桶名 / 秘密访问密钥」，且没有 SecretId。
    let mut huawei = Config {
        image_host: ImageHostKind::Huawei,
        ..Default::default()
    };
    let h = render_whole_page(Page::Images, &mut huawei);
    assert!(find_y(&h, "SecretId").is_none(), "华为表单没有 SecretId");
    assert!(
        find_y(&h, "秘密访问密钥").is_some(),
        "华为仍用自己的密钥标签"
    );
    // 反向对照：百度有「Secret Access Key」但没有 SecretId。
    let mut baidu = Config {
        image_host: ImageHostKind::Baidu,
        ..Default::default()
    };
    let b = render_whole_page(Page::Images, &mut baidu);
    assert!(find_y(&b, "SecretId").is_none(), "百度表单没有 SecretId");
    assert!(
        find_y(&b, "Secret Access Key").is_some(),
        "百度仍用自己的密钥标签"
    );
}

/// 每个平台的说明文案都不该有连续两个空格：早先华为与百度这两条是从多行字符串
/// 拼来的，续行符丢了就成了字面空格串，设置页里会画出一段段大洞。
#[test]
fn every_platform_help_text_has_no_double_space_runs() {
    use crate::image_host::ImageHostKind;
    let mut hit: Vec<ImageHostKind> = Vec::new();
    for kind in ImageHostKind::ALL {
        let mut cfg = Config {
            image_host: kind,
            ..Default::default()
        };
        let shapes = render_whole_page(Page::Images, &mut cfg);
        for cs in &shapes {
            if let egui::Shape::Text(t) = &cs.shape {
                let text = t.galley.text();
                // 只挑各平台的密钥说明段（都提到本地配置文件路径）。
                if text.contains("config.json") {
                    hit.push(kind);
                    assert!(
                        !text.contains("  "),
                        "{:?} 的说明文案里有连续空格：{text:?}",
                        kind
                    );
                }
            }
        }
    }
    // 六家对象存储都必须在这段里提到本地配置文件（密钥去向要说清楚）。
    for kind in [
        ImageHostKind::Oss,
        ImageHostKind::Qiniu,
        ImageHostKind::Volcengine,
        ImageHostKind::Baidu,
        ImageHostKind::Huawei,
        ImageHostKind::Tencent,
    ] {
        assert!(
            hit.contains(&kind),
            "{kind:?} 的密钥说明段没找到，空格扫描没覆盖到它"
        );
    }
}

/// 设置 → 编辑器：提供「代码自动换行」开关与说明，点开关能翻转配置。
#[test]
fn editor_tab_has_code_wrap_toggle() {
    let mut cfg = Config::default();
    let shapes = render_whole_page(Page::Editor, &mut cfg);
    assert!(
        find_y(&shapes, "代码自动换行").is_some(),
        "编辑器设置应包含代码自动换行开关"
    );
    let ts = texts(&shapes);
    assert!(
        !ts.iter()
            .any(|t| t
                == "开启后，代码块与代码组里的长行在容器内折行；关闭时长行保持单行并横向滚动。"),
        "说明文字应收进悬停提示，不再平铺在设置行下方：{ts:?}"
    );
    assert!(
        ts.iter().any(|t| t == "?"),
        "设置项应带问号帮助图标：{ts:?}"
    );
}

/// 取某行文字旁边最近的那个开关轨道。带说明的布尔行比单行开关高，
/// 开关中心在标题下方约 30pt；相邻行间距约 72pt，取最近且在半行距内即可。
fn switch_near(shapes: &[egui::epaint::ClippedShape], label_y: f32) -> Option<egui::Rect> {
    switch_rects(shapes)
        .into_iter()
        .filter(|r| (r.center().y - label_y).abs() < 36.0)
        .min_by(|a, b| {
            (a.center().y - label_y)
                .abs()
                .total_cmp(&(b.center().y - label_y).abs())
        })
}

fn click_events(p: Pos2) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(p),
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ]
}

/// 点击「代码自动换行」行的开关：默认开 → 点一下关 → 再点恢复开。
#[test]
fn code_wrap_switch_flips_config() {
    let mut cfg = Config::default();
    assert!(cfg.code_wrap, "自动换行默认开启");
    let mut s = Settings {
        open: true,
        page: Some(Page::Editor),
        ..Default::default()
    };
    let mut h = Frames::new();
    // 用标题文字定位这一行的开关（开关与标题同一水平中线）。
    let locate = |frame: &[egui::epaint::ClippedShape]| -> Option<egui::Rect> {
        find_y(frame, "代码自动换行").and_then(|y| switch_near(frame, y))
    };

    let mut frame = h.idle(&mut s, &mut cfg, 1);
    let mut rect = None;
    for _ in 0..40 {
        if let Some(r) = locate(&frame) {
            rect = Some(r);
            break;
        }
        frame = h.frame(
            &mut s,
            &mut cfg,
            scroll_down(Pos2::new(600.0, 300.0), 120.0),
        );
    }
    let mut rect = rect.expect("滚到编辑器页下方应能看到「代码自动换行」这一行");
    // 滚轮带平滑惯性：等画面稳定再点，否则点击帧里内容仍在移动会点空。
    for _ in 0..60 {
        frame = h.frame(&mut s, &mut cfg, Vec::new());
        let now = locate(&frame).expect("惯性停下后该行应仍在视口内");
        if (now.center().y - rect.center().y).abs() < 0.01 {
            rect = now;
            break;
        }
        rect = now;
    }
    h.frame(&mut s, &mut cfg, click_events(rect.center()));
    h.frame(&mut s, &mut cfg, Vec::new());
    assert!(!cfg.code_wrap, "点开关应把代码自动换行翻成关");

    // 点击后重新定位同一行开关（位置可能随动画微移）再点一下。
    let frame = h.idle(&mut s, &mut cfg, 8);
    let rect = locate(&frame).expect("开关后该行应仍在视口内");
    h.frame(&mut s, &mut cfg, click_events(rect.center()));
    h.frame(&mut s, &mut cfg, Vec::new());
    assert!(cfg.code_wrap, "再点一下应恢复开启");
}

/// 编辑器设置里应提供「显示行号栏」开关（用户可自行关闭行号）。
#[test]
fn editor_tab_has_line_number_toggle() {
    let mut cfg = Config::default();
    // 编辑器页较长（字号 / 下划线颜色 / 行距 / Tab / 自动补全 / 行号），
    // 对齐参考页行高后需要滚一屏才能画到行号开关，这里拼整页。
    let shapes = render_whole_page(Page::Editor, &mut cfg);
    assert!(
        find_y(&shapes, "显示行号栏").is_some(),
        "编辑器设置应包含行号栏开关"
    );
}

/// 一段文字请求的字号：直接读 galley 的 job sections，不在测试里重算一遍放大逻辑。
fn glyph_sizes(shapes: &[egui::epaint::ClippedShape]) -> Vec<f32> {
    let mut sizes = Vec::new();
    for cs in shapes {
        if let egui::Shape::Text(t) = &cs.shape {
            for section in &t.galley.job.sections {
                sizes.push(section.format.font_id.size);
            }
        }
    }
    sizes.sort_by(|a, b| a.total_cmp(b));
    sizes.dedup();
    sizes
}

/// 设置窗口文字比 egui 面板默认大 2pt：正文默认 16pt，13pt 实测偏小。
/// 目标字号写死成「默认 + 2」，不引用 TEXT_BUMP——否则把增量改成 3pt 也测不出来。
#[test]
fn settings_text_is_two_points_above_default() {
    let mut cfg = Config::default();
    let sizes = glyph_sizes(&render(Page::Appearance, &mut cfg));
    let base = egui::Style::default().text_styles[&egui::TextStyle::Body].size;
    assert!(!sizes.is_empty(), "设置窗口一个字形都没渲染出来");
    assert!(
        !sizes.contains(&base),
        "仍有文字停在默认 {base}pt，说明放大没覆盖到它：实测 {sizes:?}"
    );
    assert!(
        sizes.contains(&(base + 2.0)),
        "应有 {}pt 的文字，实测 {sizes:?}",
        base + 2.0
    );
}

/// 设置窗口是独立系统窗口：默认 900×600、可手动缩放；macOS 下隐藏原生标题栏、
/// 由窗口自己画与主题同色的标题栏，最小宽度要放得下图床表单那一行。
#[test]
fn settings_uses_a_resizable_native_window() {
    let b = viewport_builder();
    assert_eq!(b.title.as_deref(), Some("设置"));
    assert_eq!(b.resizable, Some(true), "窗口要能手动拉大缩小");
    #[cfg(target_os = "macos")]
    {
        assert_eq!(
            b.fullsize_content_view,
            Some(true),
            "内容要延伸到红绿灯所在行，才能画同色自定义标题栏"
        );
        assert_eq!(b.titlebar_shown, Some(false), "macOS 原生标题栏应隐藏");
        assert_eq!(b.title_shown, Some(false), "macOS 原生标题文字应隐藏");
    }
    assert_eq!(
        b.inner_size,
        Some(egui::vec2(900.0, 600.0)),
        "默认尺寸应是 900×600，实际 {:?}",
        b.inner_size
    );
    let min = b.min_inner_size.expect("应设最小尺寸");
    assert!(
        min.x > 500.0,
        "图床表单的 300pt 输入框会被裁掉：最小尺寸 {min:?}"
    );
}
/// 导航分组按 WorkBuddy 的分法：通用（常规/外观/快捷键）、功能（个性化/编辑器）、内容（其余）。
#[test]
fn nav_groups_match_the_planned_split() {
    use Page::*;
    assert_eq!(
        PAGES.iter().filter(|p| p.group() == Group::General).count(),
        3
    );
    for p in [General, Appearance, Shortcuts] {
        assert_eq!(p.group(), Group::General, "{}应归通用", p.title());
    }
    for p in [Personalize, Editor, Table] {
        assert_eq!(p.group(), Group::Features, "{}应归功能", p.title());
    }
    for p in [Files, Images, Markdown, Export] {
        assert_eq!(p.group(), Group::Content, "{}应归内容", p.title());
    }
    let mut cfg = Config::default();
    let ts = texts(&render_whole_page(Page::General, &mut cfg));
    for g in ["通用", "功能", "内容"] {
        assert!(ts.iter().any(|t| t == g), "导航应显示分组标题 {g}：{ts:?}");
    }
    for p in PAGES {
        assert!(
            ts.iter().any(|t| t == p.title()),
            "导航应列出页名 {}",
            p.title()
        );
    }
}

#[test]
fn general_page_shows_default_app_association_card() {
    let mut cfg = Config::default();
    let shapes = render_whole_page(Page::General, &mut cfg);
    let ts = texts(&shapes);
    for expected in [
        "默认打开应用",
        "勾选本次要设置的格式；取消勾选不会撤销已有的系统默认设置。",
        "Markdown",
        ".md",
        ".markdown",
        "检查状态",
        "设为默认（2）",
    ] {
        assert!(
            ts.iter().any(|t| t == expected),
            "常规页应显示默认打开应用卡片内容 {expected:?}：{ts:?}"
        );
    }
}

#[test]
fn default_app_card_reflects_checked_formats_and_status_report() {
    use markd_platform::file_assoc::{AssociationReport, ExtensionStatus, HandlerState};

    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.assoc_md = Some(false);
    s.assoc_report = Some(AssociationReport {
        items: vec![
            ExtensionStatus {
                ext: "md".into(),
                state: HandlerState::Markd,
                handler: None,
            },
            ExtensionStatus {
                ext: "markdown".into(),
                state: HandlerState::Markd,
                handler: None,
            },
        ],
        error: None,
    });
    let shapes = render_whole_page_with(&mut s, Page::General, &mut cfg);
    let ts = texts(&shapes);
    assert!(
        ts.iter().any(|t| t == "设为默认（1）"),
        "只在勾选 .markdown 时应显示设为默认（1）：{ts:?}"
    );
    assert!(
        ts.iter()
            .any(|t| t == "检查结果：.md 已设为 Markd · .markdown 已设为 Markd"),
        "应渲染状态检查报告：{ts:?}"
    );
}

#[test]
fn default_app_card_checkbox_and_check_status_are_interactive() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::General);
    let mut h = Frames::new();
    let mut shapes = h.idle(&mut s, &mut cfg, 3);
    // 文字可能在视口下方：往下滚到能点到卡片为止。
    for _ in 0..6 {
        if texts(&shapes).iter().any(|t| t == ".md") {
            break;
        }
        h.frame(
            &mut s,
            &mut cfg,
            scroll_down(egui::pos2(600.0, 320.0), 240.0),
        );
        shapes = h.idle(&mut s, &mut cfg, 1);
    }
    assert!(
        texts(&shapes).iter().any(|t| t == ".md"),
        "常规页应能滚动看到 .md 复选框"
    );

    // 点掉 .md 后按钮计数从 2 变 1。
    let ev = click_at(&shapes, ".md");
    h.frame(&mut s, &mut cfg, ev);
    shapes = h.idle(&mut s, &mut cfg, 1);
    assert_eq!(s.assoc_md, Some(false), "点击 .md 应取消勾选");
    assert!(
        texts(&shapes).iter().any(|t| t == "设为默认（1）"),
        "取消一个勾选后按钮应显示设为默认（1）"
    );

    // 点「检查状态」：只做只读查询，结果写入报告并渲染在卡片底部。
    let ev = click_at(&shapes, "检查状态");
    h.frame(&mut s, &mut cfg, ev);
    shapes = h.idle(&mut s, &mut cfg, 1);
    assert!(s.assoc_report.is_some(), "点击检查状态应写入查询结果");
    let ts = texts(&shapes);
    assert!(
        ts.iter().any(|t| t.starts_with("检查结果：")),
        "检查后应显示状态行：{ts:?}"
    );
}

#[test]
fn auto_save_interval_uses_right_aligned_plus_minus_stepper() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Editor);
    let mut h = Frames::new();
    let mut shapes = h.idle(&mut s, &mut cfg, 3);
    // 「保存」分组在编辑器页下方：滚到整行（标题与秒单位）都进入视口为止。
    for _ in 0..12 {
        let ts = texts(&shapes);
        if ts.iter().any(|t| t == "自动保存间隔") && ts.iter().any(|t| t == "秒") {
            break;
        }
        h.frame(
            &mut s,
            &mut cfg,
            scroll_down(egui::pos2(600.0, 320.0), 120.0),
        );
        shapes = h.idle(&mut s, &mut cfg, 2);
    }
    let ts = texts(&shapes);
    assert!(
        ts.iter().any(|t| t == "自动保存间隔"),
        "应显示自动保存间隔行：{ts:?}"
    );
    assert!(ts.iter().any(|t| t == "20"), "间隔应显示数值 20：{ts:?}");
    let unit = find_pos(&shapes, "秒").expect("秒单位");
    assert!(
        unit.x > 700.0,
        "加减步进器应靠右对齐，而不是停在中间：秒单位位于 x={:.1}",
        unit.x
    );

    // 点 +：20 → 25 秒（步长 5 秒）。
    let plus = unit + egui::vec2(-22.0, 8.0);
    let ev = vec![
        egui::Event::PointerMoved(plus),
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 1);
    assert_eq!(cfg.auto_save_interval, 25, "点 + 后自动保存间隔应加 5 秒");

    // 点 −：25 → 20 → 15 秒。
    for want in [20u64, 15u64] {
        let shapes = h.idle(&mut s, &mut cfg, 1);
        let unit = find_pos(&shapes, "秒").expect("秒单位");
        let minus = unit + egui::vec2(-118.0, 8.0);
        let ev = vec![
            egui::Event::PointerMoved(minus),
            egui::Event::PointerButton {
                pos: minus,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
            egui::Event::PointerButton {
                pos: minus,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            },
        ];
        h.frame(&mut s, &mut cfg, ev);
        h.idle(&mut s, &mut cfg, 1);
        assert_eq!(
            cfg.auto_save_interval, want,
            "点 − 后自动保存间隔应为 {want} 秒"
        );
    }
}

#[test]
fn backup_interval_uses_right_aligned_plus_minus_stepper() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Editor);
    let mut h = Frames::new();
    let mut shapes = h.idle(&mut s, &mut cfg, 3);
    // 「保存」分组在编辑器页下方：滚到自动备份间隔整行进入视口。
    for _ in 0..20 {
        let ts = texts(&shapes);
        if ts.iter().any(|t| t == "自动备份间隔") && ts.iter().any(|t| t == "分钟") {
            break;
        }
        h.frame(
            &mut s,
            &mut cfg,
            scroll_down(egui::pos2(600.0, 320.0), 120.0),
        );
        shapes = h.idle(&mut s, &mut cfg, 2);
    }
    let ts = texts(&shapes);
    assert!(
        ts.iter().any(|t| t == "自动备份间隔"),
        "应显示自动备份间隔行：{ts:?}"
    );
    assert!(ts.iter().any(|t| t == "5"), "默认间隔应显示数值 5：{ts:?}");
    let unit = find_pos(&shapes, "分钟").expect("分钟单位");
    assert!(
        unit.x > 700.0,
        "自动备份间隔步进器应靠右对齐：分钟单位位于 x={:.1}",
        unit.x
    );

    // 点 +：5 → 10 分钟（步长 5 分钟）。
    let plus = unit + egui::vec2(-22.0, 8.0);
    let ev = vec![
        egui::Event::PointerMoved(plus),
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 1);
    assert_eq!(
        cfg.backup_interval_mins, 10,
        "点 + 后自动备份间隔应加 5 分钟"
    );

    // 点 −：10 → 5 → 0（0 表示关闭定时备份）。
    for want in [5u64, 0u64] {
        let shapes = h.idle(&mut s, &mut cfg, 1);
        let unit = find_pos(&shapes, "分钟").expect("分钟单位");
        let minus = unit + egui::vec2(-118.0, 8.0);
        let ev = vec![
            egui::Event::PointerMoved(minus),
            egui::Event::PointerButton {
                pos: minus,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
            egui::Event::PointerButton {
                pos: minus,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            },
        ];
        h.frame(&mut s, &mut cfg, ev);
        h.idle(&mut s, &mut cfg, 1);
        assert_eq!(
            cfg.backup_interval_mins, want,
            "点 − 后自动备份间隔应为 {want} 分钟"
        );
    }
}

/// 左侧分组标题可点击折叠：点击「功能」后该组页名从导航消失，再点恢复；
/// 折叠后通过 open_shortcuts 跳回组内页面时，分组会自动展开。
#[test]
fn nav_groups_collapse_and_expand_by_clicking_headers() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::General);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    let ts = texts(&before);
    assert!(ts.iter().any(|t| t == "个性化"), "默认应展开：{ts:?}");
    assert!(ts.iter().any(|t| t == "编辑器"), "默认应展开：{ts:?}");

    // 折叠「功能」组：组内页名消失，组标题仍在，其他两组不受影响。
    let ev = click_at(&before, "功能");
    h.frame(&mut s, &mut cfg, ev);
    let after = h.idle(&mut s, &mut cfg, 2);
    assert!(s.collapsed_groups[1], "点击分组标题应折叠该组");
    let ts = texts(&after);
    assert!(
        ts.iter().any(|t| t == "功能"),
        "折叠后分组标题应保留：{ts:?}"
    );
    for gone in ["个性化", "编辑器", "表格"] {
        assert!(
            !ts.iter().any(|t| t == gone),
            "折叠后不应显示「{gone}」：{ts:?}"
        );
    }
    assert!(ts.iter().any(|t| t == "通用") && ts.iter().any(|t| t == "内容"));
    assert!(ts.iter().any(|t| t == "常规"), "其他分组条目应保留：{ts:?}");

    // 再点一次恢复展开。
    let ev = click_at(&after, "功能");
    h.frame(&mut s, &mut cfg, ev);
    let expanded = h.idle(&mut s, &mut cfg, 2);
    assert!(!s.collapsed_groups[1], "再点分组标题应重新展开");
    let ts = texts(&expanded);
    assert!(ts.iter().any(|t| t == "个性化") && ts.iter().any(|t| t == "编辑器"));

    // 折叠「通用」后通过快捷入口跳转快捷键页：所在分组自动展开。
    let ev = click_at(&expanded, "通用");
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 2);
    assert!(s.collapsed_groups[0], "点击通用应折叠");
    s.open_shortcuts(&h.ctx);
    assert_eq!(s.page, Some(Page::Shortcuts));
    assert!(!s.collapsed_groups[0], "跳转到组内页面应自动展开所在分组");
    let ts = texts(&h.idle(&mut s, &mut cfg, 2));
    assert!(
        ts.iter().any(|t| t == "快捷键"),
        "展开后应显示快捷键页：{ts:?}"
    );
}

/// 选中的导航项应给整行盒子刷背景，而不是只给文字上色：
/// 这一行的矩形要占满侧栏宽度，且有非透明的填充色。
#[test]
fn selected_nav_item_fills_the_whole_row() {
    let mut cfg = Config::default();
    let shapes = render(Page::General, &mut cfg);
    let label_pos = find_pos(&shapes, "常规").expect("导航应有「常规」这一项");
    let row = shapes.iter().find_map(|cs| match &cs.shape {
        egui::Shape::Rect(r)
            if r.rect.contains(label_pos)
                && r.rect.width() > 150.0
                && (r.rect.height() - 30.0).abs() < 2.0 =>
        {
            Some(r)
        }
        _ => None,
    });
    let row = row.expect("选中项应有一个占满侧栏宽度的盒子");
    assert!(
        row.fill.a() > 0 && row.fill != Color32::TRANSPARENT,
        "选中项整行应有背景色，实际 {:?}",
        row.fill
    );
}

/// 搜索索引不能和界面上的文案脱节：每条标题都要在它所登记的页里出现。
/// 图床表单只在平台启用时渲染，所以图像页用 GitHub 平台当夹具。
#[test]
fn search_index_matches_rendered_titles() {
    for page in PAGES {
        let mut cfg = Config::default();
        if page == Page::Images {
            cfg.image_host = crate::image_host::ImageHostKind::Github;
        }
        let ts = texts(&render_whole_page(page, &mut cfg));
        for (title, _, target) in SEARCH {
            if *target != page {
                continue;
            }
            assert!(
                ts.iter().any(|t| t == title),
                "索引里的「{title}」在 {} 页上没渲染出来（文案改了没同步索引，或页登记错了）",
                page.title()
            );
        }
    }
}

/// 导出页：默认 Pandoc 输出格式为 PDF，只保留通用选项与三项 Pandoc 设置；
/// 底部排版引擎、打印浏览器、状态提示与长说明不再占用界面。
#[test]
fn export_page_defaults_to_pdf_and_trims_advanced_paths() {
    let mut cfg = Config::default();
    assert_eq!(cfg.pandoc_format, "pdf", "新建配置默认输出 PDF");
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Export);
    let shapes = render_whole_page_with(&mut s, Page::Export, &mut cfg);
    let ts = texts(&shapes);
    for expected in [
        "导出选项",
        "Pandoc 导出",
        "Pandoc 输出格式",
        "Pandoc 可执行文件路径",
        "Pandoc 额外参数",
        "PDF（需外部引擎）",
    ] {
        assert!(
            ts.iter().any(|t| t == expected),
            "导出页缺少「{expected}」：{ts:?}"
        );
    }
    for removed in [
        "PDF 排版引擎路径",
        "PDF 打印浏览器路径",
        "当前 PDF 引擎",
        "未检测到排版引擎",
    ] {
        assert!(
            !ts.iter().any(|t| t.contains(removed)),
            "导出页不应再显示「{removed}」：{ts:?}"
        );
    }
}

/// 搜索时导航只列命中项：命中的排上、没命中的别赖着；整页无命中给提示。
#[test]
fn search_lists_only_hits_in_the_nav() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    // 从外观页搜「行距」：命中项在编辑器页，当前页面上没有那行文字，
    // 于是「出现该行文字」等价于「导航把它列出来了」。
    s.page = Some(Page::Appearance);
    s.query = "行距".to_string();
    let ts = texts(&frames(&mut s, &mut cfg, Vec::new()));
    assert!(
        ts.iter().any(|t| t == "源码模式行距"),
        "导航应列出命中项：{ts:?}"
    );
    // 「自定义颜色」不能列在这里：当前页就是外观页，它本来该出现在内容区。
    for absent in ["退出前确认", "打字机模式"] {
        assert!(
            !ts.iter().any(|t| t == absent),
            "未命中/未打开的页不该显示「{absent}」：{ts:?}"
        );
    }
    assert!(
        !ts.iter().any(|t| t == "内容"),
        "搜索时不再画分组标题：{ts:?}"
    );

    s.query = "zzzz-不存在的设置".to_string();
    let ts = texts(&frames(&mut s, &mut cfg, Vec::new()));
    assert!(
        ts.iter().any(|t| t == "没有匹配的设置项"),
        "无命中要有提示：{ts:?}"
    );
}

/// 点导航里的命中项：右侧切到该项所在页，下一帧给它画定位高亮框。
#[test]
fn clicking_a_nav_hit_opens_that_page_and_marks_the_row() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Appearance);
    s.query = "行距".to_string();
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    let click = click_at(&before, "源码模式行距");
    // 点击帧 + 之后一帧：高亮框只活在点击后的那一帧。
    h.frame(&mut s, &mut cfg, click);
    let once = h.frame(&mut s, &mut cfg, Vec::new());
    assert_eq!(s.page, Some(Page::Editor), "点命中项应切到编辑器页");
    let ts = texts(&once);
    assert!(
        ts.iter().any(|t| t == "源码模式行距"),
        "切页后该项应在内容区：{ts:?}"
    );
    // 高亮框：窗口淡入动画会把整层颜色乘上一个系数（单测里时间不推进，
    // 系数一直是 0.5），所以不比具体色值，只认这条描边——1.5pt 宽在本窗口里唯一。
    let marked = once.iter().any(|cs| {
        matches!(&cs.shape, egui::Shape::Rect(r)
                if r.stroke.width == 1.5 && r.stroke.color != egui::Color32::TRANSPARENT)
    });
    assert!(marked, "命中项那行应被描一圈定位框（1.5pt 强调色描边）");
}

/// 主题下拉读的是「跟随系统 + 手动档」两个字段合成的三档视图。
#[test]
fn theme_row_shows_the_three_way_choice() {
    let mut cfg = Config::default();
    let ts = texts(&render(Page::Appearance, &mut cfg));
    assert!(
        ts.iter().any(|t| t == "浅色"),
        "默认应显示手动档「浅色」：{ts:?}"
    );

    cfg.theme_follow_system = true;
    let ts = texts(&render(Page::Appearance, &mut cfg));
    assert!(
        ts.iter().any(|t| t == "跟随系统"),
        "开了跟随系统，下拉要显示「跟随系统」：{ts:?}"
    );
    assert_eq!(
        theme_choice(&cfg),
        ThemeChoice::System,
        "跟随系统优先于手动档"
    );

    // 手动改档（菜单/命令走的 set_theme）要顺手关掉跟随，否则下拉会显示旧状态。
    cfg.set_theme(ThemeKind::Dark);
    assert!(!cfg.theme_follow_system, "选深色后不该还挂着跟随系统");
    assert_eq!(theme_choice(&cfg), ThemeChoice::Dark);
}
/// 点开语言下拉、选中 English：配置要真的写进去（这一项目前只存配置，
/// 所以能验的就是「写没写对」，界面文字不变是已知的）。
#[test]
fn language_dropdown_writes_the_config() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::General);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    let open = click_at(&before, "简体中文");
    // 点击帧之后的那一帧才画得出弹窗。
    h.frame(&mut s, &mut cfg, open);
    let popup = h.frame(&mut s, &mut cfg, Vec::new());
    let ts = texts(&popup);
    for name in ["简体中文", "繁體中文", "English", "日本語"] {
        assert!(
            ts.iter().any(|t| t == name),
            "下拉应展开四个语言项（含 {name}）：{ts:?}"
        );
    }
    let pick = click_at(&popup, "English");
    h.frame(&mut s, &mut cfg, pick);
    h.frame(&mut s, &mut cfg, Vec::new());
    assert_eq!(cfg.language, Language::En, "选 English 后配置应写入");

    // 其余占位语言同样只写配置、界面文字不变：再选一次日本語。
    let before = h.idle(&mut s, &mut cfg, 3);
    let open = click_at(&before, "English");
    h.frame(&mut s, &mut cfg, open);
    let popup = h.frame(&mut s, &mut cfg, Vec::new());
    let pick = click_at(&popup, "日本語");
    h.frame(&mut s, &mut cfg, pick);
    h.frame(&mut s, &mut cfg, Vec::new());
    assert_eq!(cfg.language, Language::Ja, "选日本語后配置应写入");
    let after = h.idle(&mut s, &mut cfg, 2);
    let after_texts = texts(&after);
    assert!(
        after_texts.iter().any(|t| t == "语言") && after_texts.iter().any(|t| t == "完成"),
        "其他界面文字仍保持中文，不因占位语言改变：{after_texts:?}"
    );
}

/// 语言下拉在通用页里贴右：按钮和开关的右缘应与内容区右缘对齐。
#[test]
fn general_controls_align_to_the_right_edge() {
    let mut cfg = Config::default();
    let shapes = render(Page::General, &mut cfg);
    let lang_pos = find_pos(&shapes, "简体中文").expect("语言按钮文字");
    let title_pos = find_pos(&shapes, "语言").expect("语言标题");
    assert!(lang_pos.x > title_pos.x + 200.0, "语言按钮应位于右侧列");
}

/// 底部操作条：左侧「恢复默认」与右侧「完成」必须在同一水平中线上，
/// 且整条操作栏保持紧凑（不再把内容区挤掉一大截）。
#[test]
fn footer_buttons_align_on_same_row_and_compact() {
    let mut cfg = Config::default();
    let shapes = render(Page::General, &mut cfg);
    let reset = find_pos(&shapes, "恢复默认").expect("底部应有恢复默认按钮");
    let done = find_pos(&shapes, "完成").expect("底部应有完成按钮");
    assert!(
        (reset.y - done.y).abs() <= 2.0,
        "恢复默认与完成应在同一水平线上：reset.y={} done.y={}",
        reset.y,
        done.y
    );
    assert!(
        done.x > reset.x + 150.0,
        "完成按钮应靠右、恢复默认靠左：reset.x={} done.x={}",
        reset.x,
        done.x
    );
}

/// 右上角有 30×30 的关闭热区：点它关闭设置窗口。
#[test]
fn close_button_closes_the_settings_window() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::General);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    // 关闭 × 是两条等长（≈10.6pt）的斜线，共用同一个中点；测试里窗口是嵌入回退，
    // 窗口位置由 egui 摆，直接从形状里取它的中点作为点击坐标。
    let mut mids: Vec<Pos2> = Vec::new();
    for cs in &before {
        if let egui::Shape::LineSegment { points, .. } = &cs.shape {
            let len = points[0].distance(points[1]);
            if (len - 10.6).abs() < 1.2 {
                mids.push(points[0] + (points[1] - points[0]) * 0.5);
            }
        }
    }
    let p = mids
        .iter()
        .find(|m| mids.iter().filter(|o| (**o - **m).length() < 0.1).count() >= 2)
        .copied()
        .expect("应画出关闭 × 的两条斜线");
    let click = vec![
        egui::Event::PointerMoved(p),
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, click);
    assert!(!s.open, "点右上角关闭 × 应关闭设置窗口");
}

/// 主题下拉选「跟随系统」：写的是跟随位，手动档保留原值。
#[test]
fn picking_follow_system_sets_the_flag_only() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Appearance);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    let open = click_at(&before, "浅色");
    h.frame(&mut s, &mut cfg, open);
    let popup = h.frame(&mut s, &mut cfg, Vec::new());
    assert!(
        texts(&popup).iter().any(|t| t == "跟随系统"),
        "主题下拉要有「跟随系统」这一档"
    );
    let pick = click_at(&popup, "跟随系统");
    h.frame(&mut s, &mut cfg, pick);
    h.frame(&mut s, &mut cfg, Vec::new());
    assert!(cfg.theme_follow_system, "选「跟随系统」应写进跟随位");
    assert_eq!(cfg.theme, ThemeKind::Light, "手动档不该被顺手改掉");
}

/// 一帧里所有拨动开关的胶囊轨道（宽高与 SWITCH_SIZE 精确一致）。
fn switch_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Rect> {
    shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Rect(r)
                if r.blur_width <= 0.0
                    && (r.rect.width() - SWITCH_SIZE.x).abs() < 0.5
                    && (r.rect.height() - SWITCH_SIZE.y).abs() < 0.5 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect()
}

/// 布尔项用拨动开关而不是复选框：胶囊轨道 + 白色滑块各画一份。
/// 滑块半径 = 轨道高一半 - inset，配合圆心落在轨道内把它从别的圆里挑出来。
#[test]
fn bool_rows_render_toggle_switches() {
    let mut cfg = Config::default();
    let shapes = render(Page::General, &mut cfg);
    let rects = switch_rects(&shapes);
    assert!(
        rects.len() >= 2,
        "通用页应至少有两个开关（恢复文件 / 退出确认），实际 {}",
        rects.len()
    );
    // 窗口淡入动画会把整层颜色乘系数，不能比滑块填充色；
    // 改用「半径匹配 + 圆心落在某条轨道内」定位，每个轨道恰好一个滑块。
    let knob_r = SWITCH_SIZE.y / 2.0 - SWITCH_INSET;
    let knobs: Vec<_> = shapes
        .iter()
        .filter_map(|cs| match &cs.shape {
            egui::Shape::Circle(c)
                if (c.radius - knob_r).abs() < 0.5
                    && rects.iter().any(|r| r.contains(c.center)) =>
            {
                Some(c.center)
            }
            _ => None,
        })
        .collect();
    assert!(
        knobs.len() >= rects.len(),
        "每个开关都要有一个滑块：轨道 {} 个、滑块 {} 个",
        rects.len(),
        knobs.len()
    );
}

/// 点开关轨道能把配置翻转：默认关的「退出前确认」点一下变 true。
#[test]
fn clicking_toggle_switch_flips_config() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::General);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    assert!(!cfg.confirm_on_exit, "退出确认默认是关的");

    // 用标题 y 定位这一行的开关：开关轨道与标题同一行，取其中心 x。
    let title_y = find_y(&before, "退出前确认").expect("应有退出前确认这一行");
    let rect = switch_rects(&before)
        .into_iter()
        .find(|r| (r.center().y - title_y).abs() < 24.0)
        .expect("退出前确认那行应有一个开关");
    let p = rect.center();
    let click = vec![
        egui::Event::PointerMoved(p),
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, click);
    h.frame(&mut s, &mut cfg, Vec::new());
    assert!(cfg.confirm_on_exit, "点开关应把「退出前确认」翻成开");
}

/// 鼠标悬停在 ? 上时应弹出该设置项的说明文字。
#[test]
fn hovering_help_badge_shows_the_description_tooltip() {
    let mut cfg = Config::default();
    let mut s = Settings {
        open: true,
        page: Some(Page::General),
        ..Default::default()
    };
    let mut h = Frames::new();
    for t in [egui::Theme::Light, egui::Theme::Dark] {
        h.ctx.style_mut_of(t, |st| {
            st.interaction.tooltip_delay = 0.0;
            st.interaction.show_tooltips_only_when_still = false;
        });
    }
    let frame = h.idle(&mut s, &mut cfg, 3);
    let title = find_pos(&frame, "语言").expect("通用页应显示语言设置项");
    // 找标题同一行右侧的 ? 文本形状，取它的中心作为鼠标落点。
    let badge = frame
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "?" && (t.pos.y - title.y).abs() < 12.0 => {
                Some(Rect::from_min_size(t.pos, t.galley.size()).center())
            }
            _ => None,
        })
        .expect("语言标题右侧应有 ? 帮助图标");
    let _ = h.frame(&mut s, &mut cfg, vec![egui::Event::PointerMoved(badge)]);
    let frame = h.idle(&mut s, &mut cfg, 3);
    let ts = texts(&frame);
    let desc = "界面语言。目前只导入配置文件，界面文字还没接多语言，切换后暂时不变。";
    assert!(
        ts.iter().any(|t| t == desc),
        "悬停在 ? 上应弹出说明「{desc}」：{ts:?}"
    );
}

/// 设置项说明收进悬停提示：通用页不再平铺描述文字，而是标题后跟一个 ? 帮助图标。
#[test]
fn setting_descriptions_are_hidden_in_help_tooltip() {
    let mut cfg = Config::default();
    let shapes = render(Page::General, &mut cfg);
    let ts = texts(&shapes);
    let desc = "下次启动自动打开上次的文档。";
    assert!(
        !ts.iter().any(|t| t == desc),
        "说明文字不应再直接平铺在设置行下方：{ts:?}"
    );
    assert!(
        ts.iter().filter(|t| t.as_str() == "?").count() >= 3,
        "通用页三个设置项应各带一个 ? 帮助图标：{ts:?}"
    );
}

/// 标题样式页：H1–H6 标签、卡片头、字体/字号/行距/对齐、开关与实时预览都要按参考页渲染。
#[test]
fn heading_page_renders_tabs_card_and_preview() {
    let mut cfg = Config::default();
    let shapes = render(Page::Heading, &mut cfg);
    let ts = texts(&shapes);
    for want in [
        "标题样式",
        "H1",
        "H2",
        "H3",
        "H4",
        "H5",
        "H6",
        "H1 · 一级标题",
        "修改后立即应用到全文对应的 一级标题",
        "重置此级",
        "中文字体",
        "英文字体",
        "字体大小",
        "行距",
        "间距",
        "段前距",
        "段后距",
        "对齐方式",
        "加粗",
        "下划线",
        "标题实时预览",
        "一级标题 · Markd Heading 1",
    ] {
        assert!(ts.iter().any(|t| t == want), "标题页缺少「{want}」：{ts:?}");
    }
}

/// 标题「行距」步进器要能写回配置，并让实时预览面板高度随行高变化
/// （之前预览高度被 max(36) 锁死，H2–H6 点行距加减完全看不出反应）。
#[test]
fn heading_line_spacing_stepper_updates_config_and_preview_height() {
    fn dashed_border_bottom_y(shapes: &[egui::epaint::ClippedShape]) -> f32 {
        fn collect(s: &egui::Shape, rows: &mut std::collections::BTreeMap<i32, usize>) {
            match s {
                egui::Shape::LineSegment { points, .. } => {
                    if (points[0].y - points[1].y).abs() < 0.05 {
                        let len = (points[1].x - points[0].x).abs();
                        if (len - 4.0).abs() < 0.2 {
                            *rows.entry((points[0].y * 10.0).round() as i32).or_insert(0) += 1;
                        }
                    }
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        collect(s, rows);
                    }
                }
                _ => {}
            }
        }
        let mut rows = std::collections::BTreeMap::new();
        for cs in shapes {
            collect(&cs.shape, &mut rows);
        }
        let (y, count) = rows
            .into_iter()
            .filter(|(_, c)| *c >= 10)
            .next_back()
            .expect("应找到预览虚线框的下边框");
        assert!(count >= 10);
        y as f32 / 10.0
    }

    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Heading);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    // 切到 H3：默认字号 20、行距 1.35。
    let ev = click_at(&before, "H3");
    h.frame(&mut s, &mut cfg, ev);
    let cur = h.idle(&mut s, &mut cfg, 2);
    let lh_before = cfg.heading_styles[2].lh;
    let preview_before = dashed_border_bottom_y(&cur);

    let unit = find_pos(&cur, "倍").expect("倍单位");
    let plus = unit + egui::vec2(-18.0, 6.0);
    let ev = vec![
        egui::Event::PointerMoved(plus),
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, ev);
    let after = h.idle(&mut s, &mut cfg, 2);
    assert!(
        cfg.heading_styles[2].lh > lh_before + 0.04,
        "点行距 + 应把行距从 {lh_before} 调大，实际 {}",
        cfg.heading_styles[2].lh
    );
    let preview_after = dashed_border_bottom_y(&after);
    assert!(
        preview_after > preview_before + 0.3,
        "预览面板高度应随行距增大：before={preview_before:.1}, after={preview_after:.1}"
    );
}

/// 标题对齐切到居中 / 右对齐时，预览文字必须留在虚线预览框内，
/// 不能因为 `LayoutJob::halign` 的相对原点把整段文字甩到预览框左侧外面。
#[test]
fn centered_and_right_aligned_heading_preview_stays_inside_panel() {
    fn preview_border_rect(shapes: &[egui::epaint::ClippedShape]) -> Rect {
        fn collect(s: &egui::Shape, min: &mut Pos2, max: &mut Pos2) {
            match s {
                egui::Shape::LineSegment { points, .. } => {
                    let len = (points[1] - points[0]).length();
                    if (len - 4.0).abs() < 0.2 {
                        for p in points {
                            min.x = min.x.min(p.x);
                            min.y = min.y.min(p.y);
                            max.x = max.x.max(p.x);
                            max.y = max.y.max(p.y);
                        }
                    }
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        collect(s, min, max);
                    }
                }
                _ => {}
            }
        }
        let mut min = Pos2::new(f32::INFINITY, f32::INFINITY);
        let mut max = Pos2::new(f32::NEG_INFINITY, f32::NEG_INFINITY);
        for cs in shapes {
            collect(&cs.shape, &mut min, &mut max);
        }
        assert!(min.x.is_finite() && max.x.is_finite(), "应找到预览虚线框");
        Rect::from_min_max(min, max)
    }

    fn preview_text_bounds(shapes: &[egui::epaint::ClippedShape]) -> (f32, f32) {
        let text = "一级标题 · Markd Heading 1";
        let t = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == text => Some(t),
                _ => None,
            })
            .expect("应找到标题预览文字");
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        for row in &t.galley.rows {
            for g in &row.glyphs {
                let r = g
                    .logical_rect()
                    .translate(row.pos.to_vec2() + t.pos.to_vec2());
                min_x = min_x.min(r.min.x);
                max_x = max_x.max(r.max.x);
            }
        }
        (min_x, max_x)
    }

    for align in [HeadingAlign::Center, HeadingAlign::Right] {
        let mut cfg = Config::default();
        cfg.heading_styles[0].align = align;
        let shapes = render(Page::Heading, &mut cfg);
        let border = preview_border_rect(&shapes);
        let (min_x, max_x) = preview_text_bounds(&shapes);
        assert!(
            min_x >= border.left() + 10.0 && max_x <= border.right() - 10.0,
            "{align:?} 预览文字应位于预览框内：text=[{min_x:.1}, {max_x:.1}], panel=[{:.1}, {:.1}]",
            border.left(),
            border.right()
        );
        let text_center = (min_x + max_x) * 0.5;
        if align == HeadingAlign::Center {
            assert!(
                (text_center - border.center().x).abs() <= 2.0,
                "居中预览的文字中线应对齐预览框中线：text_center={text_center:.1}, panel_center={:.1}",
                border.center().x
            );
        } else {
            assert!(
                (max_x - (border.right() - 15.0)).abs() <= 2.0,
                "右对齐预览文字右缘应贴内容区右缘：max_x={max_x:.1}, want={:.1}",
                border.right() - 15.0
            );
        }
    }
}

/// 切换 H2 标签、点字号 +、重置此级都会写回配置并刷新预览。
#[test]
fn heading_page_tabs_stepper_and_reset_update_config() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Heading);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);

    // 切到 H2：卡片头与预览同步变成二级标题，配置里的默认字号 24。
    let ev = click_at(&before, "H2");
    h.frame(&mut s, &mut cfg, ev);
    let cur = h.idle(&mut s, &mut cfg, 2);
    let ts = texts(&cur);
    assert!(ts.iter().any(|t| t == "H2 · 二级标题"), "{ts:?}");
    assert!(
        ts.iter().any(|t| t == "二级标题 · Markd Heading 2"),
        "{ts:?}"
    );
    assert_eq!(cfg.heading_styles[1].size, 24.0);
    assert_eq!(cfg.heading_styles[1].space_before, 24.0);
    assert_eq!(cfg.heading_styles[1].space_after, 16.0);

    // 点「px」左侧的 + 按钮：字号 +0.5。
    let px = find_pos(&cur, "px").expect("px 单位");
    let plus = px + egui::vec2(-18.0, 6.0);
    let ev = vec![
        egui::Event::PointerMoved(plus),
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 2);
    assert_eq!(cfg.heading_styles[1].size, 24.5, "点 + 后字号应加 0.5");

    // 重置此级：回到 24。
    let cur = h.idle(&mut s, &mut cfg, 1);
    let ev = click_at(&cur, "重置此级");
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 2);
    assert_eq!(cfg.heading_styles[1].size, 24.0, "重置此级应恢复默认");
}

/// 标题页「间距」分组：每级显示段前距 / 段后距，默认 24px / 16px，
/// 步进器能写回配置，重置此级也会恢复这两个值。
#[test]
fn heading_spacing_defaults_and_steppers_update_config() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Heading);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    let ts = texts(&before);
    for want in ["间距", "段前距", "段后距"] {
        assert!(ts.iter().any(|t| t == want), "标题页缺少「{want}」：{ts:?}");
    }
    assert_eq!(cfg.heading_styles[0].size, 32.0);
    assert_eq!(cfg.heading_styles[0].space_before, 24.0);
    assert_eq!(cfg.heading_styles[0].space_after, 16.0);

    let spacing_px = |shapes: &[egui::epaint::ClippedShape]| {
        let mut v: Vec<Pos2> = shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.text() == "px" => Some(t.pos),
                _ => None,
            })
            .collect();
        v.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        assert!(
            v.len() >= 3,
            "应至少有字号、段前距、段后距三个 px 单位：{v:?}"
        );
        v
    };

    let click_plus = |h: &mut Frames, s: &mut Settings, cfg: &mut Config, pos: Pos2| {
        let plus = pos + egui::vec2(-18.0, 6.0);
        let ev = vec![
            egui::Event::PointerMoved(plus),
            egui::Event::PointerButton {
                pos: plus,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
            egui::Event::PointerButton {
                pos: plus,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            },
        ];
        h.frame(s, cfg, ev);
        h.idle(s, cfg, 2);
    };

    let px = spacing_px(&before);
    click_plus(&mut h, &mut s, &mut cfg, px[1]);
    assert_eq!(cfg.heading_styles[0].space_before, 25.0);
    let cur = h.idle(&mut s, &mut cfg, 1);
    let px = spacing_px(&cur);
    click_plus(&mut h, &mut s, &mut cfg, px[2]);
    assert_eq!(cfg.heading_styles[0].space_after, 17.0);

    // 切到 H6 后尺寸也应正确显示为 14px / 段前 24 / 段后 16。
    let cur = h.idle(&mut s, &mut cfg, 1);
    let ev = click_at(&cur, "H6");
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 2);
    assert_eq!(cfg.heading_styles[5].size, 14.0);
    assert_eq!(cfg.heading_styles[5].space_before, 24.0);
    assert_eq!(cfg.heading_styles[5].space_after, 16.0);

    // 重置此级恢复默认间距。
    let cur = h.idle(&mut s, &mut cfg, 1);
    let ev = click_at(&cur, "重置此级");
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 2);
    assert_eq!(cfg.heading_styles[5].space_before, 24.0);
    assert_eq!(cfg.heading_styles[5].space_after, 16.0);
}

/// 「段落」页：参考页四个分组 + 实时预览文案都要渲染出来。
#[test]
fn paragraph_page_renders_groups_controls_and_preview() {
    let mut cfg = Config::default();
    let shapes = render_whole_page(Page::Paragraph, &mut cfg);
    let ts = texts(&shapes);
    for expected in [
        "段落",
        "普通正文 · 修改后立即应用到全文",
        "恢复默认",
        "字体搭配",
        "中文与英文可分别指定",
        "中文字体",
        "英文字体",
        "尺度与间距",
        "字号、行距与段落呼吸感",
        "字体大小",
        "行间距",
        "段落间距",
        "首行缩进",
        "对齐与字形",
        "对齐方向与字形修饰",
        "对齐方式",
        "字形样式",
        "加粗",
        "下划线",
        "斜体",
        "实时预览",
        "改动实时同步到",
        "右侧样张。",
        "好的排版，让阅读自然发生。Markd 支持中英文混排。",
        "第二段用于观察段落间距与首行缩进效果。",
        "中",
        "Aa",
    ] {
        assert!(
            ts.iter().any(|t| t == expected),
            "段落页应显示「{expected}」：{ts:?}"
        );
    }
}

/// 段落页控件：字形按钮、步进器、字体下拉与恢复默认都会实时写回配置。
#[test]
fn paragraph_controls_update_config_and_reset() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Paragraph);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);

    // 字体大小 +0.5：16 → 16.5。
    let px = find_pos(&before, "px").expect("字体大小单位 px");
    let plus = px + egui::vec2(-18.0, 6.0);
    let ev = vec![
        egui::Event::PointerMoved(plus),
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 2);
    assert_eq!(cfg.paragraph.size, 16.5, "点 + 后段落字号应加 0.5");

    // 字形按钮逐个切换。
    for (label, check) in [("加粗", 0u8), ("下划线", 1u8), ("斜体", 2u8)] {
        let cur = h.idle(&mut s, &mut cfg, 1);
        let ev = click_at(&cur, label);
        h.frame(&mut s, &mut cfg, ev);
        h.idle(&mut s, &mut cfg, 2);
        let on = match check {
            0 => cfg.paragraph.bold,
            1 => cfg.paragraph.underline,
            _ => cfg.paragraph.italic,
        };
        assert!(on, "点「{label}」应开启对应段落样式");
    }

    // 恢复默认：页头按钮（窗口左侧导航下方也有一枚同名「恢复默认」，
    // 这里取内容区的那个）。
    let cur = h.idle(&mut s, &mut cfg, 1);
    let reset_pos = cur
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == "恢复默认" && t.pos.x > 200.0 => {
                Some(t.pos)
            }
            _ => None,
        })
        .expect("段落页头应有恢复默认");
    let p = reset_pos + egui::vec2(6.0, 5.0);
    let ev = vec![
        egui::Event::PointerMoved(p),
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 2);
    let d = default_paragraph_style();
    assert_eq!(cfg.paragraph.size, d.size);
    assert!(!cfg.paragraph.bold && !cfg.paragraph.underline && !cfg.paragraph.italic);
}

/// 段落中文字体下拉：点开后选「宋体」写入配置。
#[test]
fn paragraph_font_dropdown_writes_config() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Paragraph);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    let open = click_at(&before, "阿里巴巴普惠体");
    h.frame(&mut s, &mut cfg, open);
    let popup = h.idle(&mut s, &mut cfg, 4);
    let ts = texts(&popup);
    for name in ["苹方", "宋体", "楷体", "思源宋体"] {
        assert!(ts.iter().any(|t| t == name), "字体下拉应含 {name}：{ts:?}");
    }
    let pick = click_at(&popup, "宋体");
    h.frame(&mut s, &mut cfg, pick);
    h.idle(&mut s, &mut cfg, 2);
    assert_eq!(cfg.paragraph.cjk, "宋体");
}

/// 字体下拉：点开中文字体下拉并选「宋体」后写入配置。
#[test]
fn heading_font_dropdown_writes_config() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Heading);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    let open = click_at(&before, "阿里巴巴普惠体");
    h.frame(&mut s, &mut cfg, open);
    let popup = h.idle(&mut s, &mut cfg, 4);
    let ts = texts(&popup);
    for name in ["苹方", "宋体", "楷体", "思源宋体"] {
        assert!(ts.iter().any(|t| t == name), "字体下拉应含 {name}：{ts:?}");
    }
    let pick = click_at(&popup, "宋体");
    h.frame(&mut s, &mut cfg, pick);
    h.idle(&mut s, &mut cfg, 2);
    assert_eq!(cfg.heading_styles[0].cjk, "宋体");
}

/// 「个性化」页三个数值项：收进同一张分组卡片，用加减步进器并收紧行距。
#[test]
fn personalize_uses_compact_plus_minus_steppers() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Personalize);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    let ts = texts(&before);
    for want in [
        "界面缩放",
        "1.00",
        "文件栏宽度",
        "189",
        "大纲宽度",
        "302",
        "倍",
        "pt",
    ] {
        assert!(
            ts.iter().any(|t| t == want),
            "个性化页缺少「{want}」：{ts:?}"
        );
    }
    let y1 = find_y(&before, "界面缩放").expect("界面缩放");
    let y2 = find_y(&before, "文件栏宽度").expect("文件栏宽度");
    let y3 = find_y(&before, "大纲宽度").expect("大纲宽度");
    assert!(
        y2 - y1 < 62.0,
        "三行应比普通设置行更紧凑，实测 {:.1}",
        y2 - y1
    );
    assert!(
        y3 - y2 < 62.0,
        "三行应比普通设置行更紧凑，实测 {:.1}",
        y3 - y2
    );

    // 「倍」左侧的 +：界面缩放 1.00 → 1.05。
    let unit = find_pos(&before, "倍").expect("倍单位");
    let plus = unit + egui::vec2(-22.0, 6.0);
    let ev = vec![
        egui::Event::PointerMoved(plus),
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: plus,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 2);
    assert!(
        (cfg.ui_scale - 1.05).abs() < 0.001,
        "点 + 后应变为 1.05，实测 {}",
        cfg.ui_scale
    );

    // 文件栏宽度那行「pt」左侧的 −：189 → 179。
    let cur = h.idle(&mut s, &mut cfg, 1);
    let pt = find_pos(&cur, "pt").expect("pt单位");
    let minus = pt + egui::vec2(-118.0, 6.0);
    let ev = vec![
        egui::Event::PointerMoved(minus),
        egui::Event::PointerButton {
            pos: minus,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: minus,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 2);
    assert!(
        (cfg.sidebar_width - 179.0).abs() < 0.001,
        "点 − 后应变为 179，实测 {}",
        cfg.sidebar_width
    );
}

#[test]
fn profile_account_rules_accept_letters_digits_and_underscore() {
    assert!(profile_account_valid("aurelianus"));
    assert!(profile_account_valid("nova_01"));
    assert!(profile_account_valid("abcd"));
    assert!(profile_account_valid("a123456789012345"));
    assert!(!profile_account_valid("abc"));
    assert!(!profile_account_valid("a1234567890123456"));
    assert!(!profile_account_valid("含中文123"));
    assert!(!profile_account_valid("nova-01"));
    assert!(!profile_account_valid("nova 01"));
}

/// 侧栏搜索框应保持紧凑（约 34px 高），不能跟随全局控件高度胀到 50px。
#[test]
fn sidebar_search_box_is_compact() {
    let mut cfg = Config::default();
    let shapes = render(Page::General, &mut cfg);
    let pal = settings_palette(&Theme::get(ThemeKind::Light));
    fn same_rgb(a: Color32, b: Color32) -> bool {
        let (a, b) = (a.to_srgba_unmultiplied(), b.to_srgba_unmultiplied());
        (a[0] as i32 - b[0] as i32).abs() <= 8
            && (a[1] as i32 - b[1] as i32).abs() <= 8
            && (a[2] as i32 - b[2] as i32).abs() <= 8
    }
    // 窗口淡入动画会把图层颜色乘上系数，因此只比 RGB 不比 alpha。
    fn pill_box(sh: &egui::Shape, pal: SettingsPalette) -> Option<(f32, f32)> {
        match sh {
            egui::Shape::Rect(r)
                if same_rgb(r.fill, pal.pill) && (150.0..=260.0).contains(&r.rect.width()) =>
            {
                Some((r.rect.top(), r.rect.height()))
            }
            egui::Shape::Vec(v) => v
                .iter()
                .filter_map(|s| pill_box(s, pal))
                .min_by(|a, b| a.0.total_cmp(&b.0)),
            _ => None,
        }
    }
    // 同宽的 pill 矩形还有导航选中条等，取最靠上的一个即搜索框。
    let h = shapes
        .iter()
        .filter_map(|cs| pill_box(&cs.shape, pal))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("应能定位到搜索框底色矩形")
        .1;
    assert!(
        (30.0..=38.0).contains(&h),
        "搜索框高度应在 34px 左右，实测 {h}"
    );
}

#[test]
fn user_card_sits_below_search_and_opens_profile_page() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    let search_y = find_y(&before, "搜索设置项…").expect("搜索框");
    let name_pos = find_pos(&before, "Aurelianus").expect("用户卡片应显示默认昵称");
    let sub_pos = find_pos(&before, "账号 · aurelianus").expect("用户卡片应显示账号");
    let group_y = find_y(&before, "通用").expect("导航分组");
    assert!(
        name_pos.y > search_y && sub_pos.y > search_y,
        "用户卡片应在搜索栏下方：search={search_y} name={} sub={}",
        name_pos.y,
        sub_pos.y
    );
    assert!(
        group_y > name_pos.y + 20.0,
        "导航分组应在用户卡片下方：card={} group={group_y}",
        name_pos.y
    );

    let ev = click_at(&before, "Aurelianus");
    h.frame(&mut s, &mut cfg, ev);
    assert_eq!(s.page, Some(Page::Profile), "点用户卡片应进入个人资料页");
    let ts = texts(&h.idle(&mut s, &mut cfg, 2));
    for t in [
        "个人资料",
        "昵称",
        "账号",
        "完成",
        "账号只能使用字母、数字以及下划线，长度为 4-16 个字符",
    ] {
        assert!(ts.iter().any(|x| x == t), "个人资料页应显示「{t}」：{ts:?}");
    }
    assert!(
        !ts.iter().any(|x| x == "恢复默认"),
        "个人资料页不显示全局底部操作条：{ts:?}"
    );
}

#[test]
fn profile_page_validates_and_saves_mock_user() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Profile);
    let mut h = Frames::new();
    let _ = h.idle(&mut s, &mut cfg, 3);

    // 非法草稿：空昵称 + 太短账号，点「完成」不能写入资料。
    s.profile_draft = Some(("   ".to_string(), "ab".to_string(), 1));
    let invalid = h.idle(&mut s, &mut cfg, 2);
    assert!(find_pos(&invalid, "昵称不能为空").is_some(), "空昵称要提示");
    let ev = click_at(&invalid, "完成");
    h.frame(&mut s, &mut cfg, ev);
    h.idle(&mut s, &mut cfg, 1);
    assert_eq!(s.profile.nickname, "Aurelianus", "非法资料不应保存");
    assert!(!s.profile_saved, "非法资料不应显示已保存");

    // 合法草稿：保存后更新模拟资料并在左侧卡片展示。
    s.profile_draft = Some(("Nova".to_string(), "nova_01".to_string(), 2));
    let valid = h.idle(&mut s, &mut cfg, 2);
    let ev = click_at(&valid, "完成");
    h.frame(&mut s, &mut cfg, ev);
    assert_eq!(s.profile.nickname, "Nova");
    assert_eq!(s.profile.account, "nova_01");
    assert_eq!(s.profile.avatar_variant, 2);
    assert!(s.profile_saved);
    let after = texts(&h.idle(&mut s, &mut cfg, 1));
    assert!(
        after.iter().any(|t| t == "资料已保存（模拟）"),
        "保存后应显示提示：{after:?}"
    );
    assert!(
        after.iter().any(|t| t == "Nova"),
        "保存后左侧卡片应同步昵称：{after:?}"
    );
    assert!(
        after.iter().any(|t| t == "账号 · nova_01"),
        "保存后左侧卡片应同步账号：{after:?}"
    );
}

/// 设置里「表格」是独立标签页：顶部有实时预览 + 同步主编辑区提示，下方列出
/// 全部表格属性与它们当前状态的预览胶囊。
#[test]
fn table_page_has_live_preview_and_all_table_props() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Table);
    let shapes = frames(&mut s, &mut cfg, Vec::new());
    let ts = texts(&shapes);
    let has = |t: &str| ts.iter().any(|x| x == t);
    for t in [
        "表格",
        "实时预览",
        "修改即时同步主编辑区",
        "工具条：开  ·  Tab：开",
        "斑马纹：开  ·  框线：全部框线",
        "列宽：智能  ·  表头：冻结",
        "折叠：前 10 行",
    ] {
        assert!(has(t), "表格页应显示「{t}」；当前文字：{ts:?}");
    }
    // 属性列表里的设置项也在表格页，而不是留在编辑器页。
    let whole = texts(&render_whole_page(Page::Table, &mut cfg));
    for t in [
        "表格快捷工具条",
        "单元格 Tab 导航",
        "表格字体大小",
        "斑马纹",
        "表格框线",
        "智能列宽",
        "冻结表头",
        "折叠时保留预览",
        "折叠时显示行数",
    ] {
        assert!(
            whole.iter().any(|x| x == t),
            "表格页应包含设置项「{t}」；当前文字：{whole:?}"
        );
    }
    let editor = texts(&render_whole_page(Page::Editor, &mut cfg));
    assert!(
        !editor.iter().any(|x| x == "表格快捷工具条"),
        "表格相关设置应已抽离出编辑器页：{editor:?}"
    );
}

/// 预览实时反映当前属性：关掉开关后胶囊同步变「关」；边框切到极简后只留外框；
/// 折叠行数小于示例行数时出现「仅显示前 N 行」折叠栏。
#[test]
fn table_preview_reflects_config_switches() {
    let mut cfg = Config::default();
    cfg.table_quick_bar = false;
    cfg.table_tab_nav = false;
    cfg.table_zebra = false;
    cfg.table_border = TableBorderStyle::Minimal;
    cfg.table_smart_width = false;
    cfg.table_freeze_header = false;
    cfg.table_partial_display = false;
    let ts = texts(&render(Page::Table, &mut cfg));
    for t in [
        "工具条：关  ·  Tab：关",
        "斑马纹：关  ·  框线：仅外框",
        "列宽：等宽  ·  表头：普通",
        "折叠：关",
    ] {
        assert!(
            ts.iter().any(|x| x == t),
            "预览应反映「{t}」；当前文字：{ts:?}"
        );
    }
    assert!(
        !ts.iter().any(|x| x == "仅显示前 4 行 · 展开全部"),
        "关闭折叠后不应出现折叠栏：{ts:?}"
    );

    let mut folded = Config::default();
    folded.table_partial_rows = 3;
    let ts = texts(&render(Page::Table, &mut folded));
    assert!(
        ts.iter().any(|x| x == "折叠：前 3 行"),
        "行数胶囊应同步为 3 行：{ts:?}"
    );
    assert!(
        ts.iter().any(|x| x == "仅显示前 3 行 · 展开全部"),
        "预览应只画前 3 行并出现折叠栏：{ts:?}"
    );
}

/// 表格快捷工具条齿轮里的「在设置中管理」应直接落到新的表格页。
#[test]
fn open_table_settings_opens_table_page() {
    let mut s = Settings::default();
    let ctx = egui::Context::default();
    s.open_table_settings(&ctx);
    assert_eq!(s.page, Some(Page::Table));
}

/// 「列表」页默认显示 100% 与跟随主题的紫色标记，并画出实时预览；设置值变化后预览跟随。
#[test]
fn list_page_shows_defaults_and_theme_preview() {
    let mut cfg = Config::default();
    let shapes = render_whole_page(Page::List, &mut cfg);
    let ts = texts(&shapes);
    for want in [
        "列表标记大小",
        "列表标记颜色",
        "列表实时预览",
        "100",
        "%",
        "跟随主题",
    ] {
        assert!(ts.iter().any(|t| t == want), "列表页缺少「{want}」：{ts:?}");
    }
    let primary = egui::Color32::from_rgb(99, 102, 241);
    fn has_color(shape: &egui::Shape, want: egui::Color32) -> bool {
        match shape {
            egui::Shape::Circle(c) if c.fill == want => true,
            egui::Shape::Vec(v) => v.iter().any(|s| has_color(s, want)),
            egui::Shape::Text(t) => t.galley.job.sections.iter().any(|s| s.format.color == want),
            _ => false,
        }
    }
    assert!(
        shapes.iter().any(|cs| has_color(&cs.shape, primary)),
        "默认列表标记预览应跟随主题主色"
    );

    // 固定自定义颜色后预览切换为用户选择的颜色。
    cfg.list_style.marker_color = Some([0, 0, 0]);
    let shapes = render_whole_page(Page::List, &mut cfg);
    let black = egui::Color32::from_rgb(0, 0, 0);
    assert!(
        shapes.iter().any(|cs| has_color(&cs.shape, black)),
        "自定义颜色后预览应使用固定颜色"
    );
}

/// 把所有已配置智能体都标记为本机已检测到（单测不依赖真实 PATH）。
fn all_detected(acp: &markd_acp::AcpConfig) -> std::collections::BTreeMap<String, bool> {
    acp.agents
        .iter()
        .map(|a| (a.command.clone(), true))
        .collect()
}

/// 本机装上 Kimi Code（启动命令 kimi）后：并入配置出现在「已安装」，
/// 同时从「可安装」移出，保证两边数量正好一增一减。
#[test]
fn detected_kimi_code_moves_from_installable_to_installed() {
    let mut acp = markd_acp::AcpConfig::default();
    let reg = markd_acp::registry::registry_agent("kimi-code").expect("注册表应包含 Kimi Code");
    assert!(
        reg.detect_commands.iter().any(|c| c == "kimi"),
        "Kimi Code 应通过 kimi 命令检测"
    );
    let detected_before = all_detected(&acp);
    let before = acp_installable_agents(&acp, &detected_before);
    assert!(before.iter().any(|r| r.id == "kimi-code"));

    // 模拟检测到 kimi 后并入配置：走注册表生成命令 kimi acp。
    acp.agents.push(reg.to_agent_config(Some("kimi")));
    let detected_after = all_detected(&acp);
    let installed = acp
        .agents
        .iter()
        .find(|a| a.id == "kimi-code")
        .expect("检测到后应并入配置");
    assert_eq!(installed.command, "kimi");
    assert_eq!(installed.args, vec!["acp".to_string()]);
    let registry = markd_acp::registry::registry_agents();
    assert!(acp_installed_visible(installed, &detected_after, &registry));

    let after = acp_installable_agents(&acp, &detected_after);
    assert!(!after.iter().any(|r| r.id == "kimi-code"));
    assert_eq!(
        after.len() + 1,
        before.len(),
        "已安装增加一个，可安装应正好减少一个"
    );
}

/// 已卸载的官方注册表智能体：从「已安装」移出，回到「可安装」列表里引导重装；
/// 重新安装后（检测恢复）再回到「已安装」；自定义智能体命令找不到时仍留在「已安装」。
#[test]
fn uninstalled_registry_agent_moves_from_installed_to_installable() {
    let acp = markd_acp::AcpConfig::default();
    let registry = markd_acp::registry::registry_agents();

    // 初始：四个内置预设都已检测到 → 都显示在「已安装」，且都不在「可安装」。
    let detected = all_detected(&acp);
    for agent in &acp.agents {
        assert!(
            acp_installed_visible(agent, &detected, &registry),
            "已检测到的 {} 应显示在已安装",
            agent.id
        );
    }
    let installable = acp_installable_agents(&acp, &detected);
    assert!(
        !installable.iter().any(|reg| reg.matches_config(&markd_acp::AgentConfig::qoder())),
        "已安装的 Qoder CLI 不应出现在可安装列表"
    );

    // 卸载 Qoder CLI：它的启动命令检测不到。
    let mut detected = detected;
    detected.insert("qoderclicn".to_string(), false);
    let qoder = acp
        .agents
        .iter()
        .find(|a| a.id == "qoder")
        .expect("默认配置应包含 Qoder CLI 预设");
    assert!(
        !acp_installed_visible(qoder, &detected, &registry),
        "已卸载的 Qoder CLI 不应留在已安装列表"
    );
    let others: Vec<bool> = acp
        .agents
        .iter()
        .filter(|a| a.id != "qoder")
        .map(|a| acp_installed_visible(a, &detected, &registry))
        .collect();
    assert!(others.iter().all(|v| *v), "其余已安装的智能体应继续显示");
    let installable = acp_installable_agents(&acp, &detected);
    let qoder_reg = markd_acp::registry::registry_agent("qoder").unwrap();
    assert!(
        installable.iter().any(|reg| reg.id == qoder_reg.id),
        "已卸载的 Qoder CLI 应重新出现在可安装列表"
    );
    let others_installable = installable.iter().any(|reg| {
        ["opencode", "github-copilot-cli", "codebuddy-code"]
            .iter()
            .any(|id| reg.id == *id)
    });
    assert!(!others_installable, "仍安装着的智能体不应出现在可安装列表");

    // 重新安装后恢复原样。
    detected.insert("qoderclicn".to_string(), true);
    assert!(acp_installed_visible(qoder, &detected, &registry));
    assert!(
        !acp_installable_agents(&acp, &detected)
            .iter()
            .any(|reg| reg.id == qoder_reg.id),
        "重装检测到后应重新从可安装列表移出"
    );

    // 自定义智能体的命令找不到时仍保留在已安装，方便用户改回正确路径。
    let mut custom = markd_acp::AgentConfig::opencode();
    custom.id = "my-custom-agent".into();
    custom.name = "我的自定义智能体".into();
    custom.command = "definitely-not-installed-cmd".into();
    assert!(
        acp_installed_visible(&custom, &detected, &registry),
        "自定义智能体不应被当成已卸载的注册表条目隐藏"
    );
}

/// 智能体页应包含默认智能体、权限、已安装（可启用/检测）和官方注册表可安装列表。
#[test]
fn agents_page_renders_default_permission_installed_and_installable() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    let acp = markd_acp::AcpConfig::default();
    s.acp_detected = Some(all_detected(&acp));
    s.acp_config = Some(acp);
    let ts = texts(&render_whole_page_with(&mut s, Page::Agents, &mut cfg));
    for expected in [
        "默认智能体",
        "权限",
        "已安装",
        "可安装",
        "OpenCode",
        "GitHub Copilot",
        "CodeBuddy",
        "Qoder CLI",
        "Claude Agent",
        "Codex",
        "Gemini CLI",
    ] {
        assert!(
            ts.iter().any(|t| t == expected || t.contains(expected)),
            "智能体页应显示「{expected}」: {ts:?}"
        );
    }
    let cfg_default = markd_acp::AcpConfig::default();
    let detected = all_detected(&cfg_default);
    let expected_installable = markd_acp::registry::installable_registry_agents()
        .iter()
        .filter(|reg| {
            !cfg_default.agents.iter().any(|a| {
                reg.matches_config(a) && acp_agent_detected(a, &detected)
            })
        })
        .count();
    let expected_count = format!("{expected_installable} 智能体");
    assert!(
        ts.iter().any(|t| t == &expected_count),
        "智能体页应显示动态可安装数量「{expected_count}」: {ts:?}"
    );
    let keys: Vec<&String> = s.acp_icons.keys().collect();
    assert!(
        keys.iter().any(|k| k.as_str() == "cfg:opencode")
            && keys.iter().any(|k| k.as_str() == "cfg:copilot")
            && keys.iter().any(|k| k.as_str() == "reg:amp-acp"),
        "智能体页应为官方彩色图标生成并缓存纹理: {keys:?}"
    );
    assert!(
        keys.iter().all(|k| !k.contains('#')),
        "彩色图标与主题无关，纹理缓存键不应再拼接文字颜色: {keys:?}"
    );
    // 左侧导航出现「智能体」分组。
    let nav = texts(&render(Page::General, &mut cfg));
    assert!(
        nav.iter().any(|t| t == "智能体"),
        "左侧导航应新增「智能体」分组: {nav:?}"
    );
}

/// 每个内置官方注册表图标都应编译期写死品牌色、能栅格化成可见像素，
/// 且主流品牌必须真正呈现彩色（不是单色文字色渲染）。
#[test]
fn acp_official_icons_rasterize_to_visible_pixels() {
    let mut all = markd_acp::registry::installable_registry_agents();
    all.sort_by(|a, b| a.id.cmp(&b.id));
    for agent in &all {
        let svg = markd_acp::registry::icon_svg(&agent.id)
            .unwrap_or_else(|| panic!("{} 缺少官方图标", agent.id));
        let text = String::from_utf8_lossy(svg);
        assert!(
            !text.contains("currentColor") && !text.contains("currentcolor"),
            "{} 的图标仍依赖 currentColor，会跟随主题变成黑白",
            agent.id
        );
        let img = markd_ui_icons::icons::rasterize_svg_bytes(svg, 96)
            .unwrap_or_else(|| panic!("{} 的官方图标无法栅格化", agent.id));
        assert_eq!(img.size, [96, 96]);
        assert!(
            img.pixels.iter().any(|p| p.a() > 0),
            "{} 的官方图标渲染结果是全透明的",
            agent.id
        );
    }
    // 多色/品牌色官方图标代表：渲染后必须出现有饱和度的彩色像素。
    for id in [
        "github-copilot-cli",
        "codebuddy-code",
        "gemini",
        "antigravity-acp",
        "minimax-code",
        "mistral-vibe",
        "qoder",
    ] {
        let svg = markd_acp::registry::icon_svg(id).unwrap_or_else(|| panic!("{id} 缺少图标"));
        let img = markd_ui_icons::icons::rasterize_svg_bytes(svg, 96)
            .unwrap_or_else(|| panic!("{id} 无法栅格化"));
        let chromatic = img
            .pixels
            .iter()
            .any(|p| p.a() > 40 && (p.r().abs_diff(p.g()) > 24 || p.g().abs_diff(p.b()) > 24));
        assert!(chromatic, "{id} 的官方图标应为彩色，而不是黑白");
    }
}

/// 云端 API Key 输入框必须能接收文本 / 粘贴，并且改动写回 ACP 配置。
#[test]
fn cloud_api_key_field_accepts_text_and_paste() {
    let mut cfg = Config::default();
    let mut acp = markd_acp::AcpConfig::default();
    acp.cloud_api_enabled = true;
    acp.cloud_api_key.clear();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Completion);
    s.acp_config = Some(acp);
    s.acp_detected = Some(Default::default());

    let mut h = Frames::new();
    let find_field = |frame: &[egui::epaint::ClippedShape]| -> Option<Pos2> {
        frame.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text().contains("sk-…") => {
                Some(t.pos + t.galley.rect.center().to_vec2() + egui::vec2(80.0, 0.0))
            }
            _ => None,
        })
    };
    let mut frame = h.idle(&mut s, &mut cfg, 2);
    for _ in 0..40 {
        if find_field(&frame).is_some() {
            break;
        }
        frame = h.frame(
            &mut s,
            &mut cfg,
            scroll_down(Pos2::new(600.0, 300.0), 120.0),
        );
    }
    find_field(&frame).expect("滚到续写页应能看到 API Key 输入框");
    // 等滚动惯性停下。
    for _ in 0..60 {
        let before = find_field(&frame);
        frame = h.frame(&mut s, &mut cfg, Vec::new());
        if before == find_field(&frame) {
            break;
        }
    }
    let click = find_field(&frame).expect("API Key 输入框仍在视口内");
    h.frame(
        &mut s,
        &mut cfg,
        vec![
            egui::Event::PointerMoved(click),
            egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
            egui::Event::PointerButton {
                pos: click,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            },
        ],
    );
    // 发送粘贴事件（设置视口内 Cmd+V 会被还原成该事件）。
    h.frame(
        &mut s,
        &mut cfg,
        vec![egui::Event::Paste("sk-ws-test-key".to_string())],
    );
    h.frame(&mut s, &mut cfg, Vec::new());
    assert_eq!(
        s.acp_config.as_ref().unwrap().cloud_api_key,
        "sk-ws-test-key",
        "点击 API Key 输入框后粘贴应写入配置"
    );
    // 继续手动输入：追加文本也能写入。
    h.frame(
        &mut s,
        &mut cfg,
        vec![egui::Event::Text("-more".to_string())],
    );
    h.frame(&mut s, &mut cfg, Vec::new());
    assert_eq!(
        s.acp_config.as_ref().unwrap().cloud_api_key,
        "sk-ws-test-key-more",
        "API Key 输入框应继续接受普通文字输入"
    );
}

/// 续写页应分为「云端极速 / ACP 兜底 / 本地补全」三组，云端 API 区带「测试 API」按钮。
#[test]
fn completion_page_has_three_groups_and_api_test_button() {
    let mut cfg = Config::default();
    let mut acp = markd_acp::AcpConfig::default();
    acp.cloud_api_enabled = true;
    acp.cloud_api_base_url = "https://dashscope.aliyuncs.com/compatible-mode/v1".into();
    acp.cloud_api_key = "sk-test".into();
    acp.cloud_api_model = "qwen-flash".into();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Completion);
    s.acp_config = Some(acp);
    s.acp_detected = Some(Default::default());

    let mut h = Frames::new();
    let mut frame = h.idle(&mut s, &mut cfg, 3);
    let mut seen: std::collections::HashSet<String> = texts(&frame).into_iter().collect();
    for _ in 0..80 {
        if [
            "云端极速",
            "ACP 兜底",
            "本地补全",
            "测试 API",
            "测试 ACP",
            "测试模型",
        ]
        .iter()
        .all(|t| seen.iter().any(|s| s == t))
        {
            break;
        }
        frame = h.frame(
            &mut s,
            &mut cfg,
            scroll_down(Pos2::new(640.0, 400.0), 120.0),
        );
        seen.extend(texts(&frame));
    }
    for title in [
        "云端极速",
        "ACP 兜底",
        "本地补全",
        "测试 API",
        "测试 ACP",
        "测试模型",
    ] {
        assert!(seen.iter().any(|s| s == title), "续写页应包含「{title}」");
    }
}

/// 自绘开关点击必须返回 changed，否则设置页不会把改动写回磁盘，重开后开关又弹回关闭。
#[test]
fn toggle_switch_click_marks_changed() {
    let ctx = egui::Context::default();
    let theme = Theme::get(ThemeKind::Light);
    let mut value = false;
    let mut changed = false;
    let mut center = Pos2::ZERO;
    for pass in 0..2 {
        let events = if pass == 0 {
            Vec::new()
        } else {
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ]
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(640.0, 400.0))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |root| {
            let mut ui = egui::Ui::new(
                root.clone(),
                Id::unique("toggle_switch_test"),
                UiBuilder::new(),
            );
            center = egui::Rect::from_min_size(ui.cursor().min, SWITCH_SIZE).center();
            changed = toggle_switch(
                &mut ui,
                &theme,
                Id::unique("toggle_test_switch"),
                &mut value,
            );
        });
        out.textures_delta.clear();
    }
    assert!(value, "点击后开关值应翻转");
    assert!(changed, "点击开关必须返回 changed，设置页才会保存到磁盘");
}

/// 续写页选择「服务商」应自动填充对应 API 地址与推荐模型。
#[test]
fn cloud_api_provider_selection_fills_base_url_and_model() {
    let mut cfg = Config::default();
    let mut acp = markd_acp::AcpConfig::default();
    acp.cloud_api_enabled = true;
    acp.cloud_api_base_url = "https://example.com/v1".to_string();
    acp.cloud_api_model = "my-custom-model".to_string();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Completion);
    s.acp_config = Some(acp);
    s.acp_detected = Some(Default::default());

    let mut h = Frames::new();
    let mut frame = h.idle(&mut s, &mut cfg, 3);
    for _ in 0..40 {
        if texts(&frame).iter().any(|t| t == "自定义（手动填写）") {
            break;
        }
        frame = h.frame(
            &mut s,
            &mut cfg,
            scroll_down(Pos2::new(600.0, 300.0), 120.0),
        );
    }
    assert!(
        texts(&frame).iter().any(|t| t == "自定义（手动填写）"),
        "续写页应显示服务商下拉，未知地址标记为自定义"
    );
    let open = click_at(&frame, "自定义（手动填写）");
    h.frame(&mut s, &mut cfg, open);
    let popup = h.frame(&mut s, &mut cfg, Vec::new());
    assert!(
        texts(&popup).iter().any(|t| t == "DeepSeek 官方"),
        "服务商下拉应包含国内主流平台"
    );
    let pick = click_at(&popup, "DeepSeek 官方");
    h.frame(&mut s, &mut cfg, pick);
    h.frame(&mut s, &mut cfg, Vec::new());
    let saved = s.acp_config.as_ref().unwrap();
    assert_eq!(saved.cloud_api_base_url, "https://api.deepseek.com");
    assert_eq!(saved.cloud_api_model, "deepseek-flash");
}

/// 「已安装」区块可以点击标题折叠/展开，折叠后隐藏列表但保留标题与计数。
#[test]
fn installed_agents_section_can_collapse() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Agents);
    let acp = markd_acp::AcpConfig::default();
    s.acp_detected = Some(all_detected(&acp));
    s.acp_config = Some(acp);
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    assert!(
        texts(&before).iter().any(|t| t.contains("OpenCode")),
        "默认应展开已安装列表"
    );
    let click = click_at(&before, "已安装");
    h.frame(&mut s, &mut cfg, click);
    let after = h.frame(&mut s, &mut cfg, Vec::new());
    assert!(s.acp_installed_collapsed, "点击标题应折叠已安装区块");
    let ts = texts(&after);
    assert!(ts.iter().any(|t| t == "已安装"), "折叠后仍保留标题");
    assert!(
        ts.iter().any(|t| t.contains("已检测")),
        "折叠后仍保留检测计数"
    );
    assert!(
        !ts.iter().any(|t| t.contains("OpenCode")),
        "折叠后不应渲染智能体列表"
    );
    // 再点一次恢复展开。
    let expand = click_at(&after, "已安装");
    h.frame(&mut s, &mut cfg, expand);
    let restored = h.frame(&mut s, &mut cfg, Vec::new());
    assert!(!s.acp_installed_collapsed, "再次点击应展开");
    assert!(
        texts(&restored).iter().any(|t| t.contains("OpenCode")),
        "展开后列表应恢复"
    );
}

/// 「可安装」区块同样可以折叠/展开，折叠后保留标题与数量。
#[test]
fn installable_agents_section_can_collapse() {
    let mut cfg = Config::default();
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::Agents);
    s.acp_config = Some(markd_acp::AcpConfig::default());
    s.acp_detected = Some(Default::default());
    // 先把较长的「已安装」列表收起，让「可安装」标题进入窗口视口。
    s.acp_installed_collapsed = true;
    let mut h = Frames::new();
    let before = h.idle(&mut s, &mut cfg, 3);
    assert!(
        texts(&before).iter().any(|t| t == "Amp"),
        "默认应展开可安装列表"
    );
    let click = click_at(&before, "可安装");
    h.frame(&mut s, &mut cfg, click);
    let after = h.frame(&mut s, &mut cfg, Vec::new());
    assert!(s.acp_installable_collapsed, "点击标题应折叠可安装区块");
    let ts = texts(&after);
    assert!(ts.iter().any(|t| t == "可安装"), "折叠后仍保留标题");
    assert!(
        ts.iter().any(|t| t.contains("智能体")),
        "折叠后仍保留数量提示"
    );
    assert!(!ts.iter().any(|t| t == "Amp"), "折叠后不应渲染可安装列表");
    assert!(
        !ts.iter().any(|t| t.contains("ACP 官方注册表")),
        "折叠后应隐藏说明与注册表状态"
    );
    let expand = click_at(&after, "可安装");
    h.frame(&mut s, &mut cfg, expand);
    let restored = h.frame(&mut s, &mut cfg, Vec::new());
    assert!(!s.acp_installable_collapsed, "再次点击应展开");
    assert!(
        texts(&restored).iter().any(|t| t == "Amp"),
        "展开后列表应恢复"
    );
}

/// 常规页展示 IPv6 协议状态、可配置检测地址与「支持 IPv6」合规标注。
#[test]
fn general_page_shows_ipv6_status_and_configurable_endpoint() {
    use markd_core::net::Ipv6Status;

    let mut cfg = Config::default();
    assert_eq!(
        cfg.ipv6_probe_endpoint,
        markd_core::net::DEFAULT_PROBE_ENDPOINT,
        "IPv6 检测地址应有默认值"
    );
    let mut s = Settings::default();
    s.open = true;
    s.page = Some(Page::General);
    s.ipv6_auto_checked = true;
    s.ipv6_status = Some(Ipv6Status::LinkLocalOnly);
    let ts = texts(&render_whole_page_with(&mut s, Page::General, &mut cfg));
    for expected in ["IPv6 网络支持", "IPv6 检测地址", "IPv6 未就绪（当前 IPv4）"] {
        assert!(
            ts.iter().any(|t| t == expected),
            "常规页应显示「{expected}」：{ts:?}"
        );
    }
    assert!(
        ts.iter().any(|t| t.contains("fe80::")),
        "仅链路本地地址应解释原因：{ts:?}"
    );
    assert!(
        ts.iter().any(|t| t.contains("支持 IPv6")),
        "版本行应标注支持 IPv6：{ts:?}"
    );
    assert!(
        ts.iter().all(|t| t != "IPv6 已启用"),
        "只有 fe80:: 时不能显示已启用：{ts:?}"
    );
}

/// 后台探测结果通过通道写回设置状态，不阻塞 UI。
#[test]
fn ipv6_probe_result_is_applied_from_background_channel() {
    use markd_core::net::Ipv6Status;

    let mut s = Settings::default();
    let (tx, rx) = std::sync::mpsc::channel();
    s.ipv6_probe_rx = Some(rx);
    s.ipv6_probe_pending = true;
    tx.send(Ipv6Status::Enabled).unwrap();
    s.poll_ipv6_probe(&egui::Context::default());
    assert_eq!(s.ipv6_status, Some(Ipv6Status::Enabled));
    assert!(!s.ipv6_probe_pending);
    assert!(s.ipv6_probe_rx.is_none());
}
