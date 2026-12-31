use std::collections::{BTreeMap, BTreeSet};

use arc_cad::cam::turn::{
    Holder, Lathe, TurnCheck, TurnJob, TurnOptions, TurnPlan, TurnTool, check_turning, emit_lathe,
    plan_turning, shaft_jobs,
};
use arc_cad::cam::{CamError, EmittedProgram};
use arc_cad::mcad::cast_proof::{
    CastProcess, DraftAuditReport, DraftSpec, WallAuditReport, WallThicknessSpec,
    audit_draft_angles, audit_wall_thickness,
};
use arc_cad::mcad::skin_to_trimesh;
use arc_compiler::emit::Compiled;
use arc_machine::{Machine, Part};
use arc_sys::format::{Carries, File, Format, Made, Work, unmarked};
use arc_sys::io::json::{JsonVal, encode_pretty};

pub(crate) const FORMATS: [Format; 2] = [NC, CAST];

const NC: Format = Format {
    name: "nc",
    endings: &["nc"],
    settings: &[],
    carries: Carries::Solid,
    without: "non-turned geometry",
    known: unmarked,
    write: Some(write_nc),
    read: None,
};

const CAST: Format = Format {
    name: "cast",
    endings: &[],
    settings: &[],
    carries: Carries::Solid,
    without: "exact curved surfaces",
    known: unmarked,
    write: Some(write_cast),
    read: None,
};

const TURN_SCHEMA: &str = "arc.cam.turn.0.1.0";
const CAST_SCHEMA: &str = "arc.cast_proof.0.1.0";
const METRES_PER_MM: f64 = 1e-3;
const RAPID_MM_MIN: f64 = 10_000.0;
const MAX_REPORTED_POINTS: usize = 16;

const LATHE_OPTIONS: TurnOptions = TurnOptions {
    lathe: Lathe { max_rpm: 2500.0, power_kw: 15.0, efficiency: 0.8 },
    allowance_mm: 0.5,
    face_mm: 2.0,
    skin_mm: 2.5,
    ra_um: Some(3.2),
    seat_ra_um: Some(0.8),
};

const CIRCLIP_GROOVE: TurnTool = TurnTool {
    number: 3,
    name: "Circlip groove insert 1.3 mm, corner 0.1",
    holder: Holder::Groove { width_mm: 1.3, reach_mm: 6.0 },
    nose_mm: 0.1,
    lead_deg: 90.0,
    trail_deg: 90.0,
    edge_mm: 1.3,
    max_depth_mm: 1.3,
    feed_mm: (0.03, 0.08),
};

const CAST_NAME_HINTS: [&str; 6] = ["casing", "housing", "base", "lid", "cover", "cap"];

fn world_digest(work: &Work<'_>) -> Result<String, String> {
    Ok(work.shelf.need::<Compiled>()?.linked.world_digest.to_string())
}

fn json_num(value: f64) -> JsonVal {
    if value.is_finite() { JsonVal::Num(value) } else { JsonVal::Null }
}

fn json_usize(value: usize) -> JsonVal {
    match i64::try_from(value) {
        Ok(n) => JsonVal::Int(n),
        Err(_) => JsonVal::Str(value.to_string()),
    }
}

fn json_point(point: [f64; 3]) -> JsonVal {
    JsonVal::Array(point.into_iter().map(json_num).collect())
}

fn json_points(points: &[[f64; 3]]) -> JsonVal {
    JsonVal::Array(points.iter().take(MAX_REPORTED_POINTS).copied().map(json_point).collect())
}

fn slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('_');
            dash = true;
        }
    }
    let trimmed = out.trim_end_matches('_');
    if trimmed.is_empty() { "part".to_owned() } else { trimmed.to_owned() }
}

fn unique_file(used: &mut BTreeSet<String>, base: &str, side: usize) -> String {
    let stem = format!("{base}_side{side}");
    let first = format!("cam/{stem}.nc");
    if used.insert(first.clone()) {
        return first;
    }
    let mut n = 2_usize;
    loop {
        let candidate = format!("cam/{stem}_{n}.nc");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n = n.saturating_add(1);
    }
}

