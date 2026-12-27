use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use arc_design::{Design, Node, Value};
use arc_dossier::Sheets;
use arc_solid::{Body, Leaf, Pose};
use arc_syntax::Lines as _;

use super::Export;
use super::Solved;
use super::complete;
use super::write;
use crate::Outcome;
use crate::folder::find;
use crate::show::owed::{self, Gap};

pub(crate) struct Found<'d> {
    pub(crate) node: &'d Node,
    pub(super) body: &'d Body,
    pose: Pose,
    pose_exact: bool,
    pub(crate) count: usize,
}

pub(crate) struct Bought<'d> {
    pub(crate) node: &'d Node,
    pub(crate) count: usize,
}

fn bought(node: &Node) -> bool {
    let std = node.facts.iter().any(|fact| fact.file.starts_with("std/"));
    let code = node.fact("code").and_then(Value::text);
    std && code.is_some_and(|code| !code.is_empty())
}

fn subtree_counts(bodies: &[Body]) -> HashMap<&str, usize> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for body in bodies {
        let mut path = body.path.split('#').next().unwrap_or("");
        while !path.is_empty() {
            *counts.entry(path).or_insert(0) += 1;
            match path.rsplit_once('.') {
                Some((parent, _)) => path = parent,
                None => break,
            }
        }
    }
    counts
}

fn line<'d>(root: &'d Node, path: &str) -> Option<Vec<&'d Node>> {
    let rest = path.strip_prefix(root.path.as_str())?;
    let mut out = vec![root];
    for name in rest.split('.').filter(|name| !name.is_empty()) {
        let next = out.last()?.nodes.iter().find(|node| node.name == name)?;
        out.push(next);
    }
    Some(out)
}

fn coded(node: &Node) -> Option<&str> {
    node.fact("code").and_then(Value::text)
}

fn names<'d>(left: &[Bought<'d>]) -> Vec<&'d str> {
    let mut out: Vec<&str> = Vec::new();
    for one in left {
        if !out.contains(&one.node.of.as_str()) {
            out.push(&one.node.of);
        }
    }
    out
}

pub(crate) fn found<'d>(root: &'d Node, bodies: &'d [Body]) -> (Vec<Found<'d>>, Vec<Bought<'d>>) {
    let mut made: Vec<Found<'d>> = Vec::new();
    let mut left: Vec<Bought<'d>> = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let counts = subtree_counts(bodies);
    let own = |node: &Node| counts.get(node.path.as_str()).copied().unwrap_or(0);
    for body in bodies {
        let path = body.path.split('#').next().unwrap_or("");
        let Some(mut nodes) = line(root, path) else {
            continue;
        };
        if let Some(at) = nodes.iter().skip(1).position(|node| bought(node)) {
            nodes.truncate(at + 2);
            let Some(node) = nodes.last().filter(|node| seen.insert(&node.path)) else {
                continue;
            };
            let count = nodes.iter().map(|node| node.poses.len().max(1)).product();
            let known =
                |one: &&mut Bought<'_>| one.node.of == node.of && coded(one.node) == coded(node);
            match left.iter_mut().find(known) {
                Some(one) => one.count += count,
                None => left.push(Bought { node, count }),
            }
            continue;
        }
        if nodes.last().is_some_and(|node| own(node) > 1) {
            let solid = |node: &&Node| node.solid && !node.cut;
            let inner = nodes.last().and_then(|node| node.nodes.iter().find(solid));
            nodes.extend(inner);
        } else {
            let single = |node: &&Node| own(node) == 1;
            let told = |node: &&Node| node.fact("name").or(node.fact("material")).is_some();
            let mut outer = nodes.iter().skip(1);
            let first = outer.position(single);
            let called = nodes.iter().skip(1);
            let called = called
                .into_iter()
                .position(|node| single(node) && told(node));
            if let Some(at) = called.or(first) {
                nodes.truncate(at + 2);
            }
        }
        let pose_exact = nodes.iter().skip(1).all(|node| node.poses.len() <= 1);
        let pose = nodes
            .iter()
            .skip(1)
            .filter_map(|node| node.poses.first())
            .fold(Pose::default(), |pose, inner| pose.then(inner));
        let Some(node) = nodes.last() else { continue };
        let known =
            |one: &Found<'_>| one.node.alike(node) && one.body.leaves.len() == body.leaves.len();
        match made.iter().position(known).and_then(|at| made.get_mut(at)) {
            Some(one) => one.count += 1,
            None => made.push(Found {
                node,
                body,
                pose,
                pose_exact,
                count: 1,
            }),
        }
    }
    (made, left)
}

