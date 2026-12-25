//! 按学段整理的常用公式库（参考页公式工作室 + 项目原有公式合并）。
//!
//! 小学 → 初中 → 高中 → 大学 → 研究生 → 博士，每个学段按主题分类。
//! 模板数据与参考页 `markdown-toolbar.html` 的 62 条完全一致，并保留项目原有
//! 82 条公式中源码不重复的 63 条（重名时加后缀区分），合计 125 条。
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

    /// 学段条上的单字徽标（参考页 `.fx-tier-ic`）。
    pub fn badge(self) -> &'static str {
        match self {
            Self::Primary => "小",
            Self::Middle => "初",
            Self::HighSchool => "高",
            Self::University => "大",
            Self::Graduate => "研",
            Self::Doctoral => "博",
        }
    }

    /// 学段说明，用作学段按钮悬停提示与模板选择时的副标题。
    pub fn desc(self) -> &'static str {
        match self {
            Self::Primary => "小学常用公式：平面图形、立体图形与数量关系",
            Self::Middle => "初中常用公式：代数、几何与函数",
            Self::HighSchool => "高中常用公式：三角、数列、代数、导数与解析几何",
            Self::University => "大学常用公式：微积分、线性代数、概率统计、大学物理与排版",
            Self::Graduate => "研究生常用公式：分析、概率统计、数值优化与理论物理",
            Self::Doctoral => "博士前沿公式：场论、流体、随机金融与量子统计",
        }
    }

    /// 该学段的主题分类（按显示顺序）；「全部」由界面自动补在最前面。
    pub fn topics(self) -> &'static [&'static str] {
        match self {
            Self::Primary => &["平面图形", "立体图形", "运算关系"],
            Self::Middle => &["代数", "几何", "函数", "物理"],
            Self::HighSchool => &["三角", "数列", "代数", "导数", "解析几何", "微积分"],
            Self::University => &["微积分", "线性代数", "概率统计", "大学物理", "排版"],
            Self::Graduate => &["分析", "概率统计", "数值优化", "理论物理"],
            Self::Doctoral => &["场论", "流体", "随机与金融", "量子与统计"],
        }
    }
}

/// 一条公式工作室模板：学段 + 主题 + 名称 / 小图标 / 说明 + LaTeX 源码。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormulaTemplate {
    pub id: &'static str,
    pub stage: FormulaStage,
    pub topic: &'static str,
    pub name: &'static str,
    /// 模板胶囊左侧的小图标（单/双字符）。
    pub icon: &'static str,
    /// 模板说明，用作悬停提示与预览底部的注释。
    pub note: &'static str,
    pub tex: &'static str,
}

/// 兼容旧名字：外部仍可用 `CommonFormula` 访问 `name` / `tex`。
pub type CommonFormula = FormulaTemplate;

/// 小学常用公式（网页模板 + 项目保留项）。

pub static PRIMARY_FORMULAS: [FormulaTemplate; 17] = [
    FormulaTemplate {
        id: "circle",
        stage: FormulaStage::Primary,
        topic: "平面图形",
        name: "圆的周长与面积",
        icon: "π",
        note: "圆的周长 C 与面积 S 的常用公式",
        tex: "\\begin{aligned} C &= 2\\pi r \\\\ S &= \\pi r^2 \\end{aligned}",
    },
    FormulaTemplate {
        id: "triangle-area",
        stage: FormulaStage::Primary,
        topic: "平面图形",
        name: "三角形面积",
        icon: "△",
        note: "底乘高除以 2",
        tex: "S = \\frac{1}{2}ah",
    },
    FormulaTemplate {
        id: "trapezoid-area",
        stage: FormulaStage::Primary,
        topic: "平面图形",
        name: "梯形面积",
        icon: "梯",
        note: "上底加下底，乘高除以 2",
        tex: "S = \\frac{(a+b)h}{2}",
    },
    FormulaTemplate {
        id: "ring-area",
        stage: FormulaStage::Primary,
        topic: "平面图形",
        name: "圆环面积",
        icon: "◎",
        note: "外圆半径 R 与内圆半径 r",
        tex: "S = \\pi(R^2 - r^2)",
    },
    FormulaTemplate {
        id: "cuboid-volume",
        stage: FormulaStage::Primary,
        topic: "立体图形",
        name: "长方体体积",
        icon: "V",
        note: "长 × 宽 × 高",
        tex: "V = abh",
    },
    FormulaTemplate {
        id: "cylinder-volume",
        stage: FormulaStage::Primary,
        topic: "立体图形",
        name: "圆柱体积",
        icon: "柱",
        note: "底面积乘高",
        tex: "V = \\pi r^2 h",
    },
    FormulaTemplate {
        id: "cone-volume",
        stage: FormulaStage::Primary,
        topic: "立体图形",
        name: "圆锥体积",
        icon: "锥",
        note: "等底等高圆柱体积的三分之一",
        tex: "V = \\frac{1}{3}\\pi r^2 h",
    },
    FormulaTemplate {
        id: "distributive",
        stage: FormulaStage::Primary,
        topic: "运算关系",
        name: "乘法分配律",
        icon: "×",
        note: "两个数的和与一个数相乘",
        tex: "(a+b)c = ac + bc",
    },
    FormulaTemplate {
        id: "interest",
        stage: FormulaStage::Primary,
        topic: "运算关系",
        name: "利息公式",
        icon: "%",
        note: "本金 × 利率 × 存期",
        tex: "I = P \\times r \\times t",
    },
    FormulaTemplate {
        id: "x-rect-area",
        stage: FormulaStage::Primary,
        topic: "平面图形",
        name: "长方形面积",
        icon: "▭",
        note: "长 × 宽",
        tex: "S = ab",
    },
    FormulaTemplate {
        id: "x-square-area",
        stage: FormulaStage::Primary,
        topic: "平面图形",
        name: "正方形面积",
        icon: "□",
        note: "边长 × 边长",
        tex: "S = a^2",
    },
    FormulaTemplate {
        id: "x-parallelogram-area",
        stage: FormulaStage::Primary,
        topic: "平面图形",
        name: "平行四边形面积",
        icon: "▱",
        note: "底 × 高",
        tex: "S = ah",
    },
    FormulaTemplate {
        id: "x-circle-perimeter",
        stage: FormulaStage::Primary,
        topic: "平面图形",
        name: "圆周长",
        icon: "○",
        note: "半径 r 对应的圆周长",
        tex: "C = 2\\pi r",
    },
    FormulaTemplate {
        id: "x-circle-area",
        stage: FormulaStage::Primary,
        topic: "平面图形",
        name: "圆面积",
        icon: "●",
        note: "半径 r 对应的圆面积",
        tex: "S = \\pi r^2",
    },
    FormulaTemplate {
        id: "x-sector-area",
        stage: FormulaStage::Primary,
        topic: "平面图形",
        name: "扇形面积",
        icon: "扇",
        note: "圆心角 n° 所对的扇形面积",
        tex: "S = \\frac{n\\pi r^2}{360}",
    },
    FormulaTemplate {
        id: "x-cube-volume",
        stage: FormulaStage::Primary,
        topic: "立体图形",
        name: "正方体体积",
        icon: "正",
        note: "棱长 × 棱长 × 棱长",
        tex: "V = a^3",
    },
    FormulaTemplate {
        id: "x-travel",
        stage: FormulaStage::Primary,
        topic: "运算关系",
        name: "行程问题",
        icon: "v",
        note: "路程 = 速度 × 时间",
        tex: "s = vt",
    },
];

