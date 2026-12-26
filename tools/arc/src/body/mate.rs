use std::f64::consts::TAU;

use arc_cad::{Thread, threads};
use arc_design::Design;
use arc_solid::{Body, Leaf, Outline, Shape, V3};

const SAME: f64 = 0.01;

pub(crate) struct Threads {
    known: Vec<Thread>,
    hinted: Vec<String>,
}

impl Threads {
    pub(crate) fn of(design: &Design) -> Self {
        let nodes = design.root.walk();
        Self {
            known: threads(&design.root),
            hinted: nodes
                .filter(|node| node.hint("cad", "thread").is_some())
                .map(|node| node.path.clone())
                .collect(),
        }
    }

    pub(crate) fn digest(&self) -> [u8; 8] {
        let mut h = blake3::Hasher::new();
        for t in &self.known {
            h.update(t.path.as_bytes());
            h.update(&[u8::from(t.hole)]);
            h.update(&t.major.to_bits().to_le_bytes());
            h.update(&t.minor.to_bits().to_le_bytes());
            h.update(&t.pitch.to_bits().to_le_bytes());
            for &(a, b) in &t.spans {
                h.update(&a.to_bits().to_le_bytes());
                h.update(&b.to_bits().to_le_bytes());
            }
        }
        h.update(&[0xFF]);
        for path in &self.hinted {
            h.update(path.as_bytes());
            h.update(&[0]);
        }
        let full = h.finalize();
        let mut out = [0_u8; 8];
        out.copy_from_slice(full.as_bytes().get(..8).unwrap_or(&[0; 8]));
        out
    }
}

fn ring(rod: &Leaf, male: &Thread, bore: &Leaf, threads: &Threads) -> Vec<Leaf> {
    let Shape::Turn { outline, .. } = &bore.shape else {
        return Vec::new();
    };
    let away = rod.pose.undo(bore.pose.at);
    if rod.pose.x.cross(bore.pose.x).size() > 1e-6 || away.y.hypot(away.z) > SAME {
        return Vec::new();
    }
    let Some((from, to)) = outline.band() else {
        return Vec::new();
    };
    if from.1 < male.minor - SAME || from.1 > male.major - male.pitch / 2.0 + SAME {
        return Vec::new();
    }
    let marked = threads
        .known
        .iter()
        .find(|thread| thread.hole && thread.path == bore.path);
    let spans = match marked {
        Some(thread) => {
            let same = (thread.major - male.major).abs() < 1e-6
                && (thread.pitch - male.pitch).abs() < 1e-6;
            if same {
                thread.spans.clone()
            } else {
                Vec::new()
            }
        }
        None if threads.hinted.contains(&bore.path) => Vec::new(),
        None => vec![(from.0, to.0)],
    };
    let along = |x: f64| bore.pose.undo(rod.pose.apply(V3::X * x)).x;
    let mut out = Vec::new();
    for (from, to) in &spans {
        for (start, end) in &male.spans {
            let (a, b) = (along(*start), along(*end));
            let (low, high) = (from.max(a.min(b)), to.min(a.max(b)));
            if high - low < SAME {
                continue;
            }
            let corners = [
                (low, 0.0),
                (high, 0.0),
                (high, male.major),
                (low, male.major),
            ];
            let shape = Shape::Turn {
                outline: Outline::polygon(&corners),
                sweep: TAU,
            };
            out.push(Leaf::new(bore.path.clone(), shape, bore.pose).hole());
        }
    }
    out
}

pub(crate) fn opened(body: &Body, rods: &Body, threads: &Threads) -> Option<Body> {
    let mut rings = Vec::new();
    for rod in rods.leaves.iter().filter(|leaf| !leaf.cut) {
        let Some(male) = threads
            .known
            .iter()
            .find(|thread| !thread.hole && thread.path == rod.path)
        else {
            continue;
        };
        for bore in body.leaves.iter().filter(|leaf| leaf.cut) {
            rings.extend(ring(rod, male, bore, threads));
        }
    }
    (!rings.is_empty()).then(|| {
        let mut out = body.clone();
        out.leaves.append(&mut rings);
        out
    })
}
