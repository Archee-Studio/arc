use arc_kernel::solid::{Body, Box3, FeatureKind, Leaf, Pose, V3};

use super::Node;
use super::bite::{bites, buried, sealed};
use super::room::spare;

type BodyError = (String, String);

struct Loose {
    leaves: Vec<Leaf>,
    path: String,
    host: Option<String>,
    cut: bool,
}

#[derive(Default)]
struct Metal<'a> {
    own: Vec<Leaf>,
    loose: Vec<Loose>,
    nodes: Vec<&'a Node>,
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

fn rounds(child: &Node, pose: &Pose, out: &mut Vec<Leaf>) {
    for round in &child.rounds {
        out.extend(round.pieces.iter().map(|piece| {
            let placed = pose.then(&piece.pose);
            let leaf = Leaf::new(child.path.clone(), piece.shape.clone(), placed)
                .with_kind(round.kind)
                .trimmed(&piece.trims)
                .filling();
            if piece.cut { leaf.hole() } else { leaf }
        }));
    }
}

fn collect<'a>(
    node: &'a Node,
    pose: &Pose,
    tag: &str,
    metal: &mut Metal<'a>,
    out: &mut Vec<Body>,
) -> Result<(), BodyError> {
    for child in node.nodes.iter().filter(|child| !child.poses.is_empty()) {
        metal.nodes.push(child);
        let mut found = Vec::new();
        for (index, inner) in child.poses.iter().enumerate() {
            let placed = pose.then(inner);
            if child.solid || child.cut {
                leaves(child, &placed, &mut found);
                continue;
            }
            let copy = if child.poses.len() > 1 {
                format!("{tag}#{}", index + 1)
            } else {
                tag.to_owned()
            };
            if !child.fused {
                gather(child, &placed, &copy, out)?;
                continue;
            }
            let mut inside = Metal::default();
            collect(child, &placed, &copy, &mut inside, out)?;
            found.append(&mut inside.own);
            metal.nodes.append(&mut inside.nodes);
            metal.loose.extend(inside.loose.into_iter().map(|mut one| {
                let _ = one.host.get_or_insert_with(|| child.path.clone());
                one
            }));
        }
        if child.cut || child.fused {
            if child.fused {
                rounds(child, pose, &mut found);
            }
            metal.loose.push(Loose {
                leaves: found,
                path: child.path.clone(),
                host: child.host.clone(),
                cut: child.cut,
            });
        } else {
            metal.own.append(&mut found);
        }
    }
    for child in node.nodes.iter().filter(|child| child.solid) {
        rounds(child, pose, &mut metal.own);
    }
    Ok(())
}

fn held<'a>(top: &str, nodes: &[&'a Node], host: Option<&'a str>) -> Option<&'a str> {
    let mut at = host?;
    for _ in 0..=nodes.len() {
        let Some(node) = nodes.iter().find(|node| node.path == at) else {
            return Some(at);
        };
        at = if node.cut || node.fused {
            node.host.as_deref()?
        } else if node.solid {
            let (whole, _) = at.rsplit_once('.')?;
            if whole == top {
                return None;
            }
            whole
        } else {
            return Some(at);
        };
    }
    None
}

fn melt(bodies: &mut [Body], one: Loose, host: &str) -> Result<(), BodyError> {
    let near = |body: &Body| {
        let own = body.path.split('#').next().unwrap_or_default();
        under(host, own).then_some(own.len())
    };
    let most = bodies.iter().filter_map(near).max();
    let mut found = bodies
        .iter_mut()
        .filter(|body| most.is_some() && near(body) == most);
    match (found.next(), found.next()) {
        (Some(body), None) => {
            body.leaves.extend(one.leaves);
            Ok(())
        }
        (None, _) => Err((
            format!("`{}` is metal of `{host}`, which has none of its own", one.path),
            "join it on a solid".to_owned(),
        )),
        _ => Err((
            format!("`{}` is metal of `{host}`, which stands in more than one place", one.path),
            "put it inside that part".to_owned(),
        )),
    }
}

fn idle(cut: &Loose, host: &str) -> BodyError {
    (
        format!("`{}` removes nothing: it lies outside the metal of `{host}`", cut.path),
        "check its place: a side such as `bottom` counts from the box around the host".to_owned(),
    )
}

