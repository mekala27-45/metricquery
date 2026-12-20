# Architecture

## Problem and user

Analysts and operators ask dashboard questions in plain words, but the
metric definition behind each answer usually lives in scattered SQL.
metricquery puts definitions in one semantic model config and lets
questions reference declared metrics, dimensions, and named filters
only. The user gets a governed SQL statement, a verified result, a
chart choice with a stated reason, and an audit record that carries
hashes instead of data.

## Pipeline

```text
question
  -> planner (model match, refusal kinds)
  -> SQL text (model identifiers, escaped literals, bounded limit)
  -> guard (allowlist check against the model)
  -> engine (hash grouping over filtered CSV rows)
  -> verification (sorted fold recomputation, group by group compare)
  -> chart spec (documented selection rules)
  -> dashboard panel (Markdown, HTML, JSON)
  -> audit record (hashes, counts, verdict)
```

A panel either carries a verified result or a named refusal. Planned
SQL that fails its own guard is treated as a defect and refused rather
than executed.

## Module map

- `model` parses and validates the semantic config. Validation rejects
  unknown columns, numeric aggregations over text, time grains on non
  date columns, duplicate columns, and phrases claimed by two metrics.
- `planner` normalizes the question, checks unsafe and unsupported
  wording first, matches named filters before metrics so filter phrases
  containing metric words resolve cleanly, then matches one metric and
  at most one dimension. Explicit equality spans leave the text before
  dimension matching so a filter never doubles as a grouping.
- `sql` renders plan SQL and guards arbitrary SQL text. The guard
  tokenizes with string literal awareness, so a semicolon inside a
  literal is data while a semicolon between statements blocks.
- `engine` filters rows, groups by dimension key with time grain
  truncation, and aggregates. Verification repeats the work with a
  sort and fold pass and compares counts and values per group.
- `chart` picks KPI, line, donut, bar, or table from dimension kind,
  share flag, and group count, and records the reason.
- `dashboard` renders one panel list to three formats. HTML escapes
  every value and includes no scripts.
- `audit` hashes question and SQL text with FNV-1a and stores names
  and counts only.
- `evaluate` holds labeled cases with hand worked values and gate
  thresholds at exactly 1.000.

## Security notes

- Questions cannot name columns, tables, or functions directly. Only
  declared metric, dimension, and filter phrases resolve.
- The guard blocks writes, schema changes, comments, multiple
  statements, union and subqueries, undeclared identifiers, joins
  outside the declared list, external file or network reads, and
  limits above the model maximum.
- Filter literals are escaped by doubling single quotes in SQL text
  and compared as data in the engine, never interpolated into code.
- Dashboard HTML escapes all rendered values. The demo page builds
  DOM nodes with text content for user input.
- Audit records contain no raw question, filter value, or data value.

## Observability

Every panel reports rows scanned, rows matched, group count, chart
reason, and the verification note naming both passes. The audit trail
appends one JSON line per question when `--audit` is passed, including
refusals with their kind and reason.
