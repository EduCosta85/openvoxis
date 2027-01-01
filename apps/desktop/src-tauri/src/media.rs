use super::*;
use meeting_core::Status;
use serde_json::Value;
use std::{fs, path::Path, process::Command, time::UNIX_EPOCH};
use uuid::Uuid;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn read(path: &Path) -> Result<Value, String> {
    if !path.try_exists().map_err(err)? {
        return Ok(Value::Null);
    }
    if path.is_symlink() {
        return Err("Linked file".into());
    }
    serde_json::from_slice(&fs::read(path).map_err(err)?).map_err(err)
}

fn lines(v: &Value) -> Result<String, String> {
    if v.is_null() {
        return Ok(String::new());
    }
    v.as_array()
        .ok_or("Invalid meeting file")?
        .iter()
        .map(|item| {
            let t = item["start_secs"]
                .as_f64()
                .or_else(|| item["time_secs"].as_f64())
                .unwrap_or(0.) as u64;
            let speaker = item["speaker"].as_str().unwrap_or("");
            let text = item["text"].as_str().ok_or("Missing text")?;
            Ok(format!(
                "[{:02}:{:02}] {}{}{}",
                t / 60,
                t % 60,
                speaker,
                if speaker.is_empty() { "" } else { ": " },
                text
            ))
        })
        .collect::<Result<Vec<_>, String>>()
        .map(|l| l.join("\n"))
}

pub(super) fn convert(input: &Path, out: &Path, job: &jobs::Job) -> Result<i64, String> {
    if !input.is_file() || input.is_symlink() {
        return Err("Expected regular media file".into());
    }
    let cmd = std::env::var_os("OPENVOXIS_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    if job.cancelled() {
        return Err("Cancelled".into());
    }
    let compact = out.extension().is_some_and(|x| x == "m4a");
    let mut command = Command::new(cmd);
    command
        .args([
            "-nostdin",
            "-n",
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(input)
        .args(["-map", "0:a:0", "-ac", "1", "-ar", "48000"]);
    if compact {
        command.args([
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            "-progress",
            "pipe:1",
            "-nostats",
        ]);
    } else {
        command.args(["-c:a", "pcm_s16le"]);
    }
    let child = command
        .arg(out)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("FFmpeg: {e}"))?;
    let output = job.conversion(child)?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .lines()
            .last()
            .unwrap_or("Conversion failed")
            .into());
    }
    if compact {
        let us = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| line.strip_prefix("out_time_us=")?.parse::<i64>().ok())
            .max()
            .filter(|n| *n > 0)
            .ok_or("Empty imported track")?;
        return Ok((us / 1000).max(1));
    }
    let frames = hound::WavReader::open(out).map_err(err)?.duration();
    if frames == 0 {
        return Err("Empty track".into());
    }
    Ok(frames as i64 / 48)
}

// Only carry review preferences forward. An imported transcript does not
// establish that all local audio was successfully transcribed.
fn review_preference(meta: &Value) -> Option<i64> {
    match meta.get("media_keep") {
        None | Some(Value::Null) => match meta.get("delete_audio_after_text") {
            Some(Value::Bool(true)) => Some(0),
            None | Some(Value::Bool(false)) => None,
            _ => Some(-1),
        },
        Some(value) if value == "forever" => Some(-1),
        Some(value) => Some(match value["days"].as_i64() {
            Some(n @ 0..=3650) if value.as_object().is_some_and(|obj| obj.len() == 1) => n,
            _ => -1,
        }),
    }
}

fn imported_tracks(dir: &Path) -> &'static str {
    match (
        dir.join("mic.wav").is_file(),
        dir.join("system.wav").is_file() || dir.join("system.m4a").is_file(),
    ) {
        (true, true) => "both",
        (true, false) => "mic",
        (false, true) => "system",
        _ => "",
    }
}