fn gather(node: &Node, pose: &Pose, tag: &str, out: &mut Vec<Body>) -> Result<(), BodyError> {
    let start = out.len();
    let mut metal = Metal::default();
    collect(node, pose, tag, &mut metal, out)?;
    let Metal {
        own: leaves,
        loose,
        nodes,
    } = metal;
    let mut own = Body {
        path: format!("{}{tag}", node.path),
        leaves,
    };
    let (cuts, solids): (Vec<Loose>, Vec<Loose>) = loose.into_iter().partition(|one| one.cut);
    for one in solids {
        let host = one.host.clone();
        match held(&node.path, &nodes, host.as_deref()) {
            None => own.leaves.extend(one.leaves),
            Some(host) => melt(out.get_mut(start..).unwrap_or_default(), one, host)?,
        }
    }
    let solid = !own.leaves.is_empty();
    let (bare, metal) = if cuts.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        let bare = out.get(start..).unwrap_or_default().to_vec();
        (bare, own.leaves.clone())
    };
    for cut in cuts {
        let host = held(&node.path, &nodes, cut.host.as_deref());
        if host.is_none() && solid {
            if !bites(&cut.leaves, &metal) {
                return Err(idle(&cut, &node.path));
            }
            own.leaves.extend(cut.leaves);
            continue;
        }
        let (mut hit, mut bit) = (false, false);
        for (body, bare) in out.iter_mut().skip(start).zip(&bare) {
            if host.is_none_or(|host| under(&body.path, host) || under(host, &body.path)) {
                body.leaves.extend(cut.leaves.iter().cloned());
                hit = true;
                bit = bit || bites(&cut.leaves, &bare.leaves);
            }
        }
        if !hit {
            return Err((
                format!(
                    "`{}` removes material, but nothing is there to cut",
                    cut.path
                ),
                "join it on the shape it should cut".to_owned(),
            ));
        }
        if !bit {
            return Err(idle(&cut, host.unwrap_or(&node.path)));
        }
    }
    if solid {
        out.push(own);
    }
    Ok(())
}

pub fn bodies(root: &Node) -> Result<Vec<Body>, BodyError> {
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
    out.iter().try_for_each(|body| lost(root, body))?;
    for body in &mut out {
        spare(root, body);
        held_in(body);
    }
    Ok(out)
}

fn lost(root: &Node, body: &Body) -> Result<(), BodyError> {
    if let Some(cut) = sealed(body) {
        return Err((
            format!("`{}` is shut in on all sides inside the metal of `{}`, so nothing opens it", cut.path, body.path),
            "it sits too deep: `lift` counts out of the face, so a larger one brings it up".to_owned(),
        ));
    }
    let rolls = |leaf: &Leaf| {
        let own = leaf.path.strip_prefix(root.path.as_str()).unwrap_or(&leaf.path);
        let node = root.find(own.trim_start_matches('.'));
        node.is_some_and(|node| node.hint("cad", "rolling").is_some())
    };
    if !body.leaves.iter().any(rolls)
        && let Some(leaf) = buried(body)
    {
        return Err((
            format!("`{}` adds nothing: it lies inside the metal of `{}`", leaf.path, body.path),
            "check its place and its sizes, or leave it out".to_owned(),
        ));
    }
    Ok(())
}

fn held_in(body: &mut Body) {
    let metal = body.leaves.iter().filter(|leaf| !leaf.cut && !leaf.fill);
    let Some(room) = Box3::around(metal.flat_map(|leaf| [leaf.bounds.low, leaf.bounds.high])) else {
        return;
    };
    for leaf in body.leaves.iter_mut().filter(|leaf| !leaf.cut && leaf.fill) {
        let (low, high) = (leaf.bounds.low, leaf.bounds.high);
        let low = V3::new(low.x.max(room.low.x), low.y.max(room.low.y), low.z.max(room.low.z));
        let high = V3::new(high.x.min(room.high.x), high.y.min(room.high.y), high.z.min(room.high.z));
        if low.x <= high.x && low.y <= high.y && low.z <= high.z {
            leaf.bounds = Box3 { low, high };
        }
    }
}
