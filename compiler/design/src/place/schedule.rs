use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::{Link, Placed};

#[derive(Default)]
pub(super) struct Schedule {
    waiting: Vec<Vec<usize>>,
    needed: Vec<usize>,
    ready: BinaryHeap<Reverse<usize>>,
}

impl Schedule {
    pub(super) fn new(placed: &Placed, links: &[Link]) -> Self {
        if placed.stands.is_empty() && links.is_empty() {
            return Self::default();
        }
        let mut jobs =
            Self::with_capacity(placed.children.len(), placed.stands.len() + links.len());
        for stand in &placed.stands {
            let bases = stand.hosts.iter().chain(&stand.from);
            jobs.add(
                bases.map(|base| base.spot.child),
                stand.hosts.len() + stand.from.len(),
            );
        }
        for link in links {
            jobs.add([link.host, link.mover], 1);
        }
        for (index, child) in placed.children.iter().enumerate() {
            if !child.poses.is_empty() {
                jobs.placed(index);
            }
        }
        jobs
    }

    fn with_capacity(children: usize, jobs: usize) -> Self {
        Self {
            waiting: vec![Vec::new(); children],
            needed: Vec::with_capacity(jobs),
            ready: BinaryHeap::new(),
        }
    }

    fn add(&mut self, children: impl IntoIterator<Item = usize>, needed: usize) {
        let job = self.needed.len();
        self.needed.push(needed);
        if needed == 0 {
            self.ready.push(Reverse(job));
        }
        for child in children {
            if let Some(list) = self.waiting.get_mut(child) {
                list.push(job);
            }
        }
    }

    pub(super) fn placed(&mut self, child: usize) {
        let Some(list) = self.waiting.get_mut(child) else {
            return;
        };
        for job in list.drain(..) {
            if let Some(left) = self.needed.get_mut(job)
                && *left > 0
            {
                *left -= 1;
                if *left == 0 {
                    self.ready.push(Reverse(job));
                }
            }
        }
    }

    pub(super) fn next(&mut self) -> Option<usize> {
        self.ready.pop().map(|Reverse(job)| job)
    }
}

#[cfg(test)]
#[path = "schedule.test.rs"]
mod tests;