fn prepare(
    source: &Path,
    dir: &Path,
    id: String,
    zone: &str,
    compact: bool,
    job: &jobs::Job,
) -> Result<(Session, Option<i64>), String> {
    let name = source
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Invalid file name")?;
    let old = name.strip_suffix("_transcript.json");
    let side = |suffix: &str| source.with_file_name(format!("{}{suffix}", old.unwrap_or_default()));
    let meta = if old.is_some() {
        read(&side("_meta.json"))?
    } else {
        Value::Null
    };
    let mut duration = 0;
    let (transcript, notes) = if old.is_some() {
        let text = lines(&read(source)?)?;
        let notes = lines(&read(&side("_notes.json"))?)?;
        for name in ["mic", "system"] {
            let input = side(&format!("_{name}.m4a"));
            if input.try_exists().map_err(err)? {
                duration = duration.max(convert(&input, &dir.join(format!("{name}.wav")), job)?)
            }
        }
        if text.is_empty() && duration == 0 {
            return Err("Empty session".into());
        }
        (text, notes)
    } else {
        if source.extension().is_some_and(|s| s == "json") {
            return Err("Select *_transcript.json".into());
        }
        duration = convert(
            source,
            &dir.join(if compact { "system.m4a" } else { "system.wav" }),
            job,
        )?;
        (String::new(), String::new())
    };
    let started = meta["started_at"]
        .as_i64()
        .and_then(|n| n.checked_mul(1000))
        .or_else(|| from_filename(name, zone))
        .or_else(|| {
            if old.is_none() {
                from_container(source)
            } else {
                None
            }
        })
        .unwrap_or(
            source
                .metadata()
                .map_err(err)?
                .modified()
                .map_err(err)?
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64,
        );
    Ok((
        Session {
            id,
            started_ms: started,
            duration_ms: duration,
            status: Status::Completed,
            title: meta["title"].as_str().unwrap_or(old.unwrap_or(name)).into(),
            notes,
            transcript,
            starred: meta["starred"].as_bool().unwrap_or(false),
            tags: meta["tags"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", "),
        },
        review_preference(&meta),
    ))
}

#[tauri::command]
pub async fn import_files(
    app: tauri::AppHandle,
    zone: String,
    screens: Option<bool>,
    compact: Option<bool>,
    key: String,
    updates: tauri::ipc::Channel<Value>,
) -> Result<Vec<String>, String> {
    let job = jobs::Job::register(Some(&key))?;
    let files = rfd::AsyncFileDialog::new()
        .add_filter(
            "Media / Recorder",
            &[
                "wav", "m4a", "mp3", "flac", "aac", "mp4", "mov", "mkv", "webm", "ogg", "mts",
                "json",
            ],
        )
        .pick_files()
        .await
        .unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let data = app.state::<App>();
        let mut failed = vec![];
        let total = files.len();
        if total > 0 {
            if data.3.is_symlink() {
                return Err("Linked storage directory".into());
            }
            fs::create_dir_all(&data.3).map_err(err)?;
        }
        for (index, file) in files.into_iter().enumerate() {
            if job.cancelled() {
                break;
            }
            if updates
                .send(serde_json::json!({"index":index+1,"total":total,"file":file.file_name()}))
                .is_err()
            {
                break;
            }
            let id = Uuid::new_v4().to_string();
            let dir = data.3.join(&id);
            if let Err(e) = fs::create_dir(&dir) {
                failed.push(format!("{}: {e}", file.file_name()));
                continue;
            }
            let result = prepare(file.path(), &dir, id, &zone, compact == Some(true), &job)
                .and_then(|(row, preference)| {
                    if job.cancelled() {
                        return Err("Cancelled".into());
                    }
                    let events = if screens == Some(true) {
                        legacy_screens(file.path(), &dir)?
                    } else {
                        None
                    };
                    let mut db = data.0.lock().map_err(err)?;
                    if job.cancelled() {
                        return Err("Cancelled".into());
                    }
                    db.import_media(&row, events.as_deref(), imported_tracks(&dir), preference)
                        .map_err(err)?;
                    Ok(())
                });
            if let Err(e) = result {
                // Only this attempt owns the newly allocated UUID directory.
                let _ = fs::remove_dir_all(&dir);
                if job.cancelled() {
                    break;
                }
                failed.push(format!("{}: {e}", file.file_name()));
            }
        }
        Ok(failed)
    })
    .await
    .map_err(err)?
}

