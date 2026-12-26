use arc_cad::{Ink, Item, P2, Path2, Sheet, compose};
use arc_design::{Design, Fact, Node, Quantity, Value, bodies};
use arc_dossier::figure::{Line, Trace, View, Want, wants};
use arc_solid::{Body, Box3, Leaf, Shape, V3};

const THIN: f64 = 0.1;
const TALL: f64 = 0.3;
const BEND: u32 = 48;
const RISE: u32 = 200;
const LEVEL: f64 = 0.97;

fn shown(node: &Node, views: &[&str], at: Option<f64>) -> Design {
    let mut root = node.clone();
    root.facts.retain(|fact| fact.name != "cad");
    let names = views.iter().map(|name| Value::Text((*name).to_owned()));
    let mut fields = vec![
        ("views".to_owned(), Value::List(names.collect())),
        ("frame".to_owned(), Value::Flag(false)),
        ("dims".to_owned(), Value::Flag(false)),
        ("scale".to_owned(), Value::Number(Quantity::plain(1.0))),
    ];
    if let Some(at) = at {
        let at = Value::Number(Quantity::length(at));
        fields.push(("sections".to_owned(), Value::List(vec![at])));
    }
    root.facts.push(Fact {
        name: "cad".to_owned(),
        value: Value::Record(fields),
        formula: String::new(),
        input: false,
        hidden: false,
        file: String::new(),
        line: 0,
        spot: None,
        origin: None,
        rests: Vec::new(),
    });
    Design {
        arc: String::new(),
        file: String::new(),
        root,
        checks: Vec::new(),
        overlaps: Vec::new(),
        origins: Vec::new(),
        bases: Vec::new(),
        meets: Vec::new(),
        study: None,
        unread: Vec::new(),
        inferences: Vec::new(),
    }
}

fn points(path: &Path2) -> Vec<[f64; 2]> {
    let steps = if matches!(path, Path2::Line(..)) {
        1
    } else {
        BEND
    };
    let at = |step| path.at(f64::from(step) / f64::from(steps));
    match path {
        Path2::Poly(points) => points.iter().map(|p| [p.x, p.y]).collect(),
        _ => (0..=steps).map(at).map(|p| [p.x, p.y]).collect(),
    }
}

fn seen(sheet: &Sheet) -> (Vec<Trace>, Vec<Vec<[f64; 2]>>) {
    let (mut lines, mut faces) = (Vec::new(), Vec::new());
    for item in &sheet.items {
        match item {
            Item::Stroke(stroke) => {
                let line = match stroke.ink {
                    Ink::Outline => Line::Bold,
                    Ink::Thin => Line::Thin,
                    _ => continue,
                };
                let points = points(&stroke.path);
                lines.push(Trace { line, points });
            }
            Item::Hatch(hatch) => faces.extend(hatch.loops.iter().map(|ring| {
                let corner = |p: &P2| [p.x, p.y];
                let mut out: Vec<[f64; 2]> = Vec::new();
                for ((a, bulge), (b, _)) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    out.push(corner(a));
                    if bulge.abs() > 1e-9 {
                        out.extend(bent((*a, *b), *bulge));
                    }
                }
                out
            })),
            _ => {}
        }
    }
    (lines, faces)
}

fn bent((a, b): (P2, P2), bulge: f64) -> impl Iterator<Item = [f64; 2]> {
    let sweep = 4.0 * bulge.atan();
    let (wide, high) = (b.x - a.x, b.y - a.y);
    let lift = (1.0 - bulge * bulge) / (4.0 * bulge);
    let x = wide.mul_add(0.5, a.x) - high * lift;
    let y = high.mul_add(0.5, a.y) + wide * lift;
    (1..BEND).map(move |step| {
        let (sin, cos) = (sweep * f64::from(step) / f64::from(BEND)).sin_cos();
        let (dx, dy) = (a.x - x, a.y - y);
        [dx * cos - dy * sin + x, dx * sin + dy * cos + y]
    })
}

fn web(leaf: &Leaf, whole: V3) -> bool {
    let size = leaf.bounds.size();
    let plain = !leaf.cut && !leaf.fill && matches!(leaf.shape, Shape::Extrude { .. });
    plain && size.x < THIN * whole.x && size.z > TALL * whole.z
}

