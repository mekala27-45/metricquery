//! Deterministic question planner.
//!
//! A question resolves against the semantic model only: one declared
//! metric, at most one declared dimension, declared named filters, and
//! explicit filter values that exist in the data. Anything outside that
//! surface is refused with a named reason instead of guessed. The same
//! question always plans to the same query plan.

use crate::csv::Table;
use crate::model::{Aggregation, Dimension, Filter, FilterOp, FilterValue, Metric, SemanticModel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    Desc,
    Asc,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueryPlan {
    pub metric: String,
    pub dimension: Option<String>,
    pub filters: Vec<Filter>,
    pub named_filters: Vec<String>,
    pub sort: SortOrder,
    pub limit: Option<usize>,
    pub share: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalKind {
    Unsupported,
    Ambiguous,
    Unsafe,
}

impl RefusalKind {
    pub fn label(&self) -> &'static str {
        match self {
            RefusalKind::Unsupported => "unsupported",
            RefusalKind::Ambiguous => "ambiguous",
            RefusalKind::Unsafe => "unsafe",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub kind: RefusalKind,
    pub reason: String,
}

fn refuse(kind: RefusalKind, reason: impl Into<String>) -> Refusal {
    Refusal {
        kind,
        reason: reason.into(),
    }
}

const UNSAFE_WORDS: &[&str] = &[
    "delete", "drop table", "insert", "update", "truncate", "alter", "create table", "grant", "revoke",
    "copy", "attach", "pragma", "vacuum", "replace into", "merge into",
];

const UNSUPPORTED_WORDS: &[&str] = &[
    "forecast", "predict", "prediction", "why", "cause", "caused", "correlation", "median",
    "percentile", "growth rate", "year over year", "next month", "next quarter", "will be",
];

/// Normalize a question to lowercase words with punctuation removed.
pub fn normalize(question: &str) -> String {
    let mut out = String::new();
    for ch in question.to_lowercase().chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '.' || ch == '=' || ch == '>' || ch == '<' {
            out.push(ch);
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn contains_phrase(text: &str, phrase: &str) -> bool {
    let padded = format!(" {} ", text);
    padded.contains(&format!(" {} ", phrase))
}

fn remove_phrase(text: &str, phrase: &str) -> String {
    let padded = format!(" {} ", text);
    let replaced = padded.replacen(&format!(" {} ", phrase), " ", 1);
    replaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Match phrases longest first across owners. Returns matched owners with
/// the phrase that matched, and the text with matched phrases removed.
fn match_phrases<'a, T>(
    text: &str,
    owners: &[(&'a T, Vec<String>)],
    name_of: impl Fn(&T) -> &str,
) -> (Vec<(&'a T, String)>, String) {
    let mut candidates: Vec<(&T, String)> = Vec::new();
    for (owner, phrases) in owners {
        for phrase in phrases {
            candidates.push((owner, phrase.clone()));
        }
    }
    candidates.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    let mut remaining = text.to_string();
    let mut matched: Vec<(&T, String)> = Vec::new();
    for (owner, phrase) in candidates {
        if matched.iter().any(|(o, _)| name_of(o) == name_of(owner)) {
            continue;
        }
        if contains_phrase(&remaining, &phrase) {
            remaining = remove_phrase(&remaining, &phrase);
            matched.push((owner, phrase));
        }
    }
    (matched, remaining)
}

pub fn plan_question(
    model: &SemanticModel,
    table: &Table,
    question: &str,
) -> Result<QueryPlan, Refusal> {
    let text = normalize(question);
    if text.is_empty() {
        return Err(refuse(RefusalKind::Unsupported, "empty question"));
    }
    for word in UNSAFE_WORDS {
        if contains_phrase(&text, word) {
            return Err(refuse(
                RefusalKind::Unsafe,
                format!("question asks for a write or schema change: {}", word),
            ));
        }
    }
    for word in UNSUPPORTED_WORDS {
        if contains_phrase(&text, word) {
            return Err(refuse(
                RefusalKind::Unsupported,
                format!("question needs analysis outside the metric layer: {}", word),
            ));
        }
    }

    // Named filters first: their phrases may contain metric words.
    let named_owners: Vec<(&crate::model::NamedFilter, Vec<String>)> = model
        .named_filters
        .iter()
        .map(|f| (f, f.phrases()))
        .collect();
    let (named_matched, after_named) = match_phrases(&text, &named_owners, |f| &f.name);
    let mut filters: Vec<Filter> = named_matched.iter().map(|(f, _)| f.filter.clone()).collect();
    let named_filters: Vec<String> = named_matched.iter().map(|(f, _)| f.name.clone()).collect();

    // Metric: exactly one may match.
    let metric_owners: Vec<(&Metric, Vec<String>)> =
        model.metrics.iter().map(|m| (m, m.phrases())).collect();
    let (metric_matched, after_metric) = match_phrases(&after_named, &metric_owners, |m| &m.name);
    if metric_matched.is_empty() {
        return Err(refuse(
            RefusalKind::Unsupported,
            "no declared metric matches the question",
        ));
    }
    if metric_matched.len() > 1 {
        let names: Vec<&str> = metric_matched.iter().map(|(m, _)| m.name.as_str()).collect();
        return Err(refuse(
            RefusalKind::Ambiguous,
            format!("question names more than one metric: {}", names.join(", ")),
        ));
    }
    let metric = metric_matched[0].0;

    // Aggregation words must agree with the metric definition.
    for (word, aggregation) in [
        ("total", Aggregation::Sum),
        ("average", Aggregation::Avg),
        ("mean", Aggregation::Avg),
        ("sum", Aggregation::Sum),
    ] {
        if contains_phrase(&after_metric, word) && metric.aggregation != aggregation {
            return Err(refuse(
                RefusalKind::Unsupported,
                format!(
                    "metric {} is defined as {} and cannot be re-aggregated as {}",
                    metric.name,
                    metric.aggregation.word(),
                    word
                ),
            ));
        }
    }

    // Explicit equality filters leave the text before dimension matching
    // so "region is east" filters instead of grouping by region.
    let (equality_filters, after_equality) = extract_equality_filters(model, table, &after_metric)?;

    // Dimension: at most one may match.
    let dimension_owners: Vec<(&Dimension, Vec<String>)> = model
        .dimensions
        .iter()
        .map(|d| (d, d.phrases()))
        .collect();
    let (dimension_matched, after_dimension) =
        match_phrases(&after_equality, &dimension_owners, |d| &d.name);
    if dimension_matched.len() > 1 {
        let names: Vec<&str> = dimension_matched.iter().map(|(d, _)| d.name.as_str()).collect();
        return Err(refuse(
            RefusalKind::Ambiguous,
            format!("question names more than one dimension: {}", names.join(", ")),
        ));
    }
    let dimension = dimension_matched.first().map(|(d, _)| d.name.clone());

    let share = contains_phrase(&after_dimension, "share")
        || contains_phrase(&after_dimension, "percentage")
        || contains_phrase(&after_dimension, "percent");
    if share && dimension.is_none() {
        return Err(refuse(
            RefusalKind::Unsupported,
            "share needs a dimension to split by",
        ));
    }

    // Limit and sort.
    let mut limit: Option<usize> = None;
    let words: Vec<&str> = after_dimension.split_whitespace().collect();
    for window in words.windows(2) {
        if window[0] == "top" || window[0] == "first" || window[0] == "limit" {
            if let Ok(n) = window[1].parse::<usize>() {
                if n == 0 || n > model.max_limit {
                    return Err(refuse(
                        RefusalKind::Unsupported,
                        format!("limit {} is outside 1 to {}", n, model.max_limit),
                    ));
                }
                limit = Some(n);
            }
        }
    }
    let mut sort = SortOrder::Desc;
    if contains_phrase(&after_dimension, "lowest")
        || contains_phrase(&after_dimension, "smallest")
        || contains_phrase(&after_dimension, "ascending")
        || contains_phrase(&after_dimension, "bottom")
    {
        sort = SortOrder::Asc;
    }
    if let Some(dim_name) = &dimension {
        if let Some(dim) = model.dimension(dim_name) {
            if dim.is_time() {
                sort = SortOrder::Asc;
            }
        }
    }

    // Explicit filters: column comparisons and bare dimension values.
    let mut explicit = equality_filters;
    explicit.extend(explicit_filters(model, table, &after_dimension, &dimension)?);
    for filter in explicit {
        if !filters.contains(&filter) {
            filters.push(filter);
        }
    }

    Ok(QueryPlan {
        metric: metric.name.clone(),
        dimension,
        filters,
        named_filters,
        sort,
        limit,
        share,
    })
}

/// Pull "column is value" spans out of the text as filters.
fn extract_equality_filters(
    model: &SemanticModel,
    table: &Table,
    text: &str,
) -> Result<(Vec<Filter>, String), Refusal> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut filters: Vec<Filter> = Vec::new();
    let mut kept: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let is_equality = model.column(words[i]).is_some()
            && matches!(words.get(i + 1).copied(), Some("is") | Some("equals") | Some("="))
            && words.get(i + 2).is_some();
        if is_equality {
            let column = model.column(words[i]).expect("checked above");
            let raw = words[i + 2];
            let value = table
                .distinct_values(&column.name)
                .into_iter()
                .find(|v| v.to_lowercase() == raw);
            match value {
                Some(found) => filters.push(Filter {
                    column: column.name.clone(),
                    op: FilterOp::Eq,
                    value: FilterValue::Text(found),
                }),
                None => {
                    return Err(refuse(
                        RefusalKind::Unsupported,
                        format!("value {} does not exist in column {}", raw, column.name),
                    ))
                }
            }
            i += 3;
        } else {
            kept.push(words[i]);
            i += 1;
        }
    }
    Ok((filters, kept.join(" ")))
}

fn explicit_filters(
    model: &SemanticModel,
    table: &Table,
    text: &str,
    dimension: &Option<String>,
) -> Result<Vec<Filter>, Refusal> {
    let mut filters: Vec<Filter> = Vec::new();
    let words: Vec<&str> = text.split_whitespace().collect();

    // Numeric comparisons: "amount over 100", "quantity at least 2",
    // "amount >= 200".
    let mut i = 0;
    while i < words.len() {
        let column = model.column(words[i]);
        if let Some(column) = column {
            if column.kind.is_numeric() {
                let rest = &words[i + 1..];
                let parsed: Option<(FilterOp, usize)> = match rest.first().copied() {
                    Some("over") | Some("above") | Some(">") => Some((FilterOp::Gt, 1)),
                    Some("under") | Some("below") | Some("<") => Some((FilterOp::Lt, 1)),
                    Some(">=") => Some((FilterOp::Gte, 1)),
                    Some("<=") => Some((FilterOp::Lte, 1)),
                    Some("at") if rest.get(1) == Some(&"least") => Some((FilterOp::Gte, 2)),
                    Some("at") if rest.get(1) == Some(&"most") => Some((FilterOp::Lte, 2)),
                    _ => None,
                };
                if let Some((op, skip)) = parsed {
                    if let Some(raw) = rest.get(skip) {
                        if let Ok(value) = raw.parse::<f64>() {
                            filters.push(Filter {
                                column: column.name.clone(),
                                op,
                                value: FilterValue::Number(value),
                            });
                        }
                    }
                }
            }
            // Text equality: "region is west", "status equals completed".
            if matches!(words.get(i + 1).copied(), Some("is") | Some("equals") | Some("=")) {
                if let Some(raw) = words.get(i + 2) {
                    let value = table
                        .distinct_values(&column.name)
                        .into_iter()
                        .find(|v| v.to_lowercase() == *raw);
                    match value {
                        Some(found) => filters.push(Filter {
                            column: column.name.clone(),
                            op: FilterOp::Eq,
                            value: FilterValue::Text(found),
                        }),
                        None => {
                            return Err(refuse(
                                RefusalKind::Unsupported,
                                format!("value {} does not exist in column {}", raw, column.name),
                            ))
                        }
                    }
                }
            }
        }
        i += 1;
    }

    // Bare dimension values: "revenue in west", "revenue for online".
    // A value that exists under two dimensions is ambiguous, and the
    // grouping dimension itself never doubles as a filter.
    let mut value_owners: Vec<(String, String)> = Vec::new(); // value, dimension name
    for dim in &model.dimensions {
        if dim.is_time() {
            continue;
        }
        for value in table.distinct_values(&dim.column) {
            value_owners.push((value.to_lowercase(), dim.name.clone()));
        }
    }
    let mut seen_values: Vec<String> = Vec::new();
    for word in &words {
        let owners: Vec<&String> = value_owners
            .iter()
            .filter(|(value, _)| value == word)
            .map(|(_, dim)| dim)
            .collect();
        if owners.is_empty() || seen_values.contains(&word.to_string()) {
            continue;
        }
        seen_values.push(word.to_string());
        let mut unique: Vec<&String> = Vec::new();
        for owner in &owners {
            if !unique.contains(owner) {
                unique.push(owner);
            }
        }
        if unique.len() > 1 {
            return Err(refuse(
                RefusalKind::Ambiguous,
                format!(
                    "value {} exists under dimensions {}",
                    word,
                    unique
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        }
        let dim_name = unique[0].clone();
        if dimension.as_deref() == Some(dim_name.as_str()) {
            continue;
        }
        if let Some(dim) = model.dimension(&dim_name) {
            let found = table
                .distinct_values(&dim.column)
                .into_iter()
                .find(|v| v.to_lowercase() == *word)
                .unwrap_or_else(|| word.to_string());
            let filter = Filter {
                column: dim.column.clone(),
                op: FilterOp::Eq,
                value: FilterValue::Text(found),
            };
            if !filters.contains(&filter) {
                filters.push(filter);
            }
        }
    }
    Ok(filters)
}
