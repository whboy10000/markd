//! 常用架构图模板。模板用与文档相同的围栏源码表示，
//! 应用时走 `ArchitectureGraph::from_source`，避免维护第二套构造逻辑。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateKind {
    Layered,
    Microservices,
    Flow,
    Er,
    Blank,
}

impl TemplateKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Layered => "三层架构",
            Self::Microservices => "微服务拓扑",
            Self::Flow => "顺序流程",
            Self::Er => "ER 模型",
            Self::Blank => "空白画布",
        }
    }

    pub fn all() -> [Self; 5] {
        [
            Self::Layered,
            Self::Microservices,
            Self::Flow,
            Self::Er,
            Self::Blank,
        ]
    }

    pub fn source(self) -> &'static str {
        match self {
            Self::Layered => LAYERED,
            Self::Microservices => MICROSERVICES,
            Self::Flow => FLOW,
            Self::Er => ER,
            Self::Blank => "",
        }
    }
}

const LAYERED: &str = "@node n0 80 260 150 60 rounded 客户端\n\
@node n1 330 260 168 64 rect API 网关\n\
@node n2 590 150 168 64 rounded 业务服务\n\
@node n3 590 340 168 64 rounded 鉴权服务\n\
@node n4 880 245 150 62 ellipse 数据库\n\
@edge n0 n1 bezier end 请求\n\
@edge n1 n2 bezier end -\n\
@edge n1 n3 bezier end -\n\
@edge n2 n4 bezier end 读写";

const MICROSERVICES: &str = "@node n0 60 260 150 58 rounded 客户端\n\
@node n1 290 260 160 64 rect API 网关\n\
@node n2 550 100 168 64 rounded 用户服务\n\
@node n3 550 240 168 64 rounded 订单服务\n\
@node n4 550 380 168 64 rounded 支付服务\n\
@node n5 840 180 150 62 ellipse 用户库\n\
@node n6 840 310 150 62 ellipse 订单库\n\
@node n7 1090 245 150 62 rounded 消息队列\n\
@edge n0 n1 bezier end -\n\
@edge n1 n2 bezier end -\n\
@edge n1 n3 bezier end -\n\
@edge n1 n4 bezier end -\n\
@edge n2 n5 bezier end -\n\
@edge n3 n6 bezier end -\n\
@edge n3 n7 bezier end 事件\n\
@edge n4 n7 bezier end 事件";

const FLOW: &str = "@node n0 400 40 150 56 rounded 开始\n\
@node n1 400 150 168 64 rect 校验输入\n\
@node n2 400 270 150 90 diamond 条件判断\n\
@node n3 220 420 168 64 rect 处理分支\n\
@node n4 580 420 168 64 rect 异常分支\n\
@node n5 400 560 150 56 rounded 结束\n\
@edge n0 n1 bezier end -\n\
@edge n1 n2 bezier end -\n\
@edge n2 n3 ortho end 是\n\
@edge n2 n4 ortho end 否\n\
@edge n3 n5 bezier end -\n\
@edge n4 n5 bezier end -";

const ER: &str = "@node n0 120 140 160 64 rect 用户\n\
@node n1 460 140 160 64 rect 订单\n\
@node n2 800 140 160 64 rect 商品\n\
@node n3 290 320 140 88 diamond 拥有\n\
@node n4 630 320 140 88 diamond 包含\n\
@node n5 120 480 140 62 ellipse 用户ID\n\
@node n6 460 480 140 62 ellipse 订单ID\n\
@node n7 800 480 140 62 ellipse 商品ID\n\
@edge n0 n3 bezier end -\n\
@edge n3 n1 bezier end -\n\
@edge n1 n4 bezier end -\n\
@edge n4 n2 bezier end -\n\
@edge n0 n5 bezier end -\n\
@edge n1 n6 bezier end -\n\
@edge n2 n7 bezier end -";
