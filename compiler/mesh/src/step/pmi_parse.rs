use std::collections::{BTreeMap, BTreeSet};

use super::pmi::{PmiDatum, PmiFinish, PmiFit, PmiModel, PmiTolerance, PmiToleranceKind};
use super::pmi_lex::{
    call_parts, parse_measure_number, parse_ref, parse_ref_list, split_args, split_complex,
    split_statements, unquote,
};

fn parse_direction(body: &str) -> Option<[f64; 3]> {
    let (name, args) = call_parts(body)?;
    if !name.eq_ignore_ascii_case("DIRECTION") {
        return None;
    }
    let parts = split_args(args);
    let coords = parts.get(1)?.trim();
    let inner = coords.strip_prefix('(')?.strip_suffix(')')?;
    let nums: Vec<f64> = split_args(inner)
        .into_iter()
        .filter_map(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .collect();
    if let [x, y, z] = nums.as_slice() {
        Some([*x, *y, *z])
    } else {
        None
    }
}

fn resolve_length_value(entities: &BTreeMap<usize, String>, id: usize) -> Option<f64> {
    let body = entities.get(&id)?;
    let (name, args) = call_parts(body)?;
    if name.eq_ignore_ascii_case("LENGTH_MEASURE_WITH_UNIT")
        || name.eq_ignore_ascii_case("MEASURE_WITH_UNIT")
    {
        let parts = split_args(args);
        return parse_measure_number(parts.first()?);
    }
    if name.eq_ignore_ascii_case("MEASURE_REPRESENTATION_ITEM") {
        let parts = split_args(args);
        return parse_measure_number(parts.get(1)?);
    }
    for (cname, cargs) in split_complex(body) {
        if cname.eq_ignore_ascii_case("MEASURE_REPRESENTATION_ITEM") {
            let parts = split_args(cargs);
            if let Some(v) = parts.get(1).and_then(|a| parse_measure_number(a)) {
                return Some(v);
            }
        }
    }
    None
}

fn resolve_rep_measure(entities: &BTreeMap<usize, String>, rep_id: usize) -> Option<f64> {
    let body = entities.get(&rep_id)?;
    let (_, args) = call_parts(body)?;
    let parts = split_args(args);
    let items = parse_ref_list(parts.get(1)?);
    for item_id in items {
        if let Some(val) = resolve_length_value(entities, item_id) {
            return Some(val);
        }
    }
    None
}

fn resolve_rep_direction(entities: &BTreeMap<usize, String>, rep_id: usize) -> Option<[f64; 3]> {
    let body = entities.get(&rep_id)?;
    let (_, args) = call_parts(body)?;
    let parts = split_args(args);
    let items = parse_ref_list(parts.get(1)?);
    for item_id in items {
        if let Some(item_body) = entities.get(&item_id)
            && let Some(dir) = parse_direction(item_body)
        {
            return Some(dir);
        }
    }
    None
}

fn parse_entities(step_text: &str) -> BTreeMap<usize, String> {
    let mut entities = BTreeMap::new();
    let mut in_data = false;
    for stmt in split_statements(step_text) {
        if stmt == "DATA" || stmt.starts_with("DATA(") {
            in_data = true;
            continue;
        }
        if stmt == "ENDSEC" {
            in_data = false;
            continue;
        }
        if !in_data {
            continue;
        }
        let Some(rest) = stmt.strip_prefix('#') else {
            continue;
        };
        let Some((id_str, body)) = rest.split_once('=') else {
            continue;
        };
        if let Ok(id) = id_str.trim().parse::<usize>() {
            entities.insert(id, body.trim().to_owned());
        }
    }
    entities
}

struct PmiIndex {
    aspects: BTreeMap<usize, String>,
    datum_labels: BTreeMap<usize, (String, String)>,
    datum_axes: BTreeMap<usize, [f64; 3]>,
    datum_refs: BTreeMap<usize, String>,
    dim_sizes: BTreeMap<usize, (String, String)>,
    dim_nominals: BTreeMap<usize, f64>,
    tol_values: BTreeMap<usize, (f64, f64)>,
    prop_defs: BTreeMap<usize, (String, String, Option<usize>)>,
}

fn index_primary(entities: &BTreeMap<usize, String>, idx: &mut PmiIndex) {
    for (&id, body) in entities {
        let Some((name, args)) = call_parts(body) else {
            continue;
        };
        let parts = split_args(args);
        if name.eq_ignore_ascii_case("SHAPE_ASPECT") || name.eq_ignore_ascii_case("DATUM_FEATURE") {
            if let Some(first) = parts.first() {
                idx.aspects.insert(id, unquote(first));
            }
        } else if name.eq_ignore_ascii_case("DATUM") {
            let label = parts
                .get(4)
                .map(|s| unquote(s))
                .filter(|s| !s.is_empty())
                .or_else(|| parts.first().map(|s| unquote(s)))
                .unwrap_or_default();
            let feature = parts.get(1).map(|s| unquote(s)).unwrap_or_default();
            if !label.is_empty() {
                idx.datum_labels.insert(id, (label, feature));
            }
        } else if name.eq_ignore_ascii_case("PROPERTY_DEFINITION") {
            let pname = parts.first().map(|s| unquote(s)).unwrap_or_default();
            let pdesc = parts.get(1).map(|s| unquote(s)).unwrap_or_default();
            let target = parts.get(2).and_then(|s| parse_ref(s));
            idx.prop_defs.insert(id, (pname, pdesc, target));
        } else if name.eq_ignore_ascii_case("TOLERANCE_VALUE")
            && let (Some(lo_id), Some(hi_id)) = (
                parts.first().and_then(|s| parse_ref(s)),
                parts.get(1).and_then(|s| parse_ref(s)),
            )
            && let (Some(lo), Some(hi)) = (
                resolve_length_value(entities, lo_id),
                resolve_length_value(entities, hi_id),
            )
        {
            idx.tol_values.insert(id, (lo, hi));
        }
    }
}

fn index_links(entities: &BTreeMap<usize, String>, idx: &mut PmiIndex) {
    for (&id, body) in entities {
        let Some((name, args)) = call_parts(body) else {
            continue;
        };
        let parts = split_args(args);
        if name.eq_ignore_ascii_case("DATUM_REFERENCE")
            && let Some(did) = parts.get(1).and_then(|s| parse_ref(s))
            && let Some((label, _)) = idx.datum_labels.get(&did)
        {
            idx.datum_refs.insert(id, label.clone());
        } else if name.eq_ignore_ascii_case("DIMENSIONAL_SIZE")
            && let Some(sa_id) = parts.first().and_then(|s| parse_ref(s))
        {
            let feat = idx.aspects.get(&sa_id).cloned().unwrap_or_default();
            let code = parts.get(1).map(|s| unquote(s)).unwrap_or_default();
            idx.dim_sizes.insert(id, (feat, code));
        } else if name.eq_ignore_ascii_case("SHAPE_ASPECT_RELATIONSHIP")
            && let (Some(df_id), Some(dt_id)) = (
                parts.get(2).and_then(|s| parse_ref(s)),
                parts.get(3).and_then(|s| parse_ref(s)),
            )
            && let Some(feat) = idx.aspects.get(&df_id)
            && let Some((_, existing)) = idx.datum_labels.get_mut(&dt_id)
            && existing.is_empty()
        {
            existing.clone_from(feat);
        }
    }
}

fn index_props_and_finishes(
    entities: &BTreeMap<usize, String>,
    idx: &mut PmiIndex,
) -> Vec<PmiFinish> {
    let mut finishes = Vec::new();
    for body in entities.values() {
        let Some((name, args)) = call_parts(body) else {
            continue;
        };
        let parts = split_args(args);
        if name.eq_ignore_ascii_case("DIMENSIONAL_CHARACTERISTIC_REPRESENTATION")
            && let (Some(ds_id), Some(rep_id)) = (
                parts.first().and_then(|s| parse_ref(s)),
                parts.get(1).and_then(|s| parse_ref(s)),
            )
            && let Some(nom) = resolve_rep_measure(entities, rep_id)
        {
            idx.dim_nominals.insert(ds_id, nom);
        } else if name.eq_ignore_ascii_case("PROPERTY_DEFINITION_REPRESENTATION")
            && let (Some(pd_id), Some(rep_id)) = (
                parts.first().and_then(|s| parse_ref(s)),
                parts.get(1).and_then(|s| parse_ref(s)),
            )
            && let Some((pname, pdesc, target)) = idx.prop_defs.get(&pd_id)
        {
            let lower = pname.to_ascii_lowercase();
            if lower == "datum_axis"
                && let (Some(did), Some(dir)) = (target, resolve_rep_direction(entities, rep_id))
            {
                idx.datum_axes.insert(*did, dir);
            } else if (lower.contains("roughness") || lower.contains("surface_finish"))
                && let Some(ra) = resolve_rep_measure(entities, rep_id)
            {
                let feat = target
                    .and_then(|tid| idx.aspects.get(&tid).cloned())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| pdesc.clone());
                finishes.push(PmiFinish {
                    feature_path: feat,
                    ra_um: ra,
                });
            }
        }
    }
    finishes
}

