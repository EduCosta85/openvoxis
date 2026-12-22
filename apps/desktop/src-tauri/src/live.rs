use super::*;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;

#[derive(Default)]
pub struct Live {
    child: Option<Child>,
    latest: Arc<Mutex<String>>,
    problem: Option<String>,
}
impl Live {
    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            drop(child.stdin.take());
            std::thread::spawn(move || {
                for _ in 0..100 {
                    if matches!(child.try_wait(), Ok(Some(_))) {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                let _ = child.kill();
                let _ = child.wait();
            });
        }
        self.latest = Arc::default();
        self.problem = None;
    }
    pub fn start(&mut self, dir: &std::path::Path, language: &str, options: &serde_json::Value) {
        self.stop();
        if let Err(e) = self.spawn(dir, language, options) {
            self.problem = Some(e)
        }
    }
    fn spawn(
        &mut self,
        dir: &std::path::Path,
        language: &str,
        options: &serde_json::Value,
    ) -> Result<(), String> {
        let root = dir
            .parent()
            .and_then(|p| p.parent())
            .ok_or("Missing application directory")?;
        let python = models::python(root)?;
        let model = models::resolve(root, true)?;
        let mut cmd = Command::new(python);
        speech_settings(&mut cmd, options);
        let mut child = cmd
            .env("HF_HUB_OFFLINE", "1")
            .env("OPENVOXIS_LANGUAGE", language)
            .args([
                "-I",
                "-c",
                concat!(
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
        let stdout = child.stdout.take().unwrap();
        self.child = Some(child);
        let latest = self.latest.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(turns) = serde_json::from_str::<Vec<(f64, String, String)>>(&line) {
                    let text = turns
                        .into_iter()
                        .map(|(t, name, text)| {
                            format!("[{:02}:{:02}] {name}: {text}", t as u64 / 60, t as u64 % 60)
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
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
pub fn live_text(app: State<App>) -> Result<String, String> {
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
    Ok(result)
}
