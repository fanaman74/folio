//! Writes a Source as Markdown.

use std::path::Path;

use crate::source::Source;

pub fn render(source: &Source, out_path: &Path) -> String {
    let mut md = body(source, out_path);
    if !md.ends_with('\n') {
        md.push('\n');
    }
    md
}

fn body(source: &Source, out_path: &Path) -> String {
    match source {
        Source::Markdown(md) => md.clone(),
        Source::Plain(text) => {
            // Keep the author's line breaks: Markdown would otherwise join lines.
            let mut out = String::new();
            for line in text.lines() {
                let line = line.trim_end();
                if line.is_empty() {
                    out.push('\n');
                } else {
                    // Leading spaces would turn the line into a code block.
                    let trimmed = line.trim_start();
                    let indent = line.len() - trimmed.len();
                    out.push_str(&"&nbsp;".repeat(indent));
                    out.push_str(&crate::readers::escape(trimmed));
                    out.push_str("  \n");
                }
            }
            out
        }
        Source::Code { lang, text } => {
            // Use a fence longer than any run of backticks inside the code.
            let longest = text
                .split(|c| c != '`')
                .map(str::len)
                .max()
                .unwrap_or(0);
            let fence = "`".repeat(longest.max(2) + 1);
            format!("{fence}{lang}\n{}\n{fence}\n", text.trim_end())
        }
        Source::Image(path) => {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("image");
            // Link to the picture relative to where the .md file is written.
            let link = relative_link(path, out_path);
            format!("![{}]({})\n", crate::readers::escape(name), link.replace(' ', "%20"))
        }
    }
}

fn relative_link(target: &Path, md_file: &Path) -> String {
    let same_dir = target.parent().map(|p| p.canonicalize().ok()) == md_file.parent().map(|p| p.canonicalize().ok());
    if same_dir {
        target.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string()
    } else {
        target.to_string_lossy().replace('\\', "/")
    }
}
