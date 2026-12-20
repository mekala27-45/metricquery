//! CSV reader for the in-memory execution engine.
//!
//! Supports quoted fields, embedded commas, doubled quotes, and CRLF
//! line endings. Rows keep source order so verification can recompute
//! results with a second, independent pass.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.header.iter().position(|h| h == name)
    }

    pub fn distinct_values(&self, column: &str) -> Vec<String> {
        let mut values: Vec<String> = Vec::new();
        if let Some(idx) = self.column_index(column) {
            for row in &self.rows {
                if let Some(value) = row.get(idx) {
                    if !values.contains(value) {
                        values.push(value.clone());
                    }
                }
            }
        }
        values.sort();
        values
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CsvError {
    pub message: String,
    pub line: usize,
}

impl fmt::Display for CsvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CSV error on line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for CsvError {}

pub fn parse_csv(input: &str) -> Result<Table, CsvError> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut field = String::new();
    let mut record: Vec<String> = Vec::new();
    let mut chars = input.chars().peekable();
    let mut in_quotes = false;
    let mut line = 1usize;
    let mut saw_any = false;

    while let Some(ch) = chars.next() {
        saw_any = true;
        if in_quotes {
            match ch {
                '"' => {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        field.push('"');
                    } else {
                        in_quotes = false;
                    }
                }
                '\n' => {
                    line += 1;
                    field.push(ch);
                }
                c => field.push(c),
            }
            continue;
        }
        match ch {
            '"' if field.is_empty() => in_quotes = true,
            ',' => {
                record.push(std::mem::take(&mut field));
            }
            '\r' => {}
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
                line += 1;
            }
            c => field.push(c),
        }
    }
    if in_quotes {
        return Err(CsvError {
            message: "unterminated quoted field".to_string(),
            line,
        });
    }
    if saw_any && (!field.is_empty() || !record.is_empty()) {
        record.push(field);
        records.push(record);
    }
    let records: Vec<Vec<String>> = records
        .into_iter()
        .filter(|r| !(r.len() == 1 && r[0].trim().is_empty()))
        .collect();
    if records.is_empty() {
        return Err(CsvError {
            message: "empty input".to_string(),
            line: 1,
        });
    }
    let header: Vec<String> = records[0].iter().map(|h| h.trim().to_string()).collect();
    let mut rows = Vec::new();
    for (i, record) in records.iter().skip(1).enumerate() {
        if record.len() != header.len() {
            return Err(CsvError {
                message: format!("row has {} fields, header has {}", record.len(), header.len()),
                line: i + 2,
            });
        }
        rows.push(record.clone());
    }
    Ok(Table { header, rows })
}
