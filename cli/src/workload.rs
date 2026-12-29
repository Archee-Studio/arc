use std::collections::{BTreeSet, VecDeque};

use arc_sys_fs::Fs;
use arc_units::{BridgeDirection, DimBridge, WorkloadDim, WorkloadProfile};

use crate::error::DriveError;
use crate::files::{join_path, norm_rel_path, read_utf8};

const MAX_DEPTH: usize = 3;
const MAX_FILES: usize = 32;

fn strip_and_braces(line: &str) -> (String, usize, usize) {
    let mut out = String::with_capacity(line.len());
    let (mut in_str, mut esc, mut slash, mut o, mut c) = (false, false, false, 0_usize, 0_usize);
    for ch in line.chars() {
        match (in_str, esc, ch) {
            (true, true, _) => esc = false,
            (true, false, '\\') => esc = true,
            (true, false, '"') => {
                in_str = false;
                out.push('"');
            }
            (true, false, _) => {}
            (false, _, '"') => {
                in_str = true;
                slash = false;
                out.push('"');
            }
            (false, _, '/') if slash => {
                let _ = out.pop();
                return (out, o, c);
            }
            (false, _, '{') => {
                slash = false;
                o = o.saturating_add(1);
                out.push('{');
            }
            (false, _, '}') => {
                slash = false;
                c = c.saturating_add(1);
                out.push('}');
            }
            (false, _, _) => {
                slash = ch == '/';
                out.push(ch);
            }
        }
    }
    (out, o, c)
}

fn is_ident(ch: char) -> bool { ch.is_ascii_alphanumeric() || ch == '_' }

fn find_bounded(h: &str, needle: &str, after_ok: impl Fn(&str) -> bool) -> bool {
    let mut off = 0_usize;
    while let Some(slice) = h.get(off..) {
        let Some(rel) = slice.find(needle) else { return false };
        let start = off.saturating_add(rel);
        let left = h.get(..start).and_then(|s| s.chars().next_back()).is_none_or(|c| !is_ident(c));
        if left && h.get(start.saturating_add(needle.len())..).is_some_and(&after_ok) { return true; }
        off = start.saturating_add(slice.get(rel..).and_then(|s| s.chars().next()).map_or(1_usize, char::len_utf8));
    }
    false
}

fn has_word(h: &str, w: &str) -> bool {
    find_bounded(h, w, |r| r.chars().next().is_none_or(|c| !is_ident(c)))
}

fn has_call(h: &str, name: &str) -> bool {
    find_bounded(h, name, |r| r.starts_with('('))
}

fn has_dot_variant(h: &str, name: &str) -> bool {
    let mut off = 0_usize;
    while let Some(slice) = h.get(off..) {
        let Some(rel) = slice.find('.') else { return false };
        let dot = off.saturating_add(rel);
        let after = dot.saturating_add(1);
        if let Some(rest) = h.get(after..).and_then(|s| s.strip_prefix(name))
            && rest.chars().next().is_none_or(|c| !is_ident(c))
        {
            return true;
        }
        off = after;
    }
    false
}

fn use_prefix<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let after = line.strip_prefix("use ")?.trim_start().strip_prefix(prefix)?;
    (after.is_empty() || after.starts_with(['.', '{', ' '])).then_some(after)
}

fn is_physics_4d(line: &str) -> bool {
    ["std.physics.cloth", "std.physics.contact", "std.physics.field"].iter().any(|p| use_prefix(line, p).is_some())
        || line.strip_prefix("use ").map(str::trim_start).and_then(|s| s.strip_prefix("std.physics.{"))
            .is_some_and(|s| ["cloth", "contact", "field"].iter().any(|k| has_word(s, k)))
}

#[derive(Default)]
struct Signals {
    has_4d: bool,
    has_3d: bool,
    has_proj: bool,
    has_2d: bool,
    has_1d: bool,
    has_dim_contract: bool,
}

fn for_active_line(source: &str, mut f: impl FnMut(&str)) {
    let (mut in_test, mut wait_b, mut test_d, mut top_d) = (false, false, 0_usize, 0_usize);
    for raw in source.lines() {
        let (stripped, o, cl) = strip_and_braces(raw);
        let c = stripped.trim();
        if c.is_empty() { continue; }
        let test_hdr = c.strip_prefix("test").is_some_and(|r| r.starts_with([' ', '\t']));
        if in_test || wait_b || (top_d == 0 && test_hdr) {
            if !in_test { wait_b = true; }
            if o > 0 { in_test = true; wait_b = false; test_d = test_d.saturating_add(o); }
            if in_test { test_d = test_d.saturating_sub(cl); in_test = test_d > 0; }
            continue;
        }
        top_d = top_d.saturating_add(o).saturating_sub(cl);
        f(c);
    }
}

