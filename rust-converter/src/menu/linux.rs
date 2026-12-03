//! Linux: adds entries for the common file managers.
//! - GNOME Files (Nautilus): scripts in ~/.local/share/nautilus/scripts
//!   (right-click > Scripts > Convert to PDF)
//! - KDE Dolphin: a service menu in ~/.local/share/kio/servicemenus
//!   (and the older ~/.local/share/kservices5/ServiceMenus for KDE 5)
//! - Cinnamon Nemo: actions in ~/.local/share/nemo/actions

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::source::{can_convert, supported_extensions, Target};

fn data_dir() -> Result<PathBuf> {
    match std::env::var_os("XDG_DATA_HOME") {
        Some(d) if !d.is_empty() => Ok(PathBuf::from(d)),
        _ => Ok(super::home()?.join(".local/share")),
    }
}

fn files(data: &Path) -> Vec<PathBuf> {
    vec![
        data.join("nautilus/scripts").join(super::PDF_LABEL),
        data.join("nautilus/scripts").join(super::MD_LABEL),
        data.join("kio/servicemenus/folio-convert.desktop"),
        data.join("kservices5/ServiceMenus/folio-convert.desktop"),
        data.join("nemo/actions/folio-convert-pdf.nemo_action"),
        data.join("nemo/actions/folio-convert-md.nemo_action"),
    ]
}

fn write(path: &Path, content: &str, executable: bool) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("Could not create {}", parent.display()))?;
    }
    std::fs::write(path, content).with_context(|| format!("Could not write {}", path.display()))?;
    if executable {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

fn quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

pub fn install() -> Result<String> {
    let bin_dir = super::home()?.join(".local/bin");
    let exe = super::copy_self_to(&bin_dir, "folio-convert")?;
    let data = data_dir()?;
    let paths = files(&data);

    // Nautilus passes the selected files as arguments.
    for (path, sub) in [(&paths[0], "pdf"), (&paths[1], "md")] {
        let script = format!("#!/bin/sh\nexec {} {sub} --gui \"$@\"\n", quote(&exe));
        write(path, &script, true)?;
    }

    // Dolphin service menu (same file for KDE 6 and KDE 5 locations).
    let exe_desktop = format!("\"{}\"", exe.display());
    let mimes = "all/allfiles;";
    let service = format!(
        "[Desktop Entry]\nType=Service\nMimeType={mimes}\nX-KDE-ServiceTypes=KonqPopupMenu/Plugin\n\
         Actions=toPdf;toMd;\nX-KDE-Submenu=Folio\n\n\
         [Desktop Action toPdf]\nName={}\nIcon=application-pdf\nExec={exe_desktop} pdf --gui %F\n\n\
         [Desktop Action toMd]\nName={}\nIcon=text-markdown\nExec={exe_desktop} md --gui %F\n",
        super::PDF_LABEL,
        super::MD_LABEL
    );
    write(&paths[2], &service, true)?;
    write(&paths[3], &service, true)?;

    // Nemo actions, limited to the types each conversion accepts.
    for (path, target, sub, label) in [
        (&paths[4], Target::Pdf, "pdf", super::PDF_LABEL),
        (&paths[5], Target::Markdown, "md", super::MD_LABEL),
    ] {
        let exts: Vec<_> = supported_extensions()
            .into_iter()
            .filter(|e| can_convert(e, target))
            .collect();
        let action = format!(
            "[Nemo Action]\nName={label}\nComment=Folio: {label}\nExec={exe_desktop} {sub} --gui %F\n\
             Icon-Name=document-export\nSelection=notnone\nExtensions={};\n",
            exts.join(";")
        );
        write(path, &action, false)?;
    }

    Ok(format!(
        "Installed the right-click entries.\nProgram copied to {}\n\
         GNOME Files: right-click > Scripts. Dolphin: right-click > Folio. Nemo: right-click.\n\
         You may need to restart the file manager (for example: nautilus -q).",
        exe.display()
    ))
}

pub fn uninstall() -> Result<String> {
    let data = data_dir()?;
    let mut removed = 0;
    for path in files(&data) {
        if std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(format!(
        "Removed {removed} menu files. The program itself is still at ~/.local/bin/folio-convert."
    ))
}
