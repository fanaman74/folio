//! Word (.docx) to Markdown. Keeps headings, bold and italic, links, bullet
//! and numbered lists, and tables. Pictures, comments, footnotes and
//! tracked deletions are left out.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Result};

use super::xml::{attr, events, Ev};
use super::Run;

pub fn to_markdown(path: &Path) -> Result<String> {
    let mut zip = super::open_zip(path)?;
    let Some(document) = super::zip_entry(&mut zip, "word/document.xml") else {
        bail!("This .docx has no word/document.xml, so it is not a Word document");
    };
    let styles = super::zip_entry(&mut zip, "word/styles.xml")
        .map(|x| read_styles(&x))
        .unwrap_or_else(|| read_styles(""));
    let links = super::zip_entry(&mut zip, "word/_rels/document.xml.rels")
        .map(|x| relationships(&x))
        .unwrap_or_default();
    let mut numbering = super::zip_entry(&mut zip, "word/numbering.xml")
        .map(|x| ordered_lists(&x))
        .unwrap_or_default();
    // Styles named "List Bullet" / "List Number" without numbering data.
    for (id, ordered) in &styles.named_lists {
        numbering.entry((format!("style:{id}"), 0)).or_insert(*ordered);
    }
    convert(&document, &styles, &links, &numbering)
}

struct Para {
    runs: Vec<Run>,
    style: Option<String>,
    list: Option<(String, usize)>, // (numId, level)
}

