mod bevel;
mod build;
mod corner;
mod draft;
mod loft;
mod route;
mod sheet;
mod trail;
mod trim;

use arc_solid::{FeatureKind, Point, Pose, Shape, Trim, V3};

use crate::value::Value;

pub use bevel::{Bevel, bevel};
pub use trail::{Trace, trace, traces};

pub(crate) use bevel::KIND as BEVEL;
pub use build::spot;
pub(crate) use build::{Sizes, build, corners, line};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Open,
    Closed,
}

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub name: &'static str,
    pub kind: &'static str,
    pub need: bool,
    pub note: &'static str,
}

#[derive(Debug)]
pub struct Kind {
    pub name: &'static str,
    pub note: &'static str,
    pub slots: &'static [Slot],
    pub faces: &'static [&'static str],
}

const fn need(name: &'static str, kind: &'static str, note: &'static str) -> Slot {
    Slot {
        name,
        kind,
        need: true,
        note,
    }
}

const fn may(name: &'static str, kind: &'static str, note: &'static str) -> Slot {
    Slot {
        name,
        kind,
        need: false,
        note,
    }
}

const CUT: Slot = may(
    "cut",
    "flag",
    "true removes this shape instead of adding it",
);
const VIEW: Slot = may(
    "view",
    "text",
    "which side you see it from: the end faces you, and the outline runs right and up as you see it",
);
const ALONG: Slot = may("along", "text", "axis direction: \"x\", \"y\", or \"z\"");
const CHAMFERS: [Slot; 2] = [
    may(
        "start_chamfer",
        BEVEL,
        "chamfer at the start: 2 mm is 45 degrees, [3 mm, 15 deg] a length along the axis and its angle from the axis, [3 mm, 1 mm] a length along and one across; it widens a round cut",
    ),
    may(
        "end_chamfer",
        BEVEL,
        "chamfer at the end, written like `start_chamfer`; it widens a round cut",
    ),
];
const MOUTHS: [Slot; 2] = [
    may(
        "start_mouth",
        BEVEL,
        "chamfer of the bore at the start, written like `start_chamfer`",
    ),
    may(
        "end_mouth",
        BEVEL,
        "chamfer of the bore at the end, written like `start_chamfer`",
    ),
];
const EDGES: Slot = need(
    "edges",
    "list",
    "each named by its two faces, \"base.top wall.front\"; by one face, \"boss.end\", or solid, \"boss\", for all its edges; add vertical, level, outer or inner to keep only those; it follows on round smooth corners",
);
const DRAFTS: [Slot; 2] = [
    may(
        "draft",
        "angle",
        "the side walls lean in by this angle, so a casting leaves its mould; a cut is widest at its mouth",
    ),
    may(
        "pull",
        "text",
        "the way out of the mould: \"end\", along the axis, or \"up\", when the ends of a rib or all four sides of a block lean",
    ),
];
const ROUNDS: [Slot; 2] = [
    may("start_round", "length", "radius on the edge at the start"),
    may("end_round", "length", "radius on the edge at the end"),
];

