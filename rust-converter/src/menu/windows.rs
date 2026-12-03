//! Windows: per-user registry verbs under
//! HKCU\Software\Classes\SystemFileAssociations\.<ext>\shell, so the entries
//! only show on file types Folio can read and no admin rights are needed.
//!
//! On Windows 11 these appear under "Show more options" (Shift+F10); the new
//! compact menu only lists apps that ship as signed packages.

use std::path::PathBuf;

use anyhow::{Context, Result};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

use crate::source::{can_convert, supported_extensions, Target};

const BASE: &str = r"Software\Classes\SystemFileAssociations";
const VERBS: [(&str, Target, &str, &str); 2] = [
    ("FolioConvert.Pdf", Target::Pdf, super::PDF_LABEL, "pdf"),
    ("FolioConvert.Md", Target::Markdown, super::MD_LABEL, "md"),
];

fn install_dir() -> Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(local).join("Programs").join("Folio Convert"))
}

pub fn install() -> Result<String> {
    let exe = super::copy_self_to(&install_dir()?, "folio-convert.exe")?;
    let exe_str = exe.display().to_string();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut count = 0;
    for ext in supported_extensions() {
        for (key, target, label, sub) in VERBS {
            if !can_convert(ext, target) {
                continue;
            }
            let path = format!(r"{BASE}\.{ext}\shell\{key}");
            let (verb, _) = hkcu
                .create_subkey(&path)
                .with_context(|| format!("Could not write HKCU\\{path}"))?;
            verb.set_value("MUIVerb", &label)?;
            verb.set_value("Icon", &format!("\"{exe_str}\",0"))?;
            let (cmd, _) = verb.create_subkey("command")?;
            cmd.set_value("", &format!("\"{exe_str}\" {sub} --gui \"%1\""))?;
            count += 1;
        }
    }
    refresh_explorer();
    Ok(format!(
        "Added {count} right-click entries for {} file types.\nProgram copied to {exe_str}\n\
         On Windows 11, they are under \"Show more options\" (or Shift+F10).",
        supported_extensions().len()
    ))
}

pub fn uninstall() -> Result<String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut removed = 0;
    for ext in supported_extensions() {
        for (key, ..) in VERBS {
            let path = format!(r"{BASE}\.{ext}\shell\{key}");
            if hkcu.delete_subkey_all(&path).is_ok() {
                removed += 1;
            }
        }
    }
    refresh_explorer();
    let dir = install_dir()?;
    Ok(format!(
        "Removed {removed} right-click entries.\nYou can delete the program folder now: {}",
        dir.display()
    ))
}

fn refresh_explorer() {
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null());
    }
}
