use super::*;
use serde_json::{json, Value};
use std::{fs, path::Path};

#[cfg(target_os = "macos")]
fn read(path: &Path) -> Result<String, String> {
    use std::ffi::{c_char, CStr, CString};
    extern "C" {
        fn ov_read(path: *const c_char) -> *mut c_char;
        fn ov_release(text: *mut c_char);
    }
    let path = CString::new(path.to_str().ok_or("Invalid path")?).map_err(|e| e.to_string())?;
    // Vision returns a strdup allocation, released here after copying it.
    unsafe {
        let raw = ov_read(path.as_ptr());
        if raw.is_null() {
            return Err("Vision could not read this image".into());
        }
        let text = CStr::from_ptr(raw).to_string_lossy().into_owned();
        ov_release(raw);
        Ok(text)
    }
}
#[cfg(target_os = "windows")]
fn read(path: &Path) -> Result<String, String> {
    let output = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("../../../../native/windows/text.ps1"),
        ])
        .env("OV_IMAGE", path)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("Windows OCR unavailable".into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn read(_: &Path) -> Result<String, String> {
    Err("OCR unavailable".into())
}

#[tauri::command]
pub async fn add_screen(
    app: tauri::AppHandle,
    id: String,
    at: u64,
    capture: bool,
) -> Result<(), String> {
    let key = uuid::Uuid::parse_str(&id)
        .map_err(|e| e.to_string())?
        .to_string();
    let dir = app.state::<App>().3.join(&key);
    if dir.is_symlink() {
        return Err("Linked directory".into());
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let chosen = if capture {
        None
    } else {
        let Some(file) = rfd::AsyncFileDialog::new()
            .add_filter("PNG", &["png"])
            .pick_file()
            .await
        else {
            return Ok(());
        };
        Some(file.path().to_path_buf())
    };
    tauri::async_runtime::spawn_blocking(move || {
        let path = dir.join(format!("screen-{}.png", uuid::Uuid::new_v4()));
        if let Some(source) = chosen {
            if source.is_symlink()
                || source.metadata().map_err(|e| e.to_string())?.len() > 32 * 1024 * 1024
            {
                return Err("Invalid image or larger than 32 MB".into());
            }
            let bytes = fs::read(source).map_err(|e| e.to_string())?;
            if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err("Expected PNG".into());
            }
            fs::write(&path, bytes).map_err(|e| e.to_string())?;
        } else {
            #[cfg(target_os = "macos")]
            {
                let status = std::process::Command::new("/usr/sbin/screencapture")
                    .args(["-i", "-x", "-t", "png"])
                    .arg(&path)
                    .status()
                    .map_err(|e| e.to_string())?;
                if !status.success() || !path.is_file() {
                    return Err("Selection cancelled or permission missing".into());
                }
            }
            #[cfg(not(target_os = "macos"))]
            return Err("Choose a PNG".into());
        }
        let result = read(&path);
        let problem = result.as_ref().err().cloned();
        let state = app.state::<App>();
        let db = state.0.lock().map_err(|_| "Storage unavailable")?;
        let raw = db.get(&key, "screens").map_err(|e| e.to_string())?;
        let mut events: Vec<Value> = if raw.is_empty() {
            vec![]
        } else {
            serde_json::from_str(&raw).map_err(|e| e.to_string())?
        };
        events.push(json!({"at":at,"path":path,"text":result.unwrap_or_default(),"error":problem}));
        events.sort_by_key(|e| e["at"].as_u64());
        db.put(&key, "screens", &json!(events).to_string())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn clear(db: &Store, dir: &Path, id: &str) -> Result<(), String> {
    if dir.is_symlink() {
        return Err("Linked directory".into());
    }
    let raw = db.get(id, "screens").map_err(|e| e.to_string())?;
    if raw.is_empty() {
        return Ok(());
    }
    let mut events: Vec<Value> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    for item in &mut events {
        if let Some(file) = item["path"].as_str() {
            let path = Path::new(file);
            if path.parent() != Some(dir)
                || !path
                    .file_name()
                    .is_some_and(|p| p.to_string_lossy().starts_with("screen-"))
                || path.extension().is_none_or(|ext| ext != "png")
            {
                return Err("Unexpected image path".into());
            }
            if path.try_exists().map_err(|e| e.to_string())? {
                fs::remove_file(path).map_err(|e| e.to_string())?
            }
            item["path"] = Value::Null;
        }
    }
    db.put(id, "screens", &json!(events).to_string())
        .map_err(|e| e.to_string())
}
