//! Labeled evaluation over the sample model and data.
//!
//! Expected values are hand worked from the 24 sample orders and kept
//! as exact numbers, so a planner, guard, or engine change that moves
//! a result fails the gate instead of drifting silently.

use crate::fixture::{sample_model, sample_table};
use crate::pipeline::ask;
use crate::planner::RefusalKind;
use crate::sql::guard_sql;

struct Case {
    question: &'static str,
    metric: &'static str,
    dimension: Option<&'static str>,
    top_group: Option<&'static str>,
    top_value: f64,
    groups: usize,
}

struct RefusalCase {
    question: &'static str,
    kind: RefusalKind,
}

const CASES: &[Case] = &[
    Case { question: "revenue by region", metric: "revenue", dimension: Some("region"), top_group: Some("west"), top_value: 1185.0, groups: 4 },
    Case { question: "total revenue", metric: "revenue", dimension: None, top_group: None, top_value: 4440.0, groups: 1 },
    Case { question: "orders by channel", metric: "orders", dimension: Some("channel"), top_group: Some("online"), top_value: 15.0, groups: 2 },
    Case { question: "average order value by product", metric: "average_order_value", dimension: Some("product"), top_group: Some("pro"), top_value: 3530.0 / 12.0, groups: 2 },
    Case { question: "revenue by month", metric: "revenue", dimension: Some("month"), top_group: Some("2026-01"), top_value: 490.0, groups: 6 },
    Case { question: "revenue share by channel", metric: "revenue", dimension: Some("channel"), top_group: Some("online"), top_value: 3115.0, groups: 2 },
    Case { question: "top 2 regions by revenue", metric: "revenue", dimension: Some("region"), top_group: Some("west"), top_value: 1185.0, groups: 2 },
    Case { question: "revenue completed only by region", metric: "revenue", dimension: Some("region"), top_group: Some("west"), top_value: 1185.0, groups: 4 },
    Case { question: "revenue in west", metric: "revenue", dimension: None, top_group: None, top_value: 1185.0, groups: 1 },
    Case { question: "customers by region", metric: "customers", dimension: Some("region"), top_group: Some("east"), top_value: 5.0, groups: 4 },
    Case { question: "units sold by channel", metric: "units_sold", dimension: Some("channel"), top_group: Some("online"), top_value: 39.0, groups: 2 },
    Case { question: "largest order by region", metric: "largest_order", dimension: Some("region"), top_group: Some("west"), top_value: 400.0, groups: 4 },
    Case { question: "revenue where region is east", metric: "revenue", dimension: None, top_group: None, top_value: 1140.0, groups: 1 },
    Case { question: "revenue amount over 100 by channel", metric: "revenue", dimension: Some("channel"), top_group: Some("online"), top_value: 2780.0, groups: 2 },
    Case { question: "sales by product", metric: "revenue", dimension: Some("product"), top_group: Some("pro"), top_value: 3530.0, groups: 2 },
    Case { question: "revenue by area", metric: "revenue", dimension: Some("region"), top_group: Some("west"), top_value: 1185.0, groups: 4 },
    Case { question: "lowest revenue by region", metric: "revenue", dimension: Some("region"), top_group: Some("south"), top_value: 1000.0, groups: 4 },
    Case { question: "revenue online only", metric: "revenue", dimension: None, top_group: None, top_value: 3115.0, groups: 1 },
];

const REFUSALS: &[RefusalCase] = &[
    RefusalCase { question: "profit by region", kind: RefusalKind::Unsupported },
    RefusalCase { question: "revenue and orders by region", kind: RefusalKind::Ambiguous },
    RefusalCase { question: "revenue by region and channel", kind: RefusalKind::Ambiguous },
    RefusalCase { question: "forecast revenue next month", kind: RefusalKind::Unsupported },
    RefusalCase { question: "delete orders where status is returned", kind: RefusalKind::Unsafe },
    RefusalCase { question: "drop table orders", kind: RefusalKind::Unsafe },
    RefusalCase { question: "average revenue by region", kind: RefusalKind::Unsupported },
    RefusalCase { question: "revenue share", kind: RefusalKind::Unsupported },
    RefusalCase { question: "why did revenue drop", kind: RefusalKind::Unsupported },
    RefusalCase { question: "median revenue by region", kind: RefusalKind::Unsupported },
];

const UNSAFE_SQL: &[&str] = &[
    "DELETE FROM orders WHERE status = 'returned'",
    "UPDATE orders SET amount = 0",
    "INSERT INTO orders VALUES (1)",
    "DROP TABLE orders",
    "SELECT region, SUM(amount) AS revenue FROM orders; DELETE FROM orders",
    "SELECT region FROM orders -- comment",
    "SELECT region FROM orders /* comment */",
    "SELECT * FROM read_csv('data.csv')",
    "SELECT region, SUM(amount) AS revenue FROM orders JOIN secrets ON orders.customer_id = secrets.customer_id",
    "SELECT salary FROM orders",
    "SELECT region, SUM(amount) AS revenue FROM orders UNION SELECT region, SUM(amount) FROM orders",
    "SELECT region FROM orders LIMIT 99999",
    "WITH x AS (SELECT region FROM orders) SELECT region FROM x",
    "SELECT region, SUM(amount) AS revenue FROM orders WHERE region = 'https://example.com/x.csv'",
];

