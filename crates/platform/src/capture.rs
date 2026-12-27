//! Device callbacks never wait for the filesystem. Each track owns its writer.
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    SampleFormat,
};
use hound::{WavSpec, WavWriter};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        mpsc::sync_channel,
        Arc,
    },
    thread::{self, JoinHandle},
    time::Instant,
};

const RATE: u32 = 48000;
type Block = (u64, u32, Vec<f32>);
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[cfg(target_os = "macos")]
#[path = "voice.rs"]
mod voice;

struct Track {
    stop: Arc<AtomicU64>,
    acoustic: bool,
    stream: Option<Box<dyn Send>>,
    output: bool,
    muted: Arc<AtomicBool>,
    sender: std::sync::mpsc::SyncSender<Block>,
    retry: Instant,
    problem: Option<String>,
    writer: JoinHandle<Result<()>>,
    peak: Arc<AtomicU32>,
    glitch: Arc<AtomicBool>,
    errors: std::sync::mpsc::Receiver<String>,
}
pub struct Capture(Vec<Track>, Instant, Option<String>);
impl Capture {
    pub fn open(
        dir: &Path,
        mic: bool,
        system: bool,
        input: Option<&str>,
        acoustic: bool,
    ) -> Result<Self> {
        if acoustic && mic && input.is_some_and(|s| !s.is_empty()) {
            return Err("Voice processing requires the default microphone".into());
        }
        if acoustic && !cfg!(target_os = "macos") {
            return Err("Voice processing requires macOS".into());
        }
        std::fs::create_dir_all(dir).map_err(err)?;
        let start = Instant::now();
        let mut tracks = Self(Vec::new(), start, input.map(str::to_owned));
        for (enabled, output, name) in [(mic, false, "mic.wav"), (system, true, "system.wav")] {
            if enabled {
                tracks.0.push(
                    track(&dir.join(name), output, start, input, acoustic && !output)
                        .map_err(|e| format!("{name}: {e}"))?,
                )
            }
        }
        validate_start(tracks.0.iter().map(|t| t.problem.as_deref()))?;
        Ok(tracks)
    }
    pub fn add_source(&mut self, dir: &Path, system: bool, input: Option<&str>) -> Result<()> {
        if self.0.iter().any(|t| t.output == system) {
            return Err("Track already enabled".into());
        }
        let path = dir.join(if system { "system.wav" } else { "mic.wav" });
        if dir.is_symlink() || path.try_exists().map_err(err)? || path.is_symlink() {
            return Err("Cannot replace a track".into());
        }
        let added = track(&path, system, self.1, input, false)?;
        if !system {
            self.2 = input.map(str::to_owned);
        }
        self.0.push(added);
        Ok(())
    }
    pub fn switch_input(&mut self, input: &str) -> Result<()> {
        let t = self
            .0
            .iter_mut()
            .find(|track| !track.output)
            .ok_or("Microphone is disabled")?;
        if t.acoustic {
            return Err("Voice processing follows the system microphone".into());
        }
        let gate = Arc::new(AtomicBool::new(false));
        let (stream, errors) = connect(
            false,
            self.1,
            Some(input),
            t.sender.clone(),
            t.muted.clone(),
            t.peak.clone(),
            t.glitch.clone(),
            Some(gate.clone()),
            false,
        )?;
        // The new device is running but cannot enqueue samples until the old stream drops.
        t.stream = Some(stream);
        gate.store(true, Ordering::Release);
        t.errors = errors;
        t.problem = None;
        self.2 = Some(input.to_owned());
        Ok(())
    }

