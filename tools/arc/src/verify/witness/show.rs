use arc_design::Design;
use arc_solid::{Body, Box3};
use arc_syntax::Lines as _;

use super::{MAX_SHOWN_PARTS, PartWitness};
use crate::ask::advice;
use crate::ask::note::Note;
use crate::body::clash::Clash;
use crate::engine::{self, Run};
use crate::failure::Failure;
use crate::folder::record::Problem;
use crate::show::owed::{self, Sheet};
use crate::show::steps::{self, Order};
use crate::verify::cascade::Filtered;
use crate::verify::miss::{eaten, miss_gap};
use crate::verify::only::{Only, Show};
use crate::verify::place;

const TOUCHES_NEEDLE: &str = "touches nothing that reaches ";

pub(crate) struct FindingText<'a> {
    pub(crate) file: &'a str,
    pub(crate) design: &'a Design,
    pub(crate) bodies: &'a [Body],
    pub(crate) clashes: &'a [Clash],
    pub(crate) crossed: &'a [Problem],
    pub(crate) broken: &'a [Problem],
    pub(crate) misses: &'a [String],
    pub(crate) strays: &'a [Problem],
    pub(crate) notes: &'a [Note],
    pub(crate) runs: &'a [Run],
    pub(crate) failures: &'a [Failure],
    pub(crate) sheets: &'a [Sheet],
    pub(crate) order: &'a Order,
    pub(crate) stuck: &'a [PartWitness],
    pub(crate) filtered: &'a Filtered<'a>,
}