fn collect_tolerances(entities: &BTreeMap<usize, String>, idx: &PmiIndex) -> Vec<PmiTolerance> {
    let mut tolerances = Vec::new();
    for body in entities.values() {
        let components = split_complex(body);
        if components.is_empty() {
            continue;
        }
        let mut kind_opt: Option<PmiToleranceKind> = None;
        let mut gt_args: Option<Vec<&str>> = None;
        let mut refs_out: Vec<String> = Vec::new();
        for &(cname, cargs) in &components {
            if let Some(k) = PmiToleranceKind::from_label(cname) {
                kind_opt = Some(k);
                if !cargs.trim().is_empty() && gt_args.is_none() {
                    gt_args = Some(split_args(cargs));
                }
            } else if cname.eq_ignore_ascii_case("GEOMETRIC_TOLERANCE") {
                let parts = split_args(cargs);
                if kind_opt.is_none()
                    && let Some(first) = parts.first()
                {
                    kind_opt = PmiToleranceKind::from_label(&unquote(first));
                }
                gt_args = Some(parts);
            } else if cname.eq_ignore_ascii_case("GEOMETRIC_TOLERANCE_WITH_DATUM_REFERENCE")
                && let Some(list_raw) = split_args(cargs).first()
            {
                for dr_id in parse_ref_list(list_raw) {
                    if let Some(lbl) = idx.datum_refs.get(&dr_id) {
                        refs_out.push(lbl.clone());
                    }
                }
            }
        }
        let (Some(kind), Some(args)) = (kind_opt, gt_args) else {
            continue;
        };
        let modifier = args.get(1).map(|s| unquote(s)).filter(|s| !s.is_empty());
        let Some(val) = args
            .get(2)
            .and_then(|s| parse_ref(s))
            .and_then(|id| resolve_length_value(entities, id))
        else {
            continue;
        };
        let feature_path = args
            .get(3)
            .and_then(|s| parse_ref(s))
            .and_then(|id| idx.aspects.get(&id).cloned())
            .unwrap_or_default();
        tolerances.push(PmiTolerance {
            kind,
            feature_path,
            value_mm: val,
            datum_refs: refs_out,
            modifier,
        });
    }
    tolerances
}

