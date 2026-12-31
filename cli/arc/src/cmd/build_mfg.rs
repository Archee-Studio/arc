use std::collections::{BTreeMap, BTreeSet};

use arc_cad::cam::cast_proof::audit_cast_part;
use arc_cad::cam::classify::{PartClass, classify_part, is_cast_material, is_real_cast_candidate};
use arc_cad::cam::mill::{MillOptions, MillOutcome, plan_prismatic_part};
use arc_cad::cam::physics::{CuttingMaterial, CuttingPhysics, TurnCutSpec, turning_physics};
use arc_cad::cam::turn::{
    Holder, Lathe, TurnCheck, TurnJob, TurnOptions, TurnPlan, TurnTool, bore_job, check_turning,
    emit_lathe, plan_turning, shaft_jobs,
};
use arc_cad::cam::{CamError, EmittedProgram};
use arc_cad::mcad::cast_proof::CastProcess;
use arc_cad::mcad::skin_to_trimesh;
use arc_kernel::mesh::Skin;
use arc_compiler::emit::Compiled;
use arc_machine::{Machine, Part};
use arc_sys::format::{Carries, File, Format, Made, Work, unmarked};
use arc_sys::io::json::{JsonVal, encode_pretty};

pub(crate) const FORMATS: [Format; 2] = [NC, CAST];
const NC: Format = Format {
    name: "nc", endings: &["nc"], settings: &[], carries: Carries::Solid,
    without: "non-machinable geometry", known: unmarked, write: Some(write_nc), read: None,
};
const CAST: Format = Format {
    name: "cast", endings: &[], settings: &[], carries: Carries::Solid,
    without: "exact curved surfaces", known: unmarked, write: Some(write_cast), read: None,
};
const RAPID: f64 = 10_000.0;
const LATHE: TurnOptions = TurnOptions {
    lathe: Lathe { max_rpm: 2500.0, power_kw: 15.0, efficiency: 0.8 },
    allowance_mm: 0.5, face_mm: 2.0, skin_mm: 2.5, ra_um: Some(3.2), seat_ra_um: Some(0.8),
};
const MILL: MillOptions = MillOptions {
    max_rpm: 12_000.0, max_power_kw: 15.0, efficiency: 0.85, rapid_mm_min: RAPID,
    xy_allowance_mm: 2.0, top_allowance_mm: 1.5, cast_datum_only: false,
};
const CIRCLIP: TurnTool = TurnTool {
    number: 3, name: "Circlip groove insert 1.3 mm, corner 0.1",
    holder: Holder::Groove { width_mm: 1.3, reach_mm: 6.0 },
    nose_mm: 0.1, lead_deg: 90.0, trail_deg: 90.0, edge_mm: 1.3, max_depth_mm: 1.3, feed_mm: (0.03, 0.08),
};

