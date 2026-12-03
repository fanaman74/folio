//! macOS: two Finder Quick Actions (Automator workflows) in ~/Library/Services.
//! They show in Finder under right-click > Quick Actions, and in the
//! Services menu. Each runs a shell script that calls this program with the
//! selected files.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

fn services_dir() -> Result<PathBuf> {
    Ok(super::home()?.join("Library/Services"))
}

fn workflow_dir(label: &str) -> Result<PathBuf> {
    Ok(services_dir()?.join(format!("{label}.workflow")))
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn info_plist(label: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>NSServices</key>
	<array>
		<dict>
			<key>NSMenuItem</key>
			<dict>
				<key>default</key>
				<string>{label}</string>
			</dict>
			<key>NSMessage</key>
			<string>runWorkflowAsService</string>
			<key>NSRequiredContext</key>
			<dict>
				<key>NSApplicationIdentifier</key>
				<string>com.apple.finder</string>
			</dict>
			<key>NSSendFileTypes</key>
			<array>
				<string>public.item</string>
			</array>
		</dict>
	</array>
</dict>
</plist>
"#,
        label = xml_escape(label)
    )
}

fn document_wflow(command: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AMApplicationBuild</key>
	<string>523</string>
	<key>AMApplicationVersion</key>
	<string>2.10</string>
	<key>AMDocumentVersion</key>
	<string>2</string>
	<key>actions</key>
	<array>
		<dict>
			<key>action</key>
			<dict>
				<key>AMAccepts</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Optional</key>
					<true/>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>AMActionVersion</key>
				<string>2.0.3</string>
				<key>AMApplication</key>
				<array>
					<string>Automator</string>
				</array>
				<key>AMParameterProperties</key>
				<dict>
					<key>COMMAND_STRING</key>
					<dict/>
					<key>CheckedForUserDefaultShell</key>
					<dict/>
					<key>inputMethod</key>
					<dict/>
					<key>shell</key>
					<dict/>
					<key>source</key>
					<dict/>
				</dict>
				<key>AMProvides</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>ActionBundlePath</key>
				<string>/System/Library/Automator/Run Shell Script.action</string>
				<key>ActionName</key>
				<string>Run Shell Script</string>
				<key>ActionParameters</key>
				<dict>
					<key>COMMAND_STRING</key>
					<string>{command}</string>
					<key>CheckedForUserDefaultShell</key>
					<true/>
					<key>inputMethod</key>
					<integer>1</integer>
					<key>shell</key>
					<string>/bin/bash</string>
					<key>source</key>
					<string></string>
				</dict>
				<key>BundleIdentifier</key>
				<string>com.apple.RunShellScript</string>
				<key>CFBundleVersion</key>
				<string>2.0.3</string>
				<key>CanShowSelectedItemsWhenRun</key>
				<false/>
				<key>CanShowWhenRun</key>
				<true/>
				<key>Category</key>
				<array>
					<string>AMCategoryUtilities</string>
				</array>
				<key>Class Name</key>
				<string>RunShellScriptAction</string>
				<key>InputUUID</key>
				<string>6C1E4F86-3D2A-4B8E-9E0B-0F5A2C1D7E01</string>
				<key>Keywords</key>
				<array>
					<string>Shell</string>
					<string>Script</string>
				</array>
				<key>OutputUUID</key>
				<string>6C1E4F86-3D2A-4B8E-9E0B-0F5A2C1D7E02</string>
				<key>UUID</key>
				<string>6C1E4F86-3D2A-4B8E-9E0B-0F5A2C1D7E03</string>
				<key>UnlocalizedApplications</key>
				<array>
					<string>Automator</string>
				</array>
				<key>arguments</key>
				<dict/>
				<key>isViewVisible</key>
				<integer>1</integer>
			</dict>
			<key>isViewVisible</key>
			<integer>1</integer>
		</dict>
	</array>
	<key>connectors</key>
	<dict/>
	<key>workflowMetaData</key>
	<dict>
		<key>applicationBundleIDsByPath</key>
		<dict/>
		<key>applicationPaths</key>
		<array/>
		<key>inputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>outputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>presentationMode</key>
		<integer>15</integer>
		<key>processesInput</key>
		<false/>
		<key>serviceInputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>serviceOutputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>serviceProcessesInput</key>
		<false/>
		<key>systemImageName</key>
		<string>NSActionTemplate</string>
		<key>useAutomaticInputType</key>
		<false/>
		<key>workflowTypeIdentifier</key>
		<string>com.apple.Automator.servicesMenu</string>
	</dict>
</dict>
</plist>
"#,
        command = xml_escape(command)
    )
}

fn write_workflow(label: &str, exe: &Path, sub: &str) -> Result<()> {
    let dir = workflow_dir(label)?.join("Contents");
    std::fs::create_dir_all(&dir).with_context(|| format!("Could not create {}", dir.display()))?;
    let exe = exe.display().to_string().replace('\'', r"'\''");
    let command = format!("'{exe}' {sub} --gui \"$@\"");
    std::fs::write(dir.join("Info.plist"), info_plist(label))?;
    std::fs::write(dir.join("document.wflow"), document_wflow(&command))?;
    Ok(())
}

pub fn install() -> Result<String> {
    let home = super::home()?;
    let exe = super::copy_self_to(
        &home.join("Library/Application Support/Folio Convert"),
        "folio-convert",
    )?;
    write_workflow(super::PDF_LABEL, &exe, "pdf")?;
    write_workflow(super::MD_LABEL, &exe, "md")?;
    // Ask macOS to pick up the new services right away.
    let _ = std::process::Command::new("/System/Library/CoreServices/pbs")
        .arg("-update")
        .status();
    Ok(format!(
        "Installed two Quick Actions in {}.\nProgram copied to {}\n\
         In Finder: right-click a file > Quick Actions > {} / {}.\n\
         If they don't show, enable them in System Settings > Keyboard > Keyboard Shortcuts > Services.",
        services_dir()?.display(),
        exe.display(),
        super::PDF_LABEL,
        super::MD_LABEL
    ))
}

pub fn uninstall() -> Result<String> {
    let mut removed = 0;
    for label in [super::PDF_LABEL, super::MD_LABEL] {
        if std::fs::remove_dir_all(workflow_dir(label)?).is_ok() {
            removed += 1;
        }
    }
    let _ = std::process::Command::new("/System/Library/CoreServices/pbs")
        .arg("-update")
        .status();
    Ok(format!("Removed {removed} Quick Actions."))
}
