use std::collections::{BTreeMap, BTreeSet};

use arc_compiler::emit::{BomLine, Compiled};
use arc_compiler::emit::dossier_latex::emit_latex_dossier;
use arc_compiler::emit::dossier_model::{
    CalcChapter, CalcCheck, CalcEquation, CalcTable, CalculationBook, DossierBomRow,
};
use arc_compiler::emit::dossier_typst::emit_typst_dossier;
use arc_compiler::eval::{EvalConfig, EvaluatedPart, Value, eval_part, extract_solid_scene};
use arc_compiler::provenance::parse_norm_ref;
use arc_compiler::syntax::{File as Unit, ItemKind, OriginKind, PartDecl, parse};
use arc_kernel::units::Dims;
use arc_machine::{Machine, Value as Stated};
use arc_sys::format::{Carries, File, Format, Made, Work, Write, unmarked};

use crate::error::DriveError;
use crate::scene::dossier_meta::{CitationRecord, collect_file_citations, strip_per_wrapper};

pub(crate) const FORMATS: [Format; 2] = [
    report("typst", &["typ"], write_typst),
    report("latex", &["tex"], write_latex),
];

const fn report(name: &'static str, endings: &'static [&'static str], write: Write) -> Format {
    Format {
        name,
        endings,
        settings: &[],
        carries: Carries::Table,
        without: "shapes",
        known: unmarked,
        write: Some(write),
        read: None,
    }
}

#[derive(Debug)]
pub(crate) struct Source(pub(crate) String);

fn book(work: &Work<'_>) -> Result<CalculationBook, String> {
    let compiled = work.shelf.need::<Compiled>()?;
    let source = work.shelf.need::<Source>()?;
    let mut book = build_calculation_book(work.name, &compiled, &source.0).map_err(|err| err.to_string())?;
    if let Some(machine) = work.shelf.find::<Machine>() {
        book.bom_rows = compiled.parts.iter().map(|line| listed(line, &machine)).collect();
    }
    Ok(book)
}

fn write_typst(work: &Work<'_>) -> Result<Made, String> {
    let text = emit_typst_dossier(&book(work)?).map_err(|err| err.to_string())?;
    Ok(File::new(format!("{}.typ", work.name), text).into())
}

fn write_latex(work: &Work<'_>) -> Result<Made, String> {
    let text = emit_latex_dossier(&book(work)?).map_err(|err| err.to_string())?;
    Ok(File::new(format!("{}.tex", work.name), text).into())
}

fn build_calculation_book(
    pkg: &str,
    compiled: &Compiled,
    source: &str,
) -> Result<CalculationBook, DriveError> {
    let world_digest = compiled.linked.world_digest;
    let parsed = parse(source);
    if let Some(first) = parsed.errors.first() {
        let (line, col) = first.span.line_col(source);
        return Err(DriveError::Syntax(format!(
            "{pkg}:{line}:{col}: {}",
            first.message
        )));
    }
    let file = &parsed.file;
    let cfg = EvalConfig {
        fail_on_invariant: false,
        ..EvalConfig::default()
    };

    let root_part = select_root_part(file, &cfg);
    let root_name = root_part
        .as_ref()
        .map(|p| p.part_name.clone())
        .or_else(|| first_part_decl(file).map(|d| d.name.clone()))
        .unwrap_or_else(|| pkg.to_owned());

    let mut citations = Vec::new();
    let mut assumptions = Vec::new();
    let mut field_origins: BTreeMap<String, String> = BTreeMap::new();
    collect_file_citations(file, &mut citations, &mut assumptions, &mut field_origins);

    let per_citations: Vec<&CitationRecord> = citations
        .iter()
        .filter(|c| c.origin_kind == OriginKind::Per)
        .collect();
    let standard_profile = per_citations
        .first()
        .map_or_else(|| "arc.dossier.0.1.0".to_owned(), |c| c.text.clone());

    let mut chapters = Vec::new();
    let mut bom_rows = Vec::new();

    if let Some(root) = &root_part {
        chapters.push(build_parameters_chapter(root, &field_origins));
        chapters.push(build_invariants_chapter(root));
        collect_bom_rows(root, file, &cfg, &mut bom_rows);
    } else {
        chapters.push(CalcChapter {
            heading: "Parameters".to_owned(),
            summary: format!("No parameter-free root part could be evaluated in `{pkg}`."),
            equations: Vec::new(),
            tables: Vec::new(),
            checks: Vec::new(),
        });
        chapters.push(CalcChapter {
            heading: "Verification Invariants".to_owned(),
            summary: "No evaluated invariants available.".to_owned(),
            equations: Vec::new(),
            tables: Vec::new(),
            checks: Vec::new(),
        });
    }

    if !per_citations.is_empty() {
        let mut rows = Vec::with_capacity(per_citations.len());
        for rec in &per_citations {
            let status = if parse_norm_ref(&rec.text).is_ok() {
                "dated"
            } else {
                "undated"
            };
            rows.push(vec![
                rec.location.clone(),
                rec.text.clone(),
                status.to_owned(),
            ]);
        }
        chapters.push(CalcChapter {
            heading: "Normative Citations".to_owned(),
            summary: format!("{} `per` citation(s) extracted from source.", rows.len()),
            equations: Vec::new(),
            tables: vec![CalcTable {
                caption: "Normative Citations (per)".to_owned(),
                headers: vec![
                    "Location".to_owned(),
                    "Citation".to_owned(),
                    "Edition".to_owned(),
                ],
                rows,
            }],
            checks: Vec::new(),
        });
    }

    let mut scope_disclosures = vec![
        "not_checked: 3D finite-element stress, deflection, and buckling analysis".to_owned(),
        "not_checked: fatigue life, creep, and fracture mechanics".to_owned(),
        "not_checked: thermal transport and thermo-mechanical coupling".to_owned(),
        "not_checked: swept-motion clash and assembly-order verification".to_owned(),
        "not_checked: nonlinear contact and manufacturing process capability".to_owned(),
        format!("world_digest: {world_digest}"),
    ];
    for loc in assumptions {
        scope_disclosures.push(format!("not_checked: unsettled assumption at {loc}"));
    }
    for rec in &per_citations {
        if parse_norm_ref(&rec.text).is_err() {
            scope_disclosures.push(format!(
                "not_checked: undated citation `{}` at {}",
                rec.text, rec.location
            ));
        }
    }

    let digest_hex = world_digest.to_string();
    let short_digest = digest_hex.get(..12).unwrap_or(&digest_hex);
    let doc_id = format!("ARC-{}", sanitize_doc_id(pkg));

    Ok(CalculationBook {
        title: format!("Calculation Dossier: {root_name}"),
        document_id: doc_id,
        revision: format!("0.1.0 ({short_digest})"),
        standard_profile,
        author_org: "Arc Engineering Toolchain".to_owned(),
        decimal_comma: false,
        chapters,
        scope_disclosures,
        bom_rows,
    })
}

fn select_root_part(file: &Unit, cfg: &EvalConfig) -> Option<EvaluatedPart> {
    let mut evaluated = Vec::new();
    let mut child_names = BTreeSet::new();
    for item in &file.items {
        if let ItemKind::Part(p) = &item.kind
            && let Ok(part) = eval_part(file, &p.name, &[], cfg)
        {
            mark_children(&part, &mut child_names);
            evaluated.push(part);
        }
    }
    let mut best: Option<(usize, EvaluatedPart)> = None;
    for part in evaluated {
        let is_root = !child_names.contains(&part.part_name);
        let score = (if is_root { 10_000_usize } else { 0_usize })
            .saturating_add(part.part_count().saturating_mul(10))
            .saturating_add(part.fields.len())
            .saturating_add(part.invariants.len());
        let replace = match &best {
            None => true,
            Some((prev, _)) => score > *prev,
        };
        if replace {
            best = Some((score, part));
        }
    }
    best.map(|(_, p)| p)
}

fn mark_children(part: &EvaluatedPart, out: &mut BTreeSet<String>) {
    for child in part.children.values() {
        let _ = out.insert(child.part_name.clone());
        mark_children(child, out);
    }
}

fn first_part_decl(file: &Unit) -> Option<&PartDecl> {
    file.items.iter().find_map(|item| match &item.kind {
        ItemKind::Part(p) => Some(p),
        _ => None,
    })
}

fn build_parameters_chapter(
    root: &EvaluatedPart,
    field_origins: &BTreeMap<String, String>,
) -> CalcChapter {
    let mut equations = Vec::new();
    let mut rows = Vec::new();
    for (name, val) in &root.fields {
        if matches!(val, Value::PartInstance(_)) {
            continue;
        }
        let origin = field_origins
            .get(&format!("{}.{name}", root.part_name))
            .cloned();
        let norm_ref = origin.as_deref().and_then(strip_per_wrapper);
        let (value_display, unit) = format_value(val);
        if is_numeric_value(val) {
            equations.push(CalcEquation {
                name: name.clone(),
                latex_expr: format!("\\mathrm{{{}}}", name.replace('_', "\\_")),
                typst_expr: name.clone(),
                value_display: value_display.clone(),
                unit: unit.clone(),
                norm_ref: norm_ref.clone(),
            });
        }
        rows.push(vec![
            name.clone(),
            value_display,
            unit,
            origin.unwrap_or_else(|| "-".to_owned()),
        ]);
    }
    CalcChapter {
        heading: format!("Parameters ({})", root.part_name),
        summary: format!(
            "{} evaluated field(s) extracted from root part `{}`.",
            rows.len(),
            root.part_name
        ),
        equations,
        tables: if rows.is_empty() {
            Vec::new()
        } else {
            vec![CalcTable {
                caption: "Evaluated Design Parameters".to_owned(),
                headers: vec![
                    "Name".to_owned(),
                    "Value".to_owned(),
                    "Unit".to_owned(),
                    "Origin".to_owned(),
                ],
                rows,
            }]
        },
        checks: Vec::new(),
    }
}

fn build_invariants_chapter(root: &EvaluatedPart) -> CalcChapter {
    let mut checks = Vec::new();
    collect_invariants(root, &mut checks);
    let summary = if checks.is_empty() {
        format!("No runtime invariants declared in `{}`.", root.part_name)
    } else {
        let passed = checks.iter().filter(|c| c.pass).count();
        format!(
            "{passed} of {} invariant(s) passed across `{}` and child parts.",
            checks.len(),
            root.part_name
        )
    };
    CalcChapter {
        heading: "Verification Invariants".to_owned(),
        summary,
        equations: Vec::new(),
        tables: Vec::new(),
        checks,
    }
}

fn collect_invariants(part: &EvaluatedPart, out: &mut Vec<CalcCheck>) {
    for inv in &part.invariants {
        let idx = out.len().saturating_add(1);
        let desc = inv
            .message
            .clone()
            .unwrap_or_else(|| format!("{} invariant {idx}", part.path));
        let norm_ref = inv.origin.as_deref().and_then(strip_per_wrapper);
        out.push(CalcCheck {
            id: format!("INV-{idx:02}"),
            description: desc,
            actual_display: if inv.passed {
                "true".to_owned()
            } else {
                "false".to_owned()
            },
            limit_display: "true".to_owned(),
            margin_pct: 0.0,
            pass: inv.passed,
            norm_ref,
        });
    }
    for child in part.children.values() {
        collect_invariants(child, out);
    }
}

fn listed(line: &BomLine, machine: &Machine) -> DossierBomRow {
    let path = line.bodies.first().map_or("", String::as_str);
    let root = &machine.design.root;
    let mass = root.inherited(path, |node| {
        let own = node.fact("mass").and_then(Stated::number)?;
        (node.path == path.split('#').next().unwrap_or(path)).then_some(own.base)
    });
    DossierBomRow {
        item_no: u32::try_from(line.number).unwrap_or(u32::MAX),
        code: path.to_owned(),
        name: line.name.clone(),
        qty: u32::try_from(line.qty).unwrap_or(u32::MAX),
        material: line.material.clone(),
        mass_kg: mass.filter(|mass| mass.is_finite()).unwrap_or(0.0),
    }
}

fn collect_bom_rows(
    root: &EvaluatedPart,
    file: &Unit,
    cfg: &EvalConfig,
    out: &mut Vec<DossierBomRow>,
) {
    let mut agg: BTreeMap<String, (u32, String, f64)> = BTreeMap::new();
    accumulate_bom(root, &mut agg);
    if let Ok(scene) = extract_solid_scene(file, &root.part_name, &[], cfg) {
        for body in scene.bodies {
            let code = format!("{}::{}", root.part_name, body.name);
            let mat = body.material.unwrap_or_else(|| "unspecified".to_owned());
            let entry = agg.entry(code).or_insert_with(|| (0, mat, 0.0));
            entry.0 = entry.0.saturating_add(1);
        }
    }
    for (idx, (code, (qty, material, mass_kg))) in agg.into_iter().enumerate() {
        let item_no = u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX);
        out.push(DossierBomRow {
            item_no,
            name: code.clone(),
            code,
            qty: qty.max(1),
            material,
            mass_kg: if mass_kg.is_finite() { mass_kg } else { 0.0 },
        });
    }
}

