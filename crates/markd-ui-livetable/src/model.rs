//! 活表数据模型：模板元信息、示例数据、字段 Schema 与安全公式求值。

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub const LT_LIMIT: usize = 5;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TemplateMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub cat: &'static str,
    pub unit: &'static str,
    pub desc: &'static str,
    pub tags: &'static str,
}

pub fn all_templates() -> Vec<TemplateMeta> {
    vec![
        TemplateMeta {
            id: "cus",
            name: "自定义表格",
            cat: "custom",
            unit: "行",
            desc: "自定义表头字段与类型，支持文本、浮点数、日期、布尔与计算列。",
            tags: "自定义 表格 字段 表头 类型 字符串 浮点数 日期 布尔 计算列 公式 求和 均值 预算 订单 学习",
        },
        TemplateMeta {
            id: "task",
            name: "任务追踪",
            cat: "eff",
            unit: "条",
            desc: "把任务拆成可执行项，工时、优先级与完成进度一屏掌握。",
            tags: "任务 工时 优先级 进度 项目 待办 完成率 协作",
        },
        TemplateMeta {
            id: "fin",
            name: "记账",
            cat: "life",
            unit: "笔",
            desc: "按月份与分类查看支出结构，金额、占比和明细即时联动。",
            tags: "记账 账单 支出 分类 金额 预算 消费 餐饮 交通 居住",
        },
        TemplateMeta {
            id: "fit",
            name: "打卡",
            cat: "life",
            unit: "项",
            desc: "记录每天的小习惯，点击复选框即可切换完成情况。",
            tags: "打卡 习惯 运动 阅读 冥想 连续 完成率 日常",
        },
        TemplateMeta {
            id: "wl",
            name: "清单",
            cat: "eff",
            unit: "部",
            desc: "电影、剧集、书籍与教程，统一管理想看、在看与已看完。",
            tags: "清单 片单 书单 电影 书籍 电视剧 教程 想看 在看 已看完",
        },
        TemplateMeta {
            id: "dev",
            name: "设备监控",
            cat: "dev",
            unit: "台",
            desc: "查看服务器状态与资源占用，可刷新负载观察数据变化。",
            tags: "设备 监控 服务器 CPU 内存 在线 离线 维护 运维 集群",
        },
        TemplateMeta {
            id: "cfg",
            name: "配置速查",
            cat: "dev",
            unit: "项",
            desc: "整理框架与中间件的配置项：默认值、默认开关与说明一屏速查。",
            tags: "配置 参数 属性 默认值 默认开启 开关 布尔 true false 说明 MySQL Spring Boot Java JVM 框架 中间件 速查",
        },
        TemplateMeta {
            id: "rct",
            name: "菜谱换算",
            cat: "life",
            unit: "种",
            desc: "食材用量随用餐人数自动换算，调整人数后立即更新。",
            tags: "菜谱 换算 食材 用量 人数 烘焙 做饭 厨房",
        },
    ]
}

pub fn template_meta(id: &str) -> Option<TemplateMeta> {
    all_templates().into_iter().find(|m| m.id == id)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Column {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub formula: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ExtraField {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub default: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TableSpec {
    pub template: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default = "default_servings")]
    pub servings: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<Column>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_fields: Vec<ExtraField>,
    #[serde(default)]
    pub rows: Vec<Map<String, Value>>,
    /// 单元格公式覆盖：`行 id + "." + 字段 key` → 公式原文（不含前导 `=`）。
    /// 供 Markdown 表格源码无损回写，旧 JSON 活表没有该字段时为空。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cell_formulas: BTreeMap<String, String>,
}

fn default_servings() -> f32 {
    2.0
}

impl Default for TableSpec {
    fn default() -> Self {
        Self {
            template: "task".into(),
            title: String::new(),
            servings: 2.0,
            columns: Vec::new(),
            extra_fields: Vec::new(),
            rows: Vec::new(),
            cell_formulas: BTreeMap::new(),
        }
    }
}

impl TableSpec {
    pub fn from_json(src: &str) -> Option<Self> {
        serde_json::from_str::<TableSpec>(src.trim()).ok()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }

    /// 解析文档里的活表源码：新形态是 GFM 表格 + 紧随的 `^ live-table` 行；
    /// 旧形态 ```` ```livetable ```` JSON 围栏仍兼容读取。
    pub fn parse_document(src: &str) -> Option<Self> {
        let t = src.trim();
        if t.starts_with("```") {
            let body = t
                .lines()
                .skip(1)
                .take_while(|l| !l.trim_start().starts_with("```"))
                .collect::<Vec<_>>()
                .join("\n");
            return Self::from_json(&body);
        }
        crate::live::LiveTableBlock::from_markdown(t).map(|b| b.to_spec())
    }

    /// 文档落盘源码：标准 GFM 表格 + 紧随其后的 `^ live-table` 元数据行。
    /// 源码模式下可直接阅读与编辑，不再把内部 JSON 暴露给用户。
    pub fn to_document(&self) -> String {
        crate::live::LiveTableBlock::from_spec(self).to_markdown()
    }

    /// 旧接口兼容：返回当前推荐的 Markdown 文档源码。
    pub fn to_fence(&self) -> String {
        self.to_document()
    }

    pub fn display_title(&self) -> String {
        let t = self.title.trim();
        if !t.is_empty() {
            return t.to_string();
        }
        if self.template == "cus" {
            return "自定义表格".into();
        }
        template_meta(&self.template)
            .map(|m| m.name.to_string())
            .unwrap_or_else(|| "活表".into())
    }

    pub fn new_from_template(id: &str) -> Self {
        let mut spec = TableSpec {
            template: id.to_string(),
            title: String::new(),
            servings: 2.0,
            columns: Vec::new(),
            extra_fields: Vec::new(),
            rows: seed_rows(id),
            cell_formulas: BTreeMap::new(),
        };
        if id == "cus" {
            spec.columns = preset_columns("budget");
            spec.rows = preset_rows("budget");
        }
        spec
    }

    pub fn str_field(&self, row: &Map<String, Value>, key: &str) -> String {
        match row.get(key) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(b)) => (*b).to_string(),
            _ => String::new(),
        }
    }

    pub fn num_field(&self, row: &Map<String, Value>, key: &str) -> f64 {
        match row.get(key) {
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
            Some(Value::String(s)) => s.parse().unwrap_or(0.0),
            Some(Value::Bool(b)) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }

    pub fn bool_field(&self, row: &Map<String, Value>, key: &str) -> bool {
        match row.get(key) {
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) != 0.0,
            Some(Value::String(s)) => matches!(s.as_str(), "true" | "1" | "是" | "on"),
            _ => false,
        }
    }

    pub fn set_str(&mut self, row: usize, key: &str, val: impl Into<String>) {
        if let Some(r) = self.rows.get_mut(row) {
            r.insert(key.to_string(), Value::String(val.into()));
        }
    }
    pub fn set_num(&mut self, row: usize, key: &str, val: f64) {
        if let Some(r) = self.rows.get_mut(row) {
            r.insert(key.to_string(), json!((val * 100.0).round() / 100.0));
        }
    }
    pub fn set_bool(&mut self, row: usize, key: &str, val: bool) {
        if let Some(r) = self.rows.get_mut(row) {
            r.insert(key.to_string(), Value::Bool(val));
        }
    }
}

