// On Windows, build as a GUI program so that right-click conversions don't
// flash a console window. When started from a terminal we attach to it.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod md_out;
mod menu;
mod notify;
mod pdf_out;
mod readers;
mod source;

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};

use source::Target;

#[derive(Parser)]
#[command(
    name = "folio-convert",
    version,
    about = "Convert files to PDF or Markdown, from the terminal or the right-click menu."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Convert files to PDF (written next to each file)
    Pdf(ConvertArgs),
    /// Convert files to Markdown (written next to each file)
    Md(ConvertArgs),
    /// Add "Convert to PDF" and "Convert to MD" to the right-click menu
    Install,
    /// Remove the right-click menu entries
    Uninstall,
    /// List the file types that can be converted
    Formats,
}

#[derive(clap::Args)]
struct ConvertArgs {
    /// Files to convert
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// Write output here instead of next to each file
    #[arg(short, long)]
    out_dir: Option<PathBuf>,
    /// Replace an existing output file instead of adding " (1)", " (2)"...
    #[arg(long)]
    overwrite: bool,
    /// Report errors in a dialog (used by the right-click menu)
    #[arg(long, hide = true)]
    gui: bool,
}

fn main() {
    notify::attach_console();
    let cli = Cli::parse();
    let code = match cli.command {
        Command::Pdf(args) => run_convert(args, Target::Pdf),
        Command::Md(args) => run_convert(args, Target::Markdown),
        Command::Install => report(menu::install()),
        Command::Uninstall => report(menu::uninstall()),
        Command::Formats => {
            print_formats();
            0
        }
    };
    std::process::exit(code);
}

fn report(result: Result<String>) -> i32 {
    match result {
        Ok(msg) => {
            println!("{msg}");
            0
        }
        Err(e) => {
            eprintln!("Error: {e:#}");
            1
        }
    }
}

fn run_convert(args: ConvertArgs, target: Target) -> i32 {
    let mut failures = Vec::new();
    for file in &args.files {
        match convert(file, target, args.out_dir.as_deref(), args.overwrite) {
            Ok(out) => println!("{} -> {}", file.display(), out.display()),
            Err(e) => {
                eprintln!("{}: {e:#}", file.display());
                failures.push(format!("{}: {e:#}", file_name(file)));
            }
        }
    }
    if failures.is_empty() {
        return 0;
    }
    if args.gui {
        notify::error(
            &format!("Folio could not convert to {}", target_label(target)),
            &failures.join("\n\n"),
        );
    }
    1
}

fn target_label(target: Target) -> &'static str {
    match target {
        Target::Pdf => "PDF",
        Target::Markdown => "Markdown",
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Converts one file and returns where the result was written.
pub fn convert(input: &Path, target: Target, out_dir: Option<&Path>, overwrite: bool) -> Result<PathBuf> {
    if !input.is_file() {
        bail!("File not found");
    }
    let ext = source::extension(input);
    if !source::can_convert(&ext, target) {
        if ext.is_empty() {
            bail!("The file has no extension, so its type is unknown");
        }
        bail!("Folio can't convert .{ext} files to {}", target_label(target));
    }
    let input = input.canonicalize().unwrap_or_else(|_| input.to_path_buf());
    let dir = match out_dir {
        Some(d) => {
            std::fs::create_dir_all(d).with_context(|| format!("Could not create {}", d.display()))?;
            d.to_path_buf()
        }
        None => input.parent().map(Path::to_path_buf).unwrap_or_default(),
    };
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "converted".into());
    let out = output_path(&dir, &stem, target.extension(), overwrite);

    let src = source::load(&input)?;
    match target {
        Target::Markdown => {
            let md = md_out::render(&src, &out);
            std::fs::write(&out, md).with_context(|| format!("Could not write {}", out.display()))?;
        }
        Target::Pdf => {
            let base = input.parent().unwrap_or(Path::new("."));
            pdf_out::render(&src, &stem, base, &out)?;
        }
    }
    Ok(out)
}

/// "report.pdf", or "report (1).pdf" if that exists, and so on.
fn output_path(dir: &Path, stem: &str, ext: &str, overwrite: bool) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if overwrite || !first.exists() {
        return first;
    }
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .expect("an unused name")
}

fn print_formats() {
    let mut pdf: Vec<_> = source::supported_extensions()
        .into_iter()
        .filter(|e| source::can_convert(e, Target::Pdf))
        .collect();
    let mut md: Vec<_> = source::supported_extensions()
        .into_iter()
        .filter(|e| source::can_convert(e, Target::Markdown))
        .collect();
    pdf.sort();
    md.sort();
    println!("To PDF:      {}", pdf.join(" "));
    println!("To Markdown: {}", md.join(" "));
}