/// 初中常用公式（网页模板 + 项目保留项）。

pub static MIDDLE_FORMULAS: [FormulaTemplate; 19] = [
    FormulaTemplate {
        id: "quadratic",
        stage: FormulaStage::Middle,
        topic: "代数",
        name: "二次公式",
        icon: "√",
        note: "求解一元二次方程 ax² + bx + c = 0",
        tex: "x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}",
    },
    FormulaTemplate {
        id: "square",
        stage: FormulaStage::Middle,
        topic: "代数",
        name: "完全平方",
        icon: "²",
        note: "两数和的平方展开",
        tex: "(a + b)^2 = a^2 + 2ab + b^2",
    },
    FormulaTemplate {
        id: "diffsq",
        stage: FormulaStage::Middle,
        topic: "代数",
        name: "平方差公式",
        icon: "a²",
        note: "两数平方差等于和乘差",
        tex: "a^2 - b^2 = (a+b)(a-b)",
    },
    FormulaTemplate {
        id: "vieta",
        stage: FormulaStage::Middle,
        topic: "代数",
        name: "韦达定理",
        icon: "x",
        note: "一元二次方程根与系数的关系",
        tex: "x_1 + x_2 = -\\frac{b}{a},\\quad x_1 x_2 = \\frac{c}{a}",
    },
    FormulaTemplate {
        id: "pythagoras",
        stage: FormulaStage::Middle,
        topic: "几何",
        name: "勾股定理",
        icon: "直",
        note: "直角三角形两直角边与斜边的关系",
        tex: "a^2 + b^2 = c^2",
    },
    FormulaTemplate {
        id: "sector",
        stage: FormulaStage::Middle,
        topic: "几何",
        name: "扇形弧长与面积",
        icon: "扇",
        note: "圆心角 n° 所对的弧长与扇形面积",
        tex: "\\begin{aligned} l &= \\frac{n\\pi R}{180} \\\\ S &= \\frac{1}{2}lR \\end{aligned}",
    },
    FormulaTemplate {
        id: "polygon-angle",
        stage: FormulaStage::Middle,
        topic: "几何",
        name: "多边形内角和",
        icon: "n",
        note: "n 边形的内角和",
        tex: "(n-2) \\times 180^\\circ",
    },
    FormulaTemplate {
        id: "distance",
        stage: FormulaStage::Middle,
        topic: "函数",
        name: "两点间距离",
        icon: "d",
        note: "平面直角坐标系中两点的距离",
        tex: "d = \\sqrt{(x_2-x_1)^2 + (y_2-y_1)^2}",
    },
    FormulaTemplate {
        id: "vertex",
        stage: FormulaStage::Middle,
        topic: "函数",
        name: "二次函数顶点式",
        icon: "y",
        note: "顶点坐标为 (h, k)",
        tex: "y = a(x-h)^2 + k",
    },
    FormulaTemplate {
        id: "x-square-diff-sign",
        stage: FormulaStage::Middle,
        topic: "代数",
        name: "完全平方和差公式",
        icon: "±",
        note: "两数和或差的平方展开",
        tex: "(a \\pm b)^2 = a^2 \\pm 2ab + b^2",
    },
    FormulaTemplate {
        id: "x-linear-fn",
        stage: FormulaStage::Middle,
        topic: "函数",
        name: "一次函数",
        icon: "k",
        note: "斜率 k 与截距 b",
        tex: "y = kx + b",
    },
    FormulaTemplate {
        id: "x-vertex-coord",
        stage: FormulaStage::Middle,
        topic: "函数",
        name: "顶点坐标公式",
        icon: "顶",
        note: "二次函数顶点的坐标",
        tex: "\\left(-\\frac{b}{2a}, \\frac{4ac - b^2}{4a}\\right)",
    },
    FormulaTemplate {
        id: "x-acute-trig",
        stage: FormulaStage::Middle,
        topic: "几何",
        name: "锐角三角函数",
        icon: "∠",
        note: "正弦、余弦与正切",
        tex: "\\sin A = \\frac{a}{c},\\quad \\cos A = \\frac{b}{c},\\quad \\tan A = \\frac{a}{b}",
    },
    FormulaTemplate {
        id: "x-arc-length",
        stage: FormulaStage::Middle,
        topic: "几何",
        name: "弧长公式",
        icon: "弧",
        note: "圆心角 n° 所对的弧长",
        tex: "l = \\frac{n\\pi r}{180}",
    },
    FormulaTemplate {
        id: "x-density",
        stage: FormulaStage::Middle,
        topic: "物理",
        name: "密度公式",
        icon: "ρ",
        note: "质量与体积之比",
        tex: "\\rho = \\frac{m}{V}",
    },
    FormulaTemplate {
        id: "x-ohm",
        stage: FormulaStage::Middle,
        topic: "物理",
        name: "欧姆定律",
        icon: "Ω",
        note: "电流、电压与电阻的关系",
        tex: "I = \\frac{U}{R}",
    },
    FormulaTemplate {
        id: "x-electric-power",
        stage: FormulaStage::Middle,
        topic: "物理",
        name: "电功率公式",
        icon: "P",
        note: "电压与电流的乘积",
        tex: "P = UI",
    },
    FormulaTemplate {
        id: "x-lever",
        stage: FormulaStage::Middle,
        topic: "物理",
        name: "杠杆平衡条件",
        icon: "杠",
        note: "动力 × 动力臂 = 阻力 × 阻力臂",
        tex: "F_1 l_1 = F_2 l_2",
    },
    FormulaTemplate {
        id: "x-avg-speed",
        stage: FormulaStage::Middle,
        topic: "物理",
        name: "平均速度",
        icon: "v̄",
        note: "路程与时间的比值",
        tex: "\\bar{v} = \\frac{s}{t}",
    },
];