fn row(pairs: &[(&str, Value)]) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert((*k).to_string(), v.clone());
    }
    m
}

pub fn seed_rows(id: &str) -> Vec<Map<String, Value>> {
    match id {
        "task" => vec![
            row(&[
                ("id", "t1".into()),
                ("name", "重构编辑器工具栏图标".into()),
                ("project", "Markd 桌面端".into()),
                ("user", "林墨".into()),
                ("hours", json!(8)),
                ("priority", "高".into()),
                ("status", "进行中".into()),
                ("due", "2026-12-24".into()),
            ]),
            row(&[
                ("id", "t2".into()),
                ("name", "批注悬浮卡片交互".into()),
                ("project", "Markd 桌面端".into()),
                ("user", "周迟".into()),
                ("hours", json!(6)),
                ("priority", "高".into()),
                ("status", "已完成".into()),
                ("due", "2026-12-21".into()),
            ]),
            row(&[
                ("id", "t3".into()),
                ("name", "动态数据块骨架设计".into()),
                ("project", "Markd 插件".into()),
                ("user", "苏禾".into()),
                ("hours", json!(10)),
                ("priority", "高".into()),
                ("status", "进行中".into()),
                ("due", "2026-12-25".into()),
            ]),
            row(&[
                ("id", "t4".into()),
                ("name", "表格快捷工具条移植".into()),
                ("project", "Markd 桌面端".into()),
                ("user", "陈屿".into()),
                ("hours", json!(5)),
                ("priority", "中".into()),
                ("status", "进行中".into()),
                ("due", "2026-12-26".into()),
            ]),
            row(&[
                ("id", "t5".into()),
                ("name", "分屏预览滚动同步".into()),
                ("project", "Markd 编辑器".into()),
                ("user", "许澄".into()),
                ("hours", json!(4)),
                ("priority", "中".into()),
                ("status", "已完成".into()),
                ("due", "2026-12-20".into()),
            ]),
            row(&[
                ("id", "t6".into()),
                ("name", "标签自动补全与配色".into()),
                ("project", "Markd 编辑器".into()),
                ("user", "沈知".into()),
                ("hours", json!(3)),
                ("priority", "低".into()),
                ("status", "待办".into()),
                ("due", "2026-12-28".into()),
            ]),
            row(&[
                ("id", "t7".into()),
                ("name", "大纲折叠状态持久化".into()),
                ("project", "Markd 编辑器".into()),
                ("user", "唐棠".into()),
                ("hours", json!(2)),
                ("priority", "低".into()),
                ("status", "已完成".into()),
                ("due", "2026-12-19".into()),
            ]),
            row(&[
                ("id", "t8".into()),
                ("name", "主题切换跟随系统".into()),
                ("project", "Markd 桌面端".into()),
                ("user", "白榆".into()),
                ("hours", json!(3)),
                ("priority", "中".into()),
                ("status", "已完成".into()),
                ("due", "2026-12-18".into()),
            ]),
            row(&[
                ("id", "t9".into()),
                ("name", "快捷键面板与自定义".into()),
                ("project", "Markd 桌面端".into()),
                ("user", "顾南".into()),
                ("hours", json!(5)),
                ("priority", "中".into()),
                ("status", "待办".into()),
                ("due", "2026-12-30".into()),
            ]),
            row(&[
                ("id", "t10".into()),
                ("name", "JSON 数据块导入校验".into()),
                ("project", "Markd 插件".into()),
                ("user", "江砚".into()),
                ("hours", json!(4)),
                ("priority", "高".into()),
                ("status", "待办".into()),
                ("due", "2026-12-29".into()),
            ]),
        ],
        "fin" => vec![
            row(&[
                ("id", "f1".into()),
                ("date", "2026-12-01".into()),
                ("category", "餐饮".into()),
                ("amount", json!(35)),
                ("note", "午餐 · 牛肉面".into()),
            ]),
            row(&[
                ("id", "f2".into()),
                ("date", "2026-12-01".into()),
                ("category", "交通".into()),
                ("amount", json!(12)),
                ("note", "地铁通勤".into()),
            ]),
            row(&[
                ("id", "f3".into()),
                ("date", "2026-12-02".into()),
                ("category", "购物".into()),
                ("amount", json!(199)),
                ("note", "日用品补货".into()),
            ]),
            row(&[
                ("id", "f4".into()),
                ("date", "2026-12-02".into()),
                ("category", "餐饮".into()),
                ("amount", json!(28.5)),
                ("note", "咖啡与可颂".into()),
            ]),
            row(&[
                ("id", "f5".into()),
                ("date", "2026-12-03".into()),
                ("category", "娱乐".into()),
                ("amount", json!(68)),
                ("note", "电影票".into()),
            ]),
            row(&[
                ("id", "f6".into()),
                ("date", "2026-12-04".into()),
                ("category", "餐饮".into()),
                ("amount", json!(42)),
                ("note", "轻食外卖".into()),
            ]),
            row(&[
                ("id", "f7".into()),
                ("date", "2026-12-05".into()),
                ("category", "交通".into()),
                ("amount", json!(26)),
                ("note", "打车回家".into()),
            ]),
            row(&[
                ("id", "f8".into()),
                ("date", "2026-12-05".into()),
                ("category", "居住".into()),
                ("amount", json!(1800)),
                ("note", "房租".into()),
            ]),
            row(&[
                ("id", "f9".into()),
                ("date", "2026-12-06".into()),
                ("category", "购物".into()),
                ("amount", json!(128)),
                ("note", "机械键盘键帽".into()),
            ]),
            row(&[
                ("id", "f10".into()),
                ("date", "2026-12-07".into()),
                ("category", "娱乐".into()),
                ("amount", json!(45)),
                ("note", "电子书会员".into()),
            ]),
            row(&[
                ("id", "f11".into()),
                ("date", "2026-12-08".into()),
                ("category", "餐饮".into()),
                ("amount", json!(56)),
                ("note", "朋友聚餐".into()),
            ]),
            row(&[
                ("id", "f12".into()),
                ("date", "2026-11-28".into()),
                ("category", "餐饮".into()),
                ("amount", json!(31)),
                ("note", "周末早午餐".into()),
            ]),
            row(&[
                ("id", "f13".into()),
                ("date", "2026-11-29".into()),
                ("category", "交通".into()),
                ("amount", json!(18)),
                ("note", "公交与地铁".into()),
            ]),
        ],
        "fit" => vec![
            row(&[
                ("id", "h1".into()),
                ("date", "2026-12-01".into()),
                ("name", "晨间跑步".into()),
                ("duration", json!(30)),
                ("done", json!(true)),
            ]),
            row(&[
                ("id", "h2".into()),
                ("date", "2026-12-01".into()),
                ("name", "阅读 20 页".into()),
                ("duration", json!(25)),
                ("done", json!(true)),
            ]),
            row(&[
                ("id", "h3".into()),
                ("date", "2026-12-02".into()),
                ("name", "核心训练".into()),
                ("duration", json!(20)),
                ("done", json!(true)),
            ]),
            row(&[
                ("id", "h4".into()),
                ("date", "2026-12-02".into()),
                ("name", "冥想放松".into()),
                ("duration", json!(15)),
                ("done", json!(true)),
            ]),
            row(&[
                ("id", "h5".into()),
                ("date", "2026-12-03".into()),
                ("name", "夜跑 3 公里".into()),
                ("duration", json!(35)),
                ("done", json!(false)),
            ]),
            row(&[
                ("id", "h6".into()),
                ("date", "2026-12-03".into()),
                ("name", "拉伸放松".into()),
                ("duration", json!(10)),
                ("done", json!(true)),
            ]),
            row(&[
                ("id", "h7".into()),
                ("date", "2026-12-04".into()),
                ("name", "力量训练".into()),
                ("duration", json!(40)),
                ("done", json!(true)),
            ]),
            row(&[
                ("id", "h8".into()),
                ("date", "2026-12-04".into()),
                ("name", "写日记".into()),
                ("duration", json!(15)),
                ("done", json!(false)),
            ]),
            row(&[
                ("id", "h9".into()),
                ("date", "2026-12-05".into()),
                ("name", "骑行通勤".into()),
                ("duration", json!(25)),
                ("done", json!(true)),
            ]),
            row(&[
                ("id", "h10".into()),
                ("date", "2026-12-05".into()),
                ("name", "阅读 30 页".into()),
                ("duration", json!(30)),
                ("done", json!(false)),
            ]),
        ],
        "wl" => vec![
            row(&[
                ("id", "w1".into()),
                ("name", "星际穿越".into()),
                ("type", "电影".into()),
                ("rating", json!(9.2)),
                ("status", "已看完".into()),
            ]),
            row(&[
                ("id", "w2".into()),
                ("name", "三体".into()),
                ("type", "书籍".into()),
                ("rating", json!(8.8)),
                ("status", "在看".into()),
            ]),
            row(&[
                ("id", "w3".into()),
                ("name", "葬送的芙莉莲".into()),
                ("type", "电视剧".into()),
                ("rating", json!(9.4)),
                ("status", "已看完".into()),
            ]),
            row(&[
                ("id", "w4".into()),
                ("name", "Rust 程序设计语言".into()),
                ("type", "书籍".into()),
                ("rating", json!(9.0)),
                ("status", "在看".into()),
            ]),
            row(&[
                ("id", "w5".into()),
                ("name", "沙丘 2".into()),
                ("type", "电影".into()),
                ("rating", json!(8.6)),
                ("status", "已看完".into()),
            ]),
            row(&[
                ("id", "w6".into()),
                ("name", "Figma 高级交互教程".into()),
                ("type", "教程".into()),
                ("rating", json!(0)),
                ("status", "想看".into()),
            ]),
            row(&[
                ("id", "w7".into()),
                ("name", "置身事内".into()),
                ("type", "书籍".into()),
                ("rating", json!(9.1)),
                ("status", "想看".into()),
            ]),
            row(&[
                ("id", "w8".into()),
                ("name", "幕府将军".into()),
                ("type", "电视剧".into()),
                ("rating", json!(8.7)),
                ("status", "在看".into()),
            ]),
            row(&[
                ("id", "w9".into()),
                ("name", "看不见的城市".into()),
                ("type", "书籍".into()),
                ("rating", json!(9.3)),
                ("status", "想看".into()),
            ]),
        ],
        "dev" => vec![
            row(&[
                ("id", "d1".into()),
                ("name", "Web-Server-01".into()),
                ("ip", "192.168.1.10".into()),
                ("status", "在线".into()),
                ("cpu", json!(23)),
                ("mem", json!(45)),
            ]),
            row(&[
                ("id", "d2".into()),
                ("name", "DB-Master".into()),
                ("ip", "192.168.1.20".into()),
                ("status", "在线".into()),
                ("cpu", json!(67)),
                ("mem", json!(78)),
            ]),
            row(&[
                ("id", "d3".into()),
                ("name", "Cache-Node".into()),
                ("ip", "192.168.1.30".into()),
                ("status", "离线".into()),
                ("cpu", json!(0)),
                ("mem", json!(0)),
            ]),
            row(&[
                ("id", "d4".into()),
                ("name", "API-Gateway".into()),
                ("ip", "192.168.1.40".into()),
                ("status", "在线".into()),
                ("cpu", json!(41)),
                ("mem", json!(52)),
            ]),
            row(&[
                ("id", "d5".into()),
                ("name", "Worker-Node".into()),
                ("ip", "192.168.1.50".into()),
                ("status", "维护中".into()),
                ("cpu", json!(8)),
                ("mem", json!(27)),
            ]),
            row(&[
                ("id", "d6".into()),
                ("name", "Storage-01".into()),
                ("ip", "192.168.1.60".into()),
                ("status", "在线".into()),
                ("cpu", json!(18)),
                ("mem", json!(63)),
            ]),
            row(&[
                ("id", "d7".into()),
                ("name", "Backup-Server".into()),
                ("ip", "192.168.1.70".into()),
                ("status", "在线".into()),
                ("cpu", json!(12)),
                ("mem", json!(38)),
            ]),
        ],
        "cfg" => vec![
            row(&[
                ("id", "c1".into()),
                ("name", "innodb_buffer_pool_size".into()),
                ("value", "128M".into()),
                ("on", json!(true)),
                (
                    "desc",
                    "MySQL · InnoDB 缓冲池大小，建议设为可用内存的 60%–70%".into(),
                ),
            ]),
            row(&[
                ("id", "c2".into()),
                ("name", "innodb_file_per_table".into()),
                ("value", "ON".into()),
                ("on", json!(true)),
                ("desc", "MySQL · 每张表使用独立的表空间文件".into()),
            ]),
            row(&[
                ("id", "c3".into()),
                ("name", "skip_name_resolve".into()),
                ("value", "OFF".into()),
                ("on", json!(false)),
                ("desc", "MySQL · 禁用 DNS 反向解析，授权需使用 IP".into()),
            ]),
            row(&[
                ("id", "c4".into()),
                ("name", "max_connections".into()),
                ("value", "151".into()),
                ("on", json!(true)),
                ("desc", "MySQL · 允许的最大并发客户端连接数".into()),
            ]),
            row(&[
                ("id", "c5".into()),
                ("name", "slow_query_log".into()),
                ("value", "OFF".into()),
                ("on", json!(false)),
                ("desc", "MySQL · 开启慢查询日志，记录超过阈值的 SQL".into()),
            ]),
            row(&[
                ("id", "c6".into()),
                ("name", "server.port".into()),
                ("value", "8080".into()),
                ("on", json!(true)),
                ("desc", "Spring Boot · 内嵌 Web 服务的监听端口".into()),
            ]),
            row(&[
                ("id", "c7".into()),
                ("name", "spring.jpa.show-sql".into()),
                ("value", "false".into()),
                ("on", json!(false)),
                (
                    "desc",
                    "Spring Boot · 在控制台打印 Hibernate 生成的 SQL".into(),
                ),
            ]),
            row(&[
                ("id", "c8".into()),
                ("name", "spring.jpa.hibernate.ddl-auto".into()),
                ("value", "none".into()),
                ("on", json!(true)),
                (
                    "desc",
                    "Spring Boot · 启动时是否自动建表或校验表结构".into(),
                ),
            ]),
            row(&[
                ("id", "c9".into()),
                ("name", "spring.datasource.hikari.maximum-pool-size".into()),
                ("value", "10".into()),
                ("on", json!(true)),
                ("desc", "Spring Boot · HikariCP 连接池最大连接数".into()),
            ]),
            row(&[
                ("id", "c10".into()),
                ("name", "-XX:MaxRAMPercentage".into()),
                ("value", "25.0".into()),
                ("on", json!(true)),
                ("desc", "JVM · 堆内存上限占容器可用内存的百分比".into()),
            ]),
        ],
        "rct" => vec![
            row(&[
                ("id", "r1".into()),
                ("name", "鸡蛋".into()),
                ("unit", "个".into()),
                ("base", json!(2)),
            ]),
            row(&[
                ("id", "r2".into()),
                ("name", "低筋面粉".into()),
                ("unit", "g".into()),
                ("base", json!(60)),
            ]),
            row(&[
                ("id", "r3".into()),
                ("name", "牛奶".into()),
                ("unit", "ml".into()),
                ("base", json!(50)),
            ]),
            row(&[
                ("id", "r4".into()),
                ("name", "可可粉".into()),
                ("unit", "g".into()),
                ("base", json!(12)),
            ]),
            row(&[
                ("id", "r5".into()),
                ("name", "细砂糖".into()),
                ("unit", "g".into()),
                ("base", json!(25)),
            ]),
            row(&[
                ("id", "r6".into()),
                ("name", "黄油".into()),
                ("unit", "g".into()),
                ("base", json!(15)),
            ]),
            row(&[
                ("id", "r7".into()),
                ("name", "泡打粉".into()),
                ("unit", "g".into()),
                ("base", json!(3)),
            ]),
            row(&[
                ("id", "r8".into()),
                ("name", "香草精".into()),
                ("unit", "ml".into()),
                ("base", json!(2)),
            ]),
        ],
        "cus" => crate::model::preset_rows("budget"),
        _ => Vec::new(),
    }
}
/// 自定义字段类型：(id, 中文名, 颜色)。
pub const CUS_TYPES: [(&str, &str, &str); 5] = [
    ("text", "字符串", "#6b21a8"),
    ("number", "浮点数", "#7e22ce"),
    ("date", "日期", "#9333ea"),
    ("bool", "布尔", "#7c3aed"),
    ("calc", "计算列", "#a21caf"),
];

