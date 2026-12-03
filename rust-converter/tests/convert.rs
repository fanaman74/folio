//! End-to-end checks: run the real program on small files and look at what
//! it writes.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_folio-convert"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("folio-convert-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&str], file: &Path) -> std::process::Output {
    let out = bin().args(args).arg(file).output().unwrap();
    assert!(
        out.status.success(),
        "conversion failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn assert_pdf(path: &Path) {
    let bytes = std::fs::read(path).unwrap();
    assert!(bytes.starts_with(b"%PDF-"), "{} is not a PDF", path.display());
    assert!(bytes.len() > 500);
}

#[test]
fn markdown_to_pdf() {
    let dir = temp_dir("md");
    let md = dir.join("notes.md");
    std::fs::write(
        &md,
        "# Title\n\nSome **bold** and `code`.\n\n- a\n- b\n\n| x | y |\n|---|---|\n| 1 | 2 |\n\n```\nfn main() {}\n```\n\n> quote\n\n---\n\nhttps://example.com/an/extremely/long/address/without/any/spaces/that/must/be/split/somewhere/to/fit/the/page/width/ok\n",
    )
    .unwrap();
    run(&["pdf"], &md);
    assert_pdf(&dir.join("notes.pdf"));
}

#[test]
fn non_latin_text_to_pdf_embeds_fonts() {
    let dir = temp_dir("unicode");
    let txt = dir.join("greek.txt");
    std::fs::write(&txt, "Καλημέρα κόσμε\nПривет мир\n").unwrap();
    run(&["pdf"], &txt);
    let pdf = dir.join("greek.pdf");
    assert_pdf(&pdf);
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.windows(9).any(|w| w == b"FontFile2"), "fonts should be embedded");
}

#[test]
fn csv_to_markdown_table() {
    let dir = temp_dir("csv");
    let csv = dir.join("people.csv");
    std::fs::write(&csv, "name;age\nAnn;30\nBob;25\n").unwrap();
    run(&["md"], &csv);
    let md = std::fs::read_to_string(dir.join("people.md")).unwrap();
    assert!(md.contains("| name | age |"));
    assert!(md.contains("| Bob | 25 |"));
}

#[test]
fn html_to_markdown_drops_scripts() {
    let dir = temp_dir("html");
    let html = dir.join("page.html");
    std::fs::write(
        &html,
        "<html><head><script>alert(1)</script></head><body><h1>Hi</h1><p>A <b>b</b></p></body></html>",
    )
    .unwrap();
    run(&["md"], &html);
    let md = std::fs::read_to_string(dir.join("page.md")).unwrap();
    assert!(md.contains("# Hi"));
    assert!(md.contains("**b**"));
    assert!(!md.contains("alert"));
}

#[test]
fn email_to_markdown() {
    let dir = temp_dir("eml");
    let eml = dir.join("mail.eml");
    std::fs::write(
        &eml,
        "From: Alice <alice@example.com>\r\nTo: bob@example.com\r\nSubject: Lunch\r\nContent-Type: text/plain\r\n\r\nSee you at noon.\r\n",
    )
    .unwrap();
    run(&["md"], &eml);
    let md = std::fs::read_to_string(dir.join("mail.md")).unwrap();
    assert!(md.starts_with("# Lunch"));
    assert!(md.contains("Alice"));
    assert!(md.contains("See you at noon."));
}

#[test]
fn docx_to_markdown() {
    let dir = temp_dir("docx");
    let path = dir.join("letter.docx");
    let file = std::fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("word/document.xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Dear Bob</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Thanks for </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>everything</w:t></w:r><w:r><w:t> &amp; more.</w:t></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
</w:body></w:document>"#,
    )
    .unwrap();
    zip.finish().unwrap();

    run(&["md"], &path);
    let md = std::fs::read_to_string(dir.join("letter.md")).unwrap();
    assert!(md.contains("# Dear Bob"), "{md}");
    assert!(md.contains("Thanks for **everything** & more."), "{md}");
    assert!(md.contains("| A | B |"), "{md}");

    run(&["pdf"], &path);
    assert_pdf(&dir.join("letter.pdf"));
}

#[test]
fn existing_output_is_not_overwritten() {
    let dir = temp_dir("names");
    let txt = dir.join("a.txt");
    std::fs::write(&txt, "hello").unwrap();
    run(&["md"], &txt);
    run(&["md"], &txt);
    assert!(dir.join("a.md").exists());
    assert!(dir.join("a (1).md").exists());
}

#[test]
fn unsupported_type_fails_cleanly() {
    let dir = temp_dir("bad");
    let f = dir.join("thing.xyz");
    std::fs::write(&f, "?").unwrap();
    let out = bin().arg("pdf").arg(&f).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("can't convert .xyz"));
}
