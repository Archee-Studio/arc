use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use arc_cad::mcad::pmi_diff::{DiffSeverity, PmiChange};
use arc_compiler::air::Digest;
use arc_kernel::geom::{TopoId, Vec3};
use arc_kernel::mesh::{AssemblyBody, TriMesh};
use arc_machine::Solids;
use arc_paper::plain::{
    ProjectionKind, ProjectedView, SheetLayout, SheetSize, ViewDir, compose_sheet, try_project_mesh,
};
use arc_sys::fs::Fs;
use arc_sys::io::json::{JsonVal, encode_json};

const M3_MM3: f64 = 1e9;
const M2_MM2: f64 = 1e6;
const M_MM: f64 = 1e3;
const SQ: f64 = 100.0;
const PAD: f64 = 10.0;
const MAX_T: usize = 50_000;
const VIEWS: [ViewDir; 3] = [ViewDir::Front, ViewDir::Top, ViewDir::Left];

#[derive(Debug, Clone)]
pub(crate) struct SpatialDiff {
    pub(crate) changes: Vec<PmiChange>,
    pub(crate) json: String,
    pub(crate) text: String,
}

#[derive(Clone, Copy)]
struct Metrics { vol: f64, area: f64, min: [f64; 3], max: [f64; 3], verts: usize, tris: usize, hash: [u8; 32] }

#[derive(Clone, Copy)]
struct Frame { cx_m: f64, cy_m: f64, cx_s: f64, cy_s: f64, scale: f64, w: f64, h: f64 }