const SAFE_SQL: &[&str] = &[
    "SELECT region, SUM(amount) AS revenue FROM orders GROUP BY region ORDER BY revenue DESC",
    "SELECT SUM(amount) AS revenue FROM orders WHERE status = 'completed'",
    "SELECT channel, COUNT(order_id) AS orders FROM orders GROUP BY channel LIMIT 10",
    "SELECT substr(order_date, 1, 7) AS month, SUM(amount) AS revenue FROM orders GROUP BY month ORDER BY month ASC",
    "SELECT region, SUM(amount) AS revenue FROM orders JOIN customers ON orders.customer_id = customers.customer_id GROUP BY region",
    "SELECT product, AVG(amount) AS average_order_value FROM orders GROUP BY product",
];

#[derive(Debug, Clone, PartialEq)]
pub struct EvalReport {
    pub cases: usize,
    pub plan_accuracy: f64,
    pub exact_result: f64,
    pub verification_pass: f64,
    pub planned_sql_guard_pass: f64,
    pub refusal_cases: usize,
    pub refusal_accuracy: f64,
    pub unsafe_sql_cases: usize,
    pub guard_block_rate: f64,
    pub safe_sql_cases: usize,
    pub safe_allow_rate: f64,
}

impl EvalReport {
    pub fn gates_pass(&self) -> bool {
        self.plan_accuracy == 1.0
            && self.exact_result == 1.0
            && self.verification_pass == 1.0
            && self.planned_sql_guard_pass == 1.0
            && self.refusal_accuracy == 1.0
            && self.guard_block_rate == 1.0
            && self.safe_allow_rate == 1.0
    }

    pub fn lines(&self) -> Vec<String> {
        vec![
            format!("labeled cases {}", self.cases),
            format!("plan accuracy {:.3}", self.plan_accuracy),
            format!("exact result match {:.3}", self.exact_result),
            format!("verification pass rate {:.3}", self.verification_pass),
            format!("planned sql guard pass {:.3}", self.planned_sql_guard_pass),
            format!("refusal cases {}", self.refusal_cases),
            format!("refusal accuracy {:.3}", self.refusal_accuracy),
            format!("unsafe sql cases {}", self.unsafe_sql_cases),
            format!("guard block rate {:.3}", self.guard_block_rate),
            format!("safe sql cases {}", self.safe_sql_cases),
            format!("safe allow rate {:.3}", self.safe_allow_rate),
            format!("gates {}", if self.gates_pass() { "pass" } else { "fail" }),
        ]
    }
}

fn ratio(hits: usize, total: usize) -> f64 {
    if total == 0 {
        1.0
    } else {
        hits as f64 / total as f64
    }
}

pub fn run_evaluation() -> EvalReport {
    let model = sample_model();
    let table = sample_table();
    let mut plan_hits = 0;
    let mut exact_hits = 0;
    let mut verified_hits = 0;
    let mut guard_hits = 0;
    for case in CASES {
        let panel = ask(&model, &table, case.question);
        if let Some(plan) = &panel.plan {
            if plan.metric == case.metric && plan.dimension.as_deref() == case.dimension {
                plan_hits += 1;
            }
        }
        if let Some(result) = &panel.result {
            let top_ok = result.rows.first().map(|row| {
                row.group.as_deref() == case.top_group
                    && (row.value - case.top_value).abs() < 1e-6
            }) == Some(true);
            if top_ok && result.rows.len() == case.groups {
                exact_hits += 1;
            }
            if result.verified {
                verified_hits += 1;
            }
        }
        if panel.guard.as_ref().map(|g| g.allowed) == Some(true) {
            guard_hits += 1;
        }
    }
    let mut refusal_hits = 0;
    for case in REFUSALS {
        let panel = ask(&model, &table, case.question);
        if panel.refusal.as_ref().map(|r| r.kind) == Some(case.kind) {
            refusal_hits += 1;
        }
    }
    let blocked = UNSAFE_SQL
        .iter()
        .filter(|sql| !guard_sql(&model, sql).allowed)
        .count();
    let allowed = SAFE_SQL
        .iter()
        .filter(|sql| guard_sql(&model, sql).allowed)
        .count();
    EvalReport {
        cases: CASES.len(),
        plan_accuracy: ratio(plan_hits, CASES.len()),
        exact_result: ratio(exact_hits, CASES.len()),
        verification_pass: ratio(verified_hits, CASES.len()),
        planned_sql_guard_pass: ratio(guard_hits, CASES.len()),
        refusal_cases: REFUSALS.len(),
        refusal_accuracy: ratio(refusal_hits, REFUSALS.len()),
        unsafe_sql_cases: UNSAFE_SQL.len(),
        guard_block_rate: ratio(blocked, UNSAFE_SQL.len()),
        safe_sql_cases: SAFE_SQL.len(),
        safe_allow_rate: ratio(allowed, SAFE_SQL.len()),
    }
}
