//! Governed SQL text and the allowlist guard.
//!
//! The planner emits SQL from the semantic model only. The guard then
//! checks any SQL text, planned or hand written, against the model:
//! one SELECT statement, declared tables and columns only, joins only
//! to declared tables, allowlisted functions, no comments, no writes,
//! no external reads, and a bounded limit.

use crate::model::{Aggregation, SemanticModel};
use crate::planner::{QueryPlan, SortOrder};

/// SQL text for a resolved plan. Identifiers come from the model, filter
/// literals are escaped, and the limit is bounded by the model.
pub fn plan_to_sql(model: &SemanticModel, plan: &QueryPlan) -> String {
    let metric = model.metric(&plan.metric).expect("plan metric exists");
    let aggregate = match metric.aggregation {
        Aggregation::CountDistinct => format!("COUNT(DISTINCT {})", metric.column),
        other => format!("{}({})", other.sql_name(), metric.column),
    };
    let mut select_parts: Vec<String> = Vec::new();
    let dimension = plan.dimension.as_ref().and_then(|name| model.dimension(name));
    if let Some(dim) = dimension {
        match dim.time_grain.as_deref() {
            Some("month") => select_parts.push(format!("substr({}, 1, 7) AS {}", dim.column, dim.name)),
            Some("year") => select_parts.push(format!("substr({}, 1, 4) AS {}", dim.column, dim.name)),
            _ => select_parts.push(dim.column.clone()),
        }
    }
    select_parts.push(format!("{} AS {}", aggregate, metric.name));
    if plan.share {
        select_parts.push(format!(
            "{} * 1.0 / SUM({}) OVER () AS {}_share",
            aggregate, aggregate, metric.name
        ));
    }
    let mut sql = format!("SELECT {} FROM {}", select_parts.join(", "), model.table);
    if !plan.filters.is_empty() {
        let clauses: Vec<String> = plan
            .filters
            .iter()
            .map(|f| format!("{} {} {}", f.column, f.op.sql(), f.value.sql_literal()))
            .collect();
        sql.push_str(&format!(" WHERE {}", clauses.join(" AND ")));
    }
    if let Some(dim) = dimension {
        sql.push_str(&format!(" GROUP BY {}", dim.name));
        if dim.is_time() {
            sql.push_str(&format!(" ORDER BY {} ASC", dim.name));
        } else {
            let direction = match plan.sort {
                SortOrder::Desc => "DESC",
                SortOrder::Asc => "ASC",
            };
            sql.push_str(&format!(" ORDER BY {} {}", metric.name, direction));
        }
    }
    if let Some(limit) = plan.limit {
        sql.push_str(&format!(" LIMIT {}", limit.min(model.max_limit)));
    }
    sql
}

#[derive(Debug, Clone, PartialEq)]
pub struct GuardVerdict {
    pub allowed: bool,
    pub reasons: Vec<String>,
}

const BLOCKED_KEYWORDS: &[&str] = &[
    "insert", "update", "delete", "drop", "alter", "create", "truncate", "grant", "revoke",
    "copy", "attach", "detach", "pragma", "vacuum", "replace", "merge", "call", "union",
    "intersect", "except", "with", "into", "values", "returning",
];

const ALLOWED_FUNCTIONS: &[&str] = &["sum", "avg", "count", "min", "max", "substr", "round", "coalesce"];

const SQL_KEYWORDS: &[&str] = &[
    "select", "from", "where", "group", "by", "order", "asc", "desc", "limit", "and", "or",
    "not", "null", "is", "in", "like", "between", "as", "distinct", "over", "join", "left",
    "right", "inner", "outer", "full", "cross", "on", "having", "case", "when", "then",
    "else", "end",
];

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    Number(String),
    Literal(String),
    Symbol(char),
}

fn tokenize(sql: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = sql.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch == '-' && chars.get(i + 1) == Some(&'-') {
            return Err("comments are not allowed".to_string());
        }
        if ch == '/' && chars.get(i + 1) == Some(&'*') {
            return Err("comments are not allowed".to_string());
        }
        if ch == '#' {
            return Err("comments are not allowed".to_string());
        }
        if ch == '\'' {
            let mut literal = String::new();
            i += 1;
            loop {
                match chars.get(i) {
                    None => return Err("unterminated string literal".to_string()),
                    Some('\'') => {
                        if chars.get(i + 1) == Some(&'\'') {
                            literal.push('\'');
                            i += 2;
                        } else {
                            i += 1;
                            break;
                        }
                    }
                    Some(c) => {
                        literal.push(*c);
                        i += 1;
                    }
                }
            }
            tokens.push(Token::Literal(literal));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let mut word = String::new();
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                word.push(chars[i].to_ascii_lowercase());
                i += 1;
            }
            tokens.push(Token::Word(word));
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && chars.get(i + 1).map(|c| c.is_ascii_digit()).unwrap_or(false)) {
            let mut number = String::new();
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                number.push(chars[i]);
                i += 1;
            }
            tokens.push(Token::Number(number));
            continue;
        }
        tokens.push(Token::Symbol(ch));
        i += 1;
    }
    Ok(tokens)
}

