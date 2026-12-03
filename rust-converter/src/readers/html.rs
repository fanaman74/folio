//! HTML to Markdown, using htmd (a port of turndown.js).

pub fn to_markdown(html: &str) -> String {
    let converter = htmd::HtmlToMarkdown::builder()
        .skip_tags(vec!["script", "style", "head", "noscript", "template", "svg"])
        .build();
    match converter.convert(html) {
        Ok(md) => md,
        // htmd only fails on badly broken input; fall back to the raw text.
        Err(_) => html.to_string(),
    }
}
