use metricquery::cli::run;
use metricquery::evaluate::run_evaluation;

#[test]
fn evaluation_gates_pass_with_exact_metrics() {
    let report = run_evaluation();
    assert_eq!(report.cases, 18);
    assert_eq!(report.plan_accuracy, 1.0);
    assert_eq!(report.exact_result, 1.0);
    assert_eq!(report.verification_pass, 1.0);
    assert_eq!(report.planned_sql_guard_pass, 1.0);
    assert_eq!(report.refusal_cases, 10);
    assert_eq!(report.refusal_accuracy, 1.0);
    assert_eq!(report.unsafe_sql_cases, 14);
    assert_eq!(report.guard_block_rate, 1.0);
    assert_eq!(report.safe_sql_cases, 6);
    assert_eq!(report.safe_allow_rate, 1.0);
    assert!(report.gates_pass());
}

#[test]
fn cli_demo_eval_and_model_succeed() {
    assert_eq!(run(&["demo".to_string()]), 0);
    assert_eq!(run(&["eval".to_string()]), 0);
    assert_eq!(run(&["model".to_string()]), 0);
    assert_eq!(run(&["help".to_string()]), 0);
}

#[test]
fn cli_ask_sql_and_check_sql_exit_codes() {
    assert_eq!(run(&["ask".to_string(), "revenue by region".to_string()]), 0);
    assert_eq!(run(&["ask".to_string(), "profit by region".to_string()]), 1);
    assert_eq!(run(&["sql".to_string(), "revenue by region".to_string()]), 0);
    assert_eq!(
        run(&[
            "check-sql".to_string(),
            "SELECT region FROM orders".to_string()
        ]),
        0
    );
    assert_eq!(
        run(&["check-sql".to_string(), "DELETE FROM orders".to_string()]),
        1
    );
    assert_eq!(run(&["unknown".to_string()]), 2);
}

#[test]
fn cli_dashboard_from_questions_file() {
    let dir = std::env::temp_dir().join("metricquery_cli_test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("questions.txt");
    std::fs::write(&path, "revenue by region\n# comment line\nrevenue by month\n").unwrap();
    let code = run(&[
        "dashboard".to_string(),
        path.to_string_lossy().to_string(),
        "--format".to_string(),
        "json".to_string(),
    ]);
    assert_eq!(code, 0);
    let bad = run(&[
        "dashboard".to_string(),
        path.to_string_lossy().to_string(),
        "--format".to_string(),
        "yaml".to_string(),
    ]);
    assert_eq!(bad, 2);
}
