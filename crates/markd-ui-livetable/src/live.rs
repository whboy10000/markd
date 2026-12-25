//! 动态数据块的底层模型与 Markdown 存储管线。
//!
//! 落盘形态遵循《动态数据块设计方案》：
//!
//! ```markdown
//! | 任务名称 | 项目 | 状态 | 优先级 | 截止日期 | 预估工时 | 负责人 |
//! | :--- | :--- | :---: | :---: | :---: | ---: | :--- |
//! | 重构编辑器工具栏图标 | Markd 桌面端 | 进行中 | 高 | 2026-12-24 | 8 | 林墨 |
//! ^ live-table template=task source=inline refresh=manual
//! ```
//!
//! - 表格是标准 GFM 表格，第三方阅读器可以当普通表格显示；
//! - `^ live-table ...` 必须紧贴表格最后一行（中间无空行），承载块级元数据；
//! - 单元格以 `=` 开头是公式（字面量 `=` 写成 `\=`），支持 `B2`、`B2:C5`、
//!   `SUM/AVG/MIN/MAX/COUNT/IF` 以及 `SUM(hours)` 字段聚合；
//! - 行主键 `id` 只存在于模型层，不写进 Markdown 表格污染阅读。
//!
//! UI 侧仍使用轻量的 [`TableSpec`] 视图模型；两边通过 [`LiveTableBlock::to_spec`]
//! 与 [`LiveTableBlock::from_spec`] 转换，渲染层不需要感知底层存储形态。

use crate::model::{Column, TableSpec};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

const TEMPLATE_VERSION: &str = "1.0";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "options", rename_all = "snake_case")]
pub enum FieldType {
    Text,
    Number,
    Date,
    Boolean,
    Enum(Vec<String>),
}

