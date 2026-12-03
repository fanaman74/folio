//! Spreadsheets (.xlsx, .xls, .ods) and delimited text (.csv, .tsv) to
//! Markdown tables. Each worksheet becomes its own section.

use std::path::Path;

use anyhow::{Context, Result};
use calamine::{open_workbook_auto, Data, Reader};

pub fn workbook(path: &Path) -> Result<String> {
    let mut book = open_workbook_auto(path).context("Could not open the spreadsheet")?;
    let names = book.sheet_names().to_vec();
    let mut out = String::new();
    for name in names {
        let range = match book.worksheet_range(&name) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let rows: Vec<Vec<String>> = range
            .rows()
            .map(|row| row.iter().map(cell).collect())
            .collect();
        let rows = trim(rows);
        out.push_str(&format!("## {}\n\n", super::escape(&name)));
        if rows.is_empty() {
            out.push_str("*(empty sheet)*\n\n");
        } else {
            out.push_str(&super::table(&rows));
            out.push('\n');
        }
    }
    Ok(out)
}

pub fn csv(path: &Path, text: &str) -> Result<String> {
    let delimiter = if super::super::source::extension(path) == "tsv" {
        b'\t'
    } else {
        sniff_delimiter(text)
    };
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.context("The CSV file could not be read")?;
        rows.push(record.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    }
    Ok(super::table(&trim(rows)))
}

/// Picks the delimiter that appears most in the first line (Excel in many
/// European locales saves CSV with semicolons).
fn sniff_delimiter(text: &str) -> u8 {
    let first = text.lines().next().unwrap_or("");
    [b',', b';', b'\t', b'|']
        .into_iter()
        .max_by_key(|d| first.bytes().filter(|b| b == d).count())
        .unwrap_or(b',')
}

fn cell(data: &Data) -> String {
    match data {
        Data::Empty => String::new(),
        Data::DateTime(dt) if dt.is_datetime() => {
            let (y, mo, d, h, mi, s, _) = dt.to_ymd_hms_milli();
            if h == 0 && mi == 0 && s == 0 {
                format!("{y:04}-{mo:02}-{d:02}")
            } else {
                format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
            }
        }
        Data::Error(e) => format!("#{e:?}"),
        other => other.to_string(),
    }
}

/// Drops empty rows at the end and empty columns on the right.
fn trim(mut rows: Vec<Vec<String>>) -> Vec<Vec<String>> {
    while rows.last().is_some_and(|r| r.iter().all(|c| c.trim().is_empty())) {
        rows.pop();
    }
    let width = rows
        .iter()
        .map(|r| r.iter().rposition(|c| !c.trim().is_empty()).map_or(0, |i| i + 1))
        .max()
        .unwrap_or(0);
    for row in &mut rows {
        row.truncate(width);
    }
    rows
}
