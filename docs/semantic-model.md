# Semantic model config

One JSON file declares everything a question may ask. The sample in
`examples/model.json` models an orders table with six metrics, five
dimensions, three named filters, and one allowed join table.

## Fields

- `name`: model name, used in dashboard titles.
- `table`: base table planned SQL reads from.
- `max_limit`: largest limit a question or SQL statement may use.
- `columns`: name and type per column. Types are `int`, `float`,
  `text`, and `date`.
- `metrics`: name, label, aggregation, column, synonyms, optional
  unit. Aggregations are `sum`, `avg`, `count`, `count_distinct`,
  `min`, and `max`. The aggregation is part of the definition: a
  question asking to average a sum metric is refused.
- `dimensions`: name, label, column, synonyms, optional `time_grain`
  of `month` or `year` on a date column. Month grain groups by the
  first seven characters of an ISO date and charts as a line.
- `named_filters`: name, synonyms, column, operator, value. Named
  filters match before metrics, so "completed only" resolves as a
  filter even next to a metric phrase.
- `allowed_joins`: the only tables SQL may join. Planned SQL stays on
  the base table; the guard enforces the list for hand written SQL.

## Question surface

- Metric by name, label, or synonym: "revenue", "sales", "aov".
- Dimension after the metric or in a top N phrase: "revenue by
  region", "top 3 regions by revenue", "revenue by area".
- Named filters: "completed only", "online only", "large orders".
- Bare dimension values that exist in the data: "revenue in west".
- Explicit comparisons: "region is east", "amount over 100",
  "quantity at least 2".
- Share: "revenue share by channel" adds a share column and a donut
  chart when categories are few.
- Sort: "lowest revenue by region" flips the order. Time dimensions
  always sort ascending.

## Refusals

- Unsupported: no declared metric, forecasting or causal wording,
  re-aggregation of a defined metric, share without a dimension,
  filter values missing from the data, limits outside the model bound.
- Ambiguous: more than one metric, more than one dimension, or a bare
  value that exists under two dimensions.
- Unsafe: write or schema change wording in the question.

## Worked example

Sample data holds 24 orders. Revenue by region groups amounts as west
1185 over 7 orders, east 1140 over 6, north 1115 over 6, and south
1000 over 5. The four groups sum to total revenue 4440, which the
evaluation checks as an exact value alongside each group result.
