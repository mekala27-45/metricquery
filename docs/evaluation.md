# Evaluation

`cargo run -- eval` checks the planner, guard, and engine against
labeled cases over the sample model and the 24 sample orders. Expected
values are hand worked exact numbers, not snapshots of current output,
so a behavior change that moves a result fails the gate.

## Case sets

- 18 labeled questions covering grouping, synonyms, named filters,
  bare values, explicit comparisons, top N, share, month grain,
  count distinct, average, and maximum metrics. Each case pins the
  metric, dimension, top group, top value, and group count.
- 10 refusal cases across unsupported, ambiguous, and unsafe kinds,
  including forecasting, causal wording, median requests, two-metric
  and two-dimension questions, and write wording.
- 14 unsafe SQL statements covering writes, schema changes, comments,
  multiple statements, external reads, joins outside the model,
  undeclared identifiers, union, common table expressions, oversized
  limits, and network literals.
- 6 safe SQL statements covering grouping, filters, limits, month
  truncation, a declared join, and average aggregation.

## Metrics and gates

| Metric | Definition | Gate |
| --- | --- | --- |
| Plan accuracy | metric and dimension match the label | 1.000 |
| Exact result match | top group, top value, and group count match | 1.000 |
| Verification pass rate | hash grouping and sorted fold agree | 1.000 |
| Planned SQL guard pass | planned SQL passes the allowlist guard | 1.000 |
| Refusal accuracy | refusal kind matches the label | 1.000 |
| Guard block rate | unsafe SQL statements blocked | 1.000 |
| Safe allow rate | safe SQL statements allowed | 1.000 |

## Hand worked anchors

- Total revenue over 24 orders is 4440.
- Revenue by region: west 1185, east 1140, north 1115, south 1000.
- Revenue by month starts at 2026-01 with 490 and holds 6 groups.
- Revenue share by channel: online 3115 of 4440, about 70.2 percent.
- Customers by region tops at east with 5 distinct customers.
- Completed only revenue by region drops south to 700 because its
  pending orders leave the matched set.

## Running

```sh
cargo test
cargo run -- eval
cargo run -- demo
```

Continuous integration runs the test suite, the evaluation gates, and
the demo on every push and pull request.
