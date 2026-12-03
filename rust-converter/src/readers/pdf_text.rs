//! Pulls the text out of a PDF and rebuilds paragraphs from it.
//! PDFs store positioned text, not structure, so headings and tables are
//! not recovered; scanned PDFs (images only) have no text to extract.

use std::path::Path;

use anyhow::{bail, Context, Result};

pub fn to_markdown(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("Could not read {}", path.display()))?;
    let pages = pdf_extract::extract_text_from_mem_by_pages(&bytes)
        .map_err(|e| anyhow::anyhow!("Could not read text from the PDF: {e}"))?;
    if pages.iter().all(|p| p.trim().is_empty()) {
        bail!("This PDF has no text layer (it is probably a scan), so there is nothing to convert");
    }
    let mut out = String::new();
    for (i, page) in pages.iter().enumerate() {
        if i > 0 {
            out.push_str("\n\n---\n\n");
        }
        out.push_str(&paragraphs(page));
    }
    Ok(out.trim().to_string() + "\n")
}

/// Joins wrapped lines back into paragraphs. Blank lines separate paragraphs;
/// a line ending in a hyphen is joined to the next without a space.
fn paragraphs(text: &str) -> String {
    let mut paras: Vec<String> = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            if !current.is_empty() {
                paras.push(std::mem::take(&mut current));
            }
            continue;
        }
        if current.is_empty() {
            current.push_str(line);
        } else if current.ends_with('-') && !current.ends_with(" -") {
            current.pop();
            current.push_str(line);
        } else {
            current.push(' ');
            current.push_str(line);
        }
    }
    if !current.is_empty() {
        paras.push(current);
    }
    paras
        .iter()
        .map(|p| super::escape(p))
        .collect::<Vec<_>>()
        .join("\n\n")
}
