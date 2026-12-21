//! Cooperative cancellation handle and RAII drop guard for interruptible InnerTube playlist
//! and library pagination loops.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::client::YtmClient;

/// Cooperative cancellation handle for long-running paginated playlist/library operations.
pub struct CancelHandle {
    flag: Arc<AtomicBool>,
    pub(super) notify: Arc<tokio::sync::Notify>,
}

impl Default for CancelHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl CancelHandle {
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
            notify: Arc::new(tokio::sync::Notify::new()),
        }
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
        self.notify.notify_waiters();
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }

    pub async fn cancelled(&self) {
        let notified = self.notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if self.is_cancelled() {
            return;
        }
        notified.await;
    }
}

/// RAII drop guard unregistering cancellation keys when an async operation completes.
pub struct CancelGuard<'a> {
    pub(super) ytm: &'a YtmClient,
    pub(super) handle: Arc<CancelHandle>,
    pub(super) keys: Vec<String>,
}

impl Drop for CancelGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut map) = self.ytm.cancel_registry.lock() {
            for key in &self.keys {
                if map
                    .get(key)
                    .is_some_and(|current| Arc::ptr_eq(current, &self.handle))
                {
                    map.remove(key);
                }
            }
        }
    }
}
