use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::calculix::c3d10::Tet10Mesh;
use crate::calculix::cert::ResidualCert;
use crate::calculix::{ElasticMaterial, FixedConstraint, NodalLoad};
use crate::error::SimError;

pub const C3D10_FACE_CORNERS: [[usize; 3]; 4] = [[0, 1, 2], [0, 3, 1], [1, 3, 2], [2, 3, 0]];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ElementFace {
    pub elem_index: usize,
    pub face_id: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FixedTempBc {
    pub name: String,
    pub node_indices: Vec<usize>,
    pub temp_k: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FilmBc {
    pub name: String,
    pub faces: Vec<ElementFace>,
    pub sink_temp_k: f64,
    pub h_w_m2k: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThermalMaterial {
    pub name: String,
    pub conductivity_w_mk: f64,
    pub youngs_modulus_pa: f64,
    pub poisson_ratio: f64,
    pub thermal_expansion_per_k: f64,
    pub density_kg_m3: f64,
    pub ref_temp_k: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CoupledThermalSpec {
    pub name: String,
    pub mesh: Tet10Mesh,
    pub material: ThermalMaterial,
    pub fixed_temps: Vec<FixedTempBc>,
    pub film_bcs: Vec<FilmBc>,
    pub struct_fixed: Vec<FixedConstraint>,
    pub struct_loads: Vec<NodalLoad>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContactPairSpec {
    pub interaction_name: String,
    pub slave_name: String,
    pub slave_faces: Vec<ElementFace>,
    pub master_name: String,
    pub master_faces: Vec<ElementFace>,
    pub normal_stiffness_pa_m: f64,
    pub friction_coeff: f64,
    pub stick_slope_pa_m: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoltContactDeckSpec {
    pub name: String,
    pub mesh: Tet10Mesh,
    pub material: ElasticMaterial,
    pub fixed: Vec<FixedConstraint>,
    pub bolt_cut_name: String,
    pub bolt_cut_faces: Vec<ElementFace>,
    pub bolt_axis: [f64; 3],
    pub preload_n: f64,
    pub contacts: Vec<ContactPairSpec>,
    pub step2_loads: Vec<NodalLoad>,
    pub nlgeom: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThermalLamePoint {
    pub r_m: f64,
    pub temp_k: f64,
    pub sigma_r_pa: f64,
    pub sigma_theta_pa: f64,
    pub sigma_z_pa: f64,
}

fn inv(field: &'static str, detail: String) -> SimError {
    SimError::InvalidSpec { field, detail }
}

fn pos(field: &'static str, v: f64) -> Result<(), SimError> {
    if !v.is_finite() {
        return Err(SimError::NonFinite { field, value: v });
    }
    if v <= 0.0 {
        return Err(inv(field, format!("must be > 0, got {v}")));
    }
    Ok(())
}

fn id1(id: usize) -> Result<usize, SimError> {
    id.checked_add(1).ok_or_else(|| inv("id", "overflow".to_owned()))
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm3(a: [f64; 3]) -> f64 {
    a[0].hypot(a[1]).hypot(a[2])
}

fn clean_name(s: &str) -> String {
    s.replace([' ', '\t'], "_")
}

fn face_nodes(mesh: &Tet10Mesh, ef: ElementFace) -> Result<[usize; 3], SimError> {
    let tet = mesh.tets.get(ef.elem_index).ok_or_else(|| inv("elem", "out of bounds".to_owned()))?;
    let fi = usize::from(ef.face_id.checked_sub(1).ok_or_else(|| inv("face_id", "must be 1..=4".to_owned()))?);
    let cs = C3D10_FACE_CORNERS.get(fi).ok_or_else(|| inv("face_id", "must be 1..=4".to_owned()))?;
    let a = tet.get(cs[0]).copied().ok_or_else(|| inv("tet", "corner oob".to_owned()))?;
    let b = tet.get(cs[1]).copied().ok_or_else(|| inv("tet", "corner oob".to_owned()))?;
    let c = tet.get(cs[2]).copied().ok_or_else(|| inv("tet", "corner oob".to_owned()))?;
    Ok([a, b, c])
}

pub fn derive_element_faces_from_nodes(mesh: &Tet10Mesh, node_indices: &[usize], axis: [f64; 3]) -> Result<Vec<ElementFace>, SimError> {
    let nset: BTreeSet<usize> = node_indices.iter().copied().collect();
    if nset.is_empty() {
        return Err(inv("pretension.node_indices", "must be non-empty".to_owned()));
    }
    let an = norm3(axis);
    let uaxis = if an > 0.0 { [axis[0] / an, axis[1] / an, axis[2] / an] } else { [0.0, 0.0, 1.0] };
    let mut exact = Vec::new();
    let mut best: Option<(usize, f64, ElementFace)> = None;
    let mut seen: BTreeSet<[usize; 3]> = BTreeSet::new();
    for (ei, tet) in mesh.tets.iter().enumerate() {
        let cs = [tet[0], tet[1], tet[2], tet[3]];
        for (fi, &f) in C3D10_FACE_CORNERS.iter().enumerate() {
            let (Some(&a), Some(&b), Some(&c)) = (cs.get(f[0]), cs.get(f[1]), cs.get(f[2])) else { continue };
            let m = usize::from(nset.contains(&a)) + usize::from(nset.contains(&b)) + usize::from(nset.contains(&c));
            if m == 0 { continue; }
            let (Some(&pa), Some(&pb), Some(&pc)) = (mesh.nodes.get(a), mesh.nodes.get(b), mesh.nodes.get(c)) else { continue };
            let nr = cross3(sub3(pb, pa), sub3(pc, pa));
            let nn = norm3(nr);
            let align = if nn > 0.0 { dot3(nr, uaxis) / nn } else { 0.0 };
            let ef = ElementFace { elem_index: ei, face_id: u8::try_from(fi + 1).map_err(|_e| inv("face_id", "overflow".to_owned()))? };
            if m == 3 {
                let mut key = [a, b, c];
                key.sort_unstable();
                if align >= 0.0 && seen.insert(key) { exact.push(ef); }
            }
            if best.is_none_or(|(bm, ba, _)| m > bm || (m == bm && align > ba)) {
                best = Some((m, align, ef));
            }
        }
    }
    if !exact.is_empty() { return Ok(exact); }
    Ok(best.map_or_else(|| vec![ElementFace { elem_index: 0, face_id: 1 }], |(_, _, ef)| vec![ef]))
}

fn write_ids(out: &mut String, ids: &BTreeSet<usize>) {
    for (col, id) in ids.iter().enumerate() {
        if col > 0 && col % 16 == 0 { let _w = writeln!(out); } else if col > 0 { let _w = write!(out, ", "); }
        let _w = write!(out, "{id}");
    }
    let _w = writeln!(out);
}

fn write_mesh(out: &mut String, mesh: &Tet10Mesh, etype: &str, extra: &[(usize, [f64; 3])]) -> Result<(), SimError> {
    let _w = writeln!(out, "*NODE, NSET=NALL");
    for (i, &[x, y, z]) in mesh.nodes.iter().enumerate() {
        let _w = writeln!(out, "{}, {x:.12e}, {y:.12e}, {z:.12e}", id1(i)?);
    }
    for &(id, [x, y, z]) in extra {
        let _w = writeln!(out, "{id}, {x:.12e}, {y:.12e}, {z:.12e}");
    }
    let _w = writeln!(out, "*ELEMENT, TYPE={etype}, ELSET=EALL");
    for (i, &[n0, n1, n2, n3, n4, n5, n6, n7, n8, n9]) in mesh.tets.iter().enumerate() {
        let _w = writeln!(
            out, "{}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}",
            id1(i)?, id1(n0)?, id1(n1)?, id1(n2)?, id1(n3)?, id1(n4)?, id1(n5)?, id1(n6)?, id1(n7)?, id1(n8)?, id1(n9)?
        );
    }
    Ok(())
}

fn write_surf(out: &mut String, name: &str, faces: &[ElementFace], n_elems: usize) -> Result<(), SimError> {
    if faces.is_empty() { return Err(inv("surface.faces", format!("empty surface {name}"))); }
    let _w = writeln!(out, "*SURFACE, TYPE=ELEMENT, NAME={name}");
    for &ef in faces {
        if ef.elem_index >= n_elems || !(1..=4).contains(&ef.face_id) {
            return Err(inv("surface", "invalid element face".to_owned()));
        }
        let _w = writeln!(out, "{}, S{}", id1(ef.elem_index)?, ef.face_id);
    }
    Ok(())
}

fn write_bcs(out: &mut String, fixed: &[FixedConstraint]) -> Result<(), SimError> {
    if fixed.is_empty() { return Ok(()); }
    let _w = writeln!(out, "*BOUNDARY");
    for c in fixed {
        let id = id1(c.node_index)?;
        for (dof, on) in [(1, c.fix_x), (2, c.fix_y), (3, c.fix_z)] {
            if on { let _w = writeln!(out, "{id}, {dof}, {dof}"); }
        }
    }
    Ok(())
}

fn write_loads(out: &mut String, loads: &[NodalLoad]) -> Result<(), SimError> {
    if loads.is_empty() { return Ok(()); }
    let _w = writeln!(out, "*CLOAD");
    for load in loads {
        let id = id1(load.node_index)?;
        for (di, &fv) in load.force_n.iter().enumerate() {
            if fv != 0.0 { let _w = writeln!(out, "{id}, {}, {fv:.12e}", di + 1); }
        }
    }
    Ok(())
}

impl ThermalMaterial {
    pub fn validate(&self) -> Result<(), SimError> {
        if self.name.trim().is_empty() || self.name.contains([',', '\n', '\r', '\0']) {
            return Err(inv("thermal.name", "invalid material name".to_owned()));
        }
        pos("thermal.k", self.conductivity_w_mk)?;
        pos("thermal.E", self.youngs_modulus_pa)?;
        pos("thermal.alpha", self.thermal_expansion_per_k)?;
        pos("thermal.ref_temp_k", self.ref_temp_k)?;
        if !self.poisson_ratio.is_finite() || self.poisson_ratio < 0.0 || self.poisson_ratio >= 0.5 {
            return Err(inv("thermal.nu", "must be in [0, 0.5)".to_owned()));
        }
        if !self.density_kg_m3.is_finite() || self.density_kg_m3 < 0.0 {
            return Err(inv("thermal.rho", "must be >= 0".to_owned()));
        }
        Ok(())
    }
}

pub fn emit_coupled_thermal_decks(spec: &CoupledThermalSpec) -> Result<(String, String), SimError> {
    spec.mesh.validate()?;
    spec.material.validate()?;
    let mat = clean_name(&spec.material.name);
    let mut th = format!("*HEADING\n{}_thermal\n", spec.name);
    write_mesh(&mut th, &spec.mesh, "DC3D10", &[])?;
    let _w = writeln!(
        th, "*MATERIAL, NAME={mat}\n*CONDUCTIVITY\n{:.12e}\n*SOLID SECTION, ELSET=EALL, MATERIAL={mat}\n*INITIAL CONDITIONS, TYPE=TEMPERATURE\nNALL, {:.12e}",
        spec.material.conductivity_w_mk, spec.material.ref_temp_k
    );
    for bc in &spec.fixed_temps {
        let mut ids = BTreeSet::new();
        for &ni in &bc.node_indices {
            if ni >= spec.mesh.nodes.len() { return Err(inv("fixed_temps", "node oob".to_owned())); }
            let _i = ids.insert(id1(ni)?);
        }
        let _w = writeln!(th, "*NSET, NSET={}", clean_name(&bc.name));
        write_ids(&mut th, &ids);
    }
    let _w = writeln!(th, "*STEP\n*HEAT TRANSFER, STEADY STATE\n1.0, 1.0");
    if !spec.fixed_temps.is_empty() {
        let _w = writeln!(th, "*BOUNDARY");
        for bc in &spec.fixed_temps {
            pos("fixed_temps.temp_k", bc.temp_k)?;
            let _w = writeln!(th, "{}, 11, 11, {:.12e}", clean_name(&bc.name), bc.temp_k);
        }
    }
    if !spec.film_bcs.is_empty() {
        let _w = writeln!(th, "*FILM");
        for film in &spec.film_bcs {
            pos("film.sink_temp_k", film.sink_temp_k)?;
            pos("film.h", film.h_w_m2k)?;
            for &ef in &film.faces {
                if ef.elem_index >= spec.mesh.tets.len() || !(1..=4).contains(&ef.face_id) {
                    return Err(inv("film", "invalid element face".to_owned()));
                }
                let _w = writeln!(th, "{}, F{}, {:.12e}, {:.12e}", id1(ef.elem_index)?, ef.face_id, film.sink_temp_k, film.h_w_m2k);
            }
        }
    }
    for bc in &spec.fixed_temps {
        let _w = writeln!(th, "*NODE PRINT, NSET={}, TOTALS=ONLY\nRFL", clean_name(&bc.name));
    }
    let _w = writeln!(th, "*NODE FILE\nNT, RFL\n*END STEP");

    let mut st = format!("*HEADING\n{}_struct\n", spec.name);
    write_mesh(&mut st, &spec.mesh, "C3D10", &[])?;
    let _w = writeln!(
        st, "*MATERIAL, NAME={mat}\n*ELASTIC\n{:.12e}, {:.12e}\n*EXPANSION, TYPE=ISO, ZERO={:.12e}\n{:.12e}\n*SOLID SECTION, ELSET=EALL, MATERIAL={mat}\n*INITIAL CONDITIONS, TYPE=TEMPERATURE\nNALL, {:.12e}",
        spec.material.youngs_modulus_pa, spec.material.poisson_ratio, spec.material.ref_temp_k, spec.material.thermal_expansion_per_k, spec.material.ref_temp_k
    );
    write_bcs(&mut st, &spec.struct_fixed)?;
    let _w = writeln!(st, "*STEP\n*STATIC\n*TEMPERATURE, FILE={}_thermal.frd", spec.name);
    write_loads(&mut st, &spec.struct_loads)?;
    let _w = writeln!(st, "*NODE FILE\nU\n*EL FILE\nS\n*END STEP");
    Ok((th, st))
}

pub fn emit_bolt_contact_inp(spec: &BoltContactDeckSpec) -> Result<String, SimError> {
    spec.mesh.validate()?;
    spec.material.validate()?;
    pos("bolt.preload_n", spec.preload_n)?;
    let an = norm3(spec.bolt_axis);
    if !an.is_finite() || an <= 0.0 { return Err(inv("bolt.axis", "must be non-zero".to_owned())); }
    let ref_id = id1(spec.mesh.nodes.len())?;
    let mut out = format!("*HEADING\n{}\n", spec.name);
    write_mesh(&mut out, &spec.mesh, "C3D10", &[(ref_id, [0.0, 0.0, 0.0])])?;
    let mat = clean_name(&spec.material.name);
    let _w = writeln!(
        out, "*SOLID SECTION, ELSET=EALL, MATERIAL={mat}\n*MATERIAL, NAME={mat}\n*ELASTIC\n{:.12e}, {:.12e}",
        spec.material.youngs_modulus_pa, spec.material.poisson_ratio
    );
    let cut = clean_name(&spec.bolt_cut_name);
    write_surf(&mut out, &cut, &spec.bolt_cut_faces, spec.mesh.tets.len())?;
    let _w = writeln!(
        out, "*PRE-TENSION SECTION, SURFACE={cut}, NODE={ref_id}\n{:.12e}, {:.12e}, {:.12e}",
        spec.bolt_axis[0] / an, spec.bolt_axis[1] / an, spec.bolt_axis[2] / an
    );
    for cp in &spec.contacts {
        pos("contact.kn", cp.normal_stiffness_pa_m)?;
        pos("contact.stick", cp.stick_slope_pa_m)?;
        if !cp.friction_coeff.is_finite() || cp.friction_coeff < 0.0 { return Err(inv("contact.mu", "must be >= 0".to_owned())); }
        let (sn, mn, iname) = (clean_name(&cp.slave_name), clean_name(&cp.master_name), clean_name(&cp.interaction_name));
        write_surf(&mut out, &sn, &cp.slave_faces, spec.mesh.tets.len())?;
        write_surf(&mut out, &mn, &cp.master_faces, spec.mesh.tets.len())?;
        let _w = writeln!(
            out, "*SURFACE INTERACTION, NAME={iname}\n*SURFACE BEHAVIOR, PRESSURE-OVERCLOSURE=LINEAR\n{:.12e}\n*FRICTION\n{:.12e}, {:.12e}\n*CONTACT PAIR, INTERACTION={iname}, TYPE=SURFACE TO SURFACE\n{sn}, {mn}",
            cp.normal_stiffness_pa_m, cp.friction_coeff, cp.stick_slope_pa_m
        );
    }
    write_bcs(&mut out, &spec.fixed)?;
    let hdr = if spec.nlgeom { "*STEP, NLGEOM" } else { "*STEP" };
    let _w = writeln!(out, "{hdr}\n*STATIC\n0.25, 1.0, 1.0e-5, 0.5\n*CLOAD\n{ref_id}, 1, {:.12e}\n*NODE FILE\nU\n*END STEP", spec.preload_n);
    let _w = writeln!(out, "{hdr}\n*STATIC\n*BOUNDARY, FIXED\n{ref_id}, 1, 1");
    write_loads(&mut out, &spec.step2_loads)?;
    let _w = writeln!(out, "*CONTACT FILE\nCDIS, CSTR\n*NODE FILE\nU\n*EL FILE\nS\n*END STEP");
    Ok(out)
}

pub fn integrate_film_heat_outflow_w(mesh: &Tet10Mesh, film_bcs: &[FilmBc], temps_k: &BTreeMap<usize, f64>) -> Result<f64, SimError> {
    let mut q_out = 0.0_f64;
    for film in film_bcs {
        for &ef in &film.faces {
            let [n0, n1, n2] = face_nodes(mesh, ef)?;
            let (Some(&p0), Some(&p1), Some(&p2)) = (mesh.nodes.get(n0), mesh.nodes.get(n1), mesh.nodes.get(n2)) else {
                return Err(inv("film.node", "out of bounds".to_owned()));
            };
            let area = 0.5 * norm3(cross3(sub3(p1, p0), sub3(p2, p0)));
            let t0 = temps_k.get(&n0).copied().ok_or_else(|| inv("film.temp", "missing node T".to_owned()))?;
            let t1 = temps_k.get(&n1).copied().ok_or_else(|| inv("film.temp", "missing node T".to_owned()))?;
            let t2 = temps_k.get(&n2).copied().ok_or_else(|| inv("film.temp", "missing node T".to_owned()))?;
            q_out += film.h_w_m2k * area * ((t0 + t1 + t2) / 3.0 - film.sink_temp_k);
        }
    }
    Ok(q_out)
}

pub fn parse_calculix_dat_rfl_totals(dat_text: &str) -> Result<Vec<(String, f64)>, SimError> {
    let mut out = Vec::new();
    let mut wait: Option<String> = None;
    for raw in dat_text.lines() {
        let s = raw.trim();
        if let Some(name) = wait.take() {
            if s.is_empty() { wait = Some(name); continue; }
            let tok = s.split_whitespace().next().unwrap_or("");
            let val = tok.replace(['D', 'd'], "E").parse::<f64>().map_err(|e| SimError::InvalidOutput {
                backend: "calculix", detail: format!("bad RFL '{tok}': {e}"),
            })?;
            out.push((name, val));
            continue;
        }
        let low = s.to_ascii_lowercase();
        if let Some(rest) = low
            .strip_prefix("total heat generation for set ")
            .or_else(|| low.strip_prefix("total heat flux for set "))
            .or_else(|| low.strip_prefix("total flux for set "))
        {
            let tail = s.get(s.len().saturating_sub(rest.len())..).unwrap_or("");
            let name = tail.split_once(" and time ").map_or(tail, |(a, _)| a).trim().to_owned();
            if !name.is_empty() { wait = Some(name); }
        }
    }
    Ok(out)
}

pub fn parse_calculix_frd_ndtemp(frd_text: &str) -> Result<BTreeMap<usize, f64>, SimError> {
    let mut active = false;
    let mut temps = BTreeMap::new();
    for line in frd_text.lines() {
        let t = line.trim();
        if t.starts_with("-4") { active = t.split_whitespace().nth(1) == Some("NDTEMP"); continue; }
        if t.starts_with("-3") || t == "9999" { active = false; continue; }
        if active && let Some(rest) = line.strip_prefix(" -1") {
            let mut it = rest.split_whitespace();
            if let (Some(id_s), Some(ts)) = (it.next(), it.next()) {
                let id = id_s.parse::<usize>().map_err(|e| SimError::InvalidOutput { backend: "calculix", detail: format!("bad id '{id_s}': {e}") })?;
                let idx = id.checked_sub(1).ok_or_else(|| SimError::InvalidOutput { backend: "calculix", detail: "id < 1".to_owned() })?;
                let val = ts.replace(['D', 'd'], "E").parse::<f64>().map_err(|e| SimError::InvalidOutput { backend: "calculix", detail: format!("bad T '{ts}': {e}") })?;
                let _p = temps.insert(idx, val);
            }
        }
    }
    Ok(temps)
}

pub fn certify_coupled_thermal(q_in_w: f64, q_out_w: f64) -> Result<ResidualCert, SimError> {
    ResidualCert::certify_thermal(q_in_w, q_out_w)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThermalCylinderSpec {
    pub r_inner_m: f64,
    pub r_outer_m: f64,
    pub t_inner_k: f64,
    pub t_outer_k: f64,
    pub e_pa: f64,
    pub nu: f64,
    pub alpha_per_k: f64,
}

pub fn timoshenko_goodier_thermal_cylinder(
    spec: ThermalCylinderSpec, r: f64,
) -> Result<ThermalLamePoint, SimError> {
    let (a, b) = (spec.r_inner_m, spec.r_outer_m);
    pos("a", a)?;
    pos("b", b)?;
    pos("e_pa", spec.e_pa)?;
    pos("alpha", spec.alpha_per_k)?;
    if b <= a || r < a * (1.0 - 1e-12) || r > b * (1.0 + 1e-12) {
        return Err(inv("thermal_cyl", "require a < b and r in [a, b]".to_owned()));
    }
    let ln_ba = (b / a).ln();
    let dt = spec.t_inner_k - spec.t_outer_k;
    let k = (spec.alpha_per_k * spec.e_pa * dt) / (2.0 * (1.0 - spec.nu) * ln_ba);
    let ln_br = (b / r).ln();
    let rat = (a * a) / (b * b - a * a);
    let b2r2 = (b * b) / (r * r);
    let sr = k * (-ln_br - rat * (1.0 - b2r2) * ln_ba);
    let st = k * (1.0 - ln_br - rat * (1.0 + b2r2) * ln_ba);
    Ok(ThermalLamePoint { r_m: r, temp_k: spec.t_inner_k - dt * (r / a).ln() / ln_ba, sigma_r_pa: sr, sigma_theta_pa: st, sigma_z_pa: sr + st })
}

pub fn annular_fin_tip_temp_k(r_i: f64, r_o: f64, t: f64, k: f64, h: f64, t_b: f64, t_inf: f64) -> Result<f64, SimError> {
    pos("r_i", r_i)?;
    pos("r_o", r_o)?;
    pos("t", t)?;
    pos("k", k)?;
    pos("h", h)?;
    if r_o <= r_i { return Err(inv("fin", "r_o must exceed r_i".to_owned())); }
    let m = (2.0 * h / (k * t)).sqrt();
    Ok(t_inf + (t_b - t_inf) / (m * ((r_o - r_i) + 0.5 * t)).cosh())
}
