mod ascii;
mod mating;
mod step;

pub(super) use step::is_step;

use arc_design::{Design, Node, Value};
use arc_solid::{Body, Box3};
use arc_syntax::Lines as _;
use clap::{Args as Group, ValueEnum};
use serde::Serialize;

use crate::Outcome;
use crate::folder::find;
use crate::show::weigh;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Output {
    Text,
    Json,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(super) enum View {
    Front,
    Left,
    Top,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "CLI inspect flags map directly to clap boolean options"
)]
#[derive(Group)]
pub(super) struct Args {
    #[arg(help = "Path to a .arcl, .step, or .stp file")]
    file: String,
    #[arg(
        long,
        value_enum,
        num_args = 0..=1,
        default_missing_value = "front",
        conflicts_with_all = ["bounds", "mating", "crops", "risk_zones", "sheet_fit", "fast_check", "md", "clash"],
        help = "Render an 80x28 ASCII orthographic projection (front|left|top)"
    )]
    ascii: Option<View>,
    #[arg(
        long,
        conflicts_with_all = ["ascii", "mating", "crops", "risk_zones", "sheet_fit", "fast_check", "md", "clash"],
        help = "Print compact 1-line-per-part world AABB table"
    )]
    bounds: bool,
    #[arg(
        long,
        conflicts_with_all = ["ascii", "bounds", "crops", "risk_zones", "sheet_fit", "fast_check", "md", "clash"],
        help = "Print contact, clearance, and overlap pairs between adjacent solids"
    )]
    mating: bool,
    #[arg(
        long,
        conflicts_with_all = ["ascii", "bounds", "mating", "risk_zones", "sheet_fit", "fast_check", "md", "clash"],
        help = "Print top-4 highest-density / M6-flagged crop rectangles (mm + px)"
    )]
    crops: bool,
    #[arg(
        long,
        conflicts_with_all = ["ascii", "bounds", "mating", "crops", "sheet_fit", "fast_check", "md", "clash"],
        help = "Print per-quadrant vector visual risk heatmap"
    )]
    risk_zones: bool,
    #[arg(
        long,
        conflicts_with_all = ["ascii", "bounds", "mating", "crops", "risk_zones", "fast_check", "md", "clash"],
        help = "Recommend optimal ISO sheet and scale from 3D extents"
    )]
    sheet_fit: bool,
    #[arg(
        long,
        conflicts_with_all = ["ascii", "bounds", "mating", "crops", "risk_zones", "sheet_fit", "md", "clash"],
        help = "Run vector-only smoke render with M6 and drawing checks"
    )]
    fast_check: bool,
    #[arg(
        long,
        conflicts_with_all = ["ascii", "bounds", "mating", "crops", "risk_zones", "sheet_fit", "fast_check", "clash", "json"],
        help = "Print Markdown summary for a .step/.stp file"
    )]
    md: bool,
    #[arg(
        long,
        value_name = "PATH",
        conflicts_with_all = ["ascii", "bounds", "mating", "crops", "risk_zones", "sheet_fit", "fast_check", "md"],
        help = "Check AABB clashes against another .step/.stp or .arcl file"
    )]
    clash: Option<String>,
    #[arg(
        long,
        requires = "clash",
        default_value_t = 0.05,
        value_name = "MM",
        help = "Clash overlap allowance in mm (default: 0.05)"
    )]
    allowance: f64,
    #[arg(long, help = "Print JSON output")]
    json: bool,
}

impl Args {
    pub(super) fn of(file: String, output: Output) -> Self {
        Self {
            file,
            ascii: None,
            bounds: false,
            mating: false,
            crops: false,
            risk_zones: false,
            sheet_fit: false,
            fast_check: false,
            md: false,
            clash: None,
            allowance: 0.05,
            json: output == Output::Json,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct BoundRow {
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) x_mm: [f64; 2],
    pub(crate) y_mm: [f64; 2],
    pub(crate) z_mm: [f64; 2],
    pub(crate) size_mm: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) host: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) mass_kg: Option<f64>,
}

pub(super) fn round1(v: f64) -> f64 {
    let r = (v * 10.0).round() / 10.0;
    if r == 0.0 { 0.0 } else { r }
}

pub(crate) fn short_name(root_name: &str, path: &str) -> String {
    path.strip_prefix(root_name)
        .and_then(|rest| rest.strip_prefix('.'))
        .unwrap_or(path)
        .to_owned()
}

fn find_node<'a>(root: &'a Node, path: &str) -> Option<&'a Node> {
    if root.path == path {
        return Some(root);
    }
    root.walk().find(|node| node.path == path)
}

