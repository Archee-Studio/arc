use arc_kernel::solid::{Body, Box3, Leaf, V3};

const LEAST: f64 = 1e-4;
const GRIDS: [u32; 3] = [3, 11, 37];

fn alone(leaf: &Leaf) -> Body {
    Body {
        path: String::new(),
        leaves: vec![leaf.clone().solid()],
    }
}

fn meet(cut: &Body, metal: &Body, from: V3, way: V3) -> bool {
    let metal = metal.spans(from, way);
    let shared = |(a, b): &(f64, f64)| {
        metal
            .iter()
            .any(|(low, high)| b.min(*high) - a.max(*low) > LEAST)
    };
    cut.spans(from, way).iter().any(shared)
}

fn crossed(cut: &Body, metal: &Body, room: &Box3, count: u32) -> bool {
    let size = room.size();
    let sides = [(V3::X, V3::Y, V3::Z), (V3::Y, V3::Z, V3::X), (V3::Z, V3::X, V3::Y)];
    let part = |step: u32| (f64::from(step) + 0.5) / f64::from(count);
    sides.into_iter().any(|(way, one, two)| {
        (0..count).any(|a| {
            let row = room.low + one * (part(a) * size.dot(one));
            (0..count).any(|b| meet(cut, metal, row + two * (part(b) * size.dot(two)), way))
        })
    })
}

pub(super) fn bites(cuts: &[Leaf], metal: &[Leaf]) -> bool {
    let whole = Body {
        path: String::new(),
        leaves: metal.to_vec(),
    };
    cuts.iter().filter(|leaf| leaf.cut).any(|cut| {
        let own = alone(cut);
        let solids = metal.iter().filter(|leaf| !leaf.cut);
        let rooms: Vec<Box3> = solids
            .filter_map(|leaf| cut.bounds.overlap(&leaf.bounds, 0.0))
            .collect();
        GRIDS
            .iter()
            .any(|count| rooms.iter().any(|room| crossed(&own, &whole, room, *count)))
    })
}
