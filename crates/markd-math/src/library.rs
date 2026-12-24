//! 按学段整理的常用公式库。
//!
//! 小学 → 初中 → 高中 → 大学 → 研究生 → 博士，每个学段挑选最常用的公式，
//! 供高级选项卡「公式」弹出框的中文名称 + 实时排版预览直接插入。
//! 这里只存纯 LaTeX 源码（不带 `$` / `$$` 定界符），块级模板由
//! [`block_formula_template`] 统一生成，保证语法与当前解析器完全一致。

/// 学段分类：从基础教育到博士阶段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormulaStage {
    Primary,
    Middle,
    HighSchool,
    University,
    Graduate,
    Doctoral,
}

impl FormulaStage {
    /// 展示顺序：小学 → 初中 → 高中 → 大学 → 研究生 → 博士。
    pub const ALL: [Self; 6] = [
        Self::Primary,
        Self::Middle,
        Self::HighSchool,
        Self::University,
        Self::Graduate,
        Self::Doctoral,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Primary => "小学",
            Self::Middle => "初中",
            Self::HighSchool => "高中",
            Self::University => "大学",
            Self::Graduate => "研究生",
            Self::Doctoral => "博士",
        }
    }
}

/// 一条常用公式：中文名称 + RaTeX 可解析的 LaTeX 源码。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommonFormula {
    pub name: &'static str,
    pub tex: &'static str,
}

const fn f(name: &'static str, tex: &'static str) -> CommonFormula {
    CommonFormula { name, tex }
}

/// 小学常用公式：平面图形周长面积、立体图形体积与常见数量关系。
pub static PRIMARY_FORMULAS: [CommonFormula; 12] = [
    f("长方形面积", "S = ab"),
    f("正方形面积", "S = a^2"),
    f("三角形面积", "S = \\frac{1}{2}ah"),
    f("平行四边形面积", "S = ah"),
    f("梯形面积", "S = \\frac{(a + b)h}{2}"),
    f("圆周长", "C = 2\\pi r"),
    f("圆面积", "S = \\pi r^2"),
    f("扇形面积", "S = \\frac{n\\pi r^2}{360}"),
    f("长方体体积", "V = abh"),
    f("正方体体积", "V = a^3"),
    f("圆柱体积", "V = \\pi r^2 h"),
    f("行程问题", "s = vt"),
];

/// 初中常用公式：代数恒等式、一元二次方程、函数、几何与物理基础。
pub static MIDDLE_FORMULAS: [CommonFormula; 15] = [
    f("平方差公式", "a^2 - b^2 = (a + b)(a - b)"),
    f("完全平方公式", "(a \\pm b)^2 = a^2 \\pm 2ab + b^2"),
    f("一元二次方程求根公式", "x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}"),
    f("韦达定理", "x_1 + x_2 = -\\frac{b}{a},\\quad x_1 x_2 = \\frac{c}{a}"),
    f("勾股定理", "a^2 + b^2 = c^2"),
    f("一次函数", "y = kx + b"),
    f("二次函数顶点式", "y = a(x - h)^2 + k"),
    f("二次函数顶点坐标", "\\left(-\\frac{b}{2a}, \\frac{4ac - b^2}{4a}\\right)"),
    f("锐角三角函数", "\\sin A = \\frac{a}{c},\\quad \\cos A = \\frac{b}{c},\\quad \\tan A = \\frac{a}{b}"),
    f("弧长公式", "l = \\frac{n\\pi r}{180}"),
    f("密度公式", "\\rho = \\frac{m}{V}"),
    f("欧姆定律", "I = \\frac{U}{R}"),
    f("电功率公式", "P = UI"),
    f("杠杆平衡条件", "F_1 l_1 = F_2 l_2"),
    f("平均速度", "\\bar{v} = \\frac{s}{t}"),
];