pub(crate) fn format_one(w: &PartWitness) -> String {
    let blockers_text = if w.blockers.is_empty() {
        "no axis-aligned blocker found".to_owned()
    } else {
        w.blockers
            .iter()
            .map(|b| {
                format!(
                    "{} (overlap {:.1} mm; {} {:.1} mm, {} {:.1} mm)",
                    b.body, b.overlap_mm, b.u_axis, b.u_overlap_mm, b.v_axis, b.v_overlap_mm
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    if let Some(enclosing) = &w.enclosing_body {
        format!(
            "stuck {}: trapped inside {} on all 6 axes; easiest {} blocked by {}",
            w.part, enclosing, w.best_axis, blockers_text
        )
    } else {
        format!(
            "stuck {}: easiest {} blocked by {}",
            w.part, w.best_axis, blockers_text
        )
    }
}

#[cfg(test)]
pub(crate) fn show(witnesses: &[PartWitness], out: &mut String) {
    if witnesses.is_empty() {
        return;
    }
    for w in witnesses.iter().take(MAX_SHOWN_PARTS) {
        out.line(format_args!("    {}", format_one(w)));
    }
    let more = witnesses.len().saturating_sub(MAX_SHOWN_PARTS);
    if more > 0 {
        out.line(format_args!("    ... and {more} more stuck parts"));
    }
}

pub(crate) fn show_order(witnesses: &[PartWitness], order: &Order, out: &mut String) {
    if witnesses.is_empty() {
        return;
    }
    for w in witnesses.iter().take(MAX_SHOWN_PARTS) {
        out.line(format_args!("    {}", format_one(w)));
    }
    let total_stuck = order
        .stuck
        .iter()
        .flat_map(|s| s.bodies.iter())
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        .max(witnesses.len());
    let more = total_stuck.saturating_sub(MAX_SHOWN_PARTS);
    if more > 0 {
        out.line(format_args!("    ... and {more} more stuck parts"));
    }
}

pub(crate) fn box_gap_and_axis(a: Box3, b: Box3) -> (f64, &'static str) {
    let (dx_pos, dx_neg) = (b.low.x - a.high.x, a.low.x - b.high.x);
    let (dy_pos, dy_neg) = (b.low.y - a.high.y, a.low.y - b.high.y);
    let (dz_pos, dz_neg) = (b.low.z - a.high.z, a.low.z - b.high.z);
    let sx = dx_pos.max(dx_neg);
    let sy = dy_pos.max(dy_neg);
    let sz = dz_pos.max(dz_neg);
    if sx <= 0.0 && sy <= 0.0 && sz <= 0.0 {
        let gap = sx.max(sy).max(sz);
        let axis = if sx >= sy && sx >= sz {
            if dx_pos >= dx_neg { "+x" } else { "-x" }
        } else if sy >= sz {
            if dy_pos >= dy_neg { "+y" } else { "-y" }
        } else if dz_pos >= dz_neg {
            "+z"
        } else {
            "-z"
        };
        (gap, axis)
    } else {
        let gx = sx.max(0.0);
        let gy = sy.max(0.0);
        let gz = sz.max(0.0);
        let gap = gx.hypot(gy).hypot(gz);
        let axis = if gx >= gy && gx >= gz {
            if dx_pos >= dx_neg { "+x" } else { "-x" }
        } else if gy >= gz {
            if dy_pos >= dy_neg { "+y" } else { "-y" }
        } else if dz_pos >= dz_neg {
            "+z"
        } else {
            "-z"
        };
        (gap, axis)
    }
}

pub(crate) fn nearest_body_gap(bodies: &[Body], path: &str) -> Option<(String, f64, &'static str)> {
    let target = bodies
        .iter()
        .filter(|b| b.path == path || crate::verify::under(&b.path, path))
        .filter_map(Body::bounds)
        .reduce(|a, b| a.joined(&b))?;
    bodies
        .iter()
        .filter(|b| b.path != path && !crate::verify::under(&b.path, path))
        .filter_map(|b| Some((b.path.as_str(), box_gap_and_axis(target, b.bounds()?))))
        .min_by(|a, b| {
            a.1.0
                .abs()
                .total_cmp(&b.1.0.abs())
                .then_with(|| a.1.0.total_cmp(&b.1.0))
        })
        .map(|(name, (gap, axis))| (name.to_owned(), gap, axis))
}

pub(crate) fn show_clash(design: &Design, clash: &Clash, out: &mut String) {
    let [x, y, z] = clash.at;
    let depth = clash
        .depth_mm
        .map_or_else(String::new, |d| format!(" (overlap {d:.1} mm)"));
    out.line(format_args!(
        "{}{} and {} are in the same place near [{x:.1}, {y:.1}, {z:.1}] mm{depth}",
        place(design, &clash.a),
        clash.a,
        clash.b
    ));
    out.line(format_args!("    fix: {}", clash.fix()));
    if let Some(hint) = clash.escape_hint() {
        out.line(format_args!("    escape: {hint}"));
    }
}

pub(crate) fn show_note(bodies: &[Body], note: &Note, out: &mut String) {
    if note.message.contains(TOUCHES_NEEDLE)
        && let Some((target, gap, axis)) = nearest_body_gap(bodies, &note.at)
    {
        let mut enriched = note.clone();
        let detail = if gap < 0.0 {
            format!(
                "nearest body '{target}' bounds overlap by {:.1} mm along {axis}",
                -gap
            )
        } else {
            format!("nearest body '{target}' is {gap:.1} mm away along {axis}")
        };
        enriched.message = format!("{} ({detail})", note.message);
        enriched.show(out);
        return;
    }
    note.show(out);
}

pub(crate) fn show_findings(view: &FindingText<'_>, show: Show<'_>, out: &mut String) {
    let fail = show.has(Only::Fail);
    if fail && view.filtered.suppressed > 0 {
        for problem in &view.filtered.shown {
            problem.show(out, "");
        }
        if let Some(footer) = view.filtered.footer() {
            out.line(format_args!("{footer}"));
        }
        return;
    }
    if fail {
        advice::show(view.failures, &view.design.root.path, view.file, out);
    }
    for clash in view.clashes.iter().filter(|_| fail) {
        show_clash(view.design, clash, out);
    }
    for miss in view.misses.iter().filter(|_| fail) {
        if let Some(eaten) = eaten(view.bodies, miss) {
            out.line(format_args!(
                "{}{}",
                place(view.design, &eaten.at),
                eaten.message
            ));
            out.line(format_args!("    fix: {}", eaten.fix));
            continue;
        }
        let why = miss_gap(view.bodies, miss).map_or_else(
            || "it does not reach the material".to_owned(),
            |(target, gap, axis)| {
                format!("nearest solid '{target}' is {gap:.1} mm away along {axis}")
            },
        );
        out.line(format_args!(
            "{}{miss} removes nothing: {why}",
            place(view.design, miss)
        ));
        out.line(format_args!(
            "    fix: `join it in FACE` sinks it into a face, `on FACE` stands it outside"
        ));
    }
    if show.has(Only::Notes) {
        for note in view.notes {
            show_note(view.bodies, note, out);
        }
        if view.bodies.is_empty() {
            out.line(format_args!(
                "note: {} has no shape, so there is nothing to draw",
                view.design.root.path
            ));
        }
    }
    if show.all() {
        engine::show(view.design, view.runs, out);
    }
    for stray in view.strays.iter().filter(|_| fail) {
        stray.show(out, "fix: ");
    }
    for problem in view.crossed.iter().chain(view.broken).filter(|_| fail) {
        problem.show(out, "");
    }
    if fail && view.filtered.suppressed == 0 {
        owed::show(view.sheets, out);
        if view.clashes.is_empty() {
            steps::show(view.order, out);
            show_order(view.stuck, view.order, out);
        }
    }
}
