//! Mermaid V13 图表目录：按用途分组的全部 36 种图类型、中英文名称、用途说明与标准模板。
//!
//! 关键字对齐 Mermaid v13 官方文档（<https://mermaid.js.org/>）：
//! - v13 已去掉 `-beta` 后缀的类型直接写裸关键字（如 `architecture` / `block` /
//!   `packet` / `radar` / `sankey` / `xychart` / `railroad-*` / `swimlane` /
//!   `treeView` / `usecase` / `wardley`）；
//! - 官方仍标注 beta 的类型保留 `-beta` 后缀（`cynefin-beta` / `ishikawa-beta` /
//!   `treemap-beta` / `venn-beta`）；
//! - `json` / `yaml` 是 v13 新增的文档结构图。

/// 找不到模板时的兜底源码。
pub const DEFAULT_TEMPLATE: &str = "```mermaid
flowchart LR
    A[开始] --> B[结束]
```";

/// 一种 Mermaid 图类型的完整目录项。
#[derive(Clone, Copy)]
pub struct MermaidDiagram {
    /// 稳定标识（也用于搜索与测试）。
    pub id: &'static str,
    /// 中文名称。
    pub name_zh: &'static str,
    /// 英文名称。
    pub name_en: &'static str,
    /// 用途说明（中文，一句话）。
    pub description: &'static str,
    /// Mermaid v13 首行关键字。
    pub keyword: &'static str,
    /// 完整、可直接插入编辑器的闭合 mermaid 围栏模板。
    pub template: &'static str,
}

/// 一个图表分组（中文 + 英文标题，按用途归拢）。
#[derive(Clone, Copy)]
pub struct MermaidGroup {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub diagrams: &'static [MermaidDiagram],
}

static FLOW_ARCH: &[MermaidDiagram] = &[
    MermaidDiagram {
        id: "flowchart",
        name_zh: "流程图",
        name_en: "Flowchart",
        description: "用节点与箭头描述步骤、分支和循环，最通用的流程表达方式。",
        keyword: "flowchart",
        template: "```mermaid
flowchart LR
    A([开始]) --> B{是否通过}
    B -->|是| C[执行发布]
    B -->|否| D[修改方案]
    D --> B
    C --> E((结束))
```",
    },
    MermaidDiagram {
        id: "swimlane",
        name_zh: "泳道图",
        name_en: "Swimlane Diagram",
        description: "按负责人或系统划分泳道，展示流程步骤及跨泳道的交接。",
        keyword: "swimlane",
        template: "```mermaid
swimlane LR
    subgraph sales [销售团队]
        lead([发现线索])
        quote[准备报价]
    end
    subgraph finance [财务团队]
        review{条款通过}
        approve((确认签约))
    end
    lead --> quote
    quote --> review
    review -->|是| approve
    review -->|否| quote
```",
    },
    MermaidDiagram {
        id: "block",
        name_zh: "块图",
        name_en: "Block Diagram",
        description: "按列和跨度自由排布模块与连线，适合需要精确布局的系统框图。",
        keyword: "block",
        template: "```mermaid
