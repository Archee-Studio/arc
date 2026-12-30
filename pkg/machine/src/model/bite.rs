use arc_kernel::solid::{Body, Box3, Leaf, V3};

const LEAST: f64 = 1e-4;
const GRIDS: [u32; 3] = [3, 11, 37];

fn alone(leaf: &Leaf) -> Body {
    Body {
        path: String::new(),
        leaves: vec![leaf.clone().solid()],
    }
}

fn near(metal: &[Leaf], room: &Box3) -> Body {
    let held = metal.iter().filter(|leaf| leaf.bounds.meets(room, 0.0));
    Body {
        path: String::new(),
        leaves: held.cloned().collect(),
    }
}

fn meet(cut: &Body, metal: &Body, from: V3, way: V3, deep: f64) -> bool {
    let metal = metal.spans(from, way);
    let shared = |(a, b): &(f64, f64)| {
        metal
            .iter()
            .any(|(low, high)| b.min(*high).min(deep) - a.max(*low).max(0.0) > LEAST)
    };
    cut.spans(from, way).iter().any(shared)
}

fn crossed(cut: &Body, (metal, room): &(Body, Box3), count: u32) -> bool {
    let size = room.size();
    let sides = [(V3::X, V3::Y, V3::Z), (V3::Y, V3::Z, V3::X), (V3::Z, V3::X, V3::Y)];
    let part = |step: u32| (f64::from(step) + 0.5) / f64::from(count);
    sides.into_iter().any(|(way, one, two)| {
        let deep = size.dot(way);
        (0..count).any(|a| {
            let row = room.low + one * (part(a) * size.dot(one));
            (0..count).any(|b| meet(cut, metal, row + two * (part(b) * size.dot(two)), way, deep))
        })
    })
}

#[must_use]
pub fn bites(cuts: &[Leaf], metal: &[Leaf]) -> bool {
    cuts.iter().filter(|leaf| leaf.cut).any(|cut| {
        let own = alone(cut);
        let solids = metal.iter().filter(|leaf| !leaf.cut);
        let rooms: Vec<(Body, Box3)> = solids
            .filter_map(|leaf| cut.bounds.overlap(&leaf.bounds, 0.0))
            .filter(|room| {
                let V3 { x, y, z } = room.size();
                x.min(y).min(z) > LEAST
            })
            .map(|room| (near(metal, &room), room))
            .collect();
        GRIDS
            .iter()
            .any(|count| rooms.iter().any(|room| crossed(&own, room, *count)))
    })
}

fn within(inner: &Box3, outer: &Box3) -> bool {
    let (low, high) = (inner.low - outer.low, outer.high - inner.high);
    [low.x, low.y, low.z, high.x, high.y, high.z].into_iter().all(|gap| gap > -LEAST)
}

fn everywhere(own: &Leaf, other: &Body, count: u32, fits: impl Fn((f64, f64), &[(f64, f64)]) -> bool) -> bool {
    let (body, room) = (alone(own), own.bounds);
    let size = room.size();
    let sides = [(V3::X, V3::Y, V3::Z), (V3::Y, V3::Z, V3::X), (V3::Z, V3::X, V3::Y)];
    let part = |step: u32| (f64::from(step) + 0.5) / f64::from(count);
    sides.into_iter().all(|(way, one, two)| {
        (0..count).all(|a| {
            let row = room.low + one * (part(a) * size.dot(one));
            (0..count).all(|b| {
                let from = row + two * (part(b) * size.dot(two));
                let around = other.spans(from, way);
                body.spans(from, way).into_iter().all(|span| fits(span, &around))
            })
        })
    })
}

#[must_use]
pub(super) fn sealed(body: &Body) -> Option<&Leaf> {
    let room = body.bounds()?;
    body.leaves.iter().filter(|leaf| leaf.cut && within(&leaf.bounds, &room)).find(|cut| {
        let other = |leaf: &&Leaf| leaf.cut && !std::ptr::eq(*leaf, *cut);
        if body.leaves.iter().filter(other).any(|leaf| leaf.bounds.meets(&cut.bounds, LEAST)) {
            return false;
        }
        let metal = near(&body.leaves, &cut.bounds);
        let shut = |(a, b): (f64, f64), around: &[(f64, f64)]| {
            around.iter().any(|(_, high)| (high - a).abs() < LEAST)
                && around.iter().any(|(low, _)| (low - b).abs() < LEAST)
        };
        GRIDS.iter().all(|count| everywhere(cut, &metal, *count, shut))
    })
}

#[must_use]
pub(super) fn buried(body: &Body) -> Option<&Leaf> {
    let real = |leaf: &&Leaf| !leaf.cut && !leaf.fill;
    let adds = |own: &Leaf| {
        let touched = body.leaves.iter().any(|leaf| leaf.cut && leaf.bounds.meets(&own.bounds, 0.0));
        let leaves: Vec<Leaf> = body
            .leaves
            .iter()
            .filter(real)
            .filter(|leaf| leaf.path != own.path && leaf.bounds.meets(&own.bounds, 0.0))
            .cloned()
            .collect();
        let other = Body { path: String::new(), leaves };
        let held = |(a, b): (f64, f64), around: &[(f64, f64)]| {
            around.iter().any(|(low, high)| a - low > LEAST && high - b > LEAST)
        };
        touched || !GRIDS.iter().all(|count| everywhere(own, &other, *count, held))
    };
    let mut known: Vec<&str> = Vec::new();
    for leaf in body.leaves.iter().filter(real) {
        if known.contains(&leaf.path.as_str()) {
            continue;
        }
        known.push(&leaf.path);
        if !body.leaves.iter().filter(real).any(|one| one.path == leaf.path && adds(one)) {
            return Some(leaf);
        }
    }
    None
}
