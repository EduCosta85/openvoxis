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

fn capture_if_current(
    expected: Option<&str>,
    mut probe: impl FnMut() -> Result<String, String>,
    capture: impl FnOnce() -> Result<(), String>,
) -> Result<bool, String> {
    let Some(expected) = expected else {
        capture()?;
        return Ok(true);
    };
    if expected.trim().is_empty() || probe()? != expected {
        return Ok(false);
    }
    capture()?;
    Ok(probe()? == expected)
}

#[test]
fn sharing_is_revalidated_before_and_after_capture() {
    for (before, after, called, keep) in [
        ("", "", false, false),
        ("Sam", "", true, false),
        ("Sam", "Lee", true, false),
        ("Sam", "Sam", true, true),
    ] {
        let mut signals = [before, after].into_iter();
        let mut captured = false;
        let result = capture_if_current(
            Some("Sam"),
            || Ok(signals.next().unwrap().into()),
            || {
                captured = true;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(captured, called);
        assert_eq!(result, keep);
    }
    assert!(capture_if_current(
        None,
        || panic!("ordinary capture must not probe Teams"),
        || Ok(())
    )
    .unwrap());
    let mut signals = [Ok("Sam".into()), Err("Window closed".into())].into_iter();
    assert!(capture_if_current(Some("Sam"), || signals.next().unwrap(), || Ok(())).is_err());
}

#[tauri::command]
pub async fn add_screen(
    app: tauri::AppHandle,
    id: String,
    at: u64,
    capture: bool,
    similar: Option<bool>,
    heic: Option<bool>,
    shared_region: Option<String>,
    shared_presenter: Option<String>,
    margins: Option<[u8; 4]>,
    target: Option<String>,
) -> Result<Option<PathBuf>, String> {
    let key = uuid::Uuid::parse_str(&id)
        .map_err(|e| e.to_string())?
        .to_string();
    let dir = app.state::<App>().3.join(&key);
    if dir.is_symlink() {
        return Err("Linked directory".into());
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let chosen = if capture || target.is_some() {
        None
    } else {
        let Some(file) = rfd::AsyncFileDialog::new()
            .add_filter("PNG", &["png"])
            .pick_file()
            .await
        else {
            return Ok(None);
        };
        Some(file.path().to_path_buf())
    };
    tauri::async_runtime::spawn_blocking(move || {
        let path = dir.join(format!("screen-{}.png", uuid::Uuid::new_v4()));
        let mut pending = PendingImage(Some(path.clone()));
        let mut previous = None;
        if let Some(window) = target.as_deref() {
            recording(&app.state::<App>(), &key)?;
            let mut crop = check_crop(margins.unwrap_or_default())?;
            if let Some(expected) = shared_region.as_deref() {
                let Some(region) = parse_region(expected) else {
                    return Ok(None);
                };
                let Some(inner) = intersect_crop(crop, region) else {
                    return Ok(None);
                };
                crop = inner;
            }
            let region = shared_region.is_some();
            let expected = shared_region.as_deref().or(shared_presenter.as_deref());
            if !capture_if_current(
                expected,
                || presenter(window, region),
                || window_request(Some((window, &path)), crop).map(|_| ()),
            )? {
                // PendingImage drops the transient file before OCR or persistence.
                return Ok(None);
            }
            let state = app.state::<App>();
            recording(&state, &key)?;
            let raw = state
                .0
                .lock()
                .map_err(|_| "Storage unavailable")?
                .get(&key, "screens")
                .map_err(|e| e.to_string())?;
            let prior: Vec<Value> = serde_json::from_str(&raw).unwrap_or_default();
            if similar == Some(true) {
                previous = prior.last().cloned();
            }
            if duplicate(&prior, &path) {
                return Ok(None);
            }
        } else if let Some(source) = chosen {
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
        if let (Some(last), Ok(text)) = (&previous, &result) {
            if near_duplicate(last, &path, text) {
                return Ok(None);
            }
        }
        let mut source_hash=None;
        if heic==Some(true) && target.is_some(){
            if let Some(compressed)=convert(&path,"heic"){
                source_hash=digest(&path);
                pending=compressed;
            }
        }
        let path=pending.0.clone().ok_or("Missing frame")?;
        let problem = result.as_ref().err().cloned();
        let state = app.state::<App>();
        let db = state.0.lock().map_err(|_| "Storage unavailable")?;
        if target.is_some() {
            recording(&state, &key)?;
        }
        let raw = db.get(&key, "screens").map_err(|e| e.to_string())?;
        let mut events: Vec<Value> = if raw.is_empty() {
            vec![]
        } else {
            serde_json::from_str(&raw).map_err(|e| e.to_string())?
        };
        events.push(json!({"at":at,"path":path,"sourceHash":source_hash,"text":result.unwrap_or_default(),"error":problem}));
        events.sort_by(|a, b| {
            a["at"]
                .as_f64()
                .partial_cmp(&b["at"].as_f64())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        db.put(&key, "screens", &json!(events).to_string())
            .map_err(|e| e.to_string())?;
        pending.0 = None;
        Ok(Some(path))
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
                || path
                    .extension()
                    .is_none_or(|ext| ext != "png" && ext != "heic")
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

fn check_crop([left, top, right, bottom]: [u8; 4]) -> Result<[u8; 4], String> {
    if left.saturating_add(right) > 90 || top.saturating_add(bottom) > 90 {
        return Err("Keep at least 10% of each window dimension".into());
    }
    Ok([left, top, right, bottom])
}
#[test]
fn crop_bounds() {
    assert!(check_crop([0, 0, 0, 0]).is_ok());
    assert!(check_crop([5, 20, 75, 5]).is_ok());
    assert!(check_crop([50, 0, 41, 0]).is_err());
    assert!(check_crop([0, 255, 0, 255]).is_err());
}
type Choices = Vec<(String, String)>;

#[cfg(target_os = "macos")]
fn window_request(target: Option<(&str, &Path)>, margins: [u8; 4]) -> Result<Choices, String> {
    use std::ffi::{c_char, CStr, CString};
    extern "C" {
        fn ov_windows(
            selection: *const c_char,
            dest: *const c_char,
            margins: *const u8,
        ) -> *mut c_char;
        fn ov_release(value: *mut c_char);
    }
    let args = if let Some((key, path)) = target {
        Some((
            CString::new(key).map_err(|_| "Invalid selection")?,
            CString::new(path.to_str().ok_or("Invalid path")?).map_err(|_| "Invalid path")?,
        ))
    } else {
        None
    };
    // Keep both strings alive until the synchronous bridge returns.
    unsafe {
        let raw = match &args {
            Some((key, path)) => ov_windows(key.as_ptr(), path.as_ptr(), margins.as_ptr()),
            None => ov_windows(std::ptr::null(), std::ptr::null(), std::ptr::null()),
        };
        if raw.is_null() {
            return Err("Window unavailable. Check Screen Recording permission.".into());
        }
        let result =
            serde_json::from_slice(CStr::from_ptr(raw).to_bytes()).map_err(|e| e.to_string());
        ov_release(raw);
        result
    }
}

#[cfg(target_os = "windows")]
fn window_request(target: Option<(&str, &Path)>, margins: [u8; 4]) -> Result<Choices, String> {
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.creation_flags(0x08000000)
        .env("OV_MARGINS", margins.map(|x| x.to_string()).join(","))
        .env_remove("OV_IMAGE")
        .env_remove("OV_TARGET");
    if let Some((key, path)) = target {
        cmd.env("OV_TARGET", key).env("OV_IMAGE", path);
    }
    let out = cmd
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("../../../../native/windows/window.ps1"),
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Selected window unavailable".into());
    }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn window_request(_: Option<(&str, &Path)>, _: [u8; 4]) -> Result<Choices, String> {
    Err("Window capture unavailable".into())
}

fn recording(app: &App, id: &str) -> Result<(), String> {
    if !app
        .2
        .lock()
        .map_err(|_| "Audio unavailable")?
        .as_ref()
        .is_some_and(|(key, _)| key == id)
    {
        return Err("Recording ended".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn available_windows(app: tauri::AppHandle, id: String) -> Result<Choices, String> {
    recording(&app.state::<App>(), &id)?;
    tauri::async_runtime::spawn_blocking(|| window_request(None, [0; 4]))
        .await
        .map_err(|e| e.to_string())?
}

struct PendingImage(Option<PathBuf>);
impl Drop for PendingImage {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = fs::remove_file(path);
        }
    }
}

fn duplicate(events: &[Value], path: &Path) -> bool {
    let Some(previous) = events
        .last()
        .and_then(|item| item["path"].as_str())
        .map(Path::new)
    else {
        return false;
    };
    if previous.parent() != path.parent() || previous.is_symlink() || !previous.is_file() {
        return false;
    }
    if previous.extension().is_some_and(|e| e == "heic") {
        return events
            .last()
            .and_then(|v| v["sourceHash"].as_str())
            .is_some_and(|hash| digest(path).as_deref() == Some(hash));
    }
    match (fs::metadata(previous), fs::metadata(path)) {
        (Ok(a), Ok(b)) if a.len() == b.len() && a.len() <= 32 * 1024 * 1024 => {
            matches!((fs::read(previous),fs::read(path)),(Ok(x),Ok(y)) if x==y)
        }
        _ => false,
    }
}

#[test]
fn automatic_snapshots_discard_only_exact_repeats_and_clean_up() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&dir).unwrap();
    let first = dir.join("first.png");
    let next = dir.join("second.png");
    fs::write(&first, b"sample").unwrap();
    let events = [json!({"path":first})];
    {
        let _guard = PendingImage(Some(next.clone()));
        fs::write(&next, b"sample").unwrap();
        assert!(duplicate(&events, &next));
        fs::write(&next, b"change").unwrap();
        assert!(!duplicate(&events, &next));
        assert!(!duplicate(&[json!({"path":null})], &next));
    }
    assert!(!next.exists());
    fs::remove_file(first).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[tauri::command]
pub async fn describe_frame(
    key: Option<String>,
    app: tauri::AppHandle,
    id: String,
    expected: String,
    model: String,
    pt: bool,
) -> Result<(), String> {
    let job = jobs::Job::register(key.as_deref())?;
    let key = uuid::Uuid::parse_str(&id)
        .map_err(|e| e.to_string())?
        .to_string();
    let state = app.state::<App>();
    let python = models::python(state.3.parent().ok_or("Missing data directory")?)?;
    let path = stored_image(&state, &key, &expected)?;
    let image = path.clone();

    let output = tauri::async_runtime::spawn_blocking(move || {
        let temp = png_copy(&image).map_err(|e| e.to_string())?;
        job.run(
            std::process::Command::new(python)
                .args([
                    "-I",
                    "-X",
                    "utf8",
                    "-c",
                    include_str!("../../../../workers/assistant/figure.py"),
                    &model,
                    if pt { "pt" } else { "en" },
                ])
                .arg(temp.0.as_ref().unwrap_or(&image)),
            "assistant",
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .lines()
            .last()
            .unwrap_or("Vision model error")
            .to_string());
    }
    let db = state.0.lock().map_err(|_| "Storage unavailable")?;
    let latest = db.get(&key, "screens").map_err(|e| e.to_string())?;
    let mut events: Vec<Value> = serde_json::from_str(&latest).map_err(|e| e.to_string())?;
    let entry = events
        .iter_mut()
        .find(|item| item["path"].as_str() == path.to_str())
        .ok_or("Image removed")?;
    entry["description"] =
        Value::String(String::from_utf8_lossy(&output.stdout).trim().to_string());
    db.put(&key, "screens", &json!(events).to_string())
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
fn presenter(target: &str, region: bool) -> Result<String, String> {
    use std::ffi::{c_char, CStr, CString};
    extern "C" {
        fn ov_windows(
            selection: *const c_char,
            dest: *const c_char,
            margins: *const u8,
        ) -> *mut c_char;
        fn ov_release(text: *mut c_char);
    }
    let key = CString::new(target).map_err(|_| "Invalid selection")?;
    // A null destination requests an accessibility probe without capturing pixels.
    unsafe {
        let flag = 1u8;
        let ptr = ov_windows(
            key.as_ptr(),
            std::ptr::null(),
            if region { &flag } else { std::ptr::null() },
        );
        if ptr.is_null() {
            return Err("Select a visible Teams window and check Accessibility and Screen Recording permissions".into());
        }
        let name = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        ov_release(ptr);
        Ok(name)
    }
}

#[cfg(target_os = "windows")]
fn presenter(target: &str, region: bool) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell.exe")
        .creation_flags(0x08000000)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("../../../../native/windows/share.ps1"),
        ])
        .env("OV_TARGET", target)
        .env("OV_REGION", if region { "1" } else { "0" })
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Select a visible Teams window".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn presenter(_: &str, _region: bool) -> Result<String, String> {
    Err("Teams sharing unavailable".into())
}

// The accessibility APIs use window-relative points or pixels. Round inward
// and never widen a manually selected area, even when Teams changes layout.
fn parse_region(raw: &str) -> Option<[u8; 4]> {
    let (speaker, [w, h, x, y, width, height]): (String, [f64; 6]) =
        serde_json::from_str(raw).ok()?;
    if speaker.trim().is_empty()
        || w < 240.
        || h < 120.
        || x < 0.
        || y < 0.
        || width < 120.
        || height < 80.
        || x + width > w
        || y + height > h
        || width * height >= 0.98 * w * h
    {
        return None;
    }
    let edges =
        [x / w, y / h, (w - x - width) / w, (h - y - height) / h].map(|n| (n * 100.).ceil() as u8);
    check_crop(edges).ok()
}
fn intersect_crop(a: [u8; 4], b: [u8; 4]) -> Option<[u8; 4]> {
    check_crop(std::array::from_fn(|i| a[i].max(b[i]))).ok()
}
#[test]
fn shared_area_never_expands_the_manual_selection() {
    let area = parse_region(r#"["Alice",[1000,800,101,81,798,638]]"#).unwrap();
    assert_eq!(area, [11, 11, 11, 11]);
    assert_eq!(intersect_crop([20, 0, 0, 30], area), Some([20, 11, 11, 30]));
    assert_eq!(intersect_crop([85, 0, 0, 0], area), None);
    for raw in [
        "",
        "you",
        r#"["A",[1000,800,0,0,1000,800]]"#,
        r#"["A",[1000,800,-1,10,600,400]]"#,
        r#"["A",[1000,800,300,10,800,400]]"#,
        r#"["A",[1000,800,0,0,90,50]]"#,
    ] {
        assert_eq!(parse_region(raw), None);
    }
}
#[tauri::command]
pub async fn share_signal(
    app: tauri::AppHandle,
    id: String,
    target: String,
    region: Option<bool>,
) -> Result<String, String> {
    recording(&app.state::<App>(), &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let region = region.unwrap_or_default();
        let raw = presenter(&target, region)?;
        if region && parse_region(&raw).is_none() {
            return Ok(String::new());
        }
        Ok(raw)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn transition(events: &mut Vec<Value>, at: u64, name: &str) -> bool {
    let previous = events
        .iter()
        .rev()
        .find(|v| matches!(v["type"].as_str(), Some("share_start" | "share_end")))
        .filter(|v| v["type"] == "share_start")
        .and_then(|v| v["text"].as_str())
        .unwrap_or("");
    if previous == name {
        return false;
    }
    if !previous.is_empty() {
        events.push(json!({"type":"share_end","at":at,"text":""}));
    }
    if !name.is_empty() {
        events.push(json!({"type":"share_start","at":at,"text":name}));
    }
    true
}

pub fn update_share(db: &Store, id: &str, now: i64, name: &str) -> Result<(), String> {
    let (current, ms) = db.current(now).map_err(|e| e.to_string())?;
    if current != id {
        return Err("Recording ended".into());
    }
    let raw = db.get(id, "screens").map_err(|e| e.to_string())?;
    let mut events = if raw.is_empty() {
        vec![]
    } else {
        serde_json::from_str(&raw).map_err(|e| e.to_string())?
    };
    if transition(&mut events, ms as u64 / 1000, name.trim()) {
        db.put(id, "screens", &json!(events).to_string())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn share_event(app: State<App>, id: String, name: String) -> Result<(), String> {
    let db = app.0.lock().map_err(|_| "Storage unavailable")?;
    update_share(&db, &id, app.1.now_ms(), &name)
}

#[test]
fn sharing_transitions_do_not_duplicate_or_lose_presenter_changes() {
    let mut events = vec![];
    assert!(!transition(&mut events, 0, ""));
    assert!(transition(&mut events, 5, "Alex"));
    events.push(json!({"at":8,"text":"Slide"}));
    assert!(!transition(&mut events, 10, "Alex"));
    assert!(transition(&mut events, 12, "you"));
    assert!(transition(&mut events, 15, ""));
    assert!(!transition(&mut events, 19, ""));
    assert_eq!(events.len(), 5);
    assert_eq!(events[2]["type"], "share_end");
    assert_eq!(events[3]["text"], "you");
}

fn near_duplicate(last: &Value, path: &Path, text: &str) -> bool {
    if text.trim().is_empty() || last["text"].as_str() != Some(text) {
        return false;
    }
    let Some(previous) = last["path"].as_str().map(Path::new) else {
        return false;
    };
    if previous.parent() != path.parent() {
        return false;
    }
    let Ok(temp) = png_copy(previous) else {
        return false;
    };
    compare_png(temp.0.as_deref().unwrap_or(previous), path).unwrap_or(false)
}

// Decode bounded rows. Any unsupported image or decoding error keeps the new frame.
fn compare_png(a: &Path, b: &Path) -> Option<bool> {
    fn open(path: &Path) -> Option<png::Reader<std::io::BufReader<fs::File>>> {
        let meta = fs::symlink_metadata(path).ok()?;
        if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
            return None;
        }
        let image = png::Decoder::new(std::io::BufReader::new(fs::File::open(path).ok()?))
            .read_info()
            .ok()?;
        let info = image.info();
        if info.interlaced
            || info.animation_control.is_some()
            || info.bit_depth != png::BitDepth::Eight
            || !matches!(info.color_type, png::ColorType::Rgb | png::ColorType::Rgba)
            || info.width > 8192
            || info.height > 8192
            || image.output_buffer_size()? > 64 * 1024 * 1024
        {
            return None;
        }
        Some(image)
    }
    let (mut left, mut right) = (open(a)?, open(b)?);
    let (width, height) = left.info().size();
    if right.info().size() != (width, height)
        || left.output_color_type() != right.output_color_type()
    {
        return Some(false);
    }
    let stride = left.info().color_type.samples();
    let mut allowance = (width as usize * height as usize / 2000).min(900);
    for _ in 0..height {
        let x = left.next_row().ok()??;
        let y = right.next_row().ok()??;
        if x.data() != y.data() {
            for (a, b) in x
                .data()
                .chunks_exact(stride)
                .zip(y.data().chunks_exact(stride))
            {
                if a != b {
                    if allowance == 0 {
                        return Some(false);
                    }
                    allowance -= 1;
                }
            }
        }
    }
    left.finish().ok()?;
    right.finish().ok()?;
    Some(true)
}

#[test]
fn tiny_changes_require_matching_nonempty_ocr() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&dir).unwrap();
    let a = dir.join("old.png");
    let b = dir.join("new.png");
    let save = |path: &Path, n: usize| {
        let mut encoder = png::Encoder::new(fs::File::create(path).unwrap(), 100, 100);
        encoder.set_color(png::ColorType::Rgb);
        let mut pixels = vec![0u8; 30000];
        pixels[..n * 3].fill(255);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    };
    save(&a, 0);
    save(&b, 3);
    let event = json!({"text":"slide 1","path":a});
    assert!(near_duplicate(&event, &b, "slide 1"));
    assert!(!near_duplicate(&event, &b, "slide 2"));
    assert!(!near_duplicate(&json!({"text":"","path":a}), &b, ""));
    save(&b, 6);
    assert!(!near_duplicate(&event, &b, "slide 1"));
    fs::remove_dir_all(dir).unwrap();
}

// Correct capitalization only. No frame can add a word, speaker or timestamp.
pub fn apply_case(transcript: &str, screens: &str, assistant: &str) -> String {
    use std::collections::HashMap;
    let words = regex::Regex::new(r"\b[\p{L}\d]{3,48}\b").unwrap();
    let turns = regex::Regex::new(r"^\[(\d+):(\d\d)\] [^:]+: ").unwrap();
    let mut hints: HashMap<String, Vec<(Option<u64>, String)>> = HashMap::new();
    let mut add = |text: &str, at: Option<u64>| {
        for found in words.find_iter(text).take(500) {
            let term = found.as_str();
            if at.is_some() && !term.chars().skip(1).any(char::is_uppercase) {
                continue;
            }
            if !term.chars().any(char::is_alphabetic) {
                continue;
            }
            let entries = hints.entry(term.to_lowercase()).or_default();
            if entries.len() < 4096 {
                entries.push((at, term.to_owned()));
            }
        }
    };
    if let Ok(data) = serde_json::from_str::<Value>(assistant) {
        if let Some(text) = data["glossary"].as_str() {
            add(text, None);
        }
    }
    if let Ok(frames) = serde_json::from_str::<Vec<Value>>(screens) {
        for frame in frames.iter().take(4096) {
            if frame["error"].is_null() && matches!(frame["type"].as_str(), None | Some("screen")) {
                if let (Some(at), Some(text)) = (frame["at"].as_u64(), frame["text"].as_str()) {
                    add(text, Some(at));
                }
            }
        }
    }
    transcript
        .split('\n')
        .map(|line| {
            let Some(m) = turns.captures(line) else {
                return line.to_owned();
            };
            let Some(at) = m[1]
                .parse::<u64>()
                .ok()
                .and_then(|n| n.checked_mul(60))
                .and_then(|n| n.checked_add(m[2].parse().ok()?))
            else {
                return line.to_owned();
            };
            let start = m.get(0).unwrap().end();
            let body = words.replace_all(&line[start..], |caps: &regex::Captures| {
                let literal = &caps[0];
                hints
                    .get(&literal.to_lowercase())
                    .and_then(|options| {
                        options
                            .iter()
                            .filter(|(t, _)| t.is_none_or(|s| s <= at && at - s <= 90))
                            .max_by_key(|(t, _)| t.unwrap_or(u64::MAX))
                    })
                    .map(|(_, word)| word.clone())
                    .unwrap_or_else(|| literal.to_owned())
            });
            format!("{}{}", &line[..start], body)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn screen_terms_never_invent_speech() {
    let frames =
        r#"[{"at":10,"text":"OpenVoxis SQL secret"},{"at":15,"text":"NEW","error":"failed"}]"#;
    let glossary = r#"{"glossary":"GitHub"}"#;
    let text = "[00:01] mic: openvoxis\n[00:20] sql: openvoxis sql github new\n[02:00] mic: sql";
    assert_eq!(
        apply_case(text, frames, glossary),
        "[00:01] mic: openvoxis\n[00:20] sql: OpenVoxis SQL GitHub new\n[02:00] mic: sql"
    );
    assert_eq!(apply_case("", frames, glossary), "");
    assert_eq!(apply_case(text, "bad", "bad"), text);
}

fn stored_image(state: &App, key: &str, expected: &str) -> Result<PathBuf, String> {
    let dir = state.3.join(key);
    let raw = state
        .0
        .lock()
        .map_err(|_| "Storage unavailable")?
        .get(key, "screens")
        .map_err(|e| e.to_string())?;
    let events: Vec<Value> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let path = PathBuf::from(
        events
            .iter()
            .find(|e| e["path"].as_str() == Some(expected))
            .and_then(|item| item["path"].as_str())
            .ok_or("Missing image")?,
    );
    if dir.is_symlink()
        || path.parent() != Some(&dir)
        || !path.is_file()
        || path.is_symlink()
        || !path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("screen-"))
        || path
            .extension()
            .is_none_or(|ext| ext != "png" && ext != "heic")
    {
        return Err("Invalid screen path".into());
    }

    Ok(path)
}

fn repair_text(events: &mut [Value], expected: &str, text: String) -> Result<(), String> {
    let frame = events
        .iter_mut()
        .find(|e| {
            e["path"].as_str() == Some(expected)
                && e["error"].is_string()
                && e["text"].as_str() == Some("")
        })
        .ok_or("Image removed or already repaired")?;
    frame["text"] = Value::String(text);
    frame["error"] = Value::Null;
    Ok(())
}

#[tauri::command]
pub async fn retry_ocr(app: tauri::AppHandle, id: String, expected: String) -> Result<(), String> {
    let key = uuid::Uuid::parse_str(&id)
        .map_err(|e| e.to_string())?
        .to_string();
    let state = app.state::<App>();
    let path = stored_image(&state, &key, &expected)?;
    let text = tauri::async_runtime::spawn_blocking(move || read(&path))
        .await
        .map_err(|e| e.to_string())??;
    // Re-read after OCR so concurrent descriptions, captures and deletions win.
    let db = state.0.lock().map_err(|_| "Storage unavailable")?;
    let raw = db.get(&key, "screens").map_err(|e| e.to_string())?;
    let mut events: Vec<Value> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    repair_text(&mut events, &expected, text)?;
    db.put(&key, "screens", &json!(events).to_string())
        .map_err(|e| e.to_string())
}

#[test]
fn retry_preserves_timing_and_never_restores_removed_images() {
    let mut events =
        [json!({"at":2.5,"path":"a","text":"","error":"failed","description":"Chart"})];
    assert!(repair_text(&mut events, "b", "wrong".into()).is_err());
    repair_text(&mut events, "a", "Words".into()).unwrap();
    assert_eq!(
        events[0],
        json!({"at":2.5,"path":"a","text":"Words","error":null,"description":"Chart"})
    );
    assert!(repair_text(&mut events, "a", "overwrite".into()).is_err());
    events[0]["path"] = Value::Null;
    assert!(repair_text(&mut events, "a", "restore".into()).is_err());
}

#[tauri::command]
pub fn capture_access() -> Value {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn ov_capture_access() -> i32;
        }
        let flags = unsafe { ov_capture_access() };
        let microphone = ["unknown", "allowed", "denied", "restricted"][(flags & 3) as usize];
        json!({"microphone":microphone,"screen":flags&4!=0,"accessibility":flags&8!=0})
    }
    #[cfg(not(target_os = "macos"))]
    {
        Value::Null
    }
}

fn digest(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    if fs::metadata(path).ok()?.len() > 32 * 1024 * 1024 {
        return None;
    }
    Some(
        Sha256::digest(fs::read(path).ok()?)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    )
}

fn convert(path: &Path, format: &str) -> Option<PendingImage> {
    #[cfg(target_os = "macos")]
    {
        let meta = fs::symlink_metadata(path).ok()?;
        if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
            return None;
        }
        let dest = path.with_file_name(format!("screen-{}.{}", uuid::Uuid::new_v4(), format));
        let pending = PendingImage(Some(dest.clone()));
        let status = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", format])
            .arg(path)
            .arg("--out")
            .arg(&dest)
            .output()
            .ok()?;
        if status.status.success() && fs::metadata(&dest).ok()?.len() > 0 {
            return Some(pending);
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (path, format);
    None
}

fn png_copy(path: &Path) -> std::io::Result<PendingImage> {
    if path.extension().is_some_and(|e| e == "heic") {
        return convert(path, "png").ok_or_else(|| std::io::Error::other("Cannot decode HEIC"));
    }
    Ok(PendingImage(None))
}

#[tauri::command]
pub async fn frame_preview(
    app: tauri::AppHandle,
    id: String,
    expected: String,
) -> Result<tauri::ipc::Response, String> {
    let key = uuid::Uuid::parse_str(&id)
        .map_err(|e| e.to_string())?
        .to_string();
    let path = stored_image(&app.state::<App>(), &key, &expected)?;
    tauri::async_runtime::spawn_blocking(move || {
        let temp = png_copy(&path).map_err(|e| e.to_string())?;
        let png = temp.0.as_ref().ok_or("Expected HEIC")?;
        if fs::metadata(png).map_err(|e| e.to_string())?.len() > 32 * 1024 * 1024 {
            return Err("Preview too large".to_string());
        }
        Ok(tauri::ipc::Response::new(
            fs::read(png).map_err(|e| e.to_string())?,
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(target_os = "macos")]
#[test]
fn heic_round_trip_and_duplicate() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&dir).unwrap();
    let source = dir.join("screen-source.png");
    {
        let mut encoder = png::Encoder::new(fs::File::create(&source).unwrap(), 256, 256);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![128; 256 * 256 * 3])
            .unwrap();
    }
    {
        let saved = convert(&source, "heic").unwrap();
        let heic = saved.0.as_ref().unwrap();
        let frames = [json!({"path":heic,"sourceHash":digest(&source)})];
        assert!(duplicate(&frames, &source));
        let decoded = png_copy(heic).unwrap();
        assert!(fs::read(decoded.0.as_ref().unwrap())
            .unwrap()
            .starts_with(b"\x89PNG"));
        fs::write(&source, b"invalid").unwrap();
        assert!(!duplicate(&frames, &source));
        assert!(convert(&source, "heic").is_none());
    }
    fs::remove_file(source).unwrap();
    fs::remove_dir(dir).unwrap();
}