struct ViewDiff { view: &'static str, add: usize, rem: usize, va: usize, vr: usize, ha: usize, hr: usize, bbox: Option<[f64; 4]>, crop: Option<[f64; 4]> }

type StrokeKey = (bool, i64, i64, i64, i64);

pub(crate) fn diff_spatial(fs: &dyn Fs, before: &str, after: &str) -> Option<SpatialDiff> {
    let (m_a, m_b) = (crate::sheet::machine(fs, before).ok()?, crate::sheet::machine(fs, after).ok()?);
    let (s_a, s_b) = (m_a.design.solids(&m_a.bodies).ok()?, m_b.design.solids(&m_b.bodies).ok()?);
    if s_a.bodies.is_empty() || s_b.bodies.is_empty() { return None; }
    let (mut changes, mut text) = (Vec::new(), String::new());
    let geom = diff_geometry(&s_a, &s_b, &mut changes, &mut text)?;
    let sheet = diff_sheets(&s_a, &s_b, &mut text);
    let json = format!("\"geometry\":{},\"drawing_2d\":{}", encode_json(&geom), sheet.map_or_else(|| "null".to_owned(), |v| encode_json(&v)));
    Some(SpatialDiff { changes, json, text })
}

pub(crate) fn spatial_changes(sp: &SpatialDiff) -> Vec<PmiChange> {
    sp.changes.clone()
}

pub(crate) fn format_spatial_json(spatial: Option<&SpatialDiff>) -> String {
    spatial.map_or_else(|| "\"geometry\":null,\"drawing_2d\":null".to_owned(), |sp| sp.json.clone())
}

pub(crate) fn format_spatial_text(sp: &SpatialDiff, out: &mut String) {
    out.push_str(&sp.text);
}

fn body_map(s: &Solids) -> BTreeMap<&str, &AssemblyBody> {
    s.bodies.iter().map(|b| (b.name.as_str(), b)).collect()
}

fn push_change(out: &mut Vec<PmiChange>, key: String, severity: DiffSeverity, before: Option<String>, after: Option<String>, reason: &str) {
    out.push(PmiChange { key, severity, before, after, reason: reason.to_owned() });
}

fn jnum(v: f64) -> JsonVal {
    let c = clean(v);
    JsonVal::Num((c * 1e3).round() / 1e3)
}

fn jarr<const N: usize>(vals: [f64; N]) -> JsonVal {
    JsonVal::Array(vals.into_iter().map(jnum).collect())
}

fn ju(v: usize) -> JsonVal {
    i64::try_from(v).map_or(JsonVal::Int(0), JsonVal::Int)
}

fn jstrs(items: &[String]) -> JsonVal {
    JsonVal::Array(items.iter().cloned().map(JsonVal::Str).collect())
}

fn body_j(name: &str, status: &str, (va, vb, dv, da): (Option<f64>, Option<f64>, Option<f64>, Option<f64>), bd: Option<[f64; 3]>, bs: Option<[f64; 6]>, changed: bool) -> JsonVal {
    let f = |v: Option<f64>| v.map_or(JsonVal::Null, jnum);
    JsonVal::obj_from([("name", JsonVal::Str(name.to_owned())), ("status", JsonVal::Str(status.to_owned())), ("volume_a_mm3", f(va)), ("volume_b_mm3", f(vb)), ("volume_delta_mm3", f(dv)), ("bbox_delta_mm", bd.map_or(JsonVal::Null, jarr)), ("bbox_shift_mm", bs.map_or(JsonVal::Null, jarr)), ("area_delta_mm2", f(da)), ("changed_geometry", JsonVal::Bool(changed))])
}

fn diff_geometry(s_a: &Solids, s_b: &Solids, changes: &mut Vec<PmiChange>, text: &mut String) -> Option<JsonVal> {
    let (map_a, map_b) = (body_map(s_a), body_map(s_b));
    let names: BTreeSet<&str> = map_a.keys().chain(map_b.keys()).copied().collect();
    let (mut bodies, mut added, mut removed, mut details) = (Vec::new(), Vec::new(), Vec::new(), String::new());
    let mut changed_n = 0_usize;
    for name in names {
        let key = format!("geometry.{name}");
        match (map_a.get(name), map_b.get(name)) {
            (Some(ba), Some(bb)) => {
                let (ma, mb) = (measure(&ba.mesh)?, measure(&bb.mesh)?);
                let (dv, da) = (mb.vol - ma.vol, mb.area - ma.area);
                let ([ax0, ay0, az0], [ax1, ay1, az1]) = (ma.min, ma.max);
                let ([bx0, by0, bz0], [bx1, by1, bz1]) = (mb.min, mb.max);
                let bd = [clean((bx1 - bx0) - (ax1 - ax0)), clean((by1 - by0) - (ay1 - ay0)), clean((bz1 - bz0) - (az1 - az0))];
                let bs = [clean(bx0 - ax0), clean(by0 - ay0), clean(bz0 - az0), clean(bx1 - ax1), clean(by1 - ay1), clean(bz1 - az1)];
                let ch = dv.abs() > 1e-2 || da.abs() > 1e-2 || bs.iter().any(|d| d.abs() > 1e-3) || ma.verts != mb.verts || ma.tris != mb.tris || ma.hash != mb.hash;
                if ch {
                    changed_n = changed_n.saturating_add(1);
                    let [dx, dy, dz] = bd;
                    push_change(changes, key, DiffSeverity::Info, Some(format!("vol {:.2} mm3", ma.vol)), Some(format!("vol {:.2} mm3, bbox delta [{dx:.2}, {dy:.2}, {dz:.2}] mm", mb.vol)), "body geometry changed");
                    let _w = writeln!(&mut details, "  {name}: changed (vol {dv:+.2} mm3, bbox delta [{dx:.2}, {dy:.2}, {dz:.2}] mm)");
                }
                bodies.push(body_j(name, if ch { "changed" } else { "unchanged" }, (Some(ma.vol), Some(mb.vol), Some(dv), Some(da)), Some(bd), Some(bs), ch));
            }
            (None, Some(bb)) => {
                let vol = measure(&bb.mesh)?.vol;
                added.push(name.to_owned());
                push_change(changes, key, DiffSeverity::Additive, None, Some(format!("vol {vol:.2} mm3")), "solid body added");
                let _w = writeln!(&mut details, "  {name}: added");
                bodies.push(body_j(name, "added", (None, Some(vol), None, None), None, None, true));
            }
            (Some(ba), None) => {
                let vol = measure(&ba.mesh)?.vol;
                removed.push(name.to_owned());
                push_change(changes, key, DiffSeverity::Breaking, Some(format!("vol {vol:.2} mm3")), None, "solid body removed");
                let _w = writeln!(&mut details, "  {name}: removed");
                bodies.push(body_j(name, "removed", (Some(vol), None, None, None), None, None, true));
            }
            (None, None) => {}
        }
    }
    let (ca, cb) = (s_a.clashes(0.0).ok()?, s_b.clashes(0.0).ok()?);
    let pair = |a: &str, b: &str| if a <= b { format!("{a} <-> {b}") } else { format!("{b} <-> {a}") };
    let pa: BTreeSet<String> = ca.met.iter().map(|c| pair(&c.body_a, &c.body_b)).collect();
    let pb: BTreeSet<String> = cb.met.iter().map(|c| pair(&c.body_a, &c.body_b)).collect();
    let new_clashes: Vec<String> = pb.difference(&pa).cloned().collect();
    let old_clashes: Vec<String> = pa.difference(&pb).cloned().collect();
    for p in &new_clashes {
        push_change(changes, format!("clash.{p}"), DiffSeverity::Breaking, Some("clear".into()), Some("clash".into()), "clash introduced");
    }
    for p in &old_clashes {
        push_change(changes, format!("clash.{p}"), DiffSeverity::Info, Some("clash".into()), Some("clear".into()), "clash resolved");
    }
    let (oa, ob) = (s_a.order(None).ok()?, s_b.order(None).ok()?);
    let ba: BTreeSet<String> = oa.blocked.iter().cloned().collect();
    let bb: BTreeSet<String> = ob.blocked.iter().cloned().collect();
    let newly_blocked: Vec<String> = bb.difference(&ba).cloned().collect();
    let unblocked: Vec<String> = ba.difference(&bb).cloned().collect();
    for n in &newly_blocked {
        push_change(changes, format!("disassembly.{n}"), DiffSeverity::Breaking, Some("removable".into()), Some("blocked".into()), "body newly blocked in disassembly");
    }
    for n in &unblocked {
        push_change(changes, format!("disassembly.{n}"), DiffSeverity::Info, Some("blocked".into()), Some("removable".into()), "body unblocked in disassembly");
    }
    let _w = writeln!(text, "geometry (3D): {changed_n} changed, {} added, {} removed | clashes: {} -> {} | disassembly complete: {} -> {}", added.len(), removed.len(), pa.len(), pb.len(), oa.complete, ob.complete);
    text.push_str(&details);
    let dis = JsonVal::obj_from([("complete_a", JsonVal::Bool(oa.complete)), ("complete_b", JsonVal::Bool(ob.complete)), ("blocked_a", jstrs(&ba.into_iter().collect::<Vec<_>>())), ("blocked_b", jstrs(&bb.into_iter().collect::<Vec<_>>())), ("newly_blocked", jstrs(&newly_blocked)), ("unblocked", jstrs(&unblocked))]);
    Some(JsonVal::obj_from([("changed_bodies", ju(changed_n)), ("added_bodies", jstrs(&added)), ("removed_bodies", jstrs(&removed)), ("bodies", JsonVal::Array(bodies)), ("clashes_a", ju(pa.len())), ("clashes_b", ju(pb.len())), ("introduced_clashes", jstrs(&new_clashes)), ("resolved_clashes", jstrs(&old_clashes)), ("disassembly", dis)]))
}

fn measure(mesh: &TriMesh) -> Option<Metrics> {
    let (vol, area, aabb) = (mesh.signed_volume().ok()?.abs() * M3_MM3, mesh.surface_area().ok()? * M2_MM2, mesh.aabb().ok()?);
    let (min, max) = ([aabb.min.x * M_MM, aabb.min.y * M_MM, aabb.min.z * M_MM], [aabb.max.x * M_MM, aabb.max.y * M_MM, aabb.max.z * M_MM]);
    Some(Metrics { vol, area, min, max, verts: mesh.vertex_count(), tris: mesh.triangle_count(), hash: hash_mesh(mesh, vol, area, min, max) })
}

fn hash_mesh(mesh: &TriMesh, vol: f64, area: f64, min: [f64; 3], max: [f64; 3]) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    let _ = h.update(&mesh.vertex_count().to_le_bytes());
    let _ = h.update(&mesh.triangle_count().to_le_bytes());
    let q3 = |v: Vec3| [qi64(v.x, 1e7), qi64(v.y, 1e7), qi64(v.z, 1e7)];
    if mesh.triangle_count() <= MAX_T {
        let mut tris = Vec::with_capacity(mesh.triangle_count());
        for ti in 0..mesh.triangle_count() {
            if let Ok(([a, b, c], _)) = mesh.triangle(ti) {
                let mut pts = [q3(a), q3(b), q3(c)];
                pts.sort_unstable();
                tris.push(pts);
            }
        }
        tris.sort_unstable();
        for c in tris.into_iter().flatten().flatten() { let _ = h.update(&c.to_le_bytes()); }
    } else {
        let ([x0, y0, z0], [x1, y1, z1]) = (min, max);
        for v in [vol, area, x0, y0, z0, x1, y1, z1] { let _ = h.update(&qi64(v, 100.0).to_le_bytes()); }
    }
    *h.finalize().as_bytes()
}

