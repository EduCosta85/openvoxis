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
    fn render(&self) -> Option<Vec<u8>> {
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
        let clip = Clip {
            path: app.3.join(session).join(format!("{source}.wav")),
            start,
            frames: length as u32 * 48,
        };
        if clip.open().is_none()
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