fn is_gouge(err: &CamError) -> bool {
    matches!(
        err,
        CamError::RapidThroughStock { .. }
            | CamError::CutIntoPart { .. }
            | CamError::MaterialLeft { .. }
            | CamError::RapidCollision { .. }
            | CamError::CutGouge { .. }
            | CamError::FluteDepthExceeded { .. }
            | CamError::ClearanceViolation { .. }
            | CamError::ExcessiveSpindlePower { .. }
    )
}

fn is_skippable(err: &CamError) -> bool {
    matches!(
        err,
        CamError::NotRound { .. }
            | CamError::Teeth { .. }
            | CamError::NoCuttingData { .. }
            | CamError::InvalidStock { .. }
            | CamError::InvalidOperation { .. }
            | CamError::TooSmooth { .. }
            | CamError::EmptyToolpath
    )
}

struct TurnOutcome {
    plan: TurnPlan,
    check: TurnCheck,
    prog: EmittedProgram,
    stock_radius_mm: f64,
    groove_tool: &'static str,
}

fn plan_and_verify(mut job: TurnJob<'_>) -> Result<TurnOutcome, CamError> {
    let stock_radius_mm = job.stock_radius;
    let (plan, groove_tool) = match plan_turning(&job) {
        Ok(plan) => (plan, "default_3mm"),
        Err(CamError::InvalidOperation { .. }) => {
            job.tools.groove = CIRCLIP_GROOVE;
            (plan_turning(&job)?, "circlip_1.3mm")
        }
        Err(err) => return Err(err),
    };
    let check = check_turning(&plan, &job)?;
    let prog = emit_lathe(&plan, RAPID_MM_MIN)?;
    Ok(TurnOutcome { plan, check, prog, stock_radius_mm, groove_tool })
}

fn turn_entry(part: &Part<'_>, side: usize, file: &str, out: &TurnOutcome) -> (JsonVal, usize) {
    let gouge_count = usize::from(!out.check.hollow.is_empty());
    let ops = JsonVal::Array(out.plan.ops.iter().map(|op| JsonVal::Str(op.name.to_owned())).collect());
    let mat = part.material.as_deref().map_or(JsonVal::Null, |m| JsonVal::Str(m.to_owned()));
    let row = JsonVal::obj_from([
        ("part_path", JsonVal::Str(part.path.to_owned())),
        ("side", json_usize(side)),
        ("file", JsonVal::Str(file.to_owned())),
        ("material", mat),
        ("stock_radius_mm", json_num(out.stock_radius_mm)),
        ("length_mm", json_num(out.plan.length)),
        ("line_count", json_usize(out.prog.line_count)),
        ("op_count", json_usize(out.plan.ops.len())),
        ("ops", ops),
        ("cut_distance_mm", json_num(out.prog.cut_distance_mm)),
        ("rapid_distance_mm", json_num(out.prog.rapid_distance_mm)),
        ("estimated_cycle_time_sec", json_num(out.prog.estimated_cycle_time_sec)),
        ("checked_places", json_usize(out.check.places)),
        ("nearest_mm", json_num(out.check.nearest_mm)),
        ("corner_count", json_usize(out.check.corners.len())),
        ("hollow_count", json_usize(out.check.hollow.len())),
        ("not_round_count", json_usize(out.check.not_round.len())),
        ("gouge_count", json_usize(gouge_count)),
        ("gcode_blake3", JsonVal::Str(out.prog.digest_hex.clone())),
        ("groove_tool", JsonVal::Str(out.groove_tool.to_owned())),
    ]);
    (row, gouge_count)
}

fn skip_entry(part_path: &str, reason: String) -> JsonVal {
    JsonVal::obj_from([
        ("part_path", JsonVal::Str(part_path.to_owned())),
        ("reason", JsonVal::Str(reason)),
    ])
}

fn cad_kind(machine: &Machine, path: &str) -> Option<String> {
    let root = &machine.design.root;
    let own = path.split('#').next().unwrap_or(path);
    let rest = own.strip_prefix(root.path.as_str()).unwrap_or(own);
    let node = root.find(rest.trim_start_matches('.'))?;
    node.hint("cad", "kind")?.text().map(|s| s.to_ascii_lowercase())
}

