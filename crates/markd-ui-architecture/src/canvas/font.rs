//! 架构图节点文字的字体族映射。
//!
//! egui 0.37 只内置 proportional / monospace 两族；思维导图在 `markd-platform`
//! 里注册了 `markd-mm-*` 具名字族（见 `markd-platform/src/fonts.rs` 的
//! `MIND_FONT_FAMILIES`）。这里把字体下拉的中文显示名映射到对应族名，
//! 让「选什么字体就显示什么字体」真正生效——绘制层此前无论选什么都回退到
//! proportional（普惠体），是这次要修的核心问题。
//!
//! 族名字符串必须与 platform 注册的名字一致，否则 egui 找不到族会静默回退。
//! 这与思维导图 `MindFont::family()` 的模式相同：两处靠命名约定对齐，
//! 集中在此文件便于维护。
//!
//! 兜底：默认（未指定）与普惠体都走 `Proportional`——它的注册顺序是
//! 普惠体→苹方→思源黑→雅黑→系统字体，即便普惠体没装也能退回系统字体。
//! 选了具名字族但本机没装该字体时，platform 注册的空壳族会回退到正文列表，
//! 同样不会缺字。

use egui::FontFamily;

/// 字体下拉的显示名清单：UI 下拉与族名映射共用，避免两处硬编码漂移。
pub const ARCH_FONT_NAMES: &[&str] = &[
    "阿里巴巴普惠体",
    "思源黑体",
    "思源宋体",
    "思源等宽",
    "阿里普惠体3",
    "鸿蒙黑体",
    "MiSans",
    "OPPO Sans",
    "霞鹜文楷",
    "站酷快乐体",
    "站酷高端黑",
    "得意黑",
    "庞门正道标题体",
    "HarmonyOS Sans",
    "钉钉进步体",
    "抖音美好体",
    "未来荧黑",
    "优设标题黑",
    "优设标题圆",
    "站酷文艺体",
    "站酷庆科黄油体",
    "站酷小薇LOGO体",
    "仓耳渔阳体",
    "荆南麦圆体",
    "阿里妈妈东方大楷",
    "霞鹜臻楷",
    "更纱黑体",
    "一点明体",
    "汇文明朝体",
    "朱雀仿宋",
    "等宽字体",
    "衬线字体",
];

/// 把字体显示名映射到 egui 族。
///
/// - `None`（节点未指定字体）与普惠体：走 `Proportional`，享受完整兜底链；
/// - 等宽/思源等宽：`Monospace`；
/// - 衬线字体：落到已注册的思源宋体族；
/// - 思维导图已注册具名字族的字体：直接复用对应 `markd-mm-*` 族；
/// - 其余字体 platform 未注册具名字族：回退 `Proportional`（UI 会标注「未安装」）。
pub fn arch_font_family(name: Option<&str>) -> FontFamily {
    match name {
        None | Some("阿里巴巴普惠体") | Some("阿里普惠体3") => FontFamily::Proportional,
        Some("等宽字体") | Some("思源等宽") => FontFamily::Monospace,
        Some("衬线字体") | Some("思源宋体") => {
            FontFamily::Name("markd-mm-source-serif".into())
        }
        Some("思源黑体") => FontFamily::Name("markd-mm-source-sans".into()),
        Some("霞鹜文楷") => FontFamily::Name("markd-mm-lxgw".into()),
        Some("站酷快乐体") => FontFamily::Name("markd-mm-zcool".into()),
        Some("得意黑") => FontFamily::Name("markd-mm-smiley".into()),
        Some("未来荧黑") => FontFamily::Name("markd-mm-glow".into()),
        Some("仓耳渔阳体") => FontFamily::Name("markd-mm-cangeryumo".into()),
        // 系统字体：存储值形如 "sys:markd-sys-yahei"，由 UI 层选中时用
        // egui::Context::add_font 动态注册同名族；这里 strip 前缀复用族名。
        Some(name) if name.starts_with("sys:") => {
            FontFamily::Name(name.trim_start_matches("sys:").into())
        }
        _ => FontFamily::Proportional,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(f: &FontFamily) -> String {
        match f {
            FontFamily::Proportional => "proportional".into(),
            FontFamily::Monospace => "monospace".into(),
            FontFamily::Name(n) => n.to_string(),
        }
    }

    #[test]
    fn default_and_puhuiti_use_proportional_fallback_chain() {
        // 兜底硬约束：默认与普惠体必须走 Proportional，
        // 它内部是 普惠体→苹方→思源→雅黑→系统字体，普惠体没装也能显示。
        assert_eq!(name(&arch_font_family(None)), "proportional");
        assert_eq!(
            name(&arch_font_family(Some("阿里巴巴普惠体"))),
            "proportional"
        );
        assert_eq!(name(&arch_font_family(Some("阿里普惠体3"))), "proportional");
    }

    #[test]
    fn registered_fonts_map_to_their_named_families() {
        for (display, family) in [
            ("思源黑体", "markd-mm-source-sans"),
            ("思源宋体", "markd-mm-source-serif"),
            ("衬线字体", "markd-mm-source-serif"),
            ("霞鹜文楷", "markd-mm-lxgw"),
            ("站酷快乐体", "markd-mm-zcool"),
            ("得意黑", "markd-mm-smiley"),
            ("未来荧黑", "markd-mm-glow"),
            ("仓耳渔阳体", "markd-mm-cangeryumo"),
        ] {
            assert_eq!(
                name(&arch_font_family(Some(display))),
                family,
                "「{display}」应映射到族 {family}"
            );
        }
    }

    #[test]
    fn system_font_prefix_maps_to_named_family() {
        assert_eq!(
            name(&arch_font_family(Some("sys:markd-sys-yahei"))),
            "markd-sys-yahei"
        );
        assert_eq!(
            name(&arch_font_family(Some("sys:markd-sys-pingfang"))),
            "markd-sys-pingfang"
        );
    }

    #[test]
    fn mono_fonts_and_unknown_fallback() {
        assert_eq!(name(&arch_font_family(Some("等宽字体"))), "monospace");
        assert_eq!(name(&arch_font_family(Some("思源等宽"))), "monospace");
        // 未注册具名字族的字体回退正文，不崩溃、不缺字。
        assert_eq!(name(&arch_font_family(Some("MiSans"))), "proportional");
        assert_eq!(
            name(&arch_font_family(Some("不存在的字体"))),
            "proportional"
        );
    }

    #[test]
    fn font_list_is_unique_and_covers_all_mapped_fonts() {
        let mut seen = std::collections::HashSet::new();
        for n in ARCH_FONT_NAMES {
            assert!(seen.insert(*n), "字体清单出现重复项：{n}");
        }
        assert_eq!(ARCH_FONT_NAMES.len(), 32);
        // 映射表用到的显示名都必须在清单里。
        for n in [
            "阿里巴巴普惠体",
            "阿里普惠体3",
            "思源黑体",
            "思源宋体",
            "衬线字体",
            "霞鹜文楷",
            "站酷快乐体",
            "得意黑",
            "未来荧黑",
            "仓耳渔阳体",
            "等宽字体",
            "思源等宽",
        ] {
            assert!(
                ARCH_FONT_NAMES.contains(&n),
                "映射字体「{n}」不在下拉清单中"
            );
        }
    }
}
