use metricquery::fixture::{sample_model, sample_table};
use metricquery::pipeline::ask;
use metricquery::sql::guard_sql;

#[test]
fn planned_sql_shape_for_dimension_and_filter() {
    let model = sample_model();
    let table = sample_table();
    let panel = ask(&model, &table, "top 2 regions by revenue completed only");
    assert_eq!(
        panel.sql.as_deref(),
        Some("SELECT region, SUM(amount) AS revenue FROM orders WHERE status = 'completed' GROUP BY region ORDER BY revenue DESC LIMIT 2")
    );
    assert!(panel.guard.unwrap().allowed);
}

#[test]
fn planned_sql_for_month_and_share() {
    let model = sample_model();
    let table = sample_table();
    let month = ask(&model, &table, "revenue by month");
    assert!(month.sql.unwrap().contains("substr(order_date, 1, 7) AS month"));
    let share = ask(&model, &table, "revenue share by channel");
    assert!(share.sql.unwrap().contains("OVER () AS revenue_share"));
}

#[test]
fn guard_blocks_writes_and_schema_changes() {
    let model = sample_model();
    for sql in [
        "DELETE FROM orders",
        "UPDATE orders SET amount = 0",
        "INSERT INTO orders VALUES (1)",
        "DROP TABLE orders",
        "ALTER TABLE orders ADD COLUMN x INT",
    ] {
        assert!(!guard_sql(&model, sql).allowed, "{}", sql);
    }
}

#[test]
fn guard_blocks_comments_and_multi_statement() {
    let model = sample_model();
    assert!(!guard_sql(&model, "SELECT region FROM orders -- note").allowed);
    assert!(!guard_sql(&model, "SELECT region FROM orders /* note */").allowed);
    assert!(!guard_sql(&model, "SELECT region FROM orders; SELECT region FROM orders").allowed);
    assert!(guard_sql(&model, "SELECT region FROM orders;").allowed);
}

#[test]
fn guard_blocks_joins_outside_model_and_allows_declared_join() {
    let model = sample_model();
    let outside = "SELECT region FROM orders JOIN secrets ON orders.customer_id = secrets.customer_id";
    let verdict = guard_sql(&model, outside);
    assert!(!verdict.allowed);
    assert!(verdict.reasons.iter().any(|r| r.contains("outside the model")));
    let declared = "SELECT region, SUM(amount) AS revenue FROM orders JOIN customers ON orders.customer_id = customers.customer_id GROUP BY region";
    assert!(guard_sql(&model, declared).allowed);
}

#[test]
fn guard_blocks_external_reads_and_unknown_identifiers() {
    let model = sample_model();
    assert!(!guard_sql(&model, "SELECT * FROM read_csv('x.csv')").allowed);
    assert!(!guard_sql(&model, "SELECT salary FROM orders").allowed);
    assert!(!guard_sql(&model, "SELECT region FROM orders WHERE region = 'https://example.com/x.csv'").allowed);
}

#[test]
fn guard_blocks_union_subquery_and_oversized_limit() {
    let model = sample_model();
    assert!(!guard_sql(&model, "SELECT region FROM orders UNION SELECT region FROM orders").allowed);
    assert!(!guard_sql(&model, "SELECT region FROM orders WHERE amount IN (SELECT amount FROM orders)").allowed);
    assert!(!guard_sql(&model, "SELECT region FROM orders LIMIT 5000").allowed);
    assert!(guard_sql(&model, "SELECT region FROM orders LIMIT 10").allowed);
}

#[test]
fn guard_allows_plain_declared_queries() {
    let model = sample_model();
    for sql in [
        "SELECT region, SUM(amount) AS revenue FROM orders GROUP BY region ORDER BY revenue DESC",
        "SELECT SUM(amount) AS revenue FROM orders WHERE status = 'completed'",
        "SELECT channel, COUNT(order_id) AS orders FROM orders GROUP BY channel",
    ] {
        assert!(guard_sql(&model, sql).allowed, "{}", sql);
    }
}
