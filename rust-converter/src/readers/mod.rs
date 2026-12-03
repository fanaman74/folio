pub mod docx;
pub mod email;
pub mod html;
pub mod odt;
pub mod pdf_text;
pub mod pptx;
pub mod sheet;
pub mod xml;

use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result};

/// Reads one file out of a zip-based document (.docx, .pptx, .odt).
pub fn zip_entry(archive: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut file = archive.by_name(name).ok()?;
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    Some(text)
}

pub fn open_zip(path: &Path) -> Result<zip::ZipArchive<std::fs::File>> {
    let file = std::fs::File::open(path).with_context(|| format!("Could not open {}", path.display()))?;
    zip::ZipArchive::new(file).context("The file is not a valid Office document (it is not a zip archive)")
}

/// A run of text with simple formatting, used to build Markdown.
#[derive(Clone, Default)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub link: Option<String>,
}

/// Joins runs into Markdown, merging neighbours that share formatting so that
/// "**a****b**" becomes "**ab**".
pub fn runs_to_markdown(runs: &[Run]) -> String {
    let mut merged: Vec<Run> = Vec::new();
    for run in runs.iter().filter(|r| !r.text.is_empty()) {
        if let Some(last) = merged.last_mut() {
            if last.bold == run.bold && last.italic == run.italic && last.link == run.link {
                last.text.push_str(&run.text);
                continue;
            }
        }
        merged.push(run.clone());
    }
    let mut out = String::new();
    for run in merged {
        // Keep surrounding spaces outside the markers, or Markdown ignores them.
        let text = run.text.as_str();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            out.push_str(text);
            continue;
        }
        let lead = &text[..text.len() - text.trim_start().len()];
        let trail = &text[text.trim_end().len()..];
        let mut body = escape(trimmed);
        if run.bold && run.italic {
            body = format!("***{body}***");
        } else if run.bold {
            body = format!("**{body}**");
        } else if run.italic {
            body = format!("*{body}*");
        }
        if let Some(url) = &run.link {
            body = format!("[{body}]({})", url.replace(' ', "%20").replace(')', "%29"));
        }
        out.push_str(lead);
        out.push_str(&body);
        out.push_str(trail);
    }
    out
}

/// Escapes characters that would otherwise be read as Markdown syntax.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>') {
            out.push('\\');
        }
        out.push(c);
    }
    // A line that starts with "#", "-", "+" or "1." would become a heading or list.
    if out.starts_with('#') || out.starts_with("- ") || out.starts_with("+ ") {
        out.insert(0, '\\');
    }
    out
}

/// Builds a Markdown table. The first row is the header.
pub fn table(rows: &[Vec<String>]) -> String {
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    if cols == 0 {
        return String::new();
    }
    let cell = |s: &str| {
        let s = s.replace('\r', "").replace('\n', " ").replace('|', "\\|");
        if s.trim().is_empty() { " ".to_string() } else { s.trim().to_string() }
    };
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        out.push('|');
        for c in 0..cols {
            out.push(' ');
            out.push_str(&cell(row.get(c).map(String::as_str).unwrap_or("")));
            out.push_str(" |");
        }
        out.push('\n');
        if i == 0 {
            out.push('|');
            for _ in 0..cols {
                out.push_str(" --- |");
            }
            out.push('\n');
        }
    }
    out
}
