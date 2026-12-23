//! Stopping work from another thread: a flag, and what to close at once
//! (a connection, a program).
use crate::error::{Error, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct Cancel(Arc<Inner>);

#[derive(Default)]
struct Inner {
    stopped: AtomicBool,
    hooks: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
}

pub fn canceled() -> Error {
    Error::coded("CANCELED", "Save operation canceled.")
}

impl Cancel {
    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::SeqCst);
        let hooks = std::mem::take(&mut *self.0.hooks.lock().unwrap());
        for hook in hooks {
            hook();
        }
    }

    pub fn stopped(&self) -> bool {
        self.0.stopped.load(Ordering::SeqCst)
    }

    pub fn check(&self) -> Result<()> {
        if self.stopped() { Err(canceled()) } else { Ok(()) }
    }

    /// Runs when `stop` is called, or now if it already was.
    pub fn on_stop(&self, hook: impl FnOnce() + Send + 'static) {
        self.0.hooks.lock().unwrap().push(Box::new(hook));
        if self.stopped() {
            self.stop();
        }
    }

    /// Sleeps, and wakes up early when stopped.
    pub fn sleep(&self, time: Duration) {
        let end = Instant::now() + time;
        while !self.stopped() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            std::thread::sleep(left.min(Duration::from_millis(100)));
        }
    }

    /// Runs a request that cannot be interrupted, and stops waiting for it
    /// when canceled (it then ends on its own).
    pub fn wait<T: Send + 'static>(&self, work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
        self.check()?;
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || { let _ = send.send(work()); });
        loop {
            match receive.recv_timeout(Duration::from_millis(100)) {
                Ok(result) => return result,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => self.check()?,
                Err(_) => return Err(Error::new("The operation stopped unexpectedly.")),
            }
        }
    }
}