fn collect_fits(entities: &BTreeMap<usize, String>, idx: &PmiIndex) -> Vec<PmiFit> {
    let mut fits = Vec::new();
    for body in entities.values() {
        let Some((name, args)) = call_parts(body) else {
            continue;
        };
        if !name.eq_ignore_ascii_case("PLUS_MINUS_TOLERANCE") {
            continue;
        }
        let parts = split_args(args);
        let (Some(tv_id), Some(ds_id)) = (
            parts.first().and_then(|s| parse_ref(s)),
            parts.get(1).and_then(|s| parse_ref(s)),
        ) else {
            continue;
        };
        let (Some(&(lower_mm, upper_mm)), Some((feature_path, fit_code))) =
            (idx.tol_values.get(&tv_id), idx.dim_sizes.get(&ds_id))
        else {
            continue;
        };
        let nominal_mm = idx.dim_nominals.get(&ds_id).copied().unwrap_or(0.0);
        fits.push(PmiFit {
            feature_path: feature_path.clone(),
            nominal_mm,
            fit_code: fit_code.clone(),
            lower_mm,
            upper_mm,
        });
    }
    fits
}

#[must_use]
pub fn parse_step_pmi(step_text: &str) -> PmiModel {
    let entities = parse_entities(step_text);
    let mut idx = PmiIndex {
        aspects: BTreeMap::new(),
        datum_labels: BTreeMap::new(),
        datum_axes: BTreeMap::new(),
        datum_refs: BTreeMap::new(),
        dim_sizes: BTreeMap::new(),
        dim_nominals: BTreeMap::new(),
        tol_values: BTreeMap::new(),
        prop_defs: BTreeMap::new(),
    };
    index_primary(&entities, &mut idx);
    index_links(&entities, &mut idx);
    let finishes = index_props_and_finishes(&entities, &mut idx);

    let mut seen_datums = BTreeSet::new();
    let mut datums = Vec::new();
    for (&did, (label, feat)) in &idx.datum_labels {
        if !feat.is_empty() && seen_datums.insert((label.clone(), feat.clone())) {
            datums.push(PmiDatum {
                label: label.clone(),
                feature_path: feat.clone(),
                axis: idx.datum_axes.get(&did).copied(),
            });
        }
    }

    let tolerances = collect_tolerances(&entities, &idx);
    let fits = collect_fits(&entities, &idx);
    PmiModel {
        datums,
        tolerances,
        fits,
        finishes,
    }
}
