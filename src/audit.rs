//! Audit trail with hashes only.
//!
//! Each record keeps a hash of the question and of the SQL text, the
//! declared metric and dimension names, row counts, and the verdict.
//! Raw questions, filter values, and data values never enter the trail,
//! so the log can be shared for review without leaking the data.

use crate::json::Json;
use std::collections::BTreeMap;

/// FNV-1a 64 bit hash, hex encoded. Stable across runs and platforms.
pub fn hash_text(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{:016x}", hash)
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuditRecord {
    pub question_hash: String,
    pub sql_hash: Option<String>,
    pub metric: Option<String>,
    pub dimension: Option<String>,
    pub rows_scanned: usize,
    pub rows_matched: usize,
    pub groups: usize,
    pub verified: bool,
    pub refusal: Option<String>,
}

impl AuditRecord {
    pub fn to_json(&self) -> Json {
        let mut map = BTreeMap::new();
        map.insert(
            "question_hash".to_string(),
            Json::String(self.question_hash.clone()),
        );
        map.insert(
            "sql_hash".to_string(),
            self.sql_hash.clone().map(Json::String).unwrap_or(Json::Null),
        );
        map.insert(
            "metric".to_string(),
            self.metric.clone().map(Json::String).unwrap_or(Json::Null),
        );
        map.insert(
            "dimension".to_string(),
            self.dimension.clone().map(Json::String).unwrap_or(Json::Null),
        );
        map.insert("rows_scanned".to_string(), Json::Number(self.rows_scanned as f64));
        map.insert("rows_matched".to_string(), Json::Number(self.rows_matched as f64));
        map.insert("groups".to_string(), Json::Number(self.groups as f64));
        map.insert("verified".to_string(), Json::Bool(self.verified));
        map.insert(
            "refusal".to_string(),
            self.refusal.clone().map(Json::String).unwrap_or(Json::Null),
        );
        Json::Object(map)
    }

    pub fn to_json_line(&self) -> String {
        self.to_json().to_string_sorted()
    }
}
