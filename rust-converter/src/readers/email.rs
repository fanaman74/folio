//! .eml (RFC 822 / MIME) messages to Markdown: a header block, then the body.

use anyhow::{Context, Result};
use mail_parser::{Address, MessageParser, MimeHeaders, PartType};

pub fn to_markdown(bytes: &[u8]) -> Result<String> {
    let msg = MessageParser::default()
        .parse(bytes)
        .context("The file is not a readable email message")?;

    let mut out = String::new();
    let subject = msg.subject().unwrap_or("(no subject)");
    out.push_str(&format!("# {}\n\n", super::escape(subject)));

    let mut header = |label: &str, value: Option<String>| {
        if let Some(v) = value.filter(|v| !v.is_empty()) {
            out.push_str(&format!("**{label}:** {}  \n", super::escape(&v)));
        }
    };
    header("From", msg.from().map(addresses));
    header("To", msg.to().map(addresses));
    header("Cc", msg.cc().map(addresses));
    header("Date", msg.date().map(|d| d.to_rfc822()));
    out.push_str("\n---\n\n");

    let html_part = msg
        .html_part(0)
        .filter(|p| matches!(p.body, PartType::Html(_)));
    let body = if let Some(part) = html_part {
        match &part.body {
            PartType::Html(html) => super::html::to_markdown(html),
            _ => String::new(),
        }
    } else if let Some(text) = msg.body_text(0) {
        // Plain-text mail: keep its line breaks with Markdown hard breaks.
        text.lines()
            .map(|l| super::escape(l.trim_end()))
            .collect::<Vec<_>>()
            .join("  \n")
    } else {
        String::new()
    };
    out.push_str(body.trim());
    out.push('\n');

    let names: Vec<String> = msg
        .attachments()
        .map(|a| a.attachment_name().unwrap_or("unnamed").to_string())
        .collect();
    if !names.is_empty() {
        out.push_str("\n---\n\n**Attachments:**\n\n");
        for name in names {
            out.push_str(&format!("- {}\n", super::escape(&name)));
        }
    }
    Ok(out)
}

fn addresses(addr: &Address) -> String {
    addr.iter()
        .map(|a| match (a.name(), a.address()) {
            (Some(n), Some(e)) => format!("{n} <{e}>"),
            (None, Some(e)) => e.to_string(),
            (Some(n), None) => n.to_string(),
            (None, None) => String::new(),
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}