fn jn(v: f64) -> JsonVal { if v.is_finite() { JsonVal::Num(v) } else { JsonVal::Null } }
fn js(s: &str) -> JsonVal { JsonVal::Str(s.to_owned()) }
fn jb(b: bool) -> JsonVal { JsonVal::Bool(b) }
fn ju(v: usize) -> JsonVal { i64::try_from(v).map_or_else(|_| js(&v.to_string()), JsonVal::Int) }
fn jpt(p: [f64; 3]) -> JsonVal { JsonVal::Array(p.into_iter().map(jn).collect()) }
fn jpts(ps: &[[f64; 3]]) -> JsonVal { JsonVal::Array(ps.iter().take(16).copied().map(jpt).collect()) }
fn jm(m: Option<&str>) -> JsonVal { m.map_or(JsonVal::Null, js) }
fn jskip(p: &str, r: String) -> JsonVal { JsonVal::obj_from([("part_path", js(p)), ("reason", JsonVal::Str(r))]) }
fn digest(w: &Work<'_>) -> Result<String, String> { Ok(w.shelf.need::<Compiled>()?.linked.world_digest.to_string()) }
fn slug(r: &str) -> String {
    let (mut o, mut d) = (String::with_capacity(r.len()), false);
    for c in r.chars() {
        if c.is_ascii_alphanumeric() { o.push(c.to_ascii_lowercase()); d = false; }
        else if !d && !o.is_empty() { o.push('_'); d = true; }
    }
    let t = o.trim_end_matches('_'); if t.is_empty() { "part".to_owned() } else { t.to_owned() }
}
fn uniq(used: &mut BTreeSet<String>, base: &str, tag: &str) -> String {
    let f = format!("cam/{base}_{tag}.nc");
    if used.insert(f.clone()) { return f; }
    for n in 2_usize.. { let c = format!("cam/{base}_{tag}_{n}.nc"); if used.insert(c.clone()) { return c; } }
    f
}
fn is_gouge(e: &CamError) -> bool {
    matches!(e, CamError::RapidThroughStock{..}|CamError::CutIntoPart{..}|CamError::MaterialLeft{..}|CamError::RapidCollision{..}|CamError::CutGouge{..}|CamError::FluteDepthExceeded{..}|CamError::ClearanceViolation{..}|CamError::ExcessiveSpindlePower{..})
}
fn is_skip(e: &CamError) -> bool {
    matches!(e, CamError::NotRound{..}|CamError::Teeth{..}|CamError::NoCuttingData{..}|CamError::InvalidStock{..}|CamError::InvalidOperation{..}|CamError::TooSmooth{..}|CamError::EmptyToolpath|CamError::EmptySlice{..}|CamError::ExcessiveSpindlePower{..})
}
fn jphys(p: &CuttingPhysics) -> JsonVal {
    JsonVal::obj_from([
        ("material", js(p.material_name)), ("kc_eff_n_mm2", jn(p.kc_eff_n_mm2)),
        ("force_n", jn(p.force_n)), ("power_kw", jn(p.power_kw)), ("taylor_life_min", jn(p.taylor_life_min)),
        ("deflection_mm", jn(p.deflection_mm)), ("ra_um", jn(p.ra_um)),
        ("thin_wall_chatter_risk", jb(p.thin_wall_chatter_risk)),
        ("warnings", JsonVal::Array(p.warnings.iter().map(|s| js(s)).collect())),
    ])
}
struct TurnOut { plan: TurnPlan, check: TurnCheck, prog: EmittedProgram, stock_r: f64, groove: &'static str, phys: Option<CuttingPhysics> }
fn run_turn(part: &Part<'_>, mut job: TurnJob<'_>) -> Result<TurnOut, CamError> {
    let stock_r = job.stock_radius;
    let (plan, groove) = match plan_turning(&job) {
        Ok(p) => (p, "default_3mm"),
        Err(CamError::InvalidOperation { .. }) => { job.tools.groove = CIRCLIP; (plan_turning(&job)?, "circlip_1.3mm") }
        Err(e) => return Err(e),
    };
    let check = check_turning(&plan, &job)?;
    let phys = part.material.as_deref().and_then(|m| CuttingMaterial::of(m).ok()).and_then(|mat| {
        let op = plan.ops.first()?;
        let wall = part.path.to_ascii_lowercase().contains("heatexchangecylinder").then_some(0.5);
        Some(turning_physics(&mat, TurnCutSpec {
            speed_m_min: op.cut.speed_m_min, feed_mm: op.cut.feed_mm, depth_mm: op.cut.depth_mm,
            lead_deg: op.tool.lead_deg, nose_mm: op.tool.nose_mm, efficiency: LATHE.lathe.efficiency,
            outer_radius_mm: stock_r, wall_thickness_mm: wall,
        }))
    });
    let mut prog = emit_lathe(&plan, RAPID)?;
    if let Some(ref p) = phys {
        let mut h = vec![format!("({})", p.header_line())];
        h.extend(p.warnings.iter().map(|w| format!("(WARN: {})", w.to_ascii_uppercase())));
        if let Some((f, r)) = prog.gcode.split_once('\n') { prog.gcode = format!("{f}\n{}\n{r}", h.join("\n")); prog.line_count = prog.gcode.lines().count(); }
    }
    Ok(TurnOut { plan, check, prog, stock_r, groove, phys })
}
fn jturn(p: &Part<'_>, proc: &'static str, side: usize, file: &str, o: &TurnOut) -> (JsonVal, usize) {
    let g = usize::from(!o.check.hollow.is_empty() && proc == "turn");
    let ops = o.plan.ops.iter().map(|op| js(op.name)).collect();
    (JsonVal::obj_from([
        ("part_path", js(p.path)), ("process", js(proc)), ("side", ju(side)), ("file", js(file)),
        ("material", jm(p.material.as_deref())), ("stock_radius_mm", jn(o.stock_r)), ("length_mm", jn(o.plan.length)),
        ("line_count", ju(o.prog.line_count)), ("op_count", ju(o.plan.ops.len())), ("ops", JsonVal::Array(ops)),
        ("cut_distance_mm", jn(o.prog.cut_distance_mm)), ("rapid_distance_mm", jn(o.prog.rapid_distance_mm)),
        ("estimated_cycle_time_sec", jn(o.prog.estimated_cycle_time_sec)), ("checked_places", ju(o.check.places)),
        ("nearest_mm", jn(o.check.nearest_mm)), ("corner_count", ju(o.check.corners.len())),
        ("hollow_count", ju(o.check.hollow.len())), ("not_round_count", ju(o.check.not_round.len())),
        ("gouge_count", ju(g)), ("physics", o.phys.as_ref().map_or(JsonVal::Null, jphys)),
        ("gcode_blake3", js(&o.prog.digest_hex)), ("groove_tool", js(o.groove)),
    ]), g)
}
fn jmill(p: &Part<'_>, file: &str, o: &MillOutcome) -> JsonVal {
    let d = &o.dexel;
    let dx = JsonVal::obj_from([
        ("step_mm", jn(d.step_mm)), ("remaining_mm3", jn(d.remaining_stock_mm3)),
        ("max_gouge_mm", jn(d.max_gouge_mm)), ("max_cusp_mm", jn(d.max_cusp_mm)),
        ("rapid_crash_mm", jn(d.rapid_crash_mm)), ("air_cut_pct", jn(d.air_cut_pct)),
        ("cost_usd", jn(d.estimated_cost_usd)), ("holder", js(o.holder_label)),
    ]);
    JsonVal::obj_from([
        ("part_path", js(p.path)), ("process", js(o.process)), ("side", JsonVal::Int(1)), ("file", js(file)),
        ("material", jm(p.material.as_deref())), ("line_count", ju(o.program.line_count)),
        ("op_count", ju(o.ops.len())), ("ops", JsonVal::Array(o.ops.iter().map(|s| js(s)).collect())),
        ("cut_distance_mm", jn(o.program.cut_distance_mm)), ("rapid_distance_mm", jn(o.program.rapid_distance_mm)),
        ("estimated_cycle_time_sec", jn(o.program.estimated_cycle_time_sec)),
        ("checked_moves", ju(o.check.checked_moves)), ("max_ramp_deg", jn(o.max_ramp_deg)),
        ("gouge_count", JsonVal::Int(0)), ("dexel", dx), ("physics", jphys(&o.physics)),
        ("gcode_blake3", js(&o.program.digest_hex)),
    ])
}
fn cad_kind(machine: &Machine, path: &str) -> Option<String> {
    let root = &machine.design.root;
    let rest = path.split('#').next().unwrap_or(path).strip_prefix(root.path.as_str()).unwrap_or(path);
    root.find(rest.trim_start_matches('.'))?.hint("cad", "kind")?.text().map(|s| s.to_ascii_lowercase())
}
fn try_mill(p: &Part<'_>, smap: &BTreeMap<&str, &Skin>, cast_only: bool, used: &mut BTreeSet<String>,
    entries: &mut Vec<JsonVal>, files: &mut Vec<File>, skipped: &mut Vec<JsonVal>) -> bool {
    let Some(mat) = p.material.as_deref() else { skipped.push(jskip(p.path, "no material".to_owned())); return false; };
    let Some(skin) = smap.get(p.path) else { skipped.push(jskip(p.path, "no mesh".to_owned())); return false; };
    let Ok(mesh) = skin_to_trimesh(p.path, skin, 1.0) else { skipped.push(jskip(p.path, "mesh err".to_owned())); return false; };
    match plan_prismatic_part(p.path, p.body, &mesh, mat, &MillOptions { cast_datum_only: cast_only, ..MILL }) {
        Ok(o) => {
            let rel = uniq(used, &slug(p.path), if cast_only { "cast_mill" } else { "mill" });
            entries.push(jmill(p, &rel, &o));
            files.push(File::new(rel, o.program.gcode.into_bytes()));
            true
        }
        Err(e) => { skipped.push(jskip(p.path, format!("mill: {e}"))); false }
    }
}
fn write_nc(work: &Work<'_>) -> Result<Made, String> {
    let machine = work.shelf.need::<Machine>()?;
    let wd = digest(work)?;
    let skins = work.shelf.make(|| machine.skins().map_err(|e| e.to_string()))?;
    let smap: BTreeMap<&str, &Skin> = skins.iter().map(|(p, s)| (p.as_str(), s)).collect();
    let (mut files, mut entries, mut skipped, mut used) = (Vec::new(), Vec::new(), Vec::new(), BTreeSet::new());
    let (mut gouges, mut nt, mut nb, mut nm, mut nc) = (0_usize, 0_usize, 0_usize, 0_usize, 0_usize);
    let mut sorted: Vec<Part<'_>> = machine.parts();
    sorted.sort_by(|a, b| a.path.cmp(b.path));
    let marked: Vec<Part<'_>> = sorted.iter().filter(|p| cad_kind(&machine, p.path).as_deref() == Some("turned")).cloned().collect();
    let targets = if marked.is_empty() { sorted } else { marked };
    for part in targets {
        let kind = cad_kind(&machine, part.path);
        match classify_part(part.path, part.name, part.material.as_deref(), kind.as_deref(), part.body) {
            PartClass::SkipCatalog(r) | PartClass::SkipNonMachinable(r) => skipped.push(jskip(part.path, r.to_owned())),
            PartClass::ToothedBlank => skipped.push(jskip(part.path, "toothed: hobbing not planned".to_owned())),
            PartClass::TurnedHollow { bore_radius_mm, length_mm, front } => {
                if let Ok(j) = bore_job(&machine, &[part.path], front, length_mm, bore_radius_mm, &LATHE)
                    && let Ok(o) = run_turn(&part, j)
                {
                    let rel = uniq(&mut used, &slug(part.path), "bore");
                    let (row, g) = jturn(&part, "bore", 1, &rel, &o);
                    gouges = gouges.saturating_add(g); entries.push(row);
                    files.push(File::new(rel, o.prog.gcode.into_bytes())); nb = nb.saturating_add(1);
                } else if try_mill(&part, &smap, true, &mut used, &mut entries, &mut files, &mut skipped) { nc = nc.saturating_add(1); }
            }
            PartClass::CastFinish => { if try_mill(&part, &smap, true, &mut used, &mut entries, &mut files, &mut skipped) { nc = nc.saturating_add(1); } }
            PartClass::PrismaticMill => { if try_mill(&part, &smap, false, &mut used, &mut entries, &mut files, &mut skipped) { nm = nm.saturating_add(1); } }
            PartClass::TurnedSolid => {
                let jobs = match shaft_jobs(&machine, part.path, &LATHE) {
                    Ok(j) => j, Err(e) if is_skip(&e) => { skipped.push(jskip(part.path, e.to_string())); continue; }
                    Err(e) => return Err(format!("turn `{}`: {e}", part.path)),
                };
                let base = slug(part.path);
                for (i, job) in jobs.into_iter().enumerate() {
                    let s = i.saturating_add(1);
                    let o = match run_turn(&part, job) {
                        Ok(o) => o,
                        Err(e) if is_gouge(&e) => return Err(format!("gouge `{}` s{s}: {e}", part.path)),
                        Err(e) if is_skip(&e) => { skipped.push(jskip(part.path, format!("s{s}: {e}"))); continue; }
                        Err(e) => return Err(format!("turn `{}` s{s}: {e}", part.path)),
                    };
                    if !o.check.hollow.is_empty() { skipped.push(jskip(part.path, format!("s{s}: {} hollow", o.check.hollow.len()))); continue; }
                    let rel = uniq(&mut used, &base, &format!("side{s}"));
                    let (row, g) = jturn(&part, "turn", s, &rel, &o);
                    gouges = gouges.saturating_add(g); entries.push(row);
                    files.push(File::new(rel, o.prog.gcode.into_bytes())); nt = nt.saturating_add(1);
                }
            }
        }
    }
    if gouges > 0 { return Err(format!("CAM produced {gouges} gouge(s); refusing to emit")); }
    let notes = if entries.is_empty() { vec!["no machinable solids matched; wrote empty cam/manifest.json".to_owned()] } else { Vec::new() };
    let manifest = JsonVal::obj_from([
        ("schema", js("arc.cam.turn.0.1.0")), ("world_digest", js(&wd)),
        ("lathe", JsonVal::obj_from([("max_rpm", jn(LATHE.lathe.max_rpm)), ("power_kw", jn(LATHE.lathe.power_kw)), ("efficiency", jn(LATHE.lathe.efficiency)), ("rapid_mm_min", jn(RAPID))])),
        ("process_counts", JsonVal::obj_from([("turn", ju(nt)), ("bore", ju(nb)), ("mill", ju(nm)), ("cast_finish", ju(nc))])),
        ("program_count", ju(entries.len())), ("gouge_count", ju(gouges)), ("parts", JsonVal::Array(entries)), ("skipped", JsonVal::Array(skipped)),
    ]);
    let json = encode_pretty(&manifest).map_err(|e| e.to_string())?;
    files.insert(0, File::new("cam/manifest.json", format!("{json}\n").into_bytes()));
    Ok(Made { files, notes, focused: false })
}
fn proc_str(p: CastProcess) -> &'static str {
    match p { CastProcess::SandCastIron => "sand_cast_iron", CastProcess::DieCastAluminum => "die_cast_aluminum", CastProcess::InjectionMold => "injection_mold", CastProcess::CncMachined => "cnc_machined" }
}
fn cast_proc(m: Option<&str>) -> CastProcess {
    if is_cast_material(m) { return CastProcess::SandCastIron; }
    let t = m.unwrap_or("").to_ascii_lowercase();
    if t.contains("al") || t.contains("adc") || t.contains("a380") { CastProcess::DieCastAluminum }
    else if t.contains("abs") || t.contains("pom") || t.contains("ptfe") || t.contains("pa6") { CastProcess::InjectionMold }
    else { CastProcess::CncMachined }
}
fn write_cast(work: &Work<'_>) -> Result<Made, String> {
    let machine = work.shelf.need::<Machine>()?;
    let wd = digest(work)?;
    let skins = work.shelf.make(|| machine.skins().map_err(|e| e.to_string()))?;
    let meta: BTreeMap<&str, (&str, Option<String>)> = machine.parts().into_iter().map(|p| (p.path, (p.name, p.material))).collect();
    let (mut marked, mut cast_only, mut all) = (Vec::new(), Vec::new(), Vec::new());
    for (path, skin) in skins.iter() {
        let (name, mat) = meta.get(path.as_str()).map_or((path.as_str(), None), |(n, m)| (*n, m.as_deref()));
        let kind = cad_kind(&machine, path);
        let mesh = skin_to_trimesh(path, skin, 1e-3).map_err(|e| format!("mesh `{path}`: {e}"))?;
        let mm = mesh.aabb().map_or(0.0, |b| b.extents().x.max(b.extents().y).max(b.extents().z) * 1000.0);
        let item = (path.as_str(), mesh, mat);
        if kind.as_deref() == Some("cast") { marked.push(item.clone()); }
        if is_real_cast_candidate(path, name, mat, kind.as_deref(), mm) { cast_only.push(item.clone()); }
        all.push(item);
    }
    let (sel, mut targets) = if !marked.is_empty() { ("cad_cast", marked) } else if !cast_only.is_empty() { ("cast_housing", cast_only) } else { ("all_bodies", all) };
    targets.sort_by(|a, b| a.0.cmp(b.0));
    let mut entries = Vec::new();
    let (mut ok, mut bad, mut uc, mut zd, mut th) = (0_usize, 0_usize, 0_usize, 0_usize, 0_usize);
    for (path, mesh, mat) in targets {
        let proc = cast_proc(mat);
        let pr = audit_cast_part(&mesh, proc).map_err(|e| format!("cast `{path}`: {e}"))?;
        if pr.pass { ok = ok.saturating_add(1); } else { bad = bad.saturating_add(1); }
        let (d, w, c) = (&pr.optimal_parting.draft, &pr.wall, &pr.chvorinov);
        uc = uc.saturating_add(d.undercut_faces); zd = zd.saturating_add(d.zero_draft_faces); th = th.saturating_add(w.thin_locations.len());
        entries.push(JsonVal::obj_from([
            ("path", js(path)), ("material", jm(mat)), ("process", js(proc_str(proc))), ("triangle_count", ju(mesh.triangle_count())),
            ("parting_plane_z_m", jn(pr.optimal_parting.parting_plane_d_m)), ("pull_dir", jpt(pr.optimal_parting.pull_dir)), ("candidates_checked", ju(pr.optimal_parting.candidates_checked)),
            ("chvorinov", JsonVal::obj_from([("volume_m3", jn(c.volume_m3)), ("area_m2", jn(c.area_m2)), ("modulus_mm", jn(c.modulus_mm)), ("hotspot_modulus_mm", jn(c.hotspot_modulus_mm)), ("min_feeder_modulus_mm", jn(c.min_feeder_modulus_mm)), ("solidification_ratio", jn(c.solidification_ratio)), ("pass", jb(c.pass))])),
            ("wall", JsonVal::obj_from([("min_required_mm", jn(pr.wall_spec.min_wall_mm)), ("max_hotspot_ratio", jn(pr.wall_spec.max_hotspot_ratio)), ("min_measured_mm", jn(w.p05_mm)), ("min_raw_mm", jn(w.min_raw_mm)), ("p05_mm", jn(w.p05_mm)), ("p50_mm", jn(w.p50_mm)), ("p95_mm", jn(w.p95_mm)), ("max_measured_mm", jn(w.max_measured_mm)), ("hotspot_ratio", jn(w.hotspot_ratio)), ("sample_count", ju(w.sample_count)), ("filtered_noise_count", ju(w.filtered_noise_count)), ("thin_location_count", ju(w.thin_locations.len())), ("thin_locations", jpts(&w.thin_locations)), ("pass", jb(w.pass))])),
            ("draft", JsonVal::obj_from([("min_required_deg", jn(pr.draft_spec.min_draft_deg)), ("total_faces", ju(d.total_faces)), ("parting_plane_faces", ju(d.parting_plane_faces)), ("pass_faces", ju(d.pass_faces)), ("zero_draft_faces", ju(d.zero_draft_faces)), ("insufficient_draft_faces", ju(d.insufficient_draft_faces)), ("undercut_faces", ju(d.undercut_faces)), ("min_draft_deg", jn(d.min_draft_deg)), ("max_undercut_deg", jn(d.max_undercut_deg)), ("checked_area_m2", jn(d.checked_area_m2)), ("undercut_area_m2", jn(d.undercut_area_m2)), ("zero_draft_area_m2", jn(d.zero_draft_area_m2)), ("worst_locations", jpts(&d.worst_locations)), ("undercut_locations", jpts(&d.undercut_locations)), ("pass", jb(d.pass))])),
            ("pass", jb(pr.pass)),
        ]));
    }
    let summary = JsonVal::obj_from([("part_count", ju(entries.len())), ("passed_parts", ju(ok)), ("failed_parts", ju(bad)), ("total_undercut_faces", ju(uc)), ("total_zero_draft_faces", ju(zd)), ("total_thin_locations", ju(th)), ("pass", jb(bad == 0 && !entries.is_empty()))]);
    let report = JsonVal::obj_from([("schema", js("arc.cast_proof.0.1.0")), ("world_digest", js(&wd)), ("selection", js(sel)), ("parting_direction", jpt([0.0, 0.0, 1.0])), ("parts", JsonVal::Array(entries)), ("summary", summary)]);
    let json = encode_pretty(&report).map_err(|e| e.to_string())?;
    Ok(Made { files: vec![File::new("cast/cast_proof.json", format!("{json}\n").into_bytes())], notes: Vec::new(), focused: false })
}