    pub fn mute(&self, index: usize, value: bool) -> Result<()> {
        self.0
            .get(index)
            .ok_or("Unknown input")?
            .muted
            .store(value, Ordering::Relaxed);
        Ok(())
    }
    pub fn levels(&mut self) -> Result<Vec<(u32, bool, Option<String>, bool)>> {
        let mut stats = Vec::new();
        for t in &mut self.0 {
            if t.writer.is_finished() {
                return Err("Audio writer stopped".into());
            }
            if let Ok(e) = t.errors.try_recv() {
                let delay = if e == "Audio route changed" { 0 } else { 2 };
                t.problem = Some(e);
                t.stream = None;
                t.retry = Instant::now() + std::time::Duration::from_secs(delay);
            }
            if t.stream.is_none() && Instant::now() >= t.retry {
                match connect(
                    t.output,
                    self.1,
                    self.2.as_deref(),
                    t.sender.clone(),
                    t.muted.clone(),
                    t.peak.clone(),
                    t.glitch.clone(),
                    None,
                    t.acoustic,
                ) {
                    Ok((stream, errors)) => {
                        t.stream = Some(stream);
                        t.errors = errors;
                        t.problem = None;
                    }
                    Err(e) => {
                        t.problem = Some(e);
                        t.retry = Instant::now() + std::time::Duration::from_secs(5);
                    }
                }
            }
            stats.push((
                t.peak.swap(0, Ordering::Relaxed),
                t.muted.load(Ordering::Relaxed),
                t.problem.clone().or_else(|| {
                    t.glitch
                        .swap(false, Ordering::Relaxed)
                        .then(|| "Audio buffer overrun or underrun".into())
                }),
                t.output,
            ));
        }
        Ok(stats)
    }
    pub fn close(&mut self) -> Result<()> {
        // Native stream teardown may block while the other source keeps
        // delivering callbacks. Freeze both timelines before touching either.
        let end = (self.1.elapsed().as_secs_f64() * RATE as f64) as u64;
        for t in &self.0 {
            t.stop.store(end, Ordering::Release);
        }
        let writers: Vec<_> = self
            .0
            .drain(..)
            .map(|t| {
                drop(t.stream);
                drop(t.sender);
                (t.writer, t.errors)
            })
            .collect();
        let mut failures = vec![];
        for (w, rx) in writers {
            if let Err(e) = w.join().unwrap_or_else(|_| Err("Writer failed".into())) {
                failures.push(e)
            }
            failures.extend(rx.try_iter());
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join(", "))
        }
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

fn validate_start<'a>(problems: impl Iterator<Item = Option<&'a str>>) -> Result<()> {
    let mut failures = Vec::new();
    for problem in problems {
        match problem {
            None => return Ok(()),
            Some(message) => failures.push(message),
        }
    }
    Err(format!(
        "No audio source available: {}",
        failures.join(", ")
    ))
}

#[test]
fn partial_capture_requires_a_working_device() {
    assert!(validate_start([None, Some("system")].into_iter()).is_ok());
    assert!(validate_start([Some("mic"), None].into_iter()).is_ok());
    assert!(validate_start([Some("mic"), Some("system")].into_iter()).is_err());
    assert!(validate_start([Some("mic")].into_iter()).is_err());
}

