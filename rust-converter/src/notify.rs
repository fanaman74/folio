//! Error dialogs for right-click conversions, and console handling on Windows.

#[cfg(windows)]
pub fn attach_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // Started from a terminal: print there. Started from Explorer: no-op.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
pub fn attach_console() {}

#[cfg(windows)]
pub fn error(title: &str, message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (t, m) = (wide(title), wide(message));
    unsafe {
        MessageBoxW(std::ptr::null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

#[cfg(target_os = "macos")]
pub fn error(title: &str, message: &str) {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "display alert \"{}\" message \"{}\" as critical",
        esc(title),
        esc(message)
    );
    let _ = std::process::Command::new("osascript").arg("-e").arg(script).status();
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn error(title: &str, message: &str) {
    // Try a dialog first, then a desktop notification.
    let markup = message.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let message = markup.as_str();
    let zenity = std::process::Command::new("zenity")
        .args(["--error", "--no-wrap", "--title", title, "--text", message])
        .status();
    if !matches!(zenity, Ok(s) if s.success() || s.code() == Some(1)) {
        let _ = std::process::Command::new("notify-send")
            .args(["--icon=dialog-error", title, message])
            .status();
    }
}