pub fn cus_type_label(t: &str) -> &'static str {
    CUS_TYPES
        .iter()
        .find(|(id, ..)| *id == t)
        .map(|(_, l, _)| *l)
        .unwrap_or("字符串")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CusPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub title: &'static str,
    pub labels: Vec<(&'static str, &'static str, &'static str)>,
    pub rows: Vec<Vec<Value>>,
}

pub fn cus_presets() -> Vec<CusPreset> {
    vec![
        CusPreset {
            id: "budget",
            name: "预算管理",
            desc: "预算、支出与结余自动计算",
            title: "预算管理",
            labels: vec![
                ("项目", "text", ""),
                ("预算", "number", ""),
                ("支出", "number", ""),
                ("日期", "date", ""),
                ("已结清", "bool", ""),
                ("结余", "calc", "{预算} - {支出}"),
            ],
            rows: vec![
                vec![
                    "年度服务器续费".into(),
                    json!(8000),
                    json!(6120),
                    "2026-12-05".into(),
                    json!(true),
                ],
                vec![
                    "团队设计工具订阅".into(),
                    json!(3600),
                    json!(3600),
                    "2026-12-08".into(),
                    json!(true),
                ],
                vec![
                    "Q4 市场投放".into(),
                    json!(15000),
                    json!(12800),
                    "2026-12-12".into(),
                    json!(false),
                ],
                vec![
                    "办公设备采购".into(),
                    json!(9500),
                    json!(8760),
                    "2026-12-15".into(),
                    json!(false),
                ],
                vec![
                    "差旅与交通".into(),
                    json!(4200),
                    json!(2980),
                    "2026-12-18".into(),
                    json!(true),
                ],
                vec![
                    "培训与学习".into(),
                    json!(3000),
                    json!(1450),
                    "2026-12-20".into(),
                    json!(false),
                ],
                vec![
                    "外包开发费用".into(),
                    json!(12000),
                    json!(9600),
                    "2026-12-22".into(),
                    json!(false),
                ],
                vec![
                    "团建活动".into(),
                    json!(2500),
                    json!(1880),
                    "2026-12-23".into(),
                    json!(true),
                ],
                vec![
                    "云存储与 CDN".into(),
                    json!(5400),
                    json!(4930),
                    "2026-12-24".into(),
                    json!(false),
                ],
                vec![
                    "备用金".into(),
                    json!(2000),
                    json!(0),
                    "2026-12-28".into(),
                    json!(false),
                ],
            ],
        },
        CusPreset {
            id: "orders",
            name: "订单明细",
            desc: "单价 × 数量自动算出金额",
            title: "订单明细",
            labels: vec![
                ("商品", "text", ""),
                ("单价", "number", ""),
                ("数量", "number", ""),
                ("下单日期", "date", ""),
                ("已发货", "bool", ""),
                ("金额", "calc", "{单价} * {数量}"),
            ],
            rows: vec![
                vec![
                    "机械键盘键帽".into(),
                    json!(299),
                    json!(1),
                    "2026-12-10".into(),
                    json!(true),
                ],
                vec![
                    "4K 显示器".into(),
                    json!(1899),
                    json!(2),
                    "2026-12-11".into(),
                    json!(true),
                ],
                vec![
                    "USB-C 扩展坞".into(),
                    json!(329),
                    json!(1),
                    "2026-12-13".into(),
                    json!(false),
                ],
                vec![
                    "降噪耳机".into(),
                    json!(999),
                    json!(1),
                    "2026-12-15".into(),
                    json!(true),
                ],
                vec![
                    "人体工学椅".into(),
                    json!(1499),
                    json!(1),
                    "2026-12-17".into(),
                    json!(false),
                ],
                vec![
                    "移动固态硬盘".into(),
                    json!(699),
                    json!(2),
                    "2026-12-18".into(),
                    json!(true),
                ],
                vec![
                    "桌面理线套装".into(),
                    json!(89),
                    json!(3),
                    "2026-12-20".into(),
                    json!(false),
                ],
                vec![
                    "笔记本支架".into(),
                    json!(129),
                    json!(1),
                    "2026-12-21".into(),
                    json!(true),
                ],
            ],
        },
        CusPreset {
            id: "study",
            name: "学习计划",
            desc: "课时进度与剩余课时统计",
            title: "学习计划",
            labels: vec![
                ("课程", "text", ""),
                ("计划课时", "number", ""),
                ("已完成课时", "number", ""),
                ("截止日期", "date", ""),
                ("已达标", "bool", ""),
                ("剩余课时", "calc", "{计划课时} - {已完成课时}"),
            ],
            rows: vec![
                vec![
                    "Rust 所有权与生命周期".into(),
                    json!(12),
                    json!(8),
                    "2026-12-20".into(),
                    json!(true),
                ],
                vec![
                    "算法与数据结构".into(),
                    json!(20),
                    json!(11),
                    "2026-12-28".into(),
                    json!(false),
                ],
                vec![
                    "现代前端工程化".into(),
                    json!(10),
                    json!(10),
                    "2026-12-10".into(),
                    json!(true),
                ],
                vec![
                    "数据库系统原理".into(),
                    json!(16),
                    json!(6),
                    "2026-12-30".into(),
                    json!(false),
                ],
                vec![
                    "产品设计心理学".into(),
                    json!(8),
                    json!(3),
                    "2026-12-26".into(),
                    json!(false),
                ],
                vec![
                    "英语口语训练".into(),
                    json!(24),
                    json!(15),
                    "2026-12-31".into(),
                    json!(false),
                ],
                vec![
                    "写作与表达".into(),
                    json!(6),
                    json!(6),
                    "2026-12-12".into(),
                    json!(true),
                ],
                vec![
                    "摄影后期基础".into(),
                    json!(9),
                    json!(2),
                    "2026-12-29".into(),
                    json!(false),
                ],
            ],
        },
    ]
}