impl FieldType {
    pub fn legacy_name(&self) -> &'static str {
        match self {
            FieldType::Text | FieldType::Enum(_) => "text",
            FieldType::Number => "number",
            FieldType::Date => "date",
            FieldType::Boolean => "bool",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldSchema {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub ty: FieldType,
    #[serde(default)]
    pub readonly: bool,
    /// 仅自定义模板的计算列使用：同一列各行共用的公式文本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    /// 模板之外追加的扩展字段（随表头列一起读写）。
    #[serde(default, skip_serializing_if = "is_false")]
    pub extra: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

impl FieldSchema {
    pub fn new(key: &str, label: &str, ty: FieldType) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            ty,
            readonly: false,
            formula: None,
            extra: false,
        }
    }

    pub fn readonly(mut self) -> Self {
        self.readonly = true;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TemplateRef {
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub params: BTreeMap<String, f32>,
}

fn default_version() -> String {
    TEMPLATE_VERSION.into()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BlockMeta {
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default = "default_refresh")]
    pub refresh: String,
    #[serde(default)]
    pub title: String,
    /// `^` 行里的其他可读键（例如 servings=3），按原样保留。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
}

fn default_source() -> String {
    "inline".into()
}

fn default_refresh() -> String {
    "manual".into()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortOrder {
    Asc,
    Desc,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortSpec {
    pub key: String,
    pub order: SortOrder,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartConfig {
    pub enabled: bool,
    #[serde(rename = "type")]
    pub chart_type: String,
    pub x: String,
    pub y: String,
}

impl Default for ChartConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            chart_type: "bar".into(),
            x: String::new(),
            y: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TableViewConfig {
    #[serde(default)]
    pub sort: Vec<SortSpec>,
    #[serde(default)]
    pub filter: Option<String>,
    #[serde(default)]
    pub chart: ChartConfig,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComputedField {
    pub key: String,
    #[serde(default)]
    pub label: String,
    pub formula: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiveTableRow {
    pub id: String,
    #[serde(flatten)]
    pub values: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiveTableBlock {
    pub block_id: String,
    pub kind: String,
    pub template: TemplateRef,
    #[serde(default)]
    pub meta: BlockMeta,
    pub schema: Vec<FieldSchema>,
    #[serde(default)]
    pub view: TableViewConfig,
    #[serde(default)]
    pub computed: Vec<ComputedField>,
    pub rows: Vec<LiveTableRow>,
}

/// `^` 元数据行的判定口径：`^` 后紧跟 `live-table` 标记。
pub fn is_live_table_meta(line: &str) -> bool {
    let t = line.trim_start();
    let Some(rest) = t.strip_prefix('^') else {
        return false;
    };
    let rest = rest.trim_start();
    if let Some(after) = rest.strip_prefix("live-table") {
        after.is_empty() || after.starts_with(char::is_whitespace)
    } else {
        false
    }
}

// ---------------------------------------------------------------------------
// 模板默认 Schema / 视图 / 聚合声明
// ---------------------------------------------------------------------------

pub fn template_schema(name: &str) -> Vec<FieldSchema> {
    let id = FieldSchema::new("id", "ID", FieldType::Text).readonly();
    match name {
        "task" => vec![
            id,
            FieldSchema::new("name", "任务名称", FieldType::Text),
            FieldSchema::new("project", "项目", FieldType::Text),
            FieldSchema::new(
                "status",
                "状态",
                FieldType::Enum(vec!["待办".into(), "进行中".into(), "已完成".into()]),
            ),
            FieldSchema::new(
                "priority",
                "优先级",
                FieldType::Enum(vec!["低".into(), "中".into(), "高".into()]),
            ),
            FieldSchema::new("due", "截止日期", FieldType::Date),
            FieldSchema::new("hours", "预估工时", FieldType::Number),
            FieldSchema::new("user", "负责人", FieldType::Text),
        ],
        "fin" => vec![
            id,
            FieldSchema::new("date", "日期", FieldType::Date),
            FieldSchema::new("category", "分类", FieldType::Text),
            FieldSchema::new("note", "备注", FieldType::Text),
            FieldSchema::new("amount", "金额", FieldType::Number),
        ],
        "fit" => vec![
            id,
            FieldSchema::new("name", "打卡项", FieldType::Text),
            FieldSchema::new("date", "日期", FieldType::Date),
            FieldSchema::new("duration", "时长", FieldType::Number),
            FieldSchema::new("done", "状态", FieldType::Boolean),
        ],
        "wl" => vec![
            id,
            FieldSchema::new("name", "名称", FieldType::Text),
            FieldSchema::new(
                "type",
                "类型",
                FieldType::Enum(vec![
                    "电影".into(),
                    "电视剧".into(),
                    "书籍".into(),
                    "教程".into(),
                ]),
            ),
            FieldSchema::new("rating", "评分", FieldType::Number),
            FieldSchema::new(
                "status",
                "状态",
                FieldType::Enum(vec!["想看".into(), "在看".into(), "已看完".into()]),
            ),
        ],
        "dev" => vec![
            id,
            FieldSchema::new("name", "设备", FieldType::Text),
            FieldSchema::new("ip", "IP", FieldType::Text),
            FieldSchema::new(
                "status",
                "状态",
                FieldType::Enum(vec!["在线".into(), "维护中".into(), "离线".into()]),
            ),
            FieldSchema::new("cpu", "CPU", FieldType::Number),
            FieldSchema::new("mem", "内存", FieldType::Number),
        ],
        "cfg" => vec![
            id,
            FieldSchema::new("name", "配置项", FieldType::Text),
            FieldSchema::new("desc", "说明", FieldType::Text),
            FieldSchema::new("value", "默认值", FieldType::Text),
            FieldSchema::new("on", "默认开启", FieldType::Boolean),
        ],
        "rct" => vec![
            id,
            FieldSchema::new("name", "食材", FieldType::Text),
            FieldSchema::new("unit", "单位", FieldType::Text),
            FieldSchema::new("base", "基础用量", FieldType::Number),
        ],
        _ => vec![id],
    }
}

pub fn default_view(name: &str) -> TableViewConfig {
    let mut v = TableViewConfig::default();
    match name {
        "task" => {
            v.sort.push(SortSpec {
                key: "due".into(),
                order: SortOrder::Asc,
            });
            v.chart = ChartConfig {
                enabled: false,
                chart_type: "bar".into(),
                x: "user".into(),
                y: "hours".into(),
            };
        }
        "fin" => {
            v.chart = ChartConfig {
                enabled: false,
                chart_type: "bar".into(),
                x: "category".into(),
                y: "amount".into(),
            };
        }
        "dev" => {
            v.chart = ChartConfig {
                enabled: false,
                chart_type: "bar".into(),
                x: "name".into(),
                y: "cpu".into(),
            };
        }
        "wl" => {
            v.chart = ChartConfig {
                enabled: false,
                chart_type: "bar".into(),
                x: "type".into(),
                y: "rating".into(),
            };
        }
        _ => {}
    }
    v
}

pub fn default_computed(name: &str) -> Vec<ComputedField> {
    match name {
        "task" => vec![
            ComputedField {
                key: "total_hours".into(),
                label: "总工时".into(),
                formula: "SUM(hours)".into(),
            },
            ComputedField {
                key: "avg_hours".into(),
                label: "平均工时".into(),
                formula: "AVG(hours)".into(),
            },
        ],
        "fin" => vec![ComputedField {
            key: "total_amount".into(),
            label: "总金额".into(),
            formula: "SUM(amount)".into(),
        }],
        "fit" => vec![ComputedField {
            key: "total_duration".into(),
            label: "总时长".into(),
            formula: "SUM(duration)".into(),
        }],
        "wl" => vec![ComputedField {
            key: "avg_rating".into(),
            label: "平均评分".into(),
            formula: "AVG(rating)".into(),
        }],
        "dev" => vec![
            ComputedField {
                key: "avg_cpu".into(),
                label: "平均 CPU".into(),
                formula: "AVG(cpu)".into(),
            },
            ComputedField {
                key: "avg_mem".into(),
                label: "平均内存".into(),
                formula: "AVG(mem)".into(),
            },
        ],
        "cfg" => vec![ComputedField {
            key: "total_items".into(),
            label: "配置项总数".into(),
            formula: "COUNT(name)".into(),
        }],
        "rct" => vec![ComputedField {
            key: "total_base".into(),
            label: "基础用量合计".into(),
            formula: "SUM(base)".into(),
        }],
        _ => Vec::new(),
    }
}

fn id_prefix(name: &str) -> &'static str {
    match name {
        "task" => "t",
        "fin" => "f",
        "fit" => "h",
        "wl" => "w",
        "dev" => "d",
        "cfg" => "c",
        "rct" => "r",
        _ => "r",
    }
}

fn visible_fields(schema: &[FieldSchema]) -> Vec<&FieldSchema> {
    schema
        .iter()
        .filter(|f| !(f.key == "id" && f.readonly))
        .collect()
}

fn stable_block_id(template: &str, rows: &[LiveTableRow]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in template.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    for r in rows {
        for b in r.id.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    }
    format!("lt-{template}-{:08x}", (h as u32) & 0xffff_ffff)
}

impl LiveTableBlock {
    // -----------------------------------------------------------------------
    // 模型 → 视图（TableSpec）
    // -----------------------------------------------------------------------

    pub fn from_spec(spec: &TableSpec) -> Self {
        let name = if spec.template.trim().is_empty() {
            "task".to_string()
        } else {
            spec.template.clone()
        };
        let schema = if name == "cus" {
            let mut s = vec![FieldSchema::new("id", "ID", FieldType::Text).readonly()];
            for c in &spec.columns {
                let formula = if c.ty == "calc" && !c.formula.trim().is_empty() {
                    Some(c.formula.trim().to_string())
                } else {
                    None
                };
                let ty = match c.ty.as_str() {
                    "number" | "calc" => FieldType::Number,
                    "date" => FieldType::Date,
                    "bool" => FieldType::Boolean,
                    _ => FieldType::Text,
                };
                let mut f = FieldSchema::new(&c.key, &c.label, ty);
                f.formula = formula;
                s.push(f);
            }
            s
        } else {
            let mut base = template_schema(&name);
            for ef in &spec.extra_fields {
                let ty = match ef.ty.as_str() {
                    "number" | "calc" => FieldType::Number,
                    "date" => FieldType::Date,
                    "bool" => FieldType::Boolean,
                    _ => FieldType::Text,
                };
                let mut f = FieldSchema::new(&ef.key, &ef.label, ty);
                f.extra = true;
                base.push(f);
            }
            base
        };
        let visible = visible_fields(&schema);
        let mut params = BTreeMap::new();
        params.insert("servings".into(), spec.servings);
        let mut extra = BTreeMap::new();
        extra.insert("servings".into(), fmt_plain_num(spec.servings as f64));
        let meta = BlockMeta {
            source: "inline".into(),
            refresh: "manual".into(),
            title: spec.title.trim().to_string(),
            extra,
        };
        let mut used_ids: HashMap<String, usize> = HashMap::new();
        let mut rows = Vec::with_capacity(spec.rows.len());
        let prefix = id_prefix(&name);
        for (ri, raw) in spec.rows.iter().enumerate() {
            let mut id = raw
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("{prefix}{}", ri + 1));
            if let Some(n) = used_ids.get_mut(&id) {
                *n += 1;
                id = format!("{id}-{}", *n);
            } else {
                used_ids.insert(id.clone(), 1);
            }
            let mut values = Map::new();
            for f in &visible {
                let fk = format!("{id}:{}", f.key);
                let override_formula = spec.cell_formulas.get(&fk).or_else(|| f.formula.as_ref());
                if let Some(formula) = override_formula
                    && (f.formula.is_some() || spec.cell_formulas.contains_key(&fk))
                {
                    let body = formula.trim().trim_start_matches('=').trim();
                    values.insert(f.key.clone(), Value::String(format!("={body}")));
                    continue;
                }
                let v = raw
                    .get(&f.key)
                    .cloned()
                    .unwrap_or_else(|| empty_value(&f.ty));
                // 自定义模板的 calc 列即使行里没有值，也写成公式占位。
                if f.formula.is_some() && v.is_null() {
                    let body = f.formula.as_deref().unwrap_or("").trim();
                    values.insert(f.key.clone(), Value::String(format!("={body}")));
                } else {
                    values.insert(f.key.clone(), v);
                }
            }
            rows.push(LiveTableRow { id, values });
        }
        let block_id = stable_block_id(&name, &rows);
        Self {
            block_id,
            kind: "live_table".into(),
            template: TemplateRef {
                name: name.clone(),
                version: TEMPLATE_VERSION.into(),
                params,
            },
            meta,
            schema,
            view: default_view(&name),
            computed: default_computed(&name),
            rows,
        }
    }

    pub fn to_spec(&self) -> TableSpec {
        let visible = visible_fields(&self.schema);
        let mut spec = TableSpec {
            template: self.template.name.clone(),
            title: self.meta.title.clone(),
            servings: *self.template.params.get("servings").unwrap_or(&2.0),
            columns: Vec::new(),
            extra_fields: Vec::new(),
            rows: Vec::new(),
            cell_formulas: BTreeMap::new(),
        };
        for f in &visible {
            if !f.extra {
                continue;
            }
            let default = self
                .rows
                .first()
                .and_then(|r| r.values.get(&f.key))
                .cloned()
                .unwrap_or_else(|| empty_value(&f.ty));
            spec.extra_fields.push(crate::model::ExtraField {
                key: f.key.clone(),
                label: f.label.clone(),
                ty: f.ty.legacy_name().to_string(),
                default,
            });
        }
        if self.template.name == "cus" {
            spec.columns = visible
                .iter()
                .map(|f| {
                    let ty = if f.formula.is_some() {
                        "calc"
                    } else {
                        f.ty.legacy_name()
                    };
                    Column {
                        key: f.key.clone(),
                        label: f.label.clone(),
                        ty: ty.into(),
                        formula: f.formula.clone().unwrap_or_default(),
                    }
                })
                .collect();
        }
        for (ri, row) in self.rows.iter().enumerate() {
            let mut vals = Map::new();
            for (k, v) in &row.values {
                vals.insert(k.clone(), v.clone());
            }
            vals.insert("id".into(), Value::String(row.id.clone()));
            for (ci, f) in visible.iter().enumerate() {
                let key = &f.key;
                let raw = row.values.get(key);
                let is_formula = raw.is_some_and(|v| {
                    v.as_str().is_some_and(|s| s.starts_with('=')) || f.formula.is_some()
                });
                let has_explicit_formula = raw
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| s.starts_with('='))
                    || f.formula.is_some();
                if has_explicit_formula {
                    let formula_text = match raw.and_then(|v| v.as_str()) {
                        Some(s) if s.starts_with('=') => {
                            s.trim_start_matches('=').trim().to_string()
                        }
                        _ => f.formula.clone().unwrap_or_default(),
                    };
                    if !formula_text.is_empty() {
                        spec.cell_formulas
                            .insert(format!("{}:{}", row.id, key), formula_text.clone());
                    }
                    match eval_cell(self, ri, ci) {
                        Ok(FVal::Num(n)) => {
                            vals.insert(key.clone(), number_value(n));
                        }
                        Ok(FVal::Str(s)) => {
                            vals.insert(key.clone(), Value::String(s));
                        }
                        Ok(FVal::Bool(b)) => {
                            vals.insert(key.clone(), Value::Bool(b));
                        }
                        _ => {
                            vals.insert(key.clone(), Value::Null);
                        }
                    }
                } else if is_formula {
                    vals.insert(key.clone(), Value::Null);
                }
            }
            // 自定义模板的计算列：即使单元格没有显式公式，也按列公式求值。
            if self.template.name == "cus" {
                for (ci, f) in visible.iter().enumerate() {
                    if f.formula.is_some() {
                        match eval_cell(self, ri, ci) {
                            Ok(FVal::Num(n)) => {
                                vals.insert(f.key.clone(), number_value(n));
                            }
                            Ok(FVal::Str(s)) => {
                                vals.insert(f.key.clone(), Value::String(s));
                            }
                            Ok(FVal::Bool(b)) => {
                                vals.insert(f.key.clone(), Value::Bool(b));
                            }
                            _ => {}
                        }
                    }
                }
            }
            spec.rows.push(vals);
        }
        spec
    }

    // -----------------------------------------------------------------------
    // 源码 → 模型
    // -----------------------------------------------------------------------

    pub fn from_markdown(src: &str) -> Option<Self> {
        let trimmed = src.trim();
        if trimmed.is_empty() {
            return None;
        }
        // 旧版 JSON 围栏：兼容读入并立刻升级为可读模型。
        if trimmed.starts_with("```") {
            let body = trimmed
                .lines()
                .skip(1)
                .take_while(|l| !l.trim_start().starts_with("```"))
                .collect::<Vec<_>>()
                .join("\n");
            let spec = TableSpec::from_json(&body)?;
            return Some(Self::from_spec(&spec));
        }
        let lines: Vec<&str> = trimmed.lines().collect();
        let (table_lines, meta_line) = if lines.last().is_some_and(|l| is_live_table_meta(l)) {
            (&lines[..lines.len() - 1], Some(*lines.last().unwrap()))
        } else {
            (&lines[..], None)
        };
        let meta = parse_meta_line(meta_line.unwrap_or(""));
        if meta_line.is_none() && meta.is_empty() {
            // 没有 `^ live-table` 行就不是活表（按普通表格处理）。
            return None;
        }
        let table_lines: Vec<&str> = table_lines
            .iter()
            .copied()
            .filter(|l| !l.trim().is_empty() || false)
            .collect();
        if table_lines.len() < 2 {
            return None;
        }
        let headers = split_md_cells(table_lines[0]);
        if headers.is_empty() {
            return None;
        }
        let template_name = meta
            .get("template")
            .cloned()
            .or_else(|| guess_template(&headers))
            .unwrap_or_else(|| "cus".into());
        // 只有真的存在 `^ live-table` 行才按活表接管；防止误吞普通表格。
        if meta_line.is_none() {
            return None;
        }
        let data_lines = &table_lines[2..];
        let mut schema = template_schema(&template_name);
        if template_name == "cus" || schema.len() <= 1 {
            schema = build_custom_schema(&headers, data_lines);
        } else {
            schema = map_headers_to_schema(&template_name, schema, &headers, data_lines);
        }
        let visible = visible_fields(&schema);
        let prefix = id_prefix(&template_name);
        let mut rows = Vec::new();
        for (ri, line) in data_lines.iter().enumerate() {
            let cells = split_md_cells(line);
            let mut values = Map::new();
            for (ci, f) in visible.iter().enumerate() {
                let raw = cells.get(ci).map(|s| s.trim()).unwrap_or("");
                let raw = unescape_cell(raw);
                if raw.is_empty() {
                    values.insert(f.key.clone(), empty_value(&f.ty));
                } else if let Some(formula) = raw.strip_prefix('=') {
                    values.insert(f.key.clone(), Value::String(format!("={formula}")));
                } else if raw.starts_with("\\=") {
                    values.insert(
                        f.key.clone(),
                        Value::String(raw.trim_start_matches('\\').to_string()),
                    );
                } else {
                    values.insert(f.key.clone(), parse_typed_cell(&raw, &f.ty));
                }
            }
            rows.push(LiveTableRow {
                id: format!("{prefix}{}", ri + 1),
                values,
            });
        }
        // 自定义列若整列都是同一公式，恢复为 calc 列并清掉行级公式字段。
        if template_name == "cus" {
            for f in &mut schema {
                if f.key == "id" {
                    continue;
                }
                let formulas: Vec<&str> = rows
                    .iter()
                    .filter_map(|r| {
                        r.values
                            .get(&f.key)
                            .and_then(|v| v.as_str())
                            .filter(|s| s.starts_with('='))
                    })
                    .collect();
                if !formulas.is_empty()
                    && formulas.len() == rows.len().max(1)
                    && formulas.iter().all(|s| *s == formulas[0])
                {
                    let formula = formulas[0].trim_start_matches('=').trim().to_string();
                    f.ty = FieldType::Number;
                    f.formula = Some(formula);
                }
            }
        }
        let params = {
            let mut p = BTreeMap::new();
            p.insert("servings".into(), 2.0);
            p
        };
        let template_params = parse_params(&meta);
        let mut params = params;
        for (k, v) in template_params {
            params.insert(k, v);
        }
        let meta_obj = BlockMeta {
            source: meta.get("source").cloned().unwrap_or_else(default_source),
            refresh: meta.get("refresh").cloned().unwrap_or_else(default_refresh),
            title: meta.get("title").cloned().unwrap_or_default(),
            extra: meta
                .iter()
                .filter(|(k, _)| {
                    !matches!(
                        k.as_str(),
                        "live-table" | "template" | "source" | "refresh" | "title" | "servings"
                    )
                })
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        };
        let block_id = stable_block_id(&template_name, &rows);
        Some(Self {
            block_id,
            kind: "live_table".into(),
            template: TemplateRef {
                name: template_name.clone(),
                version: TEMPLATE_VERSION.into(),
                params,
            },
            meta: meta_obj,
            schema,
            view: default_view(&template_name),
            computed: default_computed(&template_name),
            rows,
        })
    }

    // -----------------------------------------------------------------------
    // 模型 → Markdown 源码
    // -----------------------------------------------------------------------

    pub fn to_markdown(&self) -> String {
        let visible = visible_fields(&self.schema);
        let mut out = String::new();
        // 表头
        out.push('|');
        for f in &visible {
            out.push(' ');
            out.push_str(&escape_cell(&f.label));
            out.push_str(" |");
        }
        out.push('\n');
        // 分隔行
        out.push('|');
        for f in &visible {
            let align = match &f.ty {
                FieldType::Number => "---:",
                FieldType::Boolean | FieldType::Enum(_) | FieldType::Date => ":---:",
                FieldType::Text => ":---",
            };
            out.push(' ');
            out.push_str(align);
            out.push_str(" |");
        }
        out.push('\n');
        // 数据行
        for (ri, row) in self.rows.iter().enumerate() {
            out.push('|');
            for (ci, f) in visible.iter().enumerate() {
                let raw = row.values.get(&f.key);
                let text = match raw {
                    Some(Value::String(s)) if s.starts_with('=') => s.clone(),
                    Some(Value::String(s)) => {
                        if s.starts_with('=') {
                            format!("\\{s}")
                        } else {
                            escape_cell(s)
                        }
                    }
                    Some(Value::Number(n)) => fmt_plain_num(n.as_f64().unwrap_or(0.0)),
                    Some(Value::Bool(b)) => {
                        if *b {
                            "true".into()
                        } else {
                            "false".into()
                        }
                    }
                    Some(Value::Null) | None => {
                        if let Some(formula) = f.formula.as_ref().filter(|s| !s.trim().is_empty()) {
                            let _ = ci;
                            let _ = ri;
                            // 行里没写公式值时使用列公式占位，保持源码可读且可恢复。
                            format!("={}", formula.trim())
                        } else {
                            String::new()
                        }
                    }
                    Some(other) => escape_cell(&other.to_string()),
                };
                out.push(' ');
                out.push_str(&text);
                out.push_str(" |");
            }
            out.push('\n');
        }
        // `^` 元数据行：必须紧贴表格最后一行
        out.push_str("^ live-table");
        out.push_str(" template=");
        out.push_str(&quote_meta_value(&self.template.name));
        out.push_str(" source=");
        out.push_str(&quote_meta_value(if self.meta.source.is_empty() {
            "inline"
        } else {
            &self.meta.source
        }));
        out.push_str(" refresh=");
        out.push_str(&quote_meta_value(if self.meta.refresh.is_empty() {
            "manual"
        } else {
            &self.meta.refresh
        }));
        if !self.meta.title.trim().is_empty() {
            out.push_str(" title=");
            out.push_str(&quote_meta_value(self.meta.title.trim()));
        }
        if let Some(s) = self.template.params.get("servings")
            && (*s - 2.0).abs() > f32::EPSILON
        {
            out.push_str(" servings=");
            out.push_str(&fmt_plain_num(*s as f64));
        }
        for (k, v) in &self.meta.extra {
            if k == "servings" {
                continue;
            }
            if !k.is_empty() {
                out.push(' ');
                out.push_str(k);
                out.push('=');
                out.push_str(&quote_meta_value(v));
            }
        }
        out
    }

    // -----------------------------------------------------------------------
    // 公式 / 聚合求值
    // -----------------------------------------------------------------------

    /// 对指定数据行、字段列求值；非公式单元格直接返回字面值。
    pub fn eval_cell_value(&self, row_idx: usize, key: &str) -> Result<Value, String> {
        let visible = visible_fields(&self.schema);
        let Some(ci) = visible.iter().position(|f| f.key == key) else {
            return Err(format!("找不到字段「{key}」"));
        };
        eval_cell(self, row_idx, ci).map(fval_to_json)
    }

    /// 计算所有 `computed` 聚合项，返回 `key → 数值结果`。
    pub fn evaluate_computed(&self) -> HashMap<String, Result<f64, String>> {
        let mut out = HashMap::new();
        for c in &self.computed {
            let mut cache = HashMap::new();
            let r = match parse_formula(&c.formula)
                .and_then(|e| eval_expr(self, &e, None, &mut Vec::new(), &mut cache))
            {
                Ok(v) => Ok(v.as_num()),
                Err(e) => Err(e),
            };
            out.insert(c.key.clone(), r);
        }
        out
    }
}

// ---------------------------------------------------------------------------
// 单元格 / 表格解析工具
// ---------------------------------------------------------------------------

fn empty_value(ty: &FieldType) -> Value {
    match ty {
        FieldType::Number => json!(0),
        FieldType::Boolean => Value::Bool(false),
        _ => Value::String(String::new()),
    }
}

fn number_value(n: f64) -> Value {
    let rounded = (n * 1_000_000.0).round() / 1_000_000.0;
    if rounded.fract() == 0.0 && rounded.abs() < 9e15 {
        json!(rounded as i64)
    } else {
        json!(rounded)
    }
}

fn parse_typed_cell(raw: &str, ty: &FieldType) -> Value {
    match ty {
        FieldType::Number => raw
            .replace(',', "")
            .parse::<f64>()
            .ok()
            .map(number_value)
            .unwrap_or_else(|| Value::String(raw.into())),
        FieldType::Boolean => {
            let low = raw.to_lowercase();
            Value::Bool(matches!(
                low.as_str(),
                "true" | "1" | "是" | "on" | "✓" | "yes"
            ))
        }
        FieldType::Date | FieldType::Text | FieldType::Enum(_) => Value::String(raw.into()),
    }
}

fn parse_meta_line(line: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let t = line.trim_start();
    let Some(rest) = t.strip_prefix('^') else {
        return out;
    };
    let rest = rest.trim();
    let chars: Vec<char> = rest.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let ks = i;
        while i < chars.len() && chars[i] != '=' && !chars[i].is_whitespace() {
            i += 1;
        }
        let key: String = chars[ks..i].iter().collect();
        if key.is_empty() {
            i += 1;
            continue;
        }
        if i >= chars.len() || chars[i] != '=' {
            out.insert(key, "true".into());
            continue;
        }
        i += 1; // '='
        if i < chars.len() && (chars[i] == '"' || chars[i] == '\'') {
            let quote = chars[i];
            i += 1;
            let mut val = String::new();
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    val.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                if chars[i] == quote {
                    i += 1;
                    break;
                }
                val.push(chars[i]);
                i += 1;
            }
            out.insert(key, val);
        } else {
            let vs = i;
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
            let val: String = chars[vs..i].iter().collect();
            out.insert(key, val);
        }
    }
    out
}

fn parse_params(meta: &BTreeMap<String, String>) -> BTreeMap<String, f32> {
    let mut params = BTreeMap::new();
    for (k, v) in meta {
        if matches!(
            k.as_str(),
            "template" | "source" | "refresh" | "title" | "live-table"
        ) {
            continue;
        }
        if let Ok(n) = v.parse::<f32>() {
            params.insert(k.clone(), n);
        }
    }
    params
}

fn quote_meta_value(v: &str) -> String {
    let needs_quote = v.is_empty()
        || v.chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '='));
    if !needs_quote {
        return v.to_string();
    }
    let escaped = v.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

fn escape_cell(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '|' => out.push_str("\\|"),
            '\n' | '\r' => out.push_str("<br>"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_cell(s: &str) -> String {
    s.replace("\\|", "|").replace("<br>", "\n")
}

fn split_md_cells(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = t.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.peek().copied() {
                if next == '|' {
                    cur.push('|');
                    chars.next();
                    continue;
                }
            }
            cur.push(ch);
        } else if ch == '|' {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    out.push(cur.trim().to_string());
    out
}

fn guess_template(headers: &[String]) -> Option<String> {
    for id in ["task", "fin", "fit", "wl", "dev", "cfg", "rct"] {
        let schema = template_schema(id);
        let vis = visible_fields(&schema);
        let mut hits = 0usize;
        for f in &vis {
            if headers
                .iter()
                .any(|h| h == &f.label || h.eq_ignore_ascii_case(&f.key))
            {
                hits += 1;
            }
        }
        if hits >= 2 && hits * 2 >= headers.len() {
            return Some(id.to_string());
        }
    }
    None
}

fn map_headers_to_schema(
    template: &str,
    schema: Vec<FieldSchema>,
    headers: &[String],
    data_lines: &[&str],
) -> Vec<FieldSchema> {
    let id = schema[0].clone();
    let known: Vec<FieldSchema> = schema.into_iter().skip(1).collect();
    let mut out = vec![id];
    let mut used = vec![false; known.len()];
    let mut cols = headers.len();
    for (i, h) in headers.iter().enumerate() {
        let ht = h.trim();
        // 优先按标签 / key 匹配
        let found = known
            .iter()
            .enumerate()
            .find(|(idx, f)| !used[*idx] && (f.label == ht || f.key.eq_ignore_ascii_case(ht)));
        if let Some((idx, f)) = found {
            used[idx] = true;
            out.push(f.clone());
        } else if i < known.len() && !used[i] && headers.len() == known.len() {
            // 表头文案自定义，但列数一致：按模板列顺序映射
            used[i] = true;
            let mut f = known[i].clone();
            f.label = ht.to_string();
            out.push(f);
        } else {
            // 未知额外列：按单元格推测类型
            let ty = infer_column_type(data_lines, i);
            let mut f = FieldSchema::new(&format!("custom_{}", i + 1), ht, ty);
            f.extra = true;
            out.push(f);
            cols = cols.max(i + 1);
        }
    }
    // 用户删掉了某些模板列：保留匹配到的列顺序即可
    let _ = (template, cols);
    out
}

fn build_custom_schema(headers: &[String], data_lines: &[&str]) -> Vec<FieldSchema> {
    let mut schema = vec![FieldSchema::new("id", "ID", FieldType::Text).readonly()];
    for (i, h) in headers.iter().enumerate() {
        let label = if h.trim().is_empty() {
            format!("列 {}", i + 1)
        } else {
            h.trim().to_string()
        };
        let ty = infer_column_type(data_lines, i);
        schema.push(FieldSchema::new(&format!("c{}", i + 1), &label, ty));
    }
    schema
}

fn infer_column_type(data_lines: &[&str], col: usize) -> FieldType {
    let mut saw_num = false;
    let mut saw_bool = false;
    let mut saw_date = false;
    let mut count = 0usize;
    for line in data_lines {
        let cells = split_md_cells(line);
        let Some(c) = cells.get(col) else { continue };
        let raw = c.trim();
        if raw.is_empty() || raw.starts_with('=') || raw.starts_with("\\=") {
            continue;
        }
        count += 1;
        let low = raw.to_lowercase();
        if raw.parse::<f64>().is_ok() {
            saw_num = true;
        } else if matches!(low.as_str(), "true" | "false" | "是" | "否") {
            saw_bool = true;
        } else if is_date_like(raw) {
            saw_date = true;
        }
    }
    if count == 0 {
        FieldType::Text
    } else if saw_num && !saw_bool && !saw_date {
        FieldType::Number
    } else if saw_bool && !saw_num && !saw_date {
        FieldType::Boolean
    } else if saw_date && !saw_num && !saw_bool {
        FieldType::Date
    } else {
        FieldType::Text
    }
}

fn is_date_like(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 8
        && b.len() <= 10
        && b[0..4].iter().all(|c| c.is_ascii_digit())
        && b[4] == b'-'
        && b[5..7].iter().all(|c| c.is_ascii_digit())
        && b[7] == b'-'
        && b[8..].iter().all(|c| c.is_ascii_digit())
}

fn fmt_plain_num(n: f64) -> String {
    if !n.is_finite() {
        return "0".into();
    }
    let r = (n * 1_000_000.0).round() / 1_000_000.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        let mut s = format!("{r:.6}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}

// ---------------------------------------------------------------------------
// 公式引擎：内联 `=SUM(F2:F11)`、`=SUM(hours)`、`{字段}` 与旧版函数
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum FVal {
    Num(f64),
    Str(String),
    Bool(bool),
    Empty,
}

impl FVal {
    fn as_num(&self) -> f64 {
        match self {
            FVal::Num(n) => *n,
            FVal::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            FVal::Str(s) => s.trim().parse::<f64>().unwrap_or(0.0),
            FVal::Empty => 0.0,
        }
    }
    fn truthy(&self) -> bool {
        match self {
            FVal::Num(n) => *n != 0.0,
            FVal::Bool(b) => *b,
            FVal::Str(s) => !s.is_empty(),
            FVal::Empty => false,
        }
    }
    fn from_json(v: &Value) -> Self {
        match v {
            Value::Number(n) => FVal::Num(n.as_f64().unwrap_or(0.0)),
            Value::Bool(b) => FVal::Bool(*b),
            Value::String(s) => {
                if let Ok(n) = s.trim().parse::<f64>() {
                    FVal::Num(n)
                } else {
                    FVal::Str(s.clone())
                }
            }
            Value::Null => FVal::Empty,
            other => FVal::Str(other.to_string()),
        }
    }
}

fn fval_to_json(v: FVal) -> Value {
    match v {
        FVal::Num(n) => number_value(n),
        FVal::Str(s) => Value::String(s),
        FVal::Bool(b) => Value::Bool(b),
        FVal::Empty => Value::Null,
    }
}

#[derive(Clone, Debug, PartialEq)]
enum FTok {
    Num(f64),
    Str(String),
    Ident(String),
    Cell(String),
    Field(String),
    Op(String),
}

#[derive(Clone, Debug)]
enum Expr {
    Lit(FVal),
    FieldRef(String),
    ColumnRef(String),
    Cell(i64, i64),
    Range(i64, i64, i64, i64),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

fn tokenize_formula(src: &str) -> Result<Vec<FTok>, String> {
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
            toks.push(FTok::Num(n));
            i = j;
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
            toks.push(FTok::Str(s));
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
            toks.push(FTok::Field(nm));
            i = j + 1;
            continue;
        }
        if ch == '$'
            || ch.is_ascii_alphabetic()
            || ch == '_'
            || ('\u{4e00}'..='\u{9fa5}').contains(&ch)
        {
            // 尝试识别单元格引用：可选 $，1-3 列字母，可选 $，行号
            let mut j = i;
            if chars[j] == '$' {
                j += 1;
            }
            let col_start = j;
            while j < chars.len() && chars[j].is_ascii_alphabetic() {
                j += 1;
            }
            let col_len = j - col_start;
            let mut cell_end = None;
            if col_len >= 1 && col_len <= 3 {
                let mut k = j;
                if k < chars.len() && chars[k] == '$' {
                    k += 1;
                }
                let row_start = k;
                while k < chars.len() && chars[k].is_ascii_digit() {
                    k += 1;
                }
                if k > row_start {
                    cell_end = Some(k);
                }
            }
            if let Some(end) = cell_end
                && (end == chars.len()
                    || !(chars[end].is_ascii_alphanumeric() || chars[end] == '_'))
            {
                let raw: String = chars[i..end].iter().collect();
                toks.push(FTok::Cell(raw));
                i = end;
                continue;
            }
            // 普通标识符（函数名 / 字段名 / TRUE 等）
            let mut j = i + 1;
            while j < chars.len() {
                let c = chars[j];
                if c.is_ascii_alphanumeric() || c == '_' || ('\u{4e00}'..='\u{9fa5}').contains(&c) {
                    j += 1;
                } else {
                    break;
                }
            }
            toks.push(FTok::Ident(chars[i..j].iter().collect()));
            i = j;
            continue;
        }
        let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        if ["&&", "||", "==", "!=", ">=", "<="].contains(&two.as_str()) {
            toks.push(FTok::Op(two));
            i += 2;
            continue;
        }
        if "+-*/%^()<>,?:!".contains(ch) {
            toks.push(FTok::Op(ch.to_string()));
            i += 1;
            continue;
        }
        return Err(format!("无法识别的字符「{}」", ch));
    }
    Ok(toks)
}

struct FParser {
    toks: Vec<FTok>,
    p: usize,
    /// 当前块可见字段，用来区分 `c1` 是字段名还是单元格 C1。
    known_fields: Vec<(String, String)>,
}

impl FParser {
    fn peek(&self) -> Option<&FTok> {
        self.toks.get(self.p)
    }
    fn is_op(&self, v: &str) -> bool {
        matches!(self.peek(), Some(FTok::Op(o)) if o == v)
    }
    fn eat_op(&mut self, v: &str) -> Result<(), String> {
        if !self.is_op(v) {
            return Err(format!("缺少「{v}」"));
        }
        self.p += 1;
        Ok(())
    }

    fn ternary(&mut self) -> Result<Expr, String> {
        let c = self.or()?;
        if self.is_op("?") {
            self.p += 1;
            let a = self.ternary()?;
            self.eat_op(":")?;
            let b = self.ternary()?;
            return Ok(Expr::Ternary(Box::new(c), Box::new(a), Box::new(b)));
        }
        Ok(c)
    }
    fn or(&mut self) -> Result<Expr, String> {
        let mut v = self.and()?;
        while self.is_op("||") {
            self.p += 1;
            let r = self.and()?;
            v = Expr::Binary("||".into(), Box::new(v), Box::new(r));
        }
        Ok(v)
    }
    fn and(&mut self) -> Result<Expr, String> {
        let mut v = self.eq()?;
        while self.is_op("&&") {
            self.p += 1;
            let r = self.eq()?;
            v = Expr::Binary("&&".into(), Box::new(v), Box::new(r));
        }
        Ok(v)
    }
    fn eq(&mut self) -> Result<Expr, String> {
        let mut v = self.cmp()?;
        while self.is_op("==") || self.is_op("!=") {
            let op = if self.is_op("!=") { "!=" } else { "==" };
            self.p += 1;
            let r = self.cmp()?;
            v = Expr::Binary(op.into(), Box::new(v), Box::new(r));
        }
        Ok(v)
    }
    fn cmp(&mut self) -> Result<Expr, String> {
        let mut v = self.add()?;
        loop {
            let op = match self.peek() {
                Some(FTok::Op(o)) if [">", "<", ">=", "<="].contains(&o.as_str()) => o.clone(),
                _ => break,
            };
            self.p += 1;
            let r = self.add()?;
            v = Expr::Binary(op, Box::new(v), Box::new(r));
        }
        Ok(v)
    }
    fn add(&mut self) -> Result<Expr, String> {
        let mut v = self.mul()?;
        loop {
            let op = match self.peek() {
                Some(FTok::Op(o)) if o == "+" || o == "-" => o.clone(),
                _ => break,
            };
            self.p += 1;
            let r = self.mul()?;
            v = Expr::Binary(op, Box::new(v), Box::new(r));
        }
        Ok(v)
    }
    fn mul(&mut self) -> Result<Expr, String> {
        let mut v = self.unary()?;
        loop {
            let op = match self.peek() {
                Some(FTok::Op(o)) if ["*", "/", "%"].contains(&o.as_str()) => o.clone(),
                _ => break,
            };
            self.p += 1;
            let r = self.unary()?;
            v = Expr::Binary(op, Box::new(v), Box::new(r));
        }
        Ok(v)
    }
    fn unary(&mut self) -> Result<Expr, String> {
        if self.is_op("-") {
            self.p += 1;
            return Ok(Expr::Unary("-".into(), Box::new(self.unary()?)));
        }
        if self.is_op("+") {
            self.p += 1;
            return Ok(Expr::Unary("+".into(), Box::new(self.unary()?)));
        }
        if self.is_op("!") {
            self.p += 1;
            return Ok(Expr::Unary("!".into(), Box::new(self.unary()?)));
        }
        self.pow()
    }
    fn pow(&mut self) -> Result<Expr, String> {
        let b = self.primary()?;
        if self.is_op("^") {
            self.p += 1;
            let r = self.unary()?;
            return Ok(Expr::Binary("^".into(), Box::new(b), Box::new(r)));
        }
        Ok(b)
    }
    fn args(&mut self) -> Result<Vec<Expr>, String> {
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
    fn primary(&mut self) -> Result<Expr, String> {
        let tk = self.toks.get(self.p).cloned().ok_or("公式不完整")?;
        self.p += 1;
        match tk {
            FTok::Num(n) => Ok(Expr::Lit(FVal::Num(n))),
            FTok::Str(s) => Ok(Expr::Lit(FVal::Str(s))),
            FTok::Field(nm) => Ok(Expr::FieldRef(nm)),
            FTok::Cell(raw) => {
                // 字段名与单元格坐标撞名（如自定义列 c1）时优先当字段。
                if !raw.contains('$')
                    && self
                        .known_fields
                        .iter()
                        .any(|(k, l)| k == &raw || l == &raw || k.eq_ignore_ascii_case(&raw))
                {
                    return Ok(Expr::ColumnRef(raw));
                }
                let (c, r) = parse_cell_ref(&raw)?;
                let left = Expr::Cell(c, r);
                if self.is_op(":") {
                    self.p += 1;
                    match self.toks.get(self.p).cloned() {
                        Some(FTok::Cell(raw2)) => {
                            self.p += 1;
                            let (c2, r2) = parse_cell_ref(&raw2)?;
                            return Ok(Expr::Range(c, r, c2, r2));
                        }
                        _ => return Err("范围引用缺少结束单元格".into()),
                    }
                }
                Ok(left)
            }
            FTok::Ident(id) => {
                let up = id.to_uppercase();
                if self.is_op("(") {
                    self.p += 1;
                    let args = self.args()?;
                    if !self.is_op(")") {
                        return Err(format!("函数 {id} 缺少右括号"));
                    }
                    self.p += 1;
                    return Ok(Expr::Call(up, args));
                }
                match up.as_str() {
                    "TRUE" => Ok(Expr::Lit(FVal::Bool(true))),
                    "FALSE" => Ok(Expr::Lit(FVal::Bool(false))),
                    "PI" => Ok(Expr::Lit(FVal::Num(std::f64::consts::PI))),
                    _ => Ok(Expr::ColumnRef(id)),
                }
            }
            FTok::Op(op) if op == "(" => {
                let v = self.ternary()?;
                if !self.is_op(")") {
                    return Err("缺少右括号 )".into());
                }
                self.p += 1;
                Ok(v)
            }
            FTok::Op(op) => Err(format!("无法解析「{op}」")),
        }
    }
}

fn parse_formula(src: &str) -> Result<Expr, String> {
    let toks = tokenize_formula(src.trim().trim_start_matches('='))?;
    Ok(parse_formula_ast(toks, &[])?)
}

fn parse_formula_for_block(block: &LiveTableBlock, src: &str) -> Result<Expr, String> {
    let toks = tokenize_formula(src.trim().trim_start_matches('='))?;
    let known: Vec<(String, String)> = visible_fields(&block.schema)
        .into_iter()
        .map(|f| (f.key.clone(), f.label.clone()))
        .collect();
    parse_formula_ast(toks, &known)
}

fn parse_formula_ast(toks: Vec<FTok>, known: &[(String, String)]) -> Result<Expr, String> {
    let mut p = FParser {
        toks,
        p: 0,
        known_fields: known.to_vec(),
    };
    let e = p.ternary()?;
    if p.p < p.toks.len() {
        return Err("公式存在多余内容".into());
    }
    Ok(e)
}

fn parse_cell_ref(raw: &str) -> Result<(i64, i64), String> {
    let s = raw.replace('$', "");
    let split = s
        .find(|c: char| c.is_ascii_digit())
        .ok_or_else(|| format!("无效的单元格引用「{raw}」"))?;
    let col_s = &s[..split];
    let row_s = &s[split..];
    let mut col = 0i64;
    for c in col_s.chars() {
        if !c.is_ascii_alphabetic() {
            return Err(format!("无效的单元格引用「{raw}」"));
        }
        col = col * 26 + (c.to_ascii_uppercase() as i64 - 'A' as i64 + 1);
    }
    let row: i64 = row_s
        .parse()
        .map_err(|_| format!("无效的单元格引用「{raw}」"))?;
    Ok((col, row))
}

fn field_index(block: &LiveTableBlock, name: &str) -> Option<usize> {
    let visible = visible_fields(&block.schema);
    visible
        .iter()
        .position(|f| f.key == name || f.label == name)
}

fn eval_cell(block: &LiveTableBlock, row: usize, col: usize) -> Result<FVal, String> {
    let mut cache = HashMap::new();
    eval_cell_cached(block, row, col, &mut Vec::new(), &mut cache)
}

fn eval_cell_cached(
    block: &LiveTableBlock,
    row: usize,
    col: usize,
    visiting: &mut Vec<(usize, usize)>,
    cache: &mut HashMap<(usize, usize), Result<FVal, String>>,
) -> Result<FVal, String> {
    if let Some(v) = cache.get(&(row, col)) {
        return v.clone();
    }
    if visiting.contains(&(row, col)) {
        return Err("公式存在循环引用".into());
    }
    let visible = visible_fields(&block.schema);
    let Some(f) = visible.get(col) else {
        return Err("列超出表格范围".into());
    };
    let raw = block.rows.get(row).and_then(|r| r.values.get(&f.key));
    let result = match raw {
        Some(Value::String(s)) if s.starts_with('=') => {
            visiting.push((row, col));
            let r = parse_formula_for_block(block, s)
                .and_then(|expr| eval_expr(block, &expr, Some((row, col)), visiting, cache));
            visiting.pop();
            r
        }
        Some(v) => Ok(FVal::from_json(v)),
        None => match &f.formula {
            Some(formula) if !formula.trim().is_empty() => {
                visiting.push((row, col));
                let r = parse_formula_for_block(block, formula)
                    .and_then(|expr| eval_expr(block, &expr, Some((row, col)), visiting, cache));
                visiting.pop();
                r
            }
            _ => Ok(FVal::Empty),
        },
    };
    cache.insert((row, col), result.clone());
    result
}

fn is_summary_row(block: &LiveTableBlock, row: usize) -> bool {
    let Some(r) = block.rows.get(row) else {
        return false;
    };
    for f in visible_fields(&block.schema) {
        if let Some(s) = r.values.get(&f.key).and_then(|v| v.as_str()) {
            let t = s.trim().trim_matches('*').trim();
            if t == "合计" || t == "总计" || t == "小计" || t.starts_with("合计") {
                return true;
            }
        }
    }
    false
}

fn resolve_cell_coord(
    block: &LiveTableBlock,
    col: i64,
    row: i64,
) -> Result<(usize, usize), String> {
    let visible = visible_fields(&block.schema);
    if col < 1 || col as usize > visible.len() {
        return Err(format!("列引用超出范围：{col}"));
    }
    let ci = (col - 1) as usize;
    if row == 1 {
        return Err("__HEADER__".into());
    }
    if row < 2 {
        return Err(format!("行引用无效：{row}"));
    }
    let ri = (row - 2) as usize;
    if ri >= block.rows.len() {
        return Err(format!("行引用超出范围：{row}"));
    }
    Ok((ri, ci))
}

fn eval_expr(
    block: &LiveTableBlock,
    expr: &Expr,
    cur: Option<(usize, usize)>,
    visiting: &mut Vec<(usize, usize)>,
    cache: &mut HashMap<(usize, usize), Result<FVal, String>>,
) -> Result<FVal, String> {
    match expr {
        Expr::Lit(v) => Ok(v.clone()),
        Expr::FieldRef(name) => {
            let col = field_index(block, name).ok_or_else(|| format!("找不到字段「{name}」"))?;
            match cur {
                Some((row, _)) => {
                    let visible = visible_fields(&block.schema);
                    let key = &visible[col].key;
                    let raw = block.rows.get(row).and_then(|r| r.values.get(key));
                    match raw {
                        Some(Value::String(s)) if s.starts_with('=') => {
                            eval_cell_cached(block, row, col, visiting, cache)
                        }
                        Some(v) => Ok(FVal::from_json(v)),
                        None => Ok(FVal::Empty),
                    }
                }
                None => Err(format!("字段「{name}」需要位于某一行内")),
            }
        }
        Expr::ColumnRef(name) => {
            let col = field_index(block, name).ok_or_else(|| format!("找不到字段「{name}」"))?;
            match cur {
                Some((row, _)) => eval_cell_cached(block, row, col, visiting, cache),
                None => Err(format!("字段「{name}」需要在聚合函数中使用")),
            }
        }
        Expr::Cell(c, r) => {
            if *r == 1 {
                let visible = visible_fields(&block.schema);
                let ci = (*c - 1).max(0) as usize;
                return visible
                    .get(ci)
                    .map(|f| FVal::Str(f.label.clone()))
                    .ok_or_else(|| "列引用超出范围".into());
            }
            let (ri, ci) = resolve_cell_coord(block, *c, *r)?;
            eval_cell_cached(block, ri, ci, visiting, cache)
        }
        Expr::Range(c1, r1, c2, r2) => {
            // 范围本身只作为聚合参数；标量上下文取第一个单元格。
            let (ri, ci) = resolve_cell_coord(block, *c1, *r1)?;
            let _ = (c2, r2);
            eval_cell_cached(block, ri, ci, visiting, cache)
        }
        Expr::Unary(op, x) => {
            let v = eval_expr(block, x, cur, visiting, cache)?;
            match op.as_str() {
                "-" => Ok(FVal::Num(-v.as_num())),
                "+" => Ok(FVal::Num(v.as_num())),
                "!" => Ok(FVal::Bool(!v.truthy())),
                _ => Err(format!("不支持的一元运算 {op}")),
            }
        }
        Expr::Binary(op, a, b) => {
            if op == "&&" || op == "||" {
                let av = eval_expr(block, a, cur, visiting, cache)?;
                let bv = eval_expr(block, b, cur, visiting, cache)?;
                let res = if op == "&&" {
                    av.truthy() && bv.truthy()
                } else {
                    av.truthy() || bv.truthy()
                };
                return Ok(FVal::Bool(res));
            }
            let av = eval_expr(block, a, cur, visiting, cache)?;
            let bv = eval_expr(block, b, cur, visiting, cache)?;
            match op.as_str() {
                "+" => Ok(FVal::Num(av.as_num() + bv.as_num())),
                "-" => Ok(FVal::Num(av.as_num() - bv.as_num())),
                "*" => Ok(FVal::Num(av.as_num() * bv.as_num())),
                "/" => Ok(FVal::Num(av.as_num() / bv.as_num())),
                "%" => Ok(FVal::Num(av.as_num() % bv.as_num())),
                "^" => Ok(FVal::Num(av.as_num().powf(bv.as_num()))),
                "==" => Ok(FVal::Bool(
                    av == bv || (av.as_num() - bv.as_num()).abs() < 1e-9,
                )),
                "!=" => Ok(FVal::Bool(
                    !(av == bv || (av.as_num() - bv.as_num()).abs() < 1e-9),
                )),
                ">" => Ok(FVal::Bool(av.as_num() > bv.as_num())),
                "<" => Ok(FVal::Bool(av.as_num() < bv.as_num())),
                ">=" => Ok(FVal::Bool(av.as_num() >= bv.as_num())),
                "<=" => Ok(FVal::Bool(av.as_num() <= bv.as_num())),
                _ => Err(format!("不支持的运算符 {op}")),
            }
        }
        Expr::Ternary(c, a, b) => {
            let cv = eval_expr(block, c, cur, visiting, cache)?;
            if cv.truthy() {
                eval_expr(block, a, cur, visiting, cache)
            } else {
                eval_expr(block, b, cur, visiting, cache)
            }
        }
        Expr::Call(name, args) => eval_call(block, name, args, cur, visiting, cache),
    }
}

fn eval_arg_numbers(
    block: &LiveTableBlock,
    expr: &Expr,
    cur: Option<(usize, usize)>,
    visiting: &mut Vec<(usize, usize)>,
    cache: &mut HashMap<(usize, usize), Result<FVal, String>>,
) -> Result<Vec<f64>, String> {
    match expr {
        Expr::Range(c1, r1, c2, r2) => {
            let (cmin, cmax) = ((*c1).min(*c2), (*c1).max(*c2));
            let (rmin, rmax) = ((*r1).min(*r2), (*r1).max(*r2));
            let mut out = Vec::new();
            for r in rmin..=rmax {
                for c in cmin..=cmax {
                    if r < 2 {
                        continue;
                    }
                    if let Ok((ri, ci)) = resolve_cell_coord(block, c, r) {
                        if let Ok(v) = eval_cell_cached(block, ri, ci, visiting, cache) {
                            match v {
                                FVal::Num(n) => out.push(n),
                                FVal::Empty => {}
                                _ => {}
                            }
                        }
                    }
                }
            }
            Ok(out)
        }
        Expr::ColumnRef(name) => {
            let col = field_index(block, name).ok_or_else(|| format!("找不到字段「{name}」"))?;
            let mut out = Vec::new();
            for ri in 0..block.rows.len() {
                if cur.is_some_and(|(cr, cc)| cr == ri && cc == col) || is_summary_row(block, ri) {
                    continue;
                }
                if let Ok(v) = eval_cell_cached(block, ri, col, visiting, cache) {
                    match v {
                        FVal::Num(n) => out.push(n),
                        FVal::Str(s) => {
                            if let Ok(n) = s.trim().parse::<f64>() {
                                out.push(n);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(out)
        }
        Expr::FieldRef(name) => {
            let col = field_index(block, name).ok_or_else(|| format!("找不到字段「{name}」"))?;
            let mut out = Vec::new();
            for ri in 0..block.rows.len() {
                if cur.is_some_and(|(cr, cc)| cr == ri && cc == col) || is_summary_row(block, ri) {
                    continue;
                }
                if let Ok(v) = eval_cell_cached(block, ri, col, visiting, cache) {
                    match v {
                        FVal::Num(n) => out.push(n),
                        FVal::Str(s) => {
                            if let Ok(n) = s.trim().parse::<f64>() {
                                out.push(n);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(out)
        }
        other => {
            let v = eval_expr(block, other, cur, visiting, cache)?;
            Ok(vec![v.as_num()])
        }
    }
}

fn eval_call(
    block: &LiveTableBlock,
    name: &str,
    args: &[Expr],
    cur: Option<(usize, usize)>,
    visiting: &mut Vec<(usize, usize)>,
    cache: &mut HashMap<(usize, usize), Result<FVal, String>>,
) -> Result<FVal, String> {
    if name == "IF" {
        let cond = args.first().ok_or("IF 至少需要 1 个参数")?;
        let cv = eval_expr(block, cond, cur, visiting, cache)?;
        if cv.truthy() {
            return match args.get(1) {
                Some(e) => eval_expr(block, e, cur, visiting, cache),
                None => Ok(FVal::Num(0.0)),
            };
        }
        return match args.get(2) {
            Some(e) => eval_expr(block, e, cur, visiting, cache),
            None => Ok(FVal::Num(0.0)),
        };
    }
    let mut nums = Vec::new();
    for a in args {
        nums.extend(eval_arg_numbers(block, a, cur, visiting, cache)?);
    }
    let res = match name {
        "SUM" => nums.iter().sum::<f64>(),
        "AVG" | "AVERAGE" => {
            if nums.is_empty() {
                0.0
            } else {
                nums.iter().sum::<f64>() / nums.len() as f64
            }
        }
        "COUNT" => nums.len() as f64,
        "MIN" => nums.iter().copied().fold(f64::INFINITY, f64::min),
        "MAX" => nums.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        "ABS" => nums.first().copied().unwrap_or(0.0).abs(),
        "FLOOR" => nums.first().copied().unwrap_or(0.0).floor(),
        "CEIL" | "CEILING" => nums.first().copied().unwrap_or(0.0).ceil(),
        "SQRT" => nums.first().copied().unwrap_or(0.0).sqrt(),
        "ROUND" => {
            let n = nums.first().copied().unwrap_or(0.0);
            let d = nums.get(1).copied().unwrap_or(0.0).round().clamp(0.0, 6.0);
            let f = 10f64.powf(d);
            (n * f).round() / f
        }
        "POW" => nums
            .first()
            .copied()
            .unwrap_or(0.0)
            .powf(nums.get(1).copied().unwrap_or(1.0)),
        _ => return Err(format!("不支持的函数 {name}")),
    };
    if matches!(name, "COUNT") {
        Ok(FVal::Num(res))
    } else {
        Ok(FVal::Num(res))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legacy_task_spec() -> TableSpec {
        let mut spec = TableSpec::new_from_template("task");
        spec.servings = 2.0;
        spec
    }

    #[test]
    fn migration_baseline_from_legacy_json() {
        let spec = legacy_task_spec();
        let block = LiveTableBlock::from_spec(&spec);
        assert_eq!(block.kind, "live_table");
        assert_eq!(block.template.name, "task");
        assert_eq!(block.template.version, "1.0");
        assert_eq!(block.schema.len(), 8);
        let keys: Vec<&str> = block.schema.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "id", "name", "project", "status", "priority", "due", "hours", "user"
            ]
        );
        assert_eq!(block.rows.len(), 10);
        for (i, r) in block.rows.iter().enumerate() {
            assert_eq!(r.id, format!("t{}", i + 1));
        }
        let computed = block.evaluate_computed();
        assert!((computed["total_hours"].as_ref().unwrap() - 50.0).abs() < 1e-9);
        assert!((computed["avg_hours"].as_ref().unwrap() - 5.0).abs() < 1e-9);

        // 分布核对
        let mut status = HashMap::new();
        for r in &block.rows {
            *status
                .entry(r.values["status"].as_str().unwrap().to_string())
                .or_insert(0) += 1;
        }
        assert_eq!(status["进行中"], 3);
        assert_eq!(status["已完成"], 4);
        assert_eq!(status["待办"], 3);
    }

    #[test]
    fn markdown_output_is_readable_gfm_with_meta_line() {
        let spec = legacy_task_spec();
        let md = spec.to_document();
        assert!(
            md.starts_with("| 任务名称 | 项目 | 状态 | 优先级 | 截止日期 | 预估工时 | 负责人 |\n")
        );
        assert!(md.contains(
            "| 重构编辑器工具栏图标 | Markd 桌面端 | 进行中 | 高 | 2026-12-24 | 8 | 林墨 |"
        ));
        assert!(md.ends_with("^ live-table template=task source=inline refresh=manual"));
        assert!(!md.contains("```"));
        assert!(!md.contains("\"rows\""));
        // id 列不写进源码
        assert!(!md.contains("| ID |"));
        assert!(!md.contains("| id |"));
    }

    #[test]
    fn markdown_roundtrip_and_formula_summary_row() {
        let md = "\
| 任务名称 | 项目 | 状态 | 优先级 | 截止日期 | 预估工时 | 负责人 |
| :--- | :--- | :---: | :---: | :---: | ---: | :--- |
| 重构编辑器工具栏图标 | Markd 桌面端 | 进行中 | 高 | 2026-12-24 | 8 | 林墨 |
| 接入图床上传 | Markd 桌面端 | 进行中 | 中 | 2026-12-25 | 5 | 周予 |
| 导出 HTML 样式校准 | Markd 桌面端 | 已完成 | 中 | 2026-12-20 | 3.5 | 林墨 |
| 命令面板搜索排序 | Markd 桌面端 | 待办 | 低 | 2026-12-27 | 4 | 陈知 |
| 表格工具栏细节调整 | Markd 桌面端 | 进行中 | 高 | 2026-12-23 | 6 | 周予 |
| 发布 2026.12 测试版 | 发布计划 | 待办 | 高 | 2026-12-30 | 2 | 陈知 |
| 更新主页截图与文案 | 官网 | 已完成 | 中 | 2026-12-18 | 3 | 林墨 |
| 终端快捷键冲突排查 | Markd 桌面端 | 已完成 | 中 | 2026-12-19 | 2.5 | 陈知 |
| 夜间主题对比度检查 | Markd 桌面端 | 待办 | 低 | 2026-12-28 | 1.5 | 周予 |
| 整理用户反馈清单 | 发布计划 | 进行中 | 中 | 2026-12-26 | 2 | 林墨 |
| **合计** | | | | | =SUM(F2:F11) | |
^ live-table template=task source=inline refresh=manual";
        let block = LiveTableBlock::from_markdown(md).expect("parse live table");
        assert_eq!(block.rows.len(), 11);
        assert_eq!(block.rows[0].id, "t1");
        assert_eq!(block.rows[10].id, "t11");
        assert_eq!(
            block.rows[10].values.get("hours").and_then(|v| v.as_str()),
            Some("=SUM(F2:F11)")
        );
        // F 列对应可见第 6 列（hours），F2:F11 是前 10 条数据
        let total = block.eval_cell_value(10, "hours").unwrap();
        assert_eq!(total, json!(37.5));
        let computed = block.evaluate_computed();
        assert!((computed["total_hours"].as_ref().unwrap() - 37.5).abs() < 1e-9);
        assert!((computed["avg_hours"].as_ref().unwrap() - 3.75).abs() < 1e-9);

        let again = block.to_markdown();
        assert!(
            again.lines().any(|l| l.contains("**合计**")
                && l.contains("=SUM(F2:F11)")
                && l.starts_with('|'))
        );
        assert!(again.ends_with("^ live-table template=task source=inline refresh=manual"));
        let reparsed = LiveTableBlock::from_markdown(&again).unwrap();
        assert_eq!(reparsed.rows.len(), 11);
        assert_eq!(reparsed.eval_cell_value(10, "hours").unwrap(), json!(37.5));
    }

    #[test]
    fn parses_metadata_quotes_and_unknown_keys() {
        let meta = parse_meta_line(
            "^ live-table template=cus source=local refresh=on-demand title=\"预算 表\" servings=4 owner=me",
        );
        assert_eq!(meta.get("template").map(String::as_str), Some("cus"));
        assert_eq!(meta.get("title").map(String::as_str), Some("预算 表"));
        assert_eq!(meta.get("servings").map(String::as_str), Some("4"));
        assert_eq!(meta.get("owner").map(String::as_str), Some("me"));
        assert!(is_live_table_meta("^ live-table template=task"));
        assert!(!is_live_table_meta("^ live-data=abc"));
        assert!(!is_live_table_meta(" ^ livetable"));
    }

    #[test]
    fn escaped_literal_equals_stays_text() {
        let md = "\
| 名称 | 值 |
| :--- | ---: |
| 公式示例 | \\=1+1 |
^ live-table template=cus source=inline refresh=manual";
        let block = LiveTableBlock::from_markdown(md).unwrap();
        assert_eq!(
            block.rows[0].values.get("c2").and_then(|v| v.as_str()),
            Some("=1+1")
        );
        let spec = block.to_spec();
        assert_eq!(spec.template, "cus");
        assert_eq!(spec.columns.len(), 2);
    }

    #[test]
    fn extra_fields_roundtrip_through_markdown() {
        let mut spec = TableSpec::new_from_template("task");
        spec.extra_fields.push(crate::model::ExtraField {
            key: "note".into(),
            label: "备注".into(),
            ty: "text".into(),
            default: Value::String("待补充".into()),
        });
        for r in &mut spec.rows {
            r.insert("note".into(), Value::String("已有备注".into()));
        }
        let src = spec.to_document();
        assert!(src.contains("| 备注 |"), "表头应包含扩展字段列：{src}");
        let back = TableSpec::parse_document(&src).expect("应能解析回活表");
        assert_eq!(back.extra_fields.len(), 1);
        assert_eq!(back.extra_fields[0].label, "备注");
        assert_eq!(back.extra_fields[0].ty, "text");
        let key = back.extra_fields[0].key.clone();
        assert_eq!(
            back.rows[0].get(&key).and_then(|v| v.as_str()),
            Some("已有备注")
        );
    }

    #[test]
    fn custom_calc_column_roundtrip() {
        let mut spec = TableSpec::new_from_template("cus");
        spec.title = "订单明细".into();
        spec.columns = vec![
            Column {
                key: "c1".into(),
                label: "商品".into(),
                ty: "text".into(),
                formula: String::new(),
            },
            Column {
                key: "c2".into(),
                label: "单价".into(),
                ty: "number".into(),
                formula: String::new(),
            },
            Column {
                key: "c3".into(),
                label: "数量".into(),
                ty: "number".into(),
                formula: String::new(),
            },
            Column {
                key: "c4".into(),
                label: "金额".into(),
                ty: "calc".into(),
                formula: "{单价} * {数量}".into(),
            },
        ];
        spec.rows = vec![
            json!({"id":"r1","c1":"机械键盘键帽","c2":299,"c3":1})
                .as_object()
                .unwrap()
                .clone(),
            json!({"id":"r2","c1":"4K 显示器","c2":1899,"c3":2})
                .as_object()
                .unwrap()
                .clone(),
        ];
        let md = spec.to_document();
        assert!(md.contains("title=订单明细"));
        assert!(md.contains("={单价} * {数量}"));
        let back = TableSpec::parse_document(&md).expect("parse back");
        assert_eq!(back.template, "cus");
        assert_eq!(back.title, "订单明细");
        assert_eq!(back.columns.len(), 4);
        assert_eq!(back.columns[3].ty, "calc");
        assert_eq!(back.columns[3].formula, "{单价} * {数量}");
        assert_eq!(back.rows.len(), 2);
    }

    #[test]
    fn legacy_fence_is_readable_and_upgraded() {
        let spec = legacy_task_spec();
        let legacy = format!("```livetable\n{}\n```", spec.to_json());
        let parsed = TableSpec::parse_document(&legacy).unwrap();
        assert_eq!(parsed.rows.len(), 10);
        let upgraded = parsed.to_document();
        assert!(upgraded.contains("^ live-table template=task"));
        assert!(!upgraded.contains("```"));
    }
}
