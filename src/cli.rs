//! Command line surface.
//!
//! Commands: demo, eval, model, ask, sql, check-sql, dashboard.
//! File commands accept --model and --data paths and fall back to the
//! embedded sample so every command runs with no setup.

use crate::csv::{parse_csv, Table};
use crate::dashboard::{dashboard_html, dashboard_json, dashboard_markdown};
use crate::evaluate::run_evaluation;
use crate::fixture::{sample_model, sample_table};
use crate::json::format_number;
use crate::model::SemanticModel;
use crate::pipeline::{ask, ask_many, Panel};
use crate::sql::guard_sql;
use std::io::Write;

const USAGE: &str = "\
metricquery: natural language to SQL dashboard over a semantic metric layer

usage:
  metricquery demo
  metricquery eval
  metricquery model [--model model.json]
  metricquery ask \"<question>\" [--model model.json] [--data data.csv] [--audit audit.jsonl]
  metricquery sql \"<question>\" [--model model.json] [--data data.csv]
  metricquery check-sql \"<sql>\" [--model model.json]
  metricquery dashboard questions.txt [--format markdown|html|json] [--model model.json] [--data data.csv]
";

struct Options {
    positional: Vec<String>,
    model_path: Option<String>,
    data_path: Option<String>,
    format: String,
    audit_path: Option<String>,
}

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        positional: Vec::new(),
        model_path: None,
        data_path: None,
        format: "markdown".to_string(),
        audit_path: None,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--model" => {
                options.model_path = Some(next_arg(args, &mut i, "--model")?);
            }
            "--data" => {
                options.data_path = Some(next_arg(args, &mut i, "--data")?);
            }
            "--format" => {
                options.format = next_arg(args, &mut i, "--format")?;
            }
            "--audit" => {
                options.audit_path = Some(next_arg(args, &mut i, "--audit")?);
            }
            other => options.positional.push(other.to_string()),
        }
        i += 1;
    }
    Ok(options)
}

fn next_arg(args: &[String], i: &mut usize, flag: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("{} needs a value", flag))
}

fn load_model(options: &Options) -> Result<SemanticModel, String> {
    match &options.model_path {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path, e))?;
            SemanticModel::from_json_text(&text).map_err(|e| e.to_string())
        }
        None => Ok(sample_model()),
    }
}

fn load_table(options: &Options) -> Result<Table, String> {
    match &options.data_path {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path, e))?;
            parse_csv(&text).map_err(|e| e.to_string())
        }
        None => Ok(sample_table()),
    }
}

fn append_audit(path: &str, panel: &Panel) -> Result<(), String> {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("cannot open audit file {}: {}", path, e))?;
    writeln!(file, "{}", panel.audit.to_json_line())
        .map_err(|e| format!("cannot write audit file {}: {}", path, e))
}

fn print_panel(panel: &Panel) {
    println!("question: {}", panel.question);
    if let Some(refusal) = &panel.refusal {
        println!("refused ({}): {}", refusal.kind.label(), refusal.reason);
        return;
    }
    if let (Some(sql), Some(result), Some(chart)) = (&panel.sql, &panel.result, &panel.chart) {
        println!("sql: {}", sql);
        println!("chart: {} ({})", chart.kind.label(), chart.reason);
        for row in &result.rows {
            let group = row.group.clone().unwrap_or_else(|| "all".to_string());
            let share = row
                .share
                .map(|s| format!(" share {:.1}%", s * 100.0))
                .unwrap_or_default();
            println!(
                "  {} {} {}{} ({} rows)",
                group,
                result.metric,
                format_number(row.value),
                share,
                row.row_count
            );
        }
        println!(
            "verified: {} ({} of {} rows matched)",
            result.verified, result.rows_matched, result.rows_scanned
        );
        println!("audit: {}", panel.audit.to_json_line());
    }
}