pub const KINDS: [Kind; 13] = [
    Kind {
        name: "cylinder",
        note: "a round bar",
        slots: &[
            need("d", "length", "diameter"),
            need("length", "length", "along the axis"),
            CHAMFERS[0],
            CHAMFERS[1],
            ROUNDS[0],
            ROUNDS[1],
            may(
                "start_fillet",
                "length",
                "radius that flares out at the start",
            ),
            may("end_fillet", "length", "radius that flares out at the end"),
            VIEW,
            CUT,
        ],
        faces: &["start", "end", "side"],
    },
    Kind {
        name: "tube",
        note: "a round bar with a round hole",
        slots: &[
            need("d", "length", "outside diameter"),
            need("bore", "length", "inside diameter"),
            need("length", "length", "along the axis"),
            CHAMFERS[0],
            CHAMFERS[1],
            MOUTHS[0],
            MOUTHS[1],
            ROUNDS[0],
            ROUNDS[1],
            VIEW,
            CUT,
        ],
        faces: &["start", "end", "side"],
    },
    Kind {
        name: "cone",
        note: "a round bar that tapers",
        slots: &[
            need("d", "length", "diameter at the start"),
            need("d_end", "length", "diameter at the end"),
            need("length", "length", "along the axis"),
            VIEW,
            CUT,
        ],
        faces: &["start", "end"],
    },
    Kind {
        name: "block",
        note: "a box; length runs along the axis",
        slots: &[
            need("length", "length", "along the axis, start to end"),
            need("width", "length", "front to back"),
            need("height", "length", "bottom to top"),
            may("round", "length", "radius on the four edges along the axis"),
            may(
                "chamfer",
                BEVEL,
                "chamfer on the four edges along the axis: 2 mm, [8 mm, 30 deg] or [8 mm, 3 mm]; the first size lies on the first side named in `corners`, as in a weld bevel",
            ),
            may(
                "corners",
                "list",
                "round or chamfer only these edges, each named by the two sides that meet there: \"front left\"",
            ),
            CHAMFERS[0],
            CHAMFERS[1],
            ROUNDS[0],
            ROUNDS[1],
            DRAFTS[0],
            DRAFTS[1],
            CUT,
        ],
        faces: &["start", "end", "front", "back", "top", "bottom"],
    },
    Kind {
        name: "extrude",
        note: "a flat outline pushed along the axis",
        slots: &[
            need(
                "outline",
                "list",
                "[across, up, radius] for each corner; radius is optional; { at = [across, up], chamfer = 2 mm } cuts it",
            ),
            need("length", "length", "along the axis"),
            CHAMFERS[0],
            CHAMFERS[1],
            ROUNDS[0],
            ROUNDS[1],
            DRAFTS[0],
            DRAFTS[1],
            VIEW,
            ALONG,
            CUT,
        ],
        faces: &[
            "start",
            "end",
            "side1, side2, ... the straight edge at that item of the outline, or its `name`",
        ],
    },
    Kind {
        name: "revolve",
        note: "a flat outline spun around the axis",
        slots: &[
            need(
                "outline",
                "list",
                "[along, out, radius] for each corner; radius is optional; { at = [along, out], chamfer = [2 mm, 30 deg] } cuts it, 2 mm along the axis",
            ),
            may(
                "sweep",
                "angle",
                "angle to spin around the axis; defaults to 360 deg",
            ),
            VIEW,
            ALONG,
            CUT,
        ],
        faces: &["start", "end"],
    },
    Kind {
        name: "sweep",
        note: "a round bar or pipe along a path",
        slots: &[
            need("path", "list", "[x, y, z] for each corner"),
            need("d", "length", "outside diameter"),
            may("bore", "length", "inside diameter"),
            may(
                "bend",
                "length",
                "bend radius at the corners, to the centreline",
            ),
            CUT,
        ],
        faces: &["start", "end"],
    },
    Kind {
        name: "fillet",
        note: "a radius on edges, inner or outer, no join; edges = [\"base.top wall.front\"] is where two faces meet, \"boss.end\" all edges of a face, \"base vertical outer\" those of a solid, narrowed by vertical, level, outer, inner",
        slots: &[need("r", "length", "radius"), EDGES],
        faces: &[],
    },
    Kind {
        name: "chamfer",
        note: "a slanted cut or fill on edges, no join; edges are named as in fillet",
        slots: &[
            need(
                "size",
                BEVEL,
                "2 mm is 45 degrees; [3 mm, 15 deg] or [3 mm, 1 mm] lays the first size on the first face named",
            ),
            EDGES,
        ],
        faces: &[],
    },
    Kind {
        name: "sheet",
        note: "a sheet-metal bracket of two legs and one bend, with K-factor flat pattern",
        slots: &[
            need("leg_a", "length", "first outside leg length"),
            need("leg_b", "length", "second outside leg length"),
            need("width", "length", "strip width across the bend"),
            need("thickness", "length", "sheet stock thickness"),
            may("bend_radius", "length", "inside bend radius"),
            may("bend_angle", "angle", "bend angle; defaults to 90 deg"),
            may("k_factor", "number", "neutral-axis K-factor in [0, 1]"),
            CUT,
        ],
        faces: &["start", "end"],
    },
    Kind {
        name: "loft",
        note: "a smooth transition across closed cross-section outlines",
        slots: &[
            need("outline", "list", "starting closed outline"),
            may("outline_end", "list", "ending closed outline"),
            need("length", "length", "distance along the axis"),
            CUT,
        ],
        faces: &["start", "end"],
    },
    Kind {
        name: "shell",
        note: "a uniform thin-wall enclosure offset inward from a closed outline",
        slots: &[
            need("outline", "list", "outer closed outline"),
            need("length", "length", "depth along the axis"),
            need("thickness", "length", "uniform wall thickness"),
            may("open_faces", "list", "faces left open, such as [\"end\"]"),
            CUT,
        ],
        faces: &["start", "end"],
    },
    Kind {
        name: "route",
        note: "an obstacle-avoiding 3D pipe route between two points",
        slots: &[
            need("start", "list", "[x, y, z] start point"),
            need("end", "list", "[x, y, z] end point"),
            need("d", "length", "outside pipe diameter"),
            may("bend", "length", "minimum centerline bend radius"),
            may(
                "clearance",
                "length",
                "minimum radial clearance from obstacles",
            ),
            may("step", "length", "grid spacing for path search"),
            may(
                "octilinear",
                "flag",
                "true allows 26-connected diagonal steps",
            ),
            CUT,
        ],
        faces: &["start", "end"],
    },
];

