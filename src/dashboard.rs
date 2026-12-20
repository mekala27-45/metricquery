//! Dashboard export in Markdown, HTML, and JSON.
//!
//! All three formats render from the same panel list. HTML escapes
//! every value and carries no scripts, so an export can be shared as a
//! static file. Refused questions stay visible with their reason.

use crate::json::{escape_html, format_number, Json};
use crate::pipeline::Panel;
use std::collections::BTreeMap;

fn panel_title(panel: &Panel) -> String {
    match &panel.chart {
        Some(chart) => chart.title.clone(),
        None => panel.question.clone(),
    }
}

pub fn dashboard_markdown(title: &str, panels: &[Panel]) -> String {
    let mut out = format!("# {}\n", title);
    for panel in panels {
        out.push_str(&format!("\n## {}\n\n", panel_title(panel)));
        out.push_str(&format!("Question: {}\n\n", panel.question));
        if let Some(refusal) = &panel.refusal {
            out.push_str(&format!(
                "Refused ({}): {}\n",
                refusal.kind.label(),
                refusal.reason
            ));
            continue;
        }
        if let (Some(sql), Some(result), Some(chart)) = (&panel.sql, &panel.result, &panel.chart) {
            out.push_str(&format!("Chart: {} ({})\n\n", chart.kind.label(), chart.reason));
            out.push_str(&format!("```sql\n{}\n```\n\n", sql));
            let dim_label = panel
                .plan
                .as_ref()
                .and_then(|p| p.dimension.clone())
                .unwrap_or_else(|| "value".to_string());
            out.push_str(&format!("| {} | {} | rows |\n", dim_label, result.metric));
            out.push_str("| --- | ---: | ---: |\n");
            for row in &result.rows {
                let group = row.group.clone().unwrap_or_else(|| "all".to_string());
                let share = row
                    .share
                    .map(|s| format!(" ({:.1}%)", s * 100.0))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "| {} | {}{} | {} |\n",
                    group,
                    format_number(row.value),
                    share,
                    row.row_count
                ));
            }
            out.push_str(&format!(
                "\nVerified: {} ({} of {} rows matched)\n",
                result.verified, result.rows_matched, result.rows_scanned
            ));
        }
    }
    out
}

pub fn dashboard_html(title: &str, panels: &[Panel]) -> String {
    let mut out = String::new();
    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str(&format!("<title>{}</title>\n", escape_html(title)));
    out.push_str(
        "<style>body{font-family:system-ui,sans-serif;margin:2rem;color:#1a1a1a}\
         table{border-collapse:collapse;margin:1rem 0}th,td{border:1px solid #ccc;padding:.4rem .8rem;text-align:left}\
         td.num{text-align:right}pre{background:#f4f4f4;padding:1rem;overflow-x:auto}\
         .refused{color:#8a1c1c}.meta{color:#555}</style>\n</head>\n<body>\n",
    );
    out.push_str(&format!("<h1>{}</h1>\n", escape_html(title)));
    for panel in panels {
        out.push_str(&format!("<section>\n<h2>{}</h2>\n", escape_html(&panel_title(panel))));
        out.push_str(&format!(
            "<p class=\"meta\">Question: {}</p>\n",
            escape_html(&panel.question)
        ));
        if let Some(refusal) = &panel.refusal {
            out.push_str(&format!(
                "<p class=\"refused\">Refused ({}): {}</p>\n",
                refusal.kind.label(),
                escape_html(&refusal.reason)
            ));
            out.push_str("</section>\n");
            continue;
        }
        if let (Some(sql), Some(result), Some(chart)) = (&panel.sql, &panel.result, &panel.chart) {
            out.push_str(&format!(
                "<p class=\"meta\">Chart: {} ({})</p>\n",
                chart.kind.label(),
                escape_html(&chart.reason)
            ));
            out.push_str(&format!("<pre>{}</pre>\n", escape_html(sql)));
            let dim_label = panel
                .plan
                .as_ref()
                .and_then(|p| p.dimension.clone())
                .unwrap_or_else(|| "value".to_string());
            out.push_str(&format!(
                "<table>\n<tr><th>{}</th><th>{}</th><th>rows</th></tr>\n",
                escape_html(&dim_label),
                escape_html(&result.metric)
            ));
            for row in &result.rows {
                let group = row.group.clone().unwrap_or_else(|| "all".to_string());
                let share = row
                    .share
                    .map(|s| format!(" ({:.1}%)", s * 100.0))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "<tr><td>{}</td><td class=\"num\">{}{}</td><td class=\"num\">{}</td></tr>\n",
                    escape_html(&group),
                    format_number(row.value),
                    share,
                    row.row_count
                ));
            }
            out.push_str("</table>\n");
            out.push_str(&format!(
                "<p class=\"meta\">Verified: {} ({} of {} rows matched)</p>\n",
                result.verified, result.rows_matched, result.rows_scanned
            ));
        }
        out.push_str("</section>\n");
    }
    out.push_str("</body>\n</html>\n");
    out
}

pub fn dashboard_json(title: &str, panels: &[Panel]) -> String {
    let mut root = BTreeMap::new();
    root.insert("title".to_string(), Json::String(title.to_string()));
    let panel_values: Vec<Json> = panels.iter().map(panel_json).collect();
    root.insert("panels".to_string(), Json::Array(panel_values));
    Json::Object(root).to_string_sorted()
}

fn panel_json(panel: &Panel) -> Json {
    let mut map = BTreeMap::new();
    map.insert("question".to_string(), Json::String(panel.question.clone()));
    map.insert("title".to_string(), Json::String(panel_title(panel)));
    map.insert(
        "sql".to_string(),
        panel.sql.clone().map(Json::String).unwrap_or(Json::Null),
    );
    map.insert(
        "chart".to_string(),
        panel.chart.as_ref().map(|c| c.to_json()).unwrap_or(Json::Null),
    );
    map.insert(
        "refusal".to_string(),
        panel
            .refusal
            .as_ref()
            .map(|r| Json::String(format!("{}: {}", r.kind.label(), r.reason)))
            .unwrap_or(Json::Null),
    );
    let rows: Vec<Json> = panel
        .result
        .as_ref()
        .map(|result| {
            result
                .rows
                .iter()
                .map(|row| {
                    let mut row_map = BTreeMap::new();
                    row_map.insert(
                        "group".to_string(),
                        row.group.clone().map(Json::String).unwrap_or(Json::Null),
                    );
                    row_map.insert("value".to_string(), Json::Number(row.value));
                    row_map.insert(
                        "share".to_string(),
                        row.share.map(Json::Number).unwrap_or(Json::Null),
                    );
                    row_map.insert("row_count".to_string(), Json::Number(row.row_count as f64));
                    Json::Object(row_map)
                })
                .collect()
        })
        .unwrap_or_default();
    map.insert("rows".to_string(), Json::Array(rows));
    map.insert(
        "verified".to_string(),
        Json::Bool(panel.result.as_ref().map(|r| r.verified).unwrap_or(false)),
    );
    map.insert("audit".to_string(), panel.audit.to_json());
    Json::Object(map)
}