pub fn preset_columns(preset: &str) -> Vec<Column> {
    let p = cus_presets()
        .into_iter()
        .find(|p| p.id == preset)
        .unwrap_or_else(|| cus_presets().remove(0));
    p.labels
        .iter()
        .enumerate()
        .map(|(i, (label, ty, formula))| Column {
            key: format!("c{}", i + 1),
            label: (*label).to_string(),
            ty: (*ty).to_string(),
            formula: (*formula).to_string(),
        })
        .collect()
}

pub fn preset_rows(preset: &str) -> Vec<Map<String, Value>> {
    let p = cus_presets()
        .into_iter()
        .find(|p| p.id == preset)
        .unwrap_or_else(|| cus_presets().remove(0));
    p.rows
        .iter()
        .map(|vals| {
            let mut m = Map::new();
            for (i, v) in vals.iter().enumerate() {
                m.insert(format!("c{}", i + 1), v.clone());
            }
            m
        })
        .collect()
}

/// 把 Schema + 预设行转换成表格行（按列 key 填值）。
pub fn rows_from_preset(preset: &str) -> Vec<Map<String, Value>> {
    preset_rows(preset)
}

// ---------------------------------------------------------------------------
// 安全公式解析（1:1 移植参考页 ltCusTokenize / ltCusEval）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Tok {
    Num(f64),
    Str(String),
    Ref(String),
    Id(String),
    Op(String),
}

fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit()
            || (ch == '.' && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()))
        {
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == '.') {
                j += 1;
            }
            let s: String = chars[i..j].iter().collect();
            let n: f64 = s.parse().map_err(|_| "数字格式有误".to_string())?;
            if !n.is_finite() {
                return Err("数字格式有误".into());
            }
            toks.push(Tok::Num(n));
            i = j;
            continue;
        }
        if ch == '{' {
            let mut j = i + 1;
            let mut nm = String::new();
            let mut closed = false;
            while j < chars.len() {
                if chars[j] == '}' {
                    closed = true;
                    break;
                }
                nm.push(chars[j]);
                j += 1;
            }
            if !closed {
                return Err("缺少右花括号 }".into());
            }
            let nm = nm.trim().to_string();
            if nm.is_empty() {
                return Err("字段引用为空".into());
            }
            toks.push(Tok::Ref(nm));
            i = j + 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            let mut j = i + 1;
            let mut s = String::new();
            let mut closed = false;
            while j < chars.len() {
                if chars[j] == '\\' && j + 1 < chars.len() {
                    s.push(chars[j + 1]);
                    j += 2;
                    continue;
                }
                if chars[j] == ch {
                    closed = true;
                    j += 1;
                    break;
                }
                s.push(chars[j]);
                j += 1;
            }
            if !closed {
                return Err("字符串缺少结束引号".into());
            }
            toks.push(Tok::Str(s));
            i = j;
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' || ('\u{4e00}'..='\u{9fa5}').contains(&ch) {
            let mut j = i + 1;
            while j < chars.len() {
                let c = chars[j];
                if c.is_ascii_alphanumeric() || c == '_' || ('\u{4e00}'..='\u{9fa5}').contains(&c) {
                    j += 1;
                } else {
                    break;
                }
            }
            toks.push(Tok::Id(chars[i..j].iter().collect()));
            i = j;
            continue;
        }
        let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        if ["&&", "||", "==", "!=", ">=", "<="].contains(&two.as_str()) {
            toks.push(Tok::Op(two));
            i += 2;
            continue;
        }
        if "+-*/%^()<>,?:!".contains(ch) {
            toks.push(Tok::Op(ch.to_string()));
            i += 1;
            continue;
        }
        return Err(format!("无法识别的字符「{}」", ch));
    }
    Ok(toks)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Num(f64),
    Str(String),
    Bool(bool),
}

