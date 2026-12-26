//! A limit on the time a piece of work may take (step 60a). Work inside a
//! process cannot be killed from outside, so it looks at the clock itself:
//! [`under`] sets the limit of the current thread, [`look`] unwinds with
//! [`Stopped`] once the limit is over. Work without a limit pays for a look
//! with one read of a thread-local counter.
//!
//! Look only where unwinding is safe: never in code that a `LazyLock` may
//! run, such as the parsers (qed parses its own catalogues with them), since
//! a lock whose first use unwinds stays unusable.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// When work must stop: at an instant, or when it is told to.
#[derive(Debug, Clone, Default)]
pub struct Limit {
    until: Option<Instant>,
    stop: Arc<AtomicBool>,
}

impl Limit {
    /// The limit that ends after `time`, or only by [`Limit::stop`].
    pub fn of(time: Option<Duration>) -> Self {
        Self {
            until: time.and_then(|t| Instant::now().checked_add(t)),
            stop: Arc::default(),
        }
    }

    /// Stop the work under this limit, and under its clones, now.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_over(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.until.is_some_and(|u| Instant::now() >= u)
    }

    /// The time left, or `None` when no instant ends it.
    pub fn left(&self) -> Option<Duration> {
        self.until
            .map(|u| u.saturating_duration_since(Instant::now()))
    }
}

/// What [`look`] unwinds with. It is no panic: no panic hook runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;

/// How many looks share one reading of the clock.
const EVERY: u32 = 256;

thread_local! {
    static LIMIT: RefCell<Option<Limit>> = const { RefCell::new(None) };
    /// Looks left before the clock is read; 0 when there is no limit.
    static LOOKS: Cell<u32> = const { Cell::new(0) };
}

/// The limit this thread works under, to hand to a thread it starts.
pub fn current() -> Option<Limit> {
    LIMIT.with_borrow(Clone::clone)
}

/// Do `work` under `limit`; the limit before comes back after, also when
/// `work` unwinds.
pub fn under<T>(limit: Option<Limit>, work: impl FnOnce() -> T) -> T {
    struct Before(Option<Limit>, u32);
    impl Drop for Before {
        fn drop(&mut self) {
            LIMIT.set(self.0.take());
            LOOKS.set(self.1);
        }
    }
    let looks = if limit.is_some() { 1 } else { 0 };
    let _before = Before(LIMIT.replace(limit), LOOKS.replace(looks));
    work()
}

/// Unwind with [`Stopped`] if this thread's limit is over.
#[inline]
pub fn look() {
    match LOOKS.get() {
        0 => {}
        1 => {
            LOOKS.set(EVERY);
            if LIMIT.with_borrow(|l| l.as_ref().is_some_and(Limit::is_over)) {
                std::panic::resume_unwind(Box::new(Stopped));
            }
        }
        n => LOOKS.set(n - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    #[test]
    fn work_stops_at_its_limit_and_goes_on_without_one() {
        look();
        let limit = Limit::of(Some(Duration::ZERO));
        let e = catch_unwind(AssertUnwindSafe(|| under(Some(limit), look))).unwrap_err();
        assert!(e.is::<Stopped>());
        // The thread has no limit again.
        assert!(current().is_none());
        look();
    }

    #[test]
    fn a_limit_is_stopped_from_another_thread() {
        let limit = Limit::of(None);
        let other = limit.clone();
        let work = std::thread::spawn(move || {
            under(Some(other), || {
                loop {
                    look();
                }
            })
        });
        limit.stop();
        assert!(work.join().unwrap_err().is::<Stopped>());
    }
}