pub(crate) fn home(found: &Found<'_>) -> Body {
    let back = found.pose.inverse();
    let leaves = found.body.leaves.iter().map(|leaf| {
        Leaf::new(leaf.path.clone(), leaf.shape.clone(), back.then(&leaf.pose)).like(leaf)
    });
    Body {
        path: found.node.path.clone(),
        leaves: leaves.collect(),
    }
}

pub(crate) fn short<'p>(root: &Node, path: &'p str) -> &'p str {
    path.strip_prefix(root.path.as_str())
        .map_or(path, |name| name.trim_start_matches('.'))
}

pub(crate) fn item(root: &Node, bodies: &[Body], name: &str) -> Option<usize> {
    let (made, _) = found(root, bodies);
    let at = made
        .iter()
        .position(|one| short(root, &one.node.path) == name)?;
    Some(at + 1)
}

pub(super) fn alone(
    whole: &Design,
    name: &str,
    item: usize,
    one: &Found<'_>,
) -> Result<Option<(Design, Vec<Body>)>, String> {
    if one.pose_exact {
        let Some(mut part) = whole.part(name) else {
            return Ok(None);
        };
        let mut body = home(one);
        body.path.clone_from(&one.body.path);
        let own = vec![body];
        find::finish(Some(whole), Some(item), &mut part, &own)?;
        return Ok(Some((part, own)));
    }
    let Some((part, mut own)) = find::inner(whole, name, Some(item))? else {
        return Ok(None);
    };
    let whole_shape = |own: &Body| own.leaves.len() == one.body.leaves.len();
    if own.len() != 1 || !own.iter().all(whole_shape) {
        own = vec![home(one)];
    }
    Ok(Some((part, own)))
}

pub(super) fn sheets(root: &Node, bodies: &[Body]) -> Sheets {
    if bodies.len() < 2 {
        return Sheets {
            made: Vec::new(),
            bought: Vec::new(),
        };
    }
    let (made, left) = found(root, bodies);
    let made = made.iter().map(|one| {
        let material = one.node.fact("material").and_then(Value::text);
        (
            short(root, &one.node.path).to_owned(),
            material.map(str::to_owned),
        )
    });
    Sheets {
        made: made.collect(),
        bought: names(&left).into_iter().map(str::to_owned).collect(),
    }
}

pub(crate) fn owed(whole: &Design, bodies: &[Body]) -> Vec<(String, Vec<Gap>)> {
    if bodies.len() < 2 {
        return Vec::new();
    }
    let (found, _) = found(&whole.root, bodies);
    let indexed: Vec<(usize, &Found<'_>)> = found.iter().enumerate().collect();
    crate::pool::map_lpt(
        &indexed,
        |(_, one)| one.body.leaves.len(),
        |&(at, one)| {
            let name = short(&whole.root, &one.node.path);
            let mut part = whole.part(name)?;
            arc_cad::handed(whole, &mut part);
            arc_cad::numbered(whole, &mut part, || Some(at + 1));
            crate::gap::follow::followed(&mut part).ok()?;
            Some((
                name.to_owned(),
                owed::owed(&part, std::slice::from_ref(one.body)),
            ))
        },
    )
    .into_iter()
    .flatten()
    .collect()
}

const OUTPUT_EXTENSIONS: &[&str] = &[
    "dxf", "dwg", "svg", "pdf", "png", "step", "stp", "stl", "glb", "gltf", "urdf", "mjcf", "typ",
    "docx", "tex",
];

fn has_output_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            OUTPUT_EXTENSIONS
                .iter()
                .any(|known| ext.eq_ignore_ascii_case(known))
        })
}

