use arc_kernel::solid::{Pose, V3};

use crate::project::part::thread::{SAME, Thread};
use crate::project::part::thread::draw::{Camera, P2, Path2, Plane};
use crate::project::view::sight::Seen;

const NEAR: f64 = 0.02;

struct Bore {
    at: P2,
    way: P2,
    long: f64,
    from: f64,
    to: f64,
}

impl Bore {
    fn new(thread: &Thread, pose: &Pose, camera: &Camera, plane: Plane) -> Option<Self> {
        let side = pose.x.dot(camera.toward).abs() < SAME;
        let level = plane.toward.dot(pose.at - plane.at).abs() < SAME;
        let (at, end) = (camera.flat(pose.at), camera.flat(pose.apply(V3::X * thread.whole)));
        (side && level && thread.minor - thread.core > SAME).then(|| Self {
            at,
            way: at.way(end),
            long: at.to(end),
            from: thread.minor,
            to: thread.core,
        })
    }

    fn moved(&self, p: P2) -> P2 {
        let off = P2::new(p.x - self.at.x, p.y - self.at.y);
        let (along, aside) = (off.dot(self.way), off.dot(self.way.left()));
        let on = (aside.abs() - self.from).abs() < NEAR && (-SAME..self.long + SAME).contains(&along);
        if on { p.along(self.way.left(), aside.signum() * (self.to - self.from)) } else { p }
    }

    fn shift(&self, path: &mut Path2) {
        if let Path2::Line(a, b) = path {
            (*a, *b) = (self.moved(*a), self.moved(*b));
        }
    }
}

pub(crate) fn narrowed(threads: &[Thread], camera: &Camera, plane: Plane, seen: &mut Seen) {
    let holes = threads.iter().filter(|thread| thread.hole);
    let bores = holes.flat_map(|thread| thread.poses.iter().filter_map(|pose| Bore::new(thread, pose, camera, plane)));
    for bore in bores {
        seen.strokes.iter_mut().for_each(|stroke| bore.shift(&mut stroke.path));
        seen.traces.iter_mut().for_each(|(_, path)| bore.shift(path));
        seen.cut.iter_mut().flat_map(|(_, faces)| faces).for_each(|path| bore.shift(path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bore_of_a_tapped_hole_moves_in_with_the_ends_of_the_edges_that_meet_it() {
        let bore = Bore { at: P2::default(), way: P2::new(1.0, 0.0), long: 20.0, from: 7.2, to: 6.6 };
        let moved = |a: (f64, f64), b: (f64, f64)| {
            let mut path = Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1));
            bore.shift(&mut path);
            [path.at(0.0).y, path.at(1.0).y]
        };
        let near = |own: [f64; 2], want: [f64; 2]| own.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9);
        assert!(near(moved((0.0, 7.2), (20.0, 7.2)), [6.6, 6.6]));
        assert!(near(moved((20.0, -7.2), (20.0, -30.0)), [-6.6, -30.0]));
        assert!(near(moved((25.0, 7.2), (40.0, 7.2)), [7.2, 7.2]));
    }
}
