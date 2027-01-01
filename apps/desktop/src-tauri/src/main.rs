#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod gpu;
mod jobs;
mod live;
mod media;
mod meeting;
mod models;
mod preview;
use preview::{voice_clip, voice_example};
mod screen;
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
    Mutex<live::Live>,
);

fn recover_duration(root: &std::path::Path, id: &str) -> Option<u64> {
    let folder = root.join(uuid::Uuid::parse_str(id).ok()?.to_string());
    if root.is_symlink() || folder.is_symlink() {
        return None;
    }
    ["mic.wav", "system.wav"]
        .into_iter()
        .filter_map(|name| platform::capture::recover_wav(&folder.join(name)).ok())
        .max()
}

fn interrupt_capture(db: &Store, root: &std::path::Path, id: &str, now: i64) -> Result<(), String> {
    let _ = screen::update_share(db, id, now, "");
    db.interrupt(id).map_err(|e| e.to_string())?;
    if let Some(ms) = recover_duration(root, id) {
        db.recovered(id, ms).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn sessions(
    handle: tauri::AppHandle,
    app: State<App>,
    action: String,
    id: Option<String>,
    mic: Option<bool>,
    system: Option<bool>,
    live: Option<bool>,
    language: Option<String>,
    input: Option<String>,
    options: Option<serde_json::Value>,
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
                    input.as_deref(),
                    mic == Some(true) && options.as_ref().is_some_and(|o| o["acoustic"] == true),
                ) {
                    Ok(capture) => {
                        let expected = match (mic == Some(true), system == Some(true)) {
                            (true, true) => "both",
                            (true, false) => "mic",
                            _ => "system",
                        };
                        let lang = language.unwrap_or_default();
                        let mut settings = vec![
                            ("expected_tracks", expected.to_string()),
                            ("language", lang.clone()),
                        ];
                        let automatic = app.3.parent().and_then(models::invalid_saved).is_none()
                            && !options
                                .as_ref()
                                .is_some_and(|o| o["manualTranscription"] == true);
                        if let Some(plan) = options.as_ref().and_then(|o| o.get("plan")) {
                            if let Some(days) = plan["retentionDays"].as_i64() {
                                settings.push(("retention_days", days.to_string()));
                            }
                            settings
                                .push(("assistant", meeting::prepare(plan, automatic).to_string()));
                        }
                        if let Err(error) = db.configure_capture(&session.id, &settings, automatic)
                        {
                            drop(capture);
                            interrupt_capture(&db, &app.3, &session.id, now)?;
                            return Err(error.to_string());
                        }
                        if automatic && live == Some(true) {
                            if let Ok(mut worker) = app.4.lock() {
                                worker.start(
                                    &app.3.join(&session.id),
                                    &lang,
                                    &options.unwrap_or_default(),
                                    &db,
                                )
                            }
                        }
                        *active = Some((session.id, capture));
                        meeting::install(&handle);
                    }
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
                    meeting::uninstall(&handle);
                    if let Ok(mut worker) = app.4.lock() {
                        worker.stop()
                    }
                    if let Err(e) = capture.close() {
                        interrupt_capture(&db, &app.3, key, now)?;
                        return Err(e);
                    }
                }
            }
            let _ = screen::update_share(&db, key, now, "");
            db.stop(key, now).map_err(|e| e.to_string())?;
        }
        "list" => (),
        _ => return Err("Unknown session command".into()),
    }
    db.list(now).map_err(|e| e.to_string())
}