impl Val {
    pub fn num(&self) -> f64 {
        match self {
            Val::Num(n) => *n,
            Val::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Val::Str(s) => {
                if s.is_empty() {
                    0.0
                } else {
                    s.parse().unwrap_or(0.0)
                }
            }
        }
    }
    pub fn truthy(&self) -> bool {
        match self {
            Val::Num(n) => *n != 0.0,
            Val::Bool(b) => *b,
            Val::Str(s) => !s.is_empty() && s != "0",
        }
    }
    pub fn eq(&self, o: &Val) -> bool {
        match (self, o) {
            (Val::Num(a), Val::Num(b)) => a == b,
            (Val::Bool(a), Val::Bool(b)) => a == b,
            (Val::Str(a), Val::Str(b)) => a == b,
            _ => self.num() == o.num(),
        }
    }
}

struct Parser {
    toks: Vec<Tok>,
    p: usize,
    ctx: std::collections::HashMap<String, Val>,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.p)
    }
    fn is_op(&self, v: &str) -> bool {
        matches!(self.peek(), Some(Tok::Op(o)) if o == v)
    }
    fn eat_op(&mut self, v: &str) -> Result<(), String> {
        if !self.is_op(v) {
            return Err(format!("缺少「{}」", v));
        }
        self.p += 1;
        Ok(())
    }

    fn ternary(&mut self) -> Result<Val, String> {
        let c = self.or()?;
        if self.is_op("?") {
            self.p += 1;
            let a = self.ternary()?;
            self.eat_op(":")?;
            let b = self.ternary()?;
            return Ok(if c.truthy() { a } else { b });
        }
        Ok(c)
    }
    fn or(&mut self) -> Result<Val, String> {
        let mut v = self.and()?;
        while self.is_op("||") {
            self.p += 1;
            let r = self.and()?;
            v = Val::Bool(v.truthy() || r.truthy());
        }
        Ok(v)
    }
    fn and(&mut self) -> Result<Val, String> {
        let mut v = self.eq()?;
        while self.is_op("&&") {
            self.p += 1;
            let r = self.eq()?;
            v = Val::Bool(v.truthy() && r.truthy());
        }
        Ok(v)
    }
    fn eq(&mut self) -> Result<Val, String> {
        let mut v = self.cmp()?;
        while self.is_op("==") || self.is_op("!=") {
            let neg = self.is_op("!=");
            self.p += 1;
            let r = self.cmp()?;
            v = Val::Bool(if neg { !v.eq(&r) } else { v.eq(&r) });
        }
        Ok(v)
    }
    fn cmp(&mut self) -> Result<Val, String> {
        let mut v = self.add()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Op(o)) if [">", "<", ">=", "<="].contains(&o.as_str()) => o.clone(),
                _ => break,
            };
            self.p += 1;
            let r = self.add()?;
            let (a, b) = (v.num(), r.num());
            v = Val::Bool(match op.as_str() {
                ">" => a > b,
                "<" => a < b,
                ">=" => a >= b,
                _ => a <= b,
            });
        }
        Ok(v)
    }
    fn add(&mut self) -> Result<Val, String> {
        let mut v = self.mul()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Op(o)) if o == "+" || o == "-" => o.clone(),
                _ => break,
            };
            self.p += 1;
            let r = self.mul()?;
            let n = if op == "+" {
                v.num() + r.num()
            } else {
                v.num() - r.num()
            };
            v = Val::Num(n);
        }
        Ok(v)
    }
    fn mul(&mut self) -> Result<Val, String> {
        let mut v = self.unary()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Op(o)) if ["*", "/", "%"].contains(&o.as_str()) => o.clone(),
                _ => break,
            };
            self.p += 1;
            let r = self.unary()?;
            let n = match op.as_str() {
                "*" => v.num() * r.num(),
                "/" => v.num() / r.num(),
                _ => v.num() % r.num(),
            };
            v = Val::Num(n);
        }
        Ok(v)
    }
    fn unary(&mut self) -> Result<Val, String> {
        if self.is_op("-") {
            self.p += 1;
            return Ok(Val::Num(-self.unary()?.num()));
        }
        if self.is_op("+") {
            self.p += 1;
            return Ok(Val::Num(self.unary()?.num()));
        }
        if self.is_op("!") {
            self.p += 1;
            return Ok(Val::Bool(!self.unary()?.truthy()));
        }
        self.pow()
    }
    fn pow(&mut self) -> Result<Val, String> {
        let b = self.primary()?;
        if self.is_op("^") {
            self.p += 1;
            return Ok(Val::Num(b.num().powf(self.unary()?.num())));
        }
        Ok(b)
    }
    fn args(&mut self) -> Result<Vec<Val>, String> {
        let mut args = Vec::new();
        if self.is_op(")") {
            return Ok(args);
        }
        loop {
            args.push(self.ternary()?);
            if self.is_op(",") {
                self.p += 1;
                continue;
            }
            break;
        }
        Ok(args)
    }
    fn primary(&mut self) -> Result<Val, String> {
        let tk = self.toks.get(self.p).cloned().ok_or("公式不完整")?;
        self.p += 1;
        match tk {
            Tok::Num(n) => Ok(Val::Num(n)),
            Tok::Str(s) => Ok(Val::Str(s)),
            Tok::Ref(nm) => self
                .ctx
                .get(&nm)
                .cloned()
                .ok_or_else(|| format!("找不到字段「{}」", nm)),
            Tok::Id(id) => {
                let fname = id.to_uppercase();
                if self.is_op("(") {
                    self.p += 1;
                    let args = self.args()?;
                    if !self.is_op(")") {
                        return Err(format!("函数 {} 缺少右括号", id));
                    }
                    self.p += 1;
                    let n: Vec<f64> = args.iter().map(|a| a.num()).collect();
                    let res = match fname.as_str() {
                        "ROUND" => {
                            let d = n.get(1).copied().unwrap_or(0.0).round().clamp(0.0, 6.0);
                            let f = 10f64.powf(d);
                            (n[0] * f).round() / f
                        }
                        "ABS" => n[0].abs(),
                        "FLOOR" => n[0].floor(),
                        "CEIL" | "CEILING" => n[0].ceil(),
                        "SQRT" => n[0].sqrt(),
                        "MIN" => n.iter().copied().fold(f64::INFINITY, f64::min),
                        "MAX" => n.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                        "POW" => n[0].powf(n.get(1).copied().unwrap_or(1.0)),
                        "IF" => {
                            return Ok(if args[0].truthy() {
                                args.get(1).cloned().unwrap_or(Val::Num(0.0))
                            } else {
                                args.get(2).cloned().unwrap_or(Val::Num(0.0))
                            });
                        }
                        "DAYS" => {
                            let a = parse_date(if let Some(Val::Str(s)) = args.get(0) {
                                s
                            } else {
                                ""
                            });
                            let b = parse_date(if let Some(Val::Str(s)) = args.get(1) {
                                s
                            } else {
                                ""
                            });
                            match (a, b) {
                                (Some(a), Some(b)) => (a - b) as f64,
                                _ => 0.0,
                            }
                        }
                        _ => return Err(format!("不支持的函数 {}", id)),
                    };
                    return Ok(Val::Num(res));
                }
                match fname.as_str() {
                    "TRUE" => Ok(Val::Bool(true)),
                    "FALSE" => Ok(Val::Bool(false)),
                    "PI" => Ok(Val::Num(std::f64::consts::PI)),
                    _ => Err(format!("未知标识「{}」", id)),
                }
            }
            Tok::Op(op) if op == "(" => {
                let v = self.ternary()?;
                if !self.is_op(")") {
                    return Err("缺少右括号 )".into());
                }
                self.p += 1;
                Ok(v)
            }
            Tok::Op(op) => Err(format!("无法解析「{}」", op)),
        }
    }
}

