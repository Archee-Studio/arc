use arc_kernel::solid::{Body, Curve, FeatureKind, Leaf, V3};

const STEP: f64 = 0.05;
const DEEP: u8 = 48;
const SPECK: usize = 4;

pub(super) fn rim((body, leaf): (&Body, &Leaf), curve: &Curve, toward: V3) -> bool {
    [0.1, 0.5, 0.9].iter().all(|t| {
        let (p, along) = (curve.at(*t), curve.tangent(*t));
        let side = along.cross(toward);
        if side.size() < 1e-3 * along.size() {
            return false;
        }
        let side = side.unit() * STEP;
        leaf.bounds.holds(p, STEP)
            && held((body, leaf), p + side, toward) != held((body, leaf), p - side, toward)
    })
}

fn held((body, leaf): (&Body, &Leaf), p: V3, toward: V3) -> bool {
    let depths = leaf.bounds.corners().map(|corner| (corner - p).dot(toward));
    let low = depths.iter().copied().fold(f64::MAX, f64::min);
    let high = depths.iter().copied().fold(f64::MIN, f64::max);
    let spots = (0..DEEP).map(|step| {
        let part = (f64::from(step) + 0.5) / f64::from(DEEP);
        p + toward * (high - low).mul_add(part, low)
    });
    let taken = |spot: V3| {
        let rest = body.leaves.iter().filter(|own| own.path != leaf.path);
        let mut rest = rest.filter(|own| !own.cut || own.kind == FeatureKind::Fillet);
        rest.any(|own| own.contains(spot))
    };
    let own = spots.into_iter().filter(|spot| leaf.contains(*spot) && !taken(*spot));
    own.count() > SPECK
}