/// Check SQL text against the model allowlist.
pub fn guard_sql(model: &SemanticModel, sql: &str) -> GuardVerdict {
    let mut reasons: Vec<String> = Vec::new();
    let tokens = match tokenize(sql) {
        Ok(tokens) => tokens,
        Err(reason) => {
            return GuardVerdict {
                allowed: false,
                reasons: vec![reason],
            }
        }
    };
    if tokens.is_empty() {
        return GuardVerdict {
            allowed: false,
            reasons: vec!["empty statement".to_string()],
        };
    }
    // One statement only: a semicolon is allowed solely as the last token.
    for (idx, token) in tokens.iter().enumerate() {
        if *token == Token::Symbol(';') && idx != tokens.len() - 1 {
            reasons.push("multiple statements are not allowed".to_string());
            break;
        }
    }
    let words: Vec<String> = tokens
        .iter()
        .filter_map(|t| match t {
            Token::Word(w) => Some(w.clone()),
            _ => None,
        })
        .collect();
    if words.first().map(|w| w.as_str()) != Some("select") {
        reasons.push("only SELECT statements are allowed".to_string());
    }
    if words.iter().filter(|w| *w == "select").count() > 1 {
        reasons.push("subqueries are outside the model".to_string());
    }
    for word in &words {
        if BLOCKED_KEYWORDS.contains(&word.as_str()) {
            reasons.push(format!("keyword {} is not allowed", word));
        }
    }
    // External reads hide in literals and function names.
    for token in &tokens {
        if let Token::Literal(literal) = token {
            let lower = literal.to_lowercase();
            if lower.contains("http://")
                || lower.contains("https://")
                || lower.ends_with(".csv")
                || lower.ends_with(".parquet")
                || lower.ends_with(".json")
                || lower.contains('/')
            {
                reasons.push("external file or network reads are not allowed".to_string());
                break;
            }
        }
    }
    // Function allowlist: a word directly before an opening parenthesis.
    for window in tokens.windows(2) {
        if let (Token::Word(word), Token::Symbol('(')) = (&window[0], &window[1]) {
            if !ALLOWED_FUNCTIONS.contains(&word.as_str()) && !SQL_KEYWORDS.contains(&word.as_str()) {
                reasons.push(format!("function {} is not on the allowlist", word));
            }
        }
    }
    // Tables after FROM and JOIN must be declared.
    let allowed_tables = model.allowed_tables();
    for window in tokens.windows(2) {
        if let (Token::Word(keyword), Token::Word(table)) = (&window[0], &window[1]) {
            if keyword == "from" || keyword == "join" {
                if !allowed_tables.contains(table) {
                    reasons.push(format!(
                        "table {} is outside the model; joins may only touch {}",
                        table,
                        allowed_tables.join(", ")
                    ));
                }
            }
        }
    }
    // Identifiers must be declared columns, metric or dimension names,
    // share aliases, table names, keywords, or allowlisted functions.
    let mut allowed_idents: Vec<String> = Vec::new();
    allowed_idents.extend(model.columns.iter().map(|c| c.name.clone()));
    allowed_idents.extend(model.metrics.iter().map(|m| m.name.clone()));
    allowed_idents.extend(model.metrics.iter().map(|m| format!("{}_share", m.name)));
    allowed_idents.extend(model.dimensions.iter().map(|d| d.name.clone()));
    allowed_idents.extend(allowed_tables.clone());
    for word in &words {
        if SQL_KEYWORDS.contains(&word.as_str())
            || ALLOWED_FUNCTIONS.contains(&word.as_str())
            || allowed_idents.contains(word)
        {
            continue;
        }
        reasons.push(format!("identifier {} is not declared in the model", word));
    }
    // Limit must be a bounded integer literal.
    for window in tokens.windows(2) {
        if let Token::Word(word) = &window[0] {
            if word == "limit" {
                match &window[1] {
                    Token::Number(raw) => match raw.parse::<usize>() {
                        Ok(n) if n >= 1 && n <= model.max_limit => {}
                        _ => reasons.push(format!("limit must be between 1 and {}", model.max_limit)),
                    },
                    _ => reasons.push("limit must be an integer literal".to_string()),
                }
            }
        }
    }
    reasons.sort();
    reasons.dedup();
    GuardVerdict {
        allowed: reasons.is_empty(),
        reasons,
    }
}
