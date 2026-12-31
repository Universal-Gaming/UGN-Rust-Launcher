//! Private process handles for preparation cancellation. Handles never prove ownership.
use horizon_prepare::CancellationToken;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum JobError {
    Unavailable,
    Closed,
    Running,
}

#[derive(Default)]
struct State {
    running: bool,
    closed: bool,
}

pub(crate) struct Job {
    token: CancellationToken,
    state: Mutex<State>,
    finished: Condvar,
}

impl Job {
    fn new() -> Self {
        Self {
            token: CancellationToken::new(),
            state: Mutex::new(State::default()),
            finished: Condvar::new(),
        }
    }

    pub(crate) fn begin(self: &Arc<Self>) -> Result<RunningJob, JobError> {
        let mut state = self.state.lock().map_err(|_| JobError::Unavailable)?;
        if state.closed || self.token.is_cancelled() {
            return Err(JobError::Closed);
        }
        if state.running {
            return Err(JobError::Running);
        }
        state.running = true;
        Ok(RunningJob { job: self.clone() })
    }

    fn cancel(&self) {
        self.token.cancel();
    }

    fn close(&self) -> Result<(), JobError> {
        self.cancel();
        let mut state = self.state.lock().map_err(|_| JobError::Unavailable)?;
        state.closed = true;
        while state.running {
            state = self
                .finished
                .wait(state)
                .map_err(|_| JobError::Unavailable)?;
        }
        Ok(())
    }
}

/// This scope must enclose synchronous preparation: its Java children are reaped
/// by horizon-prepare before the running scope ends, including on Rust unwind.
pub(crate) struct RunningJob {
    job: Arc<Job>,
}

impl RunningJob {
    pub(crate) fn token(&self) -> CancellationToken {
        self.job.token.clone()
    }
}

impl Drop for RunningJob {
    fn drop(&mut self) {
        let mut state = self
            .job
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.running = false;
        self.job.finished.notify_all();
    }
}

pub(crate) struct Jobs {
    next: AtomicU64,
    entries: Mutex<HashMap<u64, Arc<Job>>>,
}

impl Default for Jobs {
    fn default() -> Self {
        Self {
            next: AtomicU64::new(1),
            entries: Mutex::new(HashMap::new()),
        }
    }
}

impl Jobs {
    pub(crate) fn create(&self) -> Result<u64, JobError> {
        let id = self
            .next
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                (value < i64::MAX as u64).then_some(value + 1)
            })
            .map_err(|_| JobError::Unavailable)?;
        let mut entries = self.entries.lock().map_err(|_| JobError::Unavailable)?;
        match entries.entry(id) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(Arc::new(Job::new()));
            }
            std::collections::hash_map::Entry::Occupied(_) => return Err(JobError::Unavailable),
        }
        Ok(id)
    }

    pub(crate) fn get(&self, id: u64) -> Result<Arc<Job>, JobError> {
        self.entries
            .lock()
            .map_err(|_| JobError::Unavailable)?
            .get(&id)
            .cloned()
            .ok_or(JobError::Closed)
    }

    pub(crate) fn cancel(&self, id: u64) -> Result<(), JobError> {
        self.get(id)?.cancel();
        Ok(())
    }

    pub(crate) fn close(&self, id: u64) -> Result<(), JobError> {
        let job = self.get(id)?;
        job.close()?;
        // A failed close retains its exact entry so Java's unusable controller
        // can retry scoped cleanup; a successful close never recycles its ID.
        let mut entries = self.entries.lock().map_err(|_| JobError::Unavailable)?;
        if entries
            .get(&id)
            .is_some_and(|current| Arc::ptr_eq(current, &job))
        {
            entries.remove(&id);
        }
        Ok(())
    }
}

#[cfg(target_os = "android")]
pub(crate) static JNI_JOBS: std::sync::LazyLock<Jobs> = std::sync::LazyLock::new(Jobs::default);

/// Allocation/cancellation are process-local control, never an authorization or
/// permission to fetch. The preparation entry must separately validate runtime
/// evidence and obtain fresh online ownership before metadata/CDN work.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ugnstudios_worlds_NativePreparation_nativeCreate(
    _: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
) -> jni::sys::jlong {
    std::panic::catch_unwind(|| JNI_JOBS.create().ok().map(|id| id as i64).unwrap_or(0))
        .unwrap_or(0)
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ugnstudios_worlds_NativePreparation_nativeCancel(
    _: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
    handle: jni::sys::jlong,
) -> jni::sys::jboolean {
    let accepted =
        std::panic::catch_unwind(|| handle > 0 && JNI_JOBS.cancel(handle as u64).is_ok())
            .unwrap_or(false);
    if accepted {
        jni::sys::JNI_TRUE
    } else {
        jni::sys::JNI_FALSE
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ugnstudios_worlds_NativePreparation_nativeClose(
    _: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
    handle: jni::sys::jlong,
) -> jni::sys::jboolean {
    let closed = std::panic::catch_unwind(|| handle > 0 && JNI_JOBS.close(handle as u64).is_ok())
        .unwrap_or(false);
    if closed {
        jni::sys::JNI_TRUE
    } else {
        jni::sys::JNI_FALSE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn close_waits_for_its_running_scope_without_canceling_another_job() {
        let jobs = Jobs::default();
        let first = jobs.create().unwrap();
        let second = jobs.create().unwrap();
        let job = jobs.get(first).unwrap();
        let running = job.begin().unwrap();
        let peer = jobs.get(second).unwrap().begin().unwrap();
        std::thread::scope(|scope| {
            let (send, receive) = mpsc::sync_channel(1);
            let registry = &jobs;
            let close = scope.spawn(move || {
                let _ = send.send(registry.close(first));
            });
            let deadline = Instant::now() + Duration::from_secs(5);
            while !job.state.lock().unwrap().closed {
                assert!(
                    Instant::now() < deadline,
                    "Close never reached the owned running scope"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(running.token().is_cancelled());
            assert!(!peer.token().is_cancelled());
            assert!(matches!(receive.try_recv(), Err(mpsc::TryRecvError::Empty)));
            assert!(matches!(job.begin(), Err(JobError::Closed)));
            drop(running);
            receive
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap();
            close.join().unwrap();
        });
        assert!(matches!(jobs.get(first), Err(JobError::Closed)));
        assert!(!peer.token().is_cancelled());
        drop(peer);
        jobs.close(second).unwrap();
    }

    #[test]
    fn stale_handles_cannot_cancel_replacements_and_exhaustion_refuses() {
        let jobs = Jobs::default();
        let old = jobs.create().unwrap();
        jobs.close(old).unwrap();
        let replacement = jobs.create().unwrap();
        let active = jobs.get(replacement).unwrap().begin().unwrap();
        assert_ne!(old, replacement);
        assert_eq!(jobs.cancel(old), Err(JobError::Closed));
        assert!(!active.token().is_cancelled());
        jobs.next.store(i64::MAX as u64, Ordering::Relaxed);
        assert_eq!(jobs.create(), Err(JobError::Unavailable));
        drop(active);
        jobs.close(replacement).unwrap();
    }
}
