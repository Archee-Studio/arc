use arc_kernel::solid::{Body, Leaf, Pose, Shape, V3};
use arc_machine::{Machine, Node, Part};

use crate::cam::error::CamError;
use crate::cam::turn::cutting::{Lathe, Metal};
use crate::cam::turn::plan::{Seat, Tools, TurnJob};
use crate::cam::turn::profile::{Section, Side, along};
use crate::cam::turn::tool::TurnTool;

const TOOTHED: [&str; 5] = ["toothed", "bevel", "worm", "worm wheel", "teeth"];

const BARS: [f64; 57] = [
    20.0, 22.0, 24.0, 25.0, 26.0, 27.0, 28.0, 30.0, 32.0, 35.0, 36.0, 38.0, 40.0, 42.0, 45.0, 48.0,
    50.0, 52.0, 55.0, 60.0, 63.0, 65.0, 70.0, 73.0, 75.0, 80.0, 85.0, 90.0, 95.0, 100.0, 105.0,
    110.0, 115.0, 120.0, 125.0, 130.0, 135.0, 140.0, 145.0, 150.0, 155.0, 160.0, 165.0, 170.0,
    175.0, 180.0, 190.0, 200.0, 210.0, 220.0, 230.0, 240.0, 250.0, 260.0, 270.0, 280.0, 300.0,
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnOptions {
    pub lathe: Lathe,
    pub allowance_mm: f64,
    pub face_mm: f64,
    pub skin_mm: f64,
    pub ra_um: Option<f64>,
    pub seat_ra_um: Option<f64>,
}

fn part<'a>(machine: &'a Machine, path: &str) -> Result<Part<'a>, CamError> {
    let parts = machine.parts().into_iter();
    parts
        .into_iter()
        .find(|part| part.path == path)
        .ok_or_else(|| CamError::NoPart { path: path.to_owned() })
}

fn metal(part: &Part<'_>) -> Result<Metal, CamError> {
    Metal::of(part.material.as_deref().unwrap_or("no material stated"))
}

fn toothless(machine: &Machine, path: &str) -> Result<(), CamError> {
    let root = &machine.design.root;
    let own = path.split('#').next().unwrap_or(path);
    let rest = own.strip_prefix(root.path.as_str()).unwrap_or(own);
    let kind = |node: &Node| node.hint("cad", "kind").and_then(|kind| kind.text()).map(str::to_owned);
    let toothed = root.find(rest.trim_start_matches('.')).is_some_and(|node| {
        node.walk().any(|node| {
            let meshed = node.fact("mesh").is_some_and(|mesh| mesh.field("section").is_some());
            meshed || kind(node).is_some_and(|kind| TOOTHED.contains(&kind.as_str()))
        })
    });
    if toothed {
        return Err(CamError::Teeth { path: path.to_owned() });
    }
    Ok(())
}

fn round(leaf: &Leaf) -> Option<f64> {
    let outline = leaf.shape.outline();
    match &leaf.shape {
        Shape::Turn { .. } => Some(outline.bounds().1.1),
        Shape::Extrude { .. } => {
            let (low, high) = outline.bounds();
            let level = (low.0 + high.0).abs() < 1e-9 && (low.1 + high.1).abs() < 1e-9;
            let arcs = outline.edges().all(|edge| {
                edge.round().is_some_and(|arc| arc.center.0.hypot(arc.center.1) < 1e-9)
            });
            (level && arcs).then_some(high.1)
        }
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => None,
    }
}

fn axis(body: &Body) -> Option<Pose> {
    let solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    let sized = solid.filter_map(|leaf| {
        let radius = round(leaf)?;
        let area = leaf.shape.bounds();
        Some((radius * radius * (area.high.x - area.low.x), leaf.pose))
    });
    sized.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, pose)| pose)
}

