use std::sync::{Arc, Mutex, PoisonError, Weak};

use crate::solid::body::Leaf;
use crate::solid::curve::Curve;
use crate::solid::shape::Hull;
use crate::solid::vector::Pose;

#[derive(Debug)]
struct Met {
    other: Weak<Hull>,
    poses: [Pose; 2],
    found: Vec<Curve>,
}

#[derive(Debug, Default)]
pub(crate) struct Past(Mutex<Vec<Met>>);

impl PartialEq for Past {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Past {
    pub(crate) fn recall(
        &self,
        a: &Leaf,
        b: &Leaf,
        trace: impl Fn(&Leaf, &Leaf) -> Vec<Curve>,
    ) -> Vec<Curve> {
        let poses = [a.pose, b.pose];
        let same = |met: &&Met| {
            met.poses == poses
                && met
                    .other
                    .upgrade()
                    .is_some_and(|live| Arc::ptr_eq(&live, &b.hull))
        };
        let known = {
            let held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            held.iter().find(same).map(|met| met.found.clone())
        };
        if let Some(known) = known {
            return known;
        }
        let found = trace(a, b);
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if held.len() >= 64 {
            held.retain(|met| met.other.strong_count() > 0);
            if held.len() >= 64 {
                held.drain(..32);
            }
        }
        held.push(Met {
            other: Arc::downgrade(&b.hull),
            poses,
            found: found.clone(),
        });
        found
    }
}