/// 高中常用公式（网页模板 + 项目保留项）。

pub static HIGH_SCHOOL_FORMULAS: [FormulaTemplate; 20] = [
    FormulaTemplate {
        id: "sine-law",
        stage: FormulaStage::HighSchool,
        topic: "三角",
        name: "正弦定理",
        icon: "sin",
        note: "边长与对角正弦之比等于外接圆直径",
        tex: "\\frac{a}{\\sin A} = \\frac{b}{\\sin B} = \\frac{c}{\\sin C} = 2R",
    },
    FormulaTemplate {
        id: "cosine-law",
        stage: FormulaStage::HighSchool,
        topic: "三角",
        name: "余弦定理",
        icon: "cos",
        note: "已知两边及夹角求第三边",
        tex: "c^2 = a^2 + b^2 - 2ab\\cos C",
    },
    FormulaTemplate {
        id: "double-angle",
        stage: FormulaStage::HighSchool,
        topic: "三角",
        name: "二倍角公式",
        icon: "2α",
        note: "正弦二倍角公式",
        tex: "\\sin 2\\alpha = 2\\sin\\alpha\\cos\\alpha",
    },
    FormulaTemplate {
        id: "arithmetic-sum",
        stage: FormulaStage::HighSchool,
        topic: "数列",
        name: "等差数列求和",
        icon: "Sₙ",
        note: "首末项求和与通项展开两种形式",
        tex: "\\begin{aligned} S_n &= \\frac{n(a_1 + a_n)}{2} \\\\ &= na_1 + \\frac{n(n-1)}{2}d \\end{aligned}",
    },
    FormulaTemplate {
        id: "geometric-sum",
        stage: FormulaStage::HighSchool,
        topic: "数列",
        name: "等比数列求和",
        icon: "q",
        note: "公比 q 不等于 1 时的前 n 项和",
        tex: "S_n = \\frac{a_1(1-q^n)}{1-q},\\quad q \\ne 1",
    },
    FormulaTemplate {
        id: "binomial",
        stage: FormulaStage::HighSchool,
        topic: "代数",
        name: "二项式定理",
        icon: "C",
        note: "展开 (a+b)^n 的系数求和",
        tex: "(a + b)^n = \\sum_{k=0}^{n} \\binom{n}{k} a^{n-k} b^k",
    },
    FormulaTemplate {
        id: "logbase",
        stage: FormulaStage::HighSchool,
        topic: "代数",
        name: "换底公式",
        icon: "log",
        note: "任意底数对数的换底关系",
        tex: "\\log_b a = \\frac{\\ln a}{\\ln b}",
    },
    FormulaTemplate {
        id: "derivative",
        stage: FormulaStage::HighSchool,
        topic: "导数",
        name: "导数定义",
        icon: "d",
        note: "导数的极限定义形式",
        tex: "f'(x) = \\lim_{h \\to 0} \\frac{f(x+h) - f(x)}{h}",
    },
    FormulaTemplate {
        id: "point-line",
        stage: FormulaStage::HighSchool,
        topic: "解析几何",
        name: "点到直线距离",
        icon: "⊥",
        note: "点 (x₀, y₀) 到直线 Ax + By + C = 0 的距离",
        tex: "d = \\frac{|Ax_0 + By_0 + C|}{\\sqrt{A^2 + B^2}}",
    },
    FormulaTemplate {
        id: "ellipse",
        stage: FormulaStage::HighSchool,
        topic: "解析几何",
        name: "椭圆标准方程",
        icon: "椭",
        note: "焦点在 x 轴上的椭圆",
        tex: "\\frac{x^2}{a^2} + \\frac{y^2}{b^2} = 1 \\quad (a > b > 0)",
    },
    FormulaTemplate {
        id: "x-pythagorean-trig",
        stage: FormulaStage::HighSchool,
        topic: "三角",
        name: "同角三角函数基本关系",
        icon: "恒",
        note: "正弦与余弦的平方关系",
        tex: "\\sin^2\\alpha + \\cos^2\\alpha = 1",
    },
    FormulaTemplate {
        id: "x-sin-sum",
        stage: FormulaStage::HighSchool,
        topic: "三角",
        name: "正弦两角和差",
        icon: "sin",
        note: "两角和差的正弦展开",
        tex: "\\sin(\\alpha \\pm \\beta) = \\sin\\alpha\\cos\\beta \\pm \\cos\\alpha\\sin\\beta",
    },
    FormulaTemplate {
        id: "x-cos-sum",
        stage: FormulaStage::HighSchool,
        topic: "三角",
        name: "余弦两角和差",
        icon: "cos",
        note: "两角和差的余弦展开",
        tex: "\\cos(\\alpha \\pm \\beta) = \\cos\\alpha\\cos\\beta \\mp \\sin\\alpha\\sin\\beta",
    },
    FormulaTemplate {
        id: "x-arith-term",
        stage: FormulaStage::HighSchool,
        topic: "数列",
        name: "等差数列通项",
        icon: "aₙ",
        note: "首项与公差的通项公式",
        tex: "a_n = a_1 + (n - 1)d",
    },
    FormulaTemplate {
        id: "x-arith-sum-basic",
        stage: FormulaStage::HighSchool,
        topic: "数列",
        name: "等差数列求和（基本式）",
        icon: "Sₙ",
        note: "首末项求和公式",
        tex: "S_n = \\frac{n(a_1 + a_n)}{2}",
    },
    FormulaTemplate {
        id: "x-geom-sum-cond",
        stage: FormulaStage::HighSchool,
        topic: "数列",
        name: "等比数列求和（条件式）",
        icon: "q",
        note: "公比不等于 1 时的前 n 项和",
        tex: "S_n = \\frac{a_1(1 - q^n)}{1 - q}\\quad(q \\ne 1)",
    },
    FormulaTemplate {
        id: "x-deriv-delta",
        stage: FormulaStage::HighSchool,
        topic: "导数",
        name: "导数定义（Δx 形式）",
        icon: "Δ",
        note: "自变量增量形式的导数定义",
        tex: "f'(x_0) = \\lim_{\\Delta x \\to 0}\\frac{f(x_0 + \\Delta x) - f(x_0)}{\\Delta x}",
    },
    FormulaTemplate {
        id: "x-ftc",
        stage: FormulaStage::HighSchool,
        topic: "微积分",
        name: "定积分基本定理",
        icon: "∫",
        note: "牛顿-莱布尼茨公式",
        tex: "\\int_a^b f(x)\\,dx = F(b) - F(a)",
    },
    FormulaTemplate {
        id: "x-hyperbola",
        stage: FormulaStage::HighSchool,
        topic: "解析几何",
        name: "双曲线标准方程",
        icon: "双",
        note: "焦点在 x 轴上的双曲线",
        tex: "\\frac{x^2}{a^2} - \\frac{y^2}{b^2} = 1",
    },
    FormulaTemplate {
        id: "x-parabola",
        stage: FormulaStage::HighSchool,
        topic: "解析几何",
        name: "抛物线标准方程",
        icon: "抛",
        note: "开口向右的抛物线",
        tex: "y^2 = 2px\\quad(p > 0)",
    },
];