fn ends(body: &Body, front: &Pose) -> Option<(f64, f64)> {
    let solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    let spans = solid.filter_map(|leaf| along(leaf, front));
    spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

fn placed(front: &Pose, at: f64, back: bool) -> Pose {
    let (x, y) = (V3::new(1.0, 0.0, 0.0), V3::new(0.0, 1.0, 0.0));
    let way = if back { V3::new(-1.0, 0.0, 0.0) } else { x };
    front.then(&Pose::new(V3::new(at, 0.0, 0.0), way, y))
}

fn seats(part: &Part<'_>, front: &Pose, ra_um: Option<f64>) -> Vec<Seat> {
    let mut out = Vec::new();
    for size in &part.sizes {
        let Some((upper, lower)) = size.limits else { continue };
        let own = size.name.rsplit_once('.').map(|(own, _)| own);
        let path = own.map_or_else(|| part.path.to_owned(), |own| format!("{}.{own}", part.path));
        let leaves = part.body.leaves.iter().filter(|leaf| leaf.path == path);
        for leaf in leaves {
            let Some((from, to)) = along(leaf, front) else { continue };
            let middle = front.undo(leaf.pose.at);
            if middle.y.hypot(middle.z) > 1e-4 {
                continue;
            }
            let radius = size.value.base / 2.0;
            let (upper, lower) = (upper / 2.0, lower / 2.0);
            out.push(Seat { from, to, radius, upper, lower, ra_um });
        }
    }
    out
}

pub fn shaft_jobs<'a>(
    machine: &'a Machine,
    path: &str,
    options: &TurnOptions,
) -> Result<Vec<TurnJob<'a>>, CamError> {
    toothless(machine, path)?;
    let part = part(machine, path)?;
    let none = || CamError::NotRound { path: path.to_owned() };
    let axis = axis(part.body).ok_or_else(none)?;
    let (low, high) = ends(part.body, &axis).ok_or_else(none)?;
    let front = placed(&axis, low, false);
    let whole = Section {
        bodies: vec![part.body],
        front,
        side: Side::Outside,
        length: high - low,
    };
    let line = whole.line();
    let top = line.iter().map(|spot| spot.1).fold(0.0, f64::max);
    let collar = line.iter().filter(|spot| spot.1 > top - 1e-6).map(|spot| spot.0);
    let end = collar.fold(0.0, f64::max);
    let bar = BARS.iter().find(|bar| **bar >= 2.0 * (top + options.skin_mm));
    let bar = bar.ok_or(CamError::InvalidStock {
        field: "bar",
        reason: "no round bar stock up to 300 mm is thick enough",
    })?;
    let metal = metal(&part)?;
    let sides = [("SIDE 1", low, false, end), ("SIDE 2", high, true, high - low - end)];
    let jobs = sides.into_iter().filter(|(_, _, _, length)| *length > 1e-6);
    let job = |(name, at, back, length): (&str, f64, bool, f64)| {
        let front = placed(&axis, at, back);
        TurnJob {
            name: format!("{path} {name}"),
            section: Section { bodies: vec![part.body], front, side: Side::Outside, length },
            seats: seats(&part, &front, options.seat_ra_um),
            stock_radius: bar / 2.0,
            face_mm: options.face_mm,
            allowance_mm: options.allowance_mm,
            ra_um: options.ra_um,
            metal,
            lathe: options.lathe,
            tools: Tools {
                rough: TurnTool::ROUGH,
                finish: TurnTool::FINISH,
                groove: TurnTool::GROOVE,
            },
        }
    };
    Ok(jobs.map(job).collect())
}

pub fn bore_job<'a>(
    machine: &'a Machine,
    paths: &[&str],
    front: Pose,
    length: f64,
    hole_radius: f64,
    options: &TurnOptions,
) -> Result<TurnJob<'a>, CamError> {
    let mut bodies = Vec::new();
    let mut found = Vec::new();
    let mut metals = Vec::new();
    for path in paths {
        toothless(machine, path)?;
        let part = part(machine, path)?;
        metals.push(metal(&part)?);
        found.extend(seats(&part, &front, options.seat_ra_um));
        bodies.push(part.body);
    }
    let metal = metals.into_iter().max_by(|a, b| a.kc11_n_mm2.total_cmp(&b.kc11_n_mm2));
    Ok(TurnJob {
        name: format!("{} BORE", paths.join(" + ")),
        section: Section { bodies, front, side: Side::Inside, length },
        seats: found,
        stock_radius: hole_radius,
        face_mm: 0.0,
        allowance_mm: options.allowance_mm,
        ra_um: options.ra_um,
        metal: metal.ok_or_else(|| CamError::NoPart { path: String::new() })?,
        lathe: options.lathe,
        tools: Tools {
            rough: TurnTool::BORE_ROUGH,
            finish: TurnTool::BORE_FINISH,
            groove: TurnTool::GROOVE,
        },
    })
}
