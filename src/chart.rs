//! Chart specification selection.
//!
//! The spec is plain data a dashboard renderer can consume: chart kind,
//! axis labels, and the reason the kind was chosen. Selection rules are
//! deterministic and documented so the same result always charts the
//! same way.

use crate::engine::QueryResult;
use crate::json::Json;
use crate::model::SemanticModel;
use crate::planner::QueryPlan;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartKind {
    Kpi,
    Line,
    Bar,
    Donut,
    Table,
}

impl ChartKind {
    pub fn label(&self) -> &'static str {
        match self {
            ChartKind::Kpi => "kpi",
            ChartKind::Line => "line",
            ChartKind::Bar => "bar",
            ChartKind::Donut => "donut",
            ChartKind::Table => "table",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartSpec {
    pub kind: ChartKind,
    pub title: String,
    pub x_label: Option<String>,
    pub y_label: String,
    pub reason: String,
}

pub fn select_chart(model: &SemanticModel, plan: &QueryPlan, result: &QueryResult) -> ChartSpec {
    let metric = model.metric(&plan.metric).expect("plan metric exists");
    let y_label = match &metric.unit {
        Some(unit) => format!("{} ({})", metric.label, unit),
        None => metric.label.clone(),
    };
    let dimension = plan.dimension.as_ref().and_then(|name| model.dimension(name));
    let (kind, reason) = match dimension {
        None => (ChartKind::Kpi, "single value with no dimension".to_string()),
        Some(dim) if dim.is_time() => (
            ChartKind::Line,
            "time dimension reads as a trend".to_string(),
        ),
        Some(_) if plan.share && result.rows.len() <= 6 => (
            ChartKind::Donut,
            "share of a whole across few categories".to_string(),
        ),
        Some(_) if result.rows.len() <= 12 => (
            ChartKind::Bar,
            "categorical comparison across few groups".to_string(),
        ),
        Some(_) => (
            ChartKind::Table,
            "too many groups for a readable chart".to_string(),
        ),
    };
    let title = match dimension {
        Some(dim) => format!("{} by {}", metric.label, dim.label),
        None => metric.label.clone(),
    };
    ChartSpec {
        kind,
        title,
        x_label: dimension.map(|dim| dim.label.clone()),
        y_label,
        reason,
    }
}

impl ChartSpec {
    pub fn to_json(&self) -> Json {
        let mut map = BTreeMap::new();
        map.insert("kind".to_string(), Json::String(self.kind.label().to_string()));
        map.insert("title".to_string(), Json::String(self.title.clone()));
        map.insert(
            "x_label".to_string(),
            self.x_label.clone().map(Json::String).unwrap_or(Json::Null),
        );
        map.insert("y_label".to_string(), Json::String(self.y_label.clone()));
        map.insert("reason".to_string(), Json::String(self.reason.clone()));
        Json::Object(map)
    }
}