pub(crate) fn body_items(design: &Design, bodies: &[Body]) -> Vec<(String, Box3, Option<String>)> {
    let mut out = Vec::new();
    for body in bodies {
        let mut by_leaf: std::collections::BTreeMap<String, Box3> =
            std::collections::BTreeMap::new();
        for leaf in body.leaves.iter().filter(|l| !l.cut) {
            let b = leaf.bounds;
            by_leaf
                .entry(leaf.path.clone())
                .and_modify(|acc| {
                    acc.low.x = acc.low.x.min(b.low.x);
                    acc.low.y = acc.low.y.min(b.low.y);
                    acc.low.z = acc.low.z.min(b.low.z);
                    acc.high.x = acc.high.x.max(b.high.x);
                    acc.high.y = acc.high.y.max(b.high.y);
                    acc.high.z = acc.high.z.max(b.high.z);
                })
                .or_insert(b);
        }
        if by_leaf.len() > 1 && bodies.len() <= 2 {
            for (path, bounds) in by_leaf {
                let host = find_node(&design.root, &path).and_then(|node| node.host.clone());
                let name = short_name(&design.root.name, &path);
                out.push((name, bounds, host));
            }
            continue;
        }
        let Some(bounds) = body.bounds() else {
            continue;
        };
        let host = find_node(&design.root, &body.path).and_then(|node| node.host.clone());
        let name = short_name(&design.root.name, &body.path);
        out.push((name, bounds, host));
    }
    out
}

pub(crate) fn bounds_rows(design: &Design, bodies: &[Body]) -> Vec<BoundRow> {
    let mut weighed = design.clone();
    weigh::fill(&mut weighed, bodies);
    let mut out = Vec::new();
    for body in bodies {
        let Some(b) = body.bounds() else {
            continue;
        };
        let node = find_node(&weighed.root, &body.path);
        let host = node.and_then(|n| n.host.clone());
        let mass_kg = node
            .and_then(|n| n.fact("mass"))
            .and_then(Value::number)
            .map(|q| (q.base * 1000.0).round() / 1000.0);
        let size = [
            round1(b.high.x - b.low.x),
            round1(b.high.y - b.low.y),
            round1(b.high.z - b.low.z),
        ];
        out.push(BoundRow {
            name: short_name(&design.root.name, &body.path),
            path: body.path.clone(),
            x_mm: [round1(b.low.x), round1(b.high.x)],
            y_mm: [round1(b.low.y), round1(b.high.y)],
            z_mm: [round1(b.low.z), round1(b.high.z)],
            size_mm: size,
            host,
            mass_kg,
        });
    }
    out
}

pub(super) fn render_bounds_text(rows: &[BoundRow]) -> String {
    if rows.is_empty() {
        return "bounds: no solids\n".to_owned();
    }
    let mut out = String::new();
    out.line(format_args!(
        "name | X [x0..x1] | Y [y0..y1] | Z [z0..z1] | size | host | mass"
    ));
    for row in rows {
        let host = row.host.as_deref().unwrap_or("-");
        let mass = row
            .mass_kg
            .map_or_else(|| "-".to_owned(), |m| format!("{m:.3} kg"));
        out.line(format_args!(
            "{} | [{:.1}..{:.1}] | [{:.1}..{:.1}] | [{:.1}..{:.1}] | {:.1}x{:.1}x{:.1} | {host} | {mass}",
            row.name,
            row.x_mm[0],
            row.x_mm[1],
            row.y_mm[0],
            row.y_mm[1],
            row.z_mm[0],
            row.z_mm[1],
            row.size_mm[0],
            row.size_mm[1],
            row.size_mm[2]
        ));
    }
    out
}

pub(super) fn run(args: Args) -> Outcome {
    let output = if args.json {
        Output::Json
    } else {
        Output::Text
    };
    if let Some(target) = args.clash.as_deref() {
        return step::run_clash(&args.file, target, args.allowance, output);
    }
    if step::is_step(&args.file) {
        if args.crops {
            return Err("--crops requires an .arcl file\n".to_owned());
        }
        if args.risk_zones {
            return Err("--risk-zones requires an .arcl file\n".to_owned());
        }
        if args.sheet_fit {
            return Err("--sheet-fit requires an .arcl file\n".to_owned());
        }
        if args.fast_check {
            return Err("--fast-check requires an .arcl file\n".to_owned());
        }
        if args.md {
            return step::run_markdown(&args.file);
        }
        if let Some(view) = args.ascii {
            return step::run_ascii(&args.file, view, output);
        }
        if args.mating {
            return step::run_mating(&args.file, output);
        }
        if args.bounds {
            return step::run_bounds(&args.file, output);
        }
        return step::run_summary(&args.file, output);
    }
    if args.md {
        return Err("--md requires a .step or .stp file\n".to_owned());
    }
    let vis_out = if args.json {
        super::visual_tools::Output::Json
    } else {
        super::visual_tools::Output::Text
    };
    if args.crops {
        return super::visual_tools::crops_report(&args.file, vis_out);
    }
    if args.risk_zones {
        return super::visual_tools::risk_zones_report(&args.file, vis_out);
    }
    if args.sheet_fit {
        return super::visual_tools::sheet_fit_report(&args.file, vis_out);
    }
    if args.fast_check {
        return super::visual_tools::fast_check_report(&args.file, vis_out);
    }
    let (design, bodies) = find::build(&args.file, None)?;
    if let Some(view) = args.ascii {
        return ascii::render(&design, &bodies, view, output);
    }
    if args.mating {
        return mating::render(&design, &bodies, output);
    }
    let rows = bounds_rows(&design, &bodies);
    let text = if args.json {
        let body = serde_json::to_string_pretty(&rows).map_err(|err| format!("{err}\n"))?;
        format!("{body}\n")
    } else {
        render_bounds_text(&rows)
    };
    Ok((text, true))
}

#[cfg(test)]
#[path = "inspect.test.rs"]
mod tests;
