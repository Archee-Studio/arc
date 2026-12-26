#[path = "diff/visual.rs"]
mod visual;

use std::collections::BTreeMap;
use std::path::Path;

use arc_drawing::Entry;
use arc_syntax::Lines as _;
use clap::Args as Group;
use serde::Serialize;

use crate::Outcome;
use crate::tune::diff;
use visual::visual_diff;

#[expect(
    clippy::struct_excessive_bools,
    reason = "CLI diff flags map directly to clap boolean options"
)]
#[derive(Group)]
pub(super) struct Args {
    old: String,
    new: String,
    #[arg(long, conflicts_with_all = ["md", "brief"])]
    json: bool,
    #[arg(long, conflicts_with_all = ["brief", "visual"])]
    md: bool,
    #[arg(long, conflicts_with = "visual")]
    brief: bool,
    #[arg(
        long,
        help = "Print 1-line volume/area/mass diff, moved parts (dx,dy,dz mm), flipped checks, and sheet entity count delta"
    )]
    visual: bool,
    #[arg(
        long,
        conflicts_with_all = ["md", "brief", "visual"],
        help = "Compute vector entity diff, changed-region boxes, and ink-overlap score between two sheets"
    )]
    overlay: bool,
    #[arg(
        long,
        conflicts_with_all = ["md", "brief", "visual", "overlay"],
        help = "Compare semantic PMI (datums, GD&T, fits, finishes) between two .step/.stp or .arcl files"
    )]
    pmi: bool,
}

impl Args {
    pub(super) fn brief(&self) -> Option<&'static str> {
        (!self.json && !self.brief && !self.visual && !self.overlay && !self.pmi).then_some("diff")
    }
}

