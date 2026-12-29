use crate::lower::{Node, Path, Value, line};
use arc_kernel::solid::{Body, Curve, Edge, Pose, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::project::view::camera::Camera;
pub(crate) use crate::project::view::detail::clipped;
pub(crate) use crate::project::view::sight::project;

const ABOVE: f64 = 0.01;

#[derive(Clone, Debug)]
pub(crate) struct Etch {
    curve: Curve,
    normal: V3,
    ink: Ink,
}

pub(crate) fn curve(edge: &Edge, x: f64) -> Curve {
    edge.round().map_or_else(
        || Curve::Line {
            a: V3::new(x, edge.a.0, edge.a.1),
            b: V3::new(x, edge.b.0, edge.b.1),
        },
        |round| {
            let (sin, cos) = round.from.sin_cos();
            Curve::Arc {
                center: V3::new(x, round.center.0, round.center.1),
                u: V3::new(0.0, cos, sin) * round.radius,
                v: V3::new(0.0, -sin, cos) * round.radius,
                sweep: round.sweep,
            }
        },
    )
}

fn face(node: &Node) -> Option<(Pose, f64)> {
    if let Some(piece) = node.pieces.first().filter(|_| !node.cut) {
        return Some((piece.pose, piece.shape.bounds().high.x));
    }
    node.nodes.iter().find_map(|child| {
        let (pose, x) = face(child)?;
        Some((child.poses.first()?.then(&pose), x))
    })
}

fn drawn(value: &Value) -> Result<(Vec<Edge>, Ink), String> {
    let flag = |name: &str| value.field(name).and_then(Value::flag) == Some(true);
    let ink = if flag("thin") {
        Ink::Thin
    } else {
        Ink::Outline
    };
    let path = if flag("open") {
        Path::Open
    } else {
        Path::Closed
    };
    let items = match value {
        Value::List(items) => items,
        _ => match value.field("outline") {
            Some(Value::List(items)) => items,
            _ => {
                return Err("write an outline, or { outline = [...], open = true }".to_owned());
            }
        },
    };
    let edges = line(items, path).map_err(|wrong| format!("{}; {}", wrong.message, wrong.fix))?;
    Ok((edges, ink))
}

fn walk(node: &Node, poses: &[Pose], out: &mut Vec<Etch>, wrong: &mut Vec<String>) {
    if let (Some(lines), Some((inner, x))) = (node.hint("cad", "lines"), face(node)) {
        let lines = match lines {
            Value::List(items) => items.as_slice(),
            one => std::slice::from_ref(one),
        };
        for (index, value) in lines.iter().enumerate() {
            match drawn(value) {
                Ok((edges, ink)) => {
                    for pose in poses {
                        let pose = pose.then(&inner);
                        out.extend(edges.iter().map(|edge| Etch {
                            curve: curve(edge, x).moved(&pose),
                            normal: pose.x,
                            ink,
                        }));
                    }
                }
                Err(message) => wrong.push(format!(
                    "line {} of `{}.cad.lines` is left out: {message}",
                    index + 1,
                    node.path
                )),
            }
        }
    }
    for child in &node.nodes {
        let placed: Vec<Pose> = poses
            .iter()
            .flat_map(|pose| child.poses.iter().map(|inner| pose.then(inner)))
            .collect();
        walk(child, &placed, out, wrong);
    }
}

pub(crate) fn read(root: &Node) -> (Vec<Etch>, Vec<String>) {
    let (mut out, mut wrong) = (Vec::new(), Vec::new());
    walk(root, &[Pose::default()], &mut out, &mut wrong);
    (out, wrong)
}

pub(crate) fn seen(etches: &[Etch], bodies: &[Body], camera: &Camera) -> Vec<Stroke> {
    let mut out = Vec::new();
    for etch in etches {
        if etch.normal.dot(camera.toward) < 1.0 - 1e-9 {
            continue;
        }
        let Some(path) = project(&etch.curve, camera, 0.0, 1.0) else {
            continue;
        };
        let deep = camera.toward * (camera.toward.dot(etch.curve.at(0.0)) + ABOVE);
        let open = |p: P2| {
            let p = camera.right * p.x + camera.up * p.y + deep;
            !bodies.iter().any(|body| body.blocks(p, camera.toward))
        };
        let parts: Vec<Path2> = clipped(&path, &open);
        out.extend(parts.into_iter().map(|path| Stroke {
            ink: etch.ink,
            path,
        }));
    }
    out
}
