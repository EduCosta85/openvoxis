use std::{
    collections::HashMap,
    io::Read,
    process::{Child, Output},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock, Mutex,
    },
    time::{Duration, Instant},
};

static PENDING: LazyLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = LazyLock::new(Mutex::default);
static CLOSING: AtomicBool = AtomicBool::new(false);

pub fn begin_shutdown() {
    if let Ok(pending) = PENDING.lock() {
        CLOSING.store(true, Ordering::Release);
        for flag in pending.values() {
            flag.store(true, Ordering::Release)
        }
    }
}

pub fn wait_for_shutdown() {
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until && PENDING.lock().is_ok_and(|jobs| !jobs.is_empty()) {
        std::thread::sleep(Duration::from_millis(25));
    }
}

pub struct Job {
    key: String,
    cancelled: Arc<AtomicBool>,
    start: Instant,
}
impl Job {
    pub fn register(key: Option<&str>) -> Result<Self, String> {
        let key = key
            .map(str::to_owned)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let cancelled = Arc::new(AtomicBool::new(false));
        let mut pending = PENDING.lock().map_err(|_| "Worker unavailable")?;
        if CLOSING.load(Ordering::Acquire) {
            return Err("Application closing".into());
        }
        if pending.contains_key(&key) {
            return Err("Duplicate request".into());
        }
        pending.insert(key.clone(), cancelled.clone());
        Ok(Self {
            key,
            cancelled,
            start: Instant::now(),
        })
    }
    pub fn check(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        if self.start.elapsed() > Duration::from_secs(300) {
            return Err("Assistant timeout".into());
        }
        Ok(())
    }
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
    pub fn run(
        &self,
        command: &mut std::process::Command,
        role: &'static str,
    ) -> Result<Output, String> {
        use std::process::Stdio;
        if self.cancelled() {
            return Err("Cancelled".into());
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let _group = guard(&mut child)?;
        let stderr = drain(child.stderr.take().unwrap());
        self.collect(child, stderr, role)
    }
    pub fn conversion(&self, mut child: Child) -> Result<Output, String> {
        let _group = guard(&mut child)?;
        let stderr = drain(child.stderr.take().unwrap());
        self.collect(child, stderr, "import")
    }
    pub fn wait(
        &self,
        mut child: Child,
        updates: tauri::ipc::Channel<serde_json::Value>,
        role: &'static str,
    ) -> Result<Output, String> {
        let pipe = child.stderr.take().unwrap();
        let stderr = std::thread::spawn(move || {
            progress_lines(pipe, |value| {
                let _ = updates.send(value);
            })
        });
        self.collect(child, stderr, role)
    }
    fn collect(
        &self,
        mut child: Child,
        stderr: std::thread::JoinHandle<Result<Vec<u8>, String>>,
        role: &'static str,
    ) -> Result<Output, String> {
        let _role = ProcessRole::register(child.id(), role);
        // Drain both pipes while keeping ownership of the process for cancellation.
        let stdout = drain(child.stdout.take().unwrap());

        let result = loop {
            if self.cancelled.load(Ordering::Relaxed) {
                break Err("Cancelled".to_string());
            }
            if role == "assistant" {
                if let Err(e) = self.check() {
                    break Err(e);
                }
            }
            match child.try_wait() {
                Ok(None) => std::thread::sleep(Duration::from_millis(75)),
                Ok(Some(status)) => break Ok(status),
                Err(e) => break Err(e.to_string()),
            }
        };
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let status = result?;
        Ok(Output {
            status,
            stdout: stdout.join().map_err(|_| "Output reader stopped")??,
            stderr: stderr.join().map_err(|_| "Error reader stopped")??,
        })
    }
}

fn drain(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<Result<Vec<u8>, String>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        Ok(bytes)
    })
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Ok(mut pending) = PENDING.lock() {
            pending.remove(&self.key);
        }
    }
}

#[tauri::command]
pub fn cancel_assistant(key: String) {
    if let Ok(pending) = PENDING.lock() {
        if let Some(job) = pending.get(&key) {
            job.store(true, Ordering::Relaxed);
        }
    }
}

#[test]
fn cancel_is_scoped_and_request_ids_are_released() {
    let first = Job::register(Some("a")).unwrap();
    let second = Job::register(Some("b")).unwrap();
    assert!(Job::register(Some("a")).is_err());
    cancel_assistant("a".into());
    assert!(first.check().is_err());
    assert!(second.check().is_ok());
    drop(first);
    assert!(Job::register(Some("a")).is_ok());
}

#[test]
fn worker_output_and_termination() {
    let spawn = || {
        std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let job = Job::register(None).unwrap();
    let result = job
        .wait(spawn(), tauri::ipc::Channel::new(|_| Ok(())), "assistant")
        .unwrap();
    assert!(result.status.success() && !result.stdout.is_empty());
    cancel_assistant(job.key.clone());
    assert_eq!(
        job.wait(spawn(), tauri::ipc::Channel::new(|_| Ok(())), "assistant")
            .unwrap_err(),
        "Cancelled"
    );
    assert_eq!(job.conversion(spawn()).unwrap_err(), "Cancelled");
    let mut timed = Job::register(None).unwrap();
    timed.start -= Duration::from_secs(301);
    assert!(timed.conversion(spawn()).unwrap().status.success());
    assert_eq!(
        timed
            .wait(spawn(), tauri::ipc::Channel::new(|_| Ok(())), "assistant")
            .unwrap_err(),
        "Assistant timeout"
    );
}

static TRANSCRIBING: AtomicBool = AtomicBool::new(false);
pub struct Transcription;
impl Transcription {
    pub fn acquire() -> Result<Self, String> {
        TRANSCRIBING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self)
            .map_err(|_| "Transcription already in progress".into())
    }
}
impl Drop for Transcription {
    fn drop(&mut self) {
        TRANSCRIBING.store(false, Ordering::Release)
    }
}