fn write_nc(work: &Work<'_>) -> Result<Made, String> {
    let machine = work.shelf.need::<Machine>()?;
    let digest = world_digest(work)?;
    let mut files = Vec::new();
    let mut entries = Vec::new();
    let mut skipped = Vec::new();
    let mut used = BTreeSet::new();
    let mut total_gouges = 0_usize;
    let mut notes = Vec::new();
    let mut sorted: Vec<Part<'_>> = machine.parts();
    sorted.sort_by(|a, b| a.path.cmp(b.path));
    let marked: Vec<Part<'_>> = sorted
        .iter()
        .filter(|part| cad_kind(&machine, part.path).as_deref() == Some("turned"))
        .cloned()
        .collect();
    let targets = if marked.is_empty() { sorted } else { marked };

    for part in targets {
        let jobs = match shaft_jobs(&machine, part.path, &LATHE_OPTIONS) {
            Ok(jobs) => jobs,
            Err(err) if is_skippable(&err) => {
                skipped.push(skip_entry(part.path, err.to_string()));
                continue;
            }
            Err(err) => return Err(format!("turning CAM failed for `{}`: {err}", part.path)),
        };
        let base = slug(part.path);
        for (idx, job) in jobs.into_iter().enumerate() {
            let side = idx.saturating_add(1);
            let outcome = match plan_and_verify(job) {
                Ok(out) => out,
                Err(err) if is_gouge(&err) => {
                    return Err(format!(
                        "turning gouge check failed for `{}` side {side}: {err}",
                        part.path
                    ));
                }
                Err(err) if is_skippable(&err) => {
                    skipped.push(skip_entry(part.path, format!("side {side}: {err}")));
                    continue;
                }
                Err(err) => {
                    return Err(format!("turning CAM failed for `{}` side {side}: {err}", part.path));
                }
            };
            if !outcome.check.hollow.is_empty() {
                skipped.push(skip_entry(
                    part.path,
                    format!(
                        "side {side}: {} hollow band(s) require internal boring or drilling",
                        outcome.check.hollow.len()
                    ),
                ));
                continue;
            }
            let rel = unique_file(&mut used, &base, side);
            let (entry, gouges) = turn_entry(&part, side, &rel, &outcome);
            total_gouges = total_gouges.saturating_add(gouges);
            entries.push(entry);
            files.push(File::new(rel, outcome.prog.gcode.into_bytes()));
        }
    }

    if total_gouges > 0 {
        return Err(format!("turning CAM produced {total_gouges} gouge(s); refusing to emit"));
    }
    if entries.is_empty() {
        notes.push("no turned shaft solids matched; wrote empty cam/manifest.json".to_owned());
    }
    let lathe = JsonVal::obj_from([
        ("max_rpm", json_num(LATHE_OPTIONS.lathe.max_rpm)),
        ("power_kw", json_num(LATHE_OPTIONS.lathe.power_kw)),
        ("efficiency", json_num(LATHE_OPTIONS.lathe.efficiency)),
        ("rapid_mm_min", json_num(RAPID_MM_MIN)),
    ]);
    let manifest = JsonVal::obj_from([
        ("schema", JsonVal::Str(TURN_SCHEMA.to_owned())),
        ("world_digest", JsonVal::Str(digest)),
        ("lathe", lathe),
        ("program_count", json_usize(entries.len())),
        ("gouge_count", json_usize(total_gouges)),
        ("parts", JsonVal::Array(entries)),
        ("skipped", JsonVal::Array(skipped)),
    ]);
    let json = encode_pretty(&manifest).map_err(|err| err.to_string())?;
    files.insert(0, File::new("cam/manifest.json", format!("{json}\n").into_bytes()));
    Ok(Made { files, notes, focused: false })
}

fn process_name(process: CastProcess) -> &'static str {
    match process {
        CastProcess::SandCastIron => "sand_cast_iron",
        CastProcess::DieCastAluminum => "die_cast_aluminum",
        CastProcess::InjectionMold => "injection_mold",
        CastProcess::CncMachined => "cnc_machined",
    }
}

