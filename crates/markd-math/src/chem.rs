//! 化学公式模板库。
//!
//! 模板与参考页 `markdown-toolbar.html` 化学公式弹窗的 6 类 × 4 个完全一致，
//! 源码统一写成 `\ce{...}`（RaTeX 内置 mhchem），渲染与数学公式共用同一个引擎。

/// 化学公式分类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChemCategory {
    Basic,
    Inorganic,
    Organic,
    Ionic,
    Electro,
    Thermo,
}

impl ChemCategory {
    pub const ALL: [Self; 6] = [
        Self::Basic,
        Self::Inorganic,
        Self::Organic,
        Self::Ionic,
        Self::Electro,
        Self::Thermo,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Basic => "基础",
            Self::Inorganic => "无机",
            Self::Organic => "有机",
            Self::Ionic => "离子",
            Self::Electro => "电化学",
            Self::Thermo => "热化学",
        }
    }
}

/// 一条化学公式模板。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChemTemplate {
    pub id: &'static str,
    pub category: ChemCategory,
    pub name: &'static str,
    /// 卡片左上角的元素 / 概念小标记。
    pub icon: &'static str,
    pub note: &'static str,
    /// 不含 `\ce{}` 的 mhchem 源码。
    pub raw: &'static str,
}

const fn t(
    id: &'static str,
    category: ChemCategory,
    name: &'static str,
    icon: &'static str,
    note: &'static str,
    raw: &'static str,
) -> ChemTemplate {
    ChemTemplate {
        id,
        category,
        name,
        icon,
        note,
        raw,
    }
}

pub static CHEM_TEMPLATES: [ChemTemplate; 24] = [
    t(
        "water",
        ChemCategory::Basic,
        "水的合成",
        "H₂O",
        "氢气在氧气中燃烧生成水",
        "2H2 + O2 ->[点燃] 2H2O",
    ),
    t(
        "lime",
        ChemCategory::Basic,
        "石灰石分解",
        "Ca",
        "高温煅烧生成生石灰与二氧化碳",
        "CaCO3 ->[高温] CaO + CO2↑",
    ),
    t(
        "soda-acid",
        ChemCategory::Basic,
        "碳酸钠与盐酸",
        "CO₂",
        "产生大量气泡的复分解反应",
        "Na2CO3 + 2HCl -> 2NaCl + H2O + CO2↑",
    ),
    t(
        "photosyn",
        ChemCategory::Basic,
        "光合作用",
        "光",
        "绿色植物将光能转化为化学能",
        "6CO2 + 6H2O ->[光照][叶绿体] C6H12O6 + 6O2",
    ),
    t(
        "iron",
        ChemCategory::Inorganic,
        "高炉炼铁",
        "Fe",
        "一氧化碳还原氧化铁，生成铁和二氧化碳",
        "Fe2O3 + 3CO ->[高温] 2Fe + 3CO2",
    ),
    t(
        "thermite",
        ChemCategory::Inorganic,
        "铝热反应",
        "Al",
        "放热剧烈，可用于野外焊接钢轨",
        "2Al + Fe2O3 ->[高温] Al2O3 + 2Fe",
    ),
    t(
        "chlorine",
        ChemCategory::Inorganic,
        "氯气溶于水",
        "Cl",
        "可逆反应，生成次氯酸与盐酸",
        "Cl2 + H2O <=> HCl + HClO",
    ),
    t(
        "ammonia-ox",
        ChemCategory::Inorganic,
        "氨的催化氧化",
        "NH₃",
        "工业制硝酸的关键一步",
        "4NH3 + 5O2 ->[催化剂][Δ] 4NO + 6H2O",
    ),
    t(
        "ethanol",
        ChemCategory::Organic,
        "乙醇燃烧",
        "C₂",
        "清洁燃料，产物为二氧化碳和水",
        "C2H5OH + 3O2 ->[点燃] 2CO2 + 3H2O",
    ),
    t(
        "ethene",
        ChemCategory::Organic,
        "乙烯水化",
        "C=C",
        "工业制乙醇的加成反应",
        "C2H4 + H2O ->[催化剂][加热加压] C2H5OH",
    ),
    t(
        "ester",
        ChemCategory::Organic,
        "酯化反应",
        "酯",
        "酸脱羟基、醇脱氢，生成乙酸乙酯",
        "CH3COOH + C2H5OH <=>[浓H2SO4][Δ] CH3COOC2H5 + H2O",
    ),
    t(
        "glucose",
        ChemCategory::Organic,
        "葡萄糖氧化",
        "C₆",
        "细胞呼吸的能量释放过程",
        "C6H12O6 + 6O2 ->[酶] 6CO2 + 6H2O",
    ),
    t(
        "neutral",
        ChemCategory::Ionic,
        "酸碱中和",
        "H⁺",
        "强酸与强碱中和反应的实质",
        "H+ + OH- -> H2O",
    ),
    t(
        "marble",
        ChemCategory::Ionic,
        "碳酸钙与盐酸",
        "Ca",
        "大理石溶解，产生二氧化碳气体",
        "CaCO3 + 2H+ -> Ca^2+ + H2O + CO2↑",
    ),
    t(
        "barium",
        ChemCategory::Ionic,
        "硫酸与氢氧化钡",
        "Ba",
        "生成白色沉淀与水的离子反应",
        "Ba^2+ + 2OH- + 2H+ + SO4^2- -> BaSO4↓ + 2H2O",
    ),
    t(
        "fe-cu",
        ChemCategory::Ionic,
        "铁置换铜",
        "Cu",
        "湿法炼铜，溶液由蓝色变为浅绿色",
        "Fe + Cu^2+ -> Fe^2+ + Cu",
    ),
    t(
        "electrolysis",
        ChemCategory::Electro,
        "电解水",
        "H₂",
        "阴极析氢、阳极析氧",
        "2H2O ->[通电] 2H2↑ + O2↑",
    ),
    t(
        "fuelcell",
        ChemCategory::Electro,
        "氢氧燃料电池",
        "O₂",
        "将化学能直接转化为电能",
        "2H2 + O2 ->[KOH 溶液] 2H2O",
    ),
    t(
        "zinc-cell",
        ChemCategory::Electro,
        "锌铜原电池",
        "Zn",
        "锌为负极，铜表面析出氢气",
        "Zn + 2H+ -> Zn^2+ + H2↑",
    ),
    t(
        "lead-acid",
        ChemCategory::Electro,
        "铅蓄电池放电",
        "Pb",
        "放电时正负极均生成硫酸铅",
        "Pb + PbO2 + 2H2SO4 ->[放电] 2PbSO4 + 2H2O",
    ),
    t(
        "methane-heat",
        ChemCategory::Thermo,
        "甲烷燃烧热",
        "ΔH",
        "标准状况下甲烷的燃烧热",
        "CH4(g) + 2O2(g) -> CO2(g) + 2H2O(l)  ΔH = -890.3 kJ/mol",
    ),
    t(
        "haber",
        ChemCategory::Thermo,
        "合成氨",
        "NH₃",
        "哈伯法合成氨，放热且可逆",
        "N2(g) + 3H2(g) <=> 2NH3(g)  ΔH = -92.4 kJ/mol",
    ),
    t(
        "carbon-heat",
        ChemCategory::Thermo,
        "碳的燃烧",
        "C",
        "石墨完全燃烧释放二氧化碳",
        "C(s) + O2(g) -> CO2(g)  ΔH = -393.5 kJ/mol",
    ),
    t(
        "lime-heat",
        ChemCategory::Thermo,
        "碳酸钙分解热",
        "Ca",
        "煅烧石灰石，吸热反应",
        "CaCO3(s) ->[Δ] CaO(s) + CO2(g)  ΔH = +178.2 kJ/mol",
    ),
];