/// 高中常用公式：三角恒等变换、解三角形、数列、导数、积分与解析几何。
pub static HIGH_SCHOOL_FORMULAS: [CommonFormula; 15] = [
    f("同角三角函数基本关系", "\\sin^2\\alpha + \\cos^2\\alpha = 1"),
    f("正弦两角和差", "\\sin(\\alpha \\pm \\beta) = \\sin\\alpha\\cos\\beta \\pm \\cos\\alpha\\sin\\beta"),
    f("余弦两角和差", "\\cos(\\alpha \\pm \\beta) = \\cos\\alpha\\cos\\beta \\mp \\sin\\alpha\\sin\\beta"),
    f("二倍角公式", "\\sin 2\\alpha = 2\\sin\\alpha\\cos\\alpha"),
    f("正弦定理", "\\frac{a}{\\sin A} = \\frac{b}{\\sin B} = \\frac{c}{\\sin C} = 2R"),
    f("余弦定理", "c^2 = a^2 + b^2 - 2ab\\cos C"),
    f("等差数列通项", "a_n = a_1 + (n - 1)d"),
    f("等差数列求和", "S_n = \\frac{n(a_1 + a_n)}{2}"),
    f("等比数列求和", "S_n = \\frac{a_1(1 - q^n)}{1 - q}\\quad(q \\ne 1)"),
    f("导数定义", "f'(x_0) = \\lim_{\\Delta x \\to 0}\\frac{f(x_0 + \\Delta x) - f(x_0)}{\\Delta x}"),
    f("牛顿-莱布尼茨公式", "\\int_a^b f(x)\\,dx = F(b) - F(a)"),
    f("点到直线距离", "d = \\frac{|Ax_0 + By_0 + C|}{\\sqrt{A^2 + B^2}}"),
    f("椭圆标准方程", "\\frac{x^2}{a^2} + \\frac{y^2}{b^2} = 1\\quad(a > b > 0)"),
    f("双曲线标准方程", "\\frac{x^2}{a^2} - \\frac{y^2}{b^2} = 1"),
    f("抛物线标准方程", "y^2 = 2px\\quad(p > 0)"),
];

/// 大学常用公式：高等数学、线性代数、概率统计与场论基础。
pub static UNIVERSITY_FORMULAS: [CommonFormula; 15] = [
    f("欧拉公式", "e^{i\\theta} = \\cos\\theta + i\\sin\\theta"),
    f("泰勒展开", "f(x) = \\sum_{n=0}^{\\infty}\\frac{f^{(n)}(x_0)}{n!}(x - x_0)^n"),
    f("分部积分公式", "\\int u\\,dv = uv - \\int v\\,du"),
    f("高斯积分", "\\int_{-\\infty}^{\\infty} e^{-x^2}\\,dx = \\sqrt{\\pi}"),
    f("格林公式", "\\oint_C (P\\,dx + Q\\,dy) = \\iint_D \\left(\\frac{\\partial Q}{\\partial x} - \\frac{\\partial P}{\\partial y}\\right)dx\\,dy"),
    f("高斯散度定理", "\\iiint_V (\\nabla \\cdot \\mathbf{F})\\,dV = \\iint_S \\mathbf{F}\\cdot d\\mathbf{S}"),
    f("傅里叶级数", "f(x) = \\frac{a_0}{2} + \\sum_{n=1}^{\\infty}\\left(a_n\\cos\\frac{n\\pi x}{L} + b_n\\sin\\frac{n\\pi x}{L}\\right)"),
    f("矩阵乘法", "C_{ij} = \\sum_{k=1}^{n} A_{ik}B_{kj}"),
    f("特征方程", "\\det(A - \\lambda I) = 0"),
    f("贝叶斯公式", "P(A|B) = \\frac{P(B|A)P(A)}{P(B)}"),
    f("全概率公式", "P(B) = \\sum_{i=1}^{n} P(A_i)P(B|A_i)"),
    f("二项分布", "P(X = k) = \\binom{n}{k}p^k(1 - p)^{n-k}"),
    f("正态分布密度", "f(x) = \\frac{1}{\\sqrt{2\\pi}\\sigma}e^{-\\frac{(x - \\mu)^2}{2\\sigma^2}}"),
    f("柯西-施瓦茨不等式", "\\left(\\sum_{i=1}^{n} a_i b_i\\right)^2 \\le \\sum_{i=1}^{n} a_i^2 \\sum_{i=1}^{n} b_i^2"),
    f("香农熵", "H(X) = -\\sum_{i=1}^{n} p_i \\log p_i"),
];

