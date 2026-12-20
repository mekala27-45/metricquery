//! End to end question pipeline.
//!
//! Plan, SQL text, guard verdict, execution, chart spec, and audit
//! record for one question. A panel either carries a verified result
//! or a named refusal, never a partial answer.

use crate::audit::{hash_text, AuditRecord};
use crate::chart::{select_chart, ChartSpec};
use crate::csv::Table;
use crate::engine::{execute, QueryResult};
use crate::model::SemanticModel;
use crate::planner::{plan_question, QueryPlan, Refusal};
use crate::sql::{guard_sql, plan_to_sql, GuardVerdict};

#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub question: String,
    pub plan: Option<QueryPlan>,
    pub sql: Option<String>,
    pub guard: Option<GuardVerdict>,
    pub result: Option<QueryResult>,
    pub chart: Option<ChartSpec>,
    pub refusal: Option<Refusal>,
    pub audit: AuditRecord,
}

pub fn ask(model: &SemanticModel, table: &Table, question: &str) -> Panel {
    let question_hash = hash_text(question);
    match plan_question(model, table, question) {
        Err(refusal) => Panel {
            question: question.to_string(),
            plan: None,
            sql: None,
            guard: None,
            result: None,
            chart: None,
            audit: AuditRecord {
                question_hash,
                sql_hash: None,
                metric: None,
                dimension: None,
                rows_scanned: table.rows.len(),
                rows_matched: 0,
                groups: 0,
                verified: false,
                refusal: Some(format!("{}: {}", refusal.kind.label(), refusal.reason)),
            },
            refusal: Some(refusal),
        },
        Ok(plan) => {
            let sql = plan_to_sql(model, &plan);
            let guard = guard_sql(model, &sql);
            if !guard.allowed {
                // Planned SQL failing its own guard is a defect, surfaced
                // as a refusal rather than executed.
                let refusal = Refusal {
                    kind: crate::planner::RefusalKind::Unsafe,
                    reason: format!("planned SQL failed the guard: {}", guard.reasons.join("; ")),
                };
                return Panel {
                    question: question.to_string(),
                    plan: Some(plan.clone()),
                    sql: Some(sql.clone()),
                    guard: Some(guard),
                    result: None,
                    chart: None,
                    audit: AuditRecord {
                        question_hash,
                        sql_hash: Some(hash_text(&sql)),
                        metric: Some(plan.metric.clone()),
                        dimension: plan.dimension.clone(),
                        rows_scanned: table.rows.len(),
                        rows_matched: 0,
                        groups: 0,
                        verified: false,
                        refusal: Some(format!("{}: {}", refusal.kind.label(), refusal.reason)),
                    },
                    refusal: Some(refusal),
                };
            }
            let result = execute(model, table, &plan);
            let chart = select_chart(model, &plan, &result);
            let audit = AuditRecord {
                question_hash,
                sql_hash: Some(hash_text(&sql)),
                metric: Some(plan.metric.clone()),
                dimension: plan.dimension.clone(),
                rows_scanned: result.rows_scanned,
                rows_matched: result.rows_matched,
                groups: result.rows.len(),
                verified: result.verified,
                refusal: None,
            };
            Panel {
                question: question.to_string(),
                plan: Some(plan),
                sql: Some(sql),
                guard: Some(guard),
                result: Some(result),
                chart: Some(chart),
                refusal: None,
                audit,
            }
        }
    }
}

pub fn ask_many(model: &SemanticModel, table: &Table, questions: &[String]) -> Vec<Panel> {
    questions.iter().map(|q| ask(model, table, q)).collect()
}