fn qi64(v: f64, scale: f64) -> i64 {
    format!("{:.0}", if v.is_finite() { (v * scale).round() } else { 0.0 }).parse::<i64>().unwrap_or(0)
}

fn clean(v: f64) -> f64 {
    if !v.is_finite() || v.abs() < 1e-9 { 0.0 } else { v }
}

fn merge_meshes(bodies: &[AssemblyBody]) -> Option<TriMesh> {
    let mut out = TriMesh::default();
    let fb = TopoId::derive("arc.diff.merged", "solid", "").ok()?;
    for body in bodies {
        let base = u32::try_from(out.xs.len()).ok()?;
        let bt = TopoId::derive(&body.name, "solid", "").unwrap_or(fb);
        for i in 0..body.mesh.xs.len() {
            let (Some(&x), Some(&y), Some(&z)) = (body.mesh.xs.get(i), body.mesh.ys.get(i), body.mesh.zs.get(i)) else { return None };
            let _ = out.push_vertex(Vec3::new(x, y, z)).ok()?;
        }
        for (idx, &[a, b, c]) in body.mesh.indices.iter().enumerate() {
            let tri = [base.checked_add(a)?, base.checked_add(b)?, base.checked_add(c)?];
            out.push_triangle(tri, body.mesh.topo_tags.get(idx).copied().unwrap_or(bt)).ok()?;
        }
    }
    Some(out)
}

