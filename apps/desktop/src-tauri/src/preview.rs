use super::{App, State};
use std::{io::Cursor, path::PathBuf};

struct Clip {
    path: PathBuf,
    start: u32,
    frames: u32,
}

impl Clip {
    fn open(&self) -> Option<hound::WavReader<std::io::BufReader<std::fs::File>>> {
        if self.path.parent()?.is_symlink() || self.path.is_symlink() || !self.path.is_file() {
            return None;
        }
        let reader = hound::WavReader::open(&self.path).ok()?;
        let spec = reader.spec();
        if spec.sample_rate != 48000
            || spec.channels != 1
            || spec.bits_per_sample != 16
            || spec.sample_format != hound::SampleFormat::Int
            || self.start.checked_add(self.frames)? > reader.duration()
        {
            return None;
        }
        Some(reader)
    }
    fn valid_compact(&self) -> bool {
        self.path.ends_with("system.m4a")
            && self.path.parent().is_some_and(|p| !p.is_symlink())
            && !self.path.is_symlink()
            && self.path.is_file()
            && self.frames <= 6 * 48000
            && self.start.checked_add(self.frames).is_some()
    }
    fn render(&self) -> Option<Vec<u8>> {
        if self.path.extension().is_some_and(|x| x == "m4a") {
            if !self.valid_compact() {
                return None;
            }
            let output = std::process::Command::new(
                std::env::var_os("OPENVOXIS_FFMPEG").unwrap_or_else(|| "ffmpeg".into()),
            )
            .args([
                "-nostdin",
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-ss",
                &format!("{:.3}", self.start as f64 / 48000.0),
                "-i",
            ])
            .arg(&self.path)
            .args([
                "-t",
                &format!("{:.3}", self.frames as f64 / 48000.0),
                "-map",
                "0:a:0",
                "-ac",
                "1",
                "-ar",
                "48000",
                "-f",
                "s16le",
                "pipe:1",
            ])
            .output()
            .ok()?;
            if !output.status.success() || output.stdout.len() != self.frames as usize * 2 {
                return None;
            }
            let mut out = Cursor::new(Vec::new());
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let mut writer = hound::WavWriter::new(&mut out, spec).ok()?;
            for sample in output.stdout.chunks_exact(2) {
                writer
                    .write_sample(i16::from_le_bytes([sample[0], sample[1]]))
                    .ok()?
            }
            writer.finalize().ok()?;
            return Some(out.into_inner());
        }
        let mut reader = self.open()?;
        reader.seek(self.start).ok()?;
        let mut out = Cursor::new(Vec::new());
        let mut writer = hound::WavWriter::new(&mut out, reader.spec()).ok()?;
        let mut samples = reader.samples::<i16>();
        for _ in 0..self.frames {
            writer.write_sample(samples.next()?.ok()?).ok()?;
        }
        writer.finalize().ok()?;
        Some(out.into_inner())
    }
}

fn clips(app: &App, id: &str) -> Result<Vec<Clip>, String> {
    let choices = app
        .0
        .lock()
        .map_err(|_| "Storage unavailable")?
        .examples(id)
        .map_err(|e| e.to_string())?;
    let mut found = Vec::<Clip>::new();
    for (session, source, start, length) in choices {
        if uuid::Uuid::parse_str(&session).is_err()
            || !matches!(source.as_str(), "mic" | "system")
            || !(1000..=6000).contains(&length)
        {
            continue;
        }
        let Some(start) = u32::try_from(start).ok().and_then(|n| n.checked_mul(48)) else {
            continue;
        };
        let mut path = app.3.join(session).join(format!("{source}.wav"));
        if source == "system" && !path.exists() {
            path.set_extension("m4a");
        }
        let clip = Clip {
            path,
            start,
            frames: length as u32 * 48,
        };
        if (!clip.valid_compact() && clip.open().is_none())
            || found.iter().any(|other| {
                other.path.parent() == clip.path.parent()
                    && other.start < clip.start + clip.frames
                    && clip.start < other.start + other.frames
            })
        {
            continue;
        }
        found.push(clip);
        if found.len() == 3 {
            break;
        }
    }
    Ok(found)
}

#[tauri::command]
pub fn voice_example(app: State<App>, id: String) -> Result<usize, String> {
    Ok(clips(&app, &id)?.len())
}

#[tauri::command]
pub async fn voice_clip(
    app: tauri::AppHandle,
    id: String,
    index: usize,
) -> Result<tauri::ipc::Response, String> {
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let choices = clips(&app.state::<App>(), &id)?;
        let bytes = choices
            .get(index)
            .and_then(Clip::render)
            .ok_or("Voice preview unavailable")?;
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[test]
fn returns_only_the_requested_pcm_range() {
    let path = std::env::temp_dir().join(format!("{}.wav", uuid::Uuid::new_v4()));
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for i in 0..144000 {
        writer
            .write_sample(if (48000..96000).contains(&i) {
                11i16
            } else {
                33i16
            })
            .unwrap();
    }
    writer.finalize().unwrap();
    let mut clip = Clip {
        path,
        start: 48000,
        frames: 48000,
    };
    let mut sample = hound::WavReader::new(Cursor::new(clip.render().unwrap())).unwrap();
    assert_eq!(sample.duration(), 48000);
    assert!(sample.samples::<i16>().all(|x| x.unwrap() == 11));
    clip.start = 96001;
    assert!(clip.render().is_none());
    std::fs::remove_file(&clip.path).unwrap();
    clip.start = 48000;
    assert!(clip.render().is_none());
}

#[test]
#[ignore = "requires FFmpeg with AAC encoder"]
fn compact_import_preview_and_selective_removal() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir(&dir).unwrap();
    let source = dir.join("original.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&source, spec).unwrap();
    for n in 0..144000 {
        writer
            .write_sample((12000.0 * (n as f32 * 0.05).sin()) as i16)
            .unwrap();
    }
    writer.finalize().unwrap();
    let original = std::fs::read(&source).unwrap();
    let path = dir.join("system.m4a");
    let duration =
        super::media::convert(&source, &path, &super::jobs::Job::register(None).unwrap()).unwrap();
    assert!((2900..3100).contains(&duration));
    assert!(path.metadata().unwrap().len() < original.len() as u64);
    let clip = Clip {
        path,
        start: 48000,
        frames: 48000,
    };
    let sample = hound::WavReader::new(Cursor::new(clip.render().unwrap())).unwrap();
    assert_eq!(sample.duration(), 48000);
    let mic = dir.join("mic.wav");
    std::fs::write(&mic, b"other").unwrap();
    super::media::remove_tracks(&dir, "system").unwrap();
    assert!(clip.render().is_none());
    assert!(mic.exists());
    super::media::remove_tracks(&dir, "audio").unwrap();
    assert!(!mic.exists());
    assert_eq!(std::fs::read(&source).unwrap(), original);
    std::fs::remove_file(source).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