fn scan_line(c: &str, sig: &mut Signals) {
    if use_prefix(c, "std.core.dimension").is_some()
        || has_word(c, "WorkloadContract")
        || has_word(c, "DimBridgeContract")
        || has_dot_variant(c, "Dim0")
    {
        sig.has_dim_contract = true;
    }
    if has_dot_variant(c, "Dim4") { sig.has_4d = true; }
    if has_dot_variant(c, "Dim3") { sig.has_3d = true; }
    if has_dot_variant(c, "Dim2") { sig.has_2d = true; }
    if has_dot_variant(c, "Dim1") { sig.has_1d = true; }
    if sig.has_dim_contract && has_dot_variant(c, "Project") { sig.has_proj = true; }
    if is_physics_4d(c) || ["std.control", "std.robotics", "std.cam"].iter().any(|p| use_prefix(c, p).is_some())
        || has_call(c, "solve") || find_bounded(c, "sim.", |_| true) { sig.has_4d = true; }
    if use_prefix(c, "std.mcad.shape").is_some() || find_bounded(c, "join ", |_| true)
        || ["revolve", "extrude", "cylinder", "block", "tube", "cone", "loft", "sweep", "sphere", "torus"].iter().any(|k| has_call(c, k)) { sig.has_3d = true; }
    if use_prefix(c, "std.paper").is_some() { sig.has_2d = true; }
    if find_bounded(c, "Cad", |r| r.trim_start().starts_with('{'))
        || find_bounded(c, "sheet", |r| r.trim_start().starts_with(':')) { sig.has_proj = true; sig.has_2d = true; }
    if use_prefix(c, "std.ecad.pcb").is_some() || has_word(c, "Profile2")
        || ["part PcbStackup", "part CopperTrace", "part PcbVia", "part NativeSheet", "part Sheet"].iter().any(|p| has_word(c, p)) { sig.has_2d = true; }
    if use_prefix(c, "std.mcad.tolerance").is_some() || ["fit", "datum", "Seat"].iter().any(|w| has_word(c, w)) { sig.has_1d = true; }
}

fn dir_of(path: &str) -> &str {
    match path.rsplit_once('/') { Some(("", _)) => "/", Some((d, _)) => d, None => "." }
}

fn local_use_rel(line: &str) -> Option<String> {
    let rest = line.strip_prefix("use ")?.trim_start();
    if rest.starts_with("std.") { return None; }
    let mp = rest.split_once(".{").map_or_else(|| rest.split_whitespace().next(), |(p, _)| Some(p.trim()))?;
    let segs: Vec<&str> = mp.split('.').collect();
    if segs.is_empty() || segs.iter().any(|s| s.is_empty() || !s.chars().all(is_ident)) { return None; }
    Some(format!("{}.arcl", segs.join("/")))
}

fn is_file(fs: &dyn Fs, p: &str) -> bool {
    matches!(fs.exists(p), Ok(true)) && matches!(fs.is_dir(p), Ok(false))
}

fn build_profile(s: &Signals) -> WorkloadProfile {
    use WorkloadDim::{Dim0, Dim1, Dim2, Dim3, Dim4};
    if s.has_3d || s.has_4d {
        let base = if s.has_3d { Dim3 } else if s.has_2d { Dim2 } else if s.has_1d { Dim1 } else { Dim0 };
        let mut p = WorkloadProfile::pure(base);
        if s.has_3d {
            if s.has_2d {
                p = p.with_bridge(DimBridge::lift(Dim2, Dim3, "shape_lift", "3D volume"));
            }
            if s.has_proj {
                p = p.with_bridge(DimBridge::project(Dim3, Dim2, "paper_proj", "Z depth/hidden"));
            }
        }
        if s.has_4d {
            let from = if s.has_3d { Dim3 } else if s.has_2d { Dim2 } else if s.has_1d { Dim1 } else { Dim0 };
            p = p.with_bridge(DimBridge::lift(from, Dim4, "dyn_solve", "time/field state"));
        }
        return p;
    }
    WorkloadProfile::pure(if s.has_2d { Dim2 } else if s.has_1d { Dim1 } else { Dim0 })
}

#[must_use]
pub fn classify_sources_workload(sources: &[&str]) -> WorkloadProfile {
    let mut s = Signals::default();
    for src in sources { for_active_line(src, |c| scan_line(c, &mut s)); }
    build_profile(&s)
}

#[must_use]
pub fn classify_source_workload(source: &str) -> WorkloadProfile {
    classify_sources_workload(&[source])
}