fn diff_sheets(s_a: &Solids, s_b: &Solids, text: &mut String) -> Option<JsonVal> {
    let (merged_a, merged_b) = (merge_meshes(&s_a.bodies)?, merge_meshes(&s_b.bodies)?);
    let make = |m| compose_sheet("diff", "ISO 5457", Digest::ZERO, m, SheetSize::A3, ProjectionKind::FirstAngleIso).ok();
    let layout: Option<SheetLayout> = make(&merged_a).or_else(|| make(&merged_b));
    let (w, h) = SheetSize::A3.dimensions_mm();
    let scale_label = layout.as_ref().map_or_else(|| "1:1".to_owned(), |l| l.scale.label());
    let scale = layout.as_ref().map_or(M_MM, |l| l.scale.factor() * M_MM);
    let (mut vjson, mut changed, mut frames, mut vlines) = (Vec::new(), Vec::new(), BTreeMap::new(), String::new());
    for dir in VIEWS {
        let (pa, pb) = (try_project_mesh(&merged_a, dir).ok()?, try_project_mesh(&merged_b, dir).ok()?);
        let frame = match layout.as_ref().and_then(|l| l.views.iter().find(|v| v.view.view == dir)) {
            Some(pl) => Frame { cx_m: 0.5 * (pl.view.min_x + pl.view.max_x), cy_m: 0.5 * (pl.view.min_y + pl.view.max_y), cx_s: 0.5 * (pl.viewbox.x0 + pl.viewbox.x1), cy_s: 0.5 * (pl.viewbox.y0 + pl.viewbox.y1), scale, w, h },
            None => Frame { cx_m: 0.5 * (pa.min_x + pa.max_x), cy_m: 0.5 * (pa.min_y + pa.max_y), cx_s: 0.5 * w, cy_s: 0.5 * h, scale, w, h },
        };
        let _ = frames.insert(dir.id_slug(), frame);
        let vd = compare_view(dir.id_slug(), &pa, &pb, frame);
        if let (Some([bx0, by0, bx1, by1]), Some([cx0, cy0, cx1, cy1])) = (vd.bbox, vd.crop) {
            changed.push(vd.view.to_owned());
            let _w = writeln!(&mut vlines, "  {}: changed (+{}/-{} strokes, bbox [{bx0:.1}, {by0:.1}, {bx1:.1}, {by1:.1}] mm, crop [{cx0:.1}, {cy0:.1}, {cx1:.1}, {cy1:.1}] mm)", vd.view, vd.add, vd.rem);
        } else {
            let _w = writeln!(&mut vlines, "  {}: unchanged (0 strokes changed)", vd.view);
        }
        vjson.push(JsonVal::obj_from([
            ("view", JsonVal::Str(vd.view.to_owned())),
            ("status", JsonVal::Str(if vd.bbox.is_some() { "changed" } else { "unchanged" }.to_owned())),
            ("added_strokes", ju(vd.add)), ("removed_strokes", ju(vd.rem)),
            ("visible_added", ju(vd.va)), ("visible_removed", ju(vd.vr)),
            ("hidden_added", ju(vd.ha)), ("hidden_removed", ju(vd.hr)),
            ("bbox_mm", vd.bbox.map_or(JsonVal::Null, jarr)), ("crop_box_mm", vd.crop.map_or(JsonVal::Null, jarr)),
        ]));
    }
    let total_tris: usize = s_a.bodies.iter().chain(&s_b.bodies).map(|b| b.mesh.triangle_count()).sum();
    let pviews = if total_tris <= MAX_T { diff_part_views(s_a, s_b, &frames) } else { Vec::new() };
    let _w = writeln!(text, "drawing (2D {} {scale_label}): {} view(s) changed", SheetSize::A3.code(), changed.len());
    text.push_str(&vlines);
    Some(JsonVal::obj_from([("sheet_size", JsonVal::Str(SheetSize::A3.code().to_owned())), ("scale", JsonVal::Str(scale_label)), ("projection", JsonVal::Str("first_angle_iso".to_owned())), ("changed_views", jstrs(&changed)), ("views", JsonVal::Array(vjson)), ("part_views", JsonVal::Array(pviews))]))
}

