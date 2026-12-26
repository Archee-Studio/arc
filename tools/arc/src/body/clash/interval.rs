#[cfg(test)]
use arc_solid::Box3;

#[cfg(test)]
#[derive(Clone, Copy)]
struct Interval {
    lo: f64,
    hi: f64,
}

#[cfg(test)]
impl Interval {
    fn separated(self, other: Self, allowed: f64) -> bool {
        other.lo > upper(self.hi, allowed) || self.lo > upper(other.hi, allowed)
    }
}

pub(super) fn upper(high: f64, allowed: f64) -> f64 {
    (high - allowed).next_up()
}

#[cfg(test)]
pub(super) fn candidate(a: &Box3, b: &Box3, allowed: f64) -> bool {
    [
        (a.low.x, a.high.x, b.low.x, b.high.x),
        (a.low.y, a.high.y, b.low.y, b.high.y),
        (a.low.z, a.high.z, b.low.z, b.high.z),
    ]
    .into_iter()
    .all(|(lo, hi, start, end)| {
        !Interval { lo, hi }.separated(Interval { lo: start, hi: end }, allowed)
    })
}

#[cfg(test)]
#[path = "interval.test.rs"]
mod tests;