/// 大学常用公式（网页模板 + 项目保留项）。

pub static UNIVERSITY_FORMULAS: [FormulaTemplate; 30] = [
    FormulaTemplate {
        id: "newton-leibniz",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "定积分",
        icon: "∫",
        note: "牛顿-莱布尼茨公式",
        tex: "\\int_{a}^{b} f(x)\\,dx = F(b) - F(a)",
    },
    FormulaTemplate {
        id: "limit",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "重要极限",
        icon: "lim",
        note: "两个重要极限之一",
        tex: "\\lim_{x \\to 0} \\frac{\\sin x}{x} = 1",
    },
    FormulaTemplate {
        id: "taylor",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "泰勒展开",
        icon: "∑",
        note: "指数函数的幂级数展开",
        tex: "e^x = \\sum_{n=0}^{\\infty} \\frac{x^n}{n!}",
    },
    FormulaTemplate {
        id: "series",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "无穷级数",
        icon: "∞",
        note: "交错级数的求和形式",
        tex: "\\sum_{n=1}^{\\infty} \\frac{(-1)^{n-1}}{n} = \\ln 2",
    },
    FormulaTemplate {
        id: "euler",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "欧拉恒等式",
        icon: "e",
        note: "数学中最优雅的恒等式之一",
        tex: "e^{i\\pi} + 1 = 0",
    },
    FormulaTemplate {
        id: "det",
        stage: FormulaStage::University,
        topic: "线性代数",
        name: "二阶行列式",
        icon: "|A|",
        note: "2×2 矩阵行列式计算",
        tex: "\\det(A) = \\begin{vmatrix} a & b \\\\ c & d \\end{vmatrix} = ad - bc",
    },
    FormulaTemplate {
        id: "matmul",
        stage: FormulaStage::University,
        topic: "线性代数",
        name: "矩阵乘法",
        icon: "×",
        note: "2×2 矩阵乘以列向量",
        tex: "\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix} \\begin{pmatrix} x \\\\ y \\end{pmatrix} = \\begin{pmatrix} ax + by \\\\ cx + dy \\end{pmatrix}",
    },
    FormulaTemplate {
        id: "inverse",
        stage: FormulaStage::University,
        topic: "线性代数",
        name: "二阶逆矩阵",
        icon: "⁻¹",
        note: "2×2 矩阵的逆矩阵公式",
        tex: "A^{-1} = \\frac{1}{ad-bc} \\begin{pmatrix} d & -b \\\\ -c & a \\end{pmatrix}",
    },
    FormulaTemplate {
        id: "eigen",
        stage: FormulaStage::University,
        topic: "线性代数",
        name: "特征值方程",
        icon: "λ",
        note: "矩阵特征值与特征向量",
        tex: "A\\mathbf{v} = \\lambda \\mathbf{v}",
    },
    FormulaTemplate {
        id: "bayes",
        stage: FormulaStage::University,
        topic: "概率统计",
        name: "贝叶斯公式",
        icon: "P",
        note: "条件概率与后验概率",
        tex: "P(A|B) = \\frac{P(B|A)P(A)}{P(B)}",
    },
    FormulaTemplate {
        id: "normal",
        stage: FormulaStage::University,
        topic: "概率统计",
        name: "正态分布",
        icon: "φ",
        note: "一维高斯概率密度函数",
        tex: "f(x) = \\frac{1}{\\sqrt{2\\pi}\\sigma} e^{-\\frac{(x-\\mu)^2}{2\\sigma^2}}",
    },
    FormulaTemplate {
        id: "expect",
        stage: FormulaStage::University,
        topic: "概率统计",
        name: "数学期望",
        icon: "E",
        note: "离散型随机变量的期望",
        tex: "E(X) = \\sum_{i=1}^{n} x_i p_i",
    },
    FormulaTemplate {
        id: "corr",
        stage: FormulaStage::University,
        topic: "概率统计",
        name: "相关系数",
        icon: "ρ",
        note: "协方差与标准差之比",
        tex: "\\rho_{X,Y} = \\frac{\\operatorname{Cov}(X,Y)}{\\sigma_X \\sigma_Y}",
    },
    FormulaTemplate {
        id: "emc",
        stage: FormulaStage::University,
        topic: "大学物理",
        name: "质能方程",
        icon: "E",
        note: "狭义相对论质能关系",
        tex: "E = mc^2",
    },
    FormulaTemplate {
        id: "newton2",
        stage: FormulaStage::University,
        topic: "大学物理",
        name: "牛顿第二定律",
        icon: "F",
        note: "动量随时间的变化率",
        tex: "F = m\\frac{dv}{dt}",
    },
    FormulaTemplate {
        id: "cases",
        stage: FormulaStage::University,
        topic: "排版",
        name: "分段函数",
        icon: "{",
        note: "左侧大括号分段表达式",
        tex: "f(x) = \\begin{cases} x^2, & x \\ge 0 \\\\ -x, & x < 0 \\end{cases}",
    },
    FormulaTemplate {
        id: "aligned",
        stage: FormulaStage::University,
        topic: "排版",
        name: "多行对齐",
        icon: "≣",
        note: "等号对齐的多行公式",
        tex: "\\begin{aligned} (a+b)^2 &= a^2 + 2ab + b^2 \\\\ (a-b)^2 &= a^2 - 2ab + b^2 \\end{aligned}",
    },
    FormulaTemplate {
        id: "setdist",
        stage: FormulaStage::University,
        topic: "排版",
        name: "集合分配律",
        icon: "∩",
        note: "集合交并与并集的分配律",
        tex: "A \\cap (B \\cup C) = (A \\cap B) \\cup (A \\cup C)",
    },
    FormulaTemplate {
        id: "x-euler-formula",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "欧拉公式",
        icon: "e",
        note: "复指数与三角函数的桥梁",
        tex: "e^{i\\theta} = \\cos\\theta + i\\sin\\theta",
    },
    FormulaTemplate {
        id: "x-taylor-series",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "泰勒级数展开",
        icon: "T",
        note: "函数在 x₀ 处的泰勒级数",
        tex: "f(x) = \\sum_{n=0}^{\\infty}\\frac{f^{(n)}(x_0)}{n!}(x - x_0)^n",
    },
    FormulaTemplate {
        id: "x-integration-by-parts",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "分部积分公式",
        icon: "∫",
        note: "分部积分法",
        tex: "\\int u\\,dv = uv - \\int v\\,du",
    },
    FormulaTemplate {
        id: "x-green",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "格林公式",
        icon: "∮",
        note: "平面曲线积分与二重积分",
        tex: "\\oint_C (P\\,dx + Q\\,dy) = \\iint_D \\left(\\frac{\\partial Q}{\\partial x} - \\frac{\\partial P}{\\partial y}\\right)dx\\,dy",
    },
    FormulaTemplate {
        id: "x-divergence",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "高斯散度定理",
        icon: "∇",
        note: "散度定理（高斯公式）",
        tex: "\\iiint_V (\\nabla \\cdot \\mathbf{F})\\,dV = \\iint_S \\mathbf{F}\\cdot d\\mathbf{S}",
    },
    FormulaTemplate {
        id: "x-fourier-series",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "傅里叶级数",
        icon: "F",
        note: "周期函数的傅里叶展开",
        tex: "f(x) = \\frac{a_0}{2} + \\sum_{n=1}^{\\infty}\\left(a_n\\cos\\frac{n\\pi x}{L} + b_n\\sin\\frac{n\\pi x}{L}\\right)",
    },
    FormulaTemplate {
        id: "x-matmul-general",
        stage: FormulaStage::University,
        topic: "线性代数",
        name: "矩阵乘法（一般式）",
        icon: "×",
        note: "一般矩阵乘法求和定义",
        tex: "C_{ij} = \\sum_{k=1}^{n} A_{ik}B_{kj}",
    },
    FormulaTemplate {
        id: "x-characteristic-eq",
        stage: FormulaStage::University,
        topic: "线性代数",
        name: "特征方程",
        icon: "λ",
        note: "矩阵特征值的特征方程",
        tex: "\\det(A - \\lambda I) = 0",
    },
    FormulaTemplate {
        id: "x-total-prob",
        stage: FormulaStage::University,
        topic: "概率统计",
        name: "全概率公式",
        icon: "P",
        note: "由原因推结果的概率",
        tex: "P(B) = \\sum_{i=1}^{n} P(A_i)P(B|A_i)",
    },
    FormulaTemplate {
        id: "x-binomial-dist",
        stage: FormulaStage::University,
        topic: "概率统计",
        name: "二项分布",
        icon: "B",
        note: "n 次独立重复试验",
        tex: "P(X = k) = \\binom{n}{k}p^k(1 - p)^{n-k}",
    },
    FormulaTemplate {
        id: "x-cauchy-schwarz",
        stage: FormulaStage::University,
        topic: "微积分",
        name: "柯西-施瓦茨不等式",
        icon: "≤",
        note: "内积空间中的基本不等式",
        tex: "\\left(\\sum_{i=1}^{n} a_i b_i\\right)^2 \\le \\sum_{i=1}^{n} a_i^2 \\sum_{i=1}^{n} b_i^2",
    },
    FormulaTemplate {
        id: "x-shannon-entropy",
        stage: FormulaStage::University,
        topic: "概率统计",
        name: "香农熵",
        icon: "H",
        note: "离散随机变量的信息熵",
        tex: "H(X) = -\\sum_{i=1}^{n} p_i \\log p_i",
    },
];

