use std::collections::BTreeMap;

use arc_design::{Design, Node};
use arc_solid::Body;
use arc_syntax::Lines as _;
use serde::Serialize;

use super::{Output, round_n};
use crate::Outcome;
use crate::folder::find;
use crate::show::weigh;

#[derive(Serialize)]
struct MovedPart {
    path: String,
    delta_mm: [f64; 3],
    flipped: bool,
}

#[derive(Serialize)]
struct VisualDiff {
    volume_old_mm3: f64,
    volume_new_mm3: f64,
    area_old_mm2: f64,
    area_new_mm2: f64,
    mass_old_kg: f64,
    mass_new_kg: f64,
    sheet_entities_old: usize,
    sheet_entities_new: usize,
    added: Vec<String>,
    removed: Vec<String>,
    moved: Vec<MovedPart>,
}

fn collect_poses<'a>(node: &'a Node, rel: &str, out: &mut BTreeMap<String, &'a Node>) {
    if node.solid && !node.cut {
        out.insert(rel.to_owned(), node);
    }
    for child in &node.nodes {
        let next = if rel.is_empty() {
            child.name.clone()
        } else {
            format!("{rel}.{}", child.name)
        };
        collect_poses(child, &next, out);
    }
}

fn totals(design: &Design, bodies: &[Body]) -> (f64, f64, f64) {
    let mut weighed = design.clone();
    weigh::fill(&mut weighed, bodies);
    let volume = weighed
        .root
        .fact("volume")
        .and_then(arc_design::Value::number)
        .map_or(0.0, |q| q.base * 1e9);
    let area = weighed
        .root
        .fact("area")
        .and_then(arc_design::Value::number)
        .map_or(0.0, |q| q.base * 1e6);
    let mass = weigh::mass(&weighed, bodies).unwrap_or(0.0);
    (volume, area, mass)
}

fn sheet_entities(design: &Design, bodies: &[Body]) -> usize {
    let laid = crate::folder::cache::laid::compose(design, bodies);
    let sheet = &laid.0;
    sheet.items.len() + sheet.frame.len()
}

pub(super) fn visual_diff(old: &str, new: &str, output: Output) -> Outcome {
    let (old_design, old_bodies) = find::build(old, None)?;
    let (new_design, new_bodies) = find::build(new, None)?;
    let (vol_old, area_old, mass_old) = totals(&old_design, &old_bodies);
    let (vol_new, area_new, mass_new) = totals(&new_design, &new_bodies);
    let ent_old = sheet_entities(&old_design, &old_bodies);
    let ent_new = sheet_entities(&new_design, &new_bodies);

    let (mut old_nodes, mut new_nodes) = (BTreeMap::new(), BTreeMap::new());
    collect_poses(&old_design.root, "", &mut old_nodes);
    collect_poses(&new_design.root, "", &mut new_nodes);

    let (mut added, mut removed, mut moved) = (Vec::new(), Vec::new(), Vec::new());
    for key in old_nodes.keys() {
        if !new_nodes.contains_key(key) {
            removed.push(key.clone());
        }
    }
    for (key, new_node) in &new_nodes {
        let Some(old_node) = old_nodes.get(key) else {
            added.push(key.clone());
            continue;
        };
        let (Some(before), Some(after)) = (old_node.poses.first(), new_node.poses.first()) else {
            continue;
        };
        let dx = round_n(after.at.x - before.at.x, 100.0);
        let dy = round_n(after.at.y - before.at.y, 100.0);
        let dz = round_n(after.at.z - before.at.z, 100.0);
        let flipped = before.x.dot(after.x) < -0.5 || before.y.dot(after.y) < -0.5;
        if dx.abs() > 0.01 || dy.abs() > 0.01 || dz.abs() > 0.01 || flipped {
            moved.push(MovedPart {
                path: key.clone(),
                delta_mm: [dx, dy, dz],
                flipped,
            });
        }
    }

    let report = VisualDiff {
        volume_old_mm3: round_n(vol_old, 100.0),
        volume_new_mm3: round_n(vol_new, 100.0),
        area_old_mm2: round_n(area_old, 100.0),
        area_new_mm2: round_n(area_new, 100.0),
        mass_old_kg: round_n(mass_old, 1000.0),
        mass_new_kg: round_n(mass_new, 1000.0),
        sheet_entities_old: ent_old,
        sheet_entities_new: ent_new,
        added,
        removed,
        moved,
    };
    if output == Output::Json {
        let body = serde_json::to_string_pretty(&report).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{body}\n"), true));
    }
    let mut out = String::new();
    let d_vol = report.volume_new_mm3 - report.volume_old_mm3;
    let d_area = report.area_new_mm2 - report.area_old_mm2;
    let d_mass = report.mass_new_kg - report.mass_old_kg;
    let d_ent = i64::try_from(report.sheet_entities_new).unwrap_or(0)
        - i64::try_from(report.sheet_entities_old).unwrap_or(0);
    out.line(format_args!(
        "vol {:.0}->{:.0} mm3 ({d_vol:+.0}) | area {:.0}->{:.0} mm2 ({d_area:+.0}) | mass {:.3}->{:.3} kg ({d_mass:+.3}) | entities {}->{} ({d_ent:+})",
        report.volume_old_mm3,
        report.volume_new_mm3,
        report.area_old_mm2,
        report.area_new_mm2,
        report.mass_old_kg,
        report.mass_new_kg,
        report.sheet_entities_old,
        report.sheet_entities_new
    ));
    for path in &report.added {
        out.line(format_args!("  + {path}"));
    }
    for path in &report.removed {
        out.line(format_args!("  - {path}"));
    }
    for part in &report.moved {
        let flip = if part.flipped { " [flipped]" } else { "" };
        out.line(format_args!(
            "  ~ {} moved ({:+.2}, {:+.2}, {:+.2}) mm{flip}",
            part.path, part.delta_mm[0], part.delta_mm[1], part.delta_mm[2]
        ));
    }
    Ok((out, true))
}
