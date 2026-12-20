//! In-memory execution with independent recomputation.
//!
//! The first pass groups filtered rows in a hash map. The verification
//! pass sorts the same filtered rows by group key and folds them in
//! order, a different algorithm over the same inputs. A result ships
//! only when both passes agree group by group.

use crate::csv::Table;
use crate::model::{Aggregation, Filter, FilterOp, FilterValue, SemanticModel};
use crate::planner::{QueryPlan, SortOrder};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct ResultRow {
    pub group: Option<String>,
    pub value: f64,
    pub share: Option<f64>,
    pub row_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueryResult {
    pub metric: String,
    pub dimension: Option<String>,
    pub rows: Vec<ResultRow>,
    pub rows_scanned: usize,
    pub rows_matched: usize,
    pub verified: bool,
    pub verification_note: String,
}

#[derive(Default, Clone)]
struct Accumulator {
    sum: f64,
    count: usize,
    distinct: HashSet<String>,
    min: f64,
    max: f64,
}

impl Accumulator {
    fn new() -> Self {
        Accumulator {
            sum: 0.0,
            count: 0,
            distinct: HashSet::new(),
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }

    fn add(&mut self, raw: &str) {
        self.count += 1;
        self.distinct.insert(raw.to_string());
        if let Ok(value) = raw.parse::<f64>() {
            self.sum += value;
            if value < self.min {
                self.min = value;
            }
            if value > self.max {
                self.max = value;
            }
        }
    }

    fn finish(&self, aggregation: Aggregation) -> f64 {
        match aggregation {
            Aggregation::Sum => self.sum,
            Aggregation::Avg => {
                if self.count == 0 {
                    0.0
                } else {
                    self.sum / self.count as f64
                }
            }
            Aggregation::Count => self.count as f64,
            Aggregation::CountDistinct => self.distinct.len() as f64,
            Aggregation::Min => {
                if self.count == 0 {
                    0.0
                } else {
                    self.min
                }
            }
            Aggregation::Max => {
                if self.count == 0 {
                    0.0
                } else {
                    self.max
                }
            }
        }
    }
}

fn row_matches(table: &Table, row: &[String], filters: &[Filter]) -> bool {
    for filter in filters {
        let idx = match table.column_index(&filter.column) {
            Some(idx) => idx,
            None => return false,
        };
        let cell = row.get(idx).map(|s| s.as_str()).unwrap_or("");
        let matched = match &filter.value {
            FilterValue::Text(expected) => match filter.op {
                FilterOp::Eq => cell == expected,
                FilterOp::NotEq => cell != expected,
                _ => false,
            },
            FilterValue::Number(expected) => match cell.parse::<f64>() {
                Ok(actual) => match filter.op {
                    FilterOp::Eq => (actual - expected).abs() < 1e-9,
                    FilterOp::NotEq => (actual - expected).abs() >= 1e-9,
                    FilterOp::Gt => actual > *expected,
                    FilterOp::Gte => actual >= *expected,
                    FilterOp::Lt => actual < *expected,
                    FilterOp::Lte => actual <= *expected,
                },
                Err(_) => false,
            },
        };
        if !matched {
            return false;
        }
    }
    true
}

struct Prepared<'a> {
    metric_column: usize,
    dimension_column: Option<usize>,
    matched: Vec<&'a Vec<String>>,
}

fn prepare<'a>(model: &SemanticModel, table: &'a Table, plan: &QueryPlan) -> Prepared<'a> {
    let metric = model.metric(&plan.metric).expect("plan metric exists");
    let metric_column = table.column_index(&metric.column).unwrap_or(0);
    let dimension_column = plan
        .dimension
        .as_ref()
        .and_then(|name| model.dimension(name))
        .and_then(|dim| table.column_index(&dim.column));
    let matched: Vec<&Vec<String>> = table
        .rows
        .iter()
        .filter(|row| row_matches(table, row, &plan.filters))
        .collect();
    Prepared {
        metric_column,
        dimension_column,
        matched,
    }
}

fn group_key(model: &SemanticModel, plan: &QueryPlan, prepared: &Prepared, row: &[String]) -> Option<String> {
    let dim_name = plan.dimension.as_ref()?;
    let dim = model.dimension(dim_name)?;
    let idx = prepared.dimension_column?;
    let raw = row.get(idx).map(|s| s.as_str()).unwrap_or("");
    Some(dim.group_key(raw))
}