/// 研究生常用公式（网页模板 + 项目保留项）。

pub static GRADUATE_FORMULAS: [FormulaTemplate; 20] = [
    FormulaTemplate {
        id: "gauss-int",
        stage: FormulaStage::Graduate,
        topic: "分析",
        name: "高斯积分",
        icon: "∫",
        note: "概率论与傅里叶分析中的常见积分",
        tex: "\\int_{-\\infty}^{\\infty} e^{-x^2}\\,dx = \\sqrt{\\pi}",
    },
    FormulaTemplate {
        id: "fourier",
        stage: FormulaStage::Graduate,
        topic: "分析",
        name: "傅里叶变换",
        icon: "F",
        note: "连续傅里叶变换（角频率形式）",
        tex: "\\hat{f}(\\omega) = \\int_{-\\infty}^{\\infty} f(x)\\, e^{-i\\omega x}\\, dx",
    },
    FormulaTemplate {
        id: "central-limit",
        stage: FormulaStage::Graduate,
        topic: "概率统计",
        name: "中心极限定理",
        icon: "N",
        note: "样本均值标准化后依分布收敛于标准正态",
        tex: "\\frac{\\bar{X}_n - \\mu}{\\sigma/\\sqrt{n}} \\to N(0, 1)",
    },
    FormulaTemplate {
        id: "mle",
        stage: FormulaStage::Graduate,
        topic: "概率统计",
        name: "最大似然估计",
        icon: "θ",
        note: "对数似然函数最大化",
        tex: "\\hat{\\theta} = \\arg\\max_{\\theta} \\sum_{i=1}^{n} \\ln p(x_i \\mid \\theta)",
    },
    FormulaTemplate {
        id: "gradient",
        stage: FormulaStage::Graduate,
        topic: "数值优化",
        name: "梯度下降",
        icon: "∇",
        note: "参数沿负梯度方向迭代（η 为学习率）",
        tex: "\\theta_{k+1} = \\theta_k - \\eta \\nabla_{\\theta} J(\\theta_k)",
    },
    FormulaTemplate {
        id: "newton-method",
        stage: FormulaStage::Graduate,
        topic: "数值优化",
        name: "牛顿迭代法",
        icon: "N",
        note: "求方程 f(x) = 0 的根",
        tex: "x_{n+1} = x_n - \\frac{f(x_n)}{f'(x_n)}",
    },
    FormulaTemplate {
        id: "schrodinger",
        stage: FormulaStage::Graduate,
        topic: "理论物理",
        name: "薛定谔方程",
        icon: "Ψ",
        note: "含时薛定谔方程（简化形式）",
        tex: "i\\hbar\\frac{\\partial}{\\partial t}\\Psi = \\hat{H}\\Psi",
    },
    FormulaTemplate {
        id: "uncertainty",
        stage: FormulaStage::Graduate,
        topic: "理论物理",
        name: "不确定性原理",
        icon: "Δ",
        note: "位置与动量的不确定关系",
        tex: "\\Delta x \\Delta p \\ge \\frac{\\hbar}{2}",
    },
    FormulaTemplate {
        id: "x-fourier-freq",
        stage: FormulaStage::Graduate,
        topic: "分析",
        name: "傅里叶变换（频率形式）",
        icon: "F",
        note: "以 2πξ 为角频率的傅里叶变换",
        tex: "\\hat{f}(\\xi) = \\int_{-\\infty}^{\\infty} f(x)e^{-2\\pi i x\\xi}\\,dx",
    },
    FormulaTemplate {
        id: "x-laplace",
        stage: FormulaStage::Graduate,
        topic: "分析",
        name: "拉普拉斯变换",
        icon: "L",
        note: "单边拉普拉斯变换",
        tex: "F(s) = \\int_0^{\\infty} f(t)e^{-st}\\,dt",
    },
    FormulaTemplate {
        id: "x-convolution",
        stage: FormulaStage::Graduate,
        topic: "分析",
        name: "卷积定理",
        icon: "*",
        note: "时域卷积对应频域乘积",
        tex: "\\mathcal{F}\\{f * g\\} = \\mathcal{F}\\{f\\}\\cdot\\mathcal{F}\\{g\\}",
    },
    FormulaTemplate {
        id: "x-cauchy-riemann",
        stage: FormulaStage::Graduate,
        topic: "分析",
        name: "柯西-黎曼方程",
        icon: "C-R",
        note: "复变函数可导的充要条件",
        tex: "\\frac{\\partial u}{\\partial x} = \\frac{\\partial v}{\\partial y},\\quad \\frac{\\partial u}{\\partial y} = -\\frac{\\partial v}{\\partial x}",
    },
    FormulaTemplate {
        id: "x-residue",
        stage: FormulaStage::Graduate,
        topic: "分析",
        name: "留数定理",
        icon: "Res",
        note: "复变函数围道积分",
        tex: "\\oint_C f(z)\\,dz = 2\\pi i \\sum_{k=1}^{n} \\mathrm{Res}(f, z_k)",
    },
    FormulaTemplate {
        id: "x-lagrange",
        stage: FormulaStage::Graduate,
        topic: "理论物理",
        name: "拉格朗日方程",
        icon: "L",
        note: "分析力学基本方程",
        tex: "\\frac{d}{dt}\\left(\\frac{\\partial L}{\\partial \\dot{q}_i}\\right) - \\frac{\\partial L}{\\partial q_i} = 0",
    },
    FormulaTemplate {
        id: "x-hamilton",
        stage: FormulaStage::Graduate,
        topic: "理论物理",
        name: "哈密顿正则方程",
        icon: "H",
        note: "哈密顿力学正则方程",
        tex: "\\dot{q}_i = \\frac{\\partial H}{\\partial p_i},\\quad \\dot{p}_i = -\\frac{\\partial H}{\\partial q_i}",
    },
    FormulaTemplate {
        id: "x-wave-eq",
        stage: FormulaStage::Graduate,
        topic: "理论物理",
        name: "波动方程",
        icon: "波",
        note: "一维波动方程",
        tex: "\\frac{\\partial^2 u}{\\partial t^2} = c^2 \\nabla^2 u",
    },
    FormulaTemplate {
        id: "x-heat-eq",
        stage: FormulaStage::Graduate,
        topic: "理论物理",
        name: "热传导方程",
        icon: "热",
        note: "一维热传导方程",
        tex: "\\frac{\\partial u}{\\partial t} = \\alpha \\nabla^2 u",
    },
    FormulaTemplate {
        id: "x-schrodinger-3d",
        stage: FormulaStage::Graduate,
        topic: "理论物理",
        name: "薛定谔方程（三维）",
        icon: "Ψ",
        note: "三维含时薛定谔方程",
        tex: "i\\hbar\\frac{\\partial}{\\partial t}\\Psi(\\mathbf{r},t) = \\left[-\\frac{\\hbar^2}{2m}\\nabla^2 + V(\\mathbf{r},t)\\right]\\Psi(\\mathbf{r},t)",
    },
    FormulaTemplate {
        id: "x-likelihood-fn",
        stage: FormulaStage::Graduate,
        topic: "概率统计",
        name: "最大似然函数",
        icon: "θ",
        note: "似然函数的连乘形式",
        tex: "L(\\theta) = \\prod_{i=1}^{n} f(x_i; \\theta)",
    },
    FormulaTemplate {
        id: "x-posterior",
        stage: FormulaStage::Graduate,
        topic: "概率统计",
        name: "后验分布",
        icon: "P",
        note: "贝叶斯公式的分布形式",
        tex: "P(\\theta|x) = \\frac{P(x|\\theta)P(\\theta)}{P(x)}",
    },
];