block
    columns 3
    client[\"客户端\"] space:2
    block:backend:2
        columns 2
        api[\"API 网关\"] svc[\"业务服务\"]
        auth[\"认证服务\"] db[(\"数据库\")]
    end
    client --> api
    api --> svc
    svc --> db
    api --> auth
    auth --> db
```",
    },
    MermaidDiagram {
        id: "architecture",
        name_zh: "架构图",
        name_en: "Architecture Diagram",
        description: "展示云服务、部署单元及其分组和连接关系，适合系统与 CI/CD 拓扑。",
        keyword: "architecture",
        template: "```mermaid
architecture
    group app(cloud)[应用层]
    group data(database)[数据层]
    service web(internet)[Web 客户端] in app
    service gateway(server)[API 网关] in app
    service users(server)[用户服务] in app
    service db(database)[用户数据库] in data
    web:R --> L:gateway
    gateway:R --> L:users
    users:B --> T:db
```",
    },
    MermaidDiagram {
        id: "c4",
        name_zh: "C4 架构图",
        name_en: "C4 Diagrams",
        description: "按 Context、Container、Component 等层级描述软件架构与依赖。",
        keyword: "C4Context",
        template: "```mermaid
C4Context
    title 系统上下文图
    Person(user, \"用户\")
    System(editor, \"Markdown 编辑器\")
    System_Ext(cloud, \"云存储\")
    System_Ext(ai, \"AI 服务\")

    Rel(user, editor, \"使用\")
    Rel(editor, cloud, \"同步\")
    Rel(editor, ai, \"调用\")
```",
    },
    MermaidDiagram {
        id: "mindmap",
        name_zh: "思维导图",
        name_en: "Mindmap",
        description: "用中心主题和分支层级整理概念、提纲与头脑风暴。",
        keyword: "mindmap",
        template: "```mermaid
mindmap
    root((Markdown 编辑器))
        写作
            即时渲染
            专注模式
        图表
            Mermaid
            思维导图
        导出
            HTML
            图片
```",
    },
];

static SOFTWARE_DESIGN: &[MermaidDiagram] = &[
    MermaidDiagram {
        id: "class",
        name_zh: "类图",
        name_en: "Class Diagram",
        description: "展示类、属性、方法以及继承、组合、依赖等 UML 关系。",
        keyword: "classDiagram",
        template: "```mermaid
classDiagram
    class Animal {
        +String name
        +int age
        +makeSound()
    }
    class Dog {
        +fetch()
    }
    class Cat {
        +purr()
    }
    Animal <|-- Dog
    Animal <|-- Cat
    Dog o-- \"1..*\" Toy : has
```",
    },
    MermaidDiagram {
        id: "sequence",
        name_zh: "时序图",
        name_en: "Sequence Diagram",
        description: "按时间顺序展示参与者之间的消息交互、分支与循环。",
        keyword: "sequenceDiagram",
        template: "```mermaid
sequenceDiagram
    participant 用户
    participant 前端
    participant 后端
    participant 数据库

    用户->>前端: 点击登录
    前端->>后端: POST /login
    后端->>数据库: 查询用户
    数据库-->>后端: 返回用户信息
    后端-->>前端: 返回 Token
    前端-->>用户: 登录成功
```",
    },
    MermaidDiagram {
        id: "state",
        name_zh: "状态图",
        name_en: "State Diagram",
        description: "描述对象在事件驱动下的状态迁移与复合状态。",
        keyword: "stateDiagram-v2",
        template: "```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Running : 启动
    Running --> Paused : 暂停
    Paused --> Running : 继续
    Paused --> Idle : 停止
    Running --> Error : 异常
    Error --> Idle : 重置
    Idle --> [*]
```",
    },
    MermaidDiagram {
        id: "er",
        name_zh: "实体关系图",
        name_en: "Entity Relationship Diagram",
        description: "描述实体、字段以及一对一、一对多等基数关系，常用于数据库建模。",
        keyword: "erDiagram",
        template: "```mermaid
erDiagram
    CUSTOMER ||--o{ ORDER : \"下单\"
    ORDER ||--|{ LINE_ITEM : \"包含\"
    PRODUCT ||--o{ LINE_ITEM : \"被购买\"
    CUSTOMER {
        string name
        string email
    }
    ORDER {
        int id
        date created_at
        string status
    }
    PRODUCT {
        int id
        string title
        decimal price
    }
```",
    },
    MermaidDiagram {
        id: "usecase",
        name_zh: "用例图",
        name_en: "Use Case Diagram",
        description: "展示参与者、用例与系统边界之间的关联，用于梳理功能范围。",
        keyword: "usecase",
        template: "```mermaid
usecase
    direction LR
    actor Customer(\"顾客\")
    actor Admin(\"管理员\")
    systemBoundary \"在线商城\"
        Browse(\"浏览商品\")
        Order(\"提交订单\")
        Manage(\"管理商品\")
    end
    Customer --> Browse
    Customer --> Order
    Admin --> Manage
```",
    },
    MermaidDiagram {
        id: "requirement",
        name_zh: "需求图",
        name_en: "Requirement Diagram",
        description: "展示需求、约束、元素及其 satisfies、derives 等追踪关系。",
        keyword: "requirementDiagram",
        template: "```mermaid
requirementDiagram
    requirement loginReq {
        id: 1
        text: \"用户可以使用账号密码登录\"
        risk: low
        verifymethod: test
    }
    functionalRequirement tokenReq {
        id: 2
        text: \"登录成功后返回 JWT Token\"
        risk: medium
        verifymethod: inspection
    }
    element authService {
        type: service
        docRef: \"auth.md\"
    }
    authService - satisfies -> loginReq
    tokenReq - derives -> loginReq
```",
    },
    MermaidDiagram {
        id: "eventmodeling",
        name_zh: "事件建模图",
        name_en: "Event Modeling Diagram",
        description: "按时间线串联 UI、命令、事件与读模型，梳理业务信息流。",
        keyword: "eventmodeling",
        template: "```mermaid
eventmodeling
    tf 01 ui ShopUI
    tf 02 cmd AddToCart
    tf 03 evt ItemAdded
    tf 04 rmo CartView ->> 03
    tf 05 cmd PlaceOrder
    tf 06 evt OrderPlaced
```",
    },
    MermaidDiagram {
        id: "gitgraph",
        name_zh: "Git 图",
        name_en: "Git Graph",
        description: "可视化提交、分支、合并、标签等 Git 历史。",
        keyword: "gitGraph",
        template: "```mermaid
gitGraph
    commit id: \"a3f82c1\"
    branch develop
    checkout develop
    commit id: \"b7e41d9\"
    commit id: \"c9d52e4\"
    checkout main
    merge develop id: \"d4e8f3a\"
    commit id: \"e1b6c90\"
    branch feature
    checkout feature
    commit id: \"f2a8d17\"
    commit id: \"a8c3f54\"
    checkout main
    merge feature id: \"b9d7e21\"
```",
    },
];

static DATA_CHARTS: &[MermaidDiagram] = &[
    MermaidDiagram {
        id: "pie",
        name_zh: "饼图",
        name_en: "Pie Chart",
        description: "用扇区大小展示各类别在整体中的占比。",
        keyword: "pie",
        template: "```mermaid
pie showData
    title 浏览器市场份额
    \"Chrome\" : 65
    \"Safari\" : 15
    \"Firefox\" : 10
    \"Edge\" : 7
    \"其他\" : 3
```",
    },
    MermaidDiagram {
        id: "xychart",
        name_zh: "XY 图表",
        name_en: "XY Chart",
        description: "用柱状图和折线图展示带坐标轴的二维数值数据。",
        keyword: "xychart",
        template: "```mermaid
xychart
    title \"月度活跃用户\"
    x-axis [\"1月\", \"2月\", \"3月\", \"4月\", \"5月\", \"6月\"]
    y-axis \"用户数\" 0 --> 1200
    bar [300, 420, 580, 710, 900, 1100]
    line [300, 420, 580, 710, 900, 1100]
```",
    },
    MermaidDiagram {
        id: "quadrant",
        name_zh: "象限图",
        name_en: "Quadrant Chart",
        description: "在二维坐标中给项目定位，适合优先级与策略矩阵。",
        keyword: "quadrantChart",
        template: "```mermaid
quadrantChart
    title 功能优先级
    x-axis \"低价值\" --> \"高价值\"
    y-axis \"低紧急\" --> \"高紧急\"
    quadrant-1 \"优先做\"
    quadrant-2 \"规划做\"
    quadrant-3 \"暂缓\"
    quadrant-4 \"快速做\"
    \"核心编辑\": [0.8, 0.9]
    \"双向链接\": [0.7, 0.6]
    \"插件市场\": [0.4, 0.3]
    \"主题切换\": [0.6, 0.4]
    \"AI 补全\": [0.9, 0.7]
```",
    },
    MermaidDiagram {
        id: "radar",
        name_zh: "雷达图",
        name_en: "Radar Diagram",
        description: "在多个维度上对比多组数据的强弱分布。",
        keyword: "radar",
        template: "```mermaid
radar
    title 能力评估
    axis \"编程\", \"设计\", \"沟通\", \"管理\", \"学习\"
    curve Alice{90, 60, 70, 50, 85}
    curve Bob{65, 80, 85, 75, 70}
    max 100
    min 0
```",
    },
    MermaidDiagram {
        id: "sankey",
        name_zh: "桑基图",
        name_en: "Sankey Diagram",
        description: "用流量带宽度展示来源到去向的分配与流转。",
        keyword: "sankey",
        template: "```mermaid
sankey
    流量来源,官网,400
    流量来源,搜索,300
    流量来源,社交媒体,200
    官网,注册,250
    搜索,注册,180
    社交媒体,注册,90
    注册,付费,120
```",
    },
    MermaidDiagram {
        id: "treemap",
        name_zh: "矩形树图",
        name_en: "Treemap",
        description: "用嵌套矩形面积表达层级数据的占比。",
        keyword: "treemap-beta",
        template: "```mermaid
treemap-beta
    \"磁盘占用\"
        \"项目 A\": 420
        \"项目 B\": 310
        \"项目 C\": 180
        \"文档\": 90
        \"日志\": 60
```",
    },
    MermaidDiagram {
        id: "packet",
        name_zh: "数据包图",
        name_en: "Packet Diagram",
        description: "按位区间展示网络协议字段与数据包结构。",
        keyword: "packet",
        template: "```mermaid
packet
    title TCP 头部
    0-15: \"Source Port\"
    16-31: \"Destination Port\"
    32-63: \"Sequence Number\"
    64-95: \"Acknowledgment Number\"
    96-99: \"Data Offset\"
    100-105: \"Reserved\"
    106-111: \"Flags\"
    112-127: \"Window\"
    128-143: \"Checksum\"
    144-159: \"Urgent Pointer\"
```",
    },
    MermaidDiagram {
        id: "json",
        name_zh: "JSON 结构图",
        name_en: "JSON Diagram",
        description: "把 JSON 对象渲染为键值卡片与嵌套结构，适合 API 响应和配置文件。",
        keyword: "json",
        template: "```mermaid
json
{
    \"service\": \"markd\",
    \"version\": 13,
    \"features\": [\"编辑器\", \"图表\", \"导出\"],
    \"storage\": {
        \"engine\": \"sqlite\",
        \"poolSize\": 4
    }
}
```",
    },
    MermaidDiagram {
        id: "yaml",
        name_zh: "YAML 结构图",
        name_en: "YAML Diagram",
        description: "把 YAML 文档渲染为嵌套键值结构，适合配置与 CI 流程。",
        keyword: "yaml",
        template: "```mermaid
yaml
name: markd-docs
on:
  push:
    branches:
      - main
jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: cargo test --workspace
```",
    },
];

static PLANNING_ANALYSIS: &[MermaidDiagram] = &[
    MermaidDiagram {
        id: "gantt",
        name_zh: "甘特图",
        name_en: "Gantt Chart",
        description: "用时间轴和依赖关系安排任务、里程碑与项目排期。",
        keyword: "gantt",
        template: "```mermaid
gantt
    title 项目排期
    dateFormat  YYYY-MM-DD
    section 准备
    需求分析       :a1, 2026-11-01, 5d
    原型设计       :a2, after a1, 4d
    section 开发
    后端接口       :b1, after a2, 7d
    前端页面       :b2, after a2, 6d
    联调测试       :b3, after b1, 3d
    section 上线
    预发布验证     :milestone, 2026-12-01, 0d
```",
    },
    MermaidDiagram {
        id: "timeline",
        name_zh: "时间线",
        name_en: "Timeline Diagram",
        description: "沿时间轴列出阶段、事件与里程碑。",
        keyword: "timeline",
        template: "```mermaid
timeline
    title 产品迭代
    section 2024
        v0.1 : 原型上线
        v0.2 : 支持 Markdown
    section 2025
        v1.0 : 双向链接
        v1.2 : 插件系统
    section 2026
        v2.0 : AI 辅助写作
```",
    },
    MermaidDiagram {
        id: "kanban",
        name_zh: "看板图",
        name_en: "Kanban Diagram",
        description: "以列和卡片展示工作项状态、负责人和优先级。",
        keyword: "kanban",
        template: "```mermaid
kanban
    todo[待办]
        docs[编写 Mermaid 文档]
        icons[整理图表图标]
    doing[进行中]
        refactor[重构 Mermaid V13 模块]
    done[已完成]
        flow[流程图]
        sequence[时序图]
```",
    },
    MermaidDiagram {
        id: "journey",
        name_zh: "用户旅程图",
        name_en: "User Journey Diagram",
        description: "按阶段列出用户行为并给出满意度评分。",
        keyword: "journey",
        template: "```mermaid
journey
    title 用户购物旅程
    section 发现
      浏览首页: 3: 用户
      搜索商品: 4: 用户
    section 决策
      查看详情: 5: 用户
      加入购物车: 4: 用户
    section 购买
      提交订单: 3: 用户
      支付成功: 5: 用户
```",
    },
    MermaidDiagram {
        id: "ishikawa",
        name_zh: "石川图（鱼骨图）",
        name_en: "Ishikawa Diagram",
        description: "以鱼骨图按类别拆解问题的根本原因。",
        keyword: "ishikawa-beta",
        template: "```mermaid
ishikawa-beta
    发布延迟
    流程
        评审等待过久
        打包步骤繁琐
    人员
        缺少值班同学
    工具
        构建机器不足
    环境
        网络波动
```",
    },
    MermaidDiagram {
        id: "cynefin",
        name_zh: "Cynefin 框架图",
        name_en: "Cynefin Framework",
        description: "把问题分到 Clear、Complicated、Complex、Chaotic、Confusion 五个决策域。",
        keyword: "cynefin-beta",
        template: "```mermaid
cynefin-beta
    title 决策域
    complex
        \"探索根因\"
        \"尝试新方案\"
    complicated
        \"专家分析\"
        \"历史数据对比\"
    clear
        \"按标准流程处理\"
    chaotic
        \"立即止损\"
    confusion
        \"原因未知\"
```",
    },
    MermaidDiagram {
        id: "venn",
        name_zh: "韦恩图",
        name_en: "Venn Diagram",
        description: "用重叠圆展示集合之间的交集与并集。",
        keyword: "venn-beta",
        template: "```mermaid
venn-beta
    title 团队技能交集
    set Frontend[\"前端\"]
    set Backend[\"后端\"]
    set Design[\"设计\"]
    union Frontend,Backend[\"全栈\"]
    union Frontend,Design[\"体验\"]
    union Backend,Design[\"产品\"]
    union Frontend,Backend,Design[\"产品工程师\"]
```",
    },
    MermaidDiagram {
        id: "wardley",
        name_zh: "Wardley 地图",
        name_en: "Wardley Maps",
        description: "用“可见度 × 演化阶段”坐标分析价值链与组件演进。",
        keyword: "wardley",
        template: "```mermaid
wardley
    title 产品价值地图
    anchor 用户 [0.95, 0.78]
    component 编辑器 [0.82, 0.58]
    component 图表引擎 [0.66, 0.42]
    component 存储 [0.38, 0.76]
    用户 -> 编辑器
    编辑器 -> 图表引擎
    编辑器 -> 存储
    evolve 图表引擎 0.72
```",
    },
];

static SYNTAX_DOCS: &[MermaidDiagram] = &[
    MermaidDiagram {
        id: "railroad-ir",
        name_zh: "铁路图（IR）",
        name_en: "Railroad Diagram (IR)",
        description: "用 Mermaid 铁路图 IR 原语（sequence、choice 等）精确控制语法结构。",
        keyword: "railroad",
        template: "```mermaid
railroad
    title 简单表达式
    expression = sequence(
        terminal(\"let\"),
        nonterminal(\"identifier\"),
        terminal(\"=\"),
        nonterminal(\"expression\"),
        terminal(\";\")
    ) ;
```",
    },
    MermaidDiagram {
        id: "railroad-ebnf",
        name_zh: "铁路图（EBNF）",
        name_en: "Railroad Diagram (EBNF)",
        description: "用 W3C / ISO EBNF 推导式生成语法铁路图。",
        keyword: "railroad-ebnf",
        template: "```mermaid
railroad-ebnf
    title 数字定义
    digit = \"0\" | \"1\" | \"2\" | \"3\" | \"4\" | \"5\" | \"6\" | \"7\" | \"8\" | \"9\" ;
```",
    },
    MermaidDiagram {
        id: "railroad-abnf",
        name_zh: "铁路图（ABNF）",
        name_en: "Railroad Diagram (ABNF)",
        description: "用 RFC 5234 ABNF 文法生成语法铁路图。",
        keyword: "railroad-abnf",
        template: "```mermaid
railroad-abnf
    title 电子邮箱
    address = local-part \"@\" domain ;
    local-part = 1*( ALPHA / DIGIT / \".\" / \"-\" ) ;
    domain = label *( \".\" label ) ;
```",
    },
    MermaidDiagram {
        id: "railroad-peg",
        name_zh: "铁路图（PEG）",
        name_en: "Railroad Diagram (PEG)",
        description: "用解析表达式文法（PEG）生成语法铁路图。",
        keyword: "railroad-peg",
        template: "```mermaid
railroad-peg
    title 计算器文法
    Expression <- Term ((\"+\" / \"-\") Term)* ;
    Term <- Factor ((\"*\" / \"/\") Factor)* ;
    Factor <- Number / \"(\" Expression \")\" ;
```",
    },
    MermaidDiagram {
        id: "treeview",
        name_zh: "树形视图",
        name_en: "TreeView",
        description: "用缩进树展示目录、文件或任意层级结构。",
        keyword: "treeView",
        template: "```mermaid
treeView
    markd/
        crates/
            markd-ui-mermaid/
            markd-ui-chart/
        assets/
        README.md
```",
    },
];

/// 全部图表分组（弹窗左侧导航与内容区共用这一份数据）。
pub static MERMAID_GROUPS: &[MermaidGroup] = &[
    MermaidGroup {
        id: "flow-arch",
        name_zh: "流程与架构",
        name_en: "Flow & Architecture",
        diagrams: FLOW_ARCH,
    },
    MermaidGroup {
        id: "software",
        name_zh: "软件设计",
        name_en: "Software Design",
        diagrams: SOFTWARE_DESIGN,
    },
    MermaidGroup {
        id: "data",
        name_zh: "数据与图表",
        name_en: "Data & Charts",
        diagrams: DATA_CHARTS,
    },
    MermaidGroup {
        id: "planning",
        name_zh: "项目与规划",
        name_en: "Planning & Analysis",
        diagrams: PLANNING_ANALYSIS,
    },
    MermaidGroup {
        id: "syntax",
        name_zh: "语法与文档",
        name_en: "Syntax & Docs",
        diagrams: SYNTAX_DOCS,
    },
];

/// 遍历全部图表（按分组顺序展平）。
pub fn all_diagrams() -> impl Iterator<Item = &'static MermaidDiagram> {
    MERMAID_GROUPS.iter().flat_map(|g| g.diagrams.iter())
}

/// 全部图类型总数（用于标题与导航计数）。
pub fn diagram_count() -> usize {
    MERMAID_GROUPS.iter().map(|g| g.diagrams.len()).sum()
}

/// 按中文名、英文名、id 或关键字查模板；找不到返回 `None`。
pub fn template_for(label: &str) -> Option<&'static str> {
    let key = label.trim();
    all_diagrams()
        .find(|d| {
            d.name_zh == key
                || d.name_en.eq_ignore_ascii_case(key)
                || d.id.eq_ignore_ascii_case(key)
                || d.keyword.eq_ignore_ascii_case(key)
        })
        .map(|d| d.template)
}

/// 按标签取模板；找不到时回退到 [`DEFAULT_TEMPLATE`]。
pub fn template_or_default(label: &str) -> &'static str {
    template_for(label).unwrap_or(DEFAULT_TEMPLATE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_covers_all_v13_types() {
        // 官方文档 / 截图中列出的全部类型，加 v13 的泳道图与思维导图。
        for need in [
            "flowchart",
            "swimlane",
            "block",
            "architecture",
            "c4",
            "mindmap",
            "class",
            "sequence",
            "state",
            "er",
            "usecase",
            "requirement",
            "eventmodeling",
            "gitgraph",
            "pie",
            "xychart",
            "quadrant",
            "radar",
            "sankey",
            "treemap",
            "packet",
            "json",
            "yaml",
            "gantt",
            "timeline",
            "kanban",
            "journey",
            "ishikawa",
            "cynefin",
            "venn",
            "wardley",
            "railroad-ir",
            "railroad-ebnf",
            "railroad-abnf",
            "railroad-peg",
            "treeview",
        ] {
            assert!(
                all_diagrams().any(|d| d.id == need),
                "目录缺少图类型：{need}"
            );
        }
        assert_eq!(diagram_count(), 36, "Mermaid V13 目录应为 36 种图类型");
    }

    #[test]
    fn catalog_entries_are_complete_and_use_v13_keywords() {
        for d in all_diagrams() {
            assert!(!d.name_zh.is_empty(), "{} 缺中文名", d.id);
            assert!(!d.name_en.is_empty(), "{} 缺英文名", d.id);
            assert!(!d.description.is_empty(), "{} 缺用途说明", d.id);
            assert!(
                d.template.starts_with("```mermaid\n") && d.template.ends_with("```"),
                "{} 模板应是闭合的 mermaid 围栏：{}",
                d.id,
                d.template
            );
            let body = d
                .template
                .trim_start_matches("```mermaid\n")
                .trim_end_matches("```")
                .trim();
            // YAML 模板带缩进，首行仍是关键字。
            let first = body.lines().next().unwrap_or_default().trim();
            let first_word = first.split_whitespace().next().unwrap_or("");
            assert_eq!(
                first_word, d.keyword,
                "{} 模板首词应为 v13 关键字 {}（实际首行 {first:?}）",
                d.id, d.keyword
            );
            assert!(
                !d.keyword.ends_with("-beta")
                    || matches!(d.id, "treemap" | "ishikawa" | "cynefin" | "venn"),
                "{} 仍带 -beta，但 v13 已提供裸关键字",
                d.id
            );
        }
    }

    #[test]
    fn template_lookup_accepts_zh_en_id_and_falls_back() {
        let pie = template_for("饼图").expect("中文名可查");
        assert_eq!(template_for("Pie Chart"), Some(pie));
        assert_eq!(template_for("pie"), Some(pie));
        assert_eq!(template_for("饼图"), Some(template_or_default("饼图")));
        assert!(template_for("不存在的图类型").is_none());
        assert_eq!(template_or_default("不存在的图类型"), DEFAULT_TEMPLATE);
        assert!(DEFAULT_TEMPLATE.starts_with("```mermaid\n"));
        assert!(DEFAULT_TEMPLATE.ends_with("```"));
    }
}
