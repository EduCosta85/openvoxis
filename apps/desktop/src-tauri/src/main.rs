#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use meeting_core::{Clock, Session};
use platform::DemoClock;
use std::sync::Mutex;
use storage::Store;
use tauri::{Manager, State};
struct App(Mutex<Store>, DemoClock);

#[tauri::command]
fn sessions(app: State<App>, action: String, id: Option<String>) -> Result<Vec<Session>, String> {
    let db = app.0.lock().map_err(|_| "Storage unavailable")?;
    let now = app.1.now_ms();
    match action.as_str() {
        "start" => db.start(now),
        "stop" => db.stop(id.as_deref().ok_or("Missing session")?, now),
        "list" => Ok(()),
        _ => return Err("Unknown session command".into()),
    }
    .map_err(|e| e.to_string())?;
    db.list(now).map_err(|e| e.to_string())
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
            ));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![sessions])
        .run(tauri::generate_context!())
        .expect("OpenVoxis startup failed");
}
