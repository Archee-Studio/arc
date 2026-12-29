use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};

pub(crate) const TOTAL_SEATS: usize = 4;
pub(crate) const MAX_SLOW_SEATS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lane {
    Fast,
    Slow,
}

#[derive(Debug)]
struct QueueState {
    busy: usize,
    next_ticket: u64,
    fast_waiters: VecDeque<u64>,
    slow_waiters: VecDeque<u64>,
}

#[derive(Debug)]
pub(crate) struct PriorityQueue {
    total_seats: usize,
    max_slow_seats: usize,
    state: Mutex<QueueState>,
    wake: Condvar,
}

impl Default for PriorityQueue {
    fn default() -> Self {
        Self::new(TOTAL_SEATS, MAX_SLOW_SEATS)
    }
}

impl PriorityQueue {
    pub(crate) fn new(total_seats: usize, max_slow_seats: usize) -> Self {
        let total = total_seats.max(1);
        let slow = max_slow_seats.min(total);
        Self {
            total_seats: total,
            max_slow_seats: slow,
            state: Mutex::new(QueueState {
                busy: 0,
                next_ticket: 1,
                fast_waiters: VecDeque::new(),
                slow_waiters: VecDeque::new(),
            }),
            wake: Condvar::new(),
        }
    }

    pub(crate) fn acquire(&self, lane: Lane) -> SeatGuard<'_> {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let ticket = guard.next_ticket;
        guard.next_ticket = guard.next_ticket.wrapping_add(1);
        match lane {
            Lane::Fast => guard.fast_waiters.push_back(ticket),
            Lane::Slow => guard.slow_waiters.push_back(ticket),
        }
        loop {
            let ready = match lane {
                Lane::Fast => {
                    guard.fast_waiters.front() == Some(&ticket) && guard.busy < self.total_seats
                }
                Lane::Slow => {
                    guard.fast_waiters.is_empty()
                        && guard.slow_waiters.front() == Some(&ticket)
                        && guard.busy < self.max_slow_seats
                }
            };
            if ready {
                match lane {
                    Lane::Fast => {
                        let _ = guard.fast_waiters.pop_front();
                    }
                    Lane::Slow => {
                        let _ = guard.slow_waiters.pop_front();
                    }
                }
                guard.busy = guard.busy.saturating_add(1);
                return SeatGuard { queue: self };
            }
            guard = self
                .wake
                .wait(guard)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    fn release(&self) {
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.busy = guard.busy.saturating_sub(1);
        self.wake.notify_all();
    }
}

#[derive(Debug)]
pub(crate) struct SeatGuard<'a> {
    queue: &'a PriorityQueue,
}

impl Drop for SeatGuard<'_> {
    fn drop(&mut self) {
        self.queue.release();
    }
}
