#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use meeting_core::{Clock, Session};
use platform::capture::Capture;
use platform::DemoClock;
use std::path::PathBuf;
use std::sync::Mutex;
use storage::Store;
use tauri::{Manager, State};

struct App(
    Mutex<Store>,
    DemoClock,
    Mutex<Option<(String, Capture)>>,
    PathBuf,
);

#[tauri::command]
fn sessions(
    app: State<App>,
    action: String,
    id: Option<String>,
    mic: Option<bool>,
    system: Option<bool>,
) -> Result<Vec<Session>, String> {
    let db = app.0.lock().map_err(|_| "Storage unavailable")?;
    let now = app.1.now_ms();
    let mut active = app.2.lock().map_err(|_| "Audio unavailable")?;
    match action.as_str() {
        "start" => {
            db.start(now).map_err(|e| e.to_string())?;
            let session = db.list(now).map_err(|e| e.to_string())?.remove(0);
            if mic == Some(true) || system == Some(true) {
                match Capture::open(
                    &app.3.join(&session.id),
                    mic == Some(true),
                    system == Some(true),
                ) {
                    Ok(capture) => *active = Some((session.id, capture)),
                    Err(e) => {
                        db.interrupt(&session.id).map_err(|e| e.to_string())?;
                        return Err(e);
                    }
                }
            }
        }
        "stop" => {
            let key = id.as_deref().ok_or("Missing session")?;
            if active.as_ref().is_some_and(|(current, _)| current == key) {
                if let Some((_, mut capture)) = active.take() {
                    if let Err(e) = capture.close() {
                        db.interrupt(key).map_err(|e| e.to_string())?;
                        return Err(e);
                    }
                }
            }
            db.stop(key, now).map_err(|e| e.to_string())?;
        }
        "list" => (),
        _ => return Err("Unknown session command".into()),
    }
    db.list(now).map_err(|e| e.to_string())
}

#[tauri::command]
fn levels(app: State<App>) -> Result<Vec<u32>, String> {
    let mut active = app.2.lock().map_err(|_| "Audio unavailable")?;
    if let Some((_, capture)) = active.as_ref() {
        match capture.levels() {
            Ok(values) => return Ok(values),
            Err(e) => {
                let (key, mut capture) = active.take().unwrap();
                drop(active);
                let _ = capture.close();
                app.0
                    .lock()
                    .map_err(|_| "Storage unavailable")?
                    .interrupt(&key)
                    .map_err(|e| e.to_string())?;
                return Err(e);
            }
        }
    }
    Ok(vec![])
}

#[tauri::command]
fn tracks(app: State<App>, id: String) -> Vec<String> {
    if id.len() != 36 || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return vec![];
    }
    ["mic.wav", "system.wav"]
        .iter()
        .map(|name| app.3.join(&id).join(name))
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            // Only the owner may recover interrupted sessions.
            let lock = std::fs::File::create(dir.join("demo.lock"))?;
            lock.try_lock()
                .map_err(|e| std::io::Error::other(format!("Cannot acquire session lock: {e}")))?;
            app.manage(lock);
            app.manage(App(
                Mutex::new(Store::open(&dir.join("demo.sqlite"))?),
                DemoClock::default(),
                Mutex::new(None),
                dir.join("meetings"),
            ));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            sessions, levels, tracks, edit, transcribe
        ])
        .build(tauri::generate_context!())
        .expect("OpenVoxis startup failed")
        .run(|handle, event| {
            if let tauri::RunEvent::Exit = event {
                let app = handle.state::<App>();
                let _ = app.2.lock().map(|mut guard| guard.take());
            }
        });
}

#[tauri::command]
fn edit(
    app: State<App>,
    id: String,
    title: String,
    notes: String,
    tags: String,
    starred: bool,
) -> Result<(), String> {
    app.0
        .lock()
        .map_err(|_| "Storage unavailable")?
        .edit(&id, &title, &notes, &tags, starred)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn transcribe(app: State<'_, App>, id: String) -> Result<String, String> {
    let paths = tracks(app.clone(), id.clone());
    if paths.is_empty() {
        return Err("No audio".into());
    }
    let python = std::env::var_os("OPENVOXIS_PYTHON")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
        .ok_or("Set OPENVOXIS_PYTHON to an absolute Python executable with faster-whisper")?;
    let model = std::env::var_os("OPENVOXIS_MODEL")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.join("model.bin").is_file())
        .ok_or("Set OPENVOXIS_MODEL to a local faster-whisper model directory")?;
    let text = tauri::async_runtime::spawn_blocking(move || {
        let output = std::process::Command::new(python)
            .env("HF_HUB_OFFLINE", "1")
            .args([
                "-I",
                "-c",
                include_str!("../../../../workers/transcription/transcribe.py"),
            ])
            .arg(model)
            .args(paths)
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr)
                .lines()
                .last()
                .unwrap_or("Transcription failed")
                .to_string());
        }
        String::from_utf8(output.stdout).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    app.0
        .lock()
        .map_err(|_| "Storage unavailable")?
        .publish(&id, &text)
        .map_err(|e| e.to_string())?;
    Ok(text)
}