/// 研究生常用公式：积分变换、复分析、分析力学、偏微分方程与统计推断。
pub static GRADUATE_FORMULAS: [CommonFormula; 13] = [
    f("傅里叶变换", "\\hat{f}(\\xi) = \\int_{-\\infty}^{\\infty} f(x)e^{-2\\pi i x\\xi}\\,dx"),
    f("拉普拉斯变换", "F(s) = \\int_0^{\\infty} f(t)e^{-st}\\,dt"),
    f("卷积定理", "\\mathcal{F}\\{f * g\\} = \\mathcal{F}\\{f\\}\\cdot\\mathcal{F}\\{g\\}"),
    f("柯西-黎曼方程", "\\frac{\\partial u}{\\partial x} = \\frac{\\partial v}{\\partial y},\\quad \\frac{\\partial u}{\\partial y} = -\\frac{\\partial v}{\\partial x}"),
    f("留数定理", "\\oint_C f(z)\\,dz = 2\\pi i \\sum_{k=1}^{n} \\mathrm{Res}(f, z_k)"),
    f("拉格朗日方程", "\\frac{d}{dt}\\left(\\frac{\\partial L}{\\partial \\dot{q}_i}\\right) - \\frac{\\partial L}{\\partial q_i} = 0"),
    f("哈密顿正则方程", "\\dot{q}_i = \\frac{\\partial H}{\\partial p_i},\\quad \\dot{p}_i = -\\frac{\\partial H}{\\partial q_i}"),
    f("波动方程", "\\frac{\\partial^2 u}{\\partial t^2} = c^2 \\nabla^2 u"),
    f("热传导方程", "\\frac{\\partial u}{\\partial t} = \\alpha \\nabla^2 u"),
    f("薛定谔方程", "i\\hbar\\frac{\\partial}{\\partial t}\\Psi(\\mathbf{r},t) = \\left[-\\frac{\\hbar^2}{2m}\\nabla^2 + V(\\mathbf{r},t)\\right]\\Psi(\\mathbf{r},t)"),
    f("中心极限定理", "\\frac{\\bar{X}_n - \\mu}{\\sigma / \\sqrt{n}} \\to N(0, 1)"),
    f("最大似然估计", "L(\\theta) = \\prod_{i=1}^{n} f(x_i; \\theta)"),
    f("后验分布", "P(\\theta|x) = \\frac{P(x|\\theta)P(\\theta)}{P(x)}"),
];

/// 博士常用公式：广义相对论、量子场论、流体力学、统计物理与金融数学。
pub static DOCTORAL_FORMULAS: [CommonFormula; 12] = [
    f("爱因斯坦场方程", "R_{\\mu\\nu} - \\frac{1}{2}R g_{\\mu\\nu} + \\Lambda g_{\\mu\\nu} = \\frac{8\\pi G}{c^4}T_{\\mu\\nu}"),
    f("狄拉克方程", "\\left(i\\gamma^{\\mu}\\partial_{\\mu} - \\frac{mc}{\\hbar}\\right)\\psi = 0"),
    f("测地线方程", "\\frac{d^2 x^{\\mu}}{d\\tau^2} + \\Gamma^{\\mu}_{\\alpha\\beta}\\frac{dx^{\\alpha}}{d\\tau}\\frac{dx^{\\beta}}{d\\tau} = 0"),
    f("杨-米尔斯方程", "\\partial_{\\mu}F^{a\\mu\\nu} + g f^{abc}A^{b}_{\\mu}F^{c\\mu\\nu} = J^{a\\nu}"),
    f("纳维-斯托克斯方程", "\\rho\\left(\\frac{\\partial \\mathbf{u}}{\\partial t} + (\\mathbf{u}\\cdot\\nabla)\\mathbf{u}\\right) = -\\nabla p + \\mu\\nabla^2\\mathbf{u} + \\mathbf{f}"),
    f("重整化群方程", "\\mu\\frac{d g}{d\\mu} = \\beta(g)"),
    f("霍金温度", "T_H = \\frac{\\hbar c^3}{8\\pi G M k_B}"),
    f("贝肯斯坦-霍金熵", "S = \\frac{k_B c^3 A}{4G\\hbar}"),
    f("路径积分", "Z = \\int \\mathcal{D}\\phi\\,e^{iS[\\phi]/\\hbar}"),
    f("变分原理", "\\delta S = \\delta \\int L\\,dt = 0"),
    f("布莱克-斯科尔斯方程", "\\frac{\\partial V}{\\partial t} + \\frac{1}{2}\\sigma^2 S^2\\frac{\\partial^2 V}{\\partial S^2} + rS\\frac{\\partial V}{\\partial S} - rV = 0"),
    f("柯尔莫哥洛夫方程", "\\frac{\\partial p}{\\partial t} = -\\sum_i \\frac{\\partial}{\\partial x_i}(\\mu_i p) + \\frac{1}{2}\\sum_{i,j}\\frac{\\partial^2}{\\partial x_i\\partial x_j}(D_{ij}p)"),
];