fn round_n(v: f64, scale: f64) -> f64 {
    let r = (v * scale).round() / scale;
    if r == 0.0 { 0.0 } else { r }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Output {
    Text,
    Json,
}

fn is_cad(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dxf") || e.eq_ignore_ascii_case("dwg"))
}

fn dist(a: Option<[f64; 2]>, b: Option<[f64; 2]>) -> f64 {
    match (a, b) {
        (Some([ax, ay]), Some([bx, by])) => (bx - ax).hypot(by - ay),
        _ => f64::INFINITY,
    }
}

fn span(low: Option<[f64; 2]>, high: Option<[f64; 2]>) -> Option<[f64; 2]> {
    let ([lx, ly], [hx, hy]) = (low?, high?);
    Some([round_n(hx - lx, 1000.0), round_n(hy - ly, 1000.0)])
}

fn probe_map<T>(
    p: &Path,
    about: &str,
    kind: &str,
    f: impl Fn(Entry) -> T,
) -> Result<Vec<T>, String> {
    let rows =
        arc_drawing::probe(p, about).ok_or_else(|| format!("unknown probe `{about}`\n"))??;
    Ok(rows.into_iter().filter(|e| e.kind == kind).map(f).collect())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct CadChange<T> {
    old: T,
    new: T,
    #[serde(skip_serializing_if = "Option::is_none")]
    delta: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct CadSection<T> {
    old_count: usize,
    new_count: usize,
    added: Vec<T>,
    removed: Vec<T>,
    changed: Vec<CadChange<T>>,
}

impl<T> CadSection<T> {
    fn empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }

    fn counts(&self) -> [usize; 5] {
        [
            self.old_count,
            self.new_count,
            self.added.len(),
            self.removed.len(),
            self.changed.len(),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct CadLayer {
    name: String,
    line_type: String,
    count: usize,
    kinds: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct CadMark {
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stated: Option<f64>,
    layer: String,
    layout: String,
    at: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    listed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tips: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct CadExtent {
    layout: String,
    entities: usize,
    low: Option<[f64; 2]>,
    high: Option<[f64; 2]>,
    size: Option<[f64; 2]>,
    paper: Option<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct CadDiff {
    old: String,
    new: String,
    identical: bool,
    layers: CadSection<CadLayer>,
    dims: CadSection<CadMark>,
    texts: CadSection<CadMark>,
    balloons: CadSection<CadMark>,
    extents: CadSection<CadExtent>,
}

fn diff_map<T: Clone + PartialEq>(
    old: Vec<T>,
    new: Vec<T>,
    k: impl Fn(&T) -> String,
) -> CadSection<T> {
    let (old_count, new_count) = (old.len(), new.len());
    let om: BTreeMap<String, T> = old.into_iter().map(|v| (k(&v), v)).collect();
    let nm: BTreeMap<String, T> = new.into_iter().map(|v| (k(&v), v)).collect();
    let (mut added, mut removed, mut changed) = (Vec::new(), Vec::new(), Vec::new());
    for (id, b) in &om {
        match nm.get(id) {
            None => removed.push(b.clone()),
            Some(a) if b != a => changed.push(CadChange {
                old: b.clone(),
                new: a.clone(),
                delta: None,
            }),
            Some(_) => {}
        }
    }
    for (id, a) in nm {
        if !om.contains_key(&id) {
            added.push(a);
        }
    }
    CadSection {
        old_count,
        new_count,
        added,
        removed,
        changed,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MarkKind {
    Dim,
    Text,
}

fn mark_key(m: &CadMark, kind: MarkKind) -> String {
    if kind == MarkKind::Text {
        return format!("{}\0{}\0{}", m.layout, m.layer, m.text);
    }
    let fmt = |x: Option<f64>| x.map_or_else(String::new, |n| format!("{:.3}", round_n(n, 1e3)));
    format!(
        "{}\0{}\0{}\0{}\0{}",
        m.layout,
        m.layer,
        m.text,
        fmt(m.value),
        fmt(m.stated)
    )
}

fn diff_marks(
    old: Vec<CadMark>,
    new: Vec<CadMark>,
    max_d: f64,
    kind: MarkKind,
) -> CadSection<CadMark> {
    let (old_count, new_count) = (old.len(), new.len());
    let mut bag: BTreeMap<String, Vec<CadMark>> = BTreeMap::new();
    for x in new {
        bag.entry(mark_key(&x, kind)).or_default().push(x);
    }
    let mut rem_o = Vec::new();
    for x in old {
        if let Some(v) = bag.get_mut(&mark_key(&x, kind))
            && !v.is_empty()
        {
            v.remove(0);
        } else {
            rem_o.push(x);
        }
    }
    let mut rem_n: Vec<CadMark> = bag.into_values().flatten().collect();
    let cmp = |a: &CadMark, b: &CadMark| {
        (&a.layout, &a.layer, &a.text).cmp(&(&b.layout, &b.layer, &b.text))
    };
    rem_o.sort_by(cmp);
    rem_n.sort_by(cmp);
    let mut used = vec![false; rem_n.len()];
    let (mut removed, mut changed) = (Vec::new(), Vec::new());
    for b in rem_o {
        let best = rem_n
            .iter()
            .zip(&used)
            .enumerate()
            .filter(|(_, (a, taken))| !**taken && a.layout == b.layout && a.layer == b.layer)
            .filter_map(|(i, (a, _))| {
                let d = dist(b.at, a.at);
                (d <= max_d).then_some((i, d))
            })
            .min_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, _)) = best
            && let (Some(slot), Some(a)) = (used.get_mut(i), rem_n.get(i).cloned())
        {
            *slot = true;
            let delta = (kind == MarkKind::Dim)
                .then(|| b.value.zip(a.value).map(|(o, n)| round_n(n - o, 1e3)))
                .flatten();
            changed.push(CadChange {
                old: b,
                new: a,
                delta,
            });
        } else {
            removed.push(b);
        }
    }
    let added = rem_n
        .into_iter()
        .zip(used)
        .filter_map(|(v, taken)| (!taken).then_some(v))
        .collect();
    CadSection {
        old_count,
        new_count,
        added,
        removed,
        changed,
    }
}

fn diff_balloons(old: Vec<CadMark>, new: Vec<CadMark>) -> CadSection<CadMark> {
    let (old_count, new_count) = (old.len(), new.len());
    let grp = |xs: Vec<CadMark>| {
        let mut m: BTreeMap<(String, String), Vec<CadMark>> = BTreeMap::new();
        for x in xs {
            m.entry((x.layout.clone(), x.text.clone()))
                .or_default()
                .push(x);
        }
        m
    };
    let (om, mut nm) = (grp(old), grp(new));
    let (mut added, mut removed, mut changed) = (Vec::new(), Vec::new(), Vec::new());
    for (k, mut bl) in om {
        let mut al = nm.remove(&k).unwrap_or_default();
        for _ in 0..bl.len().min(al.len()) {
            let (b, a) = (bl.remove(0), al.remove(0));
            if b.listed != a.listed
                || b.layer != a.layer
                || b.tips != a.tips
                || dist(b.at, a.at) > 1.0
            {
                changed.push(CadChange {
                    old: b,
                    new: a,
                    delta: None,
                });
            }
        }
        removed.extend(bl);
        added.extend(al);
    }
    added.extend(nm.into_values().flatten());
    CadSection {
        old_count,
        new_count,
        added,
        removed,
        changed,
    }
}

fn to_mark(e: Entry) -> CadMark {
    let tips = (e.kind == "balloon").then_some(e.points.len());
    CadMark {
        text: e.text.unwrap_or_default(),
        value: e.value,
        stated: e.stated,
        layer: e.layer.unwrap_or_default(),
        layout: e.layout.unwrap_or_default(),
        at: e.at,
        listed: e.listed,
        tips,
    }
}

fn compute_cad_diff(old: &str, new: &str) -> Result<CadDiff, String> {
    let (op, np) = (Path::new(old), Path::new(new));
    let mk_l = |e: Entry| CadLayer {
        name: e.name,
        line_type: e.text.unwrap_or_default(),
        count: e.count.unwrap_or(0),
        kinds: e.kinds,
    };
    let mk_e = |e: Entry| CadExtent {
        layout: e.name,
        entities: e.count.unwrap_or(0),
        low: e.low,
        high: e.high,
        size: span(e.low, e.high),
        paper: e.points.first().copied(),
    };
    let layers = diff_map(
        probe_map(op, "layers", "layer", mk_l)?,
        probe_map(np, "layers", "layer", mk_l)?,
        |l| l.name.to_ascii_lowercase(),
    );
    let dims = diff_marks(
        probe_map(op, "dims", "dim", to_mark)?,
        probe_map(np, "dims", "dim", to_mark)?,
        50.0,
        MarkKind::Dim,
    );
    let texts = diff_marks(
        probe_map(op, "texts", "text", to_mark)?,
        probe_map(np, "texts", "text", to_mark)?,
        1.0,
        MarkKind::Text,
    );
    let balloons = diff_balloons(
        probe_map(op, "balloons", "balloon", to_mark)?,
        probe_map(np, "balloons", "balloon", to_mark)?,
    );
    let extents = diff_map(
        probe_map(op, "extents", "layout", mk_e)?,
        probe_map(np, "extents", "layout", mk_e)?,
        |e| e.layout.clone(),
    );
    let identical =
        layers.empty() && dims.empty() && texts.empty() && balloons.empty() && extents.empty();
    Ok(CadDiff {
        old: old.into(),
        new: new.into(),
        identical,
        layers,
        dims,
        texts,
        balloons,
        extents,
    })
}

fn push_sec<T>(
    out: &mut String,
    name: &str,
    s: &CadSection<T>,
    one: impl Fn(&T) -> String,
    chg: impl Fn(&CadChange<T>) -> String,
) {
    let [o, n, a, r, c] = s.counts();
    out.line(format_args!("{name}: {o} -> {n} (+{a}/-{r}/~{c})"));
    for v in &s.added {
        out.line(format_args!("  + {}", one(v)));
    }
    for v in &s.removed {
        out.line(format_args!("  - {}", one(v)));
    }
    for v in &s.changed {
        out.line(format_args!("  ~ {}", chg(v)));
    }
}

fn f2(p: Option<[f64; 2]>, sep: &str) -> String {
    p.map_or_else(|| "none".into(), |[a, b]| format!("{a:.1}{sep}{b:.1}"))
}

fn format_cad_text(r: &CadDiff) -> String {
    let mut out = String::new();
    out.line(format_args!("cad diff: {} -> {}", r.old, r.new));
    if r.identical {
        out.push_str("identical: no semantic changes\n");
        return out;
    }
    push_sec(
        &mut out,
        "layers",
        &r.layers,
        |l| format!("{} ({}, {} entities)", l.name, l.line_type, l.count),
        |c| {
            format!(
                "{} (entities {}->{}, line {}->{})",
                c.new.name, c.old.count, c.new.count, c.old.line_type, c.new.line_type
            )
        },
    );
    push_sec(
        &mut out,
        "dims",
        &r.dims,
        |d| format!("\"{}\" ({}, {})", d.text, d.layer, d.layout),
        |c| {
            format!(
                "\"{}\" -> \"{}\"{} ({}, {})",
                c.old.text,
                c.new.text,
                c.delta.map_or_else(String::new, |v| format!(" ({v:+.3})")),
                c.new.layer,
                c.new.layout
            )
        },
    );
    push_sec(
        &mut out,
        "texts",
        &r.texts,
        |t| format!("\"{}\" ({}, {})", t.text, t.layer, t.layout),
        |c| {
            format!(
                "\"{}\" -> \"{}\" ({}, {})",
                c.old.text, c.new.text, c.new.layer, c.new.layout
            )
        },
    );
    push_sec(
        &mut out,
        "balloons",
        &r.balloons,
        |b| format!("#{} ({}, {})", b.text, b.layer, b.layout),
        |c| {
            format!(
                "#{} ({}, tips {:?}->{:?}, layer {}->{})",
                c.new.text, c.new.layout, c.old.tips, c.new.tips, c.old.layer, c.new.layer
            )
        },
    );
    push_sec(
        &mut out,
        "extents",
        &r.extents,
        |e| {
            format!(
                "{} ({} entities, size {})",
                e.layout,
                e.entities,
                f2(e.size, "x")
            )
        },
        |c| {
            let d = i64::try_from(c.new.entities).unwrap_or(0)
                - i64::try_from(c.old.entities).unwrap_or(0);
            format!(
                "{}: {} -> {} entities ({d:+}) | bbox [{}]..[{}] -> [{}]..[{}] | size {} -> {}",
                c.new.layout,
                c.old.entities,
                c.new.entities,
                f2(c.old.low, ", "),
                f2(c.old.high, ", "),
                f2(c.new.low, ", "),
                f2(c.new.high, ", "),
                f2(c.old.size, "x"),
                f2(c.new.size, "x")
            )
        },
    );
    out
}

fn format_cad_brief(r: &CadDiff) -> String {
    let seg = |k: &str, [_, _, a, rm, c]: [usize; 5]| format!("{k} +{a}/-{rm}/~{c}");
    format!(
        "cad diff | {} | {} | {} | {} | {}\n",
        seg("layers", r.layers.counts()),
        seg("dims", r.dims.counts()),
        seg("texts", r.texts.counts()),
        seg("balloons", r.balloons.counts()),
        seg("layouts", r.extents.counts())
    )
}

fn format_cad_md(r: &CadDiff) -> String {
    let mut out = String::new();
    out.line(format_args!("# CAD diff: `{}` -> `{}`\n", r.old, r.new));
    out.push_str("| Section | Old | New | Added | Removed | Changed |\n| --- | ---: | ---: | ---: | ---: | ---: |\n");
    for (name, [o, n, a, rm, c]) in [
        ("layers", r.layers.counts()),
        ("dims", r.dims.counts()),
        ("texts", r.texts.counts()),
        ("balloons", r.balloons.counts()),
        ("extents", r.extents.counts()),
    ] {
        out.line(format_args!("| {name} | {o} | {n} | {a} | {rm} | {c} |"));
    }
    if !r.identical {
        out.push('\n');
        for line in format_cad_text(r).lines().skip(1) {
            out.line(format_args!("{line}"));
        }
    }
    out
}

fn cad_diff(old: &str, new: &str, fmt: diff::DiffFormat) -> Outcome {
    let r = compute_cad_diff(old, new)?;
    let out = match fmt {
        diff::DiffFormat::Json => format!(
            "{}\n",
            serde_json::to_string_pretty(&r).map_err(|e| format!("{e}\n"))?
        ),
        diff::DiffFormat::Brief => format_cad_brief(&r),
        diff::DiffFormat::Markdown => format_cad_md(&r),
        diff::DiffFormat::Text => format_cad_text(&r),
    };
    Ok((out, true))
}

pub(super) fn run(args: Args) -> Outcome {
    if args.pmi {
        let report = diff::pmi::diff_pmi_paths(Path::new(&args.old), Path::new(&args.new))?;
        let text = if args.json {
            diff::pmi::render_pmi_json(&report)?
        } else {
            diff::pmi::render_pmi_text(&report)
        };
        return Ok((text, true));
    }
    let fmt = match (args.json, args.md, args.brief) {
        (true, _, _) => diff::DiffFormat::Json,
        (_, true, _) => diff::DiffFormat::Markdown,
        (_, _, true) => diff::DiffFormat::Brief,
        _ => diff::DiffFormat::Text,
    };
    if is_cad(&args.old) && is_cad(&args.new) {
        if args.overlay || args.visual {
            return Err("CAD semantic diff does not support --visual or --overlay\n".into());
        }
        return cad_diff(&args.old, &args.new, fmt);
    }
    if args.overlay {
        let out = if args.json {
            super::visual_tools::Output::Json
        } else {
            super::visual_tools::Output::Text
        };
        return super::visual_tools::overlay_diff_report(&args.old, &args.new, out);
    }
    if args.visual {
        let out = if args.json {
            Output::Json
        } else {
            Output::Text
        };
        return visual_diff(&args.old, &args.new, out);
    }
    diff::command(&args.old, &args.new, fmt)
}

#[cfg(test)]
#[path = "diff.test.rs"]
mod tests;
