//! Semantic metric layer.
//!
//! A model config declares one base table, its columns, governed metrics
//! with fixed aggregations, dimensions questions may group by, named
//! filters, and the only tables a join may touch. Questions can only ask
//! for what the model declares, so every metric definition lives in one
//! reviewed place instead of inside each question.

use crate::json::Json;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnType {
    Int,
    Float,
    Text,
    Date,
}

impl ColumnType {
    pub fn is_numeric(&self) -> bool {
        matches!(self, ColumnType::Int | ColumnType::Float)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    pub kind: ColumnType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aggregation {
    Sum,
    Avg,
    Count,
    CountDistinct,
    Min,
    Max,
}

impl Aggregation {
    pub fn sql_name(&self) -> &'static str {
        match self {
            Aggregation::Sum => "SUM",
            Aggregation::Avg => "AVG",
            Aggregation::Count | Aggregation::CountDistinct => "COUNT",
            Aggregation::Min => "MIN",
            Aggregation::Max => "MAX",
        }
    }

    pub fn word(&self) -> &'static str {
        match self {
            Aggregation::Sum => "total",
            Aggregation::Avg => "average",
            Aggregation::Count | Aggregation::CountDistinct => "count",
            Aggregation::Min => "minimum",
            Aggregation::Max => "maximum",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Metric {
    pub name: String,
    pub label: String,
    pub aggregation: Aggregation,
    pub column: String,
    pub synonyms: Vec<String>,
    pub unit: Option<String>,
}

impl Metric {
    /// Every phrase a question may use for this metric, longest first.
    pub fn phrases(&self) -> Vec<String> {
        let mut phrases: Vec<String> = self.synonyms.clone();
        phrases.push(self.name.replace('_', " "));
        phrases.push(self.label.to_lowercase());
        phrases.sort_by(|a, b| b.len().cmp(&a.len()));
        phrases.dedup();
        phrases
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dimension {
    pub name: String,
    pub label: String,
    pub column: String,
    pub synonyms: Vec<String>,
    pub time_grain: Option<String>,
}

impl Dimension {
    pub fn is_time(&self) -> bool {
        self.time_grain.is_some()
    }

    pub fn phrases(&self) -> Vec<String> {
        let mut phrases: Vec<String> = self.synonyms.clone();
        phrases.push(self.name.replace('_', " "));
        phrases.push(self.label.to_lowercase());
        // Plural form so "top 3 regions" resolves to the region dimension.
        phrases.push(format!("{}s", self.name.replace('_', " ")));
        phrases.sort_by(|a, b| b.len().cmp(&a.len()));
        phrases.dedup();
        phrases
    }

    /// Group key for one raw cell value. Month grain keeps YYYY-MM.
    pub fn group_key(&self, raw: &str) -> String {
        match self.time_grain.as_deref() {
            Some("month") => raw.chars().take(7).collect(),
            Some("year") => raw.chars().take(4).collect(),
            _ => raw.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterOp {
    Eq,
    NotEq,
    Gt,
    Gte,
    Lt,
    Lte,
}

impl FilterOp {
    pub fn sql(&self) -> &'static str {
        match self {
            FilterOp::Eq => "=",
            FilterOp::NotEq => "<>",
            FilterOp::Gt => ">",
            FilterOp::Gte => ">=",
            FilterOp::Lt => "<",
            FilterOp::Lte => "<=",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FilterValue {
    Text(String),
    Number(f64),
}

impl FilterValue {
    pub fn sql_literal(&self) -> String {
        match self {
            FilterValue::Text(s) => format!("'{}'", s.replace('\'', "''")),
            FilterValue::Number(n) => crate::json::format_number(*n),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Filter {
    pub column: String,
    pub op: FilterOp,
    pub value: FilterValue,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NamedFilter {
    pub name: String,
    pub synonyms: Vec<String>,
    pub filter: Filter,
}

impl NamedFilter {
    pub fn phrases(&self) -> Vec<String> {
        let mut phrases: Vec<String> = self.synonyms.clone();
        phrases.push(self.name.replace('_', " "));
        phrases.sort_by(|a, b| b.len().cmp(&a.len()));
        phrases.dedup();
        phrases
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SemanticModel {
    pub name: String,
    pub table: String,
    pub columns: Vec<Column>,
    pub metrics: Vec<Metric>,
    pub dimensions: Vec<Dimension>,
    pub named_filters: Vec<NamedFilter>,
    pub allowed_joins: Vec<String>,
    pub max_limit: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelError {
    pub message: String,
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "model error: {}", self.message)
    }
}

impl std::error::Error for ModelError {}

fn err(message: impl Into<String>) -> ModelError {
    ModelError {
        message: message.into(),
    }
}

impl SemanticModel {
    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.name == name)
    }

    pub fn metric(&self, name: &str) -> Option<&Metric> {
        self.metrics.iter().find(|m| m.name == name)
    }

    pub fn dimension(&self, name: &str) -> Option<&Dimension> {
        self.dimensions.iter().find(|d| d.name == name)
    }

    pub fn allowed_tables(&self) -> Vec<String> {
        let mut tables = vec![self.table.clone()];
        tables.extend(self.allowed_joins.clone());
        tables
    }

    pub fn from_json_text(text: &str) -> Result<SemanticModel, ModelError> {
        let value = crate::json::parse(text).map_err(|e| err(e.to_string()))?;
        SemanticModel::from_json(&value)
    }

    pub fn from_json(value: &Json) -> Result<SemanticModel, ModelError> {
        let name = req_str(value, "name")?;
        let table = req_str(value, "table")?;
        let max_limit = value
            .get("max_limit")
            .and_then(|v| v.as_number())
            .map(|n| n as usize)
            .unwrap_or(1000);

        let mut columns = Vec::new();
        for item in req_array(value, "columns")? {
            let kind = match req_str(item, "type")?.as_str() {
                "int" => ColumnType::Int,
                "float" => ColumnType::Float,
                "text" => ColumnType::Text,
                "date" => ColumnType::Date,
                other => return Err(err(format!("unknown column type {}", other))),
            };
            columns.push(Column {
                name: req_str(item, "name")?,
                kind,
            });
        }

        let mut metrics = Vec::new();
        for item in req_array(value, "metrics")? {
            let aggregation = match req_str(item, "aggregation")?.as_str() {
                "sum" => Aggregation::Sum,
                "avg" => Aggregation::Avg,
                "count" => Aggregation::Count,
                "count_distinct" => Aggregation::CountDistinct,
                "min" => Aggregation::Min,
                "max" => Aggregation::Max,
                other => return Err(err(format!("unknown aggregation {}", other))),
            };
            metrics.push(Metric {
                name: req_str(item, "name")?,
                label: req_str(item, "label")?,
                aggregation,
                column: req_str(item, "column")?,
                synonyms: opt_str_list(item, "synonyms"),
                unit: item.get("unit").and_then(|v| v.as_str()).map(|s| s.to_string()),
            });
        }

        let mut dimensions = Vec::new();
        for item in req_array(value, "dimensions")? {
            dimensions.push(Dimension {
                name: req_str(item, "name")?,
                label: req_str(item, "label")?,
                column: req_str(item, "column")?,
                synonyms: opt_str_list(item, "synonyms"),
                time_grain: item
                    .get("time_grain")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
            });
        }

        let mut named_filters = Vec::new();
        if let Some(items) = value.get("named_filters").and_then(|v| v.as_array()) {
            for item in items {
                named_filters.push(NamedFilter {
                    name: req_str(item, "name")?,
                    synonyms: opt_str_list(item, "synonyms"),
                    filter: parse_filter(item)?,
                });
            }
        }

        let model = SemanticModel {
            name,
            table,
            columns,
            metrics,
            dimensions,
            named_filters,
            allowed_joins: opt_str_list(value, "allowed_joins"),
            max_limit,
        };
        model.validate()?;
        Ok(model)
    }

    /// Structural checks a config must pass before any question runs.
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.columns.is_empty() {
            return Err(err("model declares no columns"));
        }
        if self.metrics.is_empty() {
            return Err(err("model declares no metrics"));
        }
        let mut seen: Vec<String> = Vec::new();
        for column in &self.columns {
            if seen.contains(&column.name) {
                return Err(err(format!("duplicate column {}", column.name)));
            }
            seen.push(column.name.clone());
        }
        for metric in &self.metrics {
            let column = self
                .column(&metric.column)
                .ok_or_else(|| err(format!("metric {} uses unknown column {}", metric.name, metric.column)))?;
            if matches!(metric.aggregation, Aggregation::Sum | Aggregation::Avg) && !column.kind.is_numeric() {
                return Err(err(format!(
                    "metric {} aggregates non numeric column {}",
                    metric.name, metric.column
                )));
            }
        }
        for dimension in &self.dimensions {
            let column = self.column(&dimension.column).ok_or_else(|| {
                err(format!(
                    "dimension {} uses unknown column {}",
                    dimension.name, dimension.column
                ))
            })?;
            if let Some(grain) = &dimension.time_grain {
                if !matches!(grain.as_str(), "month" | "year") {
                    return Err(err(format!("dimension {} has unknown time grain {}", dimension.name, grain)));
                }
                if column.kind != ColumnType::Date {
                    return Err(err(format!(
                        "dimension {} has a time grain on non date column {}",
                        dimension.name, dimension.column
                    )));
                }
            }
        }
        for named in &self.named_filters {
            if self.column(&named.filter.column).is_none() {
                return Err(err(format!(
                    "named filter {} uses unknown column {}",
                    named.name, named.filter.column
                )));
            }
        }
        // A phrase may name only one metric, otherwise questions using it
        // could never resolve without guessing.
        let mut phrases: Vec<(String, String)> = Vec::new();
        for metric in &self.metrics {
            for phrase in metric.phrases() {
                if let Some((_, owner)) = phrases.iter().find(|(p, _)| *p == phrase) {
                    if *owner != metric.name {
                        return Err(err(format!(
                            "phrase {} is claimed by metrics {} and {}",
                            phrase, owner, metric.name
                        )));
                    }
                } else {
                    phrases.push((phrase, metric.name.clone()));
                }
            }
        }
        Ok(())
    }

    /// One line per declared item, for the model command and docs.
    pub fn summary_lines(&self) -> Vec<String> {
        let mut lines = vec![format!("model {} on table {}", self.name, self.table)];
        for metric in &self.metrics {
            lines.push(format!(
                "metric {} = {}({}) label {}",
                metric.name,
                metric.aggregation.sql_name().to_lowercase(),
                metric.column,
                metric.label
            ));
        }
        for dimension in &self.dimensions {
            let grain = dimension
                .time_grain
                .as_ref()
                .map(|g| format!(" grain {}", g))
                .unwrap_or_default();
            lines.push(format!(
                "dimension {} on column {}{}",
                dimension.name, dimension.column, grain
            ));
        }
        for named in &self.named_filters {
            lines.push(format!(
                "named filter {} = {} {} {}",
                named.name,
                named.filter.column,
                named.filter.op.sql(),
                named.filter.value.sql_literal()
            ));
        }
        if !self.allowed_joins.is_empty() {
            lines.push(format!("allowed joins {}", self.allowed_joins.join(", ")));
        }
        lines
    }
}

fn parse_filter(item: &Json) -> Result<Filter, ModelError> {
    let op = match req_str(item, "op")?.as_str() {
        "=" | "eq" => FilterOp::Eq,
        "<>" | "!=" | "not_eq" => FilterOp::NotEq,
        ">" | "gt" => FilterOp::Gt,
        ">=" | "gte" => FilterOp::Gte,
        "<" | "lt" => FilterOp::Lt,
        "<=" | "lte" => FilterOp::Lte,
        other => return Err(err(format!("unknown filter operator {}", other))),
    };
    let raw = item.get("value").ok_or_else(|| err("filter is missing value"))?;
    let value = match raw {
        Json::String(s) => FilterValue::Text(s.clone()),
        Json::Number(n) => FilterValue::Number(*n),
        _ => return Err(err("filter value must be text or number")),
    };
    Ok(Filter {
        column: req_str(item, "column")?,
        op,
        value,
    })
}

fn req_str(value: &Json, key: &str) -> Result<String, ModelError> {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| err(format!("missing text field {}", key)))
}

fn req_array<'a>(value: &'a Json, key: &str) -> Result<&'a Vec<Json>, ModelError> {
    value
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| err(format!("missing array field {}", key)))
}

fn opt_str_list(value: &Json, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(|s| s.to_lowercase()))
                .collect()
        })
        .unwrap_or_default()
}
