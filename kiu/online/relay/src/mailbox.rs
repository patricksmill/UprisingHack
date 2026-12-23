//! What waits to be written to one member. Bounded, so the room never waits for
//! a member that stopped reading.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// what a frame costs on top of its bytes, so tiny ones can't pile up for free
const OVERHEAD: usize = 64;
/// how much the writer takes at a time
const BATCH: usize = 64 * 1024;

pub struct Mailbox {
    most: usize,
    waiting: Mutex<Waiting>,
    changed: Condvar,
}

#[derive(Default)]
struct Waiting {
    frames: VecDeque<Arc<[u8]>>,
    cost: usize,
    closed: bool,
}

impl Mailbox {
    pub fn new(most: usize) -> Mailbox {
        Mailbox {
            most,
            waiting: Mutex::default(),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues a frame without waiting. `false` when it doesn't fit.
    #[must_use]
    pub fn push(&self, frame: &Arc<[u8]>) -> bool {
        let mut waiting = self.lock();
        let cost = frame.len() + OVERHEAD;
        if waiting.closed || waiting.cost + cost > self.most {
            return false;
        }
        waiting.cost += cost;
        waiting.frames.push_back(frame.clone());
        self.changed.notify_one();
        true
    }

    /// Waits for something to write and puts it in `batch`. `false` once closed.
    pub fn take(&self, batch: &mut Vec<u8>) -> bool {
        batch.clear();
        let mut waiting = self
            .changed
            .wait_while(self.lock(), |waiting| {
                waiting.frames.is_empty() && !waiting.closed
            })
            .unwrap_or_else(PoisonError::into_inner);
        if waiting.closed {
            return false;
        }
        while batch.len() < BATCH {
            let Some(frame) = waiting.frames.pop_front() else {
                break;
            };
            waiting.cost -= frame.len() + OVERHEAD;
            batch.extend_from_slice(&frame);
        }
        true
    }

    /// Drops what's waiting and lets the writer go.
    pub fn close(&self) {
        let mut waiting = self.lock();
        waiting.closed = true;
        waiting.frames.clear();
        self.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_a_bounded_amount_in_order() {
        let mailbox = Mailbox::new(2 * (OVERHEAD + 3));
        let frame = |byte: u8| Arc::<[u8]>::from([byte; 3]);
        assert!(mailbox.push(&frame(1)));
        assert!(mailbox.push(&frame(2)));
        assert!(!mailbox.push(&frame(3)));
        let mut batch = Vec::new();
        assert!(mailbox.take(&mut batch));
        assert_eq!(batch, [1, 1, 1, 2, 2, 2]);
        assert!(mailbox.push(&frame(4)));
        mailbox.close();
        assert!(!mailbox.push(&frame(5)));
        assert!(!mailbox.take(&mut batch));
    }
}