fn accumulate_bom(part: &EvaluatedPart, agg: &mut BTreeMap<String, (u32, String, f64)>) {
    let material = part
        .fields
        .get("material")
        .and_then(|v| match v {
            Value::Text(s) | Value::Variant(s) => Some(s.clone()),
            _ => None,
        })
        .unwrap_or_else(|| "unspecified".to_owned());
    let mass_kg = part
        .fields
        .get("mass")
        .and_then(|v| match v {
            Value::Qty(q) | Value::Fitted { size: q, .. } if q.dims == Dims::MASS && q.base.is_finite() => Some(q.base),
            _ => None,
        })
        .unwrap_or(0.0);
    let entry = agg
        .entry(part.part_name.clone())
        .or_insert_with(|| (0, material, mass_kg));
    entry.0 = entry.0.saturating_add(1);
    for child in part.children.values() {
        accumulate_bom(child, agg);
    }
}

fn is_numeric_value(val: &Value) -> bool {
    matches!(
        val,
        Value::Qty(_)
        | Value::Fitted { .. }
            | Value::Int(_)
            | Value::Rational { .. }
            | Value::Interval(_)
            | Value::Range { .. }
    )
}

fn format_value(val: &Value) -> (String, String) {
    match val {
        Value::Qty(q) | Value::Fitted { size: q, .. } => {
            let unit = if q.dims.is_dimensionless() {
                String::new()
            } else {
                q.dims.to_string()
            };
            (format!("{:.6}", q.base), unit)
        }
        Value::Int(n) => (n.to_string(), String::new()),
        Value::Rational { num, den } => (format!("{num}/{den}"), String::new()),
        Value::Interval(iv) => (format!("[{:.6}, {:.6}]", iv.lo(), iv.hi()), String::new()),
        Value::Range { lo, hi, dims, .. } => {
            let unit = dims
                .filter(|d| !d.is_dimensionless())
                .map(|d| d.to_string())
                .unwrap_or_default();
            (format!("[{lo:.6}, {hi:.6}]"), unit)
        }
        Value::Bool(b) => (b.to_string(), String::new()),
        Value::Text(s) | Value::Variant(s) => (s.clone(), String::new()),
        Value::List(items) => (format!("[{} items]", items.len()), String::new()),
        Value::PartInstance(p) => (format!("part {}", p.part_name), String::new()),
    }
}

fn sanitize_doc_id(pkg: &str) -> String {
    let clean: String = pkg
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '-'
            }
        })
        .collect();
    if clean.is_empty() {
        "UNIT".to_owned()
    } else {
        clean
    }
}