#[test]
fn one_final_worker_at_a_time() {
    let first = Transcription::acquire().unwrap();
    assert!(Transcription::acquire().is_err());
    drop(first);
    assert!(Transcription::acquire().is_ok());
}

fn progress_lines(
    pipe: impl Read,
    mut send: impl FnMut(serde_json::Value),
) -> Result<Vec<u8>, String> {
    use std::io::BufRead;
    let mut last = vec![];
    for raw in std::io::BufReader::new(pipe).split(b'\n') {
        let line = raw.map_err(|e| e.to_string())?;
        if let Some(value) = line
            .strip_prefix(b"OV_PROGRESS ")
            .and_then(|v| serde_json::from_slice::<serde_json::Value>(v).ok())
        {
            if matches!(
                value["stage"].as_str(),
                Some(
                    "models"
                        | "language"
                        | "decode"
                        | "voices"
                        | "merge"
                        | "lookup"
                        | "sources"
                        | "answer"
                        | "review"
                )
            ) {
                send(value);
                continue;
            }
        }
        if !line.is_empty() {
            last = line;
        }
    }
    Ok(last)
}
#[test]
fn speech_events_are_separate_from_errors() {
    let mut events = vec![];
    let err = progress_lines(
        &b"OV_PROGRESS {\"stage\":\"answer\",\"position\":2}\nwarning\nOV_PROGRESS {\"stage\":\"decode\"}\nfailed\n"[..],
        |v| events.push(v),
    )
    .unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["position"], 2);
    assert_eq!(err, b"failed");
}

static ROLES: LazyLock<Mutex<HashMap<u32, &'static str>>> = LazyLock::new(Mutex::default);
struct ProcessRole(u32);
impl ProcessRole {
    fn register(pid: u32, role: &'static str) -> Self {
        if let Ok(mut db) = ROLES.lock() {
            db.insert(pid, role);
        }
        Self(pid)
    }
}
impl Drop for ProcessRole {
    fn drop(&mut self) {
        if let Ok(mut db) = ROLES.lock() {
            db.remove(&self.0);
        }
    }
}
pub fn role(pid: u32) -> &'static str {
    ROLES
        .lock()
        .ok()
        .and_then(|db| db.get(&pid).copied())
        .unwrap_or("other")
}
#[test]
fn temporary_roles_are_removed_on_exit() {
    let task = ProcessRole::register(u32::MAX, "final");
    assert_eq!(role(u32::MAX), "final");
    drop(task);
    assert_eq!(role(u32::MAX), "other");
}

#[test]
fn shutdown_reaps_active_jobs_and_refuses_new_work() {
    // Run in a separate process so shutdown cannot race unrelated test cases.
    if std::env::var_os("OV_TEST_EXIT").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "jobs::shutdown_reaps_active_jobs_and_refuses_new_work",
            ])
            .env("OV_TEST_EXIT", "parent")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    if std::env::var("OV_TEST_EXIT").unwrap() == "child" {
        std::thread::sleep(Duration::from_secs(15));
        return;
    }
    let job = Job::register(Some("shutdown-test")).unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "jobs::shutdown_reaps_active_jobs_and_refuses_new_work",
            ])
            .env("OV_TEST_EXIT", "child")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        sender.send(()).unwrap();
        job.conversion(child)
    });
    receiver.recv().unwrap();
    begin_shutdown();
    assert!(Job::register(None).is_err());
    wait_for_shutdown();
    assert!(PENDING.lock().unwrap().is_empty());
    assert_eq!(worker.join().unwrap().unwrap_err(), "Cancelled");
}

// A Windows virtual environment can launch a second python.exe. Retaining a
// job handle for the lifetime of each request keeps cancellation scoped to
// that worker and its descendants, including when the desktop process exits.
#[cfg(windows)]
pub type ProcessGroup = std::os::windows::io::OwnedHandle;
#[cfg(not(windows))]
pub type ProcessGroup = ();

#[cfg(not(windows))]
pub fn guard(_: &mut Child) -> Result<ProcessGroup, String> {
    Ok(())
}

#[cfg(windows)]
pub fn guard(child: &mut Child) -> Result<ProcessGroup, String> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::*;
    let create = || -> std::io::Result<OwnedHandle> {
        // SAFETY: null pointers select defaults. The handle is uniquely owned.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let job = unsafe { OwnedHandle::from_raw_handle(handle) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: both handles remain live through the calls, and the size
        // and class describe the initialized limits structure.
        unsafe {
            if SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            ) == 0
                || AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) == 0
            {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(job)
    };
    create().map_err(|error| {
        let _ = child.kill();
        let _ = child.wait();
        format!("Could not manage worker process: {error}")
    })
}
