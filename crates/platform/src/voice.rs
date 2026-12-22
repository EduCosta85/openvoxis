use super::*;
use std::ffi::c_void;
use std::sync::{
    mpsc::{Receiver, SyncSender},
    Weak,
};

struct Callback {
    start: Instant,
    sender: SyncSender<Block>,
    muted: Arc<AtomicBool>,
    peak: Arc<AtomicU32>,
    glitch: Arc<AtomicBool>,
    error: SyncSender<String>,
}
struct Session {
    handle: usize,
    _state: Arc<Callback>,
}
extern "C" {
    fn ov_voice_start(
        context: *mut c_void,
        receiver: extern "C" fn(*mut c_void, *const f32, u32, u32),
        release: extern "C" fn(*mut c_void),
    ) -> *mut c_void;
    fn ov_mix_start(
        context: *mut c_void,
        receiver: extern "C" fn(*mut c_void, *const f32, u32, u32),
        release: extern "C" fn(*mut c_void),
    ) -> *mut c_void;
    fn ov_voice_stop(handle: *mut c_void);
}
impl Drop for Session {
    fn drop(&mut self) {
        // Exactly one retained native session is transferred back to ARC.
        unsafe { ov_voice_stop(self.handle as *mut c_void) }
    }
}

extern "C" fn release(pointer: *mut c_void) {
    // ARC releases this weak reference after the final tap or observer callback.
    unsafe { drop(Box::<Weak<Callback>>::from_raw(pointer.cast())) }
}
extern "C" fn receive(pointer: *mut c_void, pcm: *const f32, len: u32, rate: u32) {
    // The bridge keeps the weak slot alive for this call. A late callback
    // after shutdown must not retain the audio writer.
    let weak = unsafe { &*pointer.cast::<Weak<Callback>>() };
    let Some(state) = weak.upgrade() else { return };
    if pcm.is_null() || rate == 0 || len > 1_048_576 {
        let _ = state.error.try_send("Audio configuration changed".into());
        return;
    }
    let at = (state.start.elapsed().as_secs_f64() * RATE as f64) as u64;
    let samples = if state.muted.load(Ordering::Relaxed) {
        vec![0.; len as usize]
    } else {
        // Float channel data is valid until the native tap returns.
        unsafe { std::slice::from_raw_parts(pcm, len as usize) }.to_vec()
    };
    let peak = samples.iter().fold(0f32, |v, x| v.max(x.abs()));
    state
        .peak
        .fetch_max((peak * 100.) as u32, Ordering::Relaxed);
    if state.sender.try_send((at, rate, samples)).is_err() {
        state.glitch.store(true, Ordering::Relaxed);
    }
}
pub(super) fn open(
    mix: bool,
    start: Instant,
    sender: SyncSender<Block>,
    muted: Arc<AtomicBool>,
    peak: Arc<AtomicU32>,
    glitch: Arc<AtomicBool>,
) -> Result<(Box<dyn Send>, Receiver<String>)> {
    let (error, errors) = sync_channel(1);
    let state = Arc::new(Callback {
        start,
        sender,
        muted,
        peak,
        glitch,
        error,
    });
    let context = Box::into_raw(Box::new(Arc::downgrade(&state))).cast::<c_void>();
    // The bridge owns context on both success and failure.
    let start_session = if mix { ov_mix_start } else { ov_voice_start };
    let handle = unsafe { start_session(context, receive, release) };
    if handle.is_null() {
        return Err(if mix {
            "macOS system audio tap unavailable"
        } else {
            "macOS voice processing unavailable"
        }
        .into());
    }
    Ok((
        Box::new(Session {
            handle: handle as usize,
            _state: state,
        }),
        errors,
    ))
}

#[test]
fn tap_handles_mute_reconfiguration_and_late_audio() {
    let (sender, receiver) = sync_channel(3);
    let (error, errors) = sync_channel(1);
    let state = Arc::new(Callback {
        start: Instant::now(),
        sender,
        muted: Arc::new(AtomicBool::new(false)),
        glitch: Arc::new(AtomicBool::new(false)),
        peak: Arc::new(AtomicU32::new(0)),
        error,
    });
    let ptr = Box::into_raw(Box::new(Arc::downgrade(&state))).cast::<c_void>();
    let data = [0.75f32, -0.5];
    receive(ptr, data.as_ptr(), 2, 16000);
    let (_, rate, samples) = receiver.recv().unwrap();
    assert_eq!((rate, samples), (16000, data.to_vec()));
    assert_eq!(state.peak.load(Ordering::Relaxed), 75);
    state.muted.store(true, Ordering::Relaxed);
    receive(ptr, data.as_ptr(), 2, 48000);
    assert_eq!(receiver.recv().unwrap().2, vec![0., 0.]);
    for _ in 0..4 {
        receive(ptr, data.as_ptr(), 2, 48000);
    }
    assert!(state.glitch.load(Ordering::Relaxed));
    assert!(errors.try_recv().is_err());
    assert_eq!(receiver.try_iter().count(), 3);
    receive(ptr, std::ptr::null(), 0, 0);
    assert!(errors.try_recv().is_ok());
    drop(state);
    receive(ptr, data.as_ptr(), 2, 48000);
    assert!(receiver.recv().is_err());
    release(ptr);
}
