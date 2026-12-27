//! 化学公式模板库。
//!
//! 按学习阶段分为初中、高中、大学、硕士、博士五类，覆盖常见反应式；
//! 源码统一写成 `\ce{...}`（RaTeX 内置 mhchem），渲染与数学公式共用同一个引擎。

/// 化学公式分类（按学习阶段）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChemCategory {
    Junior,
    Senior,
    University,
    Master,
    Doctor,
}

impl ChemCategory {
    pub const ALL: [Self; 5] = [
        Self::Junior,
        Self::Senior,
        Self::University,
        Self::Master,
        Self::Doctor,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Junior => "初中",
            Self::Senior => "高中",
            Self::University => "大学",
            Self::Master => "硕士",
            Self::Doctor => "博士",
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

pub static CHEM_TEMPLATES: &[ChemTemplate] = &[
    // ---------------- 初中：基础反应、燃烧、气体制备 ----------------
    t(
        "water",
        ChemCategory::Junior,
        "水的合成",
        "H₂O",
        "氢气在氧气中燃烧生成水",
        "2H2 + O2 ->[点燃] 2H2O",
    ),
    t(
        "lime",
        ChemCategory::Junior,
        "石灰石分解",
        "Ca",
        "高温煅烧生成生石灰与二氧化碳",
        "CaCO3 ->[高温] CaO + CO2↑",
    ),
    t(
        "soda-acid",
        ChemCategory::Junior,
        "碳酸钠与盐酸",
        "CO₂",
        "产生大量气泡的复分解反应",
        "Na2CO3 + 2HCl -> 2NaCl + H2O + CO2↑",
    ),
    t(
        "photosyn",
        ChemCategory::Junior,
        "光合作用",
        "光",
        "绿色植物将光能转化为化学能",
        "6CO2 + 6H2O ->[光照][叶绿体] C6H12O6 + 6O2",
    ),
    t(
        "methane-comb",
        ChemCategory::Junior,
        "甲烷燃烧",
        "CH₄",
        "天然气完全燃烧生成二氧化碳和水",
        "CH4 + 2O2 ->[点燃] CO2 + 2H2O",
    ),
    t(
        "h2o2",
        ChemCategory::Junior,
        "过氧化氢分解",
        "O₂",
        "二氧化锰催化制取氧气",
        "2H2O2 ->[MnO2] 2H2O + O2↑",
    ),
    t(
        "fe-cuso4",
        ChemCategory::Junior,
        "铁与硫酸铜",
        "Fe",
        "湿法炼铜，铁表面析出红色铜",
        "Fe + CuSO4 -> FeSO4 + Cu",
    ),
    t(
        "electrolysis-jr",
        ChemCategory::Junior,
        "电解水",
        "H₂",
        "阴极析氢、阳极析氧，体积比约 2:1",
        "2H2O ->[通电] 2H2↑ + O2↑",
    ),
    t(
        "carbon-cuo",
        ChemCategory::Junior,
        "碳还原氧化铜",
        "C",
        "木炭还原氧化铜，黑色粉末变红",
        "C + 2CuO ->[高温] 2Cu + CO2↑",
    ),
    // ---------------- 高中：元素化合物、有机基础、电化学 ----------------
    t(
        "iron",
        ChemCategory::Senior,
        "高炉炼铁",
        "Fe",
        "一氧化碳还原氧化铁，生成铁和二氧化碳",
        "Fe2O3 + 3CO ->[高温] 2Fe + 3CO2",
    ),
    t(
        "thermite",
        ChemCategory::Senior,
        "铝热反应",
        "Al",
        "放热剧烈，可用于野外焊接钢轨",
        "2Al + Fe2O3 ->[高温] Al2O3 + 2Fe",
    ),
    t(
        "chlorine",
        ChemCategory::Senior,
        "氯气溶于水",
        "Cl",
        "可逆反应，生成次氯酸与盐酸",
        "Cl2 + H2O <=> HCl + HClO",
    ),
    t(
        "ammonia-ox",
        ChemCategory::Senior,
        "氨的催化氧化",
        "NH₃",
        "工业制硝酸的关键一步",
        "4NH3 + 5O2 ->[催化剂][Δ] 4NO + 6H2O",
    ),
    t(
        "ethanol",
        ChemCategory::Senior,
        "乙醇燃烧",
        "C₂",
        "清洁燃料，产物为二氧化碳和水",
        "C2H5OH + 3O2 ->[点燃] 2CO2 + 3H2O",
    ),
    t(
        "ethanol-ox",
        ChemCategory::Senior,
        "乙醇催化氧化",
        "Cu",
        "铜丝催化，乙醇被氧化为乙醛",
        "2C2H5OH + O2 ->[Cu][Δ] 2CH3CHO + 2H2O",
    ),
    t(
        "ester",
        ChemCategory::Senior,
        "酯化反应",
        "酯",
        "酸脱羟基、醇脱氢，生成乙酸乙酯",
        "CH3COOH + C2H5OH <=>[浓H2SO4][Δ] CH3COOC2H5 + H2O",
    ),
    t(
        "ethene",
        ChemCategory::Senior,
        "乙烯水化",
        "C=C",
        "工业制乙醇的加成反应",
        "C2H4 + H2O ->[催化剂][加热加压] C2H5OH",
    ),
    t(
        "al-naoh",
        ChemCategory::Senior,
        "铝与氢氧化钠",
        "Al",
        "铝的两性，反应放出氢气",
        "2Al + 2NaOH + 2H2O -> 2NaAlO2 + 3H2↑",
    ),
    t(
        "cu-hno3",
        ChemCategory::Senior,
        "铜与稀硝酸",
        "NO",
        "生成一氧化氮气体，溶液变蓝",
        "3Cu + 8HNO3 -> 3Cu(NO3)2 + 2NO↑ + 4H2O",
    ),
    t(
        "cl2-naoh",
        ChemCategory::Senior,
        "氯气与氢氧化钠",
        "NaClO",
        "制取漂白液的有效成分次氯酸钠",
        "Cl2 + 2NaOH -> NaCl + NaClO + H2O",
    ),
    t(
        "so2-ox",
        ChemCategory::Senior,
        "二氧化硫催化氧化",
        "SO₃",
        "接触法制硫酸的关键步骤",
        "2SO2 + O2 <=>[催化剂][Δ] 2SO3",
    ),
    // ---------------- 大学：离子反应、电化学、热化学 ----------------
    t(
        "neutral",
        ChemCategory::University,
        "酸碱中和",
        "H⁺",
        "强酸与强碱中和反应的实质",
        "H+ + OH- -> H2O",
    ),
    t(
        "marble",
        ChemCategory::University,
        "碳酸钙与盐酸",
        "Ca",
        "大理石溶解，产生二氧化碳气体",
        "CaCO3 + 2H+ -> Ca^2+ + H2O + CO2↑",
    ),
    t(
        "barium",
        ChemCategory::University,
        "硫酸与氢氧化钡",
        "Ba",
        "生成白色沉淀与水的离子反应",
        "Ba^2+ + 2OH- + 2H+ + SO4^2- -> BaSO4↓ + 2H2O",
    ),
    t(
        "fe-cu",
        ChemCategory::University,
        "铁置换铜",
        "Cu",
        "湿法炼铜，溶液由蓝色变为浅绿色",
        "Fe + Cu^2+ -> Fe^2+ + Cu",
    ),
    t(
        "fuelcell",
        ChemCategory::University,
        "氢氧燃料电池",
        "O₂",
        "将化学能直接转化为电能",
        "2H2 + O2 ->[KOH 溶液] 2H2O",
    ),
    t(
        "zinc-cell",
        ChemCategory::University,
        "锌铜原电池",
        "Zn",
        "锌为负极，铜表面析出氢气",
        "Zn + 2H+ -> Zn^2+ + H2↑",
    ),
    t(
        "lead-acid",
        ChemCategory::University,
        "铅蓄电池放电",
        "Pb",
        "放电时正负极均生成硫酸铅",
        "Pb + PbO2 + 2H2SO4 ->[放电] 2PbSO4 + 2H2O",
    ),
    t(
        "methane-heat",
        ChemCategory::University,
        "甲烷燃烧热",
        "ΔH",
        "标准状况下甲烷的燃烧热",
        "CH4(g) + 2O2(g) -> CO2(g) + 2H2O(l)  ΔH = -890.3 kJ/mol",
    ),
    t(
        "haber",
        ChemCategory::University,
        "合成氨",
        "NH₃",
        "哈伯法合成氨，放热且可逆",
        "N2(g) + 3H2(g) <=> 2NH3(g)  ΔH = -92.4 kJ/mol",
    ),
    t(
        "carbon-heat",
        ChemCategory::University,
        "碳的燃烧",
        "C",
        "石墨完全燃烧释放二氧化碳",
        "C(s) + O2(g) -> CO2(g)  ΔH = -393.5 kJ/mol",
    ),
    t(
        "lime-heat",
        ChemCategory::University,
        "碳酸钙分解热",
        "Ca",
        "煅烧石灰石，吸热反应",
        "CaCO3(s) ->[Δ] CaO(s) + CO2(g)  ΔH = +178.2 kJ/mol",
    ),
    t(
        "kmno4-ox",
        ChemCategory::University,
        "高锰酸钾氧化草酸",
        "Mn",
        "酸性条件氧化草酸，溶液褪色",
        "2MnO4- + 5H2C2O4 + 6H+ -> 2Mn^2+ + 10CO2↑ + 8H2O",
    ),
    t(
        "dichromate",
        ChemCategory::University,
        "重铬酸钾氧化亚铁",
        "Cr",
        "酸性重铬酸钾氧化亚铁离子",
        "Cr2O7^2- + 6Fe^2+ + 14H+ -> 2Cr^3+ + 6Fe^3+ + 7H2O",
    ),
    // ---------------- 硕士：工业催化、化工反应 ----------------
    t(
        "methanol-syn",
        ChemCategory::Master,
        "甲醇合成",
        "CH₃OH",
        "合成气在铜锌催化剂上合成甲醇",
        "CO(g) + 2H2(g) <=>[Cu/ZnO][Δ] CH3OH(g)  ΔH = -90.5 kJ/mol",
    ),
    t(
        "wgs",
        ChemCategory::Master,
        "水煤气变换",
        "CO",
        "调节合成气中氢碳比的关键反应",
        "CO(g) + H2O(g) <=>[催化剂][Δ] CO2(g) + H2(g)  ΔH = -41.2 kJ/mol",
    ),
    t(
        "steam-reform",
        ChemCategory::Master,
        "甲烷蒸汽重整",
        "Ni",
        "工业制氢的主流路线",
        "CH4(g) + H2O(g) <=>[Ni][高温] CO(g) + 3H2(g)  ΔH = +206.3 kJ/mol",
    ),
    t(
        "co2-hydrogen",
        ChemCategory::Master,
        "二氧化碳加氢",
        "CO₂",
        "二氧化碳资源化制甲醇",
        "CO2(g) + 3H2(g) <=>[Cu/ZnO][Δ] CH3OH(g) + H2O(g)  ΔH = -49.0 kJ/mol",
    ),
    t(
        "cyclohexane",
        ChemCategory::Master,
        "环己烷脱氢",
        "Pt",
        "铂催化脱氢制备苯和氢气",
        "C6H12 ->[Pt][Δ] C6H6 + 3H2↑",
    ),
    t(
        "ethylene-ox",
        ChemCategory::Master,
        "乙烯环氧化",
        "Ag",
        "银催化氧化乙烯制环氧乙烷",
        "2C2H4 + O2 ->[Ag][Δ] 2C2H4O",
    ),
    // ---------------- 博士：前沿催化、能源转化 ----------------
    t(
        "dry-reform",
        ChemCategory::Doctor,
        "甲烷干重整",
        "Ni",
        "二氧化碳与甲烷重整制合成气",
        "CO2(g) + CH4(g) <=>[Ni][高温] 2CO(g) + 2H2(g)  ΔH = +247.3 kJ/mol",
    ),
    t(
        "artificial-photo",
        ChemCategory::Doctor,
        "人工光合作用",
        "光",
        "太阳能驱动二氧化碳还原制甲醇",
        "2CO2 + 4H2O ->[光催化剂][太阳能] 2CH3OH + 3O2",
    ),
    t(
        "photo-water",
        ChemCategory::Doctor,
        "光催化分解水",
        "TiO₂",
        "二氧化钛光催化全解水产氢",
        "2H2O ->[TiO2][光照] 2H2↑ + O2↑",
    ),
    t(
        "fischer-tropsch",
        ChemCategory::Doctor,
        "费托合成",
        "Co",
        "合成气转化为低碳烯烃与水",
        "2CO + 4H2 ->[Fe/Co][Δ] C2H4 + 2H2O",
    ),
    t(
        "ozone-cycle",
        ChemCategory::Doctor,
        "臭氧分解",
        "Cl",
        "氯自由基催化臭氧转化为氧气",
        "2O3 ->[Cl][光照] 3O2",
    ),
    t(
        "ammonia-decomp",
        ChemCategory::Doctor,
        "氨分解制氢",
        "Ru",
        "钌催化氨分解制备高纯氢气",
        "2NH3 ->[Ru][Δ] N2 + 3H2↑",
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
    fn five_stages_with_rich_templates() {
        assert_eq!(ChemCategory::ALL.len(), 5);
        assert_eq!(
            ChemCategory::ALL.map(ChemCategory::label),
            ["初中", "高中", "大学", "硕士", "博士"]
        );
        for cat in ChemCategory::ALL {
            let list = chem_templates(cat);
            assert!(
                list.len() >= 6,
                "{}阶段应有丰富的模板，实际 {} 条",
                cat.label(),
                list.len()
            );
            assert!(list.iter().all(|t| t.category == cat));
        }
        assert!(
            CHEM_TEMPLATES.len() >= 40,
            "五阶段模板总数应达到 40 条以上，实际 {}",
            CHEM_TEMPLATES.len()
        );
        let mut ids: Vec<&str> = CHEM_TEMPLATES.iter().map(|t| t.id).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len(), "模板 id 不得重复");
    }

    #[test]
    fn every_template_renders_with_ratex() {
        for t in CHEM_TEMPLATES {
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