/// 某个分类下的模板（按参考页顺序）。
pub fn chem_templates(cat: ChemCategory) -> Vec<&'static ChemTemplate> {
    CHEM_TEMPLATES
        .iter()
        .filter(|t| t.category == cat)
        .collect()
}

/// 化学公式编辑器快捷符号（参考页 `CHEM_SYMS`）。
pub static CHEM_SYMBOLS: [crate::studio::FormulaSymbol; 10] = [
    crate::studio::FormulaSymbol {
        label: "→",
        insert: " -> ",
        back: 0,
        title: "不可逆反应箭头",
    },
    crate::studio::FormulaSymbol {
        label: "⇌",
        insert: " <=> ",
        back: 0,
        title: "可逆反应箭头",
    },
    crate::studio::FormulaSymbol {
        label: "条件",
        insert: "->[]",
        back: 1,
        title: "带条件的反应箭头",
    },
    crate::studio::FormulaSymbol {
        label: "↑",
        insert: "↑",
        back: 0,
        title: "气体逸出",
    },
    crate::studio::FormulaSymbol {
        label: "↓",
        insert: "↓",
        back: 0,
        title: "沉淀生成",
    },
    crate::studio::FormulaSymbol {
        label: "Δ",
        insert: "Δ",
        back: 0,
        title: "加热 / 焓变",
    },
    crate::studio::FormulaSymbol {
        label: "(g)",
        insert: "(g)",
        back: 0,
        title: "气态",
    },
    crate::studio::FormulaSymbol {
        label: "(aq)",
        insert: "(aq)",
        back: 0,
        title: "水溶液",
    },
    crate::studio::FormulaSymbol {
        label: "x⁺",
        insert: "^+",
        back: 0,
        title: "正电荷",
    },
    crate::studio::FormulaSymbol {
        label: "x²⁻",
        insert: "^2-",
        back: 0,
        title: "负电荷",
    },
];

/// 把 mhchem 源码包成 RaTeX 可解析的 `\ce{...}`；已带定界的输入原样保留。
pub fn chem_tex(raw: &str) -> String {
    let s = raw.trim();
    if s.starts_with("\\ce{") {
        s.to_string()
    } else {
        format!("\\ce{{{s}}}")
    }
}

/// 可直接写进 Markdown 的化学公式块模板（`$$\n\ce{...}\n$$`）。
pub fn chem_block_template(raw: &str) -> String {
    crate::block_formula_template(&chem_tex(raw))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{MathDisplay, render_formula};

    #[test]
    fn six_categories_with_four_templates_each() {
        assert_eq!(ChemCategory::ALL.len(), 6);
        for cat in ChemCategory::ALL {
            let list = chem_templates(cat);
            assert_eq!(list.len(), 4, "{}应有 4 条模板", cat.label());
            assert!(list.iter().all(|t| t.category == cat));
        }
    }

    #[test]
    fn every_template_renders_with_ratex() {
        for t in &CHEM_TEMPLATES {
            let tex = chem_tex(t.raw);
            let rendered = render_formula(&tex, 22.0, MathDisplay::Display);
            assert!(rendered.is_some(), "{} 渲染失败：{}", t.name, tex);
        }
    }

    #[test]
    fn block_template_is_parsed_as_display_math() {
        let tpl = chem_block_template("2H2 + O2 ->[点燃] 2H2O");
        assert!(tpl.starts_with("$$\n\\ce{"));
        assert!(crate::display_math_tex(&tpl).is_some());
    }
}