fn cast_process(material: Option<&str>) -> CastProcess {
    let text = material.unwrap_or("").to_ascii_lowercase();
    if text.contains("gx")
        || text.contains("gg")
        || text.contains("gjl")
        || text.contains("gjs")
        || text.contains("iron")
        || text.contains("cast")
    {
        CastProcess::SandCastIron
    } else if text.contains("al") || text.contains("adc") || text.contains("a380") {
        CastProcess::DieCastAluminum
    } else if text.contains("abs")
        || text.contains("pom")
        || text.contains("ptfe")
        || text.contains("pa6")
        || text.contains("poly")
    {
        CastProcess::InjectionMold
    } else {
        CastProcess::SandCastIron
    }
}

fn is_cast_candidate(path: &str, name: &str, material: Option<&str>) -> bool {
    let mat = material.unwrap_or("").to_ascii_lowercase();
    let mat_cast = mat.contains("gx")
        || mat.contains("gg")
        || mat.contains("gjl")
        || mat.contains("gjs")
        || mat.contains("cast")
        || mat.contains("adc")
        || mat.contains("a380");
    if mat_cast {
        return true;
    }
    let lower_path = path.to_ascii_lowercase();
    let lower_name = name.to_ascii_lowercase();
    CAST_NAME_HINTS
        .iter()
        .any(|hint| lower_path.contains(hint) || lower_name.contains(hint))
}

fn wall_json(report: &WallAuditReport, spec: &WallThicknessSpec) -> JsonVal {
    JsonVal::obj_from([
        ("min_required_mm", json_num(spec.min_wall_mm)),
        ("max_hotspot_ratio", json_num(spec.max_hotspot_ratio)),
        ("min_measured_mm", json_num(report.min_measured_mm)),
        ("max_measured_mm", json_num(report.max_measured_mm)),
        ("hotspot_ratio", json_num(report.hotspot_ratio)),
        ("sample_count", json_usize(report.sample_count)),
        ("thin_location_count", json_usize(report.thin_locations.len())),
        ("thin_locations", json_points(&report.thin_locations)),
        ("pass", JsonVal::Bool(report.pass)),
    ])
}

fn draft_json(report: &DraftAuditReport, spec: &DraftSpec) -> JsonVal {
    JsonVal::obj_from([
        ("min_required_deg", json_num(spec.min_draft_deg)),
        ("total_faces", json_usize(report.total_faces)),
        ("parting_plane_faces", json_usize(report.parting_plane_faces)),
        ("pass_faces", json_usize(report.pass_faces)),
        ("zero_draft_faces", json_usize(report.zero_draft_faces)),
        ("insufficient_draft_faces", json_usize(report.insufficient_draft_faces)),
        ("undercut_faces", json_usize(report.undercut_faces)),
        ("min_draft_deg", json_num(report.min_draft_deg)),
        ("max_undercut_deg", json_num(report.max_undercut_deg)),
        ("checked_area_m2", json_num(report.checked_area_m2)),
        ("undercut_area_m2", json_num(report.undercut_area_m2)),
        ("zero_draft_area_m2", json_num(report.zero_draft_area_m2)),
        ("worst_locations", json_points(&report.worst_locations)),
        ("undercut_locations", json_points(&report.undercut_locations)),
        ("pass", JsonVal::Bool(report.pass)),
    ])
}