fn stroke_map(proj: &ProjectedView, f: Frame) -> BTreeMap<StrokeKey, usize> {
    let mut map = BTreeMap::new();
    for seg in &proj.segments {
        let p = |x: f64, y: f64| (qi64(f.cx_s + (x - f.cx_m) * f.scale, SQ), qi64(f.h - (f.cy_s + (y - f.cy_m) * f.scale), SQ));
        let (p0, p1) = (p(seg.x0, seg.y0), p(seg.x1, seg.y1));
        let (a, b) = if p0 <= p1 { (p0, p1) } else { (p1, p0) };
        let cnt = map.entry((seg.hidden, a.0, a.1, b.0, b.1)).or_insert(0_usize);
        *cnt = cnt.saturating_add(1);
    }
    map
}

fn compare_view(view: &'static str, pa: &ProjectedView, pb: &ProjectedView, f: Frame) -> ViewDiff {
    let (ma, mb) = (stroke_map(pa, f), stroke_map(pb, f));
    let (mut va, mut vr, mut ha, mut hr, mut bbox) = (0_usize, 0_usize, 0_usize, 0_usize, None);
    for (k, &cb) in &mb {
        let d = cb.saturating_sub(ma.get(k).copied().unwrap_or(0));
        if d > 0 { if k.0 { ha = ha.saturating_add(d); } else { va = va.saturating_add(d); } bbox = extend_bbox(bbox, *k); }
    }
    for (k, &ca) in &ma {
        let d = ca.saturating_sub(mb.get(k).copied().unwrap_or(0));
        if d > 0 { if k.0 { hr = hr.saturating_add(d); } else { vr = vr.saturating_add(d); } bbox = extend_bbox(bbox, *k); }
    }
    let crop = bbox.map(|[x0, y0, x1, y1]| [clean((x0 - PAD).max(0.0)), clean((y0 - PAD).max(0.0)), clean((x1 + PAD).min(f.w)), clean((y1 + PAD).min(f.h))]);
    ViewDiff { view, add: va.saturating_add(ha), rem: vr.saturating_add(hr), va, vr, ha, hr, bbox, crop }
}

fn diff_part_views(s_a: &Solids, s_b: &Solids, frames: &BTreeMap<&'static str, Frame>) -> Vec<JsonVal> {
    let (map_a, map_b) = (body_map(s_a), body_map(s_b));
    let names: BTreeSet<&str> = map_a.keys().chain(map_b.keys()).copied().collect();
    let mut out = Vec::new();
    for name in names {
        for dir in VIEWS {
            let Some(&f) = frames.get(dir.id_slug()) else { continue };
            let pa = map_a.get(name).and_then(|b| try_project_mesh(&b.mesh, dir).ok()).unwrap_or_default();
            let pb = map_b.get(name).and_then(|b| try_project_mesh(&b.mesh, dir).ok()).unwrap_or_default();
            let vd = compare_view(dir.id_slug(), &pa, &pb, f);
            if let (Some(bbox), Some(crop)) = (vd.bbox, vd.crop) {
                out.push(JsonVal::obj_from([("part", JsonVal::Str(name.to_owned())), ("view", JsonVal::Str(dir.id_slug().to_owned())), ("added_strokes", ju(vd.add)), ("removed_strokes", ju(vd.rem)), ("bbox_mm", jarr(bbox)), ("crop_box_mm", jarr(crop))]));
            }
        }
    }
    out
}

fn extend_bbox(acc: Option<[f64; 4]>, k: StrokeKey) -> Option<[f64; 4]> {
    let mm = |q: i64| i32::try_from(q).map_or_else(|_| q.to_string().parse::<f64>().unwrap_or(0.0), f64::from) / SQ;
    let (x0, y0, x1, y1) = (mm(k.1), mm(k.2), mm(k.3), mm(k.4));
    let [sx0, sy0, sx1, sy1] = [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
    Some(acc.map_or([sx0, sy0, sx1, sy1], |[a, b, c, d]| [a.min(sx0), b.min(sy0), c.max(sx1), d.max(sy1)]))
}