fn top(body: &Body, around: &Box3, (x, aside): (f64, f64)) -> f64 {
    let size = around.size();
    let y = aside.mul_add(size.y, around.low.y);
    let rise = |step: u32| f64::from(step) / f64::from(RISE);
    let held = |part: &f64| {
        let z = size.z.mul_add(*part, around.low.z);
        body.contains(V3::new(x, y, z))
    };
    (0..RISE).rev().map(rise).find(held).unwrap_or(0.0)
}

fn top_band(body: &Body, around: &Box3, (x, aside): (f64, f64)) -> f64 {
    let size = around.size();
    let y = aside.mul_add(size.y, around.low.y);
    let rise = |step: u32| f64::from(step) / f64::from(RISE);
    let held = |part: &f64| {
        let z = size.z.mul_add(*part, around.low.z);
        body.contains(V3::new(x, y, z))
    };
    let Some(high) = (0..RISE).rev().map(rise).find(held) else {
        return 0.0;
    };
    let low = (0..RISE)
        .rev()
        .map(rise)
        .filter(|part| *part < high)
        .find(|part| !held(part))
        .unwrap_or(0.0);
    (high - low) * size.z
}

fn clear(body: &Body, around: &Box3) -> Option<f64> {
    let size = around.size();
    let bounds = || body.leaves.iter().map(|leaf| &leaf.bounds);
    let mut ends: Vec<f64> = bounds()
        .flat_map(|bounds| [bounds.low.x, bounds.high.x])
        .collect();
    ends.sort_by(f64::total_cmp);
    let gaps = ends.windows(2).filter_map(|pair| {
        let [a, b] = *pair else { return None };
        let at = f64::midpoint(a, b);
        let part = (at - around.low.x) / size.x;
        (b - a > 1.0 && (0.1..=0.9).contains(&part)).then_some((b - a, at))
    });
    let mut spots: Vec<(f64, f64, f64)> = Vec::new();
    let mut uneven = Vec::new();
    for (room, at) in gaps {
        let [edge, side, middle] = [0.15, 0.3, 0.5].map(|aside| top(body, around, (at, aside)));
        let even = (side - middle).abs() < 2.0 / f64::from(RISE);
        let kept = if even { &mut spots } else { &mut uneven };
        kept.push((room, at, edge.max(side)));
    }
    if spots.is_empty() {
        spots = uneven;
    }
    let most = spots.iter().map(|spot| spot.2).fold(0.0, f64::max);
    let full = spots.iter().filter(|spot| spot.2 >= LEVEL * most);
    let best = full
        .map(|spot| (top_band(body, around, (spot.1, 0.15)), spot.0, spot.1))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
    best.map(|(_, _, at)| at)
}

fn taken(node: &Node, bodies: &[Body], views: &[&str], at: Option<f64>) -> Option<View> {
    let (sheet, _) = compose(&shown(node, views, at), bodies, &Vec::new);
    let (lines, faces) = seen(&sheet);
    (!lines.is_empty()).then(|| View {
        path: node.path.clone(),
        lines,
        faces,
        web: None,
    })
}

pub(super) fn views(design: &Design) -> Vec<View> {
    let mut out = Vec::new();
    for want in wants(design) {
        let (Want::Cut(path) | Want::Whole(path)) = &want;
        let rest = path.strip_prefix(design.root.path.as_str()).unwrap_or("");
        let Some(node) = design.root.find(rest.trim_start_matches('.')) else {
            continue;
        };
        let mut node = node.clone();
        node.poses = vec![arc_solid::Pose::default()];
        node.host = None;
        let Ok(solids) = bodies(&node) else {
            continue;
        };
        if matches!(want, Want::Whole(_)) {
            out.extend(taken(&node, &solids, &["iso"], None));
            continue;
        }
        let ([body], Some(around)) = (solids.as_slice(), solids.first().and_then(Body::bounds))
        else {
            continue;
        };
        let at = clear(body, &around);
        out.extend(at.and_then(|at| taken(&node, &solids, &[], Some(at))));
        let webs = body.leaves.iter().filter(|leaf| web(leaf, around.size()));
        let tall = |leaf: &Leaf| leaf.bounds.size().z;
        let web = webs.max_by(|a, b| tall(a).total_cmp(&tall(b)));
        if let Some(web) = web {
            let found = taken(&node, &solids, &[], Some(web.bounds.middle().x));
            out.extend(found.map(|view| View {
                web: Some(web.bounds.size().x),
                ..view
            }));
        }
    }
    out
}

#[cfg(test)]
#[path = "views.test.rs"]
mod tests;