pub fn run(args: &[String]) -> i32 {
    let command = args.first().map(|s| s.as_str()).unwrap_or("help");
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();
    let options = match parse_options(&rest) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{}", message);
            return 2;
        }
    };
    match command {
        "help" | "--help" | "-h" => {
            print!("{}", USAGE);
            0
        }
        "demo" => {
            let model = sample_model();
            let table = sample_table();
            let questions = [
                "revenue by region",
                "revenue by month",
                "revenue share by channel",
                "top 2 regions by revenue completed only",
                "forecast revenue next month",
            ];
            for question in questions {
                print_panel(&ask(&model, &table, question));
                println!();
            }
            0
        }
        "eval" => {
            let report = run_evaluation();
            for line in report.lines() {
                println!("{}", line);
            }
            if report.gates_pass() {
                0
            } else {
                1
            }
        }
        "model" => match load_model(&options) {
            Ok(model) => {
                for line in model.summary_lines() {
                    println!("{}", line);
                }
                0
            }
            Err(message) => {
                eprintln!("{}", message);
                2
            }
        },
        "ask" | "sql" => {
            let question = options.positional.join(" ");
            if question.is_empty() {
                eprintln!("{} needs a question", command);
                return 2;
            }
            let model = match load_model(&options) {
                Ok(model) => model,
                Err(message) => {
                    eprintln!("{}", message);
                    return 2;
                }
            };
            let table = match load_table(&options) {
                Ok(table) => table,
                Err(message) => {
                    eprintln!("{}", message);
                    return 2;
                }
            };
            let panel = ask(&model, &table, &question);
            if let Some(path) = &options.audit_path {
                if let Err(message) = append_audit(path, &panel) {
                    eprintln!("{}", message);
                    return 2;
                }
            }
            if command == "sql" {
                match (&panel.sql, &panel.refusal) {
                    (Some(sql), _) => println!("{}", sql),
                    (None, Some(refusal)) => {
                        println!("refused ({}): {}", refusal.kind.label(), refusal.reason)
                    }
                    _ => println!("refused"),
                }
            } else {
                print_panel(&panel);
            }
            if panel.refusal.is_some() {
                1
            } else {
                0
            }
        }
        "check-sql" => {
            let sql = options.positional.join(" ");
            if sql.is_empty() {
                eprintln!("check-sql needs SQL text");
                return 2;
            }
            match load_model(&options) {
                Ok(model) => {
                    let verdict = guard_sql(&model, &sql);
                    if verdict.allowed {
                        println!("allowed");
                        0
                    } else {
                        for reason in &verdict.reasons {
                            println!("blocked: {}", reason);
                        }
                        1
                    }
                }
                Err(message) => {
                    eprintln!("{}", message);
                    2
                }
            }
        }
        "dashboard" => {
            let path = match options.positional.first() {
                Some(path) => path.clone(),
                None => {
                    eprintln!("dashboard needs a questions file");
                    return 2;
                }
            };
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(e) => {
                    eprintln!("cannot read {}: {}", path, e);
                    return 2;
                }
            };
            let questions: Vec<String> = text
                .lines()
                .map(|line| line.trim().to_string())
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .collect();
            let model = match load_model(&options) {
                Ok(model) => model,
                Err(message) => {
                    eprintln!("{}", message);
                    return 2;
                }
            };
            let table = match load_table(&options) {
                Ok(table) => table,
                Err(message) => {
                    eprintln!("{}", message);
                    return 2;
                }
            };
            let panels = ask_many(&model, &table, &questions);
            let title = format!("{} dashboard", model.name);
            match options.format.as_str() {
                "markdown" | "md" => print!("{}", dashboard_markdown(&title, &panels)),
                "html" => print!("{}", dashboard_html(&title, &panels)),
                "json" => println!("{}", dashboard_json(&title, &panels)),
                other => {
                    eprintln!("unknown format {}", other);
                    return 2;
                }
            }
            0
        }
        other => {
            eprintln!("unknown command {}", other);
            print!("{}", USAGE);
            2
        }
    }
}