fn write_cast(work: &Work<'_>) -> Result<Made, String> {
    let machine = work.shelf.need::<Machine>()?;
    let digest = world_digest(work)?;
    let skins = work.shelf.make(|| machine.skins().map_err(|err| err.to_string()))?;
    let meta: BTreeMap<&str, (&str, Option<String>)> = machine
        .parts()
        .into_iter()
        .map(|part| (part.path, (part.name, part.material)))
        .collect();

    let mut marked_cast = Vec::new();
    let mut cast_only = Vec::new();
    let mut all_items = Vec::new();
    for (path, skin) in skins.iter() {
        let (name, material) = match meta.get(path.as_str()) {
            Some((n, m)) => (*n, m.as_deref()),
            None => (path.as_str(), None),
        };
        let item = (path.as_str(), skin, material);
        if cad_kind(&machine, path).as_deref() == Some("cast") {
            marked_cast.push(item);
        }
        if is_cast_candidate(path, name, material) {
            cast_only.push(item);
        }
        all_items.push(item);
    }
    let (selection, mut targets) = if !marked_cast.is_empty() {
        ("cad_cast", marked_cast)
    } else if !cast_only.is_empty() {
        ("cast_housing", cast_only)
    } else {
        ("all_bodies", all_items)
    };
    targets.sort_by(|a, b| a.0.cmp(b.0));

    let pull_dir = [0.0, 0.0, 1.0];
    let mut entries = Vec::new();
    let mut passed_parts = 0_usize;
    let mut failed_parts = 0_usize;
    let mut total_undercut_faces = 0_usize;
    let mut total_zero_draft_faces = 0_usize;
    let mut total_thin_locations = 0_usize;

    for (path, skin, material) in targets {
        let mesh = skin_to_trimesh(path, skin, METRES_PER_MM)
            .map_err(|err| format!("mesh conversion failed for `{path}`: {err}"))?;
        let bounds = mesh
            .aabb()
            .map_err(|err| format!("bounds failed for `{path}`: {err}"))?;
        let parting_z_m = bounds.center().z;
        let process = cast_process(material);
        let wall_spec = WallThicknessSpec::for_process(process);
        let draft_spec = DraftSpec { pull_dir, ..DraftSpec::for_process(process, parting_z_m) };
        let wall = audit_wall_thickness(&mesh, &wall_spec)
            .map_err(|err| format!("wall thickness audit failed for `{path}`: {err}"))?;
        let draft = audit_draft_angles(&mesh, &draft_spec)
            .map_err(|err| format!("draft angle audit failed for `{path}`: {err}"))?;
        let pass = wall.pass && draft.pass;
        if pass {
            passed_parts = passed_parts.saturating_add(1);
        } else {
            failed_parts = failed_parts.saturating_add(1);
        }
        total_undercut_faces = total_undercut_faces.saturating_add(draft.undercut_faces);
        total_zero_draft_faces = total_zero_draft_faces.saturating_add(draft.zero_draft_faces);
        total_thin_locations = total_thin_locations.saturating_add(wall.thin_locations.len());
        entries.push(JsonVal::obj_from([
            ("path", JsonVal::Str(path.to_owned())),
            ("material", material.map_or(JsonVal::Null, |m| JsonVal::Str(m.to_owned()))),
            ("process", JsonVal::Str(process_name(process).to_owned())),
            ("triangle_count", json_usize(mesh.triangle_count())),
            ("parting_plane_z_m", json_num(parting_z_m)),
            ("pull_dir", json_point(pull_dir)),
            ("wall", wall_json(&wall, &wall_spec)),
            ("draft", draft_json(&draft, &draft_spec)),
            ("pass", JsonVal::Bool(pass)),
        ]));
    }

    let summary = JsonVal::obj_from([
        ("part_count", json_usize(entries.len())),
        ("passed_parts", json_usize(passed_parts)),
        ("failed_parts", json_usize(failed_parts)),
        ("total_undercut_faces", json_usize(total_undercut_faces)),
        ("total_zero_draft_faces", json_usize(total_zero_draft_faces)),
        ("total_thin_locations", json_usize(total_thin_locations)),
        ("pass", JsonVal::Bool(failed_parts == 0 && !entries.is_empty())),
    ]);
    let report = JsonVal::obj_from([
        ("schema", JsonVal::Str(CAST_SCHEMA.to_owned())),
        ("world_digest", JsonVal::Str(digest)),
        ("selection", JsonVal::Str(selection.to_owned())),
        ("parting_direction", json_point(pull_dir)),
        ("parts", JsonVal::Array(entries)),
        ("summary", summary),
    ]);
    let json = encode_pretty(&report).map_err(|err| err.to_string())?;
    let file = File::new("cast/cast_proof.json", format!("{json}\n").into_bytes());
    Ok(Made { files: vec![file], notes: Vec::new(), focused: false })
}