pub(crate) fn blends(kind: &str) -> bool {
    matches!(kind, "fillet" | "chamfer")
}

pub(crate) fn kind(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.name == name)
}

pub(crate) fn start_of(x: f64) -> Pose {
    Pose::new(V3::new(x, 0.0, 0.0), -V3::X, V3::Y)
}

#[must_use]
pub fn face(node: &crate::Node, name: &str) -> Option<Pose> {
    let kind = KINDS.iter().find(|kind| kind.name == node.of)?;
    let held = node.facts.iter();
    let fields: Vec<(String, Value)> = held
        .map(|fact| (fact.name.clone(), fact.value.clone()))
        .collect();
    let sizes = Sizes { fields: &fields };
    kind.face(&sizes, name)
}

pub(crate) fn lean(fields: &[(String, Value)]) -> Option<(bool, f64)> {
    draft::run(&Sizes { fields })
}

pub(crate) fn end_of(x: f64) -> Pose {
    Pose::new(V3::new(x, 0.0, 0.0), V3::X, V3::Y)
}

impl Kind {
    #[must_use]
    pub fn about(&self) -> String {
        if self.faces.is_empty() {
            return self.note.to_owned();
        }
        format!("{}; faces: {}", self.note, self.faces.join(", "))
    }

    #[must_use]
    pub fn has_face(&self, name: &str) -> bool {
        self.faces.contains(&name) || (self.name == "extrude" && side(name).is_some())
    }

    pub(crate) fn has_face_in(&self, sizes: &Sizes<'_>, name: &str) -> bool {
        self.has_face(name)
            || (self.name == "extrude" && edge(sizes.list("outline"), name).is_some())
    }

    pub(crate) fn face(&self, sizes: &Sizes<'_>, name: &str) -> Option<Pose> {
        if !self.has_face_in(sizes, name) {
            return None;
        }
        let face = self.upright(sizes, name)?;
        Some(draft::leant(sizes, name, face))
    }

    fn upright(&self, sizes: &Sizes<'_>, name: &str) -> Option<Pose> {
        let length = sizes.length("length").unwrap_or(0.0);
        let side_of = |at: V3, normal: V3| Some(Pose::new(at, normal, V3::X));
        match (self.name, name) {
            ("sweep", "start" | "end") => build::sweep_end(sizes, name),
            ("revolve", "start" | "end") => {
                let outline = corners(sizes.list("outline")).ok()?;
                let (low, high) = outline.bounds();
                Some(if name == "start" {
                    start_of(low.0)
                } else {
                    end_of(high.0)
                })
            }
            (_, "start") => Some(start_of(0.0)),
            (_, "end") => Some(end_of(length)),
            ("cylinder" | "tube", "side") => {
                let d = sizes.length("d")?;
                side_of(V3::Z * (d / 2.0), V3::Z)
            }
            ("block", _) => {
                let (width, height) = (sizes.length("width")?, sizes.length("height")?);
                match name {
                    "front" => side_of(V3::Y * (-width / 2.0), -V3::Y),
                    "back" => side_of(V3::Y * (width / 2.0), V3::Y),
                    "top" => side_of(V3::Z * (height / 2.0), V3::Z),
                    "bottom" => side_of(V3::Z * (-height / 2.0), -V3::Z),
                    _ => None,
                }
            }
            ("extrude", _) => {
                let items = sizes.list("outline");
                let (a, b) = edge(items, name)?;
                let (dy, dz) = (b.0 - a.0, b.1 - a.1);
                let size = dy.hypot(dz);
                let turn = if build::points(items).map_or(true, |points| build::area(&points) > 0.0)
                {
                    1.0
                } else {
                    -1.0
                };
                let normal = V3::new(0.0, turn * dz / size, -turn * dy / size);
                side_of(V3::new(0.0, a.0, a.1), normal)
            }
            _ => None,
        }
    }
}

fn side(name: &str) -> Option<usize> {
    let index = name.strip_prefix("side")?.parse::<usize>().ok()?;
    (index > 0).then_some(index)
}

pub fn edge(items: &[Value], face: &str) -> Option<(Point, Point)> {
    let index = side(face)
        .map(|index| index - 1)
        .or_else(|| trail::side_index(items, face))?;
    let Ok(points) = build::points(items) else {
        return trail::straight(items, index);
    };
    let next = if index + 1 == points.len() {
        0
    } else {
        index + 1
    };
    let (a, b) = (points.get(index)?, points.get(next)?);
    Some(((a.x, a.y), (b.x, b.y)))
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Raw {
    pub(crate) shape: Shape,
    pub(crate) pose: Pose,
    pub(crate) hollow: bool,
    pub(crate) trims: Vec<Trim>,
    pub(crate) kind: FeatureKind,
    pub(crate) edge_kinds: Vec<FeatureKind>,
}
