use std::collections::{BTreeMap, BTreeSet};

use arc_geom::Transform3;
use arc_mcad::{
    GlbExtraVal, PbrMaterial, RichSolidPart, encode_glb_rich_solids,
};
use arc_mesh::{AssemblyBody, TriMesh, check_assembly_clashes};
use arc_paper::{Model, SolidPart};
use arc_sim::fea::{
    SolidFeaField, SurfaceMeshReport, analyze_surface_mesh, solve_solid_conforming_fea,
};

use crate::error::PlaygroundError;
use crate::scene::gear_mesh::{build_part_mesh, compute_mesh_phases};

const METERS_PER_MM: f64 = 1e-3;
const CM3_PER_M3: f64 = 1e6;

const SPECIFIC_WARNING_KEYWORDS: [&str; 4] = ["wheel", "coupling", "pinion", "worm"];
const GENERAL_WARNING_KEYWORDS: [&str; 4] = ["input", "output", "gear", "shaft"];

#[derive(Debug, Clone)]
struct StressWarning {
    is_key: bool,
    keywords: Vec<&'static str>,
    actual_mpa: f64,
    allowed_mpa: f64,
}

#[derive(Debug)]
struct AnalyzedPaperPart {
    path: String,
    mesh: TriMesh,
    material: PbrMaterial,
    vertex_stress: Option<Vec<f32>>,
    vertex_quality: Option<Vec<f32>>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct FeaScalars {
    pub(crate) peak_mpa: f64,
    pub(crate) yield_mpa: f64,
    pub(crate) stress_ratio: f64,
    pub(crate) safety_factor: f64,
    pub(crate) max_disp_mm: f64,
    pub(crate) tet_count: usize,
    pub(crate) tet_nodes: usize,
    pub(crate) inverted_tets: usize,
    pub(crate) max_tet_aspect: f64,
}

impl FeaScalars {
    pub(crate) fn from_field(field: &SolidFeaField) -> Self {
        Self {
            peak_mpa: field.peak_von_mises_mpa,
            yield_mpa: field.yield_strength_mpa,
            stress_ratio: field.stress_ratio,
            safety_factor: field.safety_factor,
            max_disp_mm: field.max_displacement_mm,
            tet_count: field.tet_count,
            tet_nodes: field.node_count,
            inverted_tets: field.inverted_tets,
            max_tet_aspect: field.max_tet_aspect_ratio,
        }
    }

