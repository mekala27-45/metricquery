//! Embedded sample model and data for the demo and evaluation.
//!
//! The same model and rows ship under examples/ so a reader can run the
//! command line against files and get identical numbers.

use crate::csv::{parse_csv, Table};
use crate::model::SemanticModel;

pub const SAMPLE_MODEL_JSON: &str = r#"{
  "name": "orders_metrics",
  "table": "orders",
  "max_limit": 1000,
  "columns": [
    {"name": "order_id", "type": "int"},
    {"name": "order_date", "type": "date"},
    {"name": "region", "type": "text"},
    {"name": "channel", "type": "text"},
    {"name": "product", "type": "text"},
    {"name": "status", "type": "text"},
    {"name": "amount", "type": "float"},
    {"name": "quantity", "type": "int"},
    {"name": "customer_id", "type": "text"}
  ],
  "metrics": [
    {"name": "revenue", "label": "Revenue", "aggregation": "sum", "column": "amount",
     "synonyms": ["sales", "income"], "unit": "usd"},
    {"name": "orders", "label": "Orders", "aggregation": "count", "column": "order_id",
     "synonyms": ["order count", "number of orders"]},
    {"name": "average_order_value", "label": "Average order value", "aggregation": "avg",
     "column": "amount", "synonyms": ["aov"], "unit": "usd"},
    {"name": "units_sold", "label": "Units sold", "aggregation": "sum", "column": "quantity",
     "synonyms": ["units", "quantity sold"]},
    {"name": "customers", "label": "Customers", "aggregation": "count_distinct",
     "column": "customer_id", "synonyms": ["unique customers", "customer count"]},
    {"name": "largest_order", "label": "Largest order", "aggregation": "max", "column": "amount",
     "synonyms": ["biggest order"], "unit": "usd"}
  ],
  "dimensions": [
    {"name": "region", "label": "Region", "column": "region", "synonyms": ["area"]},
    {"name": "channel", "label": "Channel", "column": "channel", "synonyms": ["sales channel"]},
    {"name": "product", "label": "Product", "column": "product", "synonyms": ["item"]},
    {"name": "status", "label": "Status", "column": "status", "synonyms": ["order status"]},
    {"name": "month", "label": "Month", "column": "order_date", "synonyms": ["monthly"],
     "time_grain": "month"}
  ],
  "named_filters": [
    {"name": "completed_only", "synonyms": ["completed only", "fulfilled only"],
     "column": "status", "op": "=", "value": "completed"},
    {"name": "online_only", "synonyms": ["online only"],
     "column": "channel", "op": "=", "value": "online"},
    {"name": "large_orders", "synonyms": ["large orders", "big orders"],
     "column": "amount", "op": ">=", "value": 200}
  ],
  "allowed_joins": ["customers"]
}"#;

pub const SAMPLE_ORDERS_CSV: &str = "\
order_id,order_date,region,channel,product,status,amount,quantity,customer_id
1,2026-01-05,west,online,basic,completed,100,2,c01
2,2026-01-12,west,store,basic,completed,50,1,c02
3,2026-01-20,east,online,pro,completed,300,3,c03
4,2026-01-25,east,online,basic,returned,40,1,c04
5,2026-02-03,west,online,pro,completed,250,2,c01
6,2026-02-10,north,store,basic,completed,80,2,c05
7,2026-02-14,north,online,pro,completed,320,4,c06
8,2026-02-21,south,store,basic,pending,60,1,c07
9,2026-03-02,south,online,pro,completed,280,2,c08
10,2026-03-09,west,store,pro,completed,200,2,c02
11,2026-03-15,east,store,basic,completed,90,3,c09
12,2026-03-22,east,online,pro,completed,350,5,c03
13,2026-03-28,north,online,basic,returned,30,1,c10
14,2026-04-04,south,online,basic,completed,110,2,c08
15,2026-04-11,west,online,basic,completed,130,3,c11
16,2026-04-18,north,store,pro,completed,260,2,c05
17,2026-04-25,south,store,pro,pending,240,3,c12
18,2026-05-02,east,online,basic,completed,70,1,c13
19,2026-05-09,west,online,pro,completed,400,4,c01
20,2026-05-16,north,online,basic,completed,95,2,c14
21,2026-05-23,south,online,pro,completed,310,3,c15
22,2026-06-06,east,store,pro,completed,290,2,c16
23,2026-06-13,west,store,basic,completed,55,1,c17
24,2026-06-20,north,online,pro,completed,330,4,c06
";

pub fn sample_model() -> SemanticModel {
    SemanticModel::from_json_text(SAMPLE_MODEL_JSON).expect("sample model is valid")
}

pub fn sample_table() -> Table {
    parse_csv(SAMPLE_ORDERS_CSV).expect("sample data is valid")
}
