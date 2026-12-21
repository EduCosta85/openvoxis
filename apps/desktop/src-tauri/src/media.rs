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

fn convert(input: &Path, out: &Path) -> Result<i64, String> {
    if !input.is_file() || input.is_symlink() {
        return Err("Expected regular media file".into());
    }
    let cmd = std::env::var_os("OPENVOXIS_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
    let output = Command::new(cmd)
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
        .args([
            "-map",
            "0:a:0",
            "-ac",
            "1",
            "-ar",
            "48000",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(out)
        .output()
        .map_err(|e| format!("FFmpeg: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .lines()
            .last()
            .unwrap_or("Conversion failed")
            .into());
    }
    let frames = hound::WavReader::open(out).map_err(err)?.duration();
    if frames == 0 {
        return Err("Empty track".into());
    }
    Ok(frames as i64 / 48)
}

fn prepare(source: &Path, dir: &Path, id: String, zone: &str) -> Result<Session, String> {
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
                duration = duration.max(convert(&input, &dir.join(format!("{name}.wav")))?)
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
        duration = convert(source, &dir.join("system.wav"))?;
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
    Ok(Session {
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
    })
}

#[tauri::command]
pub async fn import_files(app: tauri::AppHandle, zone: String) -> Result<Vec<String>, String> {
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
        for file in files {
            let id = Uuid::new_v4().to_string();
            let dir = data.3.join(&id);
            fs::create_dir_all(&dir).map_err(err)?;
            let result = prepare(file.path(), &dir, id, &zone).and_then(|row| {
                let mut db = data.0.lock().map_err(err)?;
                db.import(&row).map_err(err)?;
                Ok(())
            });
            if let Err(e) = result {
                // Only this attempt owns the newly allocated UUID directory.
                let _ = fs::remove_dir_all(&dir);
                failed.push(format!("{}: {e}", file.file_name()));
            }
        }
        Ok(failed)
    })
    .await
    .map_err(err)?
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
            if dir.try_exists().map_err(err)? {
                fs::remove_dir_all(dir).map_err(err)?
            }
            db.delete(&key).map_err(err)
        }
        "mic" | "system" | "audio" => {
            for name in ["mic", "system"] {
                if scope == name || scope == "audio" {
                    let file = dir.join(format!("{name}.wav"));
                    if file.try_exists().map_err(err)? {
                        fs::remove_file(file).map_err(err)?
                    }
                }
            }
            Ok(())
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
        r#"{"title":"Demo","tags":["one"],"starred":true}"#,
    )
    .unwrap();
    let row = prepare(&p, &dir, "id".into(), "UTC").unwrap();
    assert_eq!(row.transcript, "[01:02] A: Hello");
    assert!(row.starred);
    assert_eq!(fs::read_to_string(&p).unwrap(), body);
    fs::remove_dir_all(dir).unwrap();
}

#[tauri::command]
pub fn retention(
    app: State<App>,
    id: String,
    days: Option<i64>,
    confirm: Option<bool>,
) -> Result<Value, String> {
    let key = Uuid::parse_str(&id).map_err(err)?.to_string();
    let db = app.0.lock().map_err(err)?;
    let now = app.1.now_ms();
    if let Some(n) = days {
        if ![-1, 0, 7, 30, 90, 365].contains(&n) {
            return Err("Invalid retention".into());
        }
        let deadline = if n < 0 { -1 } else { now + n * 86_400_000 };
        db.put(&key, "expires", &deadline.to_string())
            .map_err(err)?;
    }
    let expiry = db
        .get(&key, "expires")
        .map_err(err)?
        .parse::<i64>()
        .unwrap_or(-1);
    let eligible = db.eligible(&key).map_err(err)?;
    let due = expiry >= 0 && expiry <= now;
    let mut deleted = false;
    if due && eligible && confirm == Some(true) {
        let dir = app.3.join(&key);
        if dir.is_symlink() {
            return Err("Linked directory".into());
        }
        for name in ["mic.wav", "system.wav"] {
            let p = dir.join(name);
            if p.try_exists().map_err(err)? {
                fs::remove_file(p).map_err(err)?
            }
        }
        db.put(&key, "expires", "-1").map_err(err)?;
        deleted = true;
    }
    Ok(serde_json::json!({"expiry":expiry,"due":due,"eligible":eligible,"deleted":deleted}))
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
