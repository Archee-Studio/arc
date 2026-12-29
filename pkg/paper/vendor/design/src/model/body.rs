use std::rc::Rc;

use arc_solid::{Body, FeatureKind, Leaf, Pose};

use super::{Node, Piece, Placed};
use crate::kind::Raw;

type Wrong = (String, String);

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Solid,
    Cut,
}

pub(super) type BuiltShape = (
    (bool, Vec<Piece>, Vec<FeatureKind>, Vec<Vec<FeatureKind>>),
    Rc<Placed>,
);

pub(super) fn from_raws(
    mode: Mode,
    raws: Vec<Raw>,
) -> (bool, Vec<Piece>, Vec<FeatureKind>, Vec<Vec<FeatureKind>>) {
    let cut = matches!(mode, Mode::Cut);
    let mut pieces = Vec::new();
    let mut kinds = Vec::new();
    let mut edge_kinds = Vec::new();
    for raw in raws {
        let piece_cut = cut != raw.hollow;
        if cut && !piece_cut {
            continue;
        }
        pieces.push(Piece {
            shape: raw.shape,
            pose: raw.pose,
            cut: piece_cut,
            trims: raw.trims,
        });
        kinds.push(raw.kind);
        edge_kinds.push(raw.edge_kinds);
    }
    if kinds.iter().all(FeatureKind::is_plain) {
        kinds.clear();
    }
    if edge_kinds.iter().all(Vec::is_empty) {
        edge_kinds.clear();
    }
    (cut, pieces, kinds, edge_kinds)
}

struct Cut {
    leaves: Vec<Leaf>,
    name: String,
    host: Option<String>,
}

fn leaves(node: &Node, pose: &Pose, out: &mut Vec<Leaf>) {
    for (index, piece) in node.pieces.iter().enumerate() {
        let kind = node
            .piece_kinds
            .get(index)
            .copied()
            .unwrap_or(FeatureKind::Plain);
        let edge_kinds = node
            .piece_edge_kinds
            .get(index)
            .cloned()
            .unwrap_or_default();
        let leaf = Leaf::new(
            node.path.clone(),
            piece.shape.clone(),
            pose.then(&piece.pose),
        )
        .with_kind(kind)
        .with_edge_kinds(edge_kinds)
        .trimmed(&piece.trims);
        out.push(if piece.cut { leaf.hole() } else { leaf });
    }
    for child in &node.nodes {
        for inner in &child.poses {
            leaves(child, &pose.then(inner), out);
        }
    }
}

fn under(path: &str, host: &str) -> bool {
    path.strip_prefix(host)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
}

fn gather(node: &Node, pose: &Pose, tag: &str, out: &mut Vec<Body>) -> Result<(), Wrong> {
    let start = out.len();
    let mut own = Body {
        path: format!("{}{tag}", node.path),
        leaves: Vec::new(),
    };
    let mut cuts: Vec<Cut> = Vec::new();
    for child in node.nodes.iter().filter(|child| !child.poses.is_empty()) {
        let mut found = Vec::new();
        for (index, inner) in child.poses.iter().enumerate() {
            let placed = pose.then(inner);
            if child.solid || child.cut {
                leaves(child, &placed, &mut found);
            } else {
                let copy = if child.poses.len() > 1 {
                    format!("{tag}#{}", index + 1)
                } else {
                    tag.to_owned()
                };
                gather(child, &placed, &copy, out)?;
            }
        }
        if child.cut {
            cuts.push(Cut {
                leaves: found,
                name: child.path.clone(),
                host: child.host.clone(),
            });
        } else if child.solid {
            own.leaves.append(&mut found);
        }
    }
    for child in node.nodes.iter().filter(|child| child.solid) {
        for round in &child.rounds {
            own.leaves.extend(round.pieces.iter().map(|piece| {
                let placed = pose.then(&piece.pose);
                let leaf = Leaf::new(child.path.clone(), piece.shape.clone(), placed)
                    .with_kind(round.kind)
                    .filling();
                if piece.cut { leaf.hole() } else { leaf }
            }));
        }
    }
    let solid = !own.leaves.is_empty();
    for cut in cuts {
        let mut host = cut.host.as_deref();
        while let Some(next) = host.and_then(|path| {
            node.nodes
                .iter()
                .find(|child| child.cut && child.path == path)
        }) {
            host = next.host.as_deref();
        }
        let is_own = host.is_none_or(|path| {
            node.nodes
                .iter()
                .any(|child| child.solid && child.path == path)
        });
        if is_own && solid {
            own.leaves.extend(cut.leaves);
            continue;
        }
        let mut hit = false;
        for body in out.iter_mut().skip(start) {
            if host.is_none_or(|host| under(&body.path, host) || under(host, &body.path)) {
                body.leaves.extend(cut.leaves.iter().cloned());
                hit = true;
            }
        }
        if !hit {
            return Err((
                format!(
                    "`{}` removes material, but nothing is there to cut",
                    cut.name
                ),
                "join it on the shape it should cut".to_owned(),
            ));
        }
    }
    if solid {
        out.push(own);
    }
    Ok(())
}

pub fn bodies(root: &Node) -> Result<Vec<Body>, Wrong> {
    let mut out = Vec::new();
    if root.solid {
        let mut found = Vec::new();
        leaves(root, &Pose::default(), &mut found);
        for leaf in &mut found {
            leaf.cut = leaf.cut != root.cut;
        }
        out.push(Body {
            path: root.path.clone(),
            leaves: found,
        });
        return Ok(out);
    }
    if root.cut {
        let mut found = Vec::new();
        leaves(root, &Pose::default(), &mut found);
        for leaf in &mut found {
            leaf.cut = false;
        }
        out.push(Body {
            path: root.path.clone(),
            leaves: found,
        });
        return Ok(out);
    }
    gather(root, &Pose::default(), "", &mut out)?;
    Ok(out)
}
