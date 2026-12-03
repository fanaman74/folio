//! PowerPoint (.pptx) to Markdown: one section per slide, with the slide
//! title as a heading, text boxes as bullet lists, and tables kept as tables.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Result};

use super::xml::{attr, events, Ev};
use super::Run;

pub fn to_markdown(path: &Path) -> Result<String> {
    let mut zip = super::open_zip(path)?;
    let slides = slide_order(&mut zip);
    if slides.is_empty() {
        bail!("This .pptx has no slides");
    }
    let mut out = String::new();
    for (i, slide) in slides.iter().enumerate() {
        let Some(xml) = super::zip_entry(&mut zip, slide) else { continue };
        let (title, body) = slide_to_markdown(&xml)?;
        match title {
            Some(t) => out.push_str(&format!("## {}. {}\n\n", i + 1, t)),
            None => out.push_str(&format!("## Slide {}\n\n", i + 1)),
        }
        if !body.trim().is_empty() {
            out.push_str(body.trim_end());
            out.push_str("\n\n");
        }
    }
    Ok(out.trim_end().to_string() + "\n")
}

/// Slide part names in presentation order.
fn slide_order(zip: &mut zip::ZipArchive<std::fs::File>) -> Vec<String> {
    let rels: HashMap<String, String> = super::zip_entry(zip, "ppt/_rels/presentation.xml.rels")
        .and_then(|x| events(&x).ok())
        .map(|evs| {
            evs.into_iter()
                .filter_map(|ev| match ev {
                    Ev::Start(n, a) if n == "Relationship" => {
                        Some((attr(&a, "Id")?.to_string(), attr(&a, "Target")?.to_string()))
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let mut order = Vec::new();
    if let Some(evs) = super::zip_entry(zip, "ppt/presentation.xml").and_then(|x| events(&x).ok()) {
        for ev in evs {
            if let Ev::Start(n, a) = ev {
                if n == "sldId" {
                    if let Some(target) = attr(&a, "r:id").and_then(|id| rels.get(id)) {
                        let target = target.trim_start_matches('/');
                        let full = if target.starts_with("ppt/") {
                            target.to_string()
                        } else {
                            format!("ppt/{target}")
                        };
                        order.push(full);
                    }
                }
            }
        }
    }
    order
}

fn slide_to_markdown(xml: &str) -> Result<(Option<String>, String)> {
    let mut title: Option<String> = None;
    let mut body = String::new();
    let mut is_title_shape = false;
    let mut runs: Vec<Run> = Vec::new();
    let mut fmt = Run::default();
    let mut level = 0usize;
    let mut in_text = false;
    let mut table: Option<Vec<Vec<String>>> = None;
    let mut cell: Option<String> = None;

    for ev in events(xml)? {
        match ev {
            Ev::Start(name, a) => match name.as_str() {
                "sp" => is_title_shape = false,
                "ph" => {
                    is_title_shape = matches!(attr(&a, "type"), Some("title") | Some("ctrTitle"));
                }
                "p" => {
                    runs.clear();
                    level = 0;
                }
                "pPr" => level = attr(&a, "lvl").and_then(|v| v.parse().ok()).unwrap_or(0),
                "rPr" => {
                    fmt.bold = attr(&a, "b") == Some("1");
                    fmt.italic = attr(&a, "i") == Some("1");
                }
                "r" => fmt = Run::default(),
                "t" => in_text = true,
                "br" => runs.push(Run { text: " ".into(), ..Run::default() }),
                "tbl" => table = Some(Vec::new()),
                "tr" => {
                    if let Some(t) = table.as_mut() {
                        t.push(Vec::new());
                    }
                }
                "tc" => cell = Some(String::new()),
                _ => {}
            },
            Ev::Text(t) => {
                if in_text {
                    runs.push(Run { text: t, ..fmt.clone() });
                }
            }
            Ev::End(name) => match name.as_str() {
                "t" => in_text = false,
                "p" => {
                    let text = super::runs_to_markdown(&runs);
                    let text = text.trim();
                    if text.is_empty() {
                        continue;
                    }
                    if let Some(c) = cell.as_mut() {
                        if !c.is_empty() {
                            c.push(' ');
                        }
                        c.push_str(text);
                    } else if is_title_shape && title.is_none() {
                        title = Some(text.trim_matches('*').to_string());
                    } else if is_title_shape {
                        body.push_str(&format!("**{}**\n\n", text.trim_matches('*')));
                    } else {
                        body.push_str(&format!("{}- {}\n", "   ".repeat(level), text));
                    }
                }
                "tc" => {
                    if let (Some(t), Some(c)) = (table.as_mut(), cell.take()) {
                        if let Some(row) = t.last_mut() {
                            row.push(c);
                        }
                    }
                }
                "tbl" => {
                    if let Some(rows) = table.take() {
                        body.push('\n');
                        body.push_str(&super::table(&rows));
                        body.push('\n');
                    }
                }
                "sp" | "graphicFrame" => {
                    if !body.ends_with("\n\n") && !body.is_empty() {
                        body.push('\n');
                    }
                }
                _ => {}
            },
        }
    }
    Ok((title, body))
}
