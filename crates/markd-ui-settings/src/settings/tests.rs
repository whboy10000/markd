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
    fn shift_between(
        prev: &[egui::epaint::ClippedShape],
        cur: &[egui::epaint::ClippedShape],
    ) -> f32 {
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
        let mut h = Frames::new();
        let mut out = stitch(scroll_shots(&mut h, &mut s, cfg, egui::pos2(600.0, 200.0)));
        out.extend(stitch(scroll_shots(
            &mut h,
            &mut s,
            cfg,
            egui::pos2(110.0, 200.0),
        )));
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
        let p = find_pos(shapes, name).expect(name) + egui::vec2(6.0, 5.0);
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

    /// 外观页应为每个可自定义颜色提供标签与「恢复默认」按钮。
    #[test]
    fn appearance_tab_has_custom_color_pickers() {
        let mut cfg = Config::default();
        let shapes = render_whole_page(Page::Appearance, &mut cfg);
        // 记录每个标签的 y，确认所有颜色标签都渲染出来、且纵向依次排列。
        let missing: Vec<&str> = ThemeColor::ALL
            .iter()
            .map(|c| c.label())
            .filter(|n| find_y(&shapes, n).is_none())
            .collect();
        assert!(missing.is_empty(), "这些颜色标签没渲染出来：{missing:?}");
        let ys: Vec<f32> = ThemeColor::ALL
            .iter()
            .filter_map(|c| find_y(&shapes, c.label()))
            .collect();
        assert_eq!(
            ys.len(),
            ThemeColor::ALL.len(),
            "应渲染全部 {} 项颜色标签，实际 {ys:?}",
            ThemeColor::ALL.len()
        );
        for w in ys.windows(2) {
            assert!(w[1] >= w[0], "颜色项应自上而下排列：{ys:?}");
        }
        // 每个颜色项一个「恢复默认」+ 底部 1 个全局「恢复默认」。
        let restore_count = shapes
            .iter()
            .filter(|cs| match &cs.shape {
                egui::Shape::Text(t) => t.galley.text() == "恢复默认",
                _ => false,
            })
            .count();
        assert!(
            restore_count > ThemeColor::ALL.len(),
            "每项颜色都应有独立的恢复默认按钮，实际按钮数 {restore_count}"
        );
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

    /// 编辑器设置里应提供「显示行号栏」开关（用户可自行关闭行号）。
    #[test]
    fn editor_tab_has_line_number_toggle() {
        let mut cfg = Config::default();
        let shapes = render(Page::Editor, &mut cfg);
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

    /// 设置窗口是独立系统窗口：默认 900×600、带原生标题、可手动缩放，
    /// 最小宽度要放得下图床表单那一行（300pt 输入框 + 标签 + 左侧分类栏）。
    #[test]
    fn settings_uses_a_resizable_native_window() {
        let b = viewport_builder();
        assert_eq!(b.title.as_deref(), Some("设置"));
        assert_eq!(b.resizable, Some(true), "窗口要能手动拉大缩小");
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
        for p in [Personalize, Editor] {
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
        assert!(
            ts.iter().any(|t| t == "English") && ts.iter().any(|t| t == "简体中文"),
            "下拉应展开两个语言项：{ts:?}"
        );
        let pick = click_at(&popup, "English");
        h.frame(&mut s, &mut cfg, pick);
        h.frame(&mut s, &mut cfg, Vec::new());
        assert_eq!(cfg.language, Language::En, "选 English 后配置应写入");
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
                    if (r.rect.width() - SWITCH_SIZE.x).abs() < 0.5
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

    /// 设置项的描述文字应是 14pt：比原来的 11pt 大，比 15pt 的标题小一档。
    #[test]
    fn setting_descriptions_are_14pt() {
        let mut cfg = Config::default();
        let shapes = render(Page::General, &mut cfg);
        let desc = "下次启动自动打开上次的文档。";
        let size = shapes.iter().find_map(|cs| match &cs.shape {
            egui::Shape::Text(t) if t.galley.text() == desc => {
                t.galley.job.sections.first().map(|s| s.format.font_id.size)
            }
            _ => None,
        });
        assert_eq!(size, Some(14.0), "描述文字应是 14pt，实测 {size:?}");
    }
