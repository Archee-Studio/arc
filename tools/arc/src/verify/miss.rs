use std::collections::HashSet;

use arc_solid::{Body, Box3, Leaf, overlap};

use crate::body::seat::size;

const ALLOWED: f64 = 0.05;
const TOO_DEEP: f64 = 1.5;

pub(crate) fn misses(bodies: &[Body]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut out_set: HashSet<String> = HashSet::new();
    let mut useful: HashSet<&str> = HashSet::new();
    for body in bodies {
        let mut filled: HashSet<&str> = HashSet::new();
        for leaf in body.leaves.iter().filter(|leaf| !leaf.cut) {
            filled.insert(leaf.path.as_str());
        }
        let mut seen: HashSet<&str> = HashSet::new();
        for leaf in body.leaves.iter().filter(|leaf| leaf.cut) {
            let path = leaf.path.as_str();
            if filled.contains(path) || !seen.insert(path) || useful.contains(path) {
                continue;
            }
            let (mut tool, rest): (Vec<Leaf>, Vec<Leaf>) = body
                .leaves
                .iter()
                .cloned()
                .partition(|leaf| leaf.path == path);
            for leaf in &mut tool {
                leaf.cut = false;
            }
            let part = |leaves| Body {
                path: path.to_owned(),
                leaves,
            };
            if overlap(&part(tool), &part(rest), ALLOWED).is_some() {
                useful.insert(path);
            } else if out_set.insert(path.to_owned()) {
                out.push(path.to_owned());
            }
        }
    }
    out.retain(|path| !useful.contains(path.as_str()));
    out
}

pub(crate) struct Eaten {
    pub(crate) at: String,
    pub(crate) message: String,
    pub(crate) fix: String,
}

fn longest(leaves: &[Leaf]) -> f64 {
    let sizes = leaves.iter().map(|leaf| leaf.shape.bounds().size());
    sizes
        .map(|size| size.x.max(size.y).max(size.z))
        .fold(0.0, f64::max)
}

pub(crate) fn eaten(bodies: &[Body], path: &str) -> Option<Eaten> {
    bodies.iter().find_map(|body| {
        let (mut tool, rest): (Vec<Leaf>, Vec<Leaf>) = body
            .leaves
            .iter()
            .cloned()
            .partition(|leaf| leaf.path == path);
        if tool.is_empty() {
            return None;
        }
        for leaf in &mut tool {
            leaf.cut = false;
        }
        let part = |leaves| Body {
            path: path.to_owned(),
            leaves,
        };
        let tool = part(tool);
        let mut others: Vec<&str> = rest
            .iter()
            .filter(|leaf| leaf.cut)
            .map(|leaf| leaf.path.as_str())
            .collect();
        others.sort_unstable();
        others.dedup();
        let by = others.into_iter().find(|other| {
            let left = rest.iter().filter(|leaf| !leaf.cut || leaf.path != *other);
            overlap(&tool, &part(left.cloned().collect()), ALLOWED).is_some()
        })?;
        let own: Vec<Leaf> = rest
            .iter()
            .filter(|leaf| leaf.path == by)
            .cloned()
            .collect();
        let (deep, short) = (longest(&own), longest(&tool.leaves));
        let far = deep > TOO_DEEP * short;
        Some(Eaten {
            at: if far { by.to_owned() } else { path.to_owned() },
            message: if far {
                format!(
                    "{by} is {} mm long and cuts away all of {path}, which is {} mm",
                    size(deep),
                    size(short)
                )
            } else {
                format!("{path} removes nothing: {by} has cut all of it away already")
            },
            fix: if far {
                format!("make {by} less deep")
            } else {
                format!("leave out {path}, or move one of the two")
            },
        })
    })
}

fn nearest<'a>(
    leaves: impl Iterator<Item = &'a Leaf>,
    tool: Box3,
    path: &str,
) -> Option<(String, f64, &'static str)> {
    leaves
        .filter(|l| !l.cut && l.path != path)
        .map(|l| {
            (
                l.path.as_str(),
                super::witness::box_gap_and_axis(tool, l.bounds),
            )
        })
        .min_by(|a, b| {
            a.1.0
                .abs()
                .total_cmp(&b.1.0.abs())
                .then_with(|| a.1.0.total_cmp(&b.1.0))
        })
        .map(|(name, (gap, axis))| (name.to_owned(), gap, axis))
}

pub(super) fn miss_gap(bodies: &[Body], path: &str) -> Option<(String, f64, &'static str)> {
    let tool = bodies
        .iter()
        .flat_map(|b| &b.leaves)
        .filter(|l| l.cut && l.path == path)
        .map(|l| l.bounds)
        .reduce(|a, b| a.joined(&b))?;
    let host = bodies
        .iter()
        .filter(|b| b.leaves.iter().any(|l| l.cut && l.path == path))
        .flat_map(|b| &b.leaves);
    nearest(host, tool, path).or_else(|| nearest(bodies.iter().flat_map(|b| &b.leaves), tool, path))
}
