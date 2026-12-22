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

pub fn python() -> Result<PathBuf, String> {
    std::env::var_os("OPENVOXIS_PYTHON")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| {
            "Set OPENVOXIS_PYTHON to an absolute Python executable with faster-whisper".into()
        })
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

pub fn selected(root: &Path) -> Result<PathBuf, String> {
    let path = std::fs::read_to_string(root.join("whisper-path"))
        .ok()
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("OPENVOXIS_MODEL").map(PathBuf::from))
        .unwrap_or_default();
    check(path)
}

static BUSY: AtomicBool = AtomicBool::new(false);
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release)
    }
}

#[tauri::command]
pub async fn configure_model(app: tauri::AppHandle, size: String) -> Result<(), String> {
    if BUSY.swap(true, Ordering::AcqRel) {
        return Err("Installation already running".into());
    }
    let guard = Guard;
    let root = app
        .state::<App>()
        .3
        .parent()
        .ok_or("Missing data directory")?
        .to_owned();
    let pref = root.join("whisper-path");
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
            let python = python()?;
            tauri::async_runtime::spawn_blocking(move||{
                let output=Command::new(python).args(["-I","-X","utf8","-c",DOWNLOAD,&size])
                    .arg(root.join("whisper")).env("HF_HUB_DISABLE_TELEMETRY","1")
                    .env("HF_HUB_DISABLE_IMPLICIT_TOKEN","1").output().map_err(|e|e.to_string())?;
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
    std::fs::write(dir.join("whisper-path"), dir.to_str().unwrap()).unwrap();
    for name in ["model.bin", "config.json", "tokenizer.json"] {
        assert!(selected(&dir).is_err());
        std::fs::write(dir.join(name), [1]).unwrap();
    }
    assert_eq!(selected(&dir).unwrap(), dir);
    std::fs::remove_dir_all(dir).unwrap();
}
