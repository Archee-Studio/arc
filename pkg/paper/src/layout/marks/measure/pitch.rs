use arc_machine::{Node, Quantity, Shift};
use arc_kernel::solid::{Box3, Pose, V3};

pub(crate) use crate::ink::surface::touches;
use crate::layout::marks::measure::{Size, Tape, tight};

const PLACES: [f64; 9] = [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8, 0.1, 0.9];

impl Tape<'_> {
    pub(crate) fn ring(&mut self, child: &Node, shift: &Shift, pose: &Pose) {
        let Some(axis) = child.poses.first().map(|pose| pose.x) else {
            return;
        };
        let size = Quantity::length(2.0 * (shift.to - shift.from).size());
        let label = self.label(child, "across", &size);
        self.sizes.push(Size::Round {
            from: pose.apply(shift.from),
            to: pose.apply(shift.from + axis),
            r: size.base / 2.0,
            label: format!("\u{2300}{label}"),
            value: size.base,
            hole: true,
            at: None,
            twins: Vec::new(),
            path: child.path.clone(),
            own: false,
            kind: (0, false),
        });
    }

    pub(crate) fn left(&self, pose: &Pose, spot: &dyn Fn(f64) -> V3) -> Option<V3> {
        let Some(body) = self.body else {
            return Some(spot(0.5));
        };
        let mut spots = PLACES.iter().map(|t| spot(*t));
        spots.find(|p| touches(body, pose.apply(*p)))
    }
}

pub(crate) fn round_the_axis(child: &Node, shift: &Shift) -> bool {
    let facing = shift.from * 2.0 - shift.to;
    let way = (shift.to - shift.from).unit();
    let gap = |pose: &Pose, spot: V3| pose.apply(V3::default()) - spot;
    let near = |pose: &Pose| gap(pose, facing).dot(way).abs() < 1e-6;
    let r = (shift.to - shift.from).size();
    let on = |pose: &&Pose| (gap(pose, shift.from).size() - r).abs() < 1e-6;
    child.poses.iter().filter(on).count() > 2 && child.poses.iter().any(near)
}

pub(crate) fn reach(node: &Node, pose: &Pose) -> Option<Box3> {
    let own = node
        .pieces
        .iter()
        .map(|piece| tight(&piece.shape).moved(&pose.then(&piece.pose)));
    let inner = node
        .nodes
        .iter()
        .filter_map(|child| reach(child, &pose.then(child.poses.first()?)));
    own.chain(inner).reduce(|a, b| a.joined(&b))
}
