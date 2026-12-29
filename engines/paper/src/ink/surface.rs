use arc_kernel::solid::{Body, Box3, V3};

const FINE: f64 = 1e-3;
const GRID: i32 = 9;
const STEPS: i32 = 64;
const ALONG: [f64; 5] = [0.5, 0.2, 0.8, 0.02, 0.98];
const DEEP: [f64; 3] = [1e-3, 0.1, 0.2];

pub(crate) fn touches(body: &Body, p: V3) -> bool {
    let ways = [-1.0, 1.0];
    let corners = ways.into_iter().flat_map(|x| {
        ways.into_iter()
            .flat_map(move |y| ways.map(|z| p + V3::new(x, y, z) * FINE))
    });
    let held: Vec<bool> = corners.map(|q| body.contains(q)).collect();
    held.contains(&true) && held.contains(&false)
}

pub(crate) fn rim(body: &Body, (from, to): (V3, V3), r: f64, (side, toward): (V3, V3)) -> bool {
    ALONG.iter().any(|t| {
        let axis = from.mix(to, *t);
        DEEP.iter().any(|deep| {
            [-FINE, FINE].iter().any(|by| {
                let at = |r: f64| body.contains(axis + side * r + toward * *by);
                at(r * (1.0 - deep)) != at(r * (1.0 + deep))
            })
        })
    })
}

pub(crate) fn faced(body: &Body, around: &Box3, way: V3, at: V3) -> bool {
    let (u, v) = (way.normal(), way.cross(way.normal()));
    let size = around.size();
    let reach = size.x.max(size.y).max(size.z);
    let middle = around.middle();
    let middle = middle + way * way.dot(at - middle);
    let step = |index: i32| (f64::from(index) + 0.5) / f64::from(GRID) - 0.5;
    (0..GRID * GRID).any(|index| {
        let p = middle + u * (reach * step(index % GRID)) + v * (reach * step(index / GRID));
        around.holds(p, FINE) && body.contains(p - way * FINE) != body.contains(p + way * FINE)
    })
}

pub(crate) fn gap(body: &Body, around: &Box3, (a, b): (V3, V3)) -> Option<(V3, V3)> {
    let (way, long) = ((b - a).unit(), (b - a).size());
    let (u, v) = (way.normal(), way.cross(way.normal()));
    let size = around.size();
    let reach = size.x.max(size.y).max(size.z);
    let middle = around.middle();
    let step = |index: i32| (f64::from(index) + 0.5) / f64::from(GRID) - 0.5;
    (0..GRID * GRID).find_map(|index| {
        let line = middle + u * (reach * step(index % GRID)) + v * (reach * step(index / GRID));
        let held = |s: f64| body.contains(line + way * s);
        let spots = (0..=STEPS).map(|index| reach * (f64::from(index) / f64::from(STEPS) - 0.5));
        let spots: Vec<(f64, bool)> = spots.map(|s| (s, held(s))).collect();
        let turns = spots.windows(2).filter_map(|pair| match *pair {
            [(low, first), (high, last)] if first != last => {
                let halved = |(low, high): (f64, f64), _: i32| {
                    let middle = f64::midpoint(low, high);
                    if held(middle) == first {
                        (middle, high)
                    } else {
                        (low, middle)
                    }
                };
                Some((0..30).fold((low, high), halved).0)
            }
            _ => None,
        });
        let turns: Vec<f64> = turns.collect();
        turns.windows(2).find_map(|pair| match *pair {
            [from, to] if (to - from - long).abs() < FINE => {
                Some((line + way * from, line + way * to))
            }
            _ => None,
        })
    })
}
