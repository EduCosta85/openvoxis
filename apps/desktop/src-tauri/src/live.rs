use super::*;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

#[derive(Default)]
pub struct Live {
    child: Option<Child>,
    group: Option<jobs::ProcessGroup>,
    reapers: Vec<std::thread::JoinHandle<()>>,
    sender: Option<std::sync::mpsc::Sender<()>>,
    timings: Arc<Mutex<std::collections::BTreeMap<String, (Option<f64>, f64, Option<f64>)>>>,
    latest: Arc<Mutex<Vec<(String, String)>>>,
    problem: Option<String>,
    warning: Arc<Mutex<String>>,
}
impl Live {
    pub fn shutdown(&mut self) {
        self.sender = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.group = None;
        for reaper in self.reapers.drain(..) {
            let _ = reaper.join();
        }
    }
    pub fn stop(&mut self) {
        self.reapers.retain(|task| !task.is_finished());
        self.sender = None;
        if let Some(mut child) = self.child.take() {
            let group = self.group.take();
            drop(child.stdin.take());
            self.reapers.push(std::thread::spawn(move || {
                let _group = group;
                for _ in 0..100 {
                    if matches!(child.try_wait(), Ok(Some(_))) {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                let _ = child.kill();
                let _ = child.wait();
            }));
        }
        self.latest = Arc::default();
        self.timings = Arc::default();
        self.warning = Arc::default();
        self.problem = None;
    }
    pub fn metrics(&self) -> (Option<u32>, serde_json::Value) {
        (
            self.child.as_ref().map(|c| c.id()),
            self.timings
                .lock()
                .map(|v| serde_json::json!(*v))
                .unwrap_or_default(),
        )
    }
    pub fn start(
        &mut self,
        dir: &std::path::Path,
        language: &str,
        options: &serde_json::Value,
        db: &Store,
    ) {
        self.stop();
        if let Err(e) = self.spawn(dir, language, options, db) {
            self.problem = Some(e)
        }
    }
    fn spawn(
        &mut self,
        dir: &std::path::Path,
        language: &str,
        options: &serde_json::Value,
        db: &Store,
    ) -> Result<(), String> {
        let root = dir
            .parent()
            .and_then(|p| p.parent())
            .ok_or("Missing application directory")?;
        let python = models::python(root)?;
        let model = models::resolve(root, true)?;
        let mut cmd = Command::new(python);
        speech_settings(&mut cmd, options);
        cmd.env(
            "OPENVOXIS_MIC_COPY",
            if options["micCopy"] == true { "1" } else { "0" },
        );
        let mut bank = serde_json::Map::new();
        if options["liveVoices"] == true {
            cmd.env("OPENVOXIS_LIVE_VOICES", "1")
                .env("OPENVOXIS_VOICE_CACHE", root.join("live-models"));
            if models::managed(root) {
                cmd.env_remove("OPENVOXIS_VOICES");
            }
            for (id, _, vectors) in db.voices().map_err(|e| e.to_string())? {
                bank.insert(
                    id,
                    serde_json::from_str(&vectors).map_err(|e| e.to_string())?,
                );
            }
        } else {
            cmd.env_remove("OPENVOXIS_LIVE_VOICES");
        }
        let mut child = cmd
            .env("HF_HUB_OFFLINE", "1")
            .env("OPENVOXIS_TIMING", "1")
            .env("OPENVOXIS_LANGUAGE", language)
            .args([
                "-I",
                "-c",
                concat!(
                    include_str!("../../../../workers/speakers/identify.py"),
                    "\n",
                    include_str!("../../../../workers/transcription/echo.py"),
                    "\n",
                    include_str!("../../../../workers/transcription/live.py")
                ),
            ])
            .arg(model)
            .args(
                ["mic.wav", "system.wav"]
                    .into_iter()
                    .map(|name| dir.join(name))
                    .filter(|p| p.is_file()),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        self.group = Some(jobs::guard(&mut child)?);
        let stdout = child.stdout.take().unwrap();
        if options["liveVoices"] == true {
            let mut stdin = child.stdin.take().unwrap();
            let payload = serde_json::Value::Object(bank).to_string();
            let (tx, rx) = std::sync::mpsc::channel();
            self.sender = Some(tx);
            std::thread::spawn(move || {
                if writeln!(stdin, "{payload}").is_ok() {
                    let _ = rx.recv();
                }
            });
        }
        self.child = Some(child);
        let warning = self.warning.clone();
        let latest = self.latest.clone();
        let timings = self.timings.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(payload) = line.strip_prefix("OV_TIMING ") {
                    if let Ok((name, lag, decode, voice)) =
                        serde_json::from_str::<(String, Option<f64>, f64, Option<f64>)>(payload)
                    {
                        if let Ok(mut data) = timings.lock() {
                            data.insert(name, (lag, decode, voice));
                        }
                    }
                    continue;
                }
                if line == "VOICE_UNAVAILABLE" {
                    if let Ok(mut w) = warning.lock() {
                        *w = "VOICE_UNAVAILABLE".into()
                    }
                    continue;
                }
                if let Ok(turns) = serde_json::from_str::<Vec<(String, f64, String, String)>>(&line)
                {
                    let text = turns
                        .into_iter()
                        .map(|(key, t, name, text)| {
                            (
                                key,
                                format!(
                                    "[{:02}:{:02}] {name}: {text}",
                                    t as u64 / 60,
                                    t as u64 % 60
                                ),
                            )
                        })
                        .collect::<Vec<_>>();
                    if let Ok(mut value) = latest.lock() {
                        *value = text
                    }
                }
            }
        });
        Ok(())
    }
}
impl Drop for Live {
    fn drop(&mut self) {
        self.stop()
    }
}
#[tauri::command]
pub fn live_text(app: State<App>) -> Result<(Vec<(String, String)>, String, bool), String> {
    let mut live = app.4.lock().map_err(|_| "Live worker unavailable")?;
    if let Some(e) = &live.problem {
        return Err(e.clone());
    }
    if let Some(child) = &mut live.child {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Err("Live transcription stopped. Check Python and model.".into());
        }
    }
    let result = live
        .latest
        .lock()
        .map_err(|_| "Live text unavailable")?
        .clone();
    let warning = live
        .warning
        .lock()
        .map_err(|_| "Live status unavailable")?
        .clone();
    let delayed = live
        .timings
        .lock()
        .map(|tracks| {
            tracks
                .values()
                .any(|(lag, _, _)| lag.is_some_and(|seconds| seconds >= 3.5))
        })
        .unwrap_or(false);
    Ok((result, warning, delayed))
}