pub(super) fn remove_tracks(dir: &Path, scope: &str) -> Result<(), String> {
    if dir.is_symlink() {
        return Err("Linked directory".into());
    }
    for (name, file_name) in [
        ("mic", "mic.wav"),
        ("system", "system.wav"),
        ("system", "system.m4a"),
    ] {
        if scope == name || scope == "audio" {
            let file = dir.join(file_name);
            if file.try_exists().map_err(err)? {
                fs::remove_file(file).map_err(err)?
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub fn remove_content(app: State<App>, id: String, scope: String) -> Result<(), String> {
    let key = Uuid::parse_str(&id).map_err(err)?.to_string();
    let db = app.0.lock().map_err(err)?;
    if !db.completed(&key).map_err(err)? {
        return Err("Active session".into());
    }
    let dir = app.3.join(&key);
    if dir.is_symlink() {
        return Err("Linked directory".into());
    }
    match scope.as_str() {
        "screens" => super::screen::clear(&db, &dir, &key),
        "session" => {
            let _lease = jobs::Transcription::acquire()?;
            if dir.try_exists().map_err(err)? {
                fs::remove_dir_all(dir).map_err(err)?
            }
            db.delete(&key).map_err(err)
        }
        "mic" | "system" | "audio" => {
            let _lease = jobs::Transcription::acquire()?;
            remove_tracks(&dir, &scope)?;
            db.tracks_removed(&key, &scope, imported_tracks(&dir).is_empty())
                .map_err(err)
        }
        _ => Err("Invalid action".into()),
    }
}

#[test]
fn imports_legacy_without_touching_originals() {
    let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
    fs::create_dir(&dir).unwrap();
    let p = dir.join("meeting_transcript.json");
    let body = r#"[{"start_secs":62,"speaker":"A","text":"Hello"}]"#;
    fs::write(&p, body).unwrap();
    fs::write(
        dir.join("meeting_meta.json"),
        r#"{"title":"Demo","tags":["one"],"starred":true,"media_keep":"forever","delete_audio_after_text":true}"#,
    )
    .unwrap();
    let (row, preference) = prepare(
        &p,
        &dir,
        "id".into(),
        "UTC",
        false,
        &jobs::Job::register(None).unwrap(),
    )
    .unwrap();
    assert_eq!(row.transcript, "[01:02] A: Hello");
    assert!(row.starred);
    assert_eq!(preference, Some(-1));
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    fs::write(dir.join("mic.wav"), b"fixture").unwrap();
    fs::write(dir.join("system.wav"), b"fixture").unwrap();
    db.import_media(&row, Some("[]"), imported_tracks(&dir), preference)
        .unwrap();
    assert_eq!(db.get("id", "retention_days").unwrap(), "-1");
    assert_eq!(db.get("id", "screens").unwrap(), "[]");
    assert!(!db.eligible("id").unwrap());
    assert!(!covers_tracks(
        &db.get("id", "expected_tracks").unwrap(),
        &["system.wav".into()]
    ));
    assert_eq!(db.get("id", "expires").unwrap(), "");
    assert_eq!(fs::read_to_string(&p).unwrap(), body);
    fs::remove_dir_all(dir).unwrap();
}

fn inventory(db: &Store, root: &Path, id: &str) -> Result<Option<Value>, String> {
    use std::collections::BTreeMap;
    let dir = root.join(Uuid::parse_str(id).map_err(err)?.to_string());
    if root.is_symlink() || dir.is_symlink() {
        return Err("Linked meeting directory".into());
    }
    let mut files = BTreeMap::new();
    let mut bytes = 0u64;
    let mut images = 0;
    let mut add = |path: &Path, image: bool| -> Result<(), String> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Missing filename")?;
        if path.parent() != Some(dir.as_path())
            || path.is_symlink()
            || (image
                && !(name.starts_with("screen-")
                    && (name.ends_with(".png") || name.ends_with(".heic"))))
        {
            return Err("Invalid media reference".into());
        }
        if files.contains_key(name) || !path.try_exists().map_err(err)? {
            return Ok(());
        }
        let meta = path.symlink_metadata().map_err(err)?;
        if !meta.is_file() {
            return Err("Invalid media file".into());
        }
        let modified = meta
            .modified()
            .map_err(err)?
            .duration_since(UNIX_EPOCH)
            .map_err(err)?
            .as_nanos();
        files.insert(name.to_owned(), format!("{}-{modified}", meta.len()));
        bytes = bytes.saturating_add(meta.len());
        if image {
            images += 1;
        }
        Ok(())
    };
    for name in ["mic.wav", "system.wav", "system.m4a"] {
        add(&dir.join(name), false)?;
    }
    let raw = db.get(id, "screens").map_err(err)?;
    if !raw.is_empty() {
        for event in serde_json::from_str::<Vec<Value>>(&raw).map_err(err)? {
            if !event.is_object() {
                return Err("Invalid screen metadata".into());
            }
            if !event["path"].is_null() {
                add(
                    Path::new(event["path"].as_str().ok_or("Invalid image path")?),
                    true,
                )?;
            }
        }
    }
    if files.is_empty() {
        return Ok(None);
    }
    let expiry = db.get(id, "expires").map_err(err)?;
    Ok(Some(
        serde_json::json!({"id":id,"expiry":expiry,"files":files,"images":images,"bytes":bytes,"tracks":files.len()-images}),
    ))
}

fn expired(db: &Store, root: &Path, now: i64) -> Result<Vec<Value>, String> {
    let mut entries = vec![];
    for id in db.due_audio(now).map_err(err)? {
        if let Some(item) = inventory(db, root, &id)? {
            entries.push(item);
        }
    }
    Ok(entries)
}

#[tauri::command]
pub fn due_audio(app: State<App>) -> Result<Vec<Value>, String> {
    let db = app.0.lock().map_err(err)?;
    expired(&db, &app.3, app.1.now_ms())
}

fn apply_review(
    db: &Store,
    root: &Path,
    now: i64,
    expected: &[Value],
    action: &str,
) -> Result<(), String> {
    if !matches!(action, "keep" | "extend" | "delete") || expected.is_empty() {
        return Err("Invalid review".into());
    }
    // Under the application's storage lock, re-check the entire displayed set
    // before touching any file. No paths from the webview are used for deletion.
    let current = expired(db, root, now)?;
    if current != expected {
        return Err("Media or deadlines changed. Review the list again.".into());
    }
    for entry in current {
        let id = entry["id"].as_str().ok_or("Missing meeting")?;
        if action == "delete" {
            let dir = root.join(id);
            screen::clear(db, &dir, id)?;
            remove_tracks(&dir, "audio")?;
            db.tracks_removed(id, "audio", true).map_err(err)?;
        } else {
            let deadline = if action == "keep" {
                -1
            } else {
                first_deadline(now, "30")
            };
            db.put(id, "expires", &deadline.to_string()).map_err(err)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn review_expired(app: State<App>, expected: Vec<Value>, action: String) -> Result<(), String> {
    let _lease = jobs::Transcription::acquire()?;
    let db = app.0.lock().map_err(err)?;
    if app
        .3
        .parent()
        .is_none_or(|root| models::invalid_saved(root).is_some())
    {
        return Err("Check transcription preferences".into());
    }
    apply_review(&db, &app.3, app.1.now_ms(), &expected, &action)
}

pub fn first_deadline(now: i64, raw: &str) -> i64 {
    let days = if raw.is_empty() {
        30
    } else {
        match raw.parse::<i64>() {
            Ok(n @ 0..=3650) if n.to_string() == raw => n,
            _ => return -1,
        }
    };
    now.checked_add(days * 86_400_000).unwrap_or(-1)
}

#[test]
fn review_starts_at_first_complete_transcript() {
    let now = 123456789;
    assert_eq!(first_deadline(now, ""), now + 30 * 86_400_000);
    assert_eq!(first_deadline(now, "0"), now);
    for days in [1i64, 7, 30, 90, 180, 365, 500, 3650] {
        assert_eq!(
            first_deadline(now, &days.to_string()),
            now + days * 86_400_000
        );
    }
    for raw in ["-1", "-2", "broken", "00", "+1", "3651"] {
        assert_eq!(first_deadline(now, raw), -1);
    }
}

#[tauri::command]
pub fn retention(
    app: State<App>,
    id: String,
    days: Option<i64>,
    confirm: Option<bool>,
    expected_expiry: Option<i64>,
) -> Result<Value, String> {
    let key = Uuid::parse_str(&id).map_err(err)?.to_string();
    let db = app.0.lock().map_err(err)?;
    let now = app.1.now_ms();
    let confirming = confirm == Some(true);
    if confirming && days.is_some() {
        return Err("Set a deadline separately before confirming deletion".into());
    }
    if let Some(n) = days {
        if !(-1..=3650).contains(&n) {
            return Err("Invalid retention".into());
        }
        let deadline = if n < 0 { -1 } else { now + n * 86_400_000 };
        db.put(&key, "expires", &deadline.to_string())
            .map_err(err)?;
    }
    let raw = db.get(&key, "expires").map_err(err)?;
    let pending_days = if raw.is_empty() {
        db.get(&key, "retention_days")
            .map_err(err)?
            .parse::<i64>()
            .ok()
    } else {
        None
    };
    let deadline = parse_deadline(&raw);
    let expiry = deadline.unwrap_or(-1);
    let eligible = deadline.is_some()
        && db.eligible(&key).map_err(err)?
        && app
            .3
            .parent()
            .is_some_and(|root| models::invalid_saved(root).is_none());
    let due = expiry >= 0 && expiry <= now;
    let mut deleted = false;
    if confirming {
        if !eligible || !due || expected_expiry != Some(expiry) {
            return Err("Audio is protected or the deadline changed".into());
        }
        let _lease = jobs::Transcription::acquire()?;
        let dir = app.3.join(&key);
        if dir.is_symlink() {
            return Err("Linked directory".into());
        }
        remove_tracks(&dir, "audio")?;
        db.tracks_removed(&key, "audio", true).map_err(err)?;
        deleted = true;
    }
    Ok(
        serde_json::json!({"pendingDays":pending_days,"expiry":expiry,"invalid":deadline.is_none(),"due":due,"eligible":eligible,"deleted":deleted}),
    )
}

fn from_filename(name: &str, zone: &str) -> Option<i64> {
    let pattern=regex::Regex::new(r"(20[0-9]{2})-?([0-9]{2})-?([0-9]{2})(?:_| at |T)([0-9]{2})[.:-]?([0-9]{2})[.:-]?([0-9]{2})").ok()?;
    let c = pattern.captures(name)?;
    let dt = jiff::civil::DateTime::new(
        c[1].parse().ok()?,
        c[2].parse().ok()?,
        c[3].parse().ok()?,
        c[4].parse().ok()?,
        c[5].parse().ok()?,
        c[6].parse().ok()?,
        0,
    )
    .ok()?;
    let time = if zone.is_empty() {
        dt.to_zoned(jiff::tz::TimeZone::system()).ok()?
    } else {
        dt.in_tz(zone).ok()?
    };
    Some(time.timestamp().as_millisecond())
}

fn from_container(path: &Path) -> Option<i64> {
    let exe = std::env::var_os("OPENVOXIS_FFPROBE").unwrap_or_else(|| "ffprobe".into());
    let output = Command::new(exe)
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_entries",
            "format_tags=creation_time",
            "-of",
            "default=nw=1:nk=1",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let date = String::from_utf8(output.stdout)
        .ok()?
        .trim()
        .parse::<jiff::Timestamp>()
        .ok()?;
    (date.as_second() >= 946684800).then_some(date.as_millisecond())
}

#[test]
fn date_formats_use_user_zone() {
    let first = from_filename("Meeting-20261006_090250-abc.mp4", "America/Sao_Paulo").unwrap();
    assert_eq!(
        from_filename("2026-10-06 at 12.02.50.mov", "UTC"),
        Some(first)
    );
    assert_eq!(
        from_filename("2026-10-06_09-02-50", "America/Sao_Paulo"),
        Some(first)
    );
    assert_eq!(from_filename("2026-14-50_10-01-00", "UTC"), None);
}

fn legacy_image(folder: &Path, dest: &Path, relative: &str) -> Option<PathBuf> {
    // Archives may move between platforms. Never open the recorded absolute path.
    let normalized = relative.replace('\\', "/");
    if normalized.split('/').any(|part| part == "..") {
        return None;
    }
    let (parent, name) = normalized.rsplit_once('/').unwrap_or(("", &normalized));
    if normalized.contains('/')
        && (parent.is_empty() || parent.rsplit('/').next() != folder.file_name()?.to_str())
    {
        return None;
    }
    if name.contains(':') || name.is_empty() || Path::new(name).file_name()?.to_str()? != name {
        return None;
    }
    let input = folder.join(name);
    if folder.is_symlink()
        || input.is_symlink()
        || !input.is_file()
        || input.metadata().ok()?.len() > 32 * 1024 * 1024
    {
        return None;
    }
    let output = dest.join(format!("screen-{}.png", Uuid::new_v4()));
    match input.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => {
            let bytes = fs::read(&input).ok()?;
            if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                return None;
            }
            fs::write(&output, bytes).ok()?;
        }
        "heic" | "heif" => {
            #[cfg(target_os = "macos")]
            let result = Command::new("/usr/bin/sips")
                .args(["-s", "format", "png"])
                .arg(input)
                .arg("--out")
                .arg(&output)
                .output();
            #[cfg(not(target_os = "macos"))]
            let result = Command::new(
                std::env::var_os("OPENVOXIS_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
            )
            .args([
                "-nostdin",
                "-n",
                "-protocol_whitelist",
                "file",
                "-f",
                "mov",
                "-i",
            ])
            .arg(input)
            .args(["-frames:v", "1"])
            .arg(&output)
            .output();
            if !result.is_ok_and(|r| r.status.success()) || !output.is_file() {
                let _ = fs::remove_file(output);
                return None;
            }
        }
        _ => return None,
    }
    Some(output)
}

fn legacy_screens(source: &Path, dest: &Path) -> Result<Option<String>, String> {
    let Some(base) = source
        .file_name()
        .and_then(|v| v.to_str())
        .and_then(|s| s.strip_suffix("_transcript.json"))
    else {
        return Ok(None);
    };
    let log = source.with_file_name(format!("{base}_screen.jsonl"));
    if !log.is_file() {
        return Ok(None);
    }
    if log.is_symlink() || log.metadata().map_err(err)?.len() > 32 * 1024 * 1024 {
        return Err("Invalid screen event file".into());
    }
    let folder = source.with_file_name(format!("{base}_screen"));
    let mut frames = Vec::new();
    for line in fs::read(log).map_err(err)?.split(|b| *b == b'\n') {
        let Ok(event) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let Some(kind) = event["type"].as_str() else {
            continue;
        };
        let time = |key: &str| event[key].as_f64().filter(|t| *t >= 0. && *t < 1e9);
        let at = if kind == "figure" {
            time("screen_at").or_else(|| time("at"))
        } else {
            time("at")
        };
        let Some(at) = at else {
            continue;
        };
        let mut image = None;
        let text = match kind {
            "screen" => {
                image = event["image"]
                    .as_str()
                    .and_then(|file| legacy_image(&folder, dest, file));
                event["text"].as_str().unwrap_or("")
            }
            "share_start" => event["who"].as_str().unwrap_or(""),
            "share_end" => "",
            "figure" => match event["description"].as_str() {
                Some(description) if !description.trim().is_empty() => description,
                _ => continue,
            },
            _ => continue,
        };
        frames.push(serde_json::json!({"at":at,"type":kind,"text":text,"path":image}));
    }
    frames.sort_by(|a, b| {
        a["at"]
            .as_f64()
            .unwrap()
            .total_cmp(&b["at"].as_f64().unwrap())
    });
    Ok(Some(Value::Array(frames).to_string()))
}

#[test]
fn legacy_timeline_skips_bad_lines_and_preserves_original_time() {
    let folder = std::env::temp_dir().join(Uuid::new_v4().to_string());
    fs::create_dir(&folder).unwrap();
    let log = folder.join("old_screen.jsonl");
    fs::write(
        &log,
        r#"{"type":"share_start","at":0,"who":"Alice"}
bad
{"type":"screen","at":2.5,"text":"Words","image":"../other.png"}
{"type":"share_end","at":5}
{"type":"figure","at":9,"screen_at":2.5,"description":"Diagram"}"#,
    )
    .unwrap();
    let raw = legacy_screens(&folder.join("old_transcript.json"), &folder)
        .unwrap()
        .unwrap();
    let events: Vec<Value> = serde_json::from_str(&raw).unwrap();
    assert_eq!(events.len(), 4);
    assert_eq!(events[0]["text"], "Alice");
    assert!(events[1]["path"].is_null());
    assert_eq!(events[2]["at"], 2.5);
    assert_eq!(events[3]["type"], "share_end");
    fs::remove_file(log).unwrap();
    fs::remove_dir(folder).unwrap();
}

fn parse_deadline(raw: &str) -> Option<i64> {
    if raw.is_empty() {
        return Some(-1);
    }
    let n = raw.parse::<i64>().ok()?;
    (n.to_string() == raw && (-1..=8_640_000_000_000_000).contains(&n)).then_some(n)
}

#[test]
fn deadlines_require_canonical_dates() {
    for raw in ["00", "+0", "-0", "-2", " 1", "3.5", "9223372036854775807"] {
        assert_eq!(parse_deadline(raw), None);
    }
    assert_eq!(parse_deadline(""), Some(-1));
    assert_eq!(parse_deadline("-1"), Some(-1));
    assert_eq!(parse_deadline("0"), Some(0));
    assert_eq!(parse_deadline("1234567890000"), Some(1234567890000));
}

#[test]
fn import_uses_explicit_keep_before_old_flags_and_protects_unknown_values() {
    use serde_json::json;
    for (value, want) in [
        (json!({}), None),
        (json!({"delete_audio_after_text":true}), Some(0)),
        (
            json!({"media_keep":{"days":90},"delete_audio_after_text":true}),
            Some(90),
        ),
        (json!({"media_keep":{"days":0}}), Some(0)),
        (json!({"media_keep":{"days":500}}), Some(500)),
        (json!({"media_keep":{"days":3651}}), Some(-1)),
        (json!({"media_keep":"unexpected"}), Some(-1)),
        (json!({"delete_audio_after_text":"false"}), Some(-1)),
    ] {
        assert_eq!(review_preference(&value), want);
    }
}

#[test]
fn migrated_screen_paths_are_portable_and_descriptions_survive_without_images() {
    let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
    let folder = root.join("demo_screen");
    let dest = root.join("out");
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir(&dest).unwrap();
    let mut image = Vec::new();
    {
        let encoder = png::Encoder::new(&mut image, 1, 1);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0]).unwrap();
    }
    fs::write(folder.join("slide.png"), &image).unwrap();
    for path in [
        "../demo_screen/slide.png",
        "other/slide.png",
        "/slide.png",
        "C:slide.png",
    ] {
        assert!(legacy_image(&folder, &dest, path).is_none());
    }
    let log = root.join("demo_screen.jsonl");
    fs::write(
        &log,
        r#"{"type":"figure","at":7,"description":"Fallback"}
{"type":"figure","screen_at":-1,"at":5,"description":"Recovered"}
{"type":"figure","at":9,"description":" "}
{"type":"screen","at":2,"text":"Intro","image":"C:\\archive\\demo_screen\\slide.png"}
{"type":"screen","at":3,"text":"Next","image":"demo_screen\\slide.png"}
{"type":"screen","at":4,"text":"OCR only","image":"missing.png"}"#,
    )
    .unwrap();
    let raw = legacy_screens(&root.join("demo_transcript.json"), &dest)
        .unwrap()
        .unwrap();
    let events: Vec<Value> = serde_json::from_str(&raw).unwrap();
    assert_eq!(events.len(), 5);
    for event in &events[..2] {
        let output = Path::new(event["path"].as_str().unwrap());
        assert_eq!(output.parent(), Some(dest.as_path()));
        assert_eq!(fs::read(output).unwrap(), image);
    }
    assert!(events[2]["path"].is_null());
    assert_eq!(events[2]["text"], "OCR only");
    assert_eq!(events[3]["at"], 5.0);
    assert_eq!(events[4]["at"], 7.0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "requires FFmpeg with AAC encoder"]
fn legacy_dual_track_archive_round_trip() {
    let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
    let source = root.join("original");
    let dest = root.join("copy");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir(&dest).unwrap();
    let fixture = root.join("tone.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&fixture, spec).unwrap();
    for n in 0..96000 {
        writer
            .write_sample((8000.0 * (n as f32 * 0.06).sin()) as i16)
            .unwrap();
    }
    writer.finalize().unwrap();
    let job = jobs::Job::register(None).unwrap();
    let aac = source.join("call_mic.m4a");
    convert(&fixture, &aac, &job).unwrap();
    fs::copy(&aac, source.join("call_system.m4a")).unwrap();
    let input = source.join("call_transcript.json");
    fs::write(
        &input,
        r#"[{"speaker":"Lúcia","start_secs":0.2,"text":"Olá"}]"#,
    )
    .unwrap();
    fs::write(
        source.join("call_notes.json"),
        r#"[{"time_secs":1.3,"text":"**Teste**"}]"#,
    )
    .unwrap();
    fs::write(source.join("call_meta.json"),r#"{"started_at":1700000000,"title":"Projeto","media_keep":{"days":47},"starred":true,"tags":["QA","Notas"]}"#).unwrap();
    fs::write(
        source.join("call_screen.jsonl"),
        "bad\n{\"type\":\"figure\",\"at\":1.0,\"description\":\"Slide\"}",
    )
    .unwrap();
    let originals: Vec<_> = fs::read_dir(&source)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    let (row, keep) = prepare(&input, &dest, "session".into(), "UTC", true, &job).unwrap();
    let screens = legacy_screens(&input, &dest).unwrap();
    let mut db = Store::open(Path::new(":memory:")).unwrap();
    db.import_media(&row, screens.as_deref(), imported_tracks(&dest), keep)
        .unwrap();
    let saved = db.list(0).unwrap().remove(0);
    assert_eq!(saved.started_ms, 1700000000000);
    assert!((1900..2200).contains(&saved.duration_ms));
    assert_eq!(saved.notes, "[00:01] **Teste**");
    assert_eq!(saved.transcript, "[00:00] Lúcia: Olá");
    assert!(saved.starred);
    assert_eq!(saved.tags, "QA, Notas");
    assert_eq!(db.get("session", "expected_tracks").unwrap(), "both");
    assert_eq!(db.get("session", "retention_days").unwrap(), "47");
    assert!(db.get("session", "screens").unwrap().contains("Slide"));
    assert!(!db.eligible("session").unwrap());
    assert!(db.queue_state().unwrap().is_empty());
    for name in ["mic.wav", "system.wav"] {
        assert_eq!(
            hound::WavReader::open(dest.join(name))
                .unwrap()
                .spec()
                .sample_rate,
            48000
        );
    }
    remove_tracks(&dest, "audio").unwrap();
    for (path, bytes) in originals {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn batch_review_rechecks_files_and_deadlines_before_deleting_any_media() {
    let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
    let db = Store::open(Path::new(":memory:")).unwrap();
    let mut ids = vec![];
    for _ in 0..2 {
        db.start(0).unwrap();
        let id = db.list(1).unwrap().remove(0).id;
        db.stop(&id, 10).unwrap();
        db.publish(&id, "Hello").unwrap();
        db.edit(&id, "Demo", "Notes", "QA", true).unwrap();
        db.put(&id, "expires", "15").unwrap();
        db.put(&id, "all_tracks", "yes").unwrap();
        let dir = root.join(&id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("system.wav"), b"sample").unwrap();
        let image = dir.join("screen-test.png");
        fs::write(&image, b"PNG").unwrap();
        db.put(
            &id,
            "screens",
            &serde_json::json!([{"path":image,"text":"OCR","description":"Chart","at":1}])
                .to_string(),
        )
        .unwrap();
        ids.push(id);
    }
    let original = expired(&db, &root, 20).unwrap();
    assert_eq!(original.len(), 2);
    assert_eq!(original[0]["bytes"], 9);
    assert_eq!(original[0]["images"], 1);
    db.put(&ids[1], "expires", "30").unwrap();
    assert!(apply_review(&db, &root, 20, &original, "delete").is_err());
    db.put(&ids[1], "expires", "15").unwrap();
    db.enqueue(&ids[1]).unwrap();
    assert!(apply_review(&db, &root, 20, &original, "delete").is_err());
    db.publish(&ids[1], "Hello").unwrap();
    fs::write(root.join(&ids[1]).join("mic.wav"), b"new").unwrap();
    assert!(apply_review(&db, &root, 20, &original, "delete").is_err());
    assert!(root.join(&ids[0]).join("system.wav").exists());
    let current = expired(&db, &root, 20).unwrap();
    apply_review(&db, &root, 20, &current, "extend").unwrap();
    assert!(expired(&db, &root, 21).unwrap().is_empty());
    let later = first_deadline(20, "30");
    let pending = expired(&db, &root, later).unwrap();
    apply_review(&db, &root, later, &pending, "keep").unwrap();
    for id in &ids {
        assert_eq!(db.get(id, "expires").unwrap(), "-1");
        assert!(root.join(id).join("screen-test.png").exists());
        db.put(id, "expires", "15").unwrap();
    }
    apply_review(&db, &root, 20, &current, "delete").unwrap();
    for row in db.list(21).unwrap() {
        assert_eq!(row.notes, "Notes");
        assert_eq!(row.transcript, "Hello");
        let events: Value = serde_json::from_str(&db.get(&row.id, "screens").unwrap()).unwrap();
        assert!(events[0]["path"].is_null());
        assert_eq!(events[0]["text"], "OCR");
        assert_eq!(events[0]["description"], "Chart");
        assert_eq!(fs::read_dir(root.join(row.id)).unwrap().count(), 0);
    }
    fs::remove_dir_all(root).unwrap();
}
