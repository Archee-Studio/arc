use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use arc_design::{Ask, Design, Fact, Library, Node, Spot, Value, attempt};
use arc_syntax::Lines as _;
use clap::Args as Group;
use serde::Serialize;

use crate::Outcome;
use crate::folder::find::Broken;
use crate::folder::project::{FsStore, LoadedProject};

const MAX_NODES: usize = 30;
const MAX_SENS: usize = 12;

#[derive(Group)]
pub(crate) struct Args {
    #[arg(help = "Path to a .arcl file")]
    file: String,
    #[arg(help = "Target value path, e.g. `centre` or `bracket.bar.leg`")]
    path: String,
    #[arg(long, help = "Print JSON causal DAG and sensitivity table")]
    json: bool,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct TraceNode {
    pub(crate) path: String,
    pub(crate) value: String,
    pub(crate) formula: String,
    pub(crate) depth: usize,
    pub(crate) input: bool,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Sensitivity {
    pub(crate) input: String,
    pub(crate) value: f64,
    pub(crate) unit: String,
    pub(crate) derivative: f64,
    pub(crate) pct_effect: f64,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct TraceOutput {
    pub(crate) target: String,
    pub(crate) value: String,
    pub(crate) dag: Vec<TraceNode>,
    pub(crate) sensitivities: Vec<Sensitivity>,
}

fn words_of(formula: &str) -> Vec<&str> {
    formula
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
        .map(|w| w.trim_matches('.'))
        .filter(|w| {
            !w.is_empty()
                && w.chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        })
        .collect()
}

fn find_fact<'a>(design: &'a Design, target: &str) -> Option<(&'a Node, &'a Fact)> {
    let suffix = format!(".{target}");
    let mut fallback = None;
    for node in design.root.walk() {
        for fact in &node.facts {
            if matches!(fact.value, Value::Thing { .. }) {
                continue;
            }
            let full = format!("{}.{}", node.path, fact.name);
            if full == target {
                return Some((node, fact));
            }
            if fallback.is_none() && (full.ends_with(&suffix) || fact.name == target) {
                fallback = Some((node, fact));
            }
        }
    }
    fallback
}

fn index_facts(design: &Design) -> BTreeMap<String, (&Node, &Fact)> {
    let mut map = BTreeMap::new();
    for node in design.root.walk() {
        for fact in &node.facts {
            if !matches!(fact.value, Value::Thing { .. }) {
                map.insert(format!("{}.{}", node.path, fact.name), (node, fact));
            }
        }
    }
    map
}

fn resolve_dep<'a>(
    self_full: &str,
    owner: &Node,
    token: &str,
    facts: &BTreeMap<String, (&'a Node, &'a Fact)>,
) -> Option<String> {
    let same = format!("{}.{token}", owner.path);
    if same != self_full && facts.contains_key(&same) {
        return Some(same);
    }
    let mut cursor = owner.path.as_str();
    while let Some((parent, _)) = cursor.rsplit_once('.') {
        let cand = format!("{parent}.{token}");
        if cand != self_full && facts.contains_key(&cand) {
            return Some(cand);
        }
        cursor = parent;
    }
    None
}

fn lever_spots(design: &Design) -> BTreeMap<String, Spot> {
    let mut map = BTreeMap::new();
    if let Some(study) = design.study.as_deref() {
        for lever in &study.levers {
            for path in &lever.paths {
                map.entry(path.clone()).or_insert(lever.spot);
            }
        }
    }
    map
}

fn walk_dag<'a>(
    full: &str,
    depth: usize,
    facts: &BTreeMap<String, (&'a Node, &'a Fact)>,
    spots: &BTreeMap<String, Spot>,
    seen: &mut BTreeSet<String>,
    out: &mut Vec<TraceNode>,
) {
    if out.len() >= MAX_NODES || !seen.insert(full.to_owned()) {
        return;
    }
    let Some(&(node, fact)) = facts.get(full) else {
        return;
    };
    let is_knob = fact.spot.is_some() || spots.contains_key(full);
    let mut deps = Vec::new();
    if !is_knob {
        for token in words_of(&fact.formula) {
            if let Some(dep) = resolve_dep(full, node, token, facts) {
                deps.push(dep);
            }
        }
    }
    let is_leaf_input = is_knob || (fact.input && deps.is_empty());
    out.push(TraceNode {
        path: full.to_owned(),
        value: fact.value.to_string(),
        formula: fact.formula.clone(),
        depth,
        input: is_leaf_input,
    });
    for dep in deps {
        walk_dag(&dep, depth + 1, facts, spots, seen, out);
    }
}