#[tauri::command]
fn levels(
    handle: tauri::AppHandle,
    app: State<App>,
) -> Result<Vec<(u32, bool, Option<String>, bool)>, String> {
    let mut active = app.2.lock().map_err(|_| "Audio unavailable")?;
    if let Some((_, capture)) = active.as_mut() {
        match capture.levels() {
            Ok(values) => return Ok(values),
            Err(e) => {
                let (key, mut capture) = active.take().unwrap();
                meeting::uninstall(&handle);
                if let Ok(mut worker) = app.4.lock() {
                    worker.stop()
                }
                drop(active);
                let _ = capture.close();
                let db = app.0.lock().map_err(|_| "Storage unavailable")?;
                interrupt_capture(&db, &app.3, &key, app.1.now_ms())?;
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
    // The WAV can still be buffered when the UI first requests active sources.
    let running = app
        .2
        .lock()
        .is_ok_and(|state| state.as_ref().is_some_and(|(current, _)| current == &id));
    let dir = app.3.join(&id);
    if dir.is_symlink() {
        return vec![];
    }
    ["mic.wav", "system.wav", "system.m4a"]
        .iter()
        .map(|name| app.3.join(&id).join(name))
        .filter(|p| {
            !p.is_symlink()
                && p.metadata()
                    .is_ok_and(|m| m.is_file() && (running || m.len() > 44))
        })
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            // Only the owner may recover interrupted sessions.
            let lock = std::fs::File::create(dir.join("demo.lock"))?;
            lock.try_lock()
                .map_err(|e| std::io::Error::other(format!("Cannot acquire session lock: {e}")))?;
            app.manage(lock);
            let db = Store::open(&dir.join("demo.sqlite"))?;
            let meetings = dir.join("meetings");
            for id in db.interrupted_audio()? {
                if let Some(ms) = recover_duration(&meetings, &id) {
                    db.recovered(&id, ms)?;
                }
            }
            app.manage(App(
                Mutex::new(db),
                DemoClock::default(),
                Mutex::new(None),
                dir.join("meetings"),
                Mutex::default(),
            ));
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                for (label, panel) in window.app_handle().webview_windows() {
                    if label.starts_with("call-") {
                        let _ = panel.destroy();
                    }
                }
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if cfg!(target_os = "macos")
                    || window
                        .state::<App>()
                        .2
                        .lock()
                        .is_ok_and(|capture| capture.is_some())
                {
                    api.prevent_close();
                    if window.is_fullscreen().unwrap_or(false) {
                        let _ = window.set_fullscreen(false);
                    } else if cfg!(target_os = "macos") {
                        let _ = window.hide();
                    } else {
                        let _ = window.minimize();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            sessions,
            levels,
            mute,
            switch_input,
            add_source,
            diagnostics,
            models::configure_model,
            resources,
            tracks,
            edit,
            transcribe,
            voice_bank,
            voice_example,
            voice_clip,
            assistant,
            jobs::cancel_assistant,
            inputs,
            live::live_text,
            screen::add_screen,
            screen::frame_preview,
            screen::retry_ocr,
            screen::capture_access,
            screen::available_windows,
            screen::share_signal,
            screen::share_event,
            screen::describe_frame,
            media::retention,
            media::due_audio,
            media::review_expired,
            media::import_files,
            media::remove_content,
            meeting::mark,
            meeting::active_notes,
            meeting::reveal,
            meeting::open_media,
            meeting::teams,
            meeting::call_panel,
            meeting::show_library,
            meeting::documents,
            configured_sources,
            meeting::references,
            meeting::report,
            queue_state,
            reviews,
            extra
        ])
        .build(tauri::generate_context!())
        .expect("OpenVoxis startup failed")
        .run(|handle, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                let _ = meeting::show_library(handle.clone());
            }
            if let tauri::RunEvent::Exit = event {
                jobs::begin_shutdown();
                let app = handle.state::<App>();
                if let Ok(mut worker) = app.4.lock() {
                    worker.shutdown()
                }
                let recording = app.2.lock().ok().and_then(|mut guard| guard.take());
                if let Some((id, mut capture)) = recording {
                    let now = app.1.now_ms();
                    let closed = capture.close().is_ok();
                    if let Ok(db) = app.0.lock() {
                        let _ = screen::update_share(&db, &id, now, "");
                        if closed {
                            let _ = db.stop(&id, now);
                        } else {
                            let _ = db.interrupt(&id);
                        }
                    }
                }
                jobs::wait_for_shutdown();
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
async fn transcribe(
    app: State<'_, App>,
    key: String,
    updates: tauri::ipc::Channel<serde_json::Value>,
    id: String,
    options: Option<serde_json::Value>,
) -> Result<String, String> {
    let _lease = jobs::Transcription::acquire()?;
    let worker_job = jobs::Job::register(Some(&key))?;
    let use_case = options.as_ref().is_some_and(|o| o["screenCase"] == true);
    let paths = tracks(app.clone(), id.clone());
    let (language, covered) = {
        let db = app.0.lock().map_err(|_| "Storage unavailable")?;
        if !db.completed(&id).map_err(|e| e.to_string())? {
            return Err("Active session".into());
        }
        db.put(&id, "all_tracks", "no").map_err(|e| e.to_string())?;
        if paths.is_empty() {
            db.attempt(&id).map_err(|e| e.to_string())?;
            return Err("No audio".into());
        }
        let expected = db.get(&id, "expected_tracks").map_err(|e| e.to_string())?;
        (
            db.get(&id, "language").map_err(|e| e.to_string())?,
            covers_tracks(&expected, &paths),
        )
    };
    let language = match options.as_ref().and_then(|o| o["language"].as_str()) {
        None => language,
        Some(value @ ("" | "pt" | "en")) => value.to_owned(),
        _ => return Err("Unsupported language".into()),
    };
    let (python, model) = runtime(&app.3)?;
    app.0
        .lock()
        .map_err(|_| "Storage unavailable")?
        .attempt(&id)
        .map_err(|e| e.to_string())?;
    let bank = app
        .0
        .lock()
        .map_err(|_| "Storage unavailable")?
        .voices()
        .map_err(|e| e.to_string())?;
    let managed = app.3.parent().is_some_and(models::managed);
    let cache = app.3.parent().unwrap().join("voice-models");
    let result: Result<serde_json::Value, String> =
        tauri::async_runtime::spawn_blocking(move || {
            use std::io::Write;
            let mut profiles = serde_json::Map::new();
            for (key, _, pair) in bank {
                profiles.insert(key, serde_json::from_str(&pair).map_err(|e| e.to_string())?);
            }
            let mut cmd = std::process::Command::new(python);
            speech_settings(&mut cmd, &options.unwrap_or_default());
            if managed {
                cmd.env_remove("OPENVOXIS_VOICES");
            }
            let voices =
                !managed && std::env::var_os("OPENVOXIS_VOICES").is_some_and(|v| !v.is_empty());
            if voices {
                cmd.stdin(std::process::Stdio::piped());
            }
            let mut child = cmd
                .env("OPENVOXIS_VOICE_CACHE", cache)
                .env("OPENVOXIS_STRUCTURED", "1")
                .env("OPENVOXIS_PROGRESS", "1")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .env("HF_HUB_OFFLINE", "1")
                .env("OPENVOXIS_LANGUAGE", language)
                .args([
                    "-I",
                    "-c",
                    concat!(
                        include_str!("../../../../workers/speakers/identify.py"),
                        "\n",
                        include_str!("../../../../workers/transcription/echo.py"),
                        "\n",
                        include_str!("../../../../workers/transcription/transcribe.py")
                    ),
                ])
                .arg(model)
                .args(paths)
                .spawn()
                .map_err(|e| e.to_string())?;
            let _group = jobs::guard(&mut child)?;
            if let Some(mut input) = child.stdin.take() {
                if let Err(e) =
                    input.write_all(serde_json::Value::Object(profiles).to_string().as_bytes())
                {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e.to_string());
                }
            }
            let output = worker_job.wait(child, updates, "final")?;
            if !output.status.success() {
                return Err(String::from_utf8_lossy(&output.stderr)
                    .lines()
                    .last()
                    .unwrap_or("Transcription failed")
                    .to_string());
            }
            serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?;
    if result.as_ref().is_err_and(|e| e == "Cancelled") {
        app.0
            .lock()
            .map_err(|_| "Storage unavailable")?
            .undo_attempt(&id)
            .map_err(|e| e.to_string())?;
    }
    let result = result?;
    let text = result["text"]
        .as_str()
        .ok_or("Missing transcript")?
        .to_owned();
    let text = if use_case {
        let (screens, assistant) = {
            let db = app.0.lock().map_err(|_| "Storage unavailable")?;
            (
                db.get(&id, "screens").unwrap_or_default(),
                db.get(&id, "assistant").unwrap_or_default(),
            )
        };
        screen::apply_case(&text, &screens, &assistant)
    } else {
        text
    };
    let pairs = result["profiles"]
        .as_object()
        .ok_or("Invalid profiles")?
        .iter()
        .map(|(k, v)| (k.clone(), v.to_string()))
        .collect();
    app.0
        .lock()
        .map_err(|_| "Storage unavailable")?
        .publish_voices(
            &id,
            &text,
            pairs,
            serde_json::from_value(result["examples"].clone()).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    let db = app.0.lock().map_err(|_| "Storage unavailable")?;
    if let Some(durations) = result.get("durations") {
        db.put(&id, "durations", &durations.to_string())
            .map_err(|e| e.to_string())?;
    }
    if covered && result["complete"] == true {
        db.put(&id, "all_tracks", "yes")
            .map_err(|e| e.to_string())?;
        if db
            .get(&id, "expires")
            .map_err(|e| e.to_string())?
            .is_empty()
        {
            db.put(
                &id,
                "expires",
                &media::first_deadline(
                    app.1.now_ms(),
                    &db.get(&id, "retention_days").map_err(|e| e.to_string())?,
                )
                .to_string(),
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(text)
}

#[tauri::command]
fn reviews(app: State<App>) -> Result<Vec<String>, String> {
    app.0
        .lock()
        .map_err(|_| "Storage unavailable")?
        .reviews()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn queue_state(app: State<App>) -> Result<Vec<(String, i64)>, String> {
    app.0
        .lock()
        .map_err(|_| "Storage unavailable")?
        .queue_state()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn extra(
    app: State<App>,
    id: String,
    key: String,
    value: Option<String>,
) -> Result<String, String> {
    let db = app.0.lock().map_err(|_| "Storage unavailable")?;
    if let Some(v) = value {
        if matches!(
            key.as_str(),
            "expected_tracks" | "all_tracks" | "retention_days" | "expires"
        ) {
            return Err("Read-only capture metadata".into());
        }
        db.put(&id, &key, &v).map_err(|e| e.to_string())?
    }
    db.get(&id, &key).map_err(|e| e.to_string())
}

fn runtime(meetings: &std::path::Path) -> Result<(PathBuf, PathBuf), String> {
    Ok((
        models::python(meetings.parent().ok_or("Missing application directory")?)?,
        models::selected(meetings.parent().ok_or("Missing application directory")?)?,
    ))
}

#[tauri::command]
async fn assistant(
    app: State<'_, App>,
    mut request: serde_json::Value,
    updates: tauri::ipc::Channel<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let job = jobs::Job::register(request["job"].as_str())?;
    request
        .as_object_mut()
        .ok_or("Invalid request")?
        .remove("root");
    if request["git"] == true
        && request["question"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty())
    {
        let folder = rfd::AsyncFileDialog::new()
            .pick_folder()
            .await
            .ok_or("Git selection cancelled")?;
        request["root"] =
            serde_json::Value::from(folder.path().to_str().ok_or("Invalid directory")?);
    }
    let python = models::python(app.3.parent().ok_or("Missing data directory")?)?;
    tauri::async_runtime::spawn_blocking(move || {
        job.check()?;
        // Keep the growing bundle out of Windows' command-line length limit.
        // Only compile the fixed byte prefix embedded at build time. The rest is JSON.
        const BUNDLE: &str = concat!(
            include_str!("../../../../connectors/search.py"),
            "\n",
            include_str!("../../../../workers/assistant/metadata.py"),
            "\n",
            include_str!("../../../../workers/assistant/local.py")
        );
        let loader = format!(
            "import sys; exec(compile(sys.stdin.buffer.read({}), '<assistant>', 'exec'))",
            BUNDLE.len()
        );
        let mut child = Command::new(python)
            .args(["-I", "-X", "utf8", "-c", &loader])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let _group = jobs::guard(&mut child)?;
        let mut input = child.stdin.take().unwrap();
        if let Err(e) = input
            .write_all(BUNDLE.as_bytes())
            .and_then(|_| input.write_all(request.to_string().as_bytes()))
        {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e.to_string());
        }
        drop(input);
        let output = job.wait(child, updates, "assistant")?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr)
                .lines()
                .last()
                .unwrap_or("Assistant failed")
                .to_string());
        }
        serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn inputs() -> Result<Vec<(String, String)>, String> {
    platform::capture::inputs()
}

#[tauri::command]
fn voice_bank(
    app: State<App>,
    id: Option<String>,
    name: Option<String>,
    target: Option<String>,
    group: Option<Vec<String>>,
) -> Result<Vec<(String, String)>, String> {
    let mut db = app.0.lock().map_err(|_| "Storage unavailable")?;
    if let Some(key) = id {
        if let Some(sources) = group {
            let _lease = jobs::Transcription::acquire()?;
            db.merge_group(&sources, &key, name.as_deref())
                .map_err(|e| e.to_string())?
        } else if let Some(to) = target {
            let _lease = jobs::Transcription::acquire()?;
            db.merge_voice(&key, &to).map_err(|e| e.to_string())?
        } else if let Some(label) = name {
            db.rename_voice(&key, &label).map_err(|e| e.to_string())?
        }
    }
    Ok(db
        .voices()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(k, n, _)| (k, n))
        .collect())
}

#[tauri::command]
fn switch_input(app: State<App>, id: String, input: String) -> Result<(), String> {
    let mut active = app.2.lock().map_err(|_| "Audio unavailable")?;
    let (_, capture) = active
        .as_mut()
        .filter(|(key, _)| key == &id)
        .ok_or("Recording ended")?;
    capture.switch_input(&input)
}

#[tauri::command]
fn mute(app: State<App>, id: String, index: usize, value: bool) -> Result<(), String> {
    let active = app.2.lock().map_err(|_| "Audio unavailable")?;
    let (_, capture) = active
        .as_ref()
        .filter(|(current, _)| current == &id)
        .ok_or("No matching recording")?;
    capture.mute(index, value)
}

#[tauri::command]
fn diagnostics(app: State<App>) -> serde_json::Value {
    let pending = app
        .0
        .lock()
        .ok()
        .and_then(|db| db.pending().ok())
        .map(|v| v.len());
    let root = std::env::var_os("OPENVOXIS_VOICES").map(PathBuf::from);
    let voices = root
        .filter(|_| !app.3.parent().is_some_and(models::managed))
        .map(|dir| {
            ["ecapa", "resnet"].iter().all(|k| {
                dir.join(format!("speechbrain-{k}/embedding_model.ckpt"))
                    .is_file()
            })
        });
    let ffmpeg = std::env::var_os("OPENVOXIS_FFMPEG")
        .map(PathBuf::from)
        .is_some_and(|p| p.is_file())
        || std::env::var_os("PATH").is_some_and(|v| {
            std::env::split_paths(&v).any(|p| {
                p.join(if cfg!(windows) {
                    "ffmpeg.exe"
                } else {
                    "ffmpeg"
                })
                .is_file()
            })
        });
    let live_model = app
        .3
        .parent()
        .ok_or_else(|| "Missing data directory".to_string())
        .and_then(|p| models::resolve(p, true));
    serde_json::json!({"preferenceError":app.3.parent().and_then(models::invalid_saved),"liveModel":live_model.as_ref().ok(),"liveError":live_model.as_ref().err(),"platform":std::env::consts::OS,"queue":pending,"worker":runtime(&app.3).err(),"model":app.3.parent().and_then(|p|models::selected(p).ok()),"ffmpeg":ffmpeg,"voices":voices})
}

#[tauri::command]
async fn resources(app: State<'_, App>) -> Result<serde_json::Value, String> {
    let (live, timings) = app
        .4
        .lock()
        .map_err(|_| "Live metrics unavailable")?
        .metrics();
    let queued = app
        .0
        .lock()
        .map_err(|_| "Storage unavailable")?
        .queue_state()
        .ok()
        .map(|entries| entries.len());
    tauri::async_runtime::spawn_blocking(move || {
        use std::sync::OnceLock;
        use sysinfo::{ProcessesToUpdate, System};
        static STATS: OnceLock<Mutex<System>> = OnceLock::new();
        let mut system = STATS
            .get_or_init(|| Mutex::new(System::new()))
            .lock()
            .map_err(|_| "Metrics unavailable".to_string())?;
        system.refresh_processes(ProcessesToUpdate::All, true);
        let root = sysinfo::get_current_pid().map_err(|e| e.to_string())?;
        let mut ids = std::collections::HashSet::from([root]);
        loop {
            let before = ids.len();
            for (pid, process) in system.processes() {
                if process.parent().is_some_and(|parent| ids.contains(&parent)) {
                    ids.insert(*pid);
                }
            }
            if ids.len() == before {
                break;
            }
        }
        let mut cpu = 0.;
        let mut memory = 0;
        let mut roles = std::collections::BTreeMap::<&str, (f32, u64)>::new();
        for pid in &ids {
            if let Some(process) = system.process(*pid) {
                let role = if *pid == root {
                    "desktop"
                } else if Some(pid.as_u32()) == live {
                    "live"
                } else {
                    jobs::role(pid.as_u32())
                };
                let entry = roles.entry(role).or_default();
                entry.0 += process.cpu_usage();
                entry.1 += process.memory();
                cpu += process.cpu_usage();
                memory += process.memory();
            }
        }
        drop(system);
        Ok(serde_json::json!([
            cpu,
            memory,
            ids.len(),
            gpu::sample(),
            roles,
            timings,
            queued
        ]))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn speech_settings(cmd: &mut std::process::Command, options: &serde_json::Value) {
    let minimum = options["minimum"]
        .as_u64()
        .filter(|n| (40..=95).contains(n))
        .unwrap_or(55);
    let silence = options["silence"]
        .as_u64()
        .filter(|n| (200..=3000).contains(n))
        .unwrap_or(2000);
    let no_speech = options["noSpeech"]
        .as_u64()
        .filter(|n| *n <= 100)
        .unwrap_or(60);
    let min_speech = options["minSpeech"]
        .as_u64()
        .filter(|n| (0..=3000).contains(n))
        .unwrap_or(0);
    cmd.env("OPENVOXIS_NO_SPEECH", no_speech.to_string())
        .env("OPENVOXIS_MIN_SPEECH", min_speech.to_string())
        .env(
            "OPENVOXIS_PREVIOUS_TEXT",
            if options["previousText"] == true {
                "1"
            } else {
                "0"
            },
        )
        .env("OPENVOXIS_MINIMUM", minimum.to_string())
        .env("OPENVOXIS_SILENCE", silence.to_string())
        .env(
            "OPENVOXIS_ECHO",
            if options["echo"] == false {
                "off"
            } else {
                "on"
            },
        );
}

fn covers_tracks(expected: &str, paths: &[String]) -> bool {
    let has = |name: &str| {
        paths
            .iter()
            .any(|p| std::path::Path::new(p).ends_with(name))
    };
    match expected {
        "both" => has("mic.wav") && has("system.wav"),
        "mic" => has("mic.wav"),
        "system" => has("system.wav") || has("system.m4a"),
        "" => !paths.is_empty(), // Legacy sessions and imported media
        _ => false,
    }
}
#[test]
fn retention_requires_requested_sources() {
    let mic = vec!["session/mic.wav".to_string()];
    let system = vec!["session/system.wav".to_string()];
    assert!(covers_tracks("mic", &mic));
    assert!(covers_tracks("system", &system));
    assert!(!covers_tracks("both", &mic));
    assert!(!covers_tracks("both", &system));
    assert!(!covers_tracks("mic", &system));
    assert!(!covers_tracks("unknown", &mic));
    assert!(covers_tracks("", &mic));
    assert!(covers_tracks("both", &[mic, system].concat()));
}

#[tauri::command]
fn configured_sources() -> serde_json::Value {
    let port = |name: &str| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .is_some_and(|v| v > 0)
    };
    let stdio = std::env::var("OPENVOXIS_MCP_STDIO")
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .is_some_and(|cmd| {
            cmd.first().is_some_and(|exe| {
                let path = std::path::Path::new(exe);
                path.is_absolute() && path.is_file()
            })
        });
    serde_json::json!({"mcp":port("OPENVOXIS_MCP_PORT"),"sections":port("OPENVOXIS_SECTIONS_PORT"),
        "cards":stdio,"documents":stdio,"events":stdio})
}

#[tauri::command]
fn add_source(
    app: State<App>,
    id: String,
    system: bool,
    input: Option<String>,
) -> Result<(), String> {
    let db = app.0.lock().map_err(|_| "Storage unavailable")?;
    let mut active = app.2.lock().map_err(|_| "Audio unavailable")?;
    let (_, capture) = active
        .as_mut()
        .filter(|(current, _)| current == &id)
        .ok_or("Recording ended")?;
    let previous = db.get(&id, "expected_tracks").map_err(|e| e.to_string())?;
    if !matches!(
        (previous.as_str(), system),
        ("mic", true) | ("system", false)
    ) {
        return Err("Track already enabled".into());
    }
    db.put(&id, "expected_tracks", "both")
        .map_err(|e| e.to_string())?;
    if let Err(e) = capture.add_source(&app.3.join(&id), system, input.as_deref()) {
        db.put(&id, "expected_tracks", &previous)
            .map_err(|e| e.to_string())?;
        return Err(e);
    }
    Ok(())
}

#[test]
fn motor_failure_recovers_audio_and_closes_share_without_restart() {
    let db = Store::open(std::path::Path::new(":memory:")).unwrap();
    db.start(1000).unwrap();
    let id = db.list(1000).unwrap().remove(0).id;
    db.configure_capture(&id, &[("expected_tracks", "both".into())], true)
        .unwrap();
    screen::update_share(&db, &id, 1100, "Presenter").unwrap();
    let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let dir = root.join(&id);
    std::fs::create_dir_all(&dir).unwrap();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    for (name, count) in [("mic.wav", 24000), ("system.wav", 48000)] {
        let mut writer = hound::WavWriter::create(dir.join(name), spec).unwrap();
        for _ in 0..count {
            writer.write_sample(10i16).unwrap();
        }
        writer.finalize().unwrap();
    }
    interrupt_capture(&db, &root, &id, 2100).unwrap();
    let row = db.list(3000).unwrap().remove(0);
    assert_eq!(row.duration_ms, 1000);
    assert!(matches!(row.status, meeting_core::Status::Interrupted));
    assert!(db.get(&id, "screens").unwrap().contains("share_end"));
    assert_eq!(db.queue_state().unwrap(), vec![(id.clone(), 0)]);
    assert!(!db.eligible(&id).unwrap());
    std::fs::remove_dir_all(root).unwrap();
}
