use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{path::Path, process::Command};

const DOWNLOAD: &str = r#"import sys
from faster_whisper.utils import download_model
from faster_whisper import WhisperModel
size, root = sys.argv[1:]
if size not in ("tiny", "base", "small", "medium"):
    raise ValueError("Unsupported model")
path = download_model(size, cache_dir=root, use_auth_token=False)
WhisperModel(path, device="cpu", compute_type="int8", local_files_only=True)
print(path)
"#;

fn executable(root: &Path) -> PathBuf {
    root.join(if cfg!(windows) {
        "Scripts/python.exe"
    } else {
        "bin/python"
    })
}

pub fn managed(root: &Path) -> bool {
    let dir = root.join("runtime-v1");
    dir.join("ready").is_file() && executable(&dir).is_file()
}

pub fn python(root: &Path) -> Result<PathBuf, String> {
    if managed(root) {
        return Ok(executable(&root.join("runtime-v1")));
    }
    std::env::var_os("OPENVOXIS_PYTHON")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| "Install the CPU runtime or configure OPENVOXIS_PYTHON".into())
}

pub fn check(path: PathBuf) -> Result<PathBuf, String> {
    if path.is_absolute()
        && ["config.json", "model.bin", "tokenizer.json"]
            .iter()
            .all(|f| {
                path.join(f)
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() > 0)
            })
    {
        return Ok(path);
    }
    Err(
        "Select a local faster-whisper directory with model.bin, tokenizer.json and config.json"
            .into(),
    )
}

fn preference(root: &Path, live: bool) -> PathBuf {
    root.join(if live {
        "whisper-live-path"
    } else {
        "whisper-path"
    })
}

pub fn resolve(root: &Path, live: bool) -> Result<PathBuf, String> {
    let pref = preference(root, live);
    match std::fs::read_to_string(&pref) {
        Ok(path) => check(PathBuf::from(&path)).map_err(|e| format!("{path}: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && live => selected(root),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => check(
            std::env::var_os("OPENVOXIS_MODEL")
                .map(PathBuf::from)
                .unwrap_or_default(),
        ),
        Err(e) => Err(format!("{}: {e}", pref.display())),
    }
}

pub fn invalid_saved(root: &Path) -> Option<String> {
    let mut errors = Vec::new();
    for live in [false, true] {
        let file = preference(root, live);
        match std::fs::symlink_metadata(&file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Ok(m) if m.is_file() && m.len() <= 32768 => {
                if let Err(e) = resolve(root, live) {
                    errors.push(format!("{} — {e}", file.display()));
                }
            }
            _ => errors.push(format!("Invalid preference file {}", file.display())),
        }
    }
    (!errors.is_empty()).then(|| errors.join("\n"))
}

pub fn selected(root: &Path) -> Result<PathBuf, String> {
    resolve(root, false)
}

static BUSY: AtomicBool = AtomicBool::new(false);
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release)
    }
}