pub fn classify_file_workload(fs: &dyn Fs, file: &str) -> Result<WorkloadProfile, DriveError> {
    let root = norm_rel_path(file).to_owned();
    let rdir = dir_of(&root).to_owned();
    let mut s = Signals::default();
    let mut seen = BTreeSet::from([root.clone()]);
    let mut queue = VecDeque::from([(root, 0_usize)]);
    while let Some((path, depth)) = queue.pop_front() {
        let src = if depth == 0 { read_utf8(fs, file)? } else if let Ok(t) = read_utf8(fs, &path) { t } else { continue };
        let cdir = dir_of(&path);
        for_active_line(&src, |c| {
            scan_line(c, &mut s);
            if depth >= MAX_DEPTH || seen.len() >= MAX_FILES { return; }
            let Some(rel) = local_use_rel(c) else { return };
            let r = join_path(&rdir, &rel);
            let hit = if is_file(fs, &r) { Some(r) } else if cdir != rdir {
                let l = join_path(cdir, &rel);
                is_file(fs, &l).then_some(l)
            } else { None };
            if let Some(p) = hit {
                let n = norm_rel_path(&p).to_owned();
                if seen.insert(n.clone()) { queue.push_back((n, depth.saturating_add(1))); }
            }
        });
    }
    Ok(build_profile(&s))
}