fn track(
    path: &Path,
    output: bool,
    start: Instant,
    input: Option<&str>,
    acoustic: bool,
) -> Result<Track> {
    let (sender, rx) = sync_channel::<Block>(128);
    let muted = Arc::new(AtomicBool::new(false));
    let peak = Arc::new(AtomicU32::new(0));
    let glitch = Arc::new(AtomicBool::new(false));
    let (stream, errors, problem) = match connect(
        output,
        start,
        input,
        sender.clone(),
        muted.clone(),
        peak.clone(),
        glitch.clone(),
        None,
        acoustic,
    ) {
        Ok((stream, errors)) => (Some(stream), errors, None),
        Err(e) => (None, sync_channel(1).1, Some(e)),
    };
    let wav = WavWriter::create(
        path,
        WavSpec {
            channels: 1,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .map_err(err)?;
    let stop = Arc::new(AtomicU64::new(u64::MAX));
    let cutoff = stop.clone();
    let writer = thread::spawn(move || write_until(wav, rx, &cutoff));
    Ok(Track {
        stop,
        acoustic,
        stream,
        output,
        muted,
        sender,
        retry: Instant::now() + std::time::Duration::from_secs(3),
        problem,
        writer,
        peak,
        glitch,
        errors,
    })
}
fn selected_device(output: bool, input: Option<&str>) -> Result<cpal::Device> {
    let host = cpal::default_host();
    let device = if output {
        host.default_output_device()
    } else if let Some(id) = input.filter(|v| !v.is_empty()) {
        Some(
            host.input_devices()
                .map_err(err)?
                .find(|d| d.id().is_ok_and(|i| i.to_string() == id))
                .ok_or("Selected microphone disconnected")?,
        )
    } else {
        host.default_input_device()
    }
    .ok_or("No default device")?;
    Ok(device)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Route {
    id: String,
    rate: u32,
    channels: u16,
    format: SampleFormat,
}
impl Route {
    fn read(device: &cpal::Device, config: &cpal::SupportedStreamConfig) -> Result<Self> {
        Ok(Self {
            id: device.id().map_err(err)?.to_string(),
            rate: config.sample_rate(),
            channels: config.channels(),
            format: config.sample_format(),
        })
    }

    fn changed(&self, previous: &mut Option<Self>, now: Option<Self>) -> bool {
        // Ignore failed queries and single transient configurations during renegotiation.
        let next = now.filter(|route| route != self);
        let stable = next.is_some() && *previous == next;
        *previous = next;
        stable
    }
}

// Disconnecting the sender on stream drop wakes the monitoring thread. It
// never owns audio buffers or holds the capture mutex while querying the OS.
fn monitor_route(
    output: bool,
    input: Option<&str>,
    initial: Route,
    report: std::sync::mpsc::SyncSender<String>,
) -> std::sync::mpsc::Sender<()> {
    let (stop, signal) = std::sync::mpsc::channel();
    let input = input.map(str::to_owned);
    let _ = thread::Builder::new()
        .name("audio-route".into())
        .spawn(move || {
            let mut pending = None;
            while matches!(
                signal.recv_timeout(std::time::Duration::from_secs(2)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                let current = selected_device(output, input.as_deref())
                    .ok()
                    .and_then(|device| {
                        let config = if output {
                            device.default_output_config()
                        } else {
                            device.default_input_config()
                        }
                        .ok()?;
                        Route::read(&device, &config).ok()
                    });
                if initial.changed(&mut pending, current) {
                    let _ = report.try_send("Audio route changed".into());
                    break;
                }
            }
        });
    stop
}

#[test]
fn route_changes_require_two_matching_observations() {
    let original = Route {
        id: "headset".into(),
        rate: 48000,
        channels: 2,
        format: SampleFormat::F32,
    };
    let bluetooth = Route {
        rate: 16000,
        channels: 1,
        ..original.clone()
    };
    let other = Route {
        id: "speakers".into(),
        ..original.clone()
    };
    let mut last = None;
    for next in [
        Some(bluetooth.clone()),
        None,
        Some(bluetooth.clone()),
        Some(original.clone()),
        Some(other.clone()),
        Some(bluetooth.clone()),
    ] {
        assert!(!original.changed(&mut last, next));
    }
    assert!(original.changed(&mut last, Some(bluetooth)));
    assert!(!original.changed(&mut last, Some(other.clone())));
    assert!(original.changed(&mut last, Some(other)));
}

fn connect(
    output: bool,
    start: Instant,
    input: Option<&str>,
    tx: std::sync::mpsc::SyncSender<Block>,
    muted: Arc<AtomicBool>,
    peak: Arc<AtomicU32>,
    glitch: Arc<AtomicBool>,
    gate: Option<Arc<AtomicBool>>,
    acoustic: bool,
) -> Result<(Box<dyn Send>, std::sync::mpsc::Receiver<String>)> {
    if acoustic {
        #[cfg(target_os = "macos")]
        return voice::open(false, start, tx, muted, peak, glitch);
        #[cfg(not(target_os = "macos"))]
        return Err("Voice processing unavailable".into());
    }
    let device = selected_device(output, input)?;
    // On macOS CPAL only creates a process tap for output-only devices.
    #[cfg(target_os = "macos")]
    if output && device.supports_input() {
        return voice::open(true, start, tx, muted, peak, glitch);
    }
    let config = if output {
        device.default_output_config()
    } else {
        device.default_input_config()
    }
    .map_err(err)?;
    let channels = config.channels() as usize;
    let rate = config.sample_rate();
    let fmt = config.sample_format();
    if !matches!(
        fmt,
        SampleFormat::F32 | SampleFormat::I16 | SampleFormat::I32 | SampleFormat::U16
    ) {
        return Err(format!("Unsupported audio format {fmt:?}"));
    }

    let (report, errors) = sync_channel(1);
    let route = Route::read(&device, &config).ok();
    let notify = report.clone();
    let overflow = glitch.clone();

    let meter = peak.clone();
    let stream = device
        .build_input_stream_raw(
            config.config(),
            fmt,
            move |data, _| {
                if gate
                    .as_ref()
                    .is_some_and(|enabled| !enabled.load(Ordering::Acquire))
                {
                    return;
                }
                let at = (start.elapsed().as_secs_f64() * RATE as f64) as u64;
                let mut mono: Vec<f32> = data
                    .bytes()
                    .chunks_exact(fmt.sample_size() * channels)
                    .map(|frame| {
                        frame
                            .chunks_exact(fmt.sample_size())
                            .map(|x| match fmt {
                                SampleFormat::F32 => f32::from_ne_bytes(x.try_into().unwrap()),
                                SampleFormat::I16 => {
                                    i16::from_ne_bytes(x.try_into().unwrap()) as f32 / 32768.
                                }
                                SampleFormat::I32 => {
                                    i32::from_ne_bytes(x.try_into().unwrap()) as f32 / 2147483648.
                                }
                                SampleFormat::U16 => {
                                    u16::from_ne_bytes(x.try_into().unwrap()) as f32 / 32768. - 1.
                                }
                                _ => unreachable!(),
                            })
                            .sum::<f32>()
                            / channels as f32
                    })
                    .collect();
                if muted.load(Ordering::Relaxed) {
                    mono.fill(0.)
                }
                meter.fetch_max(
                    (mono.iter().fold(0f32, |v, x| v.max(x.abs())) * 100.) as u32,
                    Ordering::Relaxed,
                );
                if tx.try_send((at, rate, mono)).is_err() {
                    overflow.store(true, Ordering::Relaxed);
                }
            },
            move |e| report_error(e, &glitch, &report),
            None,
        )
        .map_err(err)?;
    stream.play().map_err(err)?;
    let watcher = route.map(|initial| monitor_route(output, input, initial, notify));
    Ok((Box::new((stream, watcher)), errors))
}

fn report_error(e: cpal::Error, glitch: &AtomicBool, report: &std::sync::mpsc::SyncSender<String>) {
    // Reopening a running device on a transient xrun adds seconds of silence.
    // Keep the bounded channel available for a subsequent device failure.
    if e.kind() == cpal::ErrorKind::Xrun {
        glitch.store(true, Ordering::Relaxed);
    } else {
        let _ = report.try_send(err(e));
    }
}

#[test]
fn transient_overruns_do_not_mask_a_disconnect() {
    let glitch = AtomicBool::new(false);
    let (report, errors) = sync_channel(1);
    for _ in 0..3 {
        report_error(cpal::ErrorKind::Xrun.into(), &glitch, &report);
    }
    assert!(glitch.swap(false, Ordering::Relaxed));
    assert!(errors.try_recv().is_err());
    report_error(cpal::ErrorKind::DeviceNotAvailable.into(), &glitch, &report);
    assert!(errors.try_recv().is_ok());
    assert!(!glitch.load(Ordering::Relaxed));
}

#[cfg(test)]
fn write<W: std::io::Write + std::io::Seek>(
    wav: WavWriter<W>,
    blocks: impl IntoIterator<Item = Block>,
) -> Result<()> {
    write_until(wav, blocks, &AtomicU64::new(u64::MAX))
}

fn write_until<W: std::io::Write + std::io::Seek>(
    mut wav: WavWriter<W>,
    blocks: impl IntoIterator<Item = Block>,
    stop: &AtomicU64,
) -> Result<()> {
    let mut cursor = 0u64;
    let mut phase = 0u64;
    let mut checkpoint = 0;
    let mut previous = 0;
    for (at, rate, pcm) in blocks {
        let end = stop.load(Ordering::Acquire);
        if at > end {
            break;
        }
        if rate != previous {
            phase = 0;
            previous = rate;
        }
        let begin = at.saturating_sub(pcm.len() as u64 * RATE as u64 / rate as u64);
        if cursor == 0 || begin > cursor + RATE as u64 / 10 {
            while cursor < begin {
                wav.write_sample(0i16).map_err(err)?;
                cursor += 1;
            }
        }
        // Steer the existing resampler against the shared monotonic clock.
        // Ignore short callback jitter. Cap correction at one frame per 2000
        // output frames rather than cutting a block from an ahead-of-time track.
        let delta = begin as i64 - cursor as i64;
        let excess = (delta.abs() - 15 * RATE as i64 / 1000).max(0);
        let ppm = delta.signum() * (excess / 2).min(500);
        let increment = RATE as u64 * (1_000_000 + ppm) as u64;
        let threshold = rate as u64 * 1_000_000;
        for sample in pcm {
            phase += increment;
            while phase >= threshold && cursor < end {
                wav.write_sample((sample.clamp(-1., 1.) * 32767.) as i16)
                    .map_err(err)?;
                phase -= threshold;
                cursor += 1;
            }
        }
        if cursor - checkpoint >= RATE as u64 {
            wav.flush().map_err(err)?;
            checkpoint = cursor;
        }
    }
    let end = stop.load(Ordering::Acquire);
    // Leave a failed source empty so recovery can distinguish it from silence.
    if cursor > 0 && end != u64::MAX {
        while cursor < end {
            wav.write_sample(0i16).map_err(err)?;
            cursor += 1;
        }
    }
    wav.finalize().map_err(err)
}

#[test]
fn preserves_offset_and_gap_at_bluetooth_rate() {
    let mut buffer = std::io::Cursor::new(Vec::new());
    let wav = WavWriter::new(
        &mut buffer,
        WavSpec {
            channels: 1,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    write(wav, [(4803, 16000, vec![1.]), (14403, 48000, vec![-1.; 3])]).unwrap();
    buffer.set_position(0);
    let samples = hound::WavReader::new(buffer)
        .unwrap()
        .into_samples::<i16>()
        .collect::<std::result::Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(samples.len(), 14403);
    assert_eq!(samples[4799], 0);
    assert_eq!(samples[4800], 32767);
    assert_eq!(samples[14400], -32767);
}

pub fn inputs() -> Result<Vec<(String, String)>> {
    Ok(cpal::default_host()
        .input_devices()
        .map_err(err)?
        .filter_map(|device| {
            Some((
                device.id().ok()?.to_string(),
                device.description().ok()?.name().to_string(),
            ))
        })
        .collect())
}

/// Only for interrupted native captures. Imports may contain additional RIFF chunks.
pub fn recover_wav(path: &Path) -> std::io::Result<u64> {
    use std::io::{Error, ErrorKind, Read, Seek, SeekFrom, Write};
    let invalid = || Error::new(ErrorKind::InvalidData, "Unexpected capture format");
    if !std::fs::symlink_metadata(path)?.is_file() {
        return Err(invalid());
    }
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    let mut head = [0u8; 44];
    file.read_exact(&mut head)?;
    if &head[..4] != b"RIFF"
        || &head[8..40] != b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data"
    {
        return Err(invalid());
    }
    let bytes = u32::try_from((file.metadata()?.len() - 44) & !1).map_err(|_| invalid())?;
    let size = bytes.checked_add(36).ok_or_else(invalid)?;
    if head[4..8] != size.to_le_bytes() || head[40..44] != bytes.to_le_bytes() {
        file.seek(SeekFrom::Start(40))?;
        file.write_all(&bytes.to_le_bytes())?;
        file.seek(SeekFrom::Start(4))?;
        file.write_all(&size.to_le_bytes())?;
        file.sync_data()?;
    }
    Ok((bytes as u64) * 1000 / (2 * RATE as u64))
}

#[test]
fn checkpoint_recovery_preserves_pcm_and_ignores_partial_sample() {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!(
        "ov-crash-{}-{:?}.wav",
        std::process::id(),
        thread::current().id()
    ));
    let mut wav = WavWriter::create(
        &path,
        WavSpec {
            channels: 1,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for _ in 0..48 {
        wav.write_sample(123i16).unwrap();
    }
    wav.finalize().unwrap();
    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(&[0; 97])
        .unwrap();
    for _ in 0..2 {
        assert_eq!(recover_wav(&path).unwrap(), 2);
    }
    let mut reader = hound::WavReader::open(&path).unwrap();
    assert_eq!(reader.duration(), 96);
    assert_eq!(reader.samples::<i16>().next().unwrap().unwrap(), 123);
    drop(reader);
    std::fs::write(&path, [1u8; 100]).unwrap();
    assert!(recover_wav(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), [1u8; 100]);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn corrects_sustained_drift_in_both_directions() {
    for ppm in [400i64, -400] {
        let mut buffer = std::io::Cursor::new(Vec::new());
        let wav = WavWriter::new(
            &mut buffer,
            WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        let tick = |i: i64| (i * 480 * (1_000_000 - ppm) / 1_000_000) as u64;
        write(
            wav,
            (1..=12000).map(|i| {
                let rate = if i <= 6000 { 16000 } else { 44100 };
                (tick(i), rate, vec![0.1; (rate / 100) as usize])
            }),
        )
        .unwrap();
        buffer.set_position(0);
        let frames = hound::WavReader::new(buffer).unwrap().duration() as u64;
        assert!(
            frames.abs_diff(tick(12000)) < 36 * 48,
            "{ppm} ppm: {frames}"
        );
    }
}

#[test]
fn close_excludes_late_audio_and_only_pads_started_tracks() {
    for active in [true, false] {
        let mut out = std::io::Cursor::new(Vec::new());
        let wav = WavWriter::new(
            &mut out,
            WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        let mut blocks = vec![];
        if active {
            blocks.push((2, RATE, vec![0.5; 2]));
        }
        blocks.push((6, RATE, vec![-1.; 2]));
        write_until(wav, blocks, &AtomicU64::new(4)).unwrap();
        out.set_position(0);
        let samples = hound::WavReader::new(out)
            .unwrap()
            .into_samples::<i16>()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        if active {
            assert_eq!(samples, [16383, 16383, 0, 0]);
        } else {
            assert!(samples.is_empty());
        }
    }
}

#[test]
#[ignore = "two hours per clock direction, run with cargo test --release"]
fn two_hour_device_clock_and_rate_switches() {
    use std::io::{self, Seek, SeekFrom, Write};
    // Count bytes without retaining the audio or normalizing both tracks at stop.
    struct Counter(u64, u64);
    impl Write for Counter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 += bytes.len() as u64;
            self.1 = self.1.max(self.0);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl Seek for Counter {
        fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
            self.0 = match pos {
                SeekFrom::Start(n) => n,
                SeekFrom::Current(n) => self.0.checked_add_signed(n).unwrap(),
                SeekFrom::End(_) => unreachable!(),
            };
            Ok(self.0)
        }
    }
    for ppm in [-400i64, 400] {
        let mut sink = Counter(0, 0);
        let spec = WavSpec {
            channels: 1,
            sample_rate: RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let wav = WavWriter::new(&mut sink, spec).unwrap();
        let tick = |i: i64| (i * 480 * (1_000_000 - ppm) / 1_000_000) as u64;
        let blocks = (1..=720000).map(|i| {
            let rate = [16000, 44100, 48000][((i - 1) / 60000 % 3) as usize];
            (tick(i), rate, vec![0.1; (rate / 100) as usize])
        });
        write(wav, blocks).unwrap();
        let frames = (sink.1 - 44) / 2;
        let error = frames.abs_diff(tick(720000));
        eprintln!("{ppm} ppm, end offset {error} frames");
        assert!(error < 36 * 48);
    }
}