fn parse_date(s: &str) -> Option<i64> {
    // YYYY-MM-DD → 自 1970-01-01 起的天数（Howard Hinnant 算法）
    let d: Vec<i64> = s.trim().split('-').filter_map(|p| p.parse().ok()).collect();
    if d.len() < 3 {
        return None;
    }
    let (mut y, m, day) = (d[0], d[1], d[2]);
    y -= if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

pub fn eval_formula(
    src: &str,
    ctx: &std::collections::HashMap<String, Val>,
) -> Result<Val, String> {
    let toks = tokenize(src)?;
    let mut p = Parser {
        toks,
        p: 0,
        ctx: ctx.clone(),
    };
    let v = p.ternary()?;
    if p.p < p.toks.len() {
        return Err("公式存在多余内容".into());
    }
    Ok(v)
}

pub fn calc_values(
    cols: &[Column],
    raw: &Map<String, Value>,
) -> std::collections::HashMap<String, Result<Val, String>> {
    use std::collections::HashMap;
    fn get(
        key: &str,
        cols: &[Column],
        raw: &Map<String, Value>,
        cache: &mut HashMap<String, Result<Val, String>>,
        busy: &mut Vec<String>,
    ) -> Result<Val, String> {
        if let Some(v) = cache.get(key) {
            return v.clone();
        }
        if busy.iter().any(|k| k == key) {
            return Err("计算列存在循环引用".into());
        }
        busy.push(key.to_string());
        let mut ctx: HashMap<String, Val> = HashMap::new();
        for c in cols {
            if c.ty == "calc" {
                continue;
            }
            let v = raw.get(&c.key).cloned().unwrap_or(Value::Null);
            let val = match c.ty.as_str() {
                "number" => Val::Num(
                    v.as_f64()
                        .unwrap_or_else(|| v.as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0)),
                ),
                "bool" => Val::Bool(v.as_bool().unwrap_or(false)),
                "date" | "text" => Val::Str(v.as_str().map(|s| s.to_string()).unwrap_or_default()),
                _ => Val::Str(String::new()),
            };
            ctx.insert(c.label.clone(), val.clone());
            ctx.insert(c.key.clone(), val);
        }
        for c in cols {
            if c.ty == "calc" && c.key != key {
                if let Ok(v) = get(&c.key, cols, raw, cache, busy) {
                    ctx.insert(c.label.clone(), v.clone());
                    ctx.insert(c.key.clone(), v);
                }
            }
        }
        let formula = cols
            .iter()
            .find(|c| c.key == key)
            .map(|c| c.formula.clone())
            .unwrap_or_default();
        let res = eval_formula(&formula, &ctx);
        busy.pop();
        cache.insert(key.to_string(), res.clone());
        res
    }
    let mut cache = HashMap::new();
    let mut out = HashMap::new();
    for c in cols {
        if c.ty != "calc" {
            continue;
        }
        let mut busy = Vec::new();
        let mut tmp = HashMap::new();
        let v = get(&c.key, cols, raw, &mut tmp, &mut busy);
        for (k, val) in tmp {
            cache.entry(k).or_insert(val);
        }
        out.insert(c.key.clone(), v);
    }
    out
}