#[must_use]
pub fn format_workload_summary(profile: &WorkloadProfile) -> String {
    let dim = profile.max_dim;
    if profile.bridges.is_empty() { return format!("{} ({}) [pure, 0 bridges]", dim.as_str(), dim.label()); }
    let parts: Vec<String> = profile.bridges.iter().map(|b| {
        let d = match b.direction { BridgeDirection::Lift => "lift", BridgeDirection::Project => "project", BridgeDirection::CrossDomain => "cross-domain" };
        format!("{}->{} {d} ({})", b.from.as_str(), b.to.as_str(), b.fidelity.as_str())
    }).collect();
    format!("{} ({}) [bridges: {}]", dim.as_str(), dim.label(), parts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::{classify_file_workload, classify_source_workload, format_workload_summary};
    use arc_sys_fs::MemFs;
    use arc_units::{BridgeDirection::{Lift, Project}, BridgeFidelity::{Enriched, LossyProjection}, WorkloadDim::{self, Dim0, Dim1, Dim2, Dim3, Dim4}, WorkloadProfile};

    fn check_pure(src: &str, dim: WorkloadDim, msg: &str) {
        let p = classify_source_workload(src);
        assert_eq!(p.max_dim, dim);
        assert!(p.is_pure_2d_or_below() && !p.requires_3d() && !p.requires_4d() && !p.is_cross_dimensional() && !p.has_lossy_bridge());
        assert_eq!(format_workload_summary(&p), msg);
    }

    fn check_d3_paper(p: &WorkloadProfile) {
        assert_eq!(p.max_dim, Dim3);
        assert!(p.requires_3d() && !p.requires_4d() && !p.is_pure_2d_or_below() && p.is_cross_dimensional() && p.has_lossy_bridge());
        assert_eq!(p.bridges.first().map(|b| (b.direction, b.fidelity)), Some((Lift, Enriched)));
        assert_eq!(p.bridges.get(1).map(|b| (b.direction, b.fidelity)), Some((Project, LossyProjection)));
        assert_eq!(format_workload_summary(p), "Dim3 (3D Solid/Mesh) [bridges: Dim2->Dim3 lift (Enriched), Dim3->Dim2 project (LossyProjection)]");
    }

    #[test]
    fn classifies_dim0_dim1_dim2_and_skips_tests() {
        let d0 = format!("arcl 0.1.0\nuse std.math.mechanics\nuse std.core.solver\nuse std.ecad.circuit\nuse std.physics.thermal\nuse std.physics.fluid\n{}{} cylinder(d: 10 mm)\nlet sim = 1\nlet simple = 2\nlet fitting = 3\nlet resolve = 4\nlet rejoin = 5\ntest \"t\" {{\n let sim_scope = 2\n solve(arm)\n sim.step()\n cylinder(d: 10 mm)\n}}\n", '/', '/');
        check_pure(&d0, Dim0, "Dim0 (0D Spec/Laws) [pure, 0 bridges]");
        check_pure("use std.mcad.tolerance\nlet g = fit(12 mm)\nlet d = datum\nlet s = Seat {}\n", Dim1, "Dim1 (1D Datum/Stackup) [pure, 0 bridges]");
        for s in ["use std.paper.sheet.{Cad}\nCad { sheet: \"A4\" }\n", "use std.ecad.pcb\nProfile2 {}\n", "pub part CopperTrace(w: Length = 0.25 mm) {}\n"] {
            check_pure(s, Dim2, "Dim2 (2D Paper/Planar) [pure, 0 bridges]");
        }
    }

    #[test]
    fn classifies_dim3_single_and_multifile() -> Result<(), String> {
        check_d3_paper(&classify_source_workload("use std.mcad.shape.{cylinder}\nuse std.paper.sheet.{Cad}\ncylinder(d: 10 mm, cad: Cad { sheet: \"A4\" })\n"));
        let fs = MemFs::from_entries(vec![
            ("kit/entry.arcl".to_owned(), b"use sub.part.{Gear}\npub part Top() { g = Gear() }\n".to_vec()),
            ("kit/sub/part.arcl".to_owned(), b"use entry.{Top}\nuse std.mcad.shape.{cylinder}\nuse std.paper.sheet.{Cad}\ncylinder(d: 10 mm, cad: Cad { sheet: \"A3\" })\n".to_vec()),
        ]).map_err(|e| e.to_string())?;
        check_d3_paper(&classify_file_workload(&fs, "kit/entry.arcl").map_err(|e| e.to_string())?);
        Ok(())
    }

    #[test]
    fn classifies_dim4_robotics_and_cloth_sim() {
        let cloth = classify_source_workload("use std.physics.{cloth, contact}\n");
        assert!(cloth.requires_4d() && cloth.requires_3d() && !cloth.is_pure_2d_or_below());
        assert_eq!(cloth.bridges.first().map(|b| (b.from, b.to)), Some((Dim0, Dim4)));
        let r = classify_source_workload("use std.mcad.shape.{block}\nuse std.robotics.kinematics\nlet st = solve(arm)\n");
        assert!(r.requires_4d());
        assert_eq!(r.bridges.len(), 1);
        assert_eq!(r.bridges.first().map(|b| (b.from, b.to)), Some((Dim3, Dim4)));
        let r2 = classify_source_workload("use std.mcad.shape.{block}\nProfile2 {}\nuse std.robotics.kinematics\nlet st = solve(arm)\n");
        assert_eq!(r2.bridges.first().map(|b| (b.from, b.to)), Some((Dim2, Dim3)));
        assert_eq!(r2.bridges.get(1).map(|b| (b.from, b.to)), Some((Dim3, Dim4)));
        for s in ["use std.cam.process\n", "use std.control.feedback\n", "use std.physics.field\n", "let x = sim.step()\n"] {
            assert!(classify_source_workload(s).requires_4d());
        }
    }

    #[test]
    fn hardens_masking_primitives_and_bridges() {
        let masked = "pub part Note() {\n let a = \"waist sits above pelvis datum\"\n let b = \"fit\"\n let c = \"sheet: A4\"\n let d = \"Cad { sheet: \\\"A3\\\" }\"\n let e = \"cylinder(d: 10 mm)\"\n}\n";
        check_pure(masked, Dim0, "Dim0 (0D Spec/Laws) [pure, 0 bridges]");
        let paper_import_only = "use std.paper.sheet.{Cad}\nuse std.mcad.shape.{tube}\ntube(d: 10 mm)\n";
        let pi = classify_source_workload(paper_import_only);
        assert_eq!(pi.max_dim, Dim3);
        assert_eq!(pi.bridges.len(), 1);
        assert_eq!(pi.bridges.first().map(|b| (b.from, b.to)), Some((Dim2, Dim3)));
        for prim in ["tube(d: 10 mm)", "cone(d: 10 mm)", "loft(a)", "sweep(a)", "sphere(r: 5 mm)", "torus(r: 5 mm)"] {
            let p = classify_source_workload(prim);
            assert_eq!(p.max_dim, Dim3);
            assert!(p.bridges.is_empty(), "unexpected bridge for {prim}: {:?}", p.bridges);
        }
        let d2_to_d4 = classify_source_workload("use std.ecad.pcb\nuse std.control.feedback\n");
        assert_eq!(d2_to_d4.max_dim, Dim4);
        assert_eq!(d2_to_d4.bridges.first().map(|b| (b.from, b.to)), Some((Dim2, Dim4)));
        let d1_to_d4 = classify_source_workload("use std.mcad.tolerance\nlet x = solve(a)\n");
        assert_eq!(d1_to_d4.bridges.first().map(|b| (b.from, b.to)), Some((Dim1, Dim4)));
        let dim_contract = classify_source_workload("use std.core.dimension.{WorkloadContract, DimBridgeContract}\nlet c = WorkloadContract { primary: .Dim2, max_dim: .Dim3 }\n");
        assert_eq!(dim_contract.max_dim, Dim3);
        assert_eq!(dim_contract.bridges.first().map(|b| (b.from, b.to)), Some((Dim2, Dim3)));
        let d0_contract = classify_source_workload("use std.core.dimension.{WorkloadContract}\nlet c = WorkloadContract { primary: .Dim0, max_dim: .Dim0 }\n");
        assert_eq!(d0_contract.max_dim, Dim0);
    }
}
