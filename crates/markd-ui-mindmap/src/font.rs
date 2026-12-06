use crate::prelude::*;


/// 思维导图可选字体。优先选用可免费商用的字体；系统没装时回退到正文字体。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindFont {
    #[default]
    System,
    SourceHanSans,
    SourceHanSerif,
    PuhuiTi,
    CangErYuMo,
    Beau,
    Bertha,
    Brela,
    SmileySans,
    LxgwWenKai,
    GlowSans,
    ChillRound,
    ZcoolKuaiLe,
}

impl MindFont {
    pub const ALL: [Self; 13] = [
        Self::System,
        Self::SourceHanSans,
        Self::SourceHanSerif,
        Self::PuhuiTi,
        Self::CangErYuMo,
        Self::Beau,
        Self::Bertha,
        Self::Brela,
        Self::SmileySans,
        Self::LxgwWenKai,
        Self::GlowSans,
        Self::ChillRound,
        Self::ZcoolKuaiLe,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "系统默认",
            Self::SourceHanSans => "思源黑体",
            Self::SourceHanSerif => "思源宋体",
            Self::PuhuiTi => "阿里巴巴普惠体",
            Self::CangErYuMo => "苍耳与墨",
            Self::Beau => "Beau",
            Self::Bertha => "Bertha",
            Self::Brela => "Brela",
            Self::SmileySans => "得意黑",
            Self::LxgwWenKai => "霞鹜文楷",
            Self::GlowSans => "未来荧黑",
            Self::ChillRound => "寒蝉全圆体",
            Self::ZcoolKuaiLe => "站酷快乐体",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.token() == s)
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::SourceHanSans => "source-sans",
            Self::SourceHanSerif => "source-serif",
            Self::PuhuiTi => "puhuiti",
            Self::CangErYuMo => "cangeryumo",
            Self::Beau => "beau",
            Self::Bertha => "bertha",
            Self::Brela => "brela",
            Self::SmileySans => "smiley",
            Self::LxgwWenKai => "lxgw",
            Self::GlowSans => "glow",
            Self::ChillRound => "chill",
            Self::ZcoolKuaiLe => "zcool",
        }
    }

    /// 字体族名，与 `markd-platform/src/fonts.rs` 注册的名字保持一致。
    pub fn family(self) -> FontFamily {
        match self {
            Self::System => FontFamily::Proportional,
            Self::SourceHanSans => FontFamily::Name("markd-mm-source-sans".into()),
            Self::SourceHanSerif => FontFamily::Name("markd-mm-source-serif".into()),
            Self::PuhuiTi => FontFamily::Name("markd-mm-puhuiti".into()),
            Self::CangErYuMo => FontFamily::Name("markd-mm-cangeryumo".into()),
            Self::Beau => FontFamily::Name("markd-mm-beau".into()),
            Self::Bertha => FontFamily::Name("markd-mm-bertha".into()),
            Self::Brela => FontFamily::Name("markd-mm-brela".into()),
            Self::SmileySans => FontFamily::Name("markd-mm-smiley".into()),
            Self::LxgwWenKai => FontFamily::Name("markd-mm-lxgw".into()),
            Self::GlowSans => FontFamily::Name("markd-mm-glow".into()),
            Self::ChillRound => FontFamily::Name("markd-mm-chill".into()),
            Self::ZcoolKuaiLe => FontFamily::Name("markd-mm-zcool".into()),
        }
    }
}

/// 字体粗细档位。egui 只区分常规 / 粗体两档，这里保留参考图里的档位，
/// SemiBold 及以上按粗体绘制，Light / Regular / Medium 仍用常规字重。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindFontWeight {
    Light,
    Regular,
    #[default]
    Medium,
    SemiBold,
    Bold,
}

impl MindFontWeight {
    pub const ALL: [Self; 5] = [
        Self::Light,
        Self::Regular,
        Self::Medium,
        Self::SemiBold,
        Self::Bold,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Regular => "Regular",
            Self::Medium => "Medium",
            Self::SemiBold => "SemiBold",
            Self::Bold => "Bold",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Regular => "regular",
            Self::Medium => "medium",
            Self::SemiBold => "semibold",
            Self::Bold => "bold",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.token() == s)
    }

    /// SemiBold 及以上用粗体字族渲染。
    pub fn is_bold(self) -> bool {
        matches!(self, Self::SemiBold | Self::Bold)
    }
}

/// 节点文字在节点内的水平对齐方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MindTextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl MindTextAlign {
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "左对齐",
            Self::Center => "居中对齐",
            Self::Right => "右对齐",
        }
    }

    pub fn token(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.token() == s)
    }
}
