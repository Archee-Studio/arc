use arc_kernel::solid::{Body, Box3, V3};

use crate::layout::marks::{Base, Size, Written};
use crate::project::part::axle::Axle;

const MIN_STEP_RATIO: f64 = 0.08;
const MAX_AXES: usize = 4;
const DUP_TOL: f64 = 0.5;

pub(crate) fn from_axes(
    reach: &Box3,
    axes: &[(V3, V3)],
    written: &Written,
) -> Vec<Size> {
    let height = reach.high.z - reach.low.z;
    if !height.is_finite() || height <= 10.0 {
        return Vec::new();
    }
    let min_step = height * MIN_STEP_RATIO;
    let mut zs: Vec<f64> = axes
        .iter()
        .filter(|(_, way)| way.z.abs() < 0.15)
        .map(|(at, _)| at.z)
        .filter(|&z| z > reach.low.z + min_step && z < reach.high.z - min_step)
        .collect();
    if zs.is_empty() {
        return Vec::new();
    }
    zs.sort_by(f64::total_cmp);
    zs.dedup_by(|a, b| (*a - *b).abs() < DUP_TOL);
    if zs.len() > MAX_AXES {
        return Vec::new();
    }
    let mut stops = Vec::with_capacity(zs.len() + 2);
    stops.push(reach.low.z);
    for z in zs {
        if stops.last().is_some_and(|&prev| z - prev >= min_step) {
            stops.push(z);
        }
    }
    if stops.last().is_some_and(|&prev| reach.high.z - prev < min_step) {
        return Vec::new();
    }
    stops.push(reach.high.z);
    if stops.len() < 3 {
        return Vec::new();
    }
    let x = reach.high.x;
    let y = reach.middle().y;
    let mut out = Vec::with_capacity(stops.len().saturating_sub(1));
    for pair in stops.windows(2) {
        let [z0, z1] = *pair else { continue };
        let val = z1 - z0;
        let half = 2.0 * val;
        let rounded = if (half - half.round()).abs() < 1e-6 {
            val
        } else {
            val.round()
        };
        out.push(Size::Span {
            a: V3::new(x, y, z0),
            b: V3::new(x, y, z1),
            around: *reach,
            label: written.length(rounded),
            value: val,
            cut: false,
            base: Base {
                centres: (z0 > reach.low.z + 1e-6, z1 < reach.high.z - 1e-6),
                ..Base::default()
            },
        });
    }
    out
}

pub(crate) fn assembly_chains(
    bodies: &[Body],
    reach: &Box3,
    axles: &[Axle],
    written: &Written,
) -> Vec<Size> {
    if bodies.len() < 2 {
        return Vec::new();
    }
    let axes: Vec<(V3, V3)> = axles.iter().map(|a| (a.at, a.way)).collect();
    from_axes(reach, &axes, written)
}

#[cfg(test)]
mod tests {
    use super::from_axes;
    use crate::layout::marks::Written;
    use arc_kernel::solid::{Box3, V3};

    #[test]
    fn extracts_vertical_datum_chain_between_horizontal_axes() {
        let reach = Box3 {
            low: V3::new(0.0, 0.0, 0.0),
            high: V3::new(100.0, 80.0, 197.0),
        };
        let axes = [
            (V3::new(50.0, 40.0, 50.5), V3::Y),
            (V3::new(50.0, 40.0, 149.5), V3::Y),
        ];
        let root = arc_machine::Node::told("root", "root".to_owned(), Vec::new());
        let written = Written::new(&root);
        let chain = from_axes(&reach, &axes, &written);
        assert_eq!(chain.len(), 3);
    }
}
