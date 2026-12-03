//! Reads an input file into one of a few simple shapes that both the
//! Markdown writer and the PDF writer understand.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::readers;

/// What a file turned into after reading it.
pub enum Source {
    /// Markdown text. Most formats are converted to this first.
    Markdown(String),
    /// Plain text whose line breaks matter (.txt, .log, extracted PDF text).
    Plain(String),
    /// Source code or data, shown in a monospaced block.
    Code { lang: String, text: String },
    /// A picture file.
    Image(PathBuf),
}

/// The two outputs the tool can produce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Pdf,
    Markdown,
}

impl Target {
    pub fn extension(self) -> &'static str {
        match self {
            Target::Pdf => "pdf",
            Target::Markdown => "md",
        }
    }
}

const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "webp"];
const PLAIN_EXT: &[&str] = &["txt", "text", "log"];
const CODE_EXT: &[(&str, &str)] = &[
    ("rs", "rust"),
    ("py", "python"),
    ("js", "javascript"),
    ("mjs", "javascript"),
    ("cjs", "javascript"),
    ("ts", "typescript"),
    ("tsx", "tsx"),
    ("jsx", "jsx"),
    ("java", "java"),
    ("kt", "kotlin"),
    ("c", "c"),
    ("h", "c"),
    ("cpp", "cpp"),
    ("hpp", "cpp"),
    ("cc", "cpp"),
    ("cs", "csharp"),
    ("go", "go"),
    ("rb", "ruby"),
    ("php", "php"),
    ("swift", "swift"),
    ("lua", "lua"),
    ("r", "r"),
    ("sh", "bash"),
    ("bash", "bash"),
    ("zsh", "bash"),
    ("ps1", "powershell"),
    ("bat", "batch"),
    ("cmd", "batch"),
    ("sql", "sql"),
    ("yaml", "yaml"),
    ("yml", "yaml"),
    ("toml", "toml"),
    ("ini", "ini"),
    ("cfg", "ini"),
    ("conf", "ini"),
    ("xml", "xml"),
    ("css", "css"),
    ("scss", "scss"),
    ("vue", "vue"),
    ("svelte", "svelte"),
];

/// Every extension the tool can read, used for the right-click menu.
pub fn supported_extensions() -> Vec<&'static str> {
    let mut all: Vec<&'static str> = vec![
        "md", "markdown", "html", "htm", "docx", "pptx", "odt", "xlsx", "xlsm", "xls", "ods",
        "csv", "tsv", "json", "eml", "pdf",
    ];
    all.extend_from_slice(IMAGE_EXT);
    all.extend_from_slice(PLAIN_EXT);
    all.extend(CODE_EXT.iter().map(|(ext, _)| *ext));
    all
}

/// Whether converting a file with this extension to `target` makes sense.
/// (A PDF is not converted to PDF, and Markdown is not converted to Markdown.)
pub fn can_convert(ext: &str, target: Target) -> bool {
    let ext = ext.to_ascii_lowercase();
    if !supported_extensions().contains(&ext.as_str()) {
        return false;
    }
    match target {
        Target::Pdf => ext != "pdf",
        // A picture has no text to turn into Markdown.
        Target::Markdown => ext != "md" && ext != "markdown" && !IMAGE_EXT.contains(&ext.as_str()),
    }
}

pub fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn load(path: &Path) -> Result<Source> {
    let ext = extension(path);
    let ext = ext.as_str();

    if IMAGE_EXT.contains(&ext) {
        return Ok(Source::Image(path.to_path_buf()));
    }
    if PLAIN_EXT.contains(&ext) {
        return Ok(Source::Plain(read_text(path)?));
    }
    if let Some((_, lang)) = CODE_EXT.iter().find(|(e, _)| *e == ext) {
        return Ok(Source::Code {
            lang: lang.to_string(),
            text: read_text(path)?,
        });
    }

    let source = match ext {
        "md" | "markdown" => Source::Markdown(read_text(path)?),
        "html" | "htm" => Source::Markdown(readers::html::to_markdown(&read_text(path)?)),
        "docx" => Source::Markdown(readers::docx::to_markdown(path)?),
        "odt" => Source::Markdown(readers::odt::to_markdown(path)?),
        "pptx" => Source::Markdown(readers::pptx::to_markdown(path)?),
        "xlsx" | "xlsm" | "xls" | "ods" => Source::Markdown(readers::sheet::workbook(path)?),
        "csv" | "tsv" => Source::Markdown(readers::sheet::csv(path, &read_text(path)?)?),
        "json" => {
            let raw = read_text(path)?;
            let text = match serde_json::from_str::<serde_json::Value>(&raw) {
                Ok(v) => serde_json::to_string_pretty(&v).unwrap_or(raw),
                Err(_) => raw,
            };
            Source::Code {
                lang: "json".into(),
                text,
            }
        }
        "eml" => Source::Markdown(readers::email::to_markdown(
            &std::fs::read(path).with_context(|| format!("Could not read {}", path.display()))?,
        )?),
        "pdf" => Source::Markdown(readers::pdf_text::to_markdown(path)?),
        "" => bail!("The file has no extension, so its type is unknown"),
        other => bail!("Files of type .{other} are not supported yet"),
    };
    Ok(source)
}

/// Reads a text file, accepting UTF-8, UTF-16 (with a byte order mark) and
/// falling back to Windows-1252 for older files.
pub fn read_text(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("Could not read {}", path.display()))?;
    Ok(decode_text(&bytes))
}

pub fn decode_text(bytes: &[u8]) -> String {
    if let Some((encoding, bom_len)) = encoding_rs::Encoding::for_bom(bytes) {
        let (text, _) = encoding.decode_without_bom_handling(&bytes[bom_len..]);
        return text.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let (text, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
            text.into_owned()
        }
    }
}