pub fn validate_schema(title: &str, cols: &[Column]) -> Vec<String> {
    let mut errs = Vec::new();
    if title.trim().is_empty() {
        errs.push("请填写表格标题".to_string());
    }
    if cols.is_empty() {
        errs.push("至少需要一个字段".to_string());
    }
    let labels: Vec<&str> = cols.iter().map(|c| c.label.trim()).collect();
    if labels.iter().any(|l| l.is_empty()) {
        errs.push("字段名不能为空".to_string());
    }
    let mut seen = std::collections::HashSet::new();
    let mut dups = Vec::new();
    for l in &labels {
        if !l.is_empty() && !seen.insert(*l) {
            dups.push(*l);
        }
    }
    if !dups.is_empty() {
        errs.push(format!("字段名重复：「{}」", dups.join("」「")));
    }
    if !cols.iter().any(|c| c.ty != "calc") {
        errs.push("至少保留一个可输入字段（字符串 / 浮点数 / 日期 / 布尔）".to_string());
    }
    for c in cols {
        if c.ty == "calc" && c.formula.trim().is_empty() {
            errs.push(format!(
                "计算列「{}」需要填写公式",
                if c.label.is_empty() {
                    "未命名"
                } else {
                    &c.label
                }
            ));
        }
    }
    if !errs.is_empty() {
        return errs;
    }
    let calc_cols: Vec<&Column> = cols.iter().filter(|c| c.ty == "calc").collect();
    if !calc_cols.is_empty() {
        let mut dummy = Map::new();
        for c in cols {
            match c.ty.as_str() {
                "number" => {
                    dummy.insert(c.key.clone(), json!(1));
                }
                "date" => {
                    dummy.insert(c.key.clone(), json!("2026-01-01"));
                }
                "bool" => {
                    dummy.insert(c.key.clone(), json!(true));
                }
                "text" => {
                    dummy.insert(c.key.clone(), json!("a"));
                }
                _ => {}
            }
        }
        let out = calc_values(cols, &dummy);
        for c in calc_cols {
            match out.get(&c.key) {
                Some(Err(e)) => errs.push(format!("计算列「{}」：{}", c.label, e)),
                Some(Ok(Val::Num(n))) if !n.is_finite() => {
                    errs.push(format!("计算列「{}」：结果不是有效数字", c.label));
                }
                _ => {}
            }
        }
    }
    errs.sort();
    errs.dedup();
    errs
}

// ---------------------------------------------------------------------------
// 数字格式化（1:1 移植参考页）
// ---------------------------------------------------------------------------

pub fn fmt_money(n: f64) -> String {
    let s = format!("{:.2}", n.abs());
    let (int_part, frac) = s.split_once('.').unwrap_or((&s, "00"));
    let mut out = String::new();
    let bytes = int_part.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*b as char);
    }
    let sign = if n < 0.0 { "-" } else { "" };
    format!("{}{}.{}", sign, out, frac)
}

pub fn fmt_short_money(n: f64) -> String {
    let r = (n * 10.0).round() / 10.0;
    if (r.fract()).abs() < 1e-9 {
        fmt_money(r).trim_end_matches(".00").to_string()
    } else {
        format!("{:.1}", r)
    }
}

pub fn fmt_num(n: f64) -> String {
    let v = (n * 10.0).round() / 10.0;
    if (v.fract()).abs() < 1e-9 {
        format!("{}", v as i64)
    } else {
        format!("{:.1}", v)
    }
}

pub fn moneyish(label: &str) -> bool {
    label
        .chars()
        .any(|c| "价额费预算支出成本收入结余金额余额单价总价工资花费".contains(c))
}

pub fn cus_fmt_num(n: f64, label: &str) -> String {
    if !n.is_finite() {
        return "—".into();
    }
    let rounded = (n * 100.0).round() / 100.0;
    let s = if (rounded.fract()).abs() < 1e-9 {
        fmt_money(rounded).trim_end_matches(".00").to_string()
    } else {
        let two = fmt_money(rounded);
        two.trim_end_matches('0').to_string()
    };
    if moneyish(label) {
        format!("¥{}", s)
    } else {
        s
    }
}

pub fn cus_compact(n: f64, label: &str) -> String {
    let abs = n.abs();
    let sign = if n < 0.0 { "-" } else { "" };
    let pre = if moneyish(label) { "¥" } else { "" };
    if abs >= 100_000_000.0 {
        format!("{}{}{:.1}亿", pre, sign, abs / 100_000_000.0)
    } else if abs >= 10_000.0 {
        let d = if abs >= 100_000.0 { 0 } else { 1 };
        format!("{}{}{:.prec$}万", pre, sign, abs / 10_000.0, prec = d)
    } else {
        cus_fmt_num(n, label)
    }
}

pub fn cus_format_value(col: &Column, v: Option<&Result<Val, String>>) -> String {
    match v {
        Some(Err(_)) | None => "—".into(),
        Some(Ok(val)) => match col.ty.as_str() {
            "bool" => {
                if val.truthy() {
                    "是".into()
                } else {
                    "否".into()
                }
            }
            "calc" | "number" => match val {
                Val::Bool(b) => {
                    if *b {
                        "是".into()
                    } else {
                        "否".into()
                    }
                }
                _ => cus_fmt_num(val.num(), &col.label),
            },
            "date" => match val {
                Val::Str(s) if !s.is_empty() => s.clone(),
                Val::Str(_) => "—".into(),
                _ => val.num().to_string(),
            },
            _ => match val {
                Val::Str(s) => {
                    if s.is_empty() {
                        "—".into()
                    } else {
                        s.clone()
                    }
                }
                Val::Num(n) => fmt_num(*n),
                Val::Bool(b) => {
                    if *b {
                        "是".into()
                    } else {
                        "否".into()
                    }
                }
            },
        },
    }
}

pub fn cfg_kind(v: &Value) -> &'static str {
    let s = match v {
        Value::String(s) => s.trim().to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    let low = s.to_lowercase();
    if ["true", "false", "on", "off", "yes", "no"].contains(&low.as_str()) {
        return "bool";
    }
    let num = low.split_whitespace().next().unwrap_or("");
    let unit = low.split_whitespace().nth(1).unwrap_or("");
    let units = [
        "", "ms", "s", "m", "h", "d", "%", "b", "kb", "mb", "gb", "tb", "k", "w", "px", "em",
        "rem", "g", "ml", "mb",
    ];
    if !num.is_empty()
        && num
            .chars()
            .enumerate()
            .all(|(i, c)| c.is_ascii_digit() || (c == '-' && i == 0) || c == '.')
        && units.contains(&unit)
    {
        return "num";
    }
    "text"
}
