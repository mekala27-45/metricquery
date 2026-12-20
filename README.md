# metricquery

Natural language to SQL dashboard in Rust, built on a semantic metric
layer. Questions resolve against declared metrics, dimensions, and
named filters only. Planned SQL passes an allowlist guard, execution
runs in memory over CSV data, and every result is verified by an
independent recomputation before it reaches a dashboard panel.

Live demo: https://mekala27-45.github.io/metricquery/

### Try a question

In the [browser demo](https://mekala27-45.github.io/metricquery/), ask for
`revenue share by channel`, then limit the chart to two channels. The
denominator still includes every matching order. Inspect the SQL and
the audit record, or try an unsupported forecast to see the refusal.

The browser uses a local JavaScript implementation and 24 sample orders.
Run `node --test web-tests/query.test.mjs` on Node 24 to check the builder
against SQLite. The Rust CLI below runs the full planner and SQL guard.

## Why a semantic layer

A dashboard question like "revenue by region" hides decisions: which
column, which aggregation, which rows count. metricquery keeps those
decisions in one reviewed model config. A question can only ask for
what the model declares, so two people asking the same question always
get the same number, and a question outside the model is refused with a
named reason instead of guessed.

## Quick start

```sh
cargo run -- demo
cargo run -- eval
cargo run -- model
cargo run -- ask "revenue by region"
cargo run -- ask "top 2 regions by revenue completed only"
cargo run -- sql "revenue share by channel"
cargo run -- check-sql "SELECT region, SUM(amount) AS revenue FROM orders GROUP BY region"
cargo run -- dashboard examples/questions.txt --format markdown
cargo run -- dashboard examples/questions.txt --format html > dashboard.html
cargo run -- ask "revenue by month" --model examples/model.json --data examples/orders.csv
```

No external crates. The JSON parser, CSV reader, planner, SQL guard,
and execution engine are standard library only, so builds reproduce
offline.

## How a question flows

1. Plan. The deterministic planner matches one declared metric, at most
   one declared dimension, named filters, explicit comparisons, bare
   dimension values, top N, sort direction, and share requests.
   Ambiguous, unsupported, and unsafe questions are refused by kind.
2. SQL. The plan renders governed SQL from model identifiers only,
   with escaped filter literals and a bounded limit.
3. Guard. SQL text is checked against the model allowlist: one SELECT
   statement, declared tables and columns, joins only to declared
   tables, allowlisted functions, no comments, no writes, no external
   reads, no union or subquery, bounded limit.
4. Execute and verify. Rows filter and group in memory. A second pass
   sorts matched rows by group key and folds them in order. The panel
   ships only when both passes agree group by group.
5. Chart and export. Chart kind follows documented rules: single value
   is a KPI card, time dimension is a line, share across few categories
   is a donut, categorical comparison is a bar, many groups stay a
   table. Dashboards export to Markdown, HTML with escaped values and
   no scripts, and JSON from the same panel list.
6. Audit. Each question records hashes of the question and SQL text,
   metric and dimension names, row counts, and the verdict. Raw
   questions, filter values, and data values never enter the trail.

## Semantic model

The model config declares the base table, columns with types, metrics
with fixed aggregations and synonyms, dimensions with optional time
grain, named filters, allowed join tables, and a maximum limit. See
`examples/model.json` and `docs/semantic-model.md`. Config validation
rejects unknown columns, sums over text columns, time grains on non
date columns, and phrases claimed by two metrics.

## Evaluation

`cargo run -- eval` runs 18 labeled questions with hand worked exact
values over the 24 sample orders, 10 refusal cases, 14 unsafe SQL
statements, and 6 safe SQL statements. Current gates: plan accuracy
1.000, exact result match 1.000, verification pass rate 1.000, planned
SQL guard pass 1.000, refusal accuracy 1.000, guard block rate 1.000,
safe allow rate 1.000. Details in `docs/evaluation.md`.

## Layout

- `src/model.rs` semantic layer config and validation
- `src/planner.rs` deterministic question planner with refusals
- `src/sql.rs` governed SQL text and allowlist guard
- `src/engine.rs` in-memory execution and verification pass
- `src/chart.rs` chart specification selection
- `src/dashboard.rs` Markdown, HTML, and JSON export
- `src/audit.rs` hash-only audit records
- `src/pipeline.rs` plan to panel flow
- `src/evaluate.rs` labeled evaluation gates
- `src/cli.rs` command line surface
- `docs/index.html` self contained interactive demo page

## Known limits

- One metric and one dimension per question. Multi-metric and
  multi-dimension questions are refused as ambiguous.
- Execution is in memory over CSV input. The SQL text is the governed
  artifact for a warehouse; the engine proves the numbers locally.
- Joins are guard-checked against the declared list but planned SQL
  stays on the base table.
- Forecasting, causal questions, medians, and percentiles are outside
  the metric layer and refused.
- Filter values must exist in the data. Unknown values refuse instead
  of returning an empty panel.

## Roadmap

- Second dimension with pivot export
- Declared join paths in planned SQL with fanout checks
- Date range filters with relative windows
- Metric contracts with owner, freshness, and unit checks
- Saved dashboards with panel ordering and refresh stamps

## License

MIT. See `LICENSE`.
