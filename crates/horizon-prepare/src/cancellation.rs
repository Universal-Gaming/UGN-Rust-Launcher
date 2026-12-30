//! One preparation's stop request. This never authorizes accounts or downloads.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A one-way cancellation request shared by a preparation and its caller.
/// Use a fresh token for each new operation; clones refer to the same request.
#[derive(Clone, Default)]
pub struct CancellationToken(Arc<Request>);

#[derive(Default)]
struct Request {
    canceled: AtomicBool,
    #[cfg(test)]
    lease_wait: std::sync::Mutex<Option<std::sync::mpsc::SyncSender<()>>>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.canceled.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.canceled.load(Ordering::Acquire)
    }

    // Scheduling coordination only: the behavioral test still requires a live
    // active child, canceled wait result, no waiter spawn, and an untouched peer.
    #[cfg(test)]
    pub(crate) fn observe_lease_wait(&self, send: std::sync::mpsc::SyncSender<()>) {
        *self.0.lease_wait.lock().unwrap() = Some(send);
    }

    #[cfg(test)]
    pub(crate) fn observed_contention(&self) {
        if let Some(send) = self.0.lease_wait.lock().unwrap().as_ref() {
            let _ = send.try_send(());
        }
    }
}

pub(crate) fn check(token: Option<&CancellationToken>) -> Result<(), String> {
    if token.is_some_and(CancellationToken::is_cancelled) {
        Err("Resource preparation was canceled".into())
    } else {
        Ok(())
    }
}