    pub(crate) fn empty_for_material(material: &str) -> Self {
        Self {
            peak_mpa: 0.0,
            yield_mpa: default_yield_mpa(material),
            stress_ratio: 0.0,
            safety_factor: 99.0,
            max_disp_mm: 0.0,
            tet_count: 0,
            tet_nodes: 0,
            inverted_tets: 0,
            max_tet_aspect: 0.0,
        }
    }
}

pub fn encode_model_glb(model: &Model) -> Result<Vec<u8>, PlaygroundError> {
    let solid_parts = model
        .solid_parts()
        .map_err(|err| PlaygroundError::Compile(err.to_string()))?;
    let warnings = parse_overstress_warnings(model.warnings());
    let total_parts = solid_parts.len();

    let mut meshes = Vec::with_capacity(total_parts);
    let mut surface_reports = Vec::with_capacity(total_parts);
    let mut bodies = Vec::with_capacity(total_parts);

    let phases = compute_mesh_phases(&solid_parts);
    for (part, &phase_rad) in solid_parts.iter().zip(&phases) {
        let mesh = build_part_mesh(part, phase_rad, METERS_PER_MM)?;
        let report = analyze_surface_mesh(&mesh);
        bodies.push(AssemblyBody {
            name: part.path.clone(),
            part_type: part.display_name.clone(),
            mesh: mesh.clone(),
            pose: Transform3::IDENTITY,
            bends: false,
        });
        meshes.push(mesh);
        surface_reports.push(report);
    }

    let clash_counts = compute_clash_counts(&bodies);
    let max_axis_cells = if total_parts > 24 { 6 } else { 8 };

    let mut analyzed = Vec::with_capacity(total_parts);
    let mut extras_list = Vec::with_capacity(total_parts);
    for ((part, mesh), report) in solid_parts
        .into_iter()
        .zip(meshes)
        .zip(surface_reports)
    {
        let clashes = clash_counts.get(&part.path).copied().unwrap_or(0);
        let (item, extras) = analyze_single_part(
            part,
            mesh,
            report,
            clashes,
            total_parts,
            max_axis_cells,
            &warnings,
        );
        analyzed.push(item);
        extras_list.push(extras);
    }

    let rich_parts: Vec<RichSolidPart<'_>> = analyzed
        .iter()
        .zip(extras_list)
        .map(|(item, extras)| RichSolidPart {
            path: item.path.clone(),
            mesh: &item.mesh,
            material: item.material.clone(),
            vertex_stress: item.vertex_stress.as_deref(),
            vertex_quality: item.vertex_quality.as_deref(),
            extras,
        })
        .collect();

    Ok(encode_glb_rich_solids(&rich_parts)?)
}

pub(crate) fn compute_clash_counts(bodies: &[AssemblyBody]) -> BTreeMap<String, usize> {
    const MIN_REAL_CLASH_M: f64 = 0.25e-3;
    let mut partners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    if let Ok(report) = check_assembly_clashes(bodies, 0.0) {
        for finding in report.clashes {
            if finding.penetration_m <= MIN_REAL_CLASH_M {
                continue;
            }
            let _ = partners
                .entry(finding.body_a.clone())
                .or_default()
                .insert(finding.body_b.clone());
            let _ = partners
                .entry(finding.body_b)
                .or_default()
                .insert(finding.body_a);
        }
    }
    partners
        .into_iter()
        .map(|(name, set)| (name, set.len()))
        .collect()
}

pub(crate) fn pack_part_extras(
    display_name: String,
    material: String,
    is_shell: bool,
    fea: FeaScalars,
    surface: &SurfaceMeshReport,
    clashes: usize,
) -> Vec<(String, GlbExtraVal)> {
    vec![
        ("display_name".to_owned(), GlbExtraVal::Str(display_name)),
        ("material".to_owned(), GlbExtraVal::Str(material)),
        ("is_shell".to_owned(), GlbExtraVal::Bool(is_shell)),
        ("stress_ratio".to_owned(), GlbExtraVal::Float(finite_or_zero(fea.stress_ratio))),
        ("peak_mpa".to_owned(), GlbExtraVal::Float(finite_or_zero(fea.peak_mpa))),
        ("yield_mpa".to_owned(), GlbExtraVal::Float(finite_or_zero(fea.yield_mpa))),
        ("safety_factor".to_owned(), GlbExtraVal::Float(finite_or_zero(fea.safety_factor))),
        ("max_disp_mm".to_owned(), GlbExtraVal::Float(finite_or_zero(fea.max_disp_mm))),
        ("tet_count".to_owned(), GlbExtraVal::Int(usize_to_i64(fea.tet_count))),
        ("tet_nodes".to_owned(), GlbExtraVal::Int(usize_to_i64(fea.tet_nodes))),
        ("inverted_tets".to_owned(), GlbExtraVal::Int(usize_to_i64(fea.inverted_tets))),
        ("max_tet_aspect".to_owned(), GlbExtraVal::Float(finite_or_zero(fea.max_tet_aspect))),
        ("tris".to_owned(), GlbExtraVal::Int(usize_to_i64(surface.triangle_count))),
        ("verts".to_owned(), GlbExtraVal::Int(usize_to_i64(surface.vertex_count))),
        ("watertight".to_owned(), GlbExtraVal::Bool(surface.watertight)),
        ("open_edges".to_owned(), GlbExtraVal::Int(usize_to_i64(surface.boundary_edges))),
        ("non_manifold_edges".to_owned(), GlbExtraVal::Int(usize_to_i64(surface.non_manifold_edges))),
        ("max_aspect".to_owned(), GlbExtraVal::Float(finite_or_zero(surface.max_aspect_ratio))),
        ("volume_cm3".to_owned(), GlbExtraVal::Float(finite_or_zero(surface.volume_m3 * CM3_PER_M3))),
        ("clashes".to_owned(), GlbExtraVal::Int(usize_to_i64(clashes))),
    ]
}

fn analyze_single_part(
    part: SolidPart,
    mesh: TriMesh,
    report: SurfaceMeshReport,
    clashes: usize,
    total_parts: usize,
    max_axis_cells: usize,
    warnings: &[StressWarning],
) -> (AnalyzedPaperPart, Vec<(String, GlbExtraVal)>) {
    let haystack = format!("{} {}", part.path, part.display_name).to_ascii_lowercase();
    let mat_lower = part.material.to_ascii_lowercase();
    let warning_override = match_overstress_warning(&haystack, warnings);
    let skip_fea = total_parts > 30
        && is_minor_nonstructural(&haystack, &mat_lower)
        && warning_override.is_none();

    let fea = if skip_fea {
        None
    } else {
        let load_n = representative_load_n(&haystack);
        solve_solid_conforming_fea(&part.path, &mesh, &part.material, load_n, max_axis_cells).ok()
    };

    let (scalars, vertex_stress) =
        merge_fea_and_warning(fea, warning_override, &part.material, mesh.vertex_count());
    let is_shell = is_shell_part(&haystack);
    let material = PbrMaterial::from_engineering_name(&part.material, None);
    let extras = pack_part_extras(
        part.display_name,
        part.material,
        is_shell,
        scalars,
        &report,
        clashes,
    );
    let vertex_quality = (report.per_vertex_quality.len() == mesh.vertex_count())
        .then_some(report.per_vertex_quality);

    (
        AnalyzedPaperPart {
            path: part.path,
            mesh,
            material,
            vertex_stress,
            vertex_quality,
        },
        extras,
    )
}

fn merge_fea_and_warning(
    fea: Option<SolidFeaField>,
    warning_override: Option<(f64, f64)>,
    material: &str,
    vertex_count: usize,
) -> (FeaScalars, Option<Vec<f32>>) {
    let (mut scalars, vertex_stress) = match fea {
        Some(field) => {
            let s = FeaScalars::from_field(&field);
            let vs = (field.vertex_stress.len() == vertex_count).then_some(field.vertex_stress);
            (s, vs)
        }
        None => (FeaScalars::empty_for_material(material), None),
    };
    if let Some((actual_mpa, allowed_mpa)) = warning_override {
        scalars.peak_mpa = finite_or_zero(scalars.peak_mpa).max(actual_mpa);
        if allowed_mpa > 0.0 {
            scalars.yield_mpa = allowed_mpa;
        }
        let y = finite_or_zero(scalars.yield_mpa).max(1.0);
        scalars.stress_ratio = scalars.peak_mpa / y;
        scalars.safety_factor = if scalars.peak_mpa > 1e-9 {
            y / scalars.peak_mpa
        } else {
            99.0
        };
    }
    (scalars, vertex_stress)
}

pub(crate) fn is_shell_part(haystack: &str) -> bool {
    const ALWAYS_SHELL: [&str; 12] = [
        "base", "lid", "cover", "housing", "shim", "gasket", "case", "breather", "drain",
        "stick", "win_", "scraper",
    ];
    if ALWAYS_SHELL.iter().any(|k| haystack.contains(k)) {
        return true;
    }
    const INTERNAL: [&str; 8] = [
        "shaft", "gear", "pinion", "wheel", "key", "brg", "bearing", "worm",
    ];
    if INTERNAL.iter().any(|k| haystack.contains(k)) {
        return false;
    }
    haystack.contains("flange")
}

fn is_minor_nonstructural(haystack: &str, mat_lower: &str) -> bool {
    const MINOR: [&str; 19] = [
        "bolt", "nut", "screw", "washer", "gasket", "shim", "seal", "oring", "o_ring", "pin",
        "circlip", "plug", "breather", "drain", "stick", "win_", "rubber", "scraper", "flinger",
    ];
    if MINOR.iter().any(|k| haystack.contains(k))
        || mat_lower.contains("rubber")
        || mat_lower.contains("nbr")
        || mat_lower.contains("elastomer")
    {
        return !haystack.contains("pinion");
    }
    false
}

fn representative_load_n(haystack: &str) -> f64 {
    const HIGH_LOAD: [&str; 8] = [
        "shaft", "gear", "pinion", "wheel", "worm", "crank", "piston", "rod",
    ];
    const MED_LOAD: [&str; 11] = [
        "brg", "bearing", "housing", "base", "lid", "cover", "case", "frame", "flange", "spider",
        "sleeve",
    ];
    if haystack.contains("key") {
        450.0
    } else if HIGH_LOAD.iter().any(|k| haystack.contains(k)) {
        4500.0
    } else if MED_LOAD.iter().any(|k| haystack.contains(k)) {
        2500.0
    } else {
        400.0
    }
}

pub(crate) fn default_yield_mpa(material: &str) -> f64 {
    let key: String = material
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if key.contains("ti6") || key.contains("titanium") {
        880.0
    } else if key.contains("6061") || key.contains("7075") || key.contains("alum") {
        276.0
    } else if key.contains("bronze") || key.contains("cusn") || key.contains("brass") {
        170.0
    } else if key.contains("castiron") || key.contains("gx15") || key.contains("gg") {
        200.0
    } else if key.contains("nbr") || key.contains("rubber") || key.contains("silicone") {
        15.0
    } else {
        370.0
    }
}

fn parse_overstress_warnings(warnings: &[String]) -> Vec<StressWarning> {
    let mut out = Vec::new();
    for text in warnings {
        let nums = extract_mpa_numbers(text);
        let (Some(&actual_mpa), Some(&allowed_mpa)) = (nums.first(), nums.get(1)) else {
            continue;
        };
        let lower = text.to_ascii_lowercase();
        let is_key = lower.contains("key");
        let mut keywords: Vec<&'static str> = SPECIFIC_WARNING_KEYWORDS
            .iter()
            .copied()
            .filter(|kw| lower.contains(kw))
            .collect();
        if keywords.is_empty() {
            keywords = GENERAL_WARNING_KEYWORDS
                .iter()
                .copied()
                .filter(|kw| lower.contains(kw))
                .collect();
        }
        out.push(StressWarning {
            is_key,
            keywords,
            actual_mpa,
            allowed_mpa,
        });
    }
    out
}

fn match_overstress_warning(
    haystack: &str,
    warnings: &[StressWarning],
) -> Option<(f64, f64)> {
    let part_is_key = haystack.contains("key");
    let mut best: Option<(f64, f64, f64)> = None;
    for warning in warnings {
        let matched = if warning.is_key {
            part_is_key
                && (warning.keywords.is_empty()
                    || warning.keywords.iter().any(|kw| haystack.contains(kw)))
        } else {
            !part_is_key
                && !warning.keywords.is_empty()
                && warning.keywords.iter().any(|kw| haystack.contains(kw))
        };
        if !matched {
            continue;
        }
        let ratio = if warning.allowed_mpa > 0.0 {
            warning.actual_mpa / warning.allowed_mpa
        } else {
            0.0
        };
        if best.is_none_or(|(prev, _, _)| ratio > prev) {
            best = Some((ratio, warning.actual_mpa, warning.allowed_mpa));
        }
    }
    best.map(|(_, actual, allowed)| (actual, allowed))
}

fn extract_mpa_numbers(text: &str) -> Vec<f64> {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 3 <= bytes.len() {
        if bytes.get(pos..pos + 3) == Some(b"mpa") {
            let after_ok = bytes
                .get(pos + 3)
                .is_none_or(|b| !b.is_ascii_alphanumeric());
            let before_ok = pos == 0
                || bytes
                    .get(pos - 1)
                    .is_some_and(|b| !b.is_ascii_alphabetic());
            if after_ok && before_ok {
                let mut end = pos;
                while end > 0 && bytes.get(end - 1).is_some_and(u8::is_ascii_whitespace) {
                    end -= 1;
                }
                let mut start = end;
                while start > 0
                    && bytes
                        .get(start - 1)
                        .is_some_and(|b| b.is_ascii_digit() || *b == b'.')
                {
                    start -= 1;
                }
                if start < end
                    && let Some(num_bytes) = bytes.get(start..end)
                    && let Ok(num_str) = std::str::from_utf8(num_bytes)
                    && let Ok(val) = num_str.parse::<f64>()
                    && val.is_finite()
                    && val > 0.0
                {
                    out.push(val);
                }
                pos += 3;
                continue;
            }
        }
        pos += 1;
    }
    out
}

fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

fn usize_to_i64(v: usize) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}
