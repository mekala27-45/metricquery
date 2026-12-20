//! metricquery: natural language to SQL dashboard over a semantic
//! metric layer.
//!
//! Questions resolve against declared metrics, dimensions, and named
//! filters only. Planned SQL passes an allowlist guard, execution runs
//! in memory over CSV data, and every result is verified by an
//! independent recomputation before it reaches a dashboard panel.

pub mod audit;
pub mod chart;
pub mod cli;
pub mod csv;
pub mod dashboard;
pub mod engine;
pub mod evaluate;
pub mod fixture;
pub mod json;
pub mod model;
pub mod pipeline;
pub mod planner;
pub mod sql;
