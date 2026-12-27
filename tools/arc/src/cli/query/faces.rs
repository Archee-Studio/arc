use arc_design::{KINDS, Node, face};
use arc_solid::{Body, Box3, V3};
use arc_syntax::Lines as _;
use clap::Args as Group;
use serde::Serialize;

use crate::Outcome;
use crate::folder::find;

#[derive(Group)]
pub(super) struct Args {
    #[arg(help = "Path to a .arcl file")]
    file: String,
    #[arg(help = "Part path or name to inspect, e.g. `bar` or `fast.wheel`")]
    part: String,
    #[arg(long, help = "Print JSON array of joinable faces")]
    json: bool,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct FaceEntry {
    pub(crate) face: String,
    pub(crate) owner: String,
    pub(crate) normal: [f64; 3],
    pub(crate) center_mm: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) bounds_mm: Option<[[f64; 3]; 2]>,
    pub(crate) snippet: String,
}

fn round3(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

fn vec3(v: V3) -> [f64; 3] {
    [round3(v.x), round3(v.y), round3(v.z)]
}

fn find_node<'a>(root: &'a Node, target: &str) -> Option<&'a Node> {
    let full = format!("{}.{}", root.name, target);
    let suffix = format!(".{target}");
    if root.path == target || root.name == target {
        return Some(root);
    }
    for node in root.walk() {
        if node.path == target || node.path == full {
            return Some(node);
        }
    }
    let mut matches = root
        .walk()
        .filter(|node| node.name == target || node.path.ends_with(&suffix));
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn body_bounds(bodies: &[Body], path: &str) -> Option<Box3> {
    let prefix = format!("{path}.");
    Box3::around(
        bodies
            .iter()
            .filter(|body| body.path == path || body.path.starts_with(&prefix))
            .filter_map(Body::bounds)
            .flat_map(|b| [b.low, b.high]),
    )
}

fn rel_name(root_name: &str, path: &str) -> String {
    path.strip_prefix(root_name)
        .and_then(|rest| rest.strip_prefix('.'))
        .unwrap_or(path)
        .to_owned()
}

fn solid_face_names(node: &Node) -> Vec<String> {
    let Some(kind) = KINDS.iter().find(|k| k.name == node.of) else {
        return Vec::new();
    };
    let mut names: Vec<String> = kind.faces.iter().map(|s| (*s).to_owned()).collect();
    if kind.name == "extrude" {
        for idx in 1..=64 {
            let side = format!("side{idx}");
            if face(node, &side).is_some() {
                if !names.contains(&side) {
                    names.push(side);
                }
            } else {
                break;
            }
        }
    }
    names
}

fn push_solid_faces(root_name: &str, node: &Node, bodies: &[Body], out: &mut Vec<FaceEntry>) {
    let world_pose = node.poses.first().copied().unwrap_or_default();
    let bounds = body_bounds(bodies, &node.path).map(|b| [vec3(b.low), vec3(b.high)]);
    let owner = rel_name(root_name, &node.path);
    for name in solid_face_names(node) {
        let Some(local) = face(node, &name) else {
            continue;
        };
        let center = world_pose.apply(local.at);
        let normal = world_pose.turn(local.x);
        out.push(FaceEntry {
            snippet: if node.cut {
                format!(
                    "mark it with face = \"{}.{name}\" in the cad.marks of its part",
                    node.name
                )
            } else {
                format!("join <item> on {owner}.{name} {{ centred = true }}")
            },
            face: name,
            owner: owner.clone(),
            normal: vec3(normal),
            center_mm: vec3(center),
            bounds_mm: bounds,
        });
    }
}

fn push_box_faces(root_name: &str, node: &Node, bounds: Box3, out: &mut Vec<FaceEntry>) {
    let cx = f64::midpoint(bounds.low.x, bounds.high.x);
    let cy = f64::midpoint(bounds.low.y, bounds.high.y);
    let cz = f64::midpoint(bounds.low.z, bounds.high.z);
    let owner = rel_name(root_name, &node.path);
    let b = [vec3(bounds.low), vec3(bounds.high)];
    let sides = [
        ("start", [-1.0, 0.0, 0.0], [bounds.low.x, cy, cz]),
        ("end", [1.0, 0.0, 0.0], [bounds.high.x, cy, cz]),
        ("left", [0.0, -1.0, 0.0], [cx, bounds.low.y, cz]),
        ("right", [0.0, 1.0, 0.0], [cx, bounds.high.y, cz]),
        ("bottom", [0.0, 0.0, -1.0], [cx, cy, bounds.low.z]),
        ("top", [0.0, 0.0, 1.0], [cx, cy, bounds.high.z]),
    ];
    for (name, normal, center) in sides {
        out.push(FaceEntry {
            snippet: format!("join <item> on {owner}.{name} {{ centred = true }}"),
            face: name.to_owned(),
            owner: owner.clone(),
            normal,
            center_mm: [round3(center[0]), round3(center[1]), round3(center[2])],
            bounds_mm: Some(b),
        });
    }
}

pub(crate) fn query_faces(file: &str, part: &str) -> Result<Vec<FaceEntry>, String> {
    let (design, bodies) = find::build(file, None)?;
    let node = find_node(&design.root, part)
        .ok_or_else(|| format!("no part matching `{part}` in {file}\n"))?;
    let mut out = Vec::new();
    if node.solid && !node.cut {
        push_solid_faces(&design.root.name, node, &bodies, &mut out);
    } else {
        for child in node.walk() {
            if child.solid {
                push_solid_faces(&design.root.name, child, &bodies, &mut out);
            }
        }
    }
    if out.is_empty()
        && let Some(bounds) = body_bounds(&bodies, &node.path)
    {
        push_box_faces(&design.root.name, node, bounds, &mut out);
    }
    Ok(out)
}

fn render_text(part: &str, faces: &[FaceEntry]) -> String {
    if faces.is_empty() {
        return format!("no joinable faces found on `{part}`\n");
    }
    let mut out = String::new();
    out.line(format_args!("faces on {part} ({}):", faces.len()));
    for entry in faces {
        let [nx, ny, nz] = entry.normal;
        let [cx, cy, cz] = entry.center_mm;
        let bounds = entry.bounds_mm.map_or_else(String::new, |[lo, hi]| {
            format!(
                "  bounds [{:.1}..{:.1}, {:.1}..{:.1}, {:.1}..{:.1}]",
                lo[0], hi[0], lo[1], hi[1], lo[2], hi[2]
            )
        });
        out.line(format_args!(
            "  {}.{}  n=[{nx:.2}, {ny:.2}, {nz:.2}]  at=[{cx:.1}, {cy:.1}, {cz:.1}] mm{bounds}",
            entry.owner, entry.face
        ));
        out.line(format_args!("    {}", entry.snippet));
    }
    out
}

pub(super) fn run(args: Args) -> Outcome {
    let faces = query_faces(&args.file, &args.part)?;
    let text = if args.json {
        let body = serde_json::to_string_pretty(&faces).map_err(|err| format!("{err}\n"))?;
        format!("{body}\n")
    } else {
        render_text(&args.part, &faces)
    };
    Ok((text, true))
}