/// 博士常用公式（网页模板 + 项目保留项）。

pub static DOCTORAL_FORMULAS: [FormulaTemplate; 19] = [
    FormulaTemplate {
        id: "einstein",
        stage: FormulaStage::Doctoral,
        topic: "场论",
        name: "爱因斯坦场方程",
        icon: "G",
        note: "广义相对论：时空曲率与能量动量张量的关系",
        tex: "\\begin{aligned} &R_{\\mu\\nu} - \\frac{1}{2}R\\,g_{\\mu\\nu} + \\Lambda g_{\\mu\\nu} \\\\ &\\quad = \\frac{8\\pi G}{c^4} T_{\\mu\\nu} \\end{aligned}",
    },
    FormulaTemplate {
        id: "dirac",
        stage: FormulaStage::Doctoral,
        topic: "场论",
        name: "狄拉克方程",
        icon: "γ",
        note: "相对论性电子方程（自然单位制）",
        tex: "(i\\gamma^\\mu \\partial_\\mu - m)\\psi = 0",
    },
    FormulaTemplate {
        id: "yang-mills",
        stage: FormulaStage::Doctoral,
        topic: "场论",
        name: "杨-米尔斯作用量",
        icon: "YM",
        note: "非阿贝尔规范场的拉格朗日量",
        tex: "\\mathcal{L} = -\\frac{1}{4} F_{\\mu\\nu}^a F^{\\mu\\nu}_a",
    },
    FormulaTemplate {
        id: "navier-stokes",
        stage: FormulaStage::Doctoral,
        topic: "流体",
        name: "纳维-斯托克斯方程",
        icon: "NS",
        note: "不可压缩黏性流体的动量方程",
        tex: "\\begin{aligned} &\\rho \\left( \\frac{\\partial \\mathbf{v}}{\\partial t} + (\\mathbf{v} \\cdot \\nabla)\\mathbf{v} \\right) \\\\ &\\quad = -\\nabla p + \\mu \\nabla^2 \\mathbf{v} + \\mathbf{f} \\end{aligned}",
    },
    FormulaTemplate {
        id: "fokker-planck",
        stage: FormulaStage::Doctoral,
        topic: "随机与金融",
        name: "福克-普朗克方程",
        icon: "FP",
        note: "随机过程概率密度的演化方程",
        tex: "\\begin{aligned} \\frac{\\partial p}{\\partial t} &= -\\frac{\\partial}{\\partial x}\\left( \\mu(x,t) p \\right) \\\\ &\\quad + \\frac{1}{2}\\frac{\\partial^2}{\\partial x^2}\\left( \\sigma^2(x,t) p \\right) \\end{aligned}",
    },
    FormulaTemplate {
        id: "black-scholes",
        stage: FormulaStage::Doctoral,
        topic: "随机与金融",
        name: "布莱克-斯科尔斯方程",
        icon: "BS",
        note: "欧式期权定价的偏微分方程",
        tex: "\\begin{aligned} \\frac{\\partial V}{\\partial t} &+ \\frac{1}{2}\\sigma^2 S^2 \\frac{\\partial^2 V}{\\partial S^2} \\\\ &+ rS \\frac{\\partial V}{\\partial S} - rV = 0 \\end{aligned}",
    },
    FormulaTemplate {
        id: "path-integral",
        stage: FormulaStage::Doctoral,
        topic: "量子与统计",
        name: "路径积分",
        icon: "Z",
        note: "量子场论的路径积分表示",
        tex: "Z = \\int \\mathcal{D}\\phi\\, e^{iS[\\phi]/\\hbar}",
    },
    FormulaTemplate {
        id: "beta",
        stage: FormulaStage::Doctoral,
        topic: "量子与统计",
        name: "重整化群 β 函数",
        icon: "β",
        note: "量子电动力学单圈近似",
        tex: "\\beta(\\alpha) = \\frac{2\\alpha^2}{3\\pi} + \\cdots",
    },
    FormulaTemplate {
        id: "x-einstein-single",
        stage: FormulaStage::Doctoral,
        topic: "场论",
        name: "爱因斯坦场方程（单行式）",
        icon: "G",
        note: "广义相对论场方程的单行写法",
        tex: "R_{\\mu\\nu} - \\frac{1}{2}R g_{\\mu\\nu} + \\Lambda g_{\\mu\\nu} = \\frac{8\\pi G}{c^4}T_{\\mu\\nu}",
    },
    FormulaTemplate {
        id: "x-dirac-si",
        stage: FormulaStage::Doctoral,
        topic: "场论",
        name: "狄拉克方程（国际单位制）",
        icon: "γ",
        note: "含质量与约化普朗克常数的形式",
        tex: "\\left(i\\gamma^{\\mu}\\partial_{\\mu} - \\frac{mc}{\\hbar}\\right)\\psi = 0",
    },
    FormulaTemplate {
        id: "x-geodesic",
        stage: FormulaStage::Doctoral,
        topic: "场论",
        name: "测地线方程",
        icon: "Γ",
        note: "弯曲时空中的自由粒子轨迹",
        tex: "\\frac{d^2 x^{\\mu}}{d\\tau^2} + \\Gamma^{\\mu}_{\\alpha\\beta}\\frac{dx^{\\alpha}}{d\\tau}\\frac{dx^{\\beta}}{d\\tau} = 0",
    },
    FormulaTemplate {
        id: "x-yang-mills-eq",
        stage: FormulaStage::Doctoral,
        topic: "场论",
        name: "杨-米尔斯方程",
        icon: "YM",
        note: "非阿贝尔规范场方程",
        tex: "\\partial_{\\mu}F^{a\\mu\\nu} + g f^{abc}A^{b}_{\\mu}F^{c\\mu\\nu} = J^{a\\nu}",
    },
    FormulaTemplate {
        id: "x-navier-stokes-single",
        stage: FormulaStage::Doctoral,
        topic: "流体",
        name: "纳维-斯托克斯方程（单行式）",
        icon: "NS",
        note: "不可压缩流体的单行写法",
        tex: "\\rho\\left(\\frac{\\partial \\mathbf{u}}{\\partial t} + (\\mathbf{u}\\cdot\\nabla)\\mathbf{u}\\right) = -\\nabla p + \\mu\\nabla^2\\mathbf{u} + \\mathbf{f}",
    },
    FormulaTemplate {
        id: "x-rg-eq",
        stage: FormulaStage::Doctoral,
        topic: "量子与统计",
        name: "重整化群方程",
        icon: "β",
        note: "耦合常数随能标的变化",
        tex: "\\mu\\frac{d g}{d\\mu} = \\beta(g)",
    },
    FormulaTemplate {
        id: "x-hawking-temp",
        stage: FormulaStage::Doctoral,
        topic: "量子与统计",
        name: "霍金温度",
        icon: "T_H",
        note: "黑洞霍金辐射温度",
        tex: "T_H = \\frac{\\hbar c^3}{8\\pi G M k_B}",
    },
    FormulaTemplate {
        id: "x-bekenstein-hawking",
        stage: FormulaStage::Doctoral,
        topic: "量子与统计",
        name: "贝肯斯坦-霍金熵",
        icon: "S",
        note: "黑洞熵",
        tex: "S = \\frac{k_B c^3 A}{4G\\hbar}",
    },
    FormulaTemplate {
        id: "x-variational",
        stage: FormulaStage::Doctoral,
        topic: "场论",
        name: "变分原理",
        icon: "δ",
        note: "作用量的极值原理",
        tex: "\\delta S = \\delta \\int L\\,dt = 0",
    },
    FormulaTemplate {
        id: "x-black-scholes-single",
        stage: FormulaStage::Doctoral,
        topic: "随机与金融",
        name: "布莱克-斯科尔斯方程（单行式）",
        icon: "BS",
        note: "欧式期权定价方程的单行写法",
        tex: "\\frac{\\partial V}{\\partial t} + \\frac{1}{2}\\sigma^2 S^2\\frac{\\partial^2 V}{\\partial S^2} + rS\\frac{\\partial V}{\\partial S} - rV = 0",
    },
    FormulaTemplate {
        id: "x-kolmogorov",
        stage: FormulaStage::Doctoral,
        topic: "随机与金融",
        name: "柯尔莫哥洛夫方程",
        icon: "K",
        note: "随机过程概率密度的演化",
        tex: "\\frac{\\partial p}{\\partial t} = -\\sum_i \\frac{\\partial}{\\partial x_i}(\\mu_i p) + \\frac{1}{2}\\sum_{i,j}\\frac{\\partial^2}{\\partial x_i\\partial x_j}(D_{ij}p)",
    },
];

