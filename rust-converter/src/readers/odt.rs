//! OpenDocument text (.odt) to Markdown: headings, paragraphs, lists, links
//! and tables. Character formatting (bold, italic) is not carried over.

use std::path::Path;

use anyhow::{bail, Result};

use super::xml::{attr, events, Ev};

pub fn to_markdown(path: &Path) -> Result<String> {
    let mut zip = super::open_zip(path)?;
    let Some(xml) = super::zip_entry(&mut zip, "content.xml") else {
        bail!("This .odt has no content.xml, so it is not an OpenDocument file");
    };

    let mut out = String::new();
    let mut text = String::new();
    let mut block: Option<(bool, usize)> = None; // (is heading, level)
    let mut block_depth = 0usize;
    let mut list_depth = 0usize;
    let mut link: Option<(String, usize)> = None; // (url, text start)
    let mut table: Option<Vec<Vec<String>>> = None;
    let mut table_depth = 0usize;
    let mut cell: Option<String> = None;
    let mut in_body = false;

    for ev in events(&xml)? {
        match ev {
            Ev::Start(name, a) => match name.as_str() {
                "text" => in_body = true,
                "h" | "p" if in_body => {
                    block_depth += 1;
                    if block_depth == 1 {
                        text.clear();
                        let level = attr(&a, "text:outline-level").and_then(|v| v.parse().ok()).unwrap_or(1);
                        block = Some((name == "h", level));
                    }
                }
                "list" => list_depth += 1,
                "s" => {
                    let n = attr(&a, "text:c").and_then(|v| v.parse().ok()).unwrap_or(1);
                    text.push_str(&" ".repeat(n));
                }
                "tab" => text.push(' '),
                "line-break" => text.push_str("  \n"),
                "a" => link = attr(&a, "xlink:href").map(|h| (h.to_string(), text.len())),
                "table" => {
                    table_depth += 1;
                    if table_depth == 1 {
                        table = Some(Vec::new());
                    }
                }
                "table-row" if table_depth == 1 => {
                    if let Some(t) = table.as_mut() {
                        t.push(Vec::new());
                    }
                }
                "table-cell" if table_depth == 1 => cell = Some(String::new()),
                _ => {}
            },
            Ev::Text(t) => {
                if block.is_some() {
                    text.push_str(&super::escape(&t));
                }
            }
            Ev::End(name) => match name.as_str() {
                "a" => {
                    if let Some((url, start)) = link.take() {
                        let label = text.split_off(start.min(text.len()));
                        text.push_str(&format!("[{label}]({})", url.replace(' ', "%20")));
                    }
                }
                "h" | "p" if block_depth > 0 => {
                    block_depth -= 1;
                    if block_depth > 0 {
                        continue;
                    }
                    let Some((heading, level)) = block.take() else { continue };
                    let line = text.trim().to_string();
                    if line.is_empty() {
                        continue;
                    }
                    if let Some(c) = cell.as_mut() {
                        if !c.is_empty() {
                            c.push(' ');
                        }
                        c.push_str(&line);
                    } else if table_depth > 0 {
                        // Text inside a nested table: drop it rather than break the layout.
                    } else if heading {
                        out.push_str(&format!("{} {}\n\n", "#".repeat(level.clamp(1, 6)), line));
                    } else if list_depth > 0 {
                        out.push_str(&format!("{}- {}\n", "   ".repeat(list_depth - 1), line));
                    } else {
                        out.push_str(&line);
                        out.push_str("\n\n");
                    }
                }
                "list" => {
                    list_depth = list_depth.saturating_sub(1);
                    if list_depth == 0 {
                        out.push('\n');
                    }
                }
                "table-cell" if table_depth == 1 => {
                    if let (Some(t), Some(c)) = (table.as_mut(), cell.take()) {
                        if let Some(row) = t.last_mut() {
                            row.push(c);
                        }
                    }
                }
                "table" => {
                    table_depth = table_depth.saturating_sub(1);
                    if table_depth == 0 {
                        if let Some(rows) = table.take() {
                            out.push_str(&super::table(&rows));
                            out.push('\n');
                        }
                    }
                }
                _ => {}
            },
        }
    }
    Ok(out.trim_end().to_string() + "\n")
}