fn eval_numeric(ctx: &TraceCtx<'_>, target_full: &str, spot: Spot, value: f64) -> Option<f64> {
    let ask = Ask {
        swaps: vec![(spot, value)],
        light: true,
        ..crate::engine::ask()
    };
    let (solved, _) = attempt(ctx.library, None, &ask).ok()?;
    let (_, fact) = find_fact(&solved, target_full)?;
    fact.value.number().map(|q| q.base)
}

struct TraceCtx<'a> {
    library: &'a Library,
    design: &'a Design,
    spots: &'a BTreeMap<String, Spot>,
}

fn compute_sensitivities(
    ctx: &TraceCtx<'_>,
    target_full: &str,
    target_base: f64,
    dag: &[TraceNode],
) -> Vec<Sensitivity> {
    let mut results = Vec::new();
    for entry in dag {
        if results.len() >= MAX_SENS {
            break;
        }
        if !entry.input || entry.path == target_full {
            continue;
        }
        let Some((_, fact)) = find_fact(ctx.design, &entry.path) else {
            continue;
        };
        let Some(spot) = fact.spot.or_else(|| ctx.spots.get(&entry.path).copied()) else {
            continue;
        };
        let Some(qty) = fact.value.number() else {
            continue;
        };
        if !qty.base.is_finite() {
            continue;
        }
        let step = (qty.base.abs() * 1e-3).max(1e-4);
        let plus = eval_numeric(ctx, target_full, spot, qty.base + step);
        let minus = eval_numeric(ctx, target_full, spot, qty.base - step);
        let derivative = match (plus, minus) {
            (Some(p), Some(m)) => (p - m) / (2.0 * step),
            (Some(p), None) => (p - target_base) / step,
            (None, Some(m)) => (target_base - m) / step,
            (None, None) => continue,
        };
        if derivative.is_finite() && derivative.abs() > 1e-12 {
            let (shown_num, shown_unit) = qty.shown();
            results.push(Sensitivity {
                input: entry.path.clone(),
                value: shown_num.parse::<f64>().unwrap_or(qty.base),
                unit: shown_unit,
                derivative,
                pct_effect: derivative * (qty.base * 0.01),
            });
        }
    }
    results.sort_by(|a, b| b.pct_effect.abs().total_cmp(&a.pct_effect.abs()));
    results
}

pub(crate) fn trace_path(file: &str, target: &str) -> Result<TraceOutput, String> {
    let file_path = Path::new(file);
    let project = LoadedProject::load(file_path, &[], &FsStore)
        .map_err(Broken::from)
        .map_err(Broken::shown)?;
    let library = project
        .library(file)
        .map_err(Broken::from)
        .map_err(Broken::shown)?;
    let ask = Ask {
        study: true,
        light: true,
        ..crate::engine::ask()
    };
    let (design, _) = attempt(&library, None, &ask).map_err(|r| crate::folder::find::shown(&r))?;
    let (node, fact) = find_fact(&design, target)
        .ok_or_else(|| format!("no value matching `{target}` in {file}\n"))?;
    let full = format!("{}.{}", node.path, fact.name);
    let facts = index_facts(&design);
    let spots = lever_spots(&design);
    let mut seen = BTreeSet::new();
    let mut dag = Vec::new();
    walk_dag(&full, 0, &facts, &spots, &mut seen, &mut dag);
    let ctx = TraceCtx {
        library: &library,
        design: &design,
        spots: &spots,
    };
    let sensitivities = fact.value.number().map_or_else(Vec::new, |q| {
        compute_sensitivities(&ctx, &full, q.base, &dag)
    });
    Ok(TraceOutput {
        target: full,
        value: fact.value.to_string(),
        dag,
        sensitivities,
    })
}

fn render_text(out: &TraceOutput) -> String {
    let mut text = String::new();
    text.line(format_args!("trace {} = {}", out.target, out.value));
    for node in &out.dag {
        let indent = "  ".repeat(node.depth + 1);
        let tag = if node.input { " [input]" } else { "" };
        text.line(format_args!(
            "{indent}{} = {}  (from {}){tag}",
            node.path, node.value, node.formula
        ));
    }
    if !out.sensitivities.is_empty() {
        text.line(format_args!("sensitivities:"));
        for s in &out.sensitivities {
            text.line(format_args!(
                "  {} ({} {})  d/din = {:+.4}  (+1% -> {:+.4})",
                s.input, s.value, s.unit, s.derivative, s.pct_effect
            ));
        }
    }
    text
}

pub(crate) fn run(args: Args) -> Outcome {
    let out = trace_path(&args.file, &args.path)?;
    let text = if args.json {
        let body = serde_json::to_string_pretty(&out).map_err(|err| format!("{err}\n"))?;
        format!("{body}\n")
    } else {
        render_text(&out)
    };
    Ok((text, true))
}
