use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use super::result_view::ResultView;
use super::value::QueryResult;

/// Serialize a `QueryResult` to RFC 4180-compatible CSV.
pub fn to_csv(grid: &QueryResult) -> String {
    let mut out = String::new();
    for (i, col) in grid.columns.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        push_csv_field(&mut out, &col.name);
    }
    out.push('\n');

    for row in &grid.rows {
        for (i, val) in row.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_csv_field(&mut out, &val.to_csv_string());
        }
        out.push('\n');
    }
    out
}

fn push_csv_field(out: &mut String, s: &str) {
    if s.contains([',', '"', '\n', '\r']) {
        out.push('"');
        for ch in s.chars() {
            if ch == '"' {
                out.push('"');
            }
            out.push(ch);
        }
        out.push('"');
    } else {
        out.push_str(s);
    }
}

/// Serialize a `QueryResult` to pretty-printed JSON array of objects.
pub fn to_json(grid: &QueryResult) -> String {
    let records: Vec<serde_json::Value> = grid
        .rows
        .iter()
        .map(|row| {
            let mut obj = serde_json::Map::new();
            for (i, col) in grid.columns.iter().enumerate() {
                let val = row
                    .get(i)
                    .map(|v| v.to_json_value())
                    .unwrap_or(serde_json::Value::Null);
                obj.insert(col.name.clone(), val);
            }
            serde_json::Value::Object(obj)
        })
        .collect();
    serde_json::to_string_pretty(&records).unwrap_or_else(|_| "[]".into())
}

/// Export a single row of a `QueryResult` to pretty-printed JSON.
pub fn row_to_json(grid: &QueryResult, row_idx: usize) -> Option<String> {
    let row = grid.rows.get(row_idx)?;
    let mut obj = serde_json::Map::new();
    for (i, col) in grid.columns.iter().enumerate() {
        let val = row
            .get(i)
            .map(|v| v.to_json_value())
            .unwrap_or(serde_json::Value::Null);
        obj.insert(col.name.clone(), val);
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(obj)).ok()
}

/// Export a `ResultView` to a file, choosing CSV or JSON based on extension.
/// Returns the number of exported bytes.
pub fn export_view(view: &ResultView, path: &Path) -> Result<usize> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    let content = match view {
        ResultView::Grid(grid) => match ext.as_str() {
            "csv" => to_csv(grid),
            _ => to_json(grid),
        },
        ResultView::Document(doc) | ResultView::Text(doc) => doc.clone(),
        ResultView::Scalar(v) => v.to_pretty_string(),
        ResultView::List(items) => {
            let arr: Vec<serde_json::Value> = items.iter().map(|v| v.to_json_value()).collect();
            serde_json::to_string_pretty(&arr)?
        }
        ResultView::Map(pairs) => {
            let mut obj = serde_json::Map::new();
            for (k, v) in pairs {
                obj.insert(k.clone(), v.to_json_value());
            }
            serde_json::to_string_pretty(&serde_json::Value::Object(obj))?
        }
    };

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create directory {}", parent.display()))?;
    }

    let len = content.len();
    fs::write(path, content).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::value::{Column, Value};

    fn sample_grid() -> QueryResult {
        QueryResult {
            columns: vec![
                Column {
                    name: "id".into(),
                    data_type: "int4".into(),
                },
                Column {
                    name: "note".into(),
                    data_type: "text".into(),
                },
                Column {
                    name: "ok".into(),
                    data_type: "bool".into(),
                },
            ],
            rows: vec![
                vec![
                    Value::Integer(1),
                    Value::String("hello, \"world\"".into()),
                    Value::Boolean(true),
                ],
                vec![Value::Integer(2), Value::Null, Value::Boolean(false)],
            ],
            affected_rows: 2,
            has_more: false,
            primary_keys: vec![],
            foreign_keys: vec![],
        }
    }

    #[test]
    fn csv_escapes_quotes_commas_and_null() {
        let csv = to_csv(&sample_grid());
        assert_eq!(
            csv,
            "id,note,ok\n1,\"hello, \"\"world\"\"\",true\n2,,false\n"
        );
    }

    #[test]
    fn json_preserves_types_and_null() {
        let json = to_json(&sample_grid());
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed[0]["id"], 1);
        assert_eq!(parsed[0]["ok"], true);
        assert_eq!(parsed[1]["note"], serde_json::Value::Null);
    }
}