pub(crate) fn parts(
    file: &str,
    export: Export<'_>,
    params: Option<&str>,
    out: Option<String>,
) -> Outcome {
    if Path::new(file).is_dir() {
        return Err("--parts needs one .arcl file, not a folder\n".to_owned());
    }
    if let Some(out) = &out {
        let path = Path::new(out);
        if !path.is_dir() && has_output_extension(path) {
            return Err(format!(
                "{out} looks like a file path, not a folder\n    fix: with --parts, pass a folder such as --out outputs/; for one file of chosen parts, `arc render {file} --part A,B --to dxf,pdf -o {out}`\n"
            ));
        }
        std::fs::create_dir_all(path).map_err(|err| {
            format!("{out} cannot be made: {err}\n    fix: with --parts, --out names a folder\n")
        })?;
    }
    let library = find::library(file)?;
    let swaps = match params {
        Some(source) => crate::tune::params::load(&library, None, source)?,
        None => Vec::new(),
    };
    let (whole, bodies) = find::raw_with(&library, None, &swaps)?;
    let mut design = whole.clone();
    crate::gap::follow::followed(&mut design)?;
    let mut report = None;
    if !export.dossiers.is_empty() {
        let mut full = whole.clone();
        find::finish(None, None, &mut full, &bodies)?;
        report = Some(full);
    }
    let solved = Solved {
        design: &design,
        bodies: &bodies,
        report: report.as_ref().unwrap_or(&design),
    };
    if bodies.len() < 2 {
        let text = write(file, export, solved, None, out)?;
        let ok = complete(&text);
        return Ok((text, ok));
    }
    let part_export = Export {
        forms: export.forms,
        dossiers: &[],
        pmi: export.pmi,
    };
    let (made, left) = found(&design.root, &bodies);
    let assembly_written = write(file, export, solved, None, out.clone())?;
    let out_ref = &out;
    let whole_ref = &whole;
    let design_ref = &design;
    let indexed: Vec<(usize, &Found<'_>)> = made.iter().enumerate().collect();
    let results = crate::pool::try_map_lpt(
        &indexed,
        |(_, one)| one.body.leaves.len(),
        |&(at, one)| {
            let path = one.node.path.as_str();
            let name = short(&design_ref.root, path);
            let Some((part, own)) = alone(whole_ref, name, at + 1, one)? else {
                return Ok::<_, String>(None);
            };
            let gaps = owed::owed(&part, &own);
            let solved = Solved {
                design: &part,
                bodies: &own,
                report: &part,
            };
            let written = write(file, part_export, solved, Some(name), out_ref.clone())?;
            Ok(Some((name, gaps, written)))
        },
    )?;
    let mut text = assembly_written;
    let mut owed: Vec<(Gap, Vec<&str>)> = Vec::new();
    for (name, gaps, written) in results.into_iter().flatten() {
        for gap in gaps {
            match owed.iter_mut().find(|(known, _)| known.what == gap.what) {
                Some((_, names)) => names.push(name),
                None => owed.push((gap, vec![name])),
            }
        }
        text.push_str(&written);
    }
    let kinds = if made.len() == 1 { "part" } else { "parts" };
    text.line(format_args!("{} different made {kinds}", made.len()));
    if !left.is_empty() {
        text.line(format_args!(
            "bought parts, not drawn: {}",
            names(&left).join(", ")
        ));
    }
    for (gap, names) in &owed {
        text.line(format_args!("{} on {}", gap.what, names.join(", ")));
        text.line(format_args!("    fix: {}", gap.fix));
    }
    let ok = complete(&text);
    Ok((text, ok))
}

#[cfg(test)]
#[path = "parts.test.rs"]
mod tests;
