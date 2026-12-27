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
    extern "C" {
        fn ov_teams_input() -> i32;
        fn ov_teams_windows() -> i32;
    }
    // The native probe only returns a boolean. No audio samples leave Core Audio.
    if unsafe { ov_teams_input() } == 1 {
        return Ok(true);
    }
    match unsafe { ov_teams_windows() } {
        1 => Ok(true),
        0 => Ok(false),
        -1 => Err("Allow Accessibility for OpenVoxis to check Teams windows".into()),
        _ => Err("Teams windows unavailable. Retrying automatically.".into()),
    }
}
#[cfg(target_os = "windows")]
fn detect() -> Result<bool, String> {
    use std::os::windows::process::CommandExt;
    let script = r#"$ErrorActionPreference='Stop'
 Add-Type -AssemblyName UIAutomationClient
 $desktop = [Windows.Automation.AutomationElement]::RootElement
 $condition = [Windows.Automation.Condition]::TrueCondition
 $ids = @(Get-Process -Name ms-teams,Teams -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
 if ($ids.Count -eq 0) { exit 0 }
 $consent = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone'
 $entries = @(Get-ChildItem -Path "$consent\MSTeams_*","$consent\NonPackaged\*#Teams.exe","$consent\NonPackaged\*#ms-teams.exe" -ErrorAction SilentlyContinue)
 foreach ($key in $entries) {
   $start = $key.GetValue('LastUsedTimeStart')
   $stop = $key.GetValue('LastUsedTimeStop')
   if ($start -gt 0 -and $null -ne $stop -and $stop -eq 0) { 'yes'; exit 0 }
 }
 foreach ($w in $desktop.FindAll([Windows.Automation.TreeScope]::Children, $condition)) {
 if ($ids -contains $w.Current.ProcessId -and $w.Current.Name -match 'Meeting|Reuni.o|Call with|Chamada com') { 'yes'; break }
 }"#;
    let out = std::process::Command::new("powershell.exe")
        .creation_flags(0x08000000)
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
pub async fn report(content: String, open: Option<bool>) -> Result<bool, String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_file_name("meeting.html")
        .add_filter("HTML", &["html"])
        .save_file()
        .await
    else {
        return Ok(false);
    };
    if !file
        .path()
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("html"))
        || file.path().is_symlink()
    {
        return Err("Choose a regular .html file".into());
    }
    let html=format!("<!doctype html><meta charset=utf-8><title>OpenVoxis</title><style>body{{max-width:760px;margin:3em auto;font:17px/1.6 system-ui}}pre{{font:inherit;white-space:pre-wrap;overflow-wrap:anywhere}}</style><h1>OpenVoxis</h1><pre>{}</pre>",escape(&content));
    file.write(html.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    if open == Some(true) {
        #[cfg(target_os = "macos")]
        let program = "/usr/bin/open";
        #[cfg(target_os = "windows")]
        let program = "explorer.exe";
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let program = "xdg-open";
        std::process::Command::new(program)
            .arg(file.path())
            .spawn()
            .map_err(|e| e.to_string())?;
    }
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

#[tauri::command]
pub async fn documents() -> Result<Vec<(String, String)>, String> {
    let selection = rfd::AsyncFileDialog::new()
        .add_filter("Markdown / Text", &["md", "txt"])
        .pick_files()
        .await
        .unwrap_or_default();
    let mut files = vec![];
    for file in selection.into_iter().take(8) {
        let p = file.path();
        if p.is_symlink() || !p.is_file() || !p.extension().is_some_and(|e| e == "md" || e == "txt")
        {
            return Err("Expected regular .md or .txt file".into());
        }
        if p.metadata().map_err(|e| e.to_string())?.len() > 512 * 1024 {
            return Err("Maximum size is 512 KiB per document".into());
        }
        files.push((
            file.file_name(),
            std::fs::read_to_string(p).map_err(|e| e.to_string())?,
        ))
    }
    Ok(files)
}
#[tauri::command]
pub fn references(
    app: State<App>,
    id: String,
    question: String,
) -> Result<Vec<(String, String)>, String> {
    let words: Vec<String> = question
        .split_whitespace()
        .map(|s| {
            s.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|s| s.chars().count() >= 4)
        .collect();
    let rows = app
        .0
        .lock()
        .map_err(|_| "Storage unavailable")?
        .list(app.1.now_ms())
        .map_err(|e| e.to_string())?;
    let mut ranked = vec![];
    for row in rows.into_iter().filter(|r| r.id != id) {
        let title = if row.title.is_empty() {
            row.id.clone()
        } else {
            row.title
        };
        for line in row.transcript.lines() {
            let normalized = line.to_lowercase();
            let score = words
                .iter()
                .filter(|s| normalized.contains(s.as_str()))
                .count();
            if score > 0 {
                ranked.push((
                    score,
                    title.clone(),
                    line.chars().take(700).collect::<String>(),
                ))
            }
        }
    }
    ranked.sort_by_key(|r| std::cmp::Reverse(r.0));
    Ok(ranked.into_iter().take(8).map(|(_, a, b)| (a, b)).collect())
}

#[tauri::command]
pub fn active_notes(app: State<App>, id: String, note: Option<String>) -> Result<String, String> {
    let db = app.0.lock().map_err(|_| "Storage unavailable")?;
    let (current, at) = db.current(app.1.now_ms()).map_err(|e| e.to_string())?;
    if id != current {
        return Err("Recording ended".into());
    }
    if let Some(text) = note {
        let text = text.trim();
        if text.is_empty() || text.len() > 8192 {
            return Err("Invalid note".into());
        }
        db.append(
            &id,
            &format!("[{:02}:{:02}] {text}", at / 60000, (at / 1000) % 60),
        )
        .map_err(|e| e.to_string())?;
    }
    db.notes(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reveal(app: State<App>, id: String, track: String) -> Result<(), String> {
    let path = library_path(&app.3, Some(&id), Some(&track))?;
    launch_library_path(path, true)
}

#[tauri::command]
pub fn open_media(
    app: State<App>,
    id: Option<String>,
    track: Option<String>,
) -> Result<(), String> {
    launch_library_path(
        library_path(&app.3, id.as_deref(), track.as_deref())?,
        false,
    )
}

fn library_path(
    root: &std::path::Path,
    id: Option<&str>,
    track: Option<&str>,
) -> Result<std::path::PathBuf, String> {
    if root.is_symlink() || !root.is_dir() {
        return Err("Library unavailable".into());
    }
    let Some(id) = id else {
        return if track.is_none() {
            Ok(root.to_owned())
        } else {
            Err("Missing meeting".into())
        };
    };
    let key = uuid::Uuid::parse_str(id)
        .map_err(|e| e.to_string())?
        .to_string();
    let dir = root.join(key);
    if dir.is_symlink() || !dir.is_dir() {
        return Err("Meeting unavailable".into());
    }
    let Some(track) = track else { return Ok(dir) };
    if !matches!(track, "mic" | "system") {
        return Err("Unknown track".into());
    }
    let mut path = dir.join(format!("{track}.wav"));
    if track == "system" && !path.exists() {
        path = dir.join("system.m4a");
    }
    if path.is_symlink() || !path.is_file() {
        return Err("Track unavailable".into());
    }
    Ok(path)
}

fn launch_library_path(path: std::path::PathBuf, reveal: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let result = {
        let mut cmd = std::process::Command::new("/usr/bin/open");
        if reveal {
            cmd.arg("-R");
        }
        cmd.arg(path).spawn()
    };
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer.exe")
        .arg(if reveal {
            format!("/select,{}", path.display())
        } else {
            path.display().to_string()
        })
        .spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let result = std::process::Command::new("xdg-open")
        .arg(if reveal {
            path.parent().unwrap_or(&path)
        } else {
            &path
        })
        .spawn();
    let mut process = result.map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = process.wait();
    });
    Ok(())
}

#[tauri::command]
pub async fn call_panel(
    app: tauri::AppHandle,
    token: String,
    show: bool,
    pt: bool,
    recording: bool,
    ready: bool,
) -> Result<(), String> {
    let id = uuid::Uuid::parse_str(&token).map_err(err_panel)?;
    let label = format!("call-{id}");
    if !show {
        if let Some(window) = app.get_webview_window(&label) {
            window.destroy().map_err(err_panel)?;
        }
        return Ok(());
    }
    let url = format!(
        "index.html#call/{id}/{}/{}/{}",
        pt as u8, recording as u8, ready as u8
    );
    let mut builder =
        tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::App(url.into()))
            .title("OpenVoxis")
            .inner_size(360., 182.)
            .resizable(false)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .focusable(false)
            .visible_on_all_workspaces(true);
    if let Some(monitor) = app.primary_monitor().map_err(err_panel)? {
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        let x = (area.position.x as f64 + area.size.width as f64) / scale - 380.;
        let y = area.position.y as f64 / scale + 20.;
        builder = builder.position(x, y);
    }
    builder.build().map_err(err_panel)?;
    Ok(())
}
fn err_panel(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
pub fn show_library(app: tauri::AppHandle) -> Result<(), String> {
    let main = app
        .get_webview_window("main")
        .ok_or("Main window unavailable")?;
    main.show().map_err(err_panel)?;
    main.unminimize().map_err(err_panel)?;
    main.set_focus().map_err(err_panel)
}

pub fn prepare(plan: &serde_json::Value, automatic: bool) -> serde_json::Value {
    let text = |key: &str, limit| {
        plan[key]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(limit)
            .collect::<String>()
    };
    let mut saved = serde_json::json!({
        "agenda":text("agenda",12000),"glossary":text("glossary",2000),
        "minutes":plan["minutes"].as_u64().unwrap_or(0).min(1440),
        "items":[],"chat":[],"covered":[]
    });
    let mut cards = Vec::new();
    for card in plan["cards"].as_array().into_iter().flatten().take(12) {
        let field = |key: &str, limit| {
            card[key]
                .as_str()
                .unwrap_or_default()
                .trim()
                .chars()
                .take(limit)
                .collect::<String>()
        };
        let title = field("title", 200);
        let body = field("body", 2400);
        if !title.is_empty() && !body.is_empty() {
            cards.push(serde_json::json!({"title":title,"body":body,"collectionOnly":card["collectionOnly"]!=false}));
        }
    }
    saved["cards"] = serde_json::Value::Array(cards);
    let model = text("model", 256);
    if automatic
        && plan["automatic"] == true
        && !model.trim().is_empty()
        && !model.to_lowercase().contains("cloud")
    {
        saved["background"] = true.into();
        saved["reviewModel"] = model.trim().into();
    }
    saved
}

#[test]
fn plan_requires_consent_and_preserves_manual_mode() {
    let mut plan = serde_json::json!({"agenda":"Dates","minutes":30,"model":"local"});
    assert!(prepare(&plan, true)["reviewModel"].is_null());
    plan["automatic"] = true.into();
    assert_eq!(prepare(&plan, true)["reviewModel"], "local");
    assert!(prepare(&plan, false)["background"].is_null());
    assert_eq!(prepare(&plan, false)["agenda"], "Dates");
    plan["model"] = "remote:cloud".into();
    assert!(prepare(&plan, true)["reviewModel"].is_null());
}

#[test]
fn bounded_meeting_cards_do_not_activate_review() {
    let card = serde_json::json!({"title":" Scope ","body":"é".repeat(3000),"unknown":true});
    let saved = prepare(&serde_json::json!({"cards":vec![card;15]}), false);
    assert_eq!(saved["cards"].as_array().unwrap().len(), 12);
    let first = &saved["cards"][0];
    assert_eq!(first["body"].as_str().unwrap().chars().count(), 2400);
    assert_eq!(first["title"], "Scope");
    assert_eq!(first["collectionOnly"], true);
    assert!(first.get("unknown").is_none() && saved.get("reviewModel").is_none());
}

#[test]
fn library_only_resolves_known_media() {
    use std::fs;
    let id = uuid::Uuid::new_v4().to_string();
    let root = std::env::temp_dir().join(&id);
    let dir = root.join(&id);
    fs::create_dir_all(&dir).unwrap();
    let resolve = |track| library_path(&root, Some(&id), track);
    assert_eq!(resolve(None).unwrap(), dir);
    assert!(library_path(&root, Some("../"), None).is_err());
    assert!(resolve(Some("system")).is_err());
    fs::write(dir.join("system.m4a"), b"fixture").unwrap();
    assert_eq!(resolve(Some("system")).unwrap(), dir.join("system.m4a"));
    assert!(resolve(Some("../system")).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.join("system.m4a"), dir.join("mic.wav")).unwrap();
        assert!(resolve(Some("mic")).is_err());
    }
    fs::remove_dir_all(root).unwrap();
}
