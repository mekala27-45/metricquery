use metricquery::fixture::{sample_model, sample_table};
use metricquery::model::SemanticModel;
use metricquery::planner::{plan_question, RefusalKind, SortOrder};

#[test]
fn sample_model_validates_and_summarizes() {
    let model = sample_model();
    assert_eq!(model.table, "orders");
    assert_eq!(model.metrics.len(), 6);
    assert_eq!(model.dimensions.len(), 5);
    let lines = model.summary_lines();
    assert!(lines.iter().any(|l| l.contains("metric revenue = sum(amount)")));
    assert!(lines.iter().any(|l| l.contains("allowed joins customers")));
}

#[test]
fn model_rejects_unknown_metric_column() {
    let text = r#"{"name":"m","table":"t","columns":[{"name":"a","type":"int"}],
      "metrics":[{"name":"x","label":"X","aggregation":"sum","column":"missing"}],
      "dimensions":[]}"#;
    let err = SemanticModel::from_json_text(text).unwrap_err();
    assert!(err.message.contains("unknown column missing"));
}

#[test]
fn model_rejects_sum_over_text_column() {
    let text = r#"{"name":"m","table":"t","columns":[{"name":"a","type":"text"}],
      "metrics":[{"name":"x","label":"X","aggregation":"sum","column":"a"}],
      "dimensions":[]}"#;
    let err = SemanticModel::from_json_text(text).unwrap_err();
    assert!(err.message.contains("non numeric"));
}

#[test]
fn model_rejects_phrase_claimed_by_two_metrics() {
    let text = r#"{"name":"m","table":"t","columns":[{"name":"a","type":"int"}],
      "metrics":[
        {"name":"x","label":"X","aggregation":"sum","column":"a","synonyms":["sales"]},
        {"name":"y","label":"Y","aggregation":"avg","column":"a","synonyms":["sales"]}],
      "dimensions":[]}"#;
    let err = SemanticModel::from_json_text(text).unwrap_err();
    assert!(err.message.contains("claimed by metrics"));
}

#[test]
fn planner_resolves_metric_dimension_and_sort() {
    let model = sample_model();
    let table = sample_table();
    let plan = plan_question(&model, &table, "lowest revenue by region").unwrap();
    assert_eq!(plan.metric, "revenue");
    assert_eq!(plan.dimension.as_deref(), Some("region"));
    assert_eq!(plan.sort, SortOrder::Asc);
}

#[test]
fn planner_resolves_synonyms_and_named_filter() {
    let model = sample_model();
    let table = sample_table();
    let plan = plan_question(&model, &table, "sales by area completed only").unwrap();
    assert_eq!(plan.metric, "revenue");
    assert_eq!(plan.dimension.as_deref(), Some("region"));
    assert_eq!(plan.named_filters, vec!["completed_only".to_string()]);
    assert_eq!(plan.filters.len(), 1);
}

#[test]
fn planner_top_n_and_share() {
    let model = sample_model();
    let table = sample_table();
    let plan = plan_question(&model, &table, "top 3 regions by revenue").unwrap();
    assert_eq!(plan.limit, Some(3));
    assert_eq!(plan.dimension.as_deref(), Some("region"));
    let share = plan_question(&model, &table, "revenue share by channel").unwrap();
    assert!(share.share);
}

#[test]
fn planner_bare_value_and_numeric_filter() {
    let model = sample_model();
    let table = sample_table();
    let plan = plan_question(&model, &table, "revenue in west").unwrap();
    assert_eq!(plan.filters.len(), 1);
    assert_eq!(plan.filters[0].column, "region");
    let numeric = plan_question(&model, &table, "revenue amount at least 200 by channel").unwrap();
    assert_eq!(numeric.filters.len(), 1);
    assert_eq!(numeric.filters[0].column, "amount");
}

#[test]
fn planner_equality_filter_does_not_group() {
    let model = sample_model();
    let table = sample_table();
    let plan = plan_question(&model, &table, "revenue where region is east").unwrap();
    assert_eq!(plan.dimension, None);
    assert_eq!(plan.filters.len(), 1);
}

#[test]
fn planner_refuses_ambiguous_and_unsupported_and_unsafe() {
    let model = sample_model();
    let table = sample_table();
    let ambiguous = plan_question(&model, &table, "revenue and orders by region").unwrap_err();
    assert_eq!(ambiguous.kind, RefusalKind::Ambiguous);
    let unsupported = plan_question(&model, &table, "profit by region").unwrap_err();
    assert_eq!(unsupported.kind, RefusalKind::Unsupported);
    let unsafe_q = plan_question(&model, &table, "delete orders").unwrap_err();
    assert_eq!(unsafe_q.kind, RefusalKind::Unsafe);
    let forecast = plan_question(&model, &table, "forecast revenue").unwrap_err();
    assert_eq!(forecast.kind, RefusalKind::Unsupported);
}

#[test]
fn planner_refuses_reaggregation_and_unknown_value() {
    let model = sample_model();
    let table = sample_table();
    let reagg = plan_question(&model, &table, "average revenue by region").unwrap_err();
    assert_eq!(reagg.kind, RefusalKind::Unsupported);
    assert!(reagg.reason.contains("re-aggregated"));
    let unknown = plan_question(&model, &table, "revenue where region is central").unwrap_err();
    assert_eq!(unknown.kind, RefusalKind::Unsupported);
}

#[test]
fn planner_is_deterministic() {
    let model = sample_model();
    let table = sample_table();
    let first = plan_question(&model, &table, "revenue by region completed only").unwrap();
    let second = plan_question(&model, &table, "Revenue by Region, completed only?").unwrap();
    assert_eq!(first, second);
}
