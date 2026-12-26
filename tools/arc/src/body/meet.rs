use arc_design::Node;
use arc_solid::{Body, Box3, Leaf, V3, touch};

const NEAR: f64 = 0.01;
const CLOSE: f64 = 0.02;
const STEPS: [f64; 9] = [0.01, 0.06, 0.2, 0.35, 0.5, 0.65, 0.8, 0.94, 0.99];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Side {
    pub(crate) axis: usize,
    pub(crate) high: bool,
}

pub(crate) const ALL: [Side; 6] = [
    Side {
        axis: 1,
        high: true,
    },
    Side {
        axis: 1,
        high: false,
    },
    Side {
        axis: 2,
        high: false,
    },
    Side {
        axis: 2,
        high: true,
    },
    Side {
        axis: 0,
        high: false,
    },
    Side {
        axis: 0,
        high: true,
    },
];

pub(crate) const AXES: [V3; 3] = [V3::X, V3::Y, V3::Z];

impl Side {
    pub(crate) const fn name(self) -> &'static str {
        match (self.axis, self.high) {
            (0, false) => "left",
            (0, true) => "right",
            (1, false) => "front",
            (1, true) => "back",
            (_, false) => "bottom",
            (_, true) => "top",
        }
    }

    pub(crate) const fn other(self) -> Self {
        Self {
            axis: self.axis,
            high: !self.high,
        }
    }

    pub(crate) fn out(self) -> V3 {
        let way = AXES.get(self.axis).copied().unwrap_or(V3::Z);
        if self.high { way } else { -way }
    }

    pub(crate) fn of(way: V3) -> Option<Self> {
        ALL.into_iter()
            .find(|side| side.out().dot(way) > 1.0 - 1e-6)
    }
}

pub(crate) fn along(p: V3, axis: usize) -> f64 {
    AXES.get(axis).map_or(0.0, |way| p.dot(*way))
}

pub(crate) struct Piece {
    pub(crate) path: String,
    pub(crate) copy: usize,
    pub(crate) body: Body,
    pub(crate) span: Box3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Tie {
    Face(Side),
    Skin,
    Shared,
    Clear(Side, f64),
    Apart,
}

impl Tie {
    pub(crate) const fn holds(self) -> bool {
        matches!(self, Self::Face(_) | Self::Skin | Self::Shared)
    }
}

pub(crate) fn pieces(root: &Node, body: &Body) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let cuts: Vec<&Leaf> = body.leaves.iter().filter(|leaf| leaf.cut).collect();
    let solid = |leaf: &&Leaf| !leaf.cut && !leaf.fill;
    let mut solids = body.leaves.iter().filter(solid).peekable();
    while let Some(first) = solids.next() {
        let node = root.walk().find(|node| node.path == first.path);
        let count = node.map_or(1, |node| {
            node.pieces.iter().filter(|piece| !piece.cut).count()
        });
        let mut leaves = vec![first.clone()];
        while leaves.len() < count
            && let Some(next) = solids.next_if(|next| next.path == first.path)
        {
            leaves.push(next.clone());
        }
        let Some(span) = Box3::around(
            leaves
                .iter()
                .flat_map(|leaf| [leaf.bounds.low, leaf.bounds.high]),
        ) else {
            continue;
        };
        let near = cuts.iter().filter(|cut| cut.bounds.meets(&span, NEAR));
        leaves.extend(near.map(|cut| (*cut).clone()));
        out.push(Piece {
            path: first.path.clone(),
            copy: out.iter().filter(|known| known.path == first.path).count(),
            body: Body {
                path: first.path.clone(),
                leaves,
            },
            span,
        });
    }
    out
}

struct Seen {
    planes: Vec<f64>,
    gap: Option<f64>,
    shared: bool,
}

fn look(one: &Piece, two: &Piece, side: Side) -> Option<Seen> {
    let (u, v) = ((side.axis + 1) % 3, (side.axis + 2) % 3);
    let room = |axis: usize| {
        let low = along(one.span.low, axis).max(along(two.span.low, axis));
        let high = along(one.span.high, axis).min(along(two.span.high, axis));
        (high - low > NEAR).then_some((low, high))
    };
    let (across, up) = (room(u)?, room(v)?);
    let way = side.out();
    let start = along(one.span.low, side.axis).min(along(two.span.low, side.axis));
    let end = along(one.span.high, side.axis).max(along(two.span.high, side.axis));
    let from = if side.high { start } else { end };
    let mix = |(low, high): (f64, f64), t: f64| (high - low).mul_add(t, low);
    let axis = |axis: usize| AXES.get(axis).copied().unwrap_or(V3::X);
    let mut seen = Seen {
        planes: Vec::new(),
        gap: None,
        shared: false,
    };
    for s in STEPS {
        for t in STEPS {
            let p = axis(side.axis) * from + axis(u) * mix(across, s) + axis(v) * mix(up, t);
            let p = p - way;
            let (own, other) = (one.body.spans(p, way), two.body.spans(p, way));
            for (low, high) in &own {
                seen.shared |= other.iter().any(|(a, b)| b.min(*high) - a.max(*low) > NEAR);
                let next = other.iter().map(|(a, _)| a - high);
                let next = next.filter(|gap| *gap > -NEAR).min_by(f64::total_cmp);
                let Some(gap) = next else { continue };
                if gap < NEAR {
                    seen.planes.push(*high);
                } else if !own.iter().any(|(a, _)| *a > *high && *a < high + gap) {
                    seen.gap = Some(seen.gap.map_or(gap, |known| known.min(gap)));
                }
            }
        }
    }
    Some(seen)
}

pub(crate) fn ties(one: &Piece, two: &Piece) -> Vec<Tie> {
    let mut faces = Vec::new();
    let mut gaps: Vec<(Side, f64)> = Vec::new();
    let (mut shared, mut skin) = (false, false);
    for side in ALL {
        let Some(seen) = look(one, two, side) else {
            continue;
        };
        shared |= seen.shared;
        gaps.extend(seen.gap.map(|gap| (side, gap)));
        let low = seen.planes.iter().copied().reduce(f64::min);
        let high = seen.planes.iter().copied().reduce(f64::max);
        if let (Some(low), Some(high)) = (low, high) {
            if high - low < NEAR {
                faces.push(Tie::Face(side.other()));
            } else {
                skin = true;
            }
        }
    }
    if shared {
        return vec![Tie::Shared];
    }
    if !faces.is_empty() {
        return faces;
    }
    if skin || touch(&one.body, &two.body, CLOSE) {
        return vec![Tie::Skin];
    }
    let least = gaps.into_iter().min_by(|a, b| a.1.total_cmp(&b.1));
    vec![least.map_or(Tie::Apart, |(side, gap)| Tie::Clear(side.other(), gap))]
}
