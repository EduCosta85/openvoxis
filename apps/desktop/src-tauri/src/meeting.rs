use super::*;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[cfg(target_os = "macos")]
const HOTKEY: &str = "Control+Alt+Super+M";
#[cfg(not(target_os = "macos"))]
const HOTKEY: &str = "Control+Alt+Shift+M";

pub fn install(app: &tauri::AppHandle) {
    let registration = app.global_shortcut().on_shortcut(HOTKEY, |handle, _, evt| {
        if evt.state == ShortcutState::Pressed {
            let _ = mark(handle.state::<App>());
        }
    });
    if let Err(e) = registration {
        eprintln!("Cannot register mark shortcut: {e}")
    }
}
pub fn uninstall(app: &tauri::AppHandle) {
    let _ = app.global_shortcut().unregister(HOTKEY);
}

#[tauri::command]
pub fn mark(app: State<App>) -> Result<String, String> {
    let db = app.0.lock().map_err(|_| "Storage unavailable")?;
    let (id, at) = db.current(app.1.now_ms()).map_err(|e| e.to_string())?;
    let value = format!("[{:02}:{:02}] ★", at / 60000, (at / 1000) % 60);
    db.append(&id, &value).map_err(|e| e.to_string())?;
    Ok(value)
}

#[tauri::command]
pub async fn teams() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(detect)
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(target_os = "macos")]
fn detect() -> Result<bool, String> {
    let script = r#"tell application "System Events"
 if not (exists application process "Microsoft Teams") then return false
 tell application process "Microsoft Teams"
  repeat with w in windows
   set t to name of w as text
   if t contains "Meeting" or t contains "Reunião" or t contains "Call with" or t contains "Chamada com" then return true
  end repeat
 end tell
 return false
end tell"#;
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", script])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Teams detection needs Accessibility and Automation access".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim() == "true")
}
#[cfg(target_os = "windows")]
fn detect() -> Result<bool, String> {
    let script = r#"Add-Type -AssemblyName UIAutomationClient
 $desktop = [Windows.Automation.AutomationElement]::RootElement
 $condition = [Windows.Automation.Condition]::TrueCondition
 $ids = @(Get-Process -Name ms-teams,Teams -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
 foreach ($w in $desktop.FindAll([Windows.Automation.TreeScope]::Children, $condition)) {
 if ($ids -contains $w.Current.ProcessId -and $w.Current.Name -match 'Meeting|Reuni.o|Call with|Chamada com') { 'yes'; break }
 }"#;
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Teams detection unavailable".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim() == "yes")
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn detect() -> Result<bool, String> {
    Ok(false)
}

#[tauri::command]
pub async fn report(content: String) -> Result<bool, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_file_name("meeting.html")
        .add_filter("HTML", &["html"])
        .save_file()
        .await
    else {
        return Ok(false);
    };
    let html=format!("<!doctype html><meta charset=utf-8><title>OpenVoxis</title><style>body{{max-width:760px;margin:3em auto;font:17px/1.6 system-ui}}pre{{font:inherit;white-space:pre-wrap;overflow-wrap:anywhere}}</style><h1>OpenVoxis</h1><pre>{}</pre>",escape(&content));
    file.write(html.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    Ok(true)
}
fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
#[test]
fn reports_escape_untrusted_meetings() {
    assert_eq!(escape("<script>&"), "&lt;script&gt;&amp;")
}
