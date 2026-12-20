use metricquery::chart::ChartKind;
use metricquery::csv::parse_csv;
use metricquery::dashboard::{dashboard_html, dashboard_json, dashboard_markdown};
use metricquery::fixture::{sample_model, sample_table};
use metricquery::json::parse as parse_json;
use metricquery::pipeline::{ask, ask_many};

#[test]
fn engine_exact_group_values() {
    let model = sample_model();
    let table = sample_table();
    let panel = ask(&model, &table, "revenue by region");
    let result = panel.result.unwrap();
    assert!(result.verified);
    assert_eq!(result.rows.len(), 4);
    assert_eq!(result.rows[0].group.as_deref(), Some("west"));
    assert_eq!(result.rows[0].value, 1185.0);
    assert_eq!(result.rows[3].group.as_deref(), Some("south"));
    assert_eq!(result.rows[3].value, 1000.0);
    let total: f64 = result.rows.iter().map(|r| r.value).sum();
    assert_eq!(total, 4440.0);
}

#[test]
fn engine_share_sums_to_one() {
    let model = sample_model();
    let table = sample_table();
    let panel = ask(&model, &table, "revenue share by channel");
    let result = panel.result.unwrap();
    let share_total: f64 = result.rows.iter().filter_map(|r| r.share).sum();
    assert!((share_total - 1.0).abs() < 1e-9);
    assert_eq!(panel.chart.unwrap().kind, ChartKind::Donut);
}

#[test]
fn engine_month_order_and_line_chart() {
    let model = sample_model();
    let table = sample_table();
    let panel = ask(&model, &table, "revenue by month");
    let result = panel.result.unwrap();
    assert_eq!(result.rows.first().unwrap().group.as_deref(), Some("2026-01"));
    assert_eq!(result.rows.last().unwrap().group.as_deref(), Some("2026-06"));
    assert_eq!(panel.chart.unwrap().kind, ChartKind::Line);
}

#[test]
fn chart_selection_kpi_and_bar() {
    let model = sample_model();
    let table = sample_table();
    assert_eq!(ask(&model, &table, "total revenue").chart.unwrap().kind, ChartKind::Kpi);
    assert_eq!(
        ask(&model, &table, "revenue by region").chart.unwrap().kind,
        ChartKind::Bar
    );
}

#[test]
fn audit_record_has_hashes_only() {
    let model = sample_model();
    let table = sample_table();
    let panel = ask(&model, &table, "revenue in west");
    let line = panel.audit.to_json_line();
    assert!(line.contains("question_hash"));
    assert!(line.contains("sql_hash"));
    assert!(!line.contains("west"));
    assert!(!line.contains("revenue in"));
    assert!(panel.audit.verified);
}

#[test]
fn dashboard_exports_all_formats_with_refusal_visible() {
    let model = sample_model();
    let table = sample_table();
    let questions = vec![
        "revenue by region".to_string(),
        "forecast revenue next month".to_string(),
    ];
    let panels = ask_many(&model, &table, &questions);
    let markdown = dashboard_markdown("Orders", &panels);
    assert!(markdown.contains("| west | 1185 | 7 |"));
    assert!(markdown.contains("Refused (unsupported)"));
    let html = dashboard_html("Orders", &panels);
    assert!(html.contains("<table>"));
    assert!(!html.contains("<script"));
    let json_text = dashboard_json("Orders", &panels);
    let parsed = parse_json(&json_text).unwrap();
    let panels_json = parsed.get("panels").unwrap().as_array().unwrap();
    assert_eq!(panels_json.len(), 2);
    assert_eq!(panels_json[0].get("verified").unwrap(), &metricquery::json::Json::Bool(true));
}

#[test]
fn dashboard_html_escapes_values() {
    let model = sample_model();
    let table = parse_csv(
        "order_id,order_date,region,channel,product,status,amount,quantity,customer_id\n1,2026-01-01,<b>west</b>,online,basic,completed,10,1,c01\n",
    )
    .unwrap();
    let panels = ask_many(&model, &table, &["revenue by region".to_string()]);
    let html = dashboard_html("Orders", &panels);
    assert!(html.contains("&lt;b&gt;west&lt;/b&gt;"));
    assert!(!html.contains("<b>west</b>"));
}

#[test]
fn csv_parser_handles_quotes_and_rejects_ragged_rows() {
    let table = parse_csv("a,b\n\"x,y\",\"say \"\"hi\"\"\"\n").unwrap();
    assert_eq!(table.rows[0][0], "x,y");
    assert_eq!(table.rows[0][1], "say \"hi\"");
    assert!(parse_csv("a,b\n1\n").is_err());
}

#[test]
fn json_parser_round_trip_and_rejects_trailing_input() {
    let value = parse_json(r#"{"b":[1,2.5,true,null],"a":"x\n"}"#).unwrap();
    assert_eq!(value.to_string_sorted(), r#"{"a":"x\n","b":[1,2.5,true,null]}"#);
    assert!(parse_json("{} extra").is_err());
    assert!(parse_json("{").is_err());
}