#[tauri::command]
pub async fn configure_model(
    app: tauri::AppHandle,
    size: String,
    live: Option<bool>,
    key: Option<String>,
) -> Result<(), String> {
    if BUSY.swap(true, Ordering::AcqRel) {
        return Err("Installation already running".into());
    }
    let guard = Guard;
    let job = jobs::Job::register(key.as_deref())?;
    let root = app
        .state::<App>()
        .3
        .parent()
        .ok_or("Missing data directory")?
        .to_owned();
    let pref = preference(&root, live.unwrap_or(false));
    if size == "runtime" {
        return tauri::async_runtime::spawn_blocking(move || {
            let _guard = guard;
            install(&root, &job)
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    if size == "external" {
        let ready = root.join("runtime-v1/ready");
        if ready.exists() {
            std::fs::remove_file(ready).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    let path = match size.as_str() {
        "default" => {
            if pref.exists() {
                std::fs::remove_file(pref).map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        "folder" => {
            let Some(file) = rfd::AsyncFileDialog::new().pick_folder().await else {
                return Ok(());
            };
            file.path().to_path_buf()
        }
        "tiny" | "base" | "small" | "medium" => {
            let python = python(&root)?;
            tauri::async_runtime::spawn_blocking(move||{
                let output=job.run(Command::new(python).args(["-I","-X","utf8","-c",DOWNLOAD,&size])
                    .arg(root.join("whisper")).env("HF_HUB_DISABLE_TELEMETRY","1")
                    .env("HF_HUB_DISABLE_IMPLICIT_TOKEN","1"),"setup")?;
                if !output.status.success(){return Err("Model download or validation failed. Check network, disk and Python dependencies.".to_string())}
                String::from_utf8(output.stdout).map_err(|e|e.to_string())?.lines().last()
                  .map(PathBuf::from).ok_or("Missing model directory".to_string())
            }).await.map_err(|e|e.to_string())??
        }
        _ => return Err("Unknown model".into()),
    };
    let path = check(path)?;
    let tmp = pref.with_extension(uuid::Uuid::new_v4().to_string());
    std::fs::write(&tmp, path.to_str().ok_or("Invalid model path")?).map_err(|e| e.to_string())?;
    std::fs::rename(tmp, pref).map_err(|e| e.to_string())?;
    drop(guard);
    Ok(())
}

#[test]
fn incomplete_model_does_not_replace_runtime() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir(&dir).unwrap();
    assert!(invalid_saved(&dir).is_none());
    std::fs::write(dir.join("whisper-path"), dir.to_str().unwrap()).unwrap();
    for name in ["model.bin", "config.json", "tokenizer.json"] {
        assert!(selected(&dir).is_err());
        assert!(invalid_saved(&dir).unwrap().contains("whisper-path"));
        std::fs::write(dir.join(name), [1]).unwrap();
    }
    assert_eq!(selected(&dir).unwrap(), dir);
    assert_eq!(resolve(&dir, true).unwrap(), dir);
    assert!(invalid_saved(&dir).is_none());
    std::fs::write(preference(&dir, true), [255]).unwrap();
    assert!(invalid_saved(&dir).unwrap().contains("whisper-live-path"));
    assert_eq!(std::fs::read(preference(&dir, true)).unwrap(), [255]);
    assert!(resolve(&dir, true)
        .unwrap_err()
        .contains("whisper-live-path"));
    assert_eq!(selected(&dir).unwrap(), dir);
    std::fs::remove_dir_all(dir).unwrap();
}

fn install(root: &Path, job: &jobs::Job) -> Result<(), String> {
    let dir = root.join("runtime-v1");
    if dir.is_symlink() {
        return Err("Unexpected runtime link".into());
    }
    let name = if cfg!(windows) { "uv.exe" } else { "uv" };
    let mut paths =
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect::<Vec<_>>();
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        paths.push(PathBuf::from(home).join(".local/bin"));
    }
    #[cfg(target_os = "macos")]
    paths.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    let uv = paths
        .into_iter()
        .map(|p| p.join(name))
        .find(|p| p.is_absolute() && p.is_file())
        .ok_or("Install uv first and restart OpenVoxis")?;
    let run = |cmd: &mut Command, stage: &str| -> Result<(), String> {
        let output = job.run(cmd.current_dir(root).env_remove("VIRTUAL_ENV"), "setup")?;
        if !output.status.success() {
            return Err(format!(
                "{stage} failed. Check uv, disk space and connectivity."
            ));
        }
        Ok(())
    };
    let python = executable(&dir);
    if !python.is_file() {
        run(
            Command::new(&uv)
                .args(["--no-config", "venv", "--python", "3.13"])
                .arg(&dir),
            "Python setup",
        )?;
    }
    let req = dir.join("cpu-requirements.txt");
    if req.is_symlink() {
        return Err("Unexpected requirements link".into());
    }
    std::fs::write(
        &req,
        include_bytes!("../../../../workers/transcription/cpu-requirements.txt"),
    )
    .map_err(|e| e.to_string())?;
    run(
        Command::new(&uv)
            .args(["--no-config", "pip", "install", "--python"])
            .arg(&python)
            .args(["--require-hashes", "--only-binary", ":all:", "-r"])
            .arg(&req),
        "CPU packages",
    )?;
    run(
        Command::new(&python).args(["-I", "-c", "import faster_whisper, av"]),
        "Runtime validation",
    )?;
    let ready = dir.join("ready");
    if ready.is_symlink() {
        return Err("Unexpected marker link".into());
    }
    std::fs::write(ready, "cpu").map_err(|e| e.to_string())
}

#[test]
#[ignore = "downloads the locked CPU runtime using uv"]
fn managed_runtime_smoke() {
    let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir(&root).unwrap();
    let result = install(&root, &jobs::Job::register(None).unwrap());
    if result.is_ok() {
        assert_eq!(python(&root).unwrap(), executable(&root.join("runtime-v1")));
    }
    std::fs::remove_dir_all(&root).unwrap();
    result.unwrap();
}
