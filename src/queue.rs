//! Hands out work to threads. Work on the same file should go to the same
//! thread, which still has the neighbouring version of that file.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

pub struct Queue<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

struct State<T> {
    /// Work that has a favourite thread.
    own: Vec<VecDeque<T>>,
    /// Work for anyone.
    shared: VecDeque<T>,
    closed: bool,
}

/// Limits the memory for work that nobody has started.
const FULL: usize = 256;

impl<T> Queue<T> {
    pub fn new(threads: usize) -> Self {
        let own = (0..threads).map(|_| VecDeque::new()).collect();
        let state = State { own, shared: VecDeque::new(), closed: false };
        Self { state: Mutex::new(state), changed: Condvar::new() }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits while there is already enough to do.
    pub fn push(&self, job: T) {
        let full = |state: &mut State<T>| state.shared.len() >= FULL && !state.closed;
        let state = self.changed.wait_while(self.lock(), full);
        state.unwrap_or_else(PoisonError::into_inner).shared.push_back(job);
        self.changed.notify_all();
    }

    pub fn push_to(&self, thread: usize, job: T) {
        self.lock().own[thread].push_back(job);
        self.changed.notify_all();
    }

    /// No more work will come, or nobody needs the results any more.
    pub fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }

    /// Own work first, then shared work, then help the busiest thread. Waits for
    /// new work until the queue is closed.
    pub fn pop(&self, thread: usize) -> Option<T> {
        let mut state = self.lock();
        loop {
            if state.closed {
                return None;
            }
            let job = state.own[thread].pop_front().or_else(|| state.shared.pop_front());
            let job = job.or_else(|| state.own.iter_mut().max_by_key(|own| own.len())?.pop_back());
            if job.is_some() {
                drop(state);
                self.changed.notify_all();
                return job;
            }
            state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }
}