fn convert(
    xml: &str,
    styles: &Styles,
    links: &HashMap<String, String>,
    numbering: &HashMap<(String, usize), bool>,
) -> Result<String> {
    let mut out = String::new();
    let mut para: Option<Para> = None;
    let mut para_depth = 0usize;
    let mut fmt = Run::default();
    let mut in_text = false;
    let mut in_rpr = false;
    let mut in_ppr = false;
    // Tables: a stack so that a table inside a cell doesn't break the outer one.
    let mut tables: Vec<Vec<Vec<String>>> = Vec::new();
    let mut cell: Option<String> = None;
    let mut counters: HashMap<(String, usize), usize> = HashMap::new();
    let mut last_was_list = false;
    let mut last_list_id = String::new();

    for ev in events(xml)? {
        match ev {
            Ev::Start(name, attrs) => match name.as_str() {
                "p" => {
                    para_depth += 1;
                    if para_depth == 1 {
                        para = Some(Para { runs: Vec::new(), style: None, list: None });
                    }
                }
                "pStyle" => {
                    if let (Some(p), Some(v)) = (para.as_mut(), attr(&attrs, "w:val")) {
                        p.style = Some(v.to_string());
                    }
                }
                "ilvl" => {
                    if let (Some(p), Some(v)) = (para.as_mut(), attr(&attrs, "w:val")) {
                        let level = v.parse().unwrap_or(0);
                        let id = p.list.take().map(|l| l.0).unwrap_or_default();
                        p.list = Some((id, level));
                    }
                }
                "numId" => {
                    if let (Some(p), Some(v)) = (para.as_mut(), attr(&attrs, "w:val")) {
                        let level = p.list.as_ref().map(|l| l.1).unwrap_or(0);
                        // numId 0 means "no numbering".
                        p.list = if v == "0" { None } else { Some((v.to_string(), level)) };
                    }
                }
                "r" => fmt = Run { link: fmt.link.take(), ..Run::default() },
                "rPr" => in_rpr = true,
                "pPr" => in_ppr = true,
                "b" if in_rpr => fmt.bold = is_on(&attrs),
                "i" if in_rpr => fmt.italic = is_on(&attrs),
                "t" => in_text = true,
                "tab" if !in_ppr => push_text(&mut para, &fmt, " "),
                "br" | "cr" => push_text(&mut para, &fmt, "\n"),
                "hyperlink" => {
                    fmt.link = attr(&attrs, "r:id").and_then(|id| links.get(id).cloned());
                }
                "tbl" => {
                    flush_list_gap(&mut out, &mut last_was_list);
                    tables.push(Vec::new());
                }
                "tr" => {
                    if let Some(t) = tables.last_mut() {
                        t.push(Vec::new());
                    }
                }
                "tc" => {
                    if tables.len() == 1 {
                        cell = Some(String::new());
                    }
                }
                _ => {}
            },
            Ev::Text(text) => {
                if in_text {
                    push_text(&mut para, &fmt, &text);
                }
            }
            Ev::End(name) => match name.as_str() {
                "t" => in_text = false,
                "rPr" => in_rpr = false,
                "pPr" => in_ppr = false,
                "hyperlink" => fmt.link = None,
                "p" => {
                    para_depth = para_depth.saturating_sub(1);
                    if para_depth > 0 {
                        continue;
                    }
                    let Some(p) = para.take() else { continue };
                    let text = super::runs_to_markdown(&p.runs).replace('\n', "  \n");
                    if let Some(c) = cell.as_mut() {
                        if !text.trim().is_empty() {
                            if !c.is_empty() {
                                c.push(' ');
                            }
                            c.push_str(text.trim());
                        }
                        continue;
                    }
                    if !tables.is_empty() {
                        continue;
                    }
                    if text.trim().is_empty() {
                        continue;
                    }
                    let heading = p.style.as_ref().and_then(|s| styles.headings.get(s)).copied();
                    // A list can come from the paragraph or from its style.
                    let list = p.list.clone().or_else(|| {
                        let id = p.style.as_ref()?;
                        styles.lists.get(id).cloned().or_else(|| {
                            styles.named_lists.contains_key(id).then(|| (format!("style:{id}"), 0))
                        })
                    });
                    if let Some(level) = heading {
                        flush_list_gap(&mut out, &mut last_was_list);
                        // Headings are plain text: strip bold markers Word often adds.
                        let plain = text.trim().trim_matches('*').trim();
                        out.push_str(&format!("{} {}\n\n", "#".repeat(level.clamp(1, 6)), plain));
                    } else if let Some((id, level)) = list {
                        if last_was_list && level == 0 && id != last_list_id {
                            out.push('\n');
                        }
                        last_list_id = id.clone();
                        let indent = "   ".repeat(level);
                        let ordered = numbering.get(&(id.clone(), level)).copied().unwrap_or(false);
                        // Reset deeper counters when a shallower item appears.
                        counters.retain(|(cid, l), _| cid != &id || *l <= level);
                        let n = counters.entry((id, level)).or_insert(0);
                        *n += 1;
                        let marker = if ordered { format!("{n}.") } else { "-".to_string() };
                        out.push_str(&format!("{indent}{marker} {}\n", text.trim()));
                        last_was_list = true;
                    } else {
                        flush_list_gap(&mut out, &mut last_was_list);
                        out.push_str(text.trim());
                        out.push_str("\n\n");
                    }
                }
                "tc" => {
                    if tables.len() == 1 {
                        if let (Some(t), Some(c)) = (tables.last_mut(), cell.take()) {
                            if let Some(row) = t.last_mut() {
                                row.push(c);
                            }
                        }
                    }
                }
                "tbl" => {
                    if let Some(rows) = tables.pop() {
                        if tables.is_empty() {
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

fn flush_list_gap(out: &mut String, last_was_list: &mut bool) {
    if *last_was_list {
        out.push('\n');
        *last_was_list = false;
    }
}

fn push_text(para: &mut Option<Para>, fmt: &Run, text: &str) {
    if let Some(p) = para.as_mut() {
        p.runs.push(Run { text: text.to_string(), ..fmt.clone() });
    }
}

/// `<w:b/>` turns bold on, `<w:b w:val="0"/>` turns it off.
fn is_on(attrs: &[(String, String)]) -> bool {
    !matches!(attr(attrs, "w:val"), Some("0") | Some("false") | Some("none"))
}

#[derive(Default)]
struct Styles {
    /// style id -> heading level
    headings: HashMap<String, usize>,
    /// style id -> (numId, level) for styles that carry list numbering
    lists: HashMap<String, (String, usize)>,
    /// style id -> ordered?, for "List Bullet"/"List Number" styles
    named_lists: HashMap<String, bool>,
}

/// Reads heading levels and list styles from styles.xml, using each style's
/// English name ("heading 1", "Title"), which Word keeps in all languages.
fn read_styles(xml: &str) -> Styles {
    let mut styles = Styles::default();
    let mut current: Option<String> = None;
    let mut num: Option<String> = None;
    let mut level = 0usize;
    if let Ok(evs) = events(xml) {
        for ev in evs {
            match ev {
                Ev::Start(name, attrs) => match name.as_str() {
                    "style" => {
                        current = attr(&attrs, "w:styleId").map(str::to_string);
                        num = None;
                        level = 0;
                    }
                    "name" => {
                        if let (Some(id), Some(n)) = (current.as_ref(), attr(&attrs, "w:val")) {
                            let n = n.to_ascii_lowercase();
                            let heading = if n == "title" {
                                Some(1)
                            } else if n == "subtitle" {
                                Some(2)
                            } else {
                                n.strip_prefix("heading ").and_then(|d| d.trim().parse::<usize>().ok())
                            };
                            if let Some(h) = heading {
                                styles.headings.insert(id.clone(), h);
                            }
                            if n.starts_with("list bullet") {
                                styles.named_lists.insert(id.clone(), false);
                            } else if n.starts_with("list number") {
                                styles.named_lists.insert(id.clone(), true);
                            }
                        }
                    }
                    "numId" => num = attr(&attrs, "w:val").map(str::to_string),
                    "ilvl" => level = attr(&attrs, "w:val").and_then(|v| v.parse().ok()).unwrap_or(0),
                    _ => {}
                },
                Ev::End(name) if name == "style" => {
                    if let (Some(id), Some(n)) = (current.take(), num.take()) {
                        if n != "0" {
                            styles.lists.insert(id, (n, level));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    // Fall back to the common built-in ids when styles.xml is missing.
    for level in 1..=6 {
        styles.headings.entry(format!("Heading{level}")).or_insert(level);
    }
    styles.headings.entry("Title".into()).or_insert(1);
    styles
}

fn relationships(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(evs) = events(xml) {
        for ev in evs {
            if let Ev::Start(name, attrs) = ev {
                if name == "Relationship" {
                    if let (Some(id), Some(target)) = (attr(&attrs, "Id"), attr(&attrs, "Target")) {
                        map.insert(id.to_string(), target.to_string());
                    }
                }
            }
        }
    }
    map
}

/// Returns, for each (numId, level), whether the list is numbered (true) or
/// bulleted (false).
fn ordered_lists(xml: &str) -> HashMap<(String, usize), bool> {
    let Ok(evs) = events(xml) else { return HashMap::new() };
    let mut abstract_fmt: HashMap<(String, usize), bool> = HashMap::new();
    let mut num_to_abstract: HashMap<String, String> = HashMap::new();
    let mut cur_abstract: Option<String> = None;
    let mut cur_level: usize = 0;
    let mut cur_num: Option<String> = None;
    for ev in evs {
        if let Ev::Start(name, attrs) = ev {
            match name.as_str() {
                "abstractNum" => cur_abstract = attr(&attrs, "w:abstractNumId").map(str::to_string),
                "lvl" => cur_level = attr(&attrs, "w:ilvl").and_then(|v| v.parse().ok()).unwrap_or(0),
                "numFmt" => {
                    if let (Some(a), Some(v)) = (cur_abstract.as_ref(), attr(&attrs, "w:val")) {
                        abstract_fmt.insert((a.clone(), cur_level), v != "bullet" && v != "none");
                    }
                }
                "num" => {
                    cur_abstract = None;
                    cur_num = attr(&attrs, "w:numId").map(str::to_string);
                }
                "abstractNumId" => {
                    if let (Some(n), Some(v)) = (cur_num.as_ref(), attr(&attrs, "w:val")) {
                        num_to_abstract.insert(n.clone(), v.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = HashMap::new();
    for (num, abs) in num_to_abstract {
        for level in 0..9 {
            if let Some(ordered) = abstract_fmt.get(&(abs.clone(), level)) {
                out.insert((num.clone(), level), *ordered);
            }
        }
    }
    out
}