/// 取某个学段的常用公式列表。
pub fn common_formulas(stage: FormulaStage) -> &'static [CommonFormula] {
    match stage {
        FormulaStage::Primary => &PRIMARY_FORMULAS,
        FormulaStage::Middle => &MIDDLE_FORMULAS,
        FormulaStage::HighSchool => &HIGH_SCHOOL_FORMULAS,
        FormulaStage::University => &UNIVERSITY_FORMULAS,
        FormulaStage::Graduate => &GRADUATE_FORMULAS,
        FormulaStage::Doctoral => &DOCTORAL_FORMULAS,
    }
}

/// 点击公式后写入编辑器的块级模板：`$$\n...\n$$`。
pub fn block_formula_template(tex: &str) -> String {
    format!("$$\n{}\n$$", tex.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{MathDisplay, render_formula};

    #[test]
    fn six_stages_in_order_with_expected_labels() {
        let labels: Vec<_> = FormulaStage::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(labels, ["小学", "初中", "高中", "大学", "研究生", "博士"]);
    }

    #[test]
    fn every_stage_is_well_stocked_with_unique_names_and_tex() {
        let mut all_tex = std::collections::HashSet::new();
        for stage in FormulaStage::ALL {
            let list = common_formulas(stage);
            assert!(
                list.len() >= 10,
                "{} 的常用公式太少：{}",
                stage.label(),
                list.len()
            );
            let mut names = std::collections::HashSet::new();
            for item in list {
                assert!(!item.name.trim().is_empty(), "{} 有空公式名", stage.label());
                assert!(!item.tex.trim().is_empty(), "{} 为空", item.name);
                assert!(
                    names.insert(item.name),
                    "{} 里公式名重复：{}",
                    stage.label(),
                    item.name
                );
                assert!(
                    all_tex.insert(item.tex),
                    "跨学段出现重复公式源码：{}（{}）",
                    item.name,
                    item.tex
                );
            }
        }
    }

    #[test]
    fn every_formula_parses_and_renders_with_ratex() {
        for stage in FormulaStage::ALL {
            for item in common_formulas(stage) {
                let rendered = render_formula(item.tex, 14.5, MathDisplay::Display);
                assert!(
                    rendered.is_some(),
                    "{} / {} 无法解析或渲染：{}",
                    stage.label(),
                    item.name,
                    item.tex
                );
                let r = rendered.unwrap();
                assert!(
                    r.size.x.is_finite() && r.size.y.is_finite() && r.size.x > 0.0 && r.size.y > 0.0,
                    "{} / {} 排版尺寸异常：{:?}",
                    stage.label(),
                    item.name,
                    r.size
                );
            }
        }
    }

    #[test]
    fn block_template_uses_standard_display_math_delimiters() {
        let tpl = block_formula_template("E = mc^2");
        assert_eq!(tpl, "$$\nE = mc^2\n$$");
        assert!(crate::display_math_tex(&tpl).is_some());
    }
}
