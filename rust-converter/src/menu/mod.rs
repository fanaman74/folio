//! Installs and removes the "Convert to PDF" / "Convert to MD" entries in
//! the file manager's right-click menu.
//!
//! `install` first copies the program to a stable per-user location, so the
//! menu keeps working if the build folder is deleted or moved.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use std::path::PathBuf;

use anyhow::{Context, Result};

pub const PDF_LABEL: &str = "Convert to PDF";
pub const MD_LABEL: &str = "Convert to MD";

#[cfg(windows)]
pub use self::windows::{install, uninstall};

#[cfg(target_os = "macos")]
pub use self::macos::{install, uninstall};

#[cfg(target_os = "linux")]
pub use self::linux::{install, uninstall};

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn install() -> Result<String> {
    anyhow::bail!("The right-click menu is supported on Windows, macOS and Linux only")
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn uninstall() -> Result<String> {
    install()
}

/// Copies the running program to `dir` and returns the new path. If it is
/// already running from there, nothing is copied.
#[allow(dead_code)]
pub fn copy_self_to(dir: &std::path::Path, name: &str) -> Result<PathBuf> {
    let current = std::env::current_exe().context("Could not find the running program")?;
    std::fs::create_dir_all(dir).with_context(|| format!("Could not create {}", dir.display()))?;
    let target = dir.join(name);
    let same = match (current.canonicalize(), target.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if !same {
        std::fs::copy(&current, &target)
            .with_context(|| format!("Could not copy the program to {}", target.display()))?;
    }
    Ok(target)
}

#[allow(dead_code)]
pub fn home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .context("HOME is not set")
}