/// 全部学段的模板总数（参考页说明文案里的 `N`）。
pub const TOTAL_FORMULA_TEMPLATES: usize = 125;

/// 取某个学段的常用公式列表。
pub fn common_formulas(stage: FormulaStage) -> &'static [FormulaTemplate] {
    match stage {
        FormulaStage::Primary => &PRIMARY_FORMULAS,
        FormulaStage::Middle => &MIDDLE_FORMULAS,
        FormulaStage::HighSchool => &HIGH_SCHOOL_FORMULAS,
        FormulaStage::University => &UNIVERSITY_FORMULAS,
        FormulaStage::Graduate => &GRADUATE_FORMULAS,
        FormulaStage::Doctoral => &DOCTORAL_FORMULAS,
    }
}

/// 某学段某主题的模板数量；`topic` 为 `None` 表示该学段全部模板。
pub fn formula_count(stage: FormulaStage, topic: Option<&str>) -> usize {
    common_formulas(stage)
        .iter()
        .filter(|t| topic.is_none_or(|tp| t.topic == tp))
        .count()
}

/// 在某个学段里按模板 id 查找。
pub fn find_formula(stage: FormulaStage, id: &str) -> Option<&'static FormulaTemplate> {
    common_formulas(stage).iter().find(|t| t.id == id)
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
    fn merged_library_keeps_web_and_project_templates() {
        assert_eq!(TOTAL_FORMULA_TEMPLATES, 125);
        let total: usize = FormulaStage::ALL
            .iter()
            .map(|s| common_formulas(*s).len())
            .sum();
        assert_eq!(total, TOTAL_FORMULA_TEMPLATES);
        // 参考页模板必须全部保留。
        for id in [
            "circle",
            "pythagoras",
            "sine-law",
            "euler",
            "fourier",
            "einstein",
        ] {
            assert!(
                FormulaStage::ALL
                    .iter()
                    .any(|s| common_formulas(*s).iter().any(|t| t.id == id)),
                "缺少参考页模板 {id}"
            );
        }
        // 项目原有、参考页没有的模板也要保留。
        for name in [
            "长方形面积",
            "欧姆定律",
            "双曲线标准方程",
            "格林公式",
            "拉普拉斯变换",
            "霍金温度",
        ] {
            assert!(
                FormulaStage::ALL
                    .iter()
                    .any(|s| common_formulas(*s).iter().any(|t| t.name == name)),
                "缺少项目原有模板 {name}"
            );
        }
    }

    #[test]
    fn every_stage_is_well_stocked_with_unique_names_and_tex() {
        let mut all_tex = std::collections::HashSet::new();
        let mut all_ids = std::collections::HashSet::new();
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
                assert!(all_ids.insert(item.id), "模板 id 重复：{}", item.id);
                assert!(
                    stage.topics().contains(&item.topic),
                    "{} 的主题「{}」不在分类表中",
                    stage.label(),
                    item.topic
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
                    r.size.x.is_finite()
                        && r.size.y.is_finite()
                        && r.size.x > 0.0
                        && r.size.y > 0.0,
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