/// First pass: hash grouping in row order.
fn execute_hash(model: &SemanticModel, table: &Table, plan: &QueryPlan) -> BTreeMap<Option<String>, Accumulator> {
    let prepared = prepare(model, table, plan);
    let mut groups: HashMap<Option<String>, Accumulator> = HashMap::new();
    for row in &prepared.matched {
        let key = group_key(model, plan, &prepared, row);
        let raw = row.get(prepared.metric_column).map(|s| s.as_str()).unwrap_or("");
        groups.entry(key).or_insert_with(Accumulator::new).add(raw);
    }
    if groups.is_empty() && plan.dimension.is_none() {
        groups.insert(None, Accumulator::new());
    }
    groups.into_iter().collect()
}

/// Verification pass: sort matched rows by group key, then fold runs.
fn execute_sorted(model: &SemanticModel, table: &Table, plan: &QueryPlan) -> BTreeMap<Option<String>, Accumulator> {
    let prepared = prepare(model, table, plan);
    let mut keyed: Vec<(Option<String>, &Vec<String>)> = prepared
        .matched
        .iter()
        .map(|row| (group_key(model, plan, &prepared, row), *row))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let mut groups: BTreeMap<Option<String>, Accumulator> = BTreeMap::new();
    let mut current: Option<(Option<String>, Accumulator)> = None;
    for (key, row) in keyed {
        let raw = row.get(prepared.metric_column).map(|s| s.as_str()).unwrap_or("");
        match &mut current {
            Some((current_key, acc)) if *current_key == key => acc.add(raw),
            _ => {
                if let Some((done_key, done_acc)) = current.take() {
                    groups.insert(done_key, done_acc);
                }
                let mut acc = Accumulator::new();
                acc.add(raw);
                current = Some((key, acc));
            }
        }
    }
    if let Some((done_key, done_acc)) = current.take() {
        groups.insert(done_key, done_acc);
    }
    if groups.is_empty() && plan.dimension.is_none() {
        groups.insert(None, Accumulator::new());
    }
    groups
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

pub fn execute(model: &SemanticModel, table: &Table, plan: &QueryPlan) -> QueryResult {
    let metric = model.metric(&plan.metric).expect("plan metric exists");
    let prepared = prepare(model, table, plan);
    let first = execute_hash(model, table, plan);
    let second = execute_sorted(model, table, plan);

    let mut verified = first.len() == second.len();
    let mut note = String::new();
    if verified {
        for (key, acc) in &first {
            match second.get(key) {
                Some(other)
                    if acc.count == other.count
                        && close(acc.finish(metric.aggregation), other.finish(metric.aggregation)) => {}
                _ => {
                    verified = false;
                    note = format!("group {:?} disagrees between passes", key);
                    break;
                }
            }
        }
    } else {
        note = "group counts disagree between passes".to_string();
    }
    if verified {
        note = format!(
            "hash grouping and sorted fold agree on {} group(s) over {} matched row(s)",
            first.len(),
            prepared.matched.len()
        );
    }

    let total: f64 = first.values().map(|acc| acc.finish(metric.aggregation)).sum();
    let mut rows: Vec<ResultRow> = first
        .iter()
        .map(|(key, acc)| {
            let value = acc.finish(metric.aggregation);
            ResultRow {
                group: key.clone(),
                value,
                share: if plan.share && total != 0.0 {
                    Some(value / total)
                } else {
                    None
                },
                row_count: acc.count,
            }
        })
        .collect();

    let is_time = plan
        .dimension
        .as_ref()
        .and_then(|name| model.dimension(name))
        .map(|dim| dim.is_time())
        .unwrap_or(false);
    if is_time {
        rows.sort_by(|a, b| a.group.cmp(&b.group));
    } else if plan.dimension.is_some() {
        rows.sort_by(|a, b| {
            let by_value = match plan.sort {
                SortOrder::Desc => b.value.partial_cmp(&a.value).unwrap_or(std::cmp::Ordering::Equal),
                SortOrder::Asc => a.value.partial_cmp(&b.value).unwrap_or(std::cmp::Ordering::Equal),
            };
            by_value.then_with(|| a.group.cmp(&b.group))
        });
    }
    if let Some(limit) = plan.limit {
        rows.truncate(limit);
    }

    QueryResult {
        metric: plan.metric.clone(),
        dimension: plan.dimension.clone(),
        rows,
        rows_scanned: table.rows.len(),
        rows_matched: prepared.matched.len(),
        verified,
        verification_note: note,
    }
}
