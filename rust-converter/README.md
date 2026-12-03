# Folio Convert

A small Rust program that converts files to **PDF** or **Markdown**, from the terminal or straight from the right-click menu ("Convert to PDF", "Convert to MD"). It runs fully offline: nothing is uploaded, and it needs no Word, LibreOffice or browser installed.

The output is written next to the original file with the same name (`report.docx` → `report.pdf`). If that name is taken, it adds ` (1)`, ` (2)` and so on, so nothing is overwritten.

## What it converts

| From | To PDF | To Markdown |
| --- | --- | --- |
| Markdown (`.md`) | Headings, lists, tables, code, quotes, local images | – |
| Word (`.docx`), OpenDocument (`.odt`) | ✓ | Headings, bold/italic (docx), lists, links, tables |
| PowerPoint (`.pptx`) | ✓ | One section per slide, bullets, tables |
| Excel (`.xlsx`, `.xlsm`, `.xls`), `.ods`, `.csv`, `.tsv` | Tables, one per sheet (landscape when wide) | Tables, one per sheet |
| Web pages (`.html`, `.htm`) | ✓ | ✓ (scripts and styles dropped) |
| Email (`.eml`) | ✓ | Subject, From/To/Cc/Date, body, attachment names |
| PDF | – | The PDF's text, as paragraphs |
| Pictures (`.png`, `.jpg`, `.gif`, `.bmp`, `.tiff`, `.webp`) | One page, scaled to fit | – |
| Text, logs, JSON, and code (`.txt`, `.log`, `.json`, `.py`, `.rs`, `.js`, `.ts`, `.sql`, `.yaml`, …) | Monospaced for code | Fenced code block |

Run `folio-convert formats` for the full list.

**Limits worth knowing.** Pictures inside Word, PowerPoint and email files are not carried over. PDF → Markdown recovers text, not layout, and scanned PDFs (no text layer) can't be converted. In PDFs, text in Latin scripts, Greek and Cyrillic is supported; Chinese, Japanese, Korean and emoji show as empty boxes because the bundled font doesn't include them.

## Build

You need Rust 1.89 or newer. Check with `rustc --version`; update with `rustup update`.

```sh
cd rust-converter
cargo build --release
```

The program is then at `target/release/folio-convert` (`folio-convert.exe` on Windows). It is a single file of about 9 MB with its fonts built in.

## Add the right-click menu

```sh
folio-convert install
```

This copies the program to a per-user folder (so you can delete the build folder afterwards) and registers the menu entries. No administrator rights are needed. To remove them:

```sh
folio-convert uninstall
```

### Windows

On Windows, from the `rust-converter` folder:

```powershell
cargo build --release
.\target\release\folio-convert.exe install
```

- The program is copied to `%LOCALAPPDATA%\Programs\Folio Convert\`.
- Entries are added under `HKEY_CURRENT_USER\Software\Classes\SystemFileAssociations\.<ext>\shell`, only for file types Folio can read. "Convert to PDF" isn't shown on PDFs and "Convert to MD" isn't shown on Markdown files.
- **Windows 11:** the entries are in the full menu. Right-click, then **Show more options** (or press Shift+F10). The short Windows 11 menu only lists apps that ship as signed MSIX packages.
- Selecting several files and choosing an entry converts each of them. Windows only offers the entry for up to 15 files selected at once.
- Conversions run silently; if one fails, a dialog explains why.
- After `uninstall`, delete `%LOCALAPPDATA%\Programs\Folio Convert\` to remove the program itself.

### macOS

```sh
cargo build --release
./target/release/folio-convert install
```

Two Quick Actions are written to `~/Library/Services/` ("Convert to PDF.workflow" and "Convert to MD.workflow"), and the program is copied to `~/Library/Application Support/Folio Convert/`. In Finder, right-click a file and pick **Quick Actions → Convert to PDF**. If they don't appear, turn them on in **System Settings → Keyboard → Keyboard Shortcuts → Services → Files and Folders**. The first time, macOS may ask to allow Finder to run them.

### Linux

```sh
cargo build --release
./target/release/folio-convert install
```

The program is copied to `~/.local/bin/folio-convert`, and entries are added for:

- **GNOME Files (Nautilus):** right-click → **Scripts → Convert to PDF**. Run `nautilus -q` to reload.
- **KDE Dolphin:** right-click → **Folio → Convert to PDF** (KDE 5 and 6).
- **Cinnamon Nemo:** right-click → **Convert to PDF**.

Errors are shown with `zenity` if it is installed, otherwise as a desktop notification.

## Command line

```sh
folio-convert pdf report.docx notes.md          # → report.pdf, notes.pdf
folio-convert md slides.pptx budget.xlsx         # → slides.md, budget.md
folio-convert pdf *.md --out-dir exported        # write into another folder
folio-convert md page.html --overwrite           # replace page.md if it exists
```

## How it works

Every input is first read into one of four shapes: Markdown, plain text, code, or a picture. Office files, web pages, spreadsheets and email become Markdown. The Markdown writer outputs that directly. The PDF writer lays it out with [genpdf](https://crates.io/crates/genpdf), using the PDF's built-in Helvetica and Courier when the text allows (files stay small), and embedding the bundled Liberation fonts when it contains other characters.

| File | Role |
| --- | --- |
| `src/main.rs` | Command line, output names |
| `src/source.rs` | File types and reading text files (UTF-8, UTF-16, Windows-1252) |
| `src/readers/` | docx, odt, pptx, spreadsheets/CSV, email, HTML, PDF text |
| `src/md_out.rs` | Markdown output |
| `src/pdf_out.rs` | PDF layout |
| `src/menu/` | Right-click menu for Windows, macOS and Linux |
| `src/notify.rs` | Error dialogs |

## Tests

```sh
cargo test
```

The tests run the real program on small Markdown, text, CSV, HTML, email and Word files.

## Fonts

The bundled Liberation Sans and Liberation Mono fonts are © Red Hat and Google, under the SIL Open Font License 1.1 (see `fonts/LICENSE-Liberation.txt`).
